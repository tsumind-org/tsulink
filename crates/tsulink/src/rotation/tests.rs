//! Ca kiểm thử thay khoá (`LOCAL_SYNC.md` mục 10, ADR-0010 + sửa đổi 1).

use super::*;
use std::collections::HashSet;
use std::sync::Mutex;

#[derive(Debug, Default)]
struct Pins {
    paired: Mutex<HashSet<String>>,
    retired: Mutex<HashSet<String>>,
}

impl Pins {
    fn of(fps: &[&str]) -> Self {
        let p = Pins::default();
        for f in fps {
            p.pair(f);
        }
        p
    }
    fn pair(&self, fp: &str) {
        self.paired.lock().unwrap().insert(fp.to_owned());
    }
    fn retire(&self, fp: &str) {
        self.paired.lock().unwrap().remove(fp);
        self.retired.lock().unwrap().insert(fp.to_owned());
    }
    /// Máy kia chuyển `old` ⇒ `new` như `DeviceStore::replace`.
    fn follow(&self, old: &str, new: &str) {
        self.retire(old);
        self.pair(new);
    }
}

impl PeerPins for Pins {
    fn is_paired(&self, fp: &str) -> bool {
        self.paired.lock().unwrap().contains(fp)
    }
    fn is_retired(&self, fp: &str) -> bool {
        self.retired.lock().unwrap().contains(fp)
    }
}

const NOW: u64 = 1_800_000_000;

fn certs(id: &DeviceIdentity) -> (&[u8], Vec<&[u8]>) {
    (
        id.end_entity_der(),
        id.rotation_cert_der().into_iter().collect(),
    )
}

fn check(id: &DeviceIdentity, pins: &Pins, expected: Option<&str>) -> Option<String> {
    let (ee, others) = certs(id);
    verify(ee, &others, pins, expected, NOW)
}

fn rot(id: &DeviceIdentity, at: u64) -> DeviceIdentity {
    rotate(id, at).unwrap()
}

/// Dựng lại chứng thư thay khoá của `id` với chuỗi đã sửa bởi `edit` (ký lại bằng khoá của `id`).
fn tamper<'a>(id: &'a DeviceIdentity, edit: impl FnOnce(&mut Vec<Step<'a>>)) -> Vec<u8> {
    let rot = id.rotation_cert_der().unwrap();
    let info = parse_cert(rot).unwrap();
    let mut steps = parse_rotation(info.rotation.unwrap()).unwrap();
    edit(&mut steps);
    let key = KeyPair::try_from(id.key_pkcs8_der()).unwrap();
    build_rotation_cert(&key, info.spki, &encode_rotation(&steps)).unwrap()
}

#[test]
fn oid_dung_uuid_bo_quy_uoc_cap() {
    // 2.25.<UUID 4ec82364-0466-4744-b0e3-88ea1c6df3a1 dạng số nguyên>: cung đầu 2*40+25, rồi base-128.
    let n: u128 = 0x4ec8_2364_0466_4744_b0e3_88ea_1c6d_f3a1;
    assert_eq!(n.to_string(), "104718960851444369875132782593149105057");
    let mut groups = vec![(n & 0x7f) as u8];
    let mut x = n >> 7;
    while x > 0 {
        groups.push(((x & 0x7f) as u8) | 0x80);
        x >>= 7;
    }
    groups.push(2 * 40 + 25);
    groups.reverse();
    assert_eq!(ROTATION_OID, groups.as_slice());
}

#[test]
fn thay_mot_lan_duoc_nhan_va_giu_khoa_rieng_moi() {
    let a0 = DeviceIdentity::generate().unwrap();
    let a1 = rot(&a0, NOW);
    assert_ne!(a0.fingerprint(), a1.fingerprint());
    assert!(a1.rotation_cert_der().is_some());
    // Chứng thư đầu cuối trơn, vân tay băm đúng nó.
    assert!(parse_cert(a1.end_entity_der()).unwrap().rotation.is_none());
    assert_eq!(a1.fingerprint(), fingerprint_of(a1.end_entity_der()));
    let pins = Pins::of(&[a0.fingerprint()]);
    assert_eq!(check(&a1, &pins, None).as_deref(), Some(a0.fingerprint()));
    assert_eq!(
        check(&a1, &pins, Some(a0.fingerprint())).as_deref(),
        Some(a0.fingerprint())
    );
    // Lưu rồi nạp lại nguyên khối.
    let back = DeviceIdentity::from_der(a1.cert_der(), a1.key_pkcs8_der()).unwrap();
    assert_eq!(back.fingerprint(), a1.fingerprint());
    assert_eq!(back.rotation_cert_der(), a1.rotation_cert_der());
}

#[test]
fn thay_nhieu_lan_kich_thuoc_khong_tang() {
    let pins_follow = Pins::default();
    let mut id = DeviceIdentity::generate().unwrap();
    pins_follow.pair(id.fingerprint());
    let mut sizes = Vec::new();
    for i in 0..12 {
        let next = rot(&id, NOW + i);
        assert_eq!(
            check(&next, &pins_follow, None).as_deref(),
            Some(id.fingerprint()),
            "lần {i}"
        );
        pins_follow.follow(id.fingerprint(), next.fingerprint());
        sizes.push(next.cert_der().len());
        id = next;
    }
    // Chuỗi tối đa 4 bước, mỗi bước nhúng chứng thư trơn ⇒ từ lần 4 kích thước đứng yên (chỉ lệch vài byte chữ ký).
    let max = *sizes.iter().max().unwrap();
    assert!(max < 3 * 1024, "khối chứng thư {max} byte");
    assert!(sizes[11].abs_diff(sizes[4]) < 16, "{sizes:?}");
}

#[test]
fn ngoai_tuyen_qua_bon_lan_theo_kip_nam_lan_thi_khong() {
    let a0 = DeviceIdentity::generate().unwrap();
    let pins = Pins::of(&[a0.fingerprint()]);
    let mut id = a0.clone();
    for i in 0..4 {
        id = rot(&id, NOW + i);
    }
    assert_eq!(check(&id, &pins, None).as_deref(), Some(a0.fingerprint()));
    let a5 = rot(&id, NOW + 10);
    assert_eq!(check(&a5, &pins, None), None);
}

#[test]
fn chu_ky_sai_bi_tu_choi() {
    let a0 = DeviceIdentity::generate().unwrap();
    let a1 = rot(&a0, NOW);
    let pins = Pins::of(&[a0.fingerprint()]);
    let bad = tamper(&a1, |s| {
        let mut sig = s[0].sig.to_vec();
        let last = sig.len() - 1;
        sig[last] ^= 1;
        s[0].sig = Box::leak(sig.into_boxed_slice());
    });
    assert_eq!(verify(a1.end_entity_der(), &[&bad], &pins, None, NOW), None);
    // Đổi issued_at mà không ký lại ⇒ chữ ký không khớp.
    let bad = tamper(&a1, |s| s[0].issued_at += 1);
    assert_eq!(verify(a1.end_entity_der(), &[&bad], &pins, None, NOW), None);
    // Chuỗi không có chữ ký của khoá cũ: kẻ lạ tự ký bằng khoá của chính nó.
    let evil = DeviceIdentity::generate().unwrap();
    let forged = rot(&evil, NOW);
    let bad = tamper(&forged, |s| s[0].cert = a0.end_entity_der());
    assert_eq!(
        verify(forged.end_entity_der(), &[&bad], &pins, None, NOW),
        None
    );
}

#[test]
fn issued_at_lui_hoac_o_tuong_lai_bi_tu_choi() {
    let a0 = DeviceIdentity::generate().unwrap();
    let pins = Pins::of(&[a0.fingerprint()]);
    // Tương lai quá 1 ngày so với máy kiểm.
    let a1 = rot(&a0, NOW + MAX_FUTURE_SECS + 5);
    assert_eq!(check(&a1, &pins, None), None);
    let a1 = rot(&a0, NOW + MAX_FUTURE_SECS);
    assert!(check(&a1, &pins, None).is_some());
    // issued_at lùi giữa hai bước: dựng chuỗi bằng tay với đồng hồ máy đổi khoá chạy lùi.
    let b0 = DeviceIdentity::generate().unwrap();
    let b1 = rot(&b0, NOW);
    let b2 = rot(&b1, NOW + 100);
    let pins = Pins::of(&[b0.fingerprint()]);
    assert!(check(&b2, &pins, None).is_some());
    let steps = |id: &DeviceIdentity| {
        let rot = id.rotation_cert_der().unwrap().to_vec();
        let info = parse_cert(&rot).unwrap();
        parse_rotation(info.rotation.unwrap())
            .unwrap()
            .into_iter()
            .map(|s| s.issued_at)
            .collect::<Vec<_>>()
    };
    assert_eq!(steps(&b2), vec![NOW, NOW + 100]);
    // Đồng hồ lùi lúc thay: rotate() tự đẩy issued_at lên quá bước trước.
    let b3 = rot(&b2, NOW - 1000);
    assert_eq!(steps(&b3), vec![NOW, NOW + 100, NOW + 101]);
}

#[test]
fn qua_bon_buoc_hoac_qua_8kib_bi_tu_choi_truoc_khi_phan_tich() {
    let a0 = DeviceIdentity::generate().unwrap();
    let a1 = rot(&a0, NOW);
    let pins = Pins::of(&[a0.fingerprint()]);
    let five = tamper(&a1, |s| {
        let st = s[0].clone();
        s.extend(std::iter::repeat_n(st, 4));
    });
    assert_eq!(
        verify(a1.end_entity_der(), &[&five], &pins, None, NOW),
        None
    );
    // Giá trị 8 KiB + 1 ⇒ từ chối dù nội dung là gì.
    let big = vec![0x30; MAX_EXT_LEN + 1];
    assert_eq!(parse_rotation(&big), None);
    // Một chuỗi hợp lệ được độn tới đúng 8 KiB vẫn qua bước kiểm cỡ (rồi mới phân tích).
    let ext = parse_cert(a1.rotation_cert_der().unwrap())
        .unwrap()
        .rotation
        .unwrap()
        .to_vec();
    assert!(ext.len() < MAX_EXT_LEN);
    assert!(parse_rotation(&ext).is_some());
}

#[test]
fn goc_da_thay_hoac_da_go_khong_lam_goc() {
    let a0 = DeviceIdentity::generate().unwrap();
    let a1 = rot(&a0, NOW);
    // Chủ thật đã thay a0 ⇒ a1 ở máy kia; kẻ giữ khoá a0 thử "thay khoá" lần hai sang khoá của nó.
    let pins = Pins::of(&[a0.fingerprint()]);
    pins.follow(a0.fingerprint(), a1.fingerprint());
    let thief = rot(&a0, NOW + 5);
    assert_eq!(check(&thief, &pins, None), None);
    // Thiết bị đã gỡ (máy mất) không quay lại bằng thay khoá.
    let b0 = DeviceIdentity::generate().unwrap();
    let pins = Pins::of(&[b0.fingerprint()]);
    pins.retire(b0.fingerprint());
    assert_eq!(check(&rot(&b0, NOW), &pins, None), None);
}

#[test]
fn khoa_dich_trung_thiet_bi_khac_hoac_da_thay_bi_tu_choi() {
    let a0 = DeviceIdentity::generate().unwrap();
    let a1 = rot(&a0, NOW);
    // Khoá đích là vân tay của một thiết bị khác đã ghép đôi.
    let pins = Pins::of(&[a0.fingerprint(), a1.fingerprint()]);
    assert_eq!(check(&a1, &pins, None), None);
    // Khoá đích nằm trong danh sách đã thay/đã gỡ.
    let pins = Pins::of(&[a0.fingerprint()]);
    pins.retired
        .lock()
        .unwrap()
        .insert(a1.fingerprint().to_owned());
    assert_eq!(check(&a1, &pins, None), None);
    // Hai bước của chuỗi cùng đang ghim (gộp hai thiết bị) ⇒ từ chối.
    let a2 = rot(&a1, NOW + 1);
    let pins = Pins::of(&[a0.fingerprint(), a1.fingerprint()]);
    assert_eq!(check(&a2, &pins, None), None);
}

#[test]
fn may_khach_bat_goc_dung_thiet_bi_dang_goi() {
    let a0 = DeviceIdentity::generate().unwrap();
    let b0 = DeviceIdentity::generate().unwrap();
    let a1 = rot(&a0, NOW);
    let pins = Pins::of(&[a0.fingerprint(), b0.fingerprint()]);
    assert_eq!(check(&a1, &pins, Some(b0.fingerprint())), None);
    assert!(check(&a1, &pins, Some(a0.fingerprint())).is_some());
}

#[test]
fn chung_thu_thu_hai_phai_cung_khoa_va_dung_hai_chung_thu() {
    let a0 = DeviceIdentity::generate().unwrap();
    let a1 = rot(&a0, NOW);
    let pins = Pins::of(&[a0.fingerprint()]);
    let other = rot(&a0, NOW + 1); // cùng chuỗi hợp lệ, khoá khác
    let (ee, _) = certs(&a1);
    // SPKI chứng thư thay khoá khác đầu cuối.
    assert_eq!(
        verify(ee, &[other.rotation_cert_der().unwrap()], &pins, None, NOW),
        None
    );
    // Quá 2 chứng thư, hoặc thiếu chứng thư thay khoá.
    let r = a1.rotation_cert_der().unwrap();
    assert_eq!(verify(ee, &[r, r], &pins, None, NOW), None);
    assert_eq!(verify(ee, &[], &pins, None, NOW), None);
    // Đầu cuối mang luôn phần mở rộng (khuôn v1.1.0 bị bỏ) ⇒ từ chối.
    assert_eq!(verify(r, &[r], &pins, None, NOW), None);
    // Nạp danh tính với chứng thư thay khoá lệch khoá ⇒ lỗi.
    let mut blob = a1.end_entity_der().to_vec();
    blob.extend_from_slice(other.rotation_cert_der().unwrap());
    assert_eq!(
        DeviceIdentity::from_der(&blob, a1.key_pkcs8_der()).unwrap_err(),
        Error::Identity
    );
    let mut blob = a1.cert_der().to_vec();
    blob.push(0);
    assert_eq!(
        DeviceIdentity::from_der(&blob, a1.key_pkcs8_der()).unwrap_err(),
        Error::Identity
    );
}

#[test]
fn bo_doc_der_chat() {
    let ok = |b: &[u8]| Reader::new(b).any().map(|(t, c, _)| (t, c.to_vec()));
    assert_eq!(ok(&[0x04, 0x01, 0xaa]), Some((0x04, vec![0xaa])));
    assert_eq!(ok(&[0x04, 0x80]), None, "độ dài không xác định");
    assert_eq!(
        ok(&[0x04, 0x81, 0x05, 0, 0, 0, 0, 0]),
        None,
        "lẽ ra dạng ngắn"
    );
    assert_eq!(
        ok(&[0x04, 0x82, 0x00, 0x81]),
        None,
        "độ dài không tối thiểu"
    );
    assert_eq!(ok(&[0x04, 0x02, 0xaa]), None, "thiếu byte");
    assert_eq!(ok(&[0x1f, 0x01, 0x00]), None, "thẻ nhiều byte");
    assert_eq!(ok(&[0x04, 0x85, 1, 0, 0, 0, 0]), None, "độ dài 5 byte");
    let int = |b: &[u8]| Reader::new(b).uint();
    assert_eq!(int(&[0x02, 0x01, 0x05]), Some(5));
    assert_eq!(int(&[0x02, 0x02, 0x00, 0x80]), Some(128));
    assert_eq!(int(&[0x02, 0x02, 0x00, 0x05]), None, "số 0 thừa");
    assert_eq!(int(&[0x02, 0x01, 0x80]), None, "âm");
    assert_eq!(int(&[0x02, 0x00]), None);
    assert_eq!(
        int(&[0x02, 0x09, 0, 0xff, 0, 0, 0, 0, 0, 0, 0]),
        None,
        "> i64"
    );
    for v in [0, 1, 127, 128, 255, 256, i64::MAX as u64] {
        assert_eq!(int(&uint_der(v)), Some(v));
    }
    // Độ dài dạng dài mã hoá đúng.
    let long = tlv(T_OCTETS, &[7u8; 300]);
    assert_eq!(&long[..4], &[0x04, 0x82, 0x01, 0x2c]);
    assert_eq!(ok(&long).unwrap().1.len(), 300);
}

#[test]
fn chi_nhan_alg_va_phien_ban_da_biet() {
    let a1 = rot(&DeviceIdentity::generate().unwrap(), NOW);
    let ext = parse_cert(a1.rotation_cert_der().unwrap())
        .unwrap()
        .rotation
        .unwrap()
        .to_vec();
    let mut r = Reader::new(&ext);
    let body = r.content(T_SEQ).unwrap();
    let mut b = Reader::new(body);
    b.uint().unwrap();
    b.content(T_UTF8).unwrap();
    let (_, chain) = b.take(T_SEQ).unwrap();
    let mk = |v: u64, alg: &str| {
        tlv(
            T_SEQ,
            &concat(&[&uint_der(v), &tlv(T_UTF8, alg.as_bytes()), chain]),
        )
    };
    assert!(parse_rotation(&mk(1, ALG)).is_some());
    assert!(parse_rotation(&mk(2, ALG)).is_none());
    assert!(parse_rotation(&mk(1, "ed25519")).is_none());
    assert!(
        parse_rotation(&tlv(
            T_SEQ,
            &concat(&[&uint_der(1), &tlv(T_UTF8, ALG.as_bytes()), &tlv(T_SEQ, &[])])
        ))
        .is_none()
    );
}

// ---- Vector chéo conformance/rotation-vector-1.json (cho app ngoài Rust) ----

fn hexs(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhexs(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// Sinh lại vector (chỉ khi cố ý: vector đã phát hành KHÔNG đổi - AGENTS.md B.3).
/// `cargo test -p tsulink --lib sinh_rotation_vector -- --ignored`
#[test]
#[ignore = "chỉ chạy tay khi tạo vector mới"]
fn sinh_rotation_vector() {
    let a0 = DeviceIdentity::generate().unwrap();
    let a1 = rot(&a0, NOW - 200);
    let a2 = rot(&a1, NOW - 100);
    let bad_sig = tamper(&a2, |s| {
        let mut sig = s[1].sig.to_vec();
        sig[10] ^= 0x40;
        s[1].sig = Box::leak(sig.into_boxed_slice());
    });
    let future = rot(&a1, NOW + MAX_FUTURE_SECS + 1);
    let v = serde_json::json!({
        "spec": "LOCAL_SYNC.md v1.2.0 (HD-0031) - Thay khoá thiết bị, chứng thư thay khoá thứ hai",
        "oid": "2.25.104718960851444369875132782593149105057",
        "now": NOW,
        "pinned": a0.fingerprint(),
        "valid": {
            "end_entity": hexs(a2.end_entity_der()),
            "rotation_cert": hexs(a2.rotation_cert_der().unwrap()),
            "fingerprint": a2.fingerprint(),
            "expect_root": a0.fingerprint(),
            "steps_fingerprints": [a0.fingerprint(), a1.fingerprint()],
        },
        "invalid": [
            {"name": "chu-ky-buoc-2-sai", "end_entity": hexs(a2.end_entity_der()), "rotation_cert": hexs(&bad_sig)},
            {"name": "spki-lech", "end_entity": hexs(a1.end_entity_der()), "rotation_cert": hexs(a2.rotation_cert_der().unwrap())},
            {"name": "issued-at-tuong-lai", "end_entity": hexs(future.end_entity_der()), "rotation_cert": hexs(future.rotation_cert_der().unwrap())},
        ],
    });
    let p = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../conformance/rotation-vector-1.json"
    );
    std::fs::write(p, serde_json::to_string_pretty(&v).unwrap() + "\n").unwrap();
}

#[test]
fn rotation_vector_1_khop() {
    let v: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../conformance/rotation-vector-1.json"
    ))
    .unwrap();
    let now = v["now"].as_u64().unwrap();
    let pinned = v["pinned"].as_str().unwrap();
    let pins = Pins::of(&[pinned]);
    let ok = &v["valid"];
    let ee = unhexs(ok["end_entity"].as_str().unwrap());
    let rot = unhexs(ok["rotation_cert"].as_str().unwrap());
    assert_eq!(fingerprint_of(&ee), ok["fingerprint"].as_str().unwrap());
    assert_eq!(
        verify(&ee, &[&rot], &pins, None, now).as_deref(),
        ok["expect_root"].as_str()
    );
    for bad in v["invalid"].as_array().unwrap() {
        let ee = unhexs(bad["end_entity"].as_str().unwrap());
        let rot = unhexs(bad["rotation_cert"].as_str().unwrap());
        assert_eq!(
            verify(&ee, &[&rot], &pins, None, now),
            None,
            "{}",
            bad["name"]
        );
    }
}
