//! B3 - lời thay khoá `TsuLinkRotation` (ADR-0010 + sửa đổi 1) từ máy chưa tin: bộ đọc DER, chứng thư X.509, kiểm chuỗi.
//! Bất biến: không panic; nhận thì gốc đúng vân tay đang ghim.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| tsulink::fuzzing::rotation(data));
