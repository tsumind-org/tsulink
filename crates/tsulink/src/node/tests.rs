//! Test trọn đường của mặt tiền [`super::Node`] trên mạng thật: hai thiết bị trong cùng tiến trình, nối qua địa chỉ
//! mạng nội bộ của máy chạy test (loopback bị luật L1 chặn - đúng như app thật). Máy không có địa chỉ nội bộ nào ⇒
//! test tự bỏ qua và in lý do.

use super::*;
use crate::store::{hex, unhex};
use serde_json::json;

fn tmp(name: &str) -> PathBuf {
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).unwrap();
    let d = std::env::temp_dir().join(format!("tsulink-node-{name}-{}", hex(&rnd)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn lan_ip() -> Option<IpAddr> {
    let ip = local_ips().into_iter().find(IpAddr::is_ipv4);
    if ip.is_none() {
        eprintln!("bỏ qua: máy không có địa chỉ IPv4 mạng nội bộ");
    }
    ip
}

fn node(dir: &Path, alias: &str, schema: u32) -> Arc<Node> {
    // Danh tính lưu cạnh dữ liệu chỉ trong test; app thật giữ khoá trong kho bí mật hệ điều hành.
    let (cert, key) = match (std::fs::read(dir.join("c")), std::fs::read(dir.join("k"))) {
        (Ok(c), Ok(k)) => (c, k),
        _ => {
            let id = DeviceIdentity::generate().unwrap();
            std::fs::write(dir.join("c"), id.cert_der()).unwrap();
            std::fs::write(dir.join("k"), id.key_pkcs8_der()).unwrap();
            (id.cert_der().to_vec(), id.key_pkcs8_der().to_vec())
        }
    };
    Node::open(
        NodeConfig {
            data_dir: dir.join("data"),
            app: "qulythuchi".into(),
            alias: alias.into(),
            schema_version: schema,
        },
        &cert,
        &key,
    )
    .unwrap()
}

async fn pair_qr(a: &Arc<Node>, b: &Arc<Node>, ip: IpAddr) {
    let host = a.pairing_host(0).await.unwrap();
    let uri = host.qr_uri(vec![ip]).await.unwrap();
    let h = host.clone();
    let acc = tokio::spawn(async move { h.accept_qr(None).await });
    let joined = b.join_qr(uri, None).await.unwrap();
    let accepted = acc.await.unwrap().unwrap();
    assert_eq!(joined.fingerprint, a.fingerprint());
    assert_eq!(accepted.fingerprint, b.fingerprint());
}

#[tokio::test(flavor = "multi_thread")]
async fn ghep_doi_qr_dong_bo_ban_ghi_tai_lieu_tep_roi_mo_lai() {
    let Some(ip) = lan_ip() else { return };
    let (da, db) = (tmp("a"), tmp("b"));
    let (a, b) = (node(&da, "Máy A", 3), node(&db, "Máy B", 3));
    pair_qr(&a, &b, ip).await;
    assert_eq!(a.devices().len(), 1);
    assert_eq!(b.devices()[0].alias, "Máy A");

    a.write("chi", "1", json!({"so_tien": 100})).unwrap();
    b.write("chi", "2", json!({"so_tien": 7})).unwrap();
    b.write("chi", "3", json!(3)).unwrap();
    b.delete("chi", "3").unwrap();
    let mut am = AutoCommit::new();
    {
        use automerge::transaction::Transactable;
        am.put(automerge::ROOT, "ghi_chu", "từ B").unwrap();
    }
    b.doc_merge("so-tay", &am.save()).await.unwrap();
    let src = db.join("anh.bin");
    std::fs::write(&src, vec![7u8; 1_500_000]).unwrap();
    let hash = b.file_import(&src).await.unwrap();
    assert_eq!(
        b.file_import(&src).await.unwrap(),
        hash,
        "nhập lại cùng tệp không đổi"
    );

    let l = b.listen(0).await.unwrap();
    let port = l.port().await.unwrap();
    let srv = tokio::spawn(async move { l.serve_one(vec![], None, None).await });
    let seen = Arc::new(std::sync::Mutex::new(0u64));
    let s2 = seen.clone();
    let rep = a
        .sync_with(
            b.fingerprint().to_owned(),
            SocketAddr::new(ip, port),
            vec![hash.clone()],
            Some(Box::new(move |_, done, _| *s2.lock().unwrap() = done)),
            None,
        )
        .await
        .unwrap();
    let served = srv.await.unwrap().unwrap();
    assert_eq!(served.peer, a.fingerprint());
    assert_eq!(served.report.rows, 1);
    assert_eq!(rep.rows, 2);
    assert_eq!(rep.docs, 1);
    assert_eq!(rep.files.len(), 1);
    assert_eq!(*seen.lock().unwrap(), 1_500_000);

    assert_eq!(a.read("chi", "2"), Some(json!({"so_tien": 7})));
    assert_eq!(a.read("chi", "3"), None);
    assert_eq!(b.read("chi", "1"), Some(json!({"so_tien": 100})));
    assert!(a.file_path(&hash).is_some());
    let ch = a.changes_after(0, 100);
    assert_eq!(ch.len(), 3, "1 sửa tại chỗ + 2 nhận về (gồm bia mộ)");
    assert!(ch.iter().any(|c| c.key == "3" && c.value.is_none()));

    // Mở lại: mọi thứ còn trên đĩa, đồng bộ lần hai không nhận gì mới.
    let fp_b = b.fingerprint().to_owned();
    drop(a);
    let a = node(&da, "Máy A", 3);
    assert_eq!(a.read("chi", "2"), Some(json!({"so_tien": 7})));
    assert_eq!(a.doc_ids().await, vec!["so-tay".to_owned()]);
    assert!(a.devices()[0].last_sync_at > 0);
    let l = b.listen(0).await.unwrap();
    let port = l.port().await.unwrap();
    let srv = tokio::spawn(async move { l.serve_one(vec![], None, None).await });
    let rep = a
        .sync_with(fp_b, SocketAddr::new(ip, port), vec![], None, None)
        .await
        .unwrap();
    srv.await.unwrap().unwrap();
    assert_eq!((rep.rows, rep.docs), (0, 0));
    for d in [da, db] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn so_ma_so_va_lech_luoc_do() {
    let Some(ip) = lan_ip() else { return };
    let (da, db) = (tmp("sa"), tmp("sb"));
    let (a, b) = (node(&da, "A", 1), node(&db, "B", 2));
    let host = a.pairing_host(0).await.unwrap();
    let port = host.port().await.unwrap();
    let h = host.clone();
    let acc = tokio::spawn(async move { h.accept_sas(30, None).await });
    let sb = b.join_sas(SocketAddr::new(ip, port), None).await.unwrap();
    let sa = acc.await.unwrap().unwrap();
    assert_eq!(sa.code(), sb.code());
    assert_eq!(sa.peer_fingerprint(), b.fingerprint());
    let fa = tokio::spawn({
        let sa = sa.clone();
        async move { sa.finish(true).await }
    });
    sb.finish(true).await.unwrap();
    fa.await.unwrap().unwrap();
    assert_eq!(sb.finish(true).await.unwrap_err(), Error::Closed);

    // Lược đồ khác ⇒ dừng, không trao dữ liệu.
    a.write("t", "k", json!(1)).unwrap();
    let l = b.listen(0).await.unwrap();
    let port = l.port().await.unwrap();
    let srv = tokio::spawn(async move { l.serve_one(vec![], None, None).await });
    let e = a
        .sync_with(
            b.fingerprint().into(),
            SocketAddr::new(ip, port),
            vec![],
            None,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(
        e,
        Error::SchemaMismatch {
            local: 1,
            remote: 2
        }
    );
    assert!(srv.await.unwrap().is_err());
    assert_eq!(b.read("t", "k"), None);
    for d in [da, db] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn huy_cho_va_tu_choi_thiet_bi_chua_ghep_doi() {
    let d = tmp("huy");
    let a = node(&d, "A", 1);
    let l = a.listen(0).await.unwrap();
    let c = CancelToken::new();
    let c2 = c.clone();
    let l2 = l.clone();
    let t = tokio::spawn(async move { l2.serve_one(vec![], None, Some(c2)).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    // Hỏi cổng khi `serve_one` đang chờ không được treo (lỗi bắt ở CI .NET: treo tới hết 10 phút).
    let p = tokio::time::timeout(Duration::from_secs(1), l.port()).await;
    assert!(p.expect("port() treo khi serve_one đang chờ").unwrap() > 0);
    c.cancel();
    assert_eq!(t.await.unwrap().unwrap_err(), Error::Cancelled);

    let la = "A".repeat(64);
    let e = a
        .sync_with(la, "192.168.1.2:1".parse().unwrap(), vec![], None, None)
        .await
        .unwrap_err();
    assert_eq!(e, Error::PairingRejected, "không nối tới máy chưa ghép đôi");
    let host = a.pairing_host(0).await.unwrap();
    assert_eq!(
        host.accept_qr(None).await.unwrap_err(),
        Error::InvalidInput("chưa tạo mã QR")
    );
    // Đang chờ so mã số vẫn hỏi cổng và tạo mã QR mới được.
    let (h2, c3) = (host.clone(), CancelToken::new());
    let c4 = c3.clone();
    let w = tokio::spawn(async move { h2.accept_sas(30, Some(c4)).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    let ip: IpAddr = "192.168.1.2".parse().unwrap();
    let uri = tokio::time::timeout(Duration::from_secs(1), host.qr_uri(vec![ip]))
        .await
        .expect("qr_uri treo khi accept_sas đang chờ")
        .unwrap();
    let port = tokio::time::timeout(Duration::from_secs(1), host.port())
        .await
        .unwrap()
        .unwrap();
    assert!(uri.contains(&format!("192.168.1.2:{port}")), "{uri}");
    c3.cancel();
    assert_eq!(w.await.unwrap().unwrap_err(), Error::Cancelled);
    assert_eq!(
        a.write("", "k", json!(1)).unwrap_err(),
        Error::InvalidInput("table")
    );
    assert!(a.file_path("khong-phai-hash").is_none());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn ma_loi_on_dinh() {
    // Mã đã phát hành không được đổi (ràng buộc .NET/Dart so theo số).
    assert_eq!(Error::Malformed("x").code(), 1);
    assert_eq!(
        Error::SchemaMismatch {
            local: 1,
            remote: 2
        }
        .code(),
        17
    );
    assert_eq!(Error::Cancelled.code(), 20);
    assert_eq!(Error::Closed.code(), 22);
    assert_eq!(unhex(&hex("so-tay".as_bytes())).as_deref(), Some("so-tay"));
    assert_eq!(unhex("zz"), None);
}

fn node_with_store(dir: &Path, alias: &str, store: Arc<dyn RowStore>) -> Arc<Node> {
    let id = DeviceIdentity::generate().unwrap();
    Node::open_with_store(
        NodeConfig {
            data_dir: dir.join("data"),
            app: "tsutmylink".into(),
            alias: alias.into(),
            schema_version: 1,
        },
        store,
        id.cert_der(),
        id.key_pkcs8_der(),
    )
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn kho_cua_app_dong_bo_hai_chieu_va_khong_tao_rows_jsonl() {
    use crate::sync::table::{InMemoryRowStore, Row};
    let Some(ip) = lan_ip() else { return };
    let (da, db) = (tmp("sa"), tmp("sb"));
    let ka: Arc<dyn RowStore> = Arc::new(InMemoryRowStore::new().unwrap());
    let kb = Arc::new(InMemoryRowStore::new().unwrap());
    let (a, b) = (
        node_with_store(&da, "Máy A", ka.clone()),
        node_with_store(&db, "Máy B", kb.clone()),
    );
    assert!(Arc::ptr_eq(a.row_store(), &ka));
    pair_qr(&a, &b, ip).await;

    // A sửa qua Node; B là app ghi thẳng vào kho với HLC lõi của mình (nút 16 hex).
    a.write("van_ban", "1", json!({"trich_yeu": "từ A"}))
        .unwrap();
    let app_hlc = Hlc {
        ms: now().1,
        c: 0,
        node: "00000000000000b0".into(),
    };
    kb.put(Row {
        table: "van_ban".into(),
        key: "2".into(),
        hlc: app_hlc.clone(),
        value: Some(json!({"trich_yeu": "từ lõi B"})),
    })
    .unwrap();

    let l = b.listen(0).await.unwrap();
    let port = l.port().await.unwrap();
    let srv = tokio::spawn(async move { l.serve_one(vec![], None, None).await });
    let rep = a
        .sync_with(
            b.fingerprint().to_owned(),
            SocketAddr::new(ip, port),
            vec![],
            None,
            None,
        )
        .await
        .unwrap();
    let served = srv.await.unwrap().unwrap();
    assert_eq!((rep.rows, served.report.rows), (1, 1));

    assert_eq!(
        a.read("van_ban", "2"),
        Some(json!({"trich_yeu": "từ lõi B"}))
    );
    assert_eq!(
        ka.get("van_ban", "2").unwrap().hlc,
        app_hlc,
        "giữ nguyên HLC của app"
    );
    assert_eq!(
        kb.get("van_ban", "1").unwrap().value,
        Some(json!({"trich_yeu": "từ A"}))
    );
    // Kho của app thay hẳn FileRowStore: không có bản rõ trên đĩa.
    for d in [&da, &db] {
        assert!(!d.join("data/rows.jsonl").exists());
        assert!(!d.join("data/rows-meta.json").exists());
        assert!(d.join("data/devices.json").exists());
    }
    // Sửa lại qua Node sau khi app ghi: lần sửa tại máy thắng phiên bản của app.
    let h = b
        .write("van_ban", "2", json!({"trich_yeu": "sửa qua Node"}))
        .unwrap();
    assert!(h > app_hlc);
}

/// Phiếu KN10: lỗi crate `tsubak` sang `tsulink::Error` giữ NGUYÊN mã chính + mã phụ (C ABI/.NET/Dart đọc mã này).
#[test]
fn loi_tsubak_giu_ma_khi_sang_tsulink() {
    use std::io::ErrorKind;
    let all = [
        tsubak::Error::Malformed("x"),
        tsubak::Error::Rng,
        tsubak::Error::Io(ErrorKind::NotFound),
        tsubak::Error::Backup(tsubak::Fault::SourceChanged),
        tsubak::Error::WrongPassword,
        tsubak::Error::WeakPassword,
        tsubak::Error::Cancelled,
        tsubak::Error::InvalidInput("y"),
    ];
    for e in all {
        let t = Error::from(e.clone());
        assert_eq!((t.code(), t.detail()), (e.code(), e.detail()), "{e:?}");
    }
}

/// Phiếu KN10: một lần huỷ trên thẻ của app dừng cả thao tác `.tsubak` (thẻ `tsubak` lấy qua `From` dùng chung cờ).
#[test]
fn the_huy_node_dung_ca_tsubak() {
    let c = CancelToken::new();
    let t: tsubak::CancelToken = c.clone().into();
    assert!(!t.is_cancelled());
    c.cancel();
    assert!(t.is_cancelled() && c.is_cancelled());

    let mut ctl = tsubak::Control {
        cancel: Some(c.into()),
        progress: None,
    };
    let dir = std::env::temp_dir().join(format!("tsulink-huy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("huy.tsubak");
    let sources = [(
        "a.txt".to_owned(),
        tsubak::Source::Bytes(vec![1u8; 200_000]),
    )];
    let r = tsubak::write_file_with(&out, "tsulinkthu", 1, &sources, None, 0, &mut ctl);
    assert!(matches!(r, Err(tsubak::Error::Cancelled)), "{r:?}");
    assert!(!out.exists(), "huỷ không để lại tệp dở");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn tac_vu_hoang_bao_loi_noi_bo_chu_khong_phai_da_huy() {
    let r: Result<(), Error> = spawn(async { panic!("thử") }).await;
    assert_eq!(r.unwrap_err(), Error::Internal);
}

/// Phiên đồng bộ bị huỷ/hoảng để lại ô tài liệu trống ⇒ lần dùng sau đọc lại từ đĩa, không mất và không ghi đè.
#[tokio::test]
async fn tai_lieu_nap_lai_tu_dia_sau_phien_bi_ngat() {
    use crate::sync::automerge::{ROOT, ReadDoc, transaction::Transactable};
    let dir = tmp("nap-lai");
    let n = node(&dir, "A", 1);
    let mut d = AutoCommit::new();
    d.put(ROOT, "x", 1).unwrap();
    n.doc_merge("ghi-chu", &d.save()).await.unwrap();

    *n.docs.lock().await = None;
    assert_eq!(n.doc_ids().await, ["ghi-chu"]);
    *n.docs.lock().await = None;
    d.put(ROOT, "y", 2).unwrap();
    n.doc_merge("ghi-chu", &d.save()).await.unwrap();

    let got = AutoCommit::load(&n.doc_save("ghi-chu").await.unwrap()).unwrap();
    assert!(got.get(ROOT, "x").unwrap().is_some());
    assert!(got.get(ROOT, "y").unwrap().is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- Kho mã hoá (ADR-0007, Phase N1b) ----

fn identity_in(dir: &Path) -> (Vec<u8>, Vec<u8>) {
    match (std::fs::read(dir.join("c")), std::fs::read(dir.join("k"))) {
        (Ok(c), Ok(k)) => (c, k),
        _ => {
            let id = DeviceIdentity::generate().unwrap();
            std::fs::write(dir.join("c"), id.cert_der()).unwrap();
            std::fs::write(dir.join("k"), id.key_pkcs8_der()).unwrap();
            (id.cert_der().to_vec(), id.key_pkcs8_der().to_vec())
        }
    }
}

fn cfg(dir: &Path, alias: &str) -> NodeConfig {
    NodeConfig {
        data_dir: dir.join("data"),
        app: "qulythuchi".into(),
        alias: alias.into(),
        schema_version: 3,
    }
}

fn enode(dir: &Path, alias: &str, key: &StorageKey) -> Result<Arc<Node>, Error> {
    let (c, k) = identity_in(dir);
    Node::open_encrypted(cfg(dir, alias), key, &c, &k)
}

/// Mọi tệp trong `dir` (đệ quy).
fn all_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(all_files(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// Không tệp nào trong `data_dir` chứa `needle` (bản rõ).
fn assert_no_plain(data: &Path, needle: &[u8]) {
    for p in all_files(data) {
        let b = std::fs::read(&p).unwrap();
        assert!(
            !b.windows(needle.len()).any(|w| w == needle),
            "{} lộ bản rõ",
            p.display()
        );
    }
}

fn blob_files(data: &Path) -> Vec<PathBuf> {
    all_files(&data.join("blobs"))
}

#[tokio::test(flavor = "multi_thread")]
async fn kho_ma_hoa_tep_khoi_nhap_xuat_va_bat_sua() {
    let d = tmp("ma-tep");
    let key = StorageKey::generate().unwrap();
    let n = enode(&d, "Máy A", &key).unwrap();
    assert!(n.is_encrypted());
    n.write("chi", "1", json!({"ghi_chu": "DAU-HIEU-BAN-GHI"}))
        .unwrap();
    let mut am = AutoCommit::new();
    {
        use automerge::transaction::Transactable;
        am.put(automerge::ROOT, "x", "DAU-HIEU-TAI-LIEU").unwrap();
    }
    n.doc_merge("so-tay", &am.save()).await.unwrap();
    // Tệp > 2 khối để có nhiều đoạn; nội dung lặp dấu hiệu để dò bản rõ.
    let body: Vec<u8> = b"DAU-HIEU-TEP-"
        .iter()
        .copied()
        .cycle()
        .take(2 * file::CHUNK_SIZE + 777)
        .collect();
    let src = d.join("anh.bin");
    std::fs::write(&src, &body).unwrap();
    let h = n.file_import(&src).await.unwrap();
    let empty = d.join("rong.bin");
    std::fs::write(&empty, b"").unwrap();
    let he = n.file_import(&empty).await.unwrap();
    assert!(n.file_has(&h) && n.file_has(&he));
    assert_eq!(n.file_path(&h), None, "kho mã hoá không trỏ tệp rõ");
    let out = d.join("ra.bin");
    n.file_export(&h, &out).await.unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), body);
    n.file_export(&he, &out).await.unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"");
    let data = d.join("data");
    for needle in [
        &b"DAU-HIEU"[..],
        h.as_bytes(),
        b"so-tay",
        &hex(b"so-tay").into_bytes(),
    ] {
        assert_no_plain(&data, needle);
    }
    drop(n);

    // Mở lại bằng khoá: đủ; không khoá / khoá khác: bị chặn.
    let n = enode(&d, "Máy A", &key).unwrap();
    assert_eq!(
        n.read("chi", "1"),
        Some(json!({"ghi_chu": "DAU-HIEU-BAN-GHI"}))
    );
    assert_eq!(n.doc_ids().await, vec!["so-tay".to_owned()]);
    drop(n);
    let (c, k) = identity_in(&d);
    assert_eq!(
        Node::open(cfg(&d, "A"), &c, &k).unwrap_err(),
        Error::StorageKeyRequired
    );
    let store: Arc<dyn RowStore> = Arc::new(crate::sync::table::InMemoryRowStore::new().unwrap());
    assert_eq!(
        Node::open_with_store(cfg(&d, "A"), store, &c, &k).unwrap_err(),
        Error::StorageKeyRequired
    );
    assert_eq!(
        enode(&d, "A", &StorageKey::generate().unwrap()).unwrap_err(),
        Error::StorageKey
    );

    // Sửa / tráo / cắt cụt tệp khối ⇒ xuất báo hỏng, không ra dữ liệu sai.
    let n = enode(&d, "Máy A", &key).unwrap();
    let pb = data
        .join("blobs")
        .join(n.blobs.path(&h).file_name().unwrap());
    let pe = n.blobs.path(&he);
    let orig = std::fs::read(&pb).unwrap();
    let mut bad = orig.clone();
    bad[vault::BLOB_HEAD_LEN + file::CHUNK_SIZE + 100] ^= 1;
    std::fs::write(&pb, &bad).unwrap();
    assert_eq!(
        n.file_export(&h, &out).await.unwrap_err(),
        Error::Corrupt("tệp khối mã hoá")
    );
    let cut = vault::segment_offset(2) as usize;
    std::fs::write(&pb, &orig[..cut]).unwrap();
    assert_eq!(
        n.file_export(&h, &out).await.unwrap_err(),
        Error::Corrupt("tệp khối mã hoá")
    );
    std::fs::write(&pb, &orig).unwrap();
    std::fs::copy(&pb, &pe).unwrap();
    assert_eq!(
        n.file_export(&he, &out).await.unwrap_err(),
        Error::Corrupt("tệp khối mã hoá")
    );
    assert!(
        !d.join("ra.bin.tsulink-export").exists(),
        "tệp tạm được dọn"
    );
    std::fs::remove_dir_all(d).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn chuyen_node_ro_sang_ma_hoa_giu_du_lieu_va_tep() {
    let d = tmp("chuyen-node");
    let body: Vec<u8> = b"BAN-RO-TEP-"
        .iter()
        .copied()
        .cycle()
        .take(1_200_000)
        .collect();
    let (h, fp) = {
        let n = node(&d, "Máy A", 3);
        n.write("chi", "1", json!({"ghi_chu": "BAN-RO-BAN-GHI"}))
            .unwrap();
        let mut am = AutoCommit::new();
        {
            use automerge::transaction::Transactable;
            am.put(automerge::ROOT, "x", "BAN-RO-TAI-LIEU").unwrap();
        }
        n.doc_merge("so-tay", &am.save()).await.unwrap();
        let src = d.join("anh.bin");
        std::fs::write(&src, &body).unwrap();
        let h = n.file_import(&src).await.unwrap();
        n.devices
            .upsert(PairedDevice {
                fingerprint: "B".repeat(64),
                alias: "Máy B".into(),
                paired_at: 1,
                last_sync_at: 1,
                access: crate::devices::Access::ReadWrite,
            })
            .unwrap();
        (h, n.fingerprint().to_owned())
    };
    let data = d.join("data");
    // Tàn dư rõ của lần trước: tệp nhận dở + tệp tạm nhập.
    std::fs::write(
        data.join("blobs")
            .join(format!("{}.tsulink-part", "a".repeat(64))),
        b"BAN-RO-DO",
    )
    .unwrap();
    std::fs::write(data.join("blobs").join(format!("{h}.import")), b"BAN-RO-DO").unwrap();

    let key = StorageKey::generate().unwrap();
    let n = enode(&d, "Máy A", &key).unwrap();
    assert_eq!(n.fingerprint(), fp);
    assert_eq!(
        n.read("chi", "1"),
        Some(json!({"ghi_chu": "BAN-RO-BAN-GHI"}))
    );
    assert_eq!(n.doc_ids().await, vec!["so-tay".to_owned()]);
    assert_eq!(n.devices().len(), 1);
    assert!(n.file_has(&h));
    let out = d.join("ra.bin");
    n.file_export(&h, &out).await.unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), body);
    assert_no_plain(&data, b"BAN-RO");
    assert_no_plain(&data, &"B".repeat(64).into_bytes());
    let blobs = blob_files(&data);
    assert_eq!(blobs.len(), 1);
    assert!(blobs[0].to_string_lossy().ends_with(".tlk"));
    drop(n);

    // Tắt giữa lúc chuyển tệp khối: bản mã tạm dở + bản rõ còn nguyên ⇒ lần mở sau làm lại, không mất tệp.
    let sealed = blobs[0].clone();
    let mut tmp_name = sealed.clone().into_os_string();
    tmp_name.push(".migrate");
    std::fs::write(&tmp_name, &std::fs::read(&sealed).unwrap()[..100]).unwrap();
    std::fs::remove_file(&sealed).unwrap();
    std::fs::write(data.join("blobs").join(&h), &body).unwrap();
    let n = enode(&d, "Máy A", &key).unwrap();
    n.file_export(&h, &out).await.unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), body);
    assert_eq!(blob_files(&data), vec![sealed]);
    std::fs::remove_dir_all(d).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn kho_cua_app_ma_hoa_phan_con_lai() {
    let d = tmp("app-ma");
    let key = StorageKey::generate().unwrap();
    let (c, k) = identity_in(&d);
    let store: Arc<dyn RowStore> = Arc::new(crate::sync::table::InMemoryRowStore::new().unwrap());
    let n = Node::open_with_store_encrypted(cfg(&d, "A"), store, &key, &c, &k).unwrap();
    assert!(n.is_encrypted());
    n.devices
        .upsert(PairedDevice {
            fingerprint: "C".repeat(64),
            alias: "Máy C".into(),
            paired_at: 1,
            last_sync_at: 1,
            access: crate::devices::Access::ReadWrite,
        })
        .unwrap();
    let data = d.join("data");
    assert!(data.join("devices.tlk").exists() && !data.join("devices.json").exists());
    assert!(!data.join("rows.tlk").exists() && !data.join("rows.jsonl").exists());
    assert_no_plain(&data, &"C".repeat(64).into_bytes());
    std::fs::remove_dir_all(d).unwrap();
}

/// A (mã hoá) ↔ B (rõ hoặc mã hoá): bản ghi, tài liệu, tệp hai chiều qua mạng nội bộ; dữ liệu trên đĩa A không rõ.
async fn dong_bo_ma_hoa_voi(b_sealed: bool) {
    let Some(ip) = lan_ip() else { return };
    let (da, db) = (tmp("ma-a"), tmp("ma-b"));
    let ka = StorageKey::generate().unwrap();
    let a = enode(&da, "Máy A", &ka).unwrap();
    let b = if b_sealed {
        enode(&db, "Máy B", &StorageKey::generate().unwrap()).unwrap()
    } else {
        node(&db, "Máy B", 3)
    };
    pair_qr(&a, &b, ip).await;
    let body_a: Vec<u8> = b"TEP-CUA-A-"
        .iter()
        .copied()
        .cycle()
        .take(1_100_000)
        .collect();
    let body_b: Vec<u8> = b"TEP-CUA-B-"
        .iter()
        .copied()
        .cycle()
        .take(2_500_000)
        .collect();
    std::fs::write(da.join("a.bin"), &body_a).unwrap();
    std::fs::write(db.join("b.bin"), &body_b).unwrap();
    let ha = a.file_import(&da.join("a.bin")).await.unwrap();
    let hb = b.file_import(&db.join("b.bin")).await.unwrap();
    a.write("chi", "a", json!("GHI-CUA-A")).unwrap();
    b.write("chi", "b", json!("GHI-CUA-B")).unwrap();

    let l = b.listen(0).await.unwrap();
    let port = l.port().await.unwrap();
    let srv = tokio::spawn(async move { l.serve_one(vec![ha.clone()], None, None).await });
    let rep = a
        .sync_with(
            b.fingerprint().to_owned(),
            SocketAddr::new(ip, port),
            vec![hb.clone()],
            None,
            None,
        )
        .await
        .unwrap();
    let served = srv.await.unwrap().unwrap();
    assert_eq!(rep.received, vec![hb.clone()]);
    assert_eq!(served.report.received.len(), 1);
    assert_eq!(a.read("chi", "b"), Some(json!("GHI-CUA-B")));
    assert_eq!(b.read("chi", "a"), Some(json!("GHI-CUA-A")));
    let out = da.join("ra.bin");
    a.file_export(&hb, &out).await.unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), body_b);
    b.file_export(&served.report.received[0], &out)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), body_a);
    assert_no_plain(&da.join("data"), b"TEP-CUA");
    assert_no_plain(&da.join("data"), b"GHI-CUA");
    assert_no_plain(&da.join("data"), &b.fingerprint().as_bytes()[..32]);
    for d in [da, db] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn dong_bo_ma_hoa_voi_ro() {
    dong_bo_ma_hoa_voi(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn dong_bo_ma_hoa_voi_ma_hoa() {
    dong_bo_ma_hoa_voi(true).await;
}

/// B nghe một phiên, A gọi; trả (báo cáo A, báo cáo B).
async fn sync_once(a: &Arc<Node>, b: &Arc<Node>, ip: IpAddr) -> (SyncReport, SyncReport) {
    let l = b.listen(0).await.unwrap();
    let port = l.port().await.unwrap();
    let srv = tokio::spawn(async move { l.serve_one(vec![], None, None).await });
    let rep = a
        .sync_with(
            b.fingerprint().to_owned(),
            SocketAddr::new(ip, port),
            vec![],
            None,
            None,
        )
        .await
        .unwrap();
    (rep, srv.await.unwrap().unwrap().report)
}

#[tokio::test(flavor = "multi_thread")]
async fn quyen_theo_thiet_bi_kiem_o_ben_nhan() {
    let Some(ip) = lan_ip() else { return };
    let (da, db) = (tmp("qa"), tmp("qb"));
    let (a, b) = (node(&da, "Máy A", 3), node(&db, "Máy B", 3));
    pair_qr(&a, &b, ip).await;
    let (fa, fb) = (a.fingerprint().to_owned(), b.fingerprint().to_owned());
    assert_eq!(
        b.devices()[0].access,
        Access::ReadWrite,
        "ghép mới: đọc/ghi"
    );
    assert!(
        !b.set_device_access(&"C".repeat(64), Access::ReadOnly)
            .unwrap()
    );
    assert!(matches!(
        b.set_device_access(
            &fa,
            Access::Limited {
                tables: vec![String::new()],
                docs: vec![]
            }
        ),
        Err(Error::InvalidInput(_))
    ));

    // B coi A là chỉ đọc (B là bên NGHE - kiểm theo vân tay mTLS của kết nối vào).
    assert!(b.set_device_access(&fa, Access::ReadOnly).unwrap());
    a.write("chi", "a1", json!(1)).unwrap();
    let mut am = AutoCommit::new();
    {
        use automerge::transaction::Transactable;
        am.put(automerge::ROOT, "ghi_chu", "từ A").unwrap();
    }
    a.doc_merge("so-tay", &am.save()).await.unwrap();
    b.write("chi", "b1", json!(2)).unwrap();
    // A coi B chỉ được ghi bảng `chi`.
    a.set_device_access(
        &fb,
        Access::Limited {
            tables: vec!["chi".into()],
            docs: vec![],
        },
    )
    .unwrap();
    b.write("thu", "b2", json!(3)).unwrap();
    let (ra, rb) = sync_once(&a, &b, ip).await;
    assert_eq!((ra.rows, rb.rows, rb.docs), (1, 0, 0));
    assert_eq!(a.read("chi", "b1"), Some(json!(2)));
    assert_eq!(a.read("thu", "b2"), None);
    assert_eq!(b.read("chi", "a1"), None);
    assert!(b.doc_ids().await.is_empty(), "B không giữ tài liệu của A");

    // Mở lại B: quyền còn trên đĩa; ghép đôi lại không nâng quyền.
    drop(b);
    let b = node(&db, "Máy B", 3);
    assert_eq!(b.devices()[0].access, Access::ReadOnly);
    pair_qr(&a, &b, ip).await;
    assert_eq!(b.devices()[0].access, Access::ReadOnly);
    let (_, rb) = sync_once(&a, &b, ip).await;
    assert_eq!(rb.rows, 0);

    // Nâng quyền ⇒ con trỏ đặt lại, bản ghi + tài liệu từng bị bỏ về đủ.
    assert!(b.set_device_access(&fa, Access::ReadWrite).unwrap());
    let (_, rb) = sync_once(&a, &b, ip).await;
    assert_eq!((rb.rows, rb.docs), (1, 1));
    assert_eq!(b.read("chi", "a1"), Some(json!(1)));
    assert_eq!(b.doc_ids().await, vec!["so-tay".to_owned()]);
    for d in [da, db] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

// ---- Thay khoá thiết bị (ADR-0010) ----

/// Máy đổi khoá: lưu danh tính mới TRƯỚC (như app cất vào kho khoá hệ điều hành), rồi mở lại `Node`.
fn rotate_node(dir: &Path, n: Arc<Node>, alias: &str) -> Arc<Node> {
    let id = n.rotate_identity().unwrap();
    assert_eq!(
        n.fingerprint(),
        n.identity.fingerprint(),
        "Node đang mở không đổi"
    );
    std::fs::write(dir.join("c"), id.cert_der()).unwrap();
    std::fs::write(dir.join("k"), id.key_pkcs8_der()).unwrap();
    drop(n);
    node(dir, alias, 3)
}

async fn sync_to(
    from: &Arc<Node>,
    to: &Arc<Node>,
    peer_fp: &str,
    ip: IpAddr,
) -> Result<(SyncReport, ServedSync), Error> {
    let l = to.listen(0).await.unwrap();
    let port = l.port().await.unwrap();
    let srv = tokio::spawn(async move { l.serve_one(vec![], None, None).await });
    let rep = from
        .sync_with(
            peer_fp.to_owned(),
            SocketAddr::new(ip, port),
            vec![],
            None,
            None,
        )
        .await;
    match rep {
        Ok(r) => Ok((r, srv.await.unwrap()?)),
        Err(e) => {
            srv.abort();
            Err(e)
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn thay_khoa_giu_ten_quyen_con_tro_ca_hai_vai() {
    let Some(ip) = lan_ip() else { return };
    let (da, db) = (tmp("rot-a"), tmp("rot-b"));
    let (a, b) = (node(&da, "Máy A", 3), node(&db, "Máy B", 3));
    pair_qr(&a, &b, ip).await;
    a.write("chi", "1", json!(1)).unwrap();
    let a0 = a.fingerprint().to_owned();
    sync_to(&a, &b, b.fingerprint(), ip).await.unwrap();
    let lim = Access::Limited {
        tables: vec!["chi".into()],
        docs: vec![],
    };
    assert!(b.set_device_access(&a0, lim.clone()).unwrap());
    sync_to(&a, &b, b.fingerprint(), ip).await.unwrap();
    let before = b.devices()[0].clone();
    let cursor0 = b.replica.store().cursor(&a0).expect("đã có con trỏ");

    // Lần 1: A đổi khoá rồi GỌI B (B là máy chủ, kiểm ở PinnedClientVerifier).
    let a = rotate_node(&da, a, "Máy A");
    let a1 = a.fingerprint().to_owned();
    assert_ne!(a0, a1);
    a.write("chi", "2", json!(2)).unwrap();
    let (_, served) = sync_to(&a, &b, b.fingerprint(), ip).await.unwrap();
    assert_eq!(served.peer, a1);
    assert_eq!(served.report.rows, 1, "chỉ bản ghi mới - con trỏ đã chuyển");
    let d = b.devices();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].fingerprint, a1);
    assert_eq!(
        (d[0].alias.as_str(), d[0].paired_at),
        (before.alias.as_str(), before.paired_at)
    );
    assert_eq!(
        d[0].access, lim,
        "quyền giữ nguyên, không nâng được bằng thay khoá"
    );
    assert!(b.replica.store().cursor(&a1).unwrap().seq >= cursor0.seq);
    let log = b.key_rotations();
    assert_eq!(log.len(), 1);
    assert_eq!(
        (log[0].fingerprint.as_str(), log[0].replaced_by.as_deref()),
        (a0.as_str(), Some(a1.as_str()))
    );

    // Lần 2: A đổi khoá, B GỌI A theo vân tay đang ghim (kiểm ở PinnedServerVerifier).
    let a = rotate_node(&da, a, "Máy A");
    let a2 = a.fingerprint().to_owned();
    let (_, served) = sync_to(&b, &a, &a1, ip).await.unwrap();
    assert_eq!(served.peer, b.fingerprint());
    assert_eq!(b.devices()[0].fingerprint, a2);
    assert_eq!(
        b.key_rotations()[0].replaced_by.as_deref(),
        Some(a2.as_str())
    );
    // Phía A không đổi gì về B.
    assert_eq!(a.devices()[0].fingerprint, b.fingerprint());

    // Mở lại B: thiết bị và nhật ký thay khoá còn trên đĩa; vân tay cũ hết tin cậy.
    let fb = b.fingerprint().to_owned();
    drop(b);
    let b = node(&db, "Máy B", 3);
    assert_eq!(b.devices()[0].fingerprint, a2);
    assert_eq!(b.key_rotations().len(), 2);
    assert!(b.devices.is_retired(&a0) && b.devices.is_retired(&a1));
    assert_eq!(
        sync_to(&b, &a, &a1, ip).await.unwrap_err(),
        Error::PairingRejected
    );

    // Máy lạ mang chứng thư thay khoá của chính nó ⇒ B từ chối, kho không đổi.
    let dt = tmp("rot-thief");
    std::fs::create_dir_all(&dt).unwrap();
    // (Ca "gốc đã thay" ở mức chuỗi: `rotation::tests::goc_da_thay_hoac_da_go_khong_lam_goc`.) Ở đây: máy lạ tự đổi khoá.
    let stranger = node(&dt, "Lạ", 3);
    let stranger = rotate_node(&dt, stranger, "Lạ");
    assert!(sync_to(&stranger, &b, &fb, ip).await.is_err());
    assert_eq!(b.devices().len(), 1);
    for d in [da, db, dt] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nhap_tep_ro_mot_luot_khong_sot_tep_tam_va_don_tan_du() {
    let d = tmp("nhap-ro");
    let n = node(&d, "Máy A", 1);
    let body: Vec<u8> = (0..2 * file::CHUNK_SIZE + 3).map(|i| i as u8).collect();
    let src = d.join("anh.bin");
    std::fs::write(&src, &body).unwrap();
    let h = n.file_import(&src).await.unwrap();
    assert_eq!(h, file::hash_hex(&body));
    assert_eq!(n.file_import(&src).await.unwrap(), h, "nhập lại không đổi");
    let blobs = d.join("data").join("blobs");
    let names = |p: &Path| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(p)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        names(&blobs),
        vec![h.clone()],
        "chỉ còn tệp khối, không tệp tạm"
    );
    assert_eq!(std::fs::read(n.file_path(&h).unwrap()).unwrap(), body);
    assert!(matches!(
        n.file_import(&d.join("khong-co.bin")).await,
        Err(Error::Io(std::io::ErrorKind::NotFound))
    ));
    assert_eq!(
        names(&blobs),
        vec![h.clone()],
        "nhập lỗi cũng không sót tệp tạm"
    );
    drop(n);
    // Tắt giữa lúc nhập ⇒ tệp tạm sót lại bị dọn khi mở lại.
    std::fs::write(blobs.join(format!("{}.import", "0".repeat(32))), b"do").unwrap();
    let _n = node(&d, "Máy A", 1);
    assert_eq!(names(&blobs), vec![h]);
}
