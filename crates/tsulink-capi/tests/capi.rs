//! Test C ABI qua đúng các hàm `extern "C"` (như .NET gọi), trên mạng nội bộ thật.

use std::collections::BTreeSet;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use tsulink::*;
use tsulink_core::Error;

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// Lấy chuỗi ra rồi giải phóng.
fn take(p: *mut c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
    unsafe { tsulink_string_free(p) };
    Some(s)
}

fn last_error() -> String {
    unsafe { CStr::from_ptr(tsulink_last_error()) }
        .to_string_lossy()
        .into_owned()
}

#[track_caller]
fn ok(rc: i32) {
    assert_eq!(rc, 0, "lỗi {rc}: {}", last_error());
}

struct Dev {
    node: *mut TsulinkNode,
    dir: std::path::PathBuf,
}
// SAFETY (test): TsulinkNode dùng được từ nhiều luồng (hợp đồng của thư viện).
unsafe impl Send for Dev {}
unsafe impl Sync for Dev {}

impl Drop for Dev {
    fn drop(&mut self) {
        unsafe { tsulink_node_free(self.node) };
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn open(alias: &str, schema: u32) -> Dev {
    let (mut cert, mut cl, mut key, mut kl) = (null_mut(), 0, null_mut(), 0);
    ok(unsafe { tsulink_identity_generate(&mut cert, &mut cl, &mut key, &mut kl) });
    let dir = std::env::temp_dir().join(format!(
        "tsulink-capi-{alias}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let cfg = serde_json::json!({
        "data_dir": dir, "app": "qulythuchi", "alias": alias, "schema_version": schema
    })
    .to_string();
    let mut node = null_mut();
    ok(unsafe { tsulink_node_open(c(&cfg).as_ptr(), cert, cl, key, kl, &mut node) });
    unsafe {
        tsulink_bytes_free(cert, cl);
        tsulink_bytes_free(key, kl);
    }
    Dev { node, dir }
}

fn fingerprint(d: &Dev) -> String {
    let mut out = null_mut();
    ok(unsafe { tsulink_node_fingerprint(d.node, &mut out) });
    take(out).unwrap()
}

fn lan_ip() -> Option<String> {
    let mut out = null_mut();
    ok(unsafe { tsulink_local_ips(&mut out) });
    let ips: Vec<String> = serde_json::from_str(&take(out).unwrap()).unwrap();
    let ip = ips.into_iter().find(|i| !i.contains(':'));
    if ip.is_none() {
        eprintln!("bỏ qua: máy không có địa chỉ IPv4 mạng nội bộ");
    }
    ip
}

static PROGRESS: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn on_progress(user: *mut c_void, hash: *const c_char, done: u64, _total: u64) {
    assert_eq!(user as usize, 0x7505);
    assert_eq!(unsafe { CStr::from_ptr(hash) }.to_bytes().len(), 64);
    PROGRESS.store(done, Ordering::SeqCst);
}

#[test]
fn ghep_doi_qr_dong_bo_va_doc_lai_qua_c_abi() {
    let Some(ip) = lan_ip() else { return };
    let (a, b) = (open("A", 4), open("B", 4));
    let (fa, fb) = (fingerprint(&a), fingerprint(&b));

    // Ghép đôi bằng QR: A mở cổng, B quét.
    let mut host = null_mut();
    ok(unsafe { tsulink_pairing_host_open(a.node, 0, &mut host) });
    let ips = c(&format!("[\"{ip}\"]"));
    let mut uri = null_mut();
    ok(unsafe { tsulink_pairing_host_qr_uri(host, ips.as_ptr(), &mut uri) });
    let uri = take(uri).unwrap();
    assert!(uri.starts_with("tsulink:1?"));
    let host_addr = host as usize;
    let t = std::thread::spawn(move || {
        let mut out = null_mut();
        let rc = unsafe { tsulink_pairing_host_accept_qr(host_addr as *const _, null(), &mut out) };
        (rc, take(out))
    });
    let mut dev = null_mut();
    ok(unsafe { tsulink_join_qr(b.node, c(&uri).as_ptr(), null(), &mut dev) });
    let dev: serde_json::Value = serde_json::from_str(&take(dev).unwrap()).unwrap();
    assert_eq!(dev["fingerprint"], fa.as_str());
    let (rc, acc) = t.join().unwrap();
    ok(rc);
    assert!(acc.unwrap().contains(&fb));
    unsafe { tsulink_pairing_host_free(host) };

    // Dữ liệu ở B: bản ghi, tài liệu rỗng, tệp.
    ok(unsafe {
        tsulink_node_write(
            b.node,
            c("chi").as_ptr(),
            c("1").as_ptr(),
            c(r#"{"so_tien":42}"#).as_ptr(),
        )
    });
    let src = b.dir.join("anh.bin");
    std::fs::write(&src, vec![3u8; 2_100_000]).unwrap();
    let mut hash = null_mut();
    ok(unsafe { tsulink_node_file_import(b.node, c(src.to_str().unwrap()).as_ptr(), &mut hash) });
    let hash = take(hash).unwrap();

    // B nghe, A đồng bộ và xin tệp.
    let mut l = null_mut();
    ok(unsafe { tsulink_listen(b.node, 0, &mut l) });
    let mut port = 0u16;
    ok(unsafe { tsulink_listener_port(l, &mut port) });
    let l_addr = l as usize;
    let t = std::thread::spawn(move || {
        let mut out = null_mut();
        let rc = unsafe {
            tsulink_listener_serve_one(
                l_addr as *const _,
                null(),
                None,
                null_mut(),
                null(),
                &mut out,
            )
        };
        (rc, take(out))
    });
    let wanted = c(&format!("[\"{hash}\"]"));
    let mut rep = null_mut();
    ok(unsafe {
        tsulink_sync_with(
            a.node,
            c(&fb).as_ptr(),
            c(&format!("{ip}:{port}")).as_ptr(),
            wanted.as_ptr(),
            Some(on_progress),
            0x7505 as *mut c_void,
            null(),
            &mut rep,
        )
    });
    let rep: serde_json::Value = serde_json::from_str(&take(rep).unwrap()).unwrap();
    assert_eq!(rep["rows"], 1);
    assert_eq!(rep["files"].as_array().unwrap().len(), 1);
    assert_eq!(PROGRESS.load(Ordering::SeqCst), 2_100_000);
    let (rc, served) = t.join().unwrap();
    ok(rc);
    assert!(served.unwrap().contains(&fa));
    unsafe { tsulink_listener_free(l) };

    let mut v = null_mut();
    ok(unsafe { tsulink_node_read(a.node, c("chi").as_ptr(), c("1").as_ptr(), &mut v) });
    assert_eq!(take(v).unwrap(), r#"{"so_tien":42}"#);
    let mut v = null_mut();
    ok(unsafe { tsulink_node_read(a.node, c("chi").as_ptr(), c("khong-co").as_ptr(), &mut v) });
    assert!(v.is_null());
    let mut p = null_mut();
    ok(unsafe { tsulink_node_file_path(a.node, c(&hash).as_ptr(), &mut p) });
    assert_eq!(std::fs::read(take(p).unwrap()).unwrap().len(), 2_100_000);
    let mut ch = null_mut();
    ok(unsafe { tsulink_node_changes_after(a.node, 0, 100, &mut ch) });
    assert!(take(ch).unwrap().contains("\"seq\":1"));
    let mut devs = null_mut();
    ok(unsafe { tsulink_node_devices(a.node, &mut devs) });
    let devs = take(devs).unwrap();
    assert!(devs.contains(&fb));
    assert!(devs.contains(r#""access":{"mode":"read_write"}"#));
    // Quyền theo thiết bị (ADR-0008).
    let mut found = -1;
    let acc = c(r#"{"mode":"limited","tables":["chi"],"docs":[]}"#);
    ok(unsafe {
        tsulink_node_set_device_access(a.node, c(&fb).as_ptr(), acc.as_ptr(), &mut found)
    });
    assert_eq!(found, 1);
    let mut devs = null_mut();
    ok(unsafe { tsulink_node_devices(a.node, &mut devs) });
    assert!(
        take(devs)
            .unwrap()
            .contains(r#""mode":"limited","tables":["chi"]"#)
    );
    let ro = c(r#"{"mode":"read_only"}"#);
    ok(unsafe {
        tsulink_node_set_device_access(a.node, c(&"C".repeat(64)).as_ptr(), ro.as_ptr(), &mut found)
    });
    assert_eq!(found, 0);
    let bad = c(r#"{"mode":"admin"}"#);
    let rc = unsafe {
        tsulink_node_set_device_access(a.node, c(&fb).as_ptr(), bad.as_ptr(), &mut found)
    };
    assert_eq!(rc, 21);
}

#[test]
fn loi_tra_ma_on_dinh_va_thong_diep() {
    let a = open("loi", 1);
    // Tham số NULL.
    let rc = unsafe { tsulink_node_write(a.node, null(), c("k").as_ptr(), c("1").as_ptr()) };
    assert_eq!(rc, 21);
    assert!(last_error().contains("table"));
    // JSON hỏng.
    let rc =
        unsafe { tsulink_node_write(a.node, c("t").as_ptr(), c("k").as_ptr(), c("{").as_ptr()) };
    assert_eq!(rc, 21);
    // Địa chỉ công cộng bị luật L1 chặn trước khi nối - nhưng thiết bị lạ bị chặn trước nữa.
    let mut out = null_mut();
    let rc = unsafe {
        tsulink_sync_with(
            a.node,
            c(&"A".repeat(64)).as_ptr(),
            c("8.8.8.8:53").as_ptr(),
            null(),
            None,
            null_mut(),
            null(),
            &mut out,
        )
    };
    assert_eq!(rc, 15);
    let mut sas = null_mut();
    let rc = unsafe { tsulink_join_sas(a.node, c("8.8.8.8:53").as_ptr(), null(), &mut sas) };
    assert_eq!(rc, 3, "{}", last_error());
    // Thành công xoá thông điệp lỗi.
    ok(unsafe { tsulink_node_write(a.node, c("t").as_ptr(), c("k").as_ptr(), c("1").as_ptr()) });
    assert_eq!(last_error(), "");
    // Huỷ khi đang chờ.
    let mut l = null_mut();
    ok(unsafe { tsulink_listen(a.node, 0, &mut l) });
    let cancel = tsulink_cancel_new();
    let (la, ca) = (l as usize, cancel as usize);
    let t = std::thread::spawn(move || {
        let mut out = null_mut();
        unsafe {
            tsulink_listener_serve_one(
                la as *const _,
                null(),
                None,
                null_mut(),
                ca as *const _,
                &mut out,
            )
        }
    });
    std::thread::sleep(std::time::Duration::from_millis(100));
    unsafe { tsulink_cancel_trigger(cancel) };
    assert_eq!(t.join().unwrap(), 20);
    unsafe {
        tsulink_cancel_free(cancel);
        tsulink_listener_free(l);
        tsulink_string_free(null_mut());
        tsulink_node_free(null_mut());
    }
    let v = unsafe { CStr::from_ptr(tsulink_version()) }
        .to_str()
        .unwrap();
    assert_eq!(v, env!("CARGO_PKG_VERSION"));
}

fn names(src: &str, prefix: &str) -> BTreeSet<String> {
    src.match_indices(prefix)
        .filter_map(|(i, _)| {
            let rest = &src[i + prefix.len()..];
            let end = rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))?;
            rest[end..]
                .starts_with('(')
                .then(|| format!("tsulink_{}", &rest[..end]))
        })
        .collect()
}

#[test]
fn header_khop_ham_xuat() {
    let h = include_str!("../include/tsulink.h");
    let rs = include_str!("../src/lib.rs");
    let in_h = names(h, " tsulink_")
        .into_iter()
        .chain(names(h, "*tsulink_"))
        .collect::<BTreeSet<_>>();
    let in_rs = names(rs, "extern \"C\" fn tsulink_");
    assert!(in_rs.len() >= 45, "{in_rs:?}");
    assert_eq!(in_h, in_rs, "tsulink.h lệch src/lib.rs");
    // Bảng mã lỗi trong header khớp Error::code().
    let cases = [
        ("TSULINK_E_MALFORMED", Error::Malformed("x")),
        (
            "TSULINK_E_PUBLIC_ADDRESS",
            Error::PublicAddress(String::new()),
        ),
        ("TSULINK_E_PAIRING_REJECTED", Error::PairingRejected),
        (
            "TSULINK_E_SCHEMA_MISMATCH",
            Error::SchemaMismatch {
                local: 0,
                remote: 1,
            },
        ),
        ("TSULINK_E_CLOCK_SKEW", Error::ClockSkew),
        ("TSULINK_E_CANCELLED", Error::Cancelled),
        ("TSULINK_E_INVALID_INPUT", Error::InvalidInput("x")),
        ("TSULINK_E_CLOSED", Error::Closed),
        ("TSULINK_E_INTERNAL", Error::Internal),
        ("TSULINK_E_STORAGE_KEY", Error::StorageKey),
        ("TSULINK_E_STORAGE_KEY_REQUIRED", Error::StorageKeyRequired),
    ];
    for (name, e) in cases {
        let line = h
            .lines()
            .find(|l| l.starts_with(&format!("#define {name} ")))
            .unwrap_or_else(|| panic!("thiếu {name}"));
        assert_eq!(
            line.rsplit(' ').next().unwrap(),
            e.code().to_string(),
            "{name}"
        );
    }
    assert_eq!(h.matches("#define TSULINK_E_").count(), 25);
}

#[test]
fn tsubak_ghi_xem_bung_va_ma_phu() {
    let dir = std::env::temp_dir().join(format!("tsulink-capi-tsubak-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("a.csv");
    std::fs::write(&src, "ngay,so_tien\n01/12/2026,-45000\n").unwrap();
    let out = dir.join("sao-luu.tsubak");
    let req = serde_json::json!({
        "app": "qulythuchi", "schema_version": 2, "out_path": out,
        "entries": [{"path": "data/a.csv", "src_path": src}],
    })
    .to_string();
    // Mật khẩu sinh lúc chạy (không gõ cứng giá trị mật mã).
    let pw = c(&format!("mật khẩu thử {}", std::process::id()));
    let mut m = null_mut();
    ok(unsafe { tsulink_tsubak_write(c(&req).as_ptr(), pw.as_ptr(), &mut m) });
    let m: serde_json::Value = serde_json::from_str(&take(m).unwrap()).unwrap();
    assert_eq!(m["entries"][0]["path"], "data/a.csv");
    let mut i = null_mut();
    ok(unsafe { tsulink_tsubak_inspect(c(out.to_str().unwrap()).as_ptr(), &mut i) });
    let i: serde_json::Value = serde_json::from_str(&take(i).unwrap()).unwrap();
    assert_eq!(
        i,
        serde_json::json!({"app": "qulythuchi", "encrypted": true, "schema_version": null})
    );
    let dest = dir.join("bung");
    let (o, d) = (c(out.to_str().unwrap()), c(dest.to_str().unwrap()));
    let mut m2 = null_mut();
    let rc = unsafe {
        tsulink_tsubak_extract(
            o.as_ptr(),
            c("qulythuchi").as_ptr(),
            null(),
            d.as_ptr(),
            &mut m2,
        )
    };
    assert_eq!(rc, Error::WrongPassword.code());
    assert_eq!(tsulink_last_error_detail(), 0);
    let rc = unsafe {
        tsulink_tsubak_extract(
            o.as_ptr(),
            c("sound-db").as_ptr(),
            pw.as_ptr(),
            d.as_ptr(),
            &mut m2,
        )
    };
    assert_eq!(rc, 11);
    assert_eq!(tsulink_last_error_detail(), 3, "WRONG_APP");
    ok(unsafe {
        tsulink_tsubak_extract(
            o.as_ptr(),
            c("qulythuchi").as_ptr(),
            pw.as_ptr(),
            d.as_ptr(),
            &mut m2,
        )
    });
    assert_eq!(tsulink_last_error_detail(), 0);
    assert!(take(m2).unwrap().contains("data/a.csv"));
    assert_eq!(
        std::fs::read(dest.join("data/a.csv")).unwrap(),
        std::fs::read(&src).unwrap()
    );
    // Không phải .tsubak.
    let mut x = null_mut();
    let rc = unsafe { tsulink_tsubak_inspect(c(src.to_str().unwrap()).as_ptr(), &mut x) };
    assert_eq!((rc, tsulink_last_error_detail()), (11, 1));
    // Bảng mã phụ trong header khớp Fault::code().
    let h = include_str!("../include/tsulink.h");
    use tsulink_core::tsubak::Fault;
    for (name, f) in [
        ("NOT_TSUBAK", Fault::NotTsubak),
        ("UNSUPPORTED_VERSION", Fault::UnsupportedVersion),
        ("WRONG_APP", Fault::WrongApp),
        ("UNSAFE_PATH", Fault::UnsafePath),
        ("TOO_LARGE", Fault::TooLarge),
        ("CHECKSUM_MISMATCH", Fault::ChecksumMismatch),
        ("CORRUPT", Fault::Corrupt),
        ("DUPLICATE_PATH", Fault::DuplicatePath),
        ("DESTINATION", Fault::Destination),
        ("SOURCE_CHANGED", Fault::SourceChanged),
    ] {
        assert!(
            h.contains(&format!("#define TSULINK_TSUBAK_{name} {}\n", f.code())),
            "{name}"
        );
    }
    assert_eq!(h.matches("#define TSULINK_TSUBAK_").count(), 10);
    std::fs::remove_dir_all(&dir).unwrap();
}

unsafe extern "C" fn dem_tien_do(user: *mut std::ffi::c_void, done: u64, total: u64) {
    // SAFETY: `user` là `&mut Vec<(u64, u64)>` của test.
    let v = unsafe { &mut *user.cast::<Vec<(u64, u64)>>() };
    v.push((done, total));
}

#[test]
fn tsubak_theo_luong_tien_do_huy_va_doc_vao_bo_nho() {
    let dir = std::env::temp_dir().join(format!("tsulink-capi-tsubak-ex-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (dir.join("a.csv"), dir.join("b.bin"));
    std::fs::write(&a, "ngay,so_tien\n01/12/2026,-45000\n").unwrap();
    let big: Vec<u8> = (0..300_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    std::fs::write(&b, &big).unwrap();
    let out = dir.join("x.tsubak");
    let req = serde_json::json!({
        "app": "qulythuchi", "schema_version": 2, "out_path": out,
        "entries": [{"path": "data/a.csv", "src_path": a}, {"path": "files/b.bin", "src_path": b}],
    })
    .to_string();
    let pw = c(&format!("mật khẩu thử {}", std::process::id()));
    let mut seen: Vec<(u64, u64)> = Vec::new();
    let mut m = null_mut();
    ok(unsafe {
        tsulink_tsubak_write_ex(
            c(&req).as_ptr(),
            pw.as_ptr(),
            Some(dem_tien_do),
            (&raw mut seen).cast(),
            null(),
            &mut m,
        )
    });
    drop(take(m));
    let n = 2 * (std::fs::metadata(&a).unwrap().len() + 300_000);
    assert_eq!(*seen.last().unwrap(), (n, n));
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0));

    // Đọc vào bộ nhớ: nối liền theo thứ tự bản kê.
    let o = c(out.to_str().unwrap());
    let (mut mj, mut data, mut len) = (null_mut(), null_mut(), 0usize);
    ok(unsafe {
        tsulink_tsubak_read(
            o.as_ptr(),
            c("qulythuchi").as_ptr(),
            pw.as_ptr(),
            None,
            null_mut(),
            null(),
            &mut mj,
            &mut data,
            &mut len,
        )
    });
    let mj: serde_json::Value = serde_json::from_str(&take(mj).unwrap()).unwrap();
    assert_eq!(mj["entries"][1]["size"], 300_000);
    // SAFETY: mảng do thư viện trả.
    let got = unsafe { std::slice::from_raw_parts(data, len) }.to_vec();
    unsafe { tsulink_bytes_free(data, len) };
    assert_eq!(got[..31], std::fs::read(&a).unwrap()[..]);
    assert_eq!(&got[31..], &big[..]);

    // Huỷ trước ⇒ TSULINK_E_CANCELLED, không có thư mục đích.
    let cancel = tsulink_cancel_new();
    unsafe { tsulink_cancel_trigger(cancel) };
    let dest = dir.join("bung");
    let mut m2 = null_mut();
    let rc = unsafe {
        tsulink_tsubak_extract_ex(
            o.as_ptr(),
            c("qulythuchi").as_ptr(),
            pw.as_ptr(),
            c(dest.to_str().unwrap()).as_ptr(),
            None,
            null_mut(),
            cancel,
            &mut m2,
        )
    };
    assert_eq!(rc, Error::Cancelled.code());
    assert!(!dest.exists());
    unsafe { tsulink_cancel_free(cancel) };
    ok(unsafe {
        tsulink_tsubak_extract_ex(
            o.as_ptr(),
            c("qulythuchi").as_ptr(),
            pw.as_ptr(),
            c(dest.to_str().unwrap()).as_ptr(),
            None,
            null_mut(),
            null(),
            &mut m2,
        )
    });
    drop(take(m2));
    assert_eq!(std::fs::read(dest.join("files/b.bin")).unwrap(), big);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn kho_ma_hoa_qua_c_abi() {
    let dir = std::env::temp_dir().join(format!("tsulink-capi-kho-ma-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (mut cert, mut cl, mut key, mut kl) = (null_mut(), 0, null_mut(), 0);
    ok(unsafe { tsulink_identity_generate(&mut cert, &mut cl, &mut key, &mut kl) });
    let mut sk = [0u8; 32];
    ok(unsafe { tsulink_storage_key_generate(sk.as_mut_ptr()) });
    assert_ne!(sk, [0u8; 32]);
    assert_eq!(
        unsafe { tsulink_storage_key_generate(null_mut()) },
        Error::InvalidInput("").code()
    );
    let data = dir.join("data");
    let cfg = c(&serde_json::json!({
        "data_dir": data, "app": "qulythuchi", "alias": "Máy A", "schema_version": 1
    })
    .to_string());
    let open_enc = |k: &[u8], out: &mut *mut TsulinkNode| unsafe {
        tsulink_node_open_encrypted(cfg.as_ptr(), k.as_ptr(), k.len(), cert, cl, key, kl, out)
    };
    let mut node = null_mut();
    assert_eq!(
        open_enc(&sk[..31], &mut node),
        Error::InvalidInput("").code(),
        "khoá 31 byte"
    );
    ok(open_enc(&sk, &mut node));

    let src = dir.join("tep.bin");
    std::fs::write(&src, b"NOI-DUNG-BI-MAT").unwrap();
    let mut h = null_mut();
    ok(unsafe { tsulink_node_file_import(node, c(src.to_str().unwrap()).as_ptr(), &mut h) });
    let h = take(h).unwrap();
    let mut has = 0;
    ok(unsafe { tsulink_node_file_has(node, c(&h).as_ptr(), &mut has) });
    assert_eq!(has, 1);
    let mut p = null_mut();
    ok(unsafe { tsulink_node_file_path(node, c(&h).as_ptr(), &mut p) });
    assert!(p.is_null(), "kho mã hoá không trỏ tệp rõ");
    let out = dir.join("ra.bin");
    ok(unsafe {
        tsulink_node_file_export(node, c(&h).as_ptr(), c(out.to_str().unwrap()).as_ptr())
    });
    assert_eq!(std::fs::read(&out).unwrap(), b"NOI-DUNG-BI-MAT");
    let missing = "0".repeat(64);
    ok(unsafe { tsulink_node_file_has(node, c(&missing).as_ptr(), &mut has) });
    assert_eq!(has, 0);
    assert_eq!(
        unsafe {
            tsulink_node_file_export(
                node,
                c(&missing).as_ptr(),
                c(out.to_str().unwrap()).as_ptr(),
            )
        },
        Error::Io(std::io::ErrorKind::NotFound).code()
    );
    unsafe { tsulink_node_free(node) };

    // Mở lại: không khoá ⇒ 25, khoá khác ⇒ 24.
    let mut n2 = null_mut();
    assert_eq!(
        unsafe { tsulink_node_open(cfg.as_ptr(), cert, cl, key, kl, &mut n2) },
        Error::StorageKeyRequired.code()
    );
    let mut other = [0u8; 32];
    ok(unsafe { tsulink_storage_key_generate(other.as_mut_ptr()) });
    assert_eq!(open_enc(&other, &mut n2), Error::StorageKey.code());
    ok(open_enc(&sk, &mut n2));
    unsafe {
        tsulink_node_free(n2);
        tsulink_bytes_free(cert, cl);
        tsulink_bytes_free(key, kl);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Lấy mảng byte ra rồi giải phóng.
fn take_bytes(p: *mut u8, len: usize) -> Vec<u8> {
    let v = unsafe { std::slice::from_raw_parts(p, len) }.to_vec();
    unsafe { tsulink_bytes_free(p, len) };
    v
}

#[test]
fn thay_khoa_qua_c_abi_may_kia_theo_kip() {
    // Hàm rời: thay hai lần liên tiếp, danh tính vào sai ⇒ mã `Identity`.
    let (mut cert, mut cl, mut key, mut kl) = (null_mut(), 0, null_mut(), 0);
    ok(unsafe { tsulink_identity_generate(&mut cert, &mut cl, &mut key, &mut kl) });
    let (c0, k0) = (take_bytes(cert, cl), take_bytes(key, kl));
    let (mut cert, mut cl, mut key, mut kl) = (null_mut(), 0, null_mut(), 0);
    ok(unsafe {
        tsulink_identity_rotate(
            c0.as_ptr(),
            c0.len(),
            k0.as_ptr(),
            k0.len(),
            &mut cert,
            &mut cl,
            &mut key,
            &mut kl,
        )
    });
    let (c1, k1) = (take_bytes(cert, cl), take_bytes(key, kl));
    assert!(c1.len() > c0.len() && k1 != k0);
    let (mut cert, mut cl, mut key, mut kl) = (null_mut(), 0, null_mut(), 0);
    ok(unsafe {
        tsulink_identity_rotate(
            c1.as_ptr(),
            c1.len(),
            k1.as_ptr(),
            k1.len(),
            &mut cert,
            &mut cl,
            &mut key,
            &mut kl,
        )
    });
    unsafe {
        tsulink_bytes_free(cert, cl);
        tsulink_bytes_free(key, kl);
    }
    let rc = unsafe {
        tsulink_identity_rotate(
            c1.as_ptr(),
            c1.len(),
            k0.as_ptr(),
            k0.len(),
            &mut cert,
            &mut cl,
            &mut key,
            &mut kl,
        )
    };
    assert_eq!(rc, Error::Identity.code(), "khoá không khớp chứng thư");
    let rc = unsafe {
        tsulink_identity_rotate(
            c1.as_ptr(),
            c1.len(),
            k1.as_ptr(),
            k1.len(),
            &mut cert,
            &mut cl,
            null_mut(),
            null_mut(),
        )
    };
    assert_eq!(rc, Error::InvalidInput("").code());

    // Hai máy: B thay khoá, mở lại bằng danh tính mới; A nối tới vân tay CŨ và chuyển sang vân tay mới.
    let Some(ip) = lan_ip() else { return };
    let (a, mut b) = (open("RA", 4), open("RB", 4));
    let (fa, fb_old) = (fingerprint(&a), fingerprint(&b));
    let mut host = null_mut();
    ok(unsafe { tsulink_pairing_host_open(a.node, 0, &mut host) });
    let mut uri = null_mut();
    ok(unsafe { tsulink_pairing_host_qr_uri(host, c(&format!("[\"{ip}\"]")).as_ptr(), &mut uri) });
    let uri = take(uri).unwrap();
    let host_addr = host as usize;
    let t = std::thread::spawn(move || {
        let mut out = null_mut();
        let rc = unsafe { tsulink_pairing_host_accept_qr(host_addr as *const _, null(), &mut out) };
        (rc, take(out))
    });
    let mut dev = null_mut();
    ok(unsafe { tsulink_join_qr(b.node, c(&uri).as_ptr(), null(), &mut dev) });
    take(dev);
    ok(t.join().unwrap().0);
    unsafe { tsulink_pairing_host_free(host) };

    let (mut cert, mut cl, mut key, mut kl) = (null_mut(), 0, null_mut(), 0);
    ok(unsafe { tsulink_node_rotate_identity(b.node, &mut cert, &mut cl, &mut key, &mut kl) });
    assert_eq!(fingerprint(&b), fb_old, "nút đang mở không đổi");
    unsafe { tsulink_node_free(b.node) };
    let cfg = serde_json::json!({
        "data_dir": b.dir, "app": "qulythuchi", "alias": "RB", "schema_version": 4
    })
    .to_string();
    ok(unsafe { tsulink_node_open(c(&cfg).as_ptr(), cert, cl, key, kl, &mut b.node) });
    unsafe {
        tsulink_bytes_free(cert, cl);
        tsulink_bytes_free(key, kl);
    }
    let fb_new = fingerprint(&b);
    assert_ne!(fb_new, fb_old);

    let mut l = null_mut();
    ok(unsafe { tsulink_listen(b.node, 0, &mut l) });
    let mut port = 0u16;
    ok(unsafe { tsulink_listener_port(l, &mut port) });
    let l_addr = l as usize;
    let t = std::thread::spawn(move || {
        let mut out = null_mut();
        let rc = unsafe {
            tsulink_listener_serve_one(
                l_addr as *const _,
                null(),
                None,
                null_mut(),
                null(),
                &mut out,
            )
        };
        (rc, take(out))
    });
    let mut rep = null_mut();
    ok(unsafe {
        tsulink_sync_with(
            a.node,
            c(&fb_old).as_ptr(),
            c(&format!("{ip}:{port}")).as_ptr(),
            null(),
            None,
            null_mut(),
            null(),
            &mut rep,
        )
    });
    take(rep);
    let (rc, served) = t.join().unwrap();
    ok(rc);
    assert!(served.unwrap().contains(&fa));
    unsafe { tsulink_listener_free(l) };

    let mut devs = null_mut();
    ok(unsafe { tsulink_node_devices(a.node, &mut devs) });
    let devs = take(devs).unwrap();
    assert!(devs.contains(&fb_new) && !devs.contains(&fb_old), "{devs}");
    let mut log = null_mut();
    ok(unsafe { tsulink_node_key_rotations(a.node, &mut log) });
    let log: serde_json::Value = serde_json::from_str(&take(log).unwrap()).unwrap();
    assert_eq!(log[0]["fingerprint"], fb_old.as_str());
    assert_eq!(log[0]["replaced_by"], fb_new.as_str());
    assert_eq!(log[0]["alias"], "RB");
    assert!(log[0]["at"].as_u64().unwrap() > 0);
    let mut log = null_mut();
    ok(unsafe { tsulink_node_key_rotations(b.node, &mut log) });
    assert_eq!(take(log).unwrap(), "[]");
}
