//! Test biên C ABI không cần mạng hay thư viện mật mã gốc - chạy được dưới Miri (phiếu DP-0007 N3), để Miri soi các
//! khối `unsafe`: chuỗi/mảng vào, con trỏ kết quả, cấp và giải phóng, chặn panic.
//! Chạy: `cargo +nightly miri test -p tsulink-capi --lib miri_tests`.

use super::*;

fn last() -> String {
    // SAFETY: chuỗi theo luồng do thư viện giữ, hợp lệ tới lời gọi kế.
    unsafe { CStr::from_ptr(tsulink_last_error()) }
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn phien_ban_la_chuoi_tinh_hop_le() {
    // SAFETY: chuỗi tĩnh kết thúc NUL.
    let v = unsafe { CStr::from_ptr(tsulink_version()) };
    assert_eq!(v.to_str().unwrap(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn chuoi_vao_null_utf8_hong_va_hop_le() {
    // SAFETY: NULL được phép; chuỗi C hợp lệ sống suốt lời gọi.
    unsafe {
        assert!(cstr(std::ptr::null(), "x").is_err());
        let bad = CString::new(vec![0xC3, 0x28]).unwrap();
        assert!(cstr(bad.as_ptr(), "x").is_err());
        let good = CString::new("bàn phím").unwrap();
        assert_eq!(cstr(good.as_ptr(), "x").unwrap(), "bàn phím");
        assert_eq!(opt_cstr(std::ptr::null(), "x").unwrap(), None);
    }
}

#[test]
fn mang_vao_rong_null_va_co_du_lieu() {
    let d = [1u8, 2, 3];
    // SAFETY: NULL chỉ đi với độ dài 0 hoặc bị từ chối; `d` sống suốt lời gọi.
    unsafe {
        assert_eq!(bytes(std::ptr::null(), 0, "x").unwrap(), &[] as &[u8]);
        assert!(bytes(std::ptr::null(), 5, "x").is_err());
        assert_eq!(bytes(d.as_ptr(), 3, "x").unwrap(), &d);
    }
}

#[test]
fn ket_qua_chuoi_mang_va_doi_tuong_cap_roi_giai_phong_dung_mot_lan() {
    let mut s: *mut c_char = std::ptr::null_mut();
    let (mut b, mut n): (*mut u8, usize) = (std::ptr::null_mut(), 0);
    // SAFETY: ô kết quả là biến cục bộ ghi được; mỗi kết quả giải phóng đúng một lần bằng hàm tương ứng.
    unsafe {
        put_str(&mut s, "xin chào".into()).unwrap();
        assert_eq!(CStr::from_ptr(s).to_str().unwrap(), "xin chào");
        tsulink_string_free(s);
        assert!(put_str(&mut s, "có\0NUL".into()).is_err());
        assert!(put_str(std::ptr::null_mut(), "x".into()).is_err());

        put_opt_str(&mut s, None).unwrap();
        assert!(s.is_null());

        put_bytes(&mut b, &mut n, Some(vec![9; 17])).unwrap();
        assert_eq!(std::slice::from_raw_parts(b, n), &[9; 17]);
        tsulink_bytes_free(b, n);
        put_bytes(&mut b, &mut n, Some(Vec::new())).unwrap();
        tsulink_bytes_free(b, n);
        put_bytes(&mut b, &mut n, None).unwrap();
        assert!(b.is_null() && n == 0);
        assert!(put_bytes(&mut b, std::ptr::null_mut(), None).is_err());

        let mut v = 0u64;
        put(&mut v, 7).unwrap();
        assert_eq!(v, 7);
        assert!(put::<u64>(std::ptr::null_mut(), 7).is_err());

        let mut h: *mut TsulinkCancel = std::ptr::null_mut();
        put_handle(&mut h, TsulinkCancel(CancelToken::new())).unwrap();
        tsulink_cancel_trigger(h);
        tsulink_cancel_free(h);

        // NULL ở mọi hàm giải phóng: không làm gì.
        tsulink_string_free(std::ptr::null_mut());
        tsulink_bytes_free(std::ptr::null_mut(), 0);
        tsulink_cancel_free(std::ptr::null_mut());
        tsulink_cancel_trigger(std::ptr::null());
        tsulink_node_free(std::ptr::null_mut());
    }
}

#[test]
fn the_huy_tu_c_dung_duoc_tu_luong_khac() {
    let c = tsulink_cancel_new();
    // SAFETY: thẻ còn sống tới `cancel_free`; `cancel_of` nhân bản thẻ bên trong nên dùng được sau đó.
    let tok = unsafe { cancel_of(c) }.unwrap();
    struct Ptr(*const TsulinkCancel);
    // SAFETY: thẻ huỷ an toàn luồng (cờ nguyên tử + `Notify`); con trỏ chỉ được dùng khi thẻ còn sống.
    unsafe impl Send for Ptr {}
    let p = Ptr(c);
    std::thread::spawn(move || {
        let p = p;
        // SAFETY: thẻ còn sống (luồng chính chờ join trước khi giải phóng); trigger chỉ đọc.
        unsafe { tsulink_cancel_trigger(p.0) }
    })
    .join()
    .unwrap();
    assert!(tok.is_cancelled());
    // SAFETY: giải phóng đúng một lần.
    unsafe { tsulink_cancel_free(c) };
}

#[test]
fn con_tro_null_bi_tu_choi_co_thong_bao_va_ma() {
    let k = CString::new("k").unwrap();
    // SAFETY: nút NULL và con trỏ kết quả NULL phải bị từ chối trước khi chạm vào.
    unsafe {
        let rc = tsulink_node_write(std::ptr::null(), k.as_ptr(), k.as_ptr(), k.as_ptr());
        assert_eq!(rc, Error::InvalidInput("").code());
        assert!(!last().is_empty());
        let rc = tsulink_node_read(
            std::ptr::null(),
            k.as_ptr(),
            k.as_ptr(),
            std::ptr::null_mut(),
        );
        assert_ne!(rc, 0);
        assert_ne!(tsulink_storage_key_generate(std::ptr::null_mut()), 0);
        let mut fp: *mut c_char = std::ptr::null_mut();
        assert_ne!(tsulink_node_fingerprint(std::ptr::null(), &mut fp), 0);
        assert!(fp.is_null());
    }
}

#[test]
fn panic_bi_chan_o_bien_va_loi_ke_tiep_xoa_thong_bao() {
    let rc = guard(|| panic!("thử"));
    assert_eq!(rc, TSULINK_PANIC);
    assert_eq!(last(), "lỗi nội bộ của tsulink");
    assert_eq!(guard(|| Ok(())), 0);
    assert_eq!(last(), "");
    assert_eq!(tsulink_last_error_detail(), 0);
}
