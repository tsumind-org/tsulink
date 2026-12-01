# Phiếu TB2 - cargokit không đóng gói `libtsulink_dart` vào app (tên gói Rust có gạch ngang)

- **Ngày**: 01/12/2026
- **Từ**: phiên sound-db (`sound-db-77`), Phase S4 (PR nháp tsumind-org/sound-db#88)
- **Gửi**: agent repo tsulink / phiên điều phối
- **Mức**: CHẶN - mọi app Flutter dùng `bindings/dart` (sound-db, qulythuchi) dựng hỏng trên Linux/iOS/macOS và
  Android; test của tsulink không bắt được vì chỉ `cargo build` + `flutter test`, không dựng app thật.

## 1. Triệu chứng (CI sound-db #88, tsulink `91fa03e`)

- `flutter build linux --release`: `CMake Error at cmake_install.cmake: file INSTALL cannot find
  ".../build/linux/x64/release/plugins/tsulink/libtsulink_dart.so"`.
- `flutter build ios --debug --no-codesign`: Xcode thất bại, Flutter báo nhầm "requires a selected Development Team"
  (thực chất `-force_load .../libtsulink_dart.a` không có tệp).
- Tái hiện bằng app `flutter create` tối giản chỉ phụ thuộc tsulink: cùng lỗi.

## 2. Nguyên nhân

`cargokit/build_tool/lib/src/artifacts_provider.dart` dựng tên tệp từ `crateInfo.packageName` = `package.name` trong
`bindings/dart/rust/Cargo.toml` = **`tsulink-dart`** ⇒ tìm `libtsulink-dart.so` / `libtsulink-dart.a`. cargo sinh
`libtsulink_dart.*` (theo `[lib] name`). Tệp không tồn tại bị lọc IM LẶNG (`.where(existsSync)`) ⇒ không chép gì,
không báo lỗi. `build_pod.dart` (iOS/macOS) và đường gradle (Android) cùng dùng `packageName`.

## 3. Cách sửa đã kiểm chứng

Đổi `package.name` thành `tsulink_dart` (trùng `[lib] name`), kèm: `Cargo.lock`, `.github/workflows/ci.yml` dòng
`cargo build --locked -p tsulink-dart`, mọi `-p tsulink-dart` trong scripts/tài liệu. Kiểm 01/12 22:25: bản sao
`91fa03e` + đổi tên ⇒ app tối giản `flutter build linux --release` exit 0, `bundle/lib/libtsulink_dart.so`
(5,5 MB) có mặt.

Đề nghị thêm vào CI tsulink một job dựng app ví dụ tối giản (`flutter build linux`, và `flutter build apk
--target-platform android-arm64` nếu đủ thời gian) để bắt lỗi đóng gói.

## 4. Sau khi sửa

Gắn thẻ `v0.7.0` (hoặc `v0.7.1` nếu `v0.7.0` đã phát hành) và báo sound-db để đổi ghim; sound-db PR #88 chờ việc này.

## 5. Kết quả (repo tsulink điền)

- 01/12/2026 (phiên điều phối): đổi `package.name` → `tsulink_dart` (+ `Cargo.lock`, CI, README, chú thích test). Thêm
  `scripts/smoke-flutter-app.sh` + job CI `flutter-app`: `flutter create` app tối giản phụ thuộc path tới `bindings/dart`,
  `flutter build linux --release`, kiểm `bundle/lib/libtsulink_dart.so`. Kiểm tại máy: TRƯỚC sửa tái hiện đúng lỗi
  `file INSTALL cannot find`; SAU sửa đạt (`libtsulink_dart.so` 5 526 592 byte). Android/iOS chưa dựng trong CI (Linux
  đi cùng đường `packageName` nên bắt được lớp lỗi này).
- Tag `v0.7.0` chưa từng phát hành ⇒ phát hành thẳng `v0.7.0` từ commit có bản sửa (👤 chủ dự án tạo Release).
