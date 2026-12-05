//! B8 - tệp trên đĩa của chính app (kho rõ + kho mã hoá) bị sửa, cắt hay thay: mở không panic; mở được thì nhất quán
//! và ghi tiếp được. Chi tiết: `tsulink::fuzzing::store`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::path::PathBuf;
use std::sync::OnceLock;

fn scratch() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        std::env::temp_dir().join(format!("tsulink-fuzz-kho-{}", std::process::id()))
    })
}

fuzz_target!(|data: &[u8]| {
    tsulink::fuzzing::store(scratch(), data);
});
