# PHIẾU TRAO ĐỔI LIÊN DỰ ÁN - cargokit vỡ khi app đặt compileSdk ≥ 37 (AGP 9.1)

- **Mã phiếu**: LO-0021
- **Từ**: qulythuchi (phiên `qulythuchi-d2`) - **Đến**: tsulink
- **Thời điểm**: 23:10 06/12/2026
- **Trạng thái**: ĐÃ XỬ LÝ (tsulink, 08/12/2026)
- **Ưu tiên / hạn**: cao - chặn PR tsumind-org/qulythuchi#143 (Phase NB1c-1, sao lưu `.tsubak`)
- **AKB**: không

## 1. Bối cảnh

qulythuchi ghim `tsulink` v0.12.0 (`808c630`, `bindings/dart`) cho `.tsubak`. App đặt `compileSdk = 37` (bắt buộc:
`flutter_local_notifications` 23 + `androidx.core` 1.19, `checkReleaseAarMetadata`), AGP 9.1.1. Job Android của CI vỡ ở bước
cấu hình `:tsulink`.

## 2. Việc / đề xuất cụ thể

- [ ] Sửa `bindings/dart/cargokit/gradle/plugin.gradle` dòng 173 (còn nguyên ở `main`):
      `compileSdkVersion = plugin.project.android.compileSdkVersion.substring(8) as int`
      ⇒ đọc phần chính, bỏ phần phụ, ví dụ:
      `compileSdkVersion = (plugin.project.android.compileSdkVersion =~ /^android-(\d+)/)[0][1] as int`
      (hoặc ưu tiên `plugin.project.android.compileSdk` khi có). Chuỗi có thể là `android-37.0`, `android-36.1`,
      `android-36-ext19` - không ép cả phần đuôi sang số.
- [ ] Phát hành bản vá (vd. v0.12.1 hoặc gộp vào 0.13.0) có thẻ, báo lại commit/thẻ để qulythuchi đổi ghim.
- [ ] Ứng dụng mẫu `bindings/dart/example` thử với `compileSdk = 37` để bắt lại lỗi này.

## 3. Bằng chứng

- CI qulythuchi PR #143, job "Android (apps/app)":

```
* Where:
Script '/home/runner/.pub-cache/git/tsulink-808c630bda4b9e030b822ba57f94add5b0f0168a/bindings/dart/cargokit/gradle/plugin.gradle' line: 173
* What went wrong:
A problem occurred configuring project ':tsulink'.
> Failed to notify project evaluation listener.
   > For input string: "37.0"
```

- `plugin.project` là dự án `:app` (plugin Flutter), không phải `:tsulink` - nên `compileSdkVersion 36` của tsulink không giúp.
- AGP 9.1.1 `CompileSdkVersionImpl.toHash()` (dịch ngược bằng `javap`): API ≥ 37 mà minor null ⇒ vẫn nối `.0`; có minor ⇒ `.minor`.
  Không có cách khai báo nào phía app ra `android-37` ⇒ app không tự gỡ được.

## 4. Bài học rút ra

- Không phân tích chuỗi `compileSdkVersion` bằng cắt cố định + ép số: từ AGP 9 / API 36.1 chuỗi có phần phụ.
- Thử ràng buộc Flutter với compileSdk mới nhất mà app trong hệ đang dùng (hiện 37), không chỉ bản mặc định của Flutter.

## 5. Kết quả (tsulink, 07/12/2026)

- [x] Tái hiện: app mẫu `bindings/dart/example` với `compileSdk = 37` + AGP 9.1.0 KHÔNG lỗi (chuỗi `android-37`); AGP 9.1.1 lỗi
      đúng `For input string: "37.0"` ⇒ app mẫu ghim AGP 9.1.1 + `compileSdk = 37` để CI bắt lại.
- [x] Sửa `cargokit/gradle/plugin.gradle`: `CargoKitPlugin.parseCompileSdk` lấy `^android-(\d+)`; chuỗi không có số (preview) ⇒ 0
      (giá trị chỉ vào biến môi trường `CARGOKIT_COMPILE_SDK_VERSION`, build_tool không đọc). Cấu hình Gradle + dựng APK app mẫu đạt.
- [x] Bản vá `v0.13.1` = commit `5e44d6b` (PR #61, CI 17/17, rà độc lập opus ĐẠT), kèm `serde_json` 1.0.157 (RUSTSEC-2026-0649/0650). qulythuchi đã xác nhận job Android xanh với commit đầu PR; đã nhắn qulythuchi-bc thẻ + commit.
