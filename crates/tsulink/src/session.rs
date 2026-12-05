//! Phiên ghép đôi (`LOCAL_SYNC.md` mục 3, ADR-0003): mỗi cặp thiết bị một lần, mỗi app.
//!
//! - **Mã QR**: máy A mở [`PairingHost`], hiện [`PairingOffer`] (vân tay A + địa chỉ + mã `t` 128 bit, hạn 120 giây).
//!   Máy B quét, gọi [`join_qr`]: mTLS ghim vân tay A, gửi `t`. A kiểm `t` (một lần, còn hạn, so thời gian hằng) rồi
//!   lưu vân tay B; B lưu vân tay A.
//! - **So mã số** (không camera): B gọi [`join_sas`] tới A ([`PairingHost::accept_sas`]); A gửi **cam kết**
//!   SHA-256(nonce A) trước, B gửi nonce B, A mở nonce A, B kiểm cam kết ⇒ hai máy hiện cùng mã [`crate::sas::code`].
//!   Cam kết trước chặn kẻ đứng giữa thử nonce cho trùng mã. Người dùng xác nhận trên CẢ HAI máy
//!   ([`SasSession::finish`]); một bên từ chối ⇒ không ai lưu.
//! - Sai mã `t` hoặc so mã lệch: tối đa [`MAX_FAILURES`] lần trong 10 phút ⇒ khoá 10 phút ([`AttemptLimiter`]).
//!
//! Kết nối ghép đôi dùng ALPN riêng `tsulink-pair/1`, chỉ địa chỉ mạng nội bộ (L1), không bao giờ mang dữ liệu.

use crate::devices::{DeviceStore, PairedDevice, paired_now};
use crate::identity::{DeviceIdentity, fingerprint_of};
use crate::inbound::Inbound;
use crate::pairing::PairingOffer;
use crate::tls::{ALPN_PAIR, pairing_client_config, pairing_server_config};
use crate::transport::{HANDSHAKE_TIMEOUT, check_addr};
use crate::{Error, frame};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rustls::pki_types::ServerName;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, timeout};
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};

/// Số lần sai tối đa trong [`FAILURE_WINDOW_SECS`].
pub const MAX_FAILURES: usize = 5;
/// Cửa sổ đếm lần sai (10 phút).
pub const FAILURE_WINDOW_SECS: u64 = 600;
/// Thời gian khoá sau khi vượt [`MAX_FAILURES`] (10 phút).
pub const LOCK_SECS: u64 = 600;
/// Thời hạn đọc một tin trong phiên ghép đôi.
const MSG_TIMEOUT: Duration = Duration::from_secs(30);
/// Người dùng có tối đa 2 phút để so mã số.
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(120);

/// Đếm lần ghép đôi sai: 5 lần/10 phút ⇒ khoá 10 phút. App giữ một đối tượng cho màn ghép đôi.
#[derive(Debug, Default, Clone)]
pub struct AttemptLimiter {
    failures: Vec<u64>,
    locked_until: u64,
}

impl AttemptLimiter {
    /// `Err(Locked)` nếu đang khoá tại `now`.
    pub fn check(&self, now: u64) -> Result<(), Error> {
        if now < self.locked_until {
            Err(Error::Locked(self.locked_until))
        } else {
            Ok(())
        }
    }

    /// Ghi một lần sai.
    pub fn failure(&mut self, now: u64) {
        self.failures
            .retain(|t| now.saturating_sub(*t) < FAILURE_WINDOW_SECS);
        self.failures.push(now);
        if self.failures.len() >= MAX_FAILURES {
            self.locked_until = now + LOCK_SECS;
            self.failures.clear();
        }
    }

    /// Ghép đôi thành công ⇒ xoá bộ đếm.
    pub fn success(&mut self) {
        self.failures.clear();
    }
}

#[derive(Serialize, Deserialize)]
struct Hello {
    alias: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    t: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Reply {
    ok: bool,
    #[serde(default)]
    alias: String,
}

#[derive(Serialize, Deserialize)]
struct Commit {
    commit: String,
}

#[derive(Serialize, Deserialize)]
struct Reveal {
    nonce: String,
    alias: String,
}

#[derive(Serialize, Deserialize)]
struct Confirm {
    confirm: bool,
}

fn clean_alias(a: &str) -> String {
    a.chars().filter(|c| !c.is_control()).take(64).collect()
}

fn commit_of(nonce: &[u8; 16]) -> String {
    Sha256::new()
        .chain_update(b"tsulink-sas-commit|")
        .chain_update(nonce)
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn rand16() -> Result<[u8; 16], Error> {
    let mut n = [0u8; 16];
    getrandom::fill(&mut n).map_err(|_| Error::Rng)?;
    Ok(n)
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && std::hint::black_box(a.iter().zip(b).fold(0u8, |x, (p, q)| x | (p ^ q))) == 0
}

fn decode16(s: &str) -> Result<[u8; 16], Error> {
    URL_SAFE_NO_PAD
        .decode(s)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or(Error::Protocol("nonce"))
}

fn peer_fp(stream: &TlsStream<TcpStream>) -> Result<String, Error> {
    let certs = match stream {
        TlsStream::Client(s) => s.get_ref().1.peer_certificates(),
        TlsStream::Server(s) => s.get_ref().1.peer_certificates(),
    };
    certs
        .and_then(|c| c.first())
        .map(|c| fingerprint_of(c))
        .ok_or(Error::Protocol("thiếu chứng thư"))
}

fn alpn_ok(stream: &TlsStream<TcpStream>) -> bool {
    let p = match stream {
        TlsStream::Client(s) => s.get_ref().1.alpn_protocol(),
        TlsStream::Server(s) => s.get_ref().1.alpn_protocol(),
    };
    p == Some(ALPN_PAIR)
}

async fn read_msg<S: AsyncRead + Unpin, T: serde::de::DeserializeOwned>(
    s: &mut S,
    t: Duration,
) -> Result<T, Error> {
    timeout(t, frame::read(s))
        .await
        .map_err(|_| Error::Timeout)?
}

/// Cổng của thiết bị chủ trong phiên ghép đôi (máy hiện QR hoặc máy được gọi để so mã số).
pub struct PairingHost {
    tcp: TcpListener,
    acceptor: TlsAcceptor,
    fingerprint: String,
    allow_loopback: bool,
}

impl std::fmt::Debug for PairingHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingHost")
            .field("addr", &self.tcp.local_addr().ok())
            .finish_non_exhaustive()
    }
}

impl PairingHost {
    /// Mở cổng ghép đôi (thường `0.0.0.0:0`); địa chỉ công cộng bị từ chối (L1).
    pub async fn bind(identity: &DeviceIdentity, bind: SocketAddr) -> Result<Self, Error> {
        Self::bind_inner(identity, bind, false).await
    }

    pub(crate) async fn bind_inner(
        identity: &DeviceIdentity,
        bind: SocketAddr,
        allow_loopback: bool,
    ) -> Result<Self, Error> {
        if !bind.ip().is_unspecified() {
            check_addr(bind, allow_loopback)?;
        }
        Ok(Self {
            tcp: TcpListener::bind(bind)
                .await
                .map_err(|e| Error::Io(e.kind()))?,
            acceptor: TlsAcceptor::from(pairing_server_config(identity)?),
            fingerprint: identity.fingerprint().to_owned(),
            allow_loopback,
        })
    }

    /// Cổng đang nghe.
    pub fn local_addr(&self) -> Result<SocketAddr, Error> {
        self.tcp.local_addr().map_err(|e| Error::Io(e.kind()))
    }

    /// Tạo lời mời QR cho các IP mạng nội bộ của máy này (cổng = cổng đang nghe).
    pub fn qr_offer(&self, app: &str, ips: &[IpAddr], now: u64) -> Result<PairingOffer, Error> {
        let port = self.local_addr()?.port();
        PairingOffer::new(
            app,
            &self.fingerprint,
            ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect(),
            now,
        )
    }

    /// Chờ máy quét QR tới tới khi `offer` hết hạn. Mã `t` dùng một lần (hàm nhận `offer` theo giá trị).
    /// Mã sai ⇒ đếm vào `limiter`, chờ tiếp; đủ 5 lần ⇒ [`Error::Locked`].
    pub async fn accept_qr(
        &mut self,
        offer: PairingOffer,
        my_alias: &str,
        store: &dyn DeviceStore,
        limiter: &mut AttemptLimiter,
        clock: impl Fn() -> u64,
    ) -> Result<PairedDevice, Error> {
        let now = clock();
        limiter.check(now)?;
        if offer.expires_at <= now {
            return Err(Error::Expired);
        }
        let deadline = Instant::now() + Duration::from_secs(offer.expires_at - now);
        // Đọc luôn tin đầu trong tác vụ riêng: máy lạ nào cũng bắt tay TLS ghép đôi được, nên im lặng sau bắt tay cũng
        // không được làm người dùng thật phải chờ (mã QR chỉ sống 120 giây).
        let mut inbound = Inbound::new();
        loop {
            let acceptor = &self.acceptor;
            let (mut s, fp, hello) = inbound
                .next(&self.tcp, deadline, self.allow_loopback, |tcp, _| {
                    let acceptor = acceptor.clone();
                    async move {
                        let (mut s, fp) = accept_tls(acceptor, tcp).await?;
                        let hello: Hello = read_msg(&mut s, MSG_TIMEOUT).await.ok()?;
                        Some((s, fp, hello))
                    }
                })
                .await?
                .ok_or(Error::Expired)?;
            let now = clock();
            limiter.check(now)?;
            let host = QrHost {
                offer: &offer,
                own: &self.fingerprint,
                my_alias,
            };
            if let Some(dev) = host.decide(&mut s, fp, hello, store, limiter, now).await? {
                return Ok(dev);
            }
        }
    }

    /// Chờ một máy gọi để so mã số (tới `wait`). Trả phiên đã có mã 6 chữ số để hiện.
    pub async fn accept_sas(
        &mut self,
        my_alias: &str,
        wait: Duration,
    ) -> Result<SasSession, Error> {
        let deadline = Instant::now() + wait;
        let acceptor = &self.acceptor;
        let own = &self.fingerprint;
        // Mỗi kết nối có nonce + cam kết riêng; chỉ kết nối trả lời xong trước mới được mở nonce.
        let (mut s, fp, hello_alias, nonce, peer_nonce) = Inbound::new()
            .next(&self.tcp, deadline, self.allow_loopback, |tcp, _| {
                let (acceptor, own) = (acceptor.clone(), own.clone());
                async move {
                    let (mut s, fp) = accept_tls(acceptor, tcp).await?;
                    if fp == own {
                        return None;
                    }
                    let (alias, nonce, peer_nonce) = sas_host_commit(&mut s).await?;
                    Some((s, fp, alias, nonce, peer_nonce))
                }
            })
            .await?
            .ok_or(Error::Expired)?;
        let code = sas_host_reveal(
            &mut s,
            &self.fingerprint,
            &fp,
            &nonce,
            &peer_nonce,
            my_alias,
        )
        .await?;
        Ok(SasSession {
            stream: s,
            peer_fingerprint: fp,
            peer_alias: clean_alias(&hello_alias),
            code,
        })
    }
}

/// Phía máy hiện QR sau khi đã đọc `Hello` của một kết nối (B4).
struct QrHost<'a> {
    offer: &'a PairingOffer,
    own: &'a str,
    my_alias: &'a str,
}

impl QrHost<'_> {
    /// Kiểm mã `t` rồi trả lời. `Ok(None)` = từ chối kết nối này (đã đếm lần sai), chờ kết nối khác.
    async fn decide<S: AsyncWrite + Unpin>(
        &self,
        s: &mut S,
        fp: String,
        hello: Hello,
        store: &dyn DeviceStore,
        limiter: &mut AttemptLimiter,
        now: u64,
    ) -> Result<Option<PairedDevice>, Error> {
        let good = now < self.offer.expires_at
            && hello
                .t
                .as_deref()
                .and_then(|t| URL_SAFE_NO_PAD.decode(t).ok())
                .is_some_and(|t| ct_eq(&t, &self.offer.token));
        if !good || fp == self.own {
            limiter.failure(now);
            let _ = frame::write(
                s,
                &Reply {
                    ok: false,
                    alias: String::new(),
                },
            )
            .await;
            limiter.check(now)?;
            return Ok(None);
        }
        limiter.success();
        let dev = paired_now(store, fp, clean_alias(&hello.alias), now);
        store.upsert(dev.clone())?;
        frame::write(
            s,
            &Reply {
                ok: true,
                alias: clean_alias(self.my_alias),
            },
        )
        .await?;
        Ok(Some(dev))
    }
}

/// Phía máy được gọi so mã số, sau bắt tay TLS: gửi cam kết, đọc `Hello` (B4). Trả (tên, nonce mình, nonce bên kia).
async fn sas_host_commit<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
) -> Option<(String, [u8; 16], [u8; 16])> {
    let nonce = rand16().ok()?;
    let commit = commit_of(&nonce);
    frame::write(s, &Commit { commit }).await.ok()?;
    let hello: Hello = read_msg(s, MSG_TIMEOUT).await.ok()?;
    let peer_nonce = decode16(hello.nonce.as_deref()?).ok()?;
    Some((hello.alias, nonce, peer_nonce))
}

/// Mở nonce và tính mã số.
async fn sas_host_reveal<S: AsyncWrite + Unpin>(
    s: &mut S,
    own: &str,
    fp: &str,
    nonce: &[u8; 16],
    peer_nonce: &[u8; 16],
    my_alias: &str,
) -> Result<String, Error> {
    frame::write(
        s,
        &Reveal {
            nonce: URL_SAFE_NO_PAD.encode(nonce),
            alias: clean_alias(my_alias),
        },
    )
    .await?;
    crate::sas::code(own, nonce, fp, peer_nonce)
}

/// Phía máy quét QR, sau bắt tay TLS ghim vân tay (B4).
async fn join_offer_on<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    offer: &PairingOffer,
    my_alias: &str,
    store: &dyn DeviceStore,
    now: u64,
) -> Result<PairedDevice, Error> {
    frame::write(
        s,
        &Hello {
            alias: clean_alias(my_alias),
            t: Some(URL_SAFE_NO_PAD.encode(offer.token)),
            nonce: None,
        },
    )
    .await?;
    let reply: Reply = read_msg(s, MSG_TIMEOUT).await?;
    if !reply.ok {
        return Err(Error::PairingRejected);
    }
    let dev = paired_now(
        store,
        offer.fingerprint.clone(),
        clean_alias(&reply.alias),
        now,
    );
    store.upsert(dev.clone())?;
    Ok(dev)
}

/// Phía máy gọi so mã số, sau bắt tay TLS (B4): đọc cam kết, gửi nonce, kiểm nonce bên kia mở. Trả (mã, tên bên kia).
async fn join_sas_on<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    own: &str,
    fp: &str,
    my_alias: &str,
) -> Result<(String, String), Error> {
    let commit: Commit = read_msg(s, MSG_TIMEOUT).await?;
    let nonce = rand16()?;
    frame::write(
        s,
        &Hello {
            alias: clean_alias(my_alias),
            t: None,
            nonce: Some(URL_SAFE_NO_PAD.encode(nonce)),
        },
    )
    .await?;
    let reveal: Reveal = read_msg(s, MSG_TIMEOUT).await?;
    let peer_nonce = decode16(&reveal.nonce)?;
    if !ct_eq(commit_of(&peer_nonce).as_bytes(), commit.commit.as_bytes()) {
        return Err(Error::Protocol("cam kết nonce sai"));
    }
    let code = crate::sas::code(own, &nonce, fp, &peer_nonce)?;
    Ok((code, clean_alias(&reveal.alias)))
}

/// Gửi xác nhận của người dùng, đọc của bên kia (B4); chỉ lưu khi cả hai cùng xác nhận.
async fn finish_on<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    user_confirmed: bool,
    peer: (String, String),
    store: &dyn DeviceStore,
    limiter: &mut AttemptLimiter,
    now: u64,
) -> Result<PairedDevice, Error> {
    limiter.check(now)?;
    frame::write(
        s,
        &Confirm {
            confirm: user_confirmed,
        },
    )
    .await?;
    let reply: Result<Confirm, Error> = read_msg(s, CONFIRM_TIMEOUT).await;
    let both = user_confirmed && reply.as_ref().is_ok_and(|c| c.confirm);
    if !both {
        limiter.failure(now);
        return Err(Error::PairingRejected);
    }
    limiter.success();
    let dev = paired_now(store, peer.0, peer.1, now);
    store.upsert(dev.clone())?;
    Ok(dev)
}

/// Lối vào cho fuzz (chỉ khi bật feature `_fuzzing`, không thuộc API): chạy một vai ghép đôi trên luồng `s` của máy kia
/// tuỳ ý. `role` chọn vai: 0 máy hiện QR, 1 máy quét QR, 2 máy được gọi so mã số, 3 máy gọi so mã số; vai 2/3 làm tiếp
/// bước xác nhận nếu tới được.
#[cfg(feature = "_fuzzing")]
#[doc(hidden)]
pub async fn fuzz_pairing<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S, role: u8, now: u64) {
    const OWN: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const PEER: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
    let store = crate::devices::InMemoryDeviceStore::default();
    let mut limiter = AttemptLimiter::default();
    // Mã `t` cố định, dễ đoán cho fuzz (base64 `AAAAAAAAAAAAAAAAAAAAAA`) để tới được nhánh nhận.
    let offer = PairingOffer {
        app: "fuzz".into(),
        fingerprint: PEER.into(),
        addrs: vec![],
        token: [0; 16],
        expires_at: now + 120,
    };
    match role % 4 {
        0 => {
            let host = QrHost {
                offer: &offer,
                own: OWN,
                my_alias: "A",
            };
            while let Ok(hello) = read_msg::<_, Hello>(s, MSG_TIMEOUT).await {
                let r = host
                    .decide(s, PEER.into(), hello, &store, &mut limiter, now)
                    .await;
                if !matches!(r, Ok(None)) {
                    break;
                }
            }
        }
        1 => {
            let _ = join_offer_on(s, &offer, "A", &store, now).await;
        }
        2 => {
            if let Some((alias, nonce, peer_nonce)) = sas_host_commit(s).await
                && sas_host_reveal(s, OWN, PEER, &nonce, &peer_nonce, "A")
                    .await
                    .is_ok()
            {
                let peer = (PEER.to_owned(), clean_alias(&alias));
                let _ = finish_on(s, true, peer, &store, &mut limiter, now).await;
            }
        }
        _ => {
            if let Ok((_, alias)) = join_sas_on(s, OWN, PEER, "A").await {
                let peer = (PEER.to_owned(), alias);
                let _ = finish_on(s, true, peer, &store, &mut limiter, now).await;
            }
        }
    }
    assert!(
        store.list().len() <= 1,
        "ghép đôi lưu nhiều hơn một thiết bị"
    );
}

/// Bắt tay TLS ghép đôi phía nghe; `None` = hỏng, quá hạn hoặc sai ALPN.
async fn accept_tls(
    acceptor: TlsAcceptor,
    tcp: TcpStream,
) -> Option<(TlsStream<TcpStream>, String)> {
    let tls = timeout(HANDSHAKE_TIMEOUT, acceptor.accept(tcp))
        .await
        .ok()?
        .ok()?;
    let tls = TlsStream::Server(tls);
    let fp = peer_fp(&tls).ok()?;
    alpn_ok(&tls).then_some((tls, fp))
}

async fn dial(
    identity: &DeviceIdentity,
    expected: Option<&str>,
    addr: SocketAddr,
    allow_loopback: bool,
) -> Result<TlsStream<TcpStream>, Error> {
    check_addr(addr, allow_loopback)?;
    let connector = TlsConnector::from(pairing_client_config(identity, expected)?);
    let tls = timeout(HANDSHAKE_TIMEOUT, async {
        let tcp = TcpStream::connect(addr)
            .await
            .map_err(|e| Error::Io(e.kind()))?;
        connector
            .connect(ServerName::IpAddress(addr.ip().into()), tcp)
            .await
            .map_err(|e| Error::Tls(e.to_string()))
    })
    .await
    .map_err(|_| Error::Timeout)??;
    let tls = TlsStream::Client(tls);
    if !alpn_ok(&tls) {
        return Err(Error::Protocol("ALPN"));
    }
    Ok(tls)
}

/// Máy quét QR: ghép đôi với máy hiện QR. `uri` là chuỗi quét được.
pub async fn join_qr(
    identity: &DeviceIdentity,
    uri: &str,
    my_alias: &str,
    store: &dyn DeviceStore,
    now: u64,
) -> Result<PairedDevice, Error> {
    let offer = PairingOffer::parse(uri, now)?;
    join_offer(identity, &offer, my_alias, store, now, false).await
}

pub(crate) async fn join_offer(
    identity: &DeviceIdentity,
    offer: &PairingOffer,
    my_alias: &str,
    store: &dyn DeviceStore,
    now: u64,
    allow_loopback: bool,
) -> Result<PairedDevice, Error> {
    let mut last = Error::Malformed("a");
    for addr in &offer.addrs {
        let mut s = match dial(identity, Some(&offer.fingerprint), *addr, allow_loopback).await {
            Ok(s) => s,
            Err(e) => {
                last = e;
                continue;
            }
        };
        return join_offer_on(&mut s, offer, my_alias, store, now).await;
    }
    Err(last)
}

/// Máy gọi để so mã số (thấy máy kia qua khám phá, `paired == false`).
pub async fn join_sas(
    identity: &DeviceIdentity,
    addr: SocketAddr,
    my_alias: &str,
) -> Result<SasSession, Error> {
    join_sas_inner(identity, addr, my_alias, false).await
}

pub(crate) async fn join_sas_inner(
    identity: &DeviceIdentity,
    addr: SocketAddr,
    my_alias: &str,
    allow_loopback: bool,
) -> Result<SasSession, Error> {
    let mut s = dial(identity, None, addr, allow_loopback).await?;
    let fp = peer_fp(&s)?;
    if fp == identity.fingerprint() {
        return Err(Error::Protocol("tự ghép đôi"));
    }
    let (code, peer_alias) = join_sas_on(&mut s, identity.fingerprint(), &fp, my_alias).await?;
    Ok(SasSession {
        stream: s,
        peer_fingerprint: fp,
        peer_alias,
        code,
    })
}

/// Phiên so mã số đang chờ người dùng xác nhận.
pub struct SasSession {
    stream: TlsStream<TcpStream>,
    peer_fingerprint: String,
    peer_alias: String,
    code: String,
}

impl std::fmt::Debug for SasSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SasSession")
            .field("peer", &self.peer_fingerprint)
            .finish_non_exhaustive()
    }
}

impl SasSession {
    /// Mã 6 chữ số để hiện trên màn (hai máy phải trùng).
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Tên bên kia tự khai.
    pub fn peer_alias(&self) -> &str {
        &self.peer_alias
    }

    /// Vân tay bên kia.
    pub fn peer_fingerprint(&self) -> &str {
        &self.peer_fingerprint
    }

    /// Gửi lựa chọn của người dùng (trùng mã ⇒ `true`), chờ bên kia. Chỉ khi CẢ HAI xác nhận mới lưu thiết bị.
    /// Lệch ⇒ đếm một lần sai vào `limiter` và trả [`Error::PairingRejected`].
    pub async fn finish(
        mut self,
        user_confirmed: bool,
        store: &dyn DeviceStore,
        limiter: &mut AttemptLimiter,
        now: u64,
    ) -> Result<PairedDevice, Error> {
        let peer = (self.peer_fingerprint, self.peer_alias);
        finish_on(&mut self.stream, user_confirmed, peer, store, limiter, now).await
    }
}

#[cfg(test)]
mod tests;
