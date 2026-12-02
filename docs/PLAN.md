# PLAN.md - kế hoạch tsulink

> Nguồn sự thật cho chu trình Phase (`.standards/docs/AGENT_PROTOCOL.md` mục 4.2). Lộ trình tính năng gốc: phiếu
> `logs/handover/20261125-TL1_khoi-tao-tsulink.md` (P1-P5 xong, xem `logs/STATE.md`).

## Phase TM7 - đổi tên TsuDEV → TsuMIND (phiếu `20261130-TM7`, `20261201-TM7XR`)

- [x] B0 đồng bộ bộ quy ước v10.10.0 (TM7XR mục 1.1)
- [x] B1 kiểm kê: 235 dòng (`NAMING_LEGACY=full`, gồm `logs/`) → 0 ngoài allowlist
- [x] B2 `allowlist-legacy.txt` (mẫu BRE): `logs/`, `CHANGELOG.md`, vector đã phát hành, `NOTICE`, bản sao script trung tâm
- [x] B3 văn bản hiển thị: `Tsu Link` → `TsuLink`, `TsuDEV` → `TsuMIND`, `tsudev-standards` → `tsumind-standards`
- [x] B4 định danh code: .NET `Tsudev.Link` → `TsuMind.Link` (thư mục, csproj, namespace); `@tsudev/link` → `@tsumind/link`
- [x] B5 tài sản thương hiệu: không áp dụng (thư viện, không có logo/giao diện)
- [x] B6 đường dẫn máy cũ: 0 dòng
- [x] B7 CI: bước `NAMING_LEGACY=full NAMING_STRICT=1 check-naming.sh` trong job quy ước
- [x] B8 định danh gói: namespace plugin Android `com.tsudev.tsulink` → `com.tsumind.tsulink` (không có dữ liệu người dùng
      gắn với namespace này - không cần bước chuyển); chứng thư danh tính mới CN `TsuLink` (ghim theo vân tay, không đọc CN)
- [x] B9 tên miền: `tsumind.com` trả 200 ⇒ podspec trỏ `https://tsumind.com`; repo không còn URL `tsudev.com`
- [x] B11 URL GitHub `tsumind-org` (NOTICE lotus-share; còn lại đã làm ở PR #10)
- [x] B13 / TM7XR 1.3: đổi tên job CI bắt buộc `Quy ước tsudev` → `Quy ước` - PR #19, ruleset đổi theo phiếu `TM7XR-CK4`

Kết quả 02/12/2026: PR #18 merge `0393e21` (thẻ `v0.8.0`), #19 đổi tên job, #20 vá RUSTSEC-2026-0620.

Tiêu chí nghiệm thu: `cargo fmt/clippy/test` xanh, vector Python, .NET smoke, Dart bridge sinh lại không lệch; cổng
`check-naming` nghiêm thoát 0; PR `chore(brand): đổi tên TsuDEV → TsuMIND (TM7)` merge.

## Phase TM7b - phần chờ điều kiện

- [x] B10 updater/gói: không áp dụng (thư viện không có updater, chưa phát hành lên NuGet/pub.dev/crates.io) - chốt 02/12/2026
- [x] Đổi tên job bắt buộc (xem TM7) - ruleset `main-bao-ve` đã đổi 02/12/2026
- [x] Email `@tsumind.com` (TM10): không áp dụng - `git grep` 02/12/2026 không có địa chỉ email nào ngoài `.standards`
      (TM10 xong không đổi gì ở repo này; phiếu TM10M vẫn MỞ ở `tsumind`)

## Phase SYNC11 - đồng bộ bộ quy ước v11.x (phiếu NN1, PH1)

- [x] `./scripts/sync-standards.sh` lên v11.x, làm theo "Hướng dẫn nâng cấp" trong CHANGELOG bộ quy ước
- [x] LANGUAGE_SELECTION 5.2: `THREAT_MODEL.md` (lõi đọc dữ liệu không tin cậy: khung mạng, `.tsubak`, đồng bộ) + fuzz
      (`cargo fuzz` cho bộ giải mã `.tsubak`, khung tin nhắn đồng bộ); cảnh báo = lỗi trong CI (đã có `-D warnings`, `--fatal-infos`)
- [x] 5.3 nền tảng theo giai đoạn: rà job CI (Linux desktop đang có - giữ hay hoãn theo giai đoạn của app dùng plugin)
- [x] PRODUCT_POLICY 5.1: thư viện - không bắt buộc website riêng (ghi rõ trong `docs/ARCHITECTURE.md` nếu có)
- [x] Thẻ `v0.8.1` (gồm vá RUSTSEC-2026-0620, `c694da6`) khi có thay đổi phát hành kế

Kết quả 02/12/2026: PR #22 - `.standards` v11.1.0; `docs/THREAT_MODEL.md`, `docs/ARCHITECTURE.md`; `fuzz/` 5 đích (0 lỗi) +
job CI `Fuzz`, `cargo audit`; job `flutter-app` (Linux) giữ; thẻ `v0.8.1`. Phiếu NN1 mục 7 đã điền.

## Phase P6 - thử thật và màn "Đồng bộ thiết bị" (phiếu TL1)

- [ ] Test mục 10 `LOCAL_SYNC.md` trên thiết bị thật Android ↔ Windows (cần chủ dự án cầm hai máy)
- [ ] `tsumind-ui-flutter` màn "Đồng bộ thiết bị" dùng `bindings/dart` (việc của phiên `tsudev-ui-flutter`) - phiếu
      `20261202-TL3` đã giao 02/12/2026
- [ ] Ghi/đọc `.tsubak` theo luồng + tiến độ/huỷ (qulythuchi), .NET bọc `tsubak` - chưa có phiếu
- [x] CI dựng thử nền tảng GĐ1 cho plugin: `flutter build apk` app tối giản - job `flutter-apk` (02/12/2026)
- [ ] CI dựng thử Windows khi có runner rẻ - khoảng trống
      5.3 ghi ở `docs/ARCHITECTURE.md` mục 2 (phiếu NN1); `.tsubak` v2 theo luồng gỡ rủi ro bộ nhớ ở `THREAT_MODEL.md` 3.4
