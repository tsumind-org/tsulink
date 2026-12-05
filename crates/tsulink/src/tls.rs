//! Cấu hình TLS của TsuLink (`LOCAL_SYNC.md` mục 2, luật L3): rustls, **chỉ TLS 1.3**, ALPN [`ALPN`], mTLS bắt
//! buộc, hai bên ghim vân tay. Không có đường `http`, không dùng CA, không nối lại phiên (mỗi kết nối kiểm ghim lại).
//!
//! - Máy chủ chỉ nhận chứng thư máy khách có vân tay nằm trong [`PeerPins`] (thiết bị đã ghép đôi - luật L2).
//! - Máy khách chỉ nhận đúng vân tay đã ghim cho địa chỉ nó gọi (chống MITM).
//! - Chữ ký bắt tay vẫn được kiểm bằng khoá trong chứng thư (ECDSA P-256 hoặc Ed25519).
//! - Trao đổi khoá lai hậu lượng tử `X25519MLKEM768` (ADR-0009), lùi về `X25519` khi bên kia là bản cũ (không HRR:
//!   máy khách gửi sẵn cả hai key share).

use crate::{Error, identity::DeviceIdentity, identity::fingerprint_of};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{NoServerSessionStorage, ProducesTickets};
use rustls::sign::CertifiedKey;
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, ServerConfig,
    SignatureScheme,
};
use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, RwLock};

/// Giao thức ứng dụng đàm phán qua ALPN.
pub const ALPN: &[u8] = b"tsulink/1";

/// ALPN riêng của phiên ghép đôi - kết nối ghép đôi không bao giờ lẫn với kết nối đồng bộ.
pub const ALPN_PAIR: &[u8] = b"tsulink-pair/1";

/// Lược đồ chữ ký nhận cho chứng thư thiết bị.
const SCHEMES: [SignatureScheme; 2] = [
    SignatureScheme::ECDSA_NISTP256_SHA256,
    SignatureScheme::ED25519,
];

/// Danh sách vân tay thiết bị đã ghép đôi mà máy chủ chấp nhận. App lưu danh sách (kho do app cấp); thư viện chỉ hỏi.
pub trait PeerPins: Send + Sync + fmt::Debug {
    /// `true` nếu vân tay (hex chữ HOA) thuộc một thiết bị đã ghép đôi.
    fn is_paired(&self, fingerprint: &str) -> bool;

    /// `true` nếu vân tay đã bị thay (thay khoá, ADR-0010) hoặc đã gỡ - không bao giờ được làm gốc hay đích của chuỗi thay
    /// khoá. Mặc định `false` (bộ ghim không giữ danh sách này).
    fn is_retired(&self, _fingerprint: &str) -> bool {
        false
    }
}

/// Bộ ghim trong bộ nhớ, sửa được khi đang chạy (thêm sau ghép đôi, gỡ khi người dùng xoá thiết bị).
#[derive(Debug, Default)]
pub struct PinSet(RwLock<HashSet<String>>);

impl PinSet {
    /// Tạo bộ ghim từ danh sách vân tay; vân tay sai khuôn bị bỏ qua.
    pub fn new<I: IntoIterator<Item = S>, S: Into<String>>(fingerprints: I) -> Self {
        let set = PinSet::default();
        for fp in fingerprints {
            set.insert(fp);
        }
        set
    }

    /// Thêm một vân tay; trả `false` nếu sai khuôn.
    pub fn insert(&self, fingerprint: impl Into<String>) -> bool {
        let fp = fingerprint.into();
        if !crate::is_valid_fingerprint(&fp) {
            return false;
        }
        self.0.write().unwrap_or_else(|e| e.into_inner()).insert(fp);
        true
    }

    /// Gỡ một vân tay.
    pub fn remove(&self, fingerprint: &str) -> bool {
        self.0
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(fingerprint)
    }
}

impl PeerPins for PinSet {
    fn is_paired(&self, fingerprint: &str) -> bool {
        self.0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains(fingerprint)
    }
}

/// Nhóm trao đổi khoá, theo thứ tự ưu tiên (ADR-0009). Ghim tường minh: mặc định của nhà cung cấp đổi giữa các bản vá
/// (rustls 0.23.48 đưa P-384 lên đầu với ring) - nâng phụ thuộc không được lặng lẽ đổi nhóm khoá.
pub(crate) fn kx_groups() -> Vec<&'static dyn rustls::crypto::SupportedKxGroup> {
    use rustls::crypto::aws_lc_rs::kx_group;
    vec![kx_group::X25519MLKEM768, kx_group::X25519]
}

fn provider() -> Arc<CryptoProvider> {
    let mut p = rustls::crypto::aws_lc_rs::default_provider();
    p.kx_groups = kx_groups();
    Arc::new(p)
}

fn algorithms() -> WebPkiSupportedAlgorithms {
    rustls::crypto::aws_lc_rs::default_provider().signature_verification_algorithms
}

fn tls_err(e: rustls::Error) -> Error {
    Error::Tls(e.to_string())
}

fn key_der(id: &DeviceIdentity) -> PrivateKeyDer<'static> {
    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(id.key_pkcs8_der().to_vec()))
}

/// Chứng thư trình trong TLS: đầu cuối, rồi chứng thư thay khoá nếu có (ADR-0010 sửa đổi 1).
fn cert_chain(id: &DeviceIdentity) -> Vec<CertificateDer<'static>> {
    std::iter::once(id.end_entity_der())
        .chain(id.rotation_cert_der())
        .map(|c| CertificateDer::from(c.to_vec()))
        .collect()
}

/// Dựng khoá ký + chứng thư và kiểm khoá khớp chứng thư.
pub(crate) fn certified_key(id: &DeviceIdentity) -> Result<CertifiedKey, Error> {
    let signer = provider()
        .key_provider
        .load_private_key(key_der(id))
        .map_err(|_| Error::Identity)?;
    let ck = CertifiedKey::new(cert_chain(id), signer);
    ck.keys_match().map_err(|_| Error::Identity)?;
    Ok(ck)
}

fn tls12_refused() -> rustls::Error {
    rustls::Error::General("TsuLink chỉ dùng TLS 1.3".into())
}

fn rejected() -> rustls::Error {
    rustls::Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)
}

/// Chứng thư chưa ghim nhưng mang lời thay khoá hợp lệ từ một vân tay đang ghim (ADR-0010)?
fn rotated(
    end_entity: &CertificateDer<'_>,
    intermediates: &[CertificateDer<'_>],
    pins: &dyn PeerPins,
    expected_root: Option<&str>,
    now: UnixTime,
) -> bool {
    let others: Vec<&[u8]> = intermediates.iter().map(|c| c.as_ref()).collect();
    crate::rotation::verify(end_entity, &others, pins, expected_root, now.as_secs()).is_some()
}

/// Kiểm chứng thư máy khách: bắt buộc có, vân tay phải thuộc [`PeerPins`].
struct PinnedClientVerifier {
    /// `None` = phiên ghép đôi: nhận mọi chứng thư (vẫn kiểm chữ ký), xác thực bằng mã `t` hoặc so mã số.
    pins: Option<Arc<dyn PeerPins>>,
    algs: WebPkiSupportedAlgorithms,
}

impl fmt::Debug for PinnedClientVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PinnedClientVerifier")
    }
}

impl ClientCertVerifier for PinnedClientVerifier {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        let ok = match &self.pins {
            None => true,
            Some(p) => {
                p.is_paired(&fingerprint_of(end_entity))
                    || rotated(end_entity, intermediates, p.as_ref(), None, now)
            }
        };
        if ok {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rejected())
        }
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(tls12_refused())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        SCHEMES.to_vec()
    }
}

/// Kiểm chứng thư máy chủ: đúng một vân tay đã ghim, bỏ qua tên máy (gọi theo IP, chứng thư không có SAN).
struct PinnedServerVerifier {
    /// `None` = so mã số (chưa biết vân tay bên kia; xác thực bằng mã 6 chữ số).
    expected: Option<String>,
    /// Có ⇒ nhận lời thay khoá hợp lệ từ `expected` (ADR-0010); `None` ⇒ chỉ đúng vân tay đã ghim.
    pins: Option<Arc<dyn PeerPins>>,
    algs: WebPkiSupportedAlgorithms,
}

impl fmt::Debug for PinnedServerVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PinnedServerVerifier")
            .field(&self.expected)
            .finish()
    }
}

impl ServerCertVerifier for PinnedServerVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let ok = match (&self.expected, &self.pins) {
            (None, _) => true,
            (Some(e), pins) => {
                *e == fingerprint_of(end_entity)
                    || pins.as_ref().is_some_and(|p| {
                        rotated(end_entity, intermediates, p.as_ref(), Some(e), now)
                    })
            }
        };
        if ok {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rejected())
        }
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(tls12_refused())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        SCHEMES.to_vec()
    }
}

/// Không phát vé nối lại phiên: mọi kết nối phải qua kiểm ghim đầy đủ.
#[derive(Debug)]
struct NoTickets;

impl ProducesTickets for NoTickets {
    fn enabled(&self) -> bool {
        false
    }
    fn lifetime(&self) -> u32 {
        0
    }
    fn encrypt(&self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn decrypt(&self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// Cấu hình máy chủ: TLS 1.3, ALPN `tsulink/1`, chỉ nhận máy khách đã ghép đôi.
pub fn server_config(
    identity: &DeviceIdentity,
    pins: Arc<dyn PeerPins>,
) -> Result<Arc<ServerConfig>, Error> {
    build_server(identity, Some(pins), ALPN)
}

/// Cấu hình máy chủ của phiên ghép đôi: nhận mọi chứng thư máy khách, ALPN [`ALPN_PAIR`].
pub(crate) fn pairing_server_config(identity: &DeviceIdentity) -> Result<Arc<ServerConfig>, Error> {
    build_server(identity, None, ALPN_PAIR)
}

fn build_server(
    identity: &DeviceIdentity,
    pins: Option<Arc<dyn PeerPins>>,
    alpn: &[u8],
) -> Result<Arc<ServerConfig>, Error> {
    build_server_with(provider(), identity, pins, alpn)
}

fn build_server_with(
    provider: Arc<CryptoProvider>,
    identity: &DeviceIdentity,
    pins: Option<Arc<dyn PeerPins>>,
    alpn: &[u8],
) -> Result<Arc<ServerConfig>, Error> {
    let verifier = Arc::new(PinnedClientVerifier {
        pins,
        algs: algorithms(),
    });
    let mut cfg = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(tls_err)?
        .with_client_cert_verifier(verifier)
        .with_single_cert(cert_chain(identity), key_der(identity))
        .map_err(|_| Error::Identity)?;
    cfg.alpn_protocols = vec![alpn.to_vec()];
    cfg.session_storage = Arc::new(NoServerSessionStorage {});
    cfg.ticketer = Arc::new(NoTickets);
    cfg.send_tls13_tickets = 0;
    cfg.max_early_data_size = 0;
    Ok(Arc::new(cfg))
}

/// Cấu hình máy khách: TLS 1.3, ALPN `tsulink/1`, gửi chứng thư của mình, chỉ nhận máy chủ có đúng `expected_fp`.
pub fn client_config(
    identity: &DeviceIdentity,
    expected_fp: &str,
) -> Result<Arc<ClientConfig>, Error> {
    if !crate::is_valid_fingerprint(expected_fp) {
        return Err(Error::BadFingerprint);
    }
    build_client(identity, Some(expected_fp.to_owned()), None, ALPN)
}

/// Như [`client_config`], thêm nhận lời thay khoá hợp lệ của `expected_fp` (ADR-0010) theo bộ ghim `pins`.
pub fn client_config_rotating(
    identity: &DeviceIdentity,
    expected_fp: &str,
    pins: Arc<dyn PeerPins>,
) -> Result<Arc<ClientConfig>, Error> {
    if !crate::is_valid_fingerprint(expected_fp) {
        return Err(Error::BadFingerprint);
    }
    build_client(identity, Some(expected_fp.to_owned()), Some(pins), ALPN)
}

/// Cấu hình máy khách của phiên ghép đôi: ghim `expected` (mã QR) hoặc nhận mọi máy chủ (`None`, so mã số).
pub(crate) fn pairing_client_config(
    identity: &DeviceIdentity,
    expected: Option<&str>,
) -> Result<Arc<ClientConfig>, Error> {
    if expected.is_some_and(|e| !crate::is_valid_fingerprint(e)) {
        return Err(Error::BadFingerprint);
    }
    build_client(identity, expected.map(str::to_owned), None, ALPN_PAIR)
}

fn build_client(
    identity: &DeviceIdentity,
    expected: Option<String>,
    pins: Option<Arc<dyn PeerPins>>,
    alpn: &[u8],
) -> Result<Arc<ClientConfig>, Error> {
    build_client_with(provider(), identity, expected, pins, alpn)
}

fn build_client_with(
    provider: Arc<CryptoProvider>,
    identity: &DeviceIdentity,
    expected: Option<String>,
    pins: Option<Arc<dyn PeerPins>>,
    alpn: &[u8],
) -> Result<Arc<ClientConfig>, Error> {
    let verifier = Arc::new(PinnedServerVerifier {
        expected,
        pins,
        algs: algorithms(),
    });
    let mut cfg = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(tls_err)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(cert_chain(identity), key_der(identity))
        .map_err(|_| Error::Identity)?;
    cfg.alpn_protocols = vec![alpn.to_vec()];
    cfg.resumption = rustls::client::Resumption::disabled();
    cfg.enable_early_data = false;
    Ok(Arc::new(cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LOCAL_SYNC.md` v1.2.0: vân tay đầu cuối ĐÃ ghim ⇒ không phân tích chứng thư thứ hai - hỏng vẫn nối; chưa ghim ⇒ từ chối.
    #[test]
    fn da_ghim_bo_qua_chung_thu_thu_hai_hong() {
        let a0 = DeviceIdentity::generate().unwrap();
        let a1 = a0.rotate().unwrap();
        let ee = CertificateDer::from(a1.end_entity_der().to_vec());
        let junk = [
            CertificateDer::from(vec![0x30, 0x80, 0xde, 0xad]),
            CertificateDer::from(vec![0u8; crate::rotation::MAX_ROTATION_CERT_LEN + 1]),
        ];
        let now = UnixTime::now();
        let name = ServerName::try_from("127.0.0.1").unwrap();
        for pinned in [true, false] {
            let pins: Arc<dyn PeerPins> = Arc::new(PinSet::new(if pinned {
                vec![a1.fingerprint().to_owned()]
            } else {
                vec![a0.fingerprint().to_owned()]
            }));
            let client = PinnedClientVerifier {
                pins: Some(pins.clone()),
                algs: algorithms(),
            };
            let server = PinnedServerVerifier {
                expected: Some(
                    if pinned {
                        a1.fingerprint()
                    } else {
                        a0.fingerprint()
                    }
                    .to_owned(),
                ),
                pins: Some(pins),
                algs: algorithms(),
            };
            for j in &junk {
                let others = std::slice::from_ref(j);
                assert_eq!(client.verify_client_cert(&ee, others, now).is_ok(), pinned);
                assert_eq!(
                    server
                        .verify_server_cert(&ee, others, &name, &[], now)
                        .is_ok(),
                    pinned
                );
            }
        }
    }

    #[test]
    fn bo_ghim_bo_qua_van_tay_sai_khuon() {
        let fp = "A".repeat(64);
        let set = PinSet::new([fp.clone(), "abc".into(), "a".repeat(64)]);
        assert!(set.is_paired(&fp));
        assert!(!set.is_paired("abc"));
        assert!(!set.is_paired(&"a".repeat(64)));
        assert!(set.remove(&fp));
        assert!(!set.is_paired(&fp));
    }

    #[test]
    fn cau_hinh_chi_tls13_va_alpn() {
        let id = DeviceIdentity::generate().unwrap();
        let s = server_config(&id, Arc::new(PinSet::default())).unwrap();
        assert_eq!(s.alpn_protocols, vec![ALPN.to_vec()]);
        assert_eq!(s.send_tls13_tickets, 0);
        let c = client_config(&id, id.fingerprint()).unwrap();
        assert_eq!(c.alpn_protocols, vec![ALPN.to_vec()]);
        assert_eq!(
            client_config(&id, "khong-phai-van-tay").unwrap_err(),
            Error::BadFingerprint
        );
    }

    /// Bắt tay trong bộ nhớ; trả nhóm khoá hai bên thấy (phải trùng).
    fn bat_tay(c: Arc<ClientConfig>, s: Arc<ServerConfig>) -> rustls::NamedGroup {
        use rustls::{ClientConnection, ServerConnection};
        let ip = ServerName::IpAddress(std::net::Ipv4Addr::new(192, 168, 1, 2).into());
        let mut cc = ClientConnection::new(c, ip).unwrap();
        let mut sc = ServerConnection::new(s).unwrap();
        let mut buf = Vec::new();
        while cc.is_handshaking() || sc.is_handshaking() {
            buf.clear();
            while cc.wants_write() {
                cc.write_tls(&mut buf).unwrap();
            }
            if !buf.is_empty() {
                sc.read_tls(&mut &buf[..]).unwrap();
                sc.process_new_packets().unwrap();
            }
            buf.clear();
            while sc.wants_write() {
                sc.write_tls(&mut buf).unwrap();
            }
            if !buf.is_empty() {
                cc.read_tls(&mut &buf[..]).unwrap();
                cc.process_new_packets().unwrap();
            }
        }
        let g = cc.negotiated_key_exchange_group().unwrap().name();
        assert_eq!(
            Some(g),
            sc.negotiated_key_exchange_group().map(|k| k.name())
        );
        g
    }

    /// Nhà cung cấp kiểu bản cũ (<= 0.12, ring): chỉ nhóm cổ điển, X25519 đầu.
    fn ncc_ban_cu() -> Arc<CryptoProvider> {
        use rustls::crypto::aws_lc_rs::kx_group;
        let mut p = rustls::crypto::aws_lc_rs::default_provider();
        p.kx_groups = vec![kx_group::X25519, kx_group::SECP256R1, kx_group::SECP384R1];
        Arc::new(p)
    }

    #[test]
    fn hai_ban_moi_thuong_luong_nhom_lai_hau_luong_tu() {
        let a = DeviceIdentity::generate().unwrap();
        let b = DeviceIdentity::generate().unwrap();
        let s = server_config(&a, Arc::new(PinSet::new([b.fingerprint()]))).unwrap();
        let c = client_config(&b, a.fingerprint()).unwrap();
        assert_eq!(bat_tay(c, s), rustls::NamedGroup::X25519MLKEM768);
        let sp = pairing_server_config(&a).unwrap();
        let cp = pairing_client_config(&b, None).unwrap();
        assert_eq!(bat_tay(cp, sp), rustls::NamedGroup::X25519MLKEM768);
    }

    #[test]
    fn noi_duoc_voi_ban_cu_chi_co_nhom_co_dien() {
        let a = DeviceIdentity::generate().unwrap();
        let b = DeviceIdentity::generate().unwrap();
        // Máy chủ mới, máy khách cũ.
        let s = server_config(&a, Arc::new(PinSet::new([b.fingerprint()]))).unwrap();
        let c =
            build_client_with(ncc_ban_cu(), &b, Some(a.fingerprint().into()), None, ALPN).unwrap();
        assert_eq!(bat_tay(c, s), rustls::NamedGroup::X25519);
        // Máy chủ cũ, máy khách mới: máy khách gửi sẵn key share X25519 nên không cần HRR.
        let pins: Arc<dyn PeerPins> = Arc::new(PinSet::new([a.fingerprint()]));
        let s = build_server_with(ncc_ban_cu(), &b, Some(pins), ALPN).unwrap();
        let c = client_config(&a, b.fingerprint()).unwrap();
        assert_eq!(bat_tay(c, s), rustls::NamedGroup::X25519);
    }

    #[test]
    fn nhom_khoa_ghim_tuong_minh() {
        let names: Vec<_> = kx_groups().iter().map(|g| g.name()).collect();
        assert_eq!(
            names,
            [
                rustls::NamedGroup::X25519MLKEM768,
                rustls::NamedGroup::X25519
            ]
        );
    }
}
