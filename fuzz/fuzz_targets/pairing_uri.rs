//! Chuỗi quét từ mã QR `tsulink:1?...` (ai cũng in được một mã QR).
#![no_main]

use libfuzzer_sys::fuzz_target;
use tsulink::pairing::PairingOffer;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = PairingOffer::parse(s, 1_800_000_000);
    }
});
