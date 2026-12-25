# PHIẾU BÀN GIAO - TL3: màn "Đồng bộ thiết bị" trong `tsumind_ui` dùng `tsulink` v0.8.1

- **Mã phiếu**: 20261202-TL3
- **Từ**: phiên repo `tsulink` (02/12/2026, chủ dự án ủy quyền giao việc) - **Đến**: phiên repo `tsudev-ui-flutter` (gói `tsumind_ui`)
- **Trạng thái**: ĐÓNG (25/12/2026)
- **Gốc**: phiếu điều phối `20261125-SYN1` (dòng `tsudev-ui-flutter` STATE 26/11: "Còn SYN1: màn Đồng bộ thiết bị (chờ tsulink
  P2-P5)") - nay tsulink P2-P5 đã xong; `LOCAL_SYNC.md` mục 1 (L1-L7), 3, 8, 10; phiếu tsulink `20261125-TL1` Phase P6.

## 1. Điều kiện đã đủ

`tsumind-org/tsulink` thẻ **v0.8.1** (plugin Flutter `bindings/dart`, `name: tsulink`, frb ghim `=2.13.0`, Flutter 3.47.8):
ghép đôi QR + so mã số, khám phá, đồng bộ bản ghi (LWW/HLC) + tài liệu Automerge + tệp khối, `.tsubak`. CI dựng thật app
tối giản cho Linux (`flutter-app`) và APK arm64-v8a/armeabi-v7a/x86_64 (`flutter-apk`, PR #24) - thư viện Rust có trong gói.

Phụ thuộc (git, không pub.dev):

```yaml
tsulink:
  git: { url: https://github.com/tsumind-org/tsulink.git, ref: v0.8.1, path: bindings/dart }
```

## 2. Việc cần làm (phiên `tsudev-ui-flutter`)

1. Màn "Đồng bộ thiết bị" theo `LOCAL_SYNC.md` 8: hiện QR (`LinkNode.openPairingHost` → `LinkPairingHost.qrUri(localIps())`
   → `acceptQr`), quét QR (`LinkNode.joinQr`), so 6 chữ số (`joinSas`/`acceptSas` → `LinkSas.code` → `finish(confirmed)`),
   danh sách thiết bị đã ghép (`devices`, `removeDevice`), đồng bộ + tiến độ (`startDiscovery` → `LinkDiscovery.next`,
   `listen` → `LinkListener.serveOne`, `syncWith` → `LinkSyncReport`). Huỷ mọi thao tác chờ bằng `LinkCancel`.
2. **L4**: chỉ `listen`/`openPairingHost`/`startDiscovery` khi màn đang mở; đóng (huỷ `LinkCancel`, bỏ handle) khi rời màn
   hoặc 10 phút không hoạt động. Không dịch vụ nền.
3. **Gợi ý kiến trúc** (phiên ui quyết): để `tsumind_ui` không ép mọi app kéo thư viện native, cân nhắc màn nhận một giao diện
   trừu tượng (adapter) và đặt phần nối `tsulink` ở gói con/thư mục riêng (vd. `tsumind_ui_link`), app nào cần đồng bộ mới thêm.
4. Lỗi: `LinkError` có `code` ổn định (`Error::code()` chỉ THÊM, không đổi) - ánh xạ sang thông điệp tiếng Việt; mã số lệch,
   QR hết hạn/đã dùng, quá 5 lần sai ⇒ khoá 10 phút, lược đồ khác ⇒ nhắc cập nhật (L5).
5. Test widget với adapter giả; test trọn đường (nếu làm) nối qua địa chỉ mạng nội bộ của máy chạy - thư viện từ chối loopback
   theo L1, KHÔNG xin nới.
6. Không tự cài đặt mật mã/giao thức (L7). Cần API mới ở thư viện ⇒ ghi phiếu ngược về `tsulink/logs/handover/`, không sửa hộ.

## 3. Nghiệm thu

- Màn hiển thị đủ 5 phần (QR, quét QR, so mã số, danh sách thiết bị, tiến độ), `flutter analyze --fatal-infos` + test xanh.
- Cổng nghe đóng khi rời màn (test). Ghi phiên bản `tsulink` dùng trong CHANGELOG của `tsumind_ui`.
- Điền mục 4 + báo phiên `tsulink` (ListAgents → SendMessage) - bước kế của tsulink: thử thật Android ↔ Windows (👤 hai máy).

## 4. Kết quả (phiên `tsudev-ui-flutter` điền)

- 25/12/2026 (phiên điều phối): `tsumind-ui-flutter` đã có màn đồng bộ (`lib/src/device_sync/tsu_link_sync_screen.dart`) và gói `packages/tsumind_ui_link`. Thử hai máy thật nằm ở Phase P6 của `docs/PLAN.md`.
