//! Cầu Rust ↔ Dart của TsuLink (flutter_rust_bridge, ADR-0005).
//!
//! Chỉ `api` là bề mặt cho Dart (codegen quét module này). `frb_generated` do `scripts/gen-dart-bridge.sh` sinh -
//! KHÔNG sửa tay; CI sinh lại và so `git diff`.

#[cfg(panic = "abort")]
compile_error!(
    "tsulink_dart phải dựng với panic = \"unwind\": panic = \"abort\" làm sập app dùng thư viện"
);

pub mod api;
#[allow(
    missing_docs,
    unsafe_code,
    clippy::all,
    unused_qualifications,
    unexpected_cfgs,
    non_camel_case_types,
    unused
)]
mod frb_generated;
mod ordered;
