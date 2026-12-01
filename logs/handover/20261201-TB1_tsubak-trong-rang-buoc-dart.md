# Phiếu TB1 - Mở `.tsubak` qua ràng buộc Dart (`bindings/dart`)

- **Ngày**: 01/12/2026
- **Từ**: phiên sound-db (`sound-db-77`), Phase S4 của `sound-db/docs/PLAN.md` (PRO3 + SYN1, ADR-0009 sound-db)
- **Gửi**: agent repo tsulink
- **Mức**: chặn S4 của sound-db; qulythuchi (pilot SYN1) cũng cần `.tsubak` từ Flutter

## 1. Vấn đề

`LOCAL_SYNC.md` mục 9 yêu cầu nút **Xuất dữ liệu** ra `.tsubak`, mã hoá mặc định BẬT cho dữ liệu D2+ (dữ liệu đo của
Sound Db là D2). Lõi Rust `tsubak` đã có từ 0.3.0 (ADR-0002, 36 vector), nhưng `bindings/dart` 0.6.0
(`rust/src/api/*.rs`) chỉ mở `node`/`store`/ghép đôi/đồng bộ - **không có hàm tsubak nào**. App Flutter không tự viết
lại mật mã (ADR-0002 mục 3: chép nguyên, không viết lại; `tsusync` đã ngừng hoạt động).

## 2. Đề nghị (repo tsulink tự quyết thiết kế)

Thêm vào `bindings/dart` (frb 2.13.0), ví dụ:

- `tsubakWrite({app, schemaVersion, entries: List<(path, bytes)>, password?: String, outPath})` - ghi nguyên tử
  (`write_atomic`).
- `tsubakRead({path, password?})` ⇒ bản kê + danh sách `(path, bytes)`; lỗi có kiểu: `WrongPassword`,
  `PasswordTooShort`, `UnsafePath`, `TooLarge`, `ChecksumMismatch`, `NotTsubak`, `UnsupportedVersion`.
- `tsubakInspect(path)` ⇒ `{app, encrypted, schema_version}` không cần mật khẩu (để màn nhập hỏi mật khẩu đúng lúc).
- Argon2id 64 MiB chạy ở luồng nền của frb (không chặn UI).
- Test Dart: chạy lại `conformance/tsubak-vectors-v1.json` qua ràng buộc.

**Bổ sung từ qulythuchi (01/12/2026, app thí điểm TsuLink - phiếu SYN1 hàng 2):** dữ liệu gồm CSDL + ảnh/PDF hoá đơn đính kèm,
tổng có thể hàng trăm MB ⇒ `List<(path, bytes)>` giữ hết trong RAM (nhất là Android, web) là không đủ. Đề nghị thêm:

- Ghi theo luồng: `TsubakWriter.create({app, schemaVersion, password?, outPath})` ⇒ `addFile(path, srcPath)` (đọc từ tệp
  nguồn, không qua bộ nhớ Dart) / `addBytes(path, bytes)` ⇒ `finish()` (nguyên tử) / `abort()` (xoá tệp tạm).
- Đọc theo luồng: `tsubakExtract({path, password?, destDir})` (ghi thẳng ra thư mục, kiểm `UnsafePath` + checksum từng
  mục) và/hoặc `tsubakReadEntry(path, entryPath)`; bản kê có kích thước từng mục để báo tiến độ.
- Tiến độ + huỷ: `Stream<(doneBytes, totalBytes)>` cho cả ghi và đọc; huỷ giữa chừng không để lại tệp dở.
- Web (Flutter web là đích của qulythuchi): nếu ràng buộc frb không chạy trên web thì ghi rõ để app có đường thay thế.

## 3. Phía sound-db sẽ làm khi có bản phát hành

Xuất/nhập Lịch sử + hồ sơ hiệu chuẩn (JSON + CSV) ở Cài đặt; nhập = `applyRemote` theo `updated_at`; test mục 10
(xuất ⇒ nhập lại khớp từng byte; sai mật khẩu ⇒ lỗi rõ, không hỏng dữ liệu). Lưu ý ngân sách APK 25 MB của sound-db:
cần biết kích thước `.so` arm64 của plugin.

## 4. Kết quả

- **01/12/2026 - tsulink 0.7.0** gộp vào `main` (PR #13, commit `91fa03e`, CI xanh). Tag/Release `v0.7.0` CHƯA tạo - 👤 chủ dự án
  duyệt phát hành; tới lúc đó app ghim `bindings/dart` `ref: 91fa03e`, có tag thì đổi sang `ref: v0.7.0`. Chi tiết: `CHANGELOG.md` mục 0.7.0.
- API Dart cuối cùng (`package:tsulink/tsulink.dart`):
  - `tsubakWrite({app, schemaVersion, entries: List<TsubakSource>, password?, outPath})` ⇒ `TsubakManifest`; nguồn là
    `TsubakSource(path:, data:)` hoặc `TsubakSource(path:, srcPath:)` (lõi đọc thẳng tệp, không qua bộ nhớ Dart); ghi
    nguyên tử (tệp tạm + `fsync` + đổi tên).
  - `tsubakRead({path, app, password?})` ⇒ `TsubakBackup {manifest, entries: [TsubakEntry(path, data)]}` (đã kiểm SHA-256).
    Khác đề nghị: CÓ tham số `app` bắt buộc (lõi từ chối bản sao lưu của app khác ⇒ `TsubakWrongApp`).
  - `tsubakExtract({path, app, password?, destDir})` ⇒ `TsubakManifest` (kích thước từng tệp); `destDir` phải CHƯA có;
    bung nguyên tử, lỗi không để lại thư mục dở.
  - `tsubakInspect(path)` ⇒ `TsubakInfo {app, encrypted, schemaVersion}` (`schemaVersion` = `null` khi có mã hoá - bản mã
    giấu bản kê trong). `tsubakMinPasswordLength` (= 10).
  - Lỗi: `sealed class TsubakException` (`code`, `detail`, `message`) - `TsubakWrongPassword`, `TsubakPasswordTooShort`,
    `TsubakNotTsubak`, `TsubakUnsupportedVersion`, `TsubakWrongApp`, `TsubakUnsafePath`, `TsubakTooLarge`,
    `TsubakChecksumMismatch`, `TsubakDuplicatePath`, `TsubakDestinationUnavailable`, `TsubakCorrupt`, `TsubakIo`,
    `TsubakInvalidArgument`, `TsubakOther`.
  - Argon2id 64 MiB chạy trên luồng nền của flutter_rust_bridge (hàm không `sync`), không chặn UI.
- C ABI (cho .NET sau này): `tsulink_tsubak_inspect`/`_write`/`_extract` + `tsulink_last_error_detail` (bảng
  `TSULINK_TSUBAK_*`). Lớp .NET `Tsudev.Link` CHƯA bọc các hàm này.
- Test: `bindings/dart/test/tsubak_test.dart` chạy lại `conformance/tsubak-vectors-v1.json` (7 ca stream, 16 must_fail,
  kdf cases/reject/unlock) qua thư viện đã dựng + khứ hồi tệp khớp từng byte, sai/thiếu mật khẩu, sai app, tệp hỏng.
- **Chưa làm (phần bổ sung của qulythuchi)**: ghi/đọc theo luồng thật, `Stream` tiến độ + huỷ. Bản 1 lõi vẫn giữ trọn
  `.tsubak` trong bộ nhớ RUST (trần 2 GiB) - đã tránh bản sao trong bộ nhớ Dart nhờ `srcPath`/`tsubakExtract`. Plugin là
  FFI, KHÔNG chạy trên Flutter web ⇒ qulythuchi web cần đường thay thế. Cần phiếu mới nếu muốn ghi/đọc theo luồng.
- Kích thước `.so` arm64: chưa đo trong phiên này (máy không dựng Android); sound-db đo bằng `flutter build apk
  --analyze-size`.
