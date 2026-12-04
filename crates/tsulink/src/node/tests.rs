//! Test trọn đường của mặt tiền [`super::Node`] trên mạng thật: hai thiết bị trong cùng tiến trình, nối qua địa chỉ
//! mạng nội bộ của máy chạy test (loopback bị luật L1 chặn - đúng như app thật). Máy không có địa chỉ nội bộ nào ⇒
//! test tự bỏ qua và in lý do.

use super::*;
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
