# Hướng dẫn phát triển - tsulink

> Theo mẫu bộ quy ước `docs/templates/PHAT-TRIEN.md` (`TESTING_QUALITY.md` mục 9, ADR-0009 mục 2.2.1; phiếu KN5R 03/12/2026).
> tsulink là thư viện (crate Rust + C ABI + .NET + plugin Flutter); "bản Windows" là thư viện `tsulink_capi.dll` /
> `tsulink_dart.dll` do app dùng nạp vào tiến trình của app.

## 1. Target phát hành

- Windows: **`x64`** (một target, `x86_64-pc-windows-msvc`). Máy Windows 11 ARM chạy app x64 (kèm DLL x64) qua lớp giả lập Prism.
- Ngoại lệ ARM64: **không có**. Ngoại lệ (b) "thành phần nạp vào tiến trình ARM64 gốc" chỉ phát sinh khi một app dùng tsulink
  phát hành bản ARM64 gốc có ADR được duyệt - khi đó lập ADR ở repo này và khai dòng `Ngoại lệ ARM64:` trong `docs/ARCHITECTURE.md`.
- Android: `arm64-v8a`, `armeabi-v7a`, `x86_64` (cargokit dựng trong job `flutter-apk`) - không thuộc quy tắc một target của Windows.

## 2. Vòng lặp nhanh (Debug)

| Phần | Lệnh |
| --- | --- |
| Lõi Rust | `cargo test` · `cargo clippy --all-targets -- -D warnings` · `cargo fmt --all --check` |
| C ABI + .NET | `cargo build -p tsulink-capi` rồi `cd bindings/dotnet/TsuMind.Link.Smoke && TSULINK_NATIVE_DIR=../../../target/debug dotnet run` (không `-r`; trên Windows là tiến trình x64) |
| Plugin Flutter | `cd bindings/dart && flutter test`; app thử thật: `cd bindings/dart/example && flutter run -d windows` |
| Mã sinh Dart | `./scripts/gen-dart-bridge.sh` sau mọi đổi API trong `bindings/dart/rust/src/api` (CI so `git diff`) |

Vector: `python3 conformance/check_sas_vector.py`. Fuzz ngắn: `./fuzz/run.sh 60`. Cổng quy ước: `./scripts/check-standards.sh`.

## 3. Chạy tay kiến trúc phụ

CI không có job Windows ARM64 (cổng 5j đạt) và không có job macOS/iOS/đóng gói Linux (ADR-0009, cổng 5g) - chưa từng có workflow
riêng cho các nền tảng đó nên không có tệp cần xoá. Job `flutter-app` (dựng `flutter build linux` trên runner Ubuntu) là job kiểm
cargokit, không phải đóng gói - lý do giữ ở `docs/ARCHITECTURE.md` mục 2.

## 4. Độ chính xác (chuyển đổi/xuất định dạng)

`.tsubak` là khuôn xuất/nhập: bộ so sánh trước/sau là vector chéo cố định `conformance/tsubak-vectors-v1.json` (36 ca, khớp
libsodium) + tệp mẫu `conformance/tsubak-v1-mau-*.tsubak` do bản v0.8.1 ghi, chạy qua lõi, .NET và Dart trong `cargo test`/CI.
Vector đã phát hành chỉ THÊM, không đổi; kết quả đổi ⇒ không gộp (`TESTING_QUALITY.md` mục 10).
