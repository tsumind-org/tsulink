//! Kiểm thử `.tsubak` - `LOCAL_SYNC.md` mục 10: xuất rồi nhập lại khớp từng byte; sai mật khẩu ⇒ lỗi rõ, không hỏng.

use super::*;

const APP: &str = "qulythuchi";
const PW: &str = "Mật khẩu sao lưu 2026";
const NOW: u64 = 1_795_000_000;

fn entries() -> Vec<Entry> {
    vec![
        Entry {
            path: "data/thu-chi.csv".into(),
            data: "ngay,so_tien,ghi_chu\n26/11/2026,-45000,Cà phê\n"
                .as_bytes()
                .to_vec(),
        },
        Entry {
            path: "data/cai-dat.json".into(),
            data: br#"{"tien_te":"VND"}"#.to_vec(),
        },
        Entry {
            path: "files/hoa-don/1.bin".into(),
            data: (0..200_000u32).map(|i| (i * 31 + 7) as u8).collect(),
        },
        Entry {
            path: "rong.txt".into(),
            data: Vec::new(),
        },
    ]
}

/// Chi phí KDF thấp nhất cho phép (2 lượt / 19 MiB) để test nhanh; mặc định thật là 3 lượt / 64 MiB.
fn export_fast(pw: Option<&str>) -> Vec<u8> {
    export_with_cost(APP, 3, &entries(), pw, NOW, crypto::KDF_MIN).unwrap()
}

#[test]
fn khong_ma_hoa_khu_hoi_tung_byte_va_mo_bang_trinh_giai_nen_thuong() {
    let bytes = export(APP, 3, &entries(), None, NOW).unwrap();
    assert_eq!(
        inspect(&bytes).unwrap(),
        Info {
            app: APP.into(),
            encrypted: false,
            schema_version: Some(3),
        }
    );
    let b = import(&bytes, APP, None).unwrap();
    assert_eq!(b.entries, entries());
    assert_eq!(b.manifest.schema_version, 3);
    assert_eq!(b.manifest.created_at, NOW);
    // Định dạng mở: zip thường đọc được bản kê + tệp CSV.
    let mut z = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut csv = String::new();
    z.by_name("data/thu-chi.csv")
        .unwrap()
        .read_to_string(&mut csv)
        .unwrap();
    assert!(csv.contains("Cà phê"));
    assert!(z.by_name(MANIFEST).is_ok());
}

#[test]
fn co_ma_hoa_khu_hoi_tung_byte_va_khong_lo_ten_tep() {
    let bytes = export_fast(Some(PW));
    let info = inspect(&bytes).unwrap();
    assert!(info.encrypted);
    assert_eq!(info.schema_version, None, "bản mã giấu lược đồ");
    let z = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let names: Vec<_> = z.file_names().map(|n| n.unwrap().into_owned()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(!String::from_utf8_lossy(&bytes).contains("thu-chi"));
    let b = import(&bytes, APP, Some(PW)).unwrap();
    assert_eq!(b.entries, entries());
    // Mật khẩu gõ dạng NFD (macOS/iOS) vẫn mở được.
    use unicode_normalization::UnicodeNormalization;
    let nfd: String = PW.nfd().collect();
    assert_ne!(nfd, PW);
    assert_eq!(import(&bytes, APP, Some(&nfd)).unwrap().entries, entries());
}

#[test]
fn mac_dinh_dung_argon2id_64mib_3_luot() {
    let bytes = export(APP, 1, &entries()[..1], Some(PW), NOW).unwrap();
    let mut z = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut m = String::new();
    z.by_name(MANIFEST).unwrap().read_to_string(&mut m).unwrap();
    let v: serde_json::Value = serde_json::from_str(&m).unwrap();
    assert_eq!(v["kdf"]["alg"], "argon2id13");
    assert_eq!(v["kdf"]["ops"], 3);
    assert_eq!(v["kdf"]["mem"], 64 * 1024 * 1024);
}

#[test]
fn sai_hoac_thieu_mat_khau_bao_loi_ro() {
    let bytes = export_fast(Some(PW));
    assert_eq!(
        import(&bytes, APP, Some("mật khẩu sai hoàn toàn")).unwrap_err(),
        Error::WrongPassword
    );
    assert_eq!(import(&bytes, APP, None).unwrap_err(), Error::WrongPassword);
    // Tệp không bị đổi sau lần mở sai.
    assert_eq!(import(&bytes, APP, Some(PW)).unwrap().entries, entries());
}

#[test]
fn mat_khau_yeu_bi_tu_choi() {
    assert_eq!(
        export(APP, 1, &entries(), Some("ngan"), NOW).unwrap_err(),
        Error::WeakPassword
    );
}

/// Sửa một byte trong một tệp của zip (giữ khuôn zip hợp lệ bằng cách ghi lại).
fn rewrite(bytes: &[u8], f: impl Fn(&str, &mut Vec<u8>)) -> Vec<u8> {
    let files = read_zip(bytes).unwrap();
    let mut owned: Vec<(String, Vec<u8>)> = files;
    for (n, d) in &mut owned {
        f(n, d);
    }
    let refs: Vec<(&str, &[u8])> = owned
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    write_zip(&refs).unwrap()
}

#[test]
fn ban_ma_bi_sua_bi_tu_choi() {
    let bytes = export_fast(Some(PW));
    let bad = rewrite(&bytes, |n, d| {
        if n == PAYLOAD {
            let i = d.len() - 5;
            d[i] ^= 1;
        }
    });
    assert_eq!(
        import(&bad, APP, Some(PW)).unwrap_err(),
        Error::Backup(Fault::ChecksumMismatch)
    );
}

#[test]
fn tep_khong_ma_hoa_bi_sua_bi_tu_choi() {
    let bytes = export(APP, 1, &entries(), None, NOW).unwrap();
    let bad = rewrite(&bytes, |n, d| {
        if n == "data/cai-dat.json" {
            d[2] ^= 1;
        }
    });
    assert_eq!(
        import(&bad, APP, None).unwrap_err(),
        Error::Backup(Fault::ChecksumMismatch)
    );
    let extra = rewrite(&bytes, |_, _| {});
    let mut files = read_zip(&extra).unwrap();
    files.push(("la.txt".into(), b"x".to_vec()));
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    assert!(import(&write_zip(&refs).unwrap(), APP, None).is_err());
}

#[test]
fn sai_app_bi_tu_choi() {
    let bytes = export(APP, 1, &entries(), None, NOW).unwrap();
    assert_eq!(
        import(&bytes, "sound-db", None).unwrap_err(),
        Error::Backup(Fault::WrongApp)
    );
    let enc = export_fast(Some(PW));
    assert!(import(&enc, "sound-db", Some(PW)).is_err());
}

#[test]
fn duong_dan_khong_an_toan_bi_tu_choi_ca_khi_xuat_va_nhap() {
    for p in [
        "../thoat.txt",
        "/tuyet-doi",
        "a/../../b",
        "a\\b",
        "C:/x",
        "",
        "a//b",
        "./a",
        MANIFEST,
        PAYLOAD,
        "a\nb",
    ] {
        let e = vec![Entry {
            path: p.into(),
            data: b"x".to_vec(),
        }];
        assert!(export(APP, 1, &e, None, NOW).is_err(), "xuất {p:?}");
    }
    // Zip độc tự dựng (không qua export) có đường dẫn thoát thư mục.
    let m = br#"{"format":"tsubak","v":1,"app":"qulythuchi","schema_version":1,"created_at":0,"encrypted":false,"entries":[{"path":"../x","size":1,"sha256":"2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881"}]}"#;
    let evil = write_zip(&[(MANIFEST, m), ("../x", b"x")]).unwrap();
    assert_eq!(
        import(&evil, APP, None).unwrap_err(),
        Error::Backup(Fault::UnsafePath)
    );
}

#[test]
fn trung_ten_bi_tu_choi() {
    let e = vec![
        Entry {
            path: "a".into(),
            data: vec![1],
        },
        Entry {
            path: "a".into(),
            data: vec![2],
        },
    ];
    assert_eq!(
        export(APP, 1, &e, None, NOW).unwrap_err(),
        Error::Backup(Fault::DuplicatePath)
    );
}

#[test]
fn khong_phai_tsubak() {
    assert!(inspect(b"khong phai zip").is_err());
    let z = write_zip(&[("a.txt", b"x")]).unwrap();
    assert_eq!(inspect(&z).unwrap_err(), Error::Backup(Fault::NotTsubak));
    let wrong = write_zip(&[(MANIFEST, br#"{"format":"khac","v":1}"#)]).unwrap();
    assert_eq!(
        inspect(&wrong).unwrap_err(),
        Error::Backup(Fault::NotTsubak)
    );
    let v2 = write_zip(&[(MANIFEST, br#"{"format":"tsubak","v":2}"#)]).unwrap();
    assert_eq!(
        inspect(&v2).unwrap_err(),
        Error::Backup(Fault::UnsupportedVersion)
    );
}

#[test]
fn ghi_nguyen_tu() {
    let dir = std::env::temp_dir().join(format!("tsubak-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("sao-luu.tsubak");
    write_atomic(&p, b"lan 1").unwrap();
    write_atomic(&p, b"lan 2").unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), b"lan 2");
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(left.len(), 1, "không để lại tệp tạm");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).unwrap();
    let d = std::env::temp_dir().join(format!("tsubak-{tag}-{:016x}", u64::from_le_bytes(r)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn ghi_tep_tu_nguon_dia_roi_bung_ra_thu_muc_khop_tung_byte() {
    let dir = tmp_dir("bung");
    let src = dir.join("anh.bin");
    let e = entries();
    std::fs::write(&src, &e[2].data).unwrap();
    let out = dir.join("sao-luu.tsubak");
    let sources = vec![
        (e[0].path.clone(), Source::Bytes(e[0].data.clone())),
        (e[1].path.clone(), Source::Bytes(e[1].data.clone())),
        (e[2].path.clone(), Source::File(src)),
        (e[3].path.clone(), Source::Bytes(Vec::new())),
    ];
    let m = write_file(&out, APP, 4, sources, None, NOW).unwrap();
    assert_eq!(m.entries.len(), 4);
    assert!(!m.encrypted);
    assert_eq!(inspect_file(&out).unwrap().schema_version, Some(4));
    assert_eq!(read_file(&out, APP, None).unwrap().entries, e);
    let dest = dir.join("bung");
    assert_eq!(extract(&out, APP, None, &dest).unwrap(), m);
    for x in &e {
        assert_eq!(
            std::fs::read(dest.join(&x.path)).unwrap(),
            x.data,
            "{}",
            x.path
        );
    }
    // Thư mục đích đã có ⇒ từ chối, không ghi đè.
    assert_eq!(
        extract(&out, APP, None, &dest).unwrap_err(),
        Error::Backup(Fault::Destination)
    );
    // Sai app ⇒ không để lại thư mục dở.
    let d2 = dir.join("bung2");
    assert_eq!(
        extract(&out, "sound-db", None, &d2).unwrap_err(),
        Error::Backup(Fault::WrongApp)
    );
    assert!(!d2.exists());
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // Tệp nguồn không có ⇒ lỗi Io, không tạo tệp đích.
    let out2 = dir.join("khong.tsubak");
    assert!(matches!(
        write_file(
            &out2,
            APP,
            1,
            vec![("a".into(), Source::File(dir.join("khong-co")))],
            None,
            NOW
        ),
        Err(Error::Io(_))
    ));
    assert!(!out2.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ma_phu_on_dinh() {
    // Bảng mã phụ đã phát hành (C ABI tsulink_last_error_detail, Dart TsubakException, .NET) - chỉ THÊM.
    let t = [
        (Fault::NotTsubak, 1),
        (Fault::UnsupportedVersion, 2),
        (Fault::WrongApp, 3),
        (Fault::UnsafePath, 4),
        (Fault::TooLarge, 5),
        (Fault::ChecksumMismatch, 6),
        (Fault::Corrupt, 7),
        (Fault::DuplicatePath, 8),
        (Fault::Destination, 9),
    ];
    for (f, c) in t {
        assert_eq!(f.code(), c, "{f:?}");
        assert_eq!(Error::Backup(f).code(), 11);
        assert_eq!(Error::Backup(f).detail(), c);
    }
    assert_eq!(Error::WrongPassword.detail(), 0);
}

#[test]
fn sua_mot_byte_khong_bao_gio_la_loi_dia_hay_tra_du_lieu() {
    // Zip nằm trong bộ nhớ: deflate/CRC hỏng phải ra lỗi tệp (Bad), không phải Io (người dùng tưởng hỏng đĩa).
    let bytes = export(APP, 3, &entries(), None, NOW).unwrap();
    for i in (0..bytes.len()).step_by(97) {
        let mut b = bytes.clone();
        b[i] ^= 1;
        match import(&b, APP, None) {
            Err(Error::Io(k)) => panic!("byte {i}: lỗi Io {k:?}"),
            Ok(x) => assert_eq!(x.entries, entries(), "byte {i}: trả dữ liệu sai"),
            Err(_) => {}
        }
    }
}
