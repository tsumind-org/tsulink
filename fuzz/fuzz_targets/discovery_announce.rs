//! Lời rao multicast nhận từ mạng nội bộ (bất kỳ máy nào cùng mạng gửi được).
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::net::SocketAddr;
use tsulink::discovery;
use tsulink::tls::PinSet;

fuzz_target!(|data: &[u8]| {
    let pins = PinSet::default();
    let src: SocketAddr = "192.168.1.20:53317".parse().unwrap();
    let own = "A".repeat(64);
    let _ = discovery::parse(data, src, "vn.tsumind.fuzz", &own, &pins);
});
