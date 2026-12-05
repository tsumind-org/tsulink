//! Mạng xấu (phiếu DP-0007 N3): phiên đứt ở mọi điểm, gói tin vụn và chậm, đầy đĩa giữa phiên, đồng hồ lệch.
//!
//! Bất biến chung: không trường hợp nào mất dữ liệu cục bộ đã có, không treo, không để tệp nửa vời ở chỗ đích; lượt
//! đồng bộ sạch sau đó luôn đưa hai máy về cùng một trạng thái.

use super::table::{Cursor, InMemoryRowStore, Replica, Row, RowStore};
use super::tests::{CFG, CutAfter, FP_A, FP_B, NOW, TmpDir, doc_text, random_bytes};
use super::*;
use crate::sync::hlc::{Hlc, MAX_DRIFT_MS};
use automerge::ROOT;
use automerge::transaction::Transactable;
use serde_json::json;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{DuplexStream, ReadBuf};

const B_ROWS: usize = 40;
const LIMIT: Duration = Duration::from_secs(30);

/// Kho bản ghi "đầy đĩa": sau `left` lần ghi thì mọi lần ghi (bản ghi + con trỏ) báo lỗi I/O.
#[derive(Debug)]
struct FullDisk {
    inner: InMemoryRowStore,
    left: AtomicUsize,
}

impl FullDisk {
    fn new() -> Self {
        Self {
            inner: InMemoryRowStore::new().unwrap(),
            left: AtomicUsize::new(usize::MAX),
        }
    }
    fn take(&self) -> Result<(), Error> {
        self.left
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .map(|_| ())
            .map_err(|_| Error::Io(std::io::ErrorKind::StorageFull))
    }
}

impl RowStore for FullDisk {
    fn log_id(&self) -> String {
        self.inner.log_id()
    }
    fn get(&self, table: &str, key: &str) -> Option<Row> {
        self.inner.get(table, key)
    }
    fn put(&self, row: Row) -> Result<u64, Error> {
        self.take()?;
        self.inner.put(row)
    }
    fn changes_after(&self, after: u64, limit: usize) -> Vec<(u64, Row)> {
        self.inner.changes_after(after, limit)
    }
    fn max_hlc(&self) -> Option<Hlc> {
        self.inner.max_hlc()
    }
    fn cursor(&self, peer: &str) -> Option<Cursor> {
        self.inner.cursor(peer)
    }
    fn set_cursor(&self, peer: &str, cursor: Cursor) -> Result<(), Error> {
        self.take()?;
        self.inner.set_cursor(peer, cursor)
    }
    fn purge_tombstones(&self, before_ms: u64) -> Result<usize, Error> {
        self.inner.purge_tombstones(before_ms)
    }
}

/// Luồng chia mỗi lần ghi thành mẩu 1-7 byte và cứ vài lần lại "chưa sẵn sàng" (gói vụn, mạng chậm, mất gói được
/// TCP gửi lại).
struct Trickle<S> {
    inner: S,
    n: usize,
}

impl<S: AsyncRead + Unpin> AsyncRead for Trickle<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Trickle<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.n = self.n.wrapping_mul(31).wrapping_add(7);
        if self.n.is_multiple_of(5) {
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        let k = buf.len().min(1 + self.n % 7);
        Pin::new(&mut self.inner).poll_write(cx, &buf[..k])
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Một máy trong test: bản ghi, tài liệu, thư mục tệp.
struct Side {
    replica: Replica<FullDisk>,
    docs: BTreeMap<String, AutoCommit>,
}

/// Hai máy với đủ loại dữ liệu: bản ghi xung đột + riêng, tài liệu riêng + chung sửa hai bên, B có một tệp 2+ khối A
/// cần. Trả (A, B, thân tệp, BLAKE3, đường dẫn đích ở A).
struct World {
    a: Side,
    b: Side,
    body: Vec<u8>,
    hash: String,
    src: PathBuf,
    dest: PathBuf,
    _dir: TmpDir,
}

fn world() -> World {
    let dir = TmpDir::new();
    let body = random_bytes(2 * file::CHUNK_SIZE + 4321);
    let hash = file::hash_hex(&body);
    let src = dir.0.join("nguon.bin");
    std::fs::write(&src, &body).unwrap();
    let dest = dir.0.join("dich.bin");

    let a = Replica::new(FP_A, FullDisk::new());
    let b = Replica::new(FP_B, FullDisk::new());
    a.write("chi", "1", json!(100), NOW - 2000).unwrap();
    a.write("chi", "a-rieng", json!("A"), NOW - 2000).unwrap();
    b.write("chi", "1", json!(250), NOW - 1000).unwrap();
    for i in 0..B_ROWS {
        b.write(
            "chi",
            &format!("b-{i:03}"),
            json!({"i": i, "anh": hash}),
            NOW - 900,
        )
        .unwrap();
    }

    // Actor cố định: số byte của phiên phải giống hệt giữa các `world()` (test cắt ở byte cuối so với phiên đo mẫu);
    // actor ngẫu nhiên làm khối nén của Automerge lệch vài byte ⇒ test chập chờn (lộ ra ở N4).
    let actor = |n: u8| automerge::ActorId::from([n; 16]);
    let mut chung = AutoCommit::new().with_actor(actor(1));
    chung.put(ROOT, "goc", "chung").unwrap();
    let mut chung_b = chung.fork().with_actor(actor(2));
    chung.put(ROOT, "tu_a", "A").unwrap();
    chung_b.put(ROOT, "tu_b", "B").unwrap();
    let mut doc_a = AutoCommit::new().with_actor(actor(3));
    doc_a.put(ROOT, "ghi_chu", "rieng A").unwrap();
    let mut doc_b = AutoCommit::new().with_actor(actor(4));
    doc_b.put(ROOT, "ghi_chu", "rieng B").unwrap();

    World {
        a: Side {
            replica: a,
            docs: BTreeMap::from([("chung".into(), chung), ("doc-a".into(), doc_a)]),
        },
        b: Side {
            replica: b,
            docs: BTreeMap::from([("chung".into(), chung_b), ("doc-b".into(), doc_b)]),
        },
        body,
        hash,
        src,
        dest,
        _dir: dir,
    }
}

/// Một phiên A (gọi) ↔ B (nghe) qua `wrap_a`/`wrap_b`; trả kết quả hai bên. Hết `LIMIT` ⇒ test hỏng (treo).
async fn session<SA, SB>(
    w: &mut World,
    wrap_a: impl FnOnce(DuplexStream) -> SA,
    wrap_b: impl FnOnce(DuplexStream) -> SB,
    now_a: u64,
) -> (Result<SyncReport, Error>, Result<SyncReport, Error>)
where
    SA: AsyncRead + AsyncWrite + Unpin,
    SB: AsyncRead + AsyncWrite + Unpin,
{
    let (x, y) = tokio::io::duplex(1 << 20);
    let (mut x, mut y) = (wrap_a(x), wrap_b(y));
    let src = w.src.clone();
    let hash = w.hash.clone();
    let files_b = move |h: &str| (h == hash).then(|| src.clone());
    let files_a = |_: &str| None;
    let (a, b) = (&mut w.a, &mut w.b);
    let fa = async {
        let r = run(
            &mut x,
            Role::Initiator,
            &CFG(),
            FP_B,
            SyncData {
                replica: &a.replica,
                docs: &mut a.docs,
                files: &files_a,
                wanted: vec![(w.hash.clone(), w.dest.clone())],
                access: Access::ReadWrite,
            },
            now_a,
            &mut |_, _, _| {},
        )
        .await;
        drop(x);
        r
    };
    let fb = async {
        let r = run(
            &mut y,
            Role::Responder,
            &CFG(),
            FP_A,
            SyncData {
                replica: &b.replica,
                docs: &mut b.docs,
                files: &files_b,
                wanted: vec![],
                access: Access::ReadWrite,
            },
            NOW,
            &mut |_, _, _| {},
        )
        .await;
        drop(y);
        r
    };
    tokio::time::timeout(LIMIT, async { tokio::join!(fa, fb) })
        .await
        .expect("phiên đồng bộ bị treo")
}

fn plain(s: DuplexStream) -> DuplexStream {
    s
}

/// Dữ liệu cục bộ còn nguyên sau một phiên hỏng: không mất gì đã có, LWW không lùi, tệp đích hoặc chưa có hoặc đủ.
fn assert_local_intact(w: &World) {
    let (a, b) = (&w.a.replica, &w.b.replica);
    assert_eq!(a.read("chi", "a-rieng"), Some(json!("A")));
    assert!(matches!(a.read("chi", "1"), Some(v) if v == json!(100) || v == json!(250)));
    assert_eq!(b.read("chi", "1"), Some(json!(250)));
    for i in 0..B_ROWS {
        assert!(b.read("chi", &format!("b-{i:03}")).is_some());
    }
    assert_eq!(
        doc_text(&w.a.docs["doc-a"], "ghi_chu").as_deref(),
        Some("rieng A")
    );
    assert_eq!(
        doc_text(&w.b.docs["doc-b"], "ghi_chu").as_deref(),
        Some("rieng B")
    );
    assert_eq!(doc_text(&w.a.docs["chung"], "tu_a").as_deref(), Some("A"));
    assert_eq!(doc_text(&w.b.docs["chung"], "tu_b").as_deref(), Some("B"));
    if w.dest.exists() {
        assert_eq!(std::fs::read(&w.dest).unwrap(), w.body, "tệp đích nửa vời");
    }
}

/// Sau phiên sạch: hai máy giống nhau và đủ.
fn assert_converged(w: &World) {
    let (a, b) = (&w.a.replica, &w.b.replica);
    let all = |r: &Replica<FullDisk>| -> Vec<Row> {
        let mut v: Vec<Row> = r
            .store()
            .changes_after(0, usize::MAX)
            .into_iter()
            .map(|(_, r)| r)
            .collect();
        v.sort_by(|x, y| x.key.cmp(&y.key));
        v
    };
    assert_eq!(all(a), all(b));
    assert_eq!(all(a).len(), B_ROWS + 2);
    assert_eq!(a.read("chi", "1"), Some(json!(250)));
    for d in ["chung", "doc-a", "doc-b"] {
        let heads = |x: &AutoCommit| {
            let mut h = x.clone().get_heads();
            h.sort();
            h
        };
        assert_eq!(
            w.a.docs.get(d).map(heads),
            w.b.docs.get(d).map(heads),
            "tài liệu {d} chưa hội tụ"
        );
    }
    let chung = &w.a.docs["chung"];
    assert_eq!(doc_text(chung, "tu_a").as_deref(), Some("A"));
    assert_eq!(doc_text(chung, "tu_b").as_deref(), Some("B"));
    assert_eq!(std::fs::read(&w.dest).unwrap(), w.body);
    assert!(!w.dest.with_extension("bin.tsulink-part").exists());
}

/// Số byte mỗi bên ghi trong một phiên sạch (phiên đó cũng phải hội tụ).
async fn bytes_of_clean_session() -> (usize, usize) {
    let mut w = world();
    let ca = std::sync::Arc::new(AtomicUsize::new(0));
    let cb = std::sync::Arc::new(AtomicUsize::new(0));
    let (ca2, cb2) = (ca.clone(), cb.clone());
    let (ra, rb) = session(
        &mut w,
        move |s| Count { inner: s, n: ca2 },
        move |s| Count { inner: s, n: cb2 },
        NOW,
    )
    .await;
    ra.unwrap();
    rb.unwrap();
    assert_converged(&w);
    (ca.load(Ordering::SeqCst), cb.load(Ordering::SeqCst))
}

/// Luồng đếm số byte đã ghi.
struct Count<S> {
    inner: S,
    n: std::sync::Arc<AtomicUsize>,
}

impl<S: AsyncRead + Unpin> AsyncRead for Count<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Count<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let r = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(k)) = r {
            self.n.fetch_add(k, Ordering::SeqCst);
        }
        r
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Các điểm cắt: vài byte đầu (giữa bắt tay/khung đầu), rồi rải đều tới hết phiên.
fn cut_points(total: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..8).collect();
    v.extend((1..48).map(|i| total * i / 48));
    v.extend([total.saturating_sub(1), total]);
    v.sort_unstable();
    v.dedup();
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn phien_dut_o_moi_diem_khong_mat_du_lieu_luot_sau_du() {
    let (total_a, total_b) = bytes_of_clean_session().await;
    assert!(total_b > 2 * file::CHUNK_SIZE, "B gửi cả tệp: {total_b}");
    for (side, total) in [("A", total_a), ("B", total_b)] {
        for cut in cut_points(total) {
            let mut w = world();
            let (ra, rb) = if side == "A" {
                session(
                    &mut w,
                    |s| CutAfter {
                        inner: s,
                        left: cut,
                    },
                    plain,
                    NOW,
                )
                .await
            } else {
                session(
                    &mut w,
                    plain,
                    |s| CutAfter {
                        inner: s,
                        left: cut,
                    },
                    NOW,
                )
                .await
            };
            if cut < total {
                assert!(
                    ra.is_err() || rb.is_err(),
                    "cắt {side} ở {cut}/{total} mà hai bên đều báo xong"
                );
            }
            assert_local_intact(&w);
            // Lượt sau sạch: đủ và giống nhau.
            let (ra, rb) = session(&mut w, plain, plain, NOW).await;
            ra.unwrap_or_else(|e| panic!("lượt sau (cắt {side} ở {cut}): {e:?}"));
            rb.unwrap();
            assert_converged(&w);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn goi_tin_vun_va_cham_van_dong_bo_du() {
    let mut w = world();
    let (ra, rb) = session(
        &mut w,
        |s| Trickle { inner: s, n: 1 },
        |s| Trickle { inner: s, n: 3 },
        NOW,
    )
    .await;
    let rep = ra.unwrap();
    rb.unwrap();
    assert_eq!(rep.received, vec![w.hash.clone()]);
    assert_converged(&w);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn day_dia_giua_phien_khong_mat_du_lieu_giai_phong_thi_dong_bo_tiep() {
    for budget in [0, 1, 2, 5, 17, B_ROWS] {
        let mut w = world();
        w.a.replica.store().left.store(budget, Ordering::SeqCst);
        let before = w.a.replica.store().changes_after(0, usize::MAX);
        let (ra, _) = session(&mut w, plain, plain, NOW).await;
        assert!(
            matches!(ra, Err(Error::Io(std::io::ErrorKind::StorageFull))),
            "ngân sách {budget}: {ra:?}"
        );
        assert_local_intact(&w);
        // Phiên bản đã có trước phiên vẫn còn hoặc bị phiên bản mới hơn thay (không mất).
        for (_, r) in before {
            let now = w.a.replica.store().get(&r.table, &r.key).unwrap();
            assert!(now.hlc >= r.hlc);
        }
        // Con trỏ không vượt quá phần đã gộp thật.
        if let Some(c) = w.a.replica.store().cursor(FP_B) {
            let got = w.a.replica.store().changes_after(0, usize::MAX).len();
            assert!(
                c.seq as usize <= got + 1,
                "con trỏ {} > đã gộp {got}",
                c.seq
            );
        }
        // Giải phóng đĩa ⇒ đồng bộ tiếp, không nhân đôi.
        w.a.replica.store().left.store(usize::MAX, Ordering::SeqCst);
        let (ra, rb) = session(&mut w, plain, plain, NOW).await;
        ra.unwrap();
        rb.unwrap();
        assert_converged(&w);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dong_ho_lech_qua_nguong_dung_phien_khong_hong_du_lieu() {
    let mut w = world();
    // Đồng hồ của B nhanh 2 giờ: bản sửa mới của B mang mốc tương lai.
    let ahead = NOW + 2 * MAX_DRIFT_MS;
    w.b.replica
        .write("chi", "tuong-lai", json!(1), ahead)
        .unwrap();
    let (ra, _) = session(&mut w, plain, plain, NOW).await;
    assert_eq!(ra.unwrap_err(), Error::ClockSkew);
    assert_local_intact(&w);
    assert_eq!(w.a.replica.read("chi", "tuong-lai"), None);
    // Lặp lại vẫn từ chối, không hỏng gì.
    let (ra, _) = session(&mut w, plain, plain, NOW).await;
    assert_eq!(ra.unwrap_err(), Error::ClockSkew);
    assert_local_intact(&w);
    // Người dùng đã chỉnh giờ B về đúng (B chạy ở NOW); khi đồng hồ A tới mốc đó thì đồng bộ đủ - B nhận lại chính
    // phiên bản tương lai của nó mà không bị kẹt `ClockSkew` - và lần sửa sau của A vẫn thắng.
    let (ra, rb) = session(&mut w, plain, plain, ahead).await;
    ra.unwrap();
    rb.unwrap();
    assert_eq!(w.a.replica.read("chi", "tuong-lai"), Some(json!(1)));
    let h =
        w.a.replica
            .write("chi", "tuong-lai", json!(2), NOW)
            .unwrap();
    assert!(h.ms >= ahead);
}
