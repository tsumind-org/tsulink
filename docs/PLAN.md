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
- [ ] B13 / TM7XR 1.3: đổi tên job CI bắt buộc `Quy ước tsudev` → `Quy ước` (PR riêng + phiếu cho phiên điều phối đổi ruleset)

Tiêu chí nghiệm thu: `cargo fmt/clippy/test` xanh, vector Python, .NET smoke, Dart bridge sinh lại không lệch; cổng
`check-naming` nghiêm thoát 0; PR `chore(brand): đổi tên TsuDEV → TsuMIND (TM7)` merge.

## Phase TM7b - phần chờ điều kiện

- [ ] B10 updater/gói: không áp dụng (thư viện không có updater, chưa phát hành lên NuGet/pub.dev/crates.io)
- [ ] Đổi tên job bắt buộc (xem TM7) - mở khoá khi phiên điều phối `tsumind-standards` đổi ruleset `main-bao-ve`
- [ ] Email `@tsumind.com` (TM10): repo không có địa chỉ email nào - kiểm lại khi TM10 báo xong

## Phase P6 - thử thật và màn "Đồng bộ thiết bị" (phiếu TL1)

- [ ] Test mục 10 `LOCAL_SYNC.md` trên thiết bị thật Android ↔ Windows (cần chủ dự án cầm hai máy)
- [ ] `tsumind-ui-flutter` màn "Đồng bộ thiết bị" dùng `bindings/dart` (việc của phiên `tsumind-ui-flutter`)
- [ ] Ghi/đọc `.tsubak` theo luồng + tiến độ/huỷ (qulythuchi), .NET bọc `tsubak` - chưa có phiếu
