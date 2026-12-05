//! Bộ đo hiệu năng TsuLink (phiếu DP-0007 N4): hai thiết bị trong cùng tiến trình, nối qua địa chỉ mạng nội bộ của máy
//! chạy (loopback bị luật L1 chặn - đúng như app thật). Đo trên đường thật của [`Node`]: TLS 1.3 mTLS, nhóm khoá lai,
//! kho trên đĩa.
//!
//! ```text
//! cargo run --release -p tsulink --example do_hieu_nang -- [--ban-ghi 100000] [--tep-mib 1024] [--lan-bat-tay 20]
//!     [--ghi-le 1000] [--thu-muc target/do-hieu-nang] [--ma-hoa] [--json <tệp>]
//! ```
//!
//! Đo: thời gian bắt tay (một lượt đồng bộ rỗng: TCP + TLS + bắt tay ứng dụng), tốc độ `Node::write` (`--ghi-le` bản
//! ghi, mỗi bản ghi một `fsync`), đồng bộ `--ban-ghi` bản ghi (phần sau `--ghi-le` nạp theo lô `RowStore::put_many`),
//! nhập và đồng bộ tệp `--tep-mib` MiB, heap đỉnh từng bước (bộ cấp phát đếm) và RAM thường trú đỉnh của tiến trình
//! (Linux `VmHWM`). Mốc lưu ở `bench/` (xem `bench/README.md`).

use std::alloc::{GlobalAlloc, Layout, System};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tsulink::identity::DeviceIdentity;
use tsulink::node::{Node, NodeConfig, local_ips};
use tsulink::sync::hlc::Hlc;
use tsulink::sync::table::Row;

// ---- Bộ cấp phát đếm heap đỉnh ----

struct Dem;
static DANG_DUNG: AtomicUsize = AtomicUsize::new(0);
static DINH: AtomicUsize = AtomicUsize::new(0);

// SAFETY: chỉ chuyển tiếp nguyên vẹn sang `System`, thêm phép đếm nguyên tử.
unsafe impl GlobalAlloc for Dem {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        // SAFETY: cùng hợp đồng với `GlobalAlloc::alloc`.
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            let n = DANG_DUNG.fetch_add(l.size(), Ordering::Relaxed) + l.size();
            DINH.fetch_max(n, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: cùng hợp đồng với `GlobalAlloc::dealloc`.
        unsafe { System.dealloc(p, l) };
        DANG_DUNG.fetch_sub(l.size(), Ordering::Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, moi: usize) -> *mut u8 {
        // SAFETY: cùng hợp đồng với `GlobalAlloc::realloc`.
        let q = unsafe { System.realloc(p, l, moi) };
        if !q.is_null() {
            if moi >= l.size() {
                let n = DANG_DUNG.fetch_add(moi - l.size(), Ordering::Relaxed) + moi - l.size();
                DINH.fetch_max(n, Ordering::Relaxed);
            } else {
                DANG_DUNG.fetch_sub(l.size() - moi, Ordering::Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static CAP_PHAT: Dem = Dem;

/// Đặt lại heap đỉnh về mức đang dùng; trả mức đang dùng (nền của bước).
fn dat_lai_dinh() -> usize {
    let n = DANG_DUNG.load(Ordering::Relaxed);
    DINH.store(n, Ordering::Relaxed);
    n
}

/// Heap đỉnh tăng thêm so với nền (MiB).
fn dinh_tang_mib(nen: usize) -> f64 {
    DINH.load(Ordering::Relaxed).saturating_sub(nen) as f64 / 1048576.0
}

/// RAM thường trú đỉnh của tiến trình (MiB) - Linux; nơi khác trả `None`.
fn vm_hwm_mib() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let dong = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = dong.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

// ---- Tham số ----

struct ThamSo {
    ban_ghi: usize,
    tep_mib: usize,
    lan_bat_tay: usize,
    ghi_le: usize,
    thu_muc: PathBuf,
    ma_hoa: bool,
    json: Option<PathBuf>,
}

fn doc_tham_so() -> ThamSo {
    let mut t = ThamSo {
        ban_ghi: 100_000,
        tep_mib: 1024,
        lan_bat_tay: 20,
        ghi_le: 1000,
        thu_muc: PathBuf::from("target/do-hieu-nang"),
        ma_hoa: false,
        json: None,
    };
    let mut a = std::env::args().skip(1);
    while let Some(k) = a.next() {
        let mut v = || a.next().unwrap_or_else(|| panic!("{k} thiếu giá trị"));
        match k.as_str() {
            "--ban-ghi" => t.ban_ghi = v().parse().expect("--ban-ghi"),
            "--tep-mib" => t.tep_mib = v().parse().expect("--tep-mib"),
            "--lan-bat-tay" => t.lan_bat_tay = v().parse().expect("--lan-bat-tay"),
            "--ghi-le" => t.ghi_le = v().parse().expect("--ghi-le"),
            "--thu-muc" => t.thu_muc = v().into(),
            "--json" => t.json = Some(v().into()),
            "--ma-hoa" => t.ma_hoa = true,
            _ => panic!("tham số lạ: {k}"),
        }
    }
    t
}

// ---- Dựng hai máy ----

fn mo_may(dir: &Path, alias: &str, ma_hoa: bool) -> Arc<Node> {
    std::fs::create_dir_all(dir).unwrap();
    let id = DeviceIdentity::generate().unwrap();
    let cfg = NodeConfig {
        data_dir: dir.join("data"),
        app: "do-hieu-nang".into(),
        alias: alias.into(),
        schema_version: 1,
    };
    if ma_hoa {
        let k = tsulink::vault::StorageKey::generate().unwrap();
        Node::open_encrypted(cfg, &k, id.cert_der(), id.key_pkcs8_der()).unwrap()
    } else {
        Node::open(cfg, id.cert_der(), id.key_pkcs8_der()).unwrap()
    }
}

async fn ghep_doi(a: &Arc<Node>, b: &Arc<Node>, ip: IpAddr) {
    let host = a.pairing_host(0).await.unwrap();
    let uri = host.qr_uri(vec![ip]).await.unwrap();
    let h = host.clone();
    let acc = tokio::spawn(async move { h.accept_qr(None).await });
    b.join_qr(uri, None).await.unwrap();
    acc.await.unwrap().unwrap();
}

/// `b` gọi đồng bộ tới `a` (a nghe), xin tệp `wanted`. Trả thời gian và số bản ghi `b` nhận.
async fn dong_bo(
    a: &Arc<Node>,
    b: &Arc<Node>,
    ip: IpAddr,
    wanted: Vec<String>,
) -> (Duration, usize) {
    let l = a.listen(0).await.unwrap();
    let port = l.port().await.unwrap();
    let srv = tokio::spawn(async move { l.serve_one(vec![], None, None).await });
    let t0 = Instant::now();
    let rep = b
        .sync_with(
            a.fingerprint().to_owned(),
            SocketAddr::new(ip, port),
            wanted,
            None,
            None,
        )
        .await
        .unwrap();
    let dt = t0.elapsed();
    srv.await.unwrap().unwrap();
    (dt, rep.rows)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn phan_vi(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Ghi tệp thử giả ngẫu nhiên (không nén được) theo khối 1 MiB.
fn tao_tep(p: &Path, mib: usize) {
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(p).unwrap());
    let mut khoi = vec![0u8; 1 << 20];
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..mib {
        for c in khoi.chunks_exact_mut(8) {
            // xorshift64*: đủ ngẫu nhiên để không nén được, tất định để lần đo lặp lại được.
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            c.copy_from_slice(&x.wrapping_mul(0x2545_F491_4F6C_DD1D).to_le_bytes());
        }
        f.write_all(&khoi).unwrap();
    }
    f.into_inner().unwrap().sync_all().unwrap();
}

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let t = doc_tham_so();
    let Some(ip) = local_ips().into_iter().find(IpAddr::is_ipv4) else {
        eprintln!("bỏ qua: máy không có địa chỉ IPv4 mạng nội bộ");
        return;
    };
    let goc = t.thu_muc.join(format!("lan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&goc);
    let (a, b) = (
        mo_may(&goc.join("a"), "Máy A", t.ma_hoa),
        mo_may(&goc.join("b"), "Máy B", t.ma_hoa),
    );
    ghep_doi(&a, &b, ip).await;
    let mut kq = serde_json::Map::new();
    let mut ghi = |k: &str, v: serde_json::Value| {
        eprintln!("{k:<28} {v}");
        kq.insert(k.into(), v);
    };

    // 1. Bắt tay: lượt đồng bộ rỗng (kết nối TCP + TLS 1.3 mTLS nhóm khoá lai + Hello + trao đổi rỗng).
    dong_bo(&a, &b, ip, vec![]).await; // khởi động nóng
    let nen = dat_lai_dinh();
    let mut v: Vec<f64> = Vec::new();
    for _ in 0..t.lan_bat_tay {
        v.push(ms(dong_bo(&a, &b, ip, vec![]).await.0));
    }
    ghi("bat_tay_trung_vi_ms", phan_vi(&mut v, 0.5).into());
    ghi("bat_tay_p90_ms", phan_vi(&mut v, 0.9).into());
    ghi("bat_tay_heap_dinh_mib", dinh_tang_mib(nen).into());

    // 2. Bản ghi: A ghi N bản ghi, B kéo về. `Node::write` `fsync` từng bản ghi (bền vững trước khi trả - đúng hợp đồng)
    // ⇒ chỉ đo tốc độ của nó trên `--ghi-le` bản ghi đầu; phần còn lại nạp theo lô qua `RowStore::put_many` để đo đồng bộ.
    let gia_tri = |i: usize| serde_json::json!({"so_tien": i * 1000, "ghi_chu": format!("khoản chi số {i}"), "nhom": i % 17});
    let le = t.ghi_le.min(t.ban_ghi);
    let nen = dat_lai_dinh();
    let t0 = Instant::now();
    for i in 0..le {
        a.write("chi", &format!("{i:08}"), gia_tri(i)).unwrap();
    }
    let dt = t0.elapsed();
    if le > 0 {
        ghi(
            "ghi_le_moi_giay",
            (le as f64 / dt.as_secs_f64()).round().into(),
        );
        ghi("ghi_le_heap_dinh_mib", dinh_tang_mib(nen).into());
    }
    let nen = dat_lai_dinh();
    let t0 = Instant::now();
    let ms0 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let fp = a.fingerprint().to_owned();
    let mut i = le;
    while i < t.ban_ghi {
        let het = (i + 512).min(t.ban_ghi);
        let lo = (i..het)
            .map(|i| Row {
                table: "chi".into(),
                key: format!("{i:08}"),
                hlc: Hlc {
                    ms: ms0,
                    c: i as u32,
                    node: fp.clone(),
                },
                value: Some(gia_tri(i)),
            })
            .collect();
        a.row_store().put_many(lo).unwrap();
        i = het;
    }
    let dt = t0.elapsed();
    if t.ban_ghi > le {
        ghi(
            "nap_lo_moi_giay",
            ((t.ban_ghi - le) as f64 / dt.as_secs_f64()).round().into(),
        );
        ghi("nap_lo_heap_dinh_mib", dinh_tang_mib(nen).into());
    }
    let nen = dat_lai_dinh();
    let (dt, rows) = dong_bo(&a, &b, ip, vec![]).await;
    assert_eq!(rows, t.ban_ghi, "B phải nhận đủ bản ghi");
    ghi("dong_bo_ban_ghi_s", dt.as_secs_f64().into());
    ghi(
        "dong_bo_ban_ghi_moi_giay",
        (t.ban_ghi as f64 / dt.as_secs_f64()).round().into(),
    );
    ghi("dong_bo_ban_ghi_heap_dinh_mib", dinh_tang_mib(nen).into());

    // 3. Tệp: A nhập tệp M MiB, B xin tệp đó.
    if t.tep_mib > 0 {
        let src = goc.join("nguon.bin");
        tao_tep(&src, t.tep_mib);
        let mib = t.tep_mib as f64;
        let nen = dat_lai_dinh();
        let t0 = Instant::now();
        let hash = a.file_import(&src).await.unwrap();
        let dt = t0.elapsed();
        std::fs::remove_file(&src).unwrap();
        ghi("nhap_tep_s", dt.as_secs_f64().into());
        ghi(
            "nhap_tep_mib_moi_giay",
            (mib / dt.as_secs_f64()).round().into(),
        );
        ghi("nhap_tep_heap_dinh_mib", dinh_tang_mib(nen).into());
        let nen = dat_lai_dinh();
        let (dt, _) = dong_bo(&a, &b, ip, vec![hash.clone()]).await;
        assert!(b.file_has(&hash), "B phải nhận đủ tệp");
        ghi("dong_bo_tep_s", dt.as_secs_f64().into());
        ghi(
            "dong_bo_tep_mib_moi_giay",
            (mib / dt.as_secs_f64()).round().into(),
        );
        ghi("dong_bo_tep_heap_dinh_mib", dinh_tang_mib(nen).into());
    }
    if let Some(h) = vm_hwm_mib() {
        ghi("ram_thuong_tru_dinh_mib", h.round().into());
    }
    ghi(
        "cau_hinh",
        serde_json::json!({
            "ban_ghi": t.ban_ghi, "ghi_le": t.ghi_le, "tep_mib": t.tep_mib, "lan_bat_tay": t.lan_bat_tay, "ma_hoa": t.ma_hoa,
            "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
            "luong": std::thread::available_parallelism().map_or(0, |n| n.get()),
        }),
    );
    drop((a, b));
    let _ = std::fs::remove_dir_all(&goc);
    let s = serde_json::to_string_pretty(&serde_json::Value::Object(kq)).unwrap();
    match t.json {
        Some(p) => std::fs::write(p, s + "\n").unwrap(),
        None => println!("{s}"),
    }
}
