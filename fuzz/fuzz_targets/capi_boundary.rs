//! B9 - biên C ABI: app gọi với chuỗi tuỳ ý (UTF-8 hỏng, JSON hỏng, rỗng), NULL ở chỗ được phép NULL, mảng byte độ
//! dài tuỳ ý. Dữ liệu fuzz là chuỗi lệnh `[mã lệnh][đối số...]`, đối số chuỗi kết thúc bằng byte 0. Bất biến: không
//! panic thoát ra, mã trả về khác 0 luôn có `tsulink_last_error` hợp lệ, mọi kết quả trả ra giải phóng được đúng một lần.
//! Không gọi hàm chạm đường dẫn tuỳ ý (nhập/xuất tệp) hay mạng.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::ffi::{CStr, CString, c_char};
use std::sync::OnceLock;
use tsulink_capi as c;

struct NodePtr(*mut c::TsulinkNode);
// SAFETY: `TsulinkNode` bọc `Arc<Node>` an toàn luồng; con trỏ sống suốt tiến trình fuzz.
unsafe impl Send for NodePtr {}
// SAFETY: như trên - các hàm C ABI nhận `*const` và tự đồng bộ bên trong.
unsafe impl Sync for NodePtr {}

fn node() -> *const c::TsulinkNode {
    static N: OnceLock<NodePtr> = OnceLock::new();
    N.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("tsulink-fuzz-capi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut cert, mut cert_len, mut key, mut key_len) =
            (std::ptr::null_mut(), 0, std::ptr::null_mut(), 0);
        // SAFETY: mọi con trỏ kết quả trỏ tới biến cục bộ ghi được.
        assert_eq!(
            unsafe {
                c::tsulink_identity_generate(&mut cert, &mut cert_len, &mut key, &mut key_len)
            },
            0
        );
        let cfg = CString::new(
            serde_json::json!({"data_dir": dir, "app": "fuzz", "alias": "F", "schema_version": 1})
                .to_string(),
        )
        .expect("cfg");
        let mut n = std::ptr::null_mut();
        // SAFETY: chuỗi/mảng vào hợp lệ, `n` ghi được.
        assert_eq!(
            unsafe { c::tsulink_node_open(cfg.as_ptr(), cert, cert_len, key, key_len, &mut n) },
            0
        );
        // SAFETY: mảng do thư viện trả, giải phóng đúng một lần.
        unsafe {
            c::tsulink_bytes_free(cert, cert_len);
            c::tsulink_bytes_free(key, key_len);
        }
        NodePtr(n)
    })
    .0
}

/// Đọc đối số từ dữ liệu fuzz.
struct Args<'a>(&'a [u8]);

impl<'a> Args<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }
    /// Chuỗi C (tới byte 0 hoặc hết); byte đầu 0xFF ⇒ NULL.
    fn cstr(&mut self) -> Option<CString> {
        if self.0.first() == Some(&0xFF) {
            self.0 = &self.0[1..];
            return None;
        }
        let end = self.0.iter().position(|&b| b == 0).unwrap_or(self.0.len());
        let s = CString::new(&self.0[..end]).expect("không có byte 0");
        self.0 = self.0.get(end + 1..).unwrap_or_default();
        Some(s)
    }
    fn bytes(&mut self) -> &'a [u8] {
        let n = usize::from(self.byte().unwrap_or(0)) * 4;
        let (a, b) = self.0.split_at(n.min(self.0.len()));
        self.0 = b;
        a
    }
}

fn p(s: &Option<CString>) -> *const c_char {
    s.as_ref().map_or(std::ptr::null(), |s| s.as_ptr())
}

fn check(rc: i32) {
    if rc != 0 {
        // Chuỗi theo luồng do thư viện giữ, sống tới lời gọi kế.
        let e = c::tsulink_last_error();
        assert!(!e.is_null(), "mã lỗi {rc} mà không có thông báo");
        // SAFETY: như trên.
        let _ = unsafe { CStr::from_ptr(e) }
            .to_str()
            .expect("thông báo lỗi UTF-8");
    }
}

fn free_str(s: *mut c_char) {
    // SAFETY: chuỗi do thư viện trả (hoặc NULL), giải phóng đúng một lần.
    unsafe { c::tsulink_string_free(s) };
}

fuzz_target!(|data: &[u8]| {
    let n = node();
    let mut a = Args(data);
    for _ in 0..32 {
        let Some(op) = a.byte() else { break };
        let mut out: *mut c_char = std::ptr::null_mut();
        let mut flag = 0i32;
        // SAFETY (mọi lời gọi dưới): `n` là nút còn sống; chuỗi vào là CString hợp lệ hoặc NULL; mảng vào trỏ tới dữ
        // liệu fuzz đúng độ dài; con trỏ kết quả trỏ tới biến cục bộ ghi được.
        let rc = unsafe {
            match op % 10 {
                0 => {
                    let (t, k, v) = (a.cstr(), a.cstr(), a.cstr());
                    c::tsulink_node_write(n, p(&t), p(&k), p(&v))
                }
                1 => {
                    let (t, k) = (a.cstr(), a.cstr());
                    c::tsulink_node_delete(n, p(&t), p(&k))
                }
                2 => {
                    let (t, k) = (a.cstr(), a.cstr());
                    c::tsulink_node_read(n, p(&t), p(&k), &mut out)
                }
                3 => {
                    let after = u64::from(a.byte().unwrap_or(0));
                    let limit = u32::from(a.byte().unwrap_or(0));
                    c::tsulink_node_changes_after(n, after, limit, &mut out)
                }
                4 => {
                    let id = a.cstr();
                    let b = a.bytes();
                    let ptr = if b.is_empty() && op & 0x80 != 0 {
                        std::ptr::null()
                    } else {
                        b.as_ptr()
                    };
                    c::tsulink_node_doc_merge(n, p(&id), ptr, b.len())
                }
                5 => {
                    let id = a.cstr();
                    let (mut b, mut len) = (std::ptr::null_mut(), 0usize);
                    let rc = c::tsulink_node_doc_save(n, p(&id), &mut b, &mut len);
                    c::tsulink_bytes_free(b, len);
                    rc
                }
                6 => {
                    let (fp, acc) = (a.cstr(), a.cstr());
                    c::tsulink_node_set_device_access(n, p(&fp), p(&acc), &mut flag)
                }
                7 => {
                    let fp = a.cstr();
                    c::tsulink_node_remove_device(n, p(&fp), &mut flag)
                }
                8 => {
                    let h = a.cstr();
                    c::tsulink_node_file_has(n, p(&h), &mut flag)
                }
                _ => {
                    // Con trỏ kết quả NULL / nút NULL phải bị từ chối, không ghi vào NULL.
                    let (t, k) = (a.cstr(), a.cstr());
                    let rc = c::tsulink_node_read(n, p(&t), p(&k), std::ptr::null_mut());
                    assert_ne!(rc, 0, "con trỏ kết quả NULL phải bị từ chối");
                    check(rc);
                    c::tsulink_node_write(std::ptr::null(), p(&t), p(&k), p(&t))
                }
            }
        };
        check(rc);
        free_str(out);
    }
    // Giới hạn kích thước kho giữa các lượt (fuzz chạy hàng triệu lượt trên cùng một nút).
    let mut cnt = 0u64;
    // SAFETY: như trên.
    unsafe { c::tsulink_node_purge_tombstones(n, &mut cnt) };
});
