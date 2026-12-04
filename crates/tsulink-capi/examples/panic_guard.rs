//! Kiểm lớp chặn panic trên ĐÚNG profile phát hành: `cargo run --release -p tsulink-capi --example panic_guard`.
//!
//! Không viết thành `#[test]` được: `cargo test --release` bỏ qua `panic = "abort"` nên luôn đạt.

use tsulink::{TSULINK_PANIC, run_guarded};
use tsulink_core::{Error, node};

fn main() {
    assert_eq!(run_guarded(|| panic!("thử ở luồng gọi")), TSULINK_PANIC);
    let background = run_guarded(|| node::block_on(async { panic!("thử ở tác vụ nền") }));
    assert_eq!(background, Error::Internal.code());
    assert_eq!(run_guarded(|| Ok(())), 0, "thư viện phải dùng tiếp được");
    println!("panic_guard: đạt");
}
