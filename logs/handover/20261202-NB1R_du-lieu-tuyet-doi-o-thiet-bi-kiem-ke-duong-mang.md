# PHIẾU - NB1R: dữ liệu tuyệt đối ở thiết bị - kiểm kê đường mạng, gỡ tài khoản/báo lỗi mạng, khai `network-egress.json`

- **Mã phiếu**: 20261202-NB1R - **Từ**: phiên điều phối `tsudev-standards` - **Đến**: phiên của repo `tsulink`
- **Trạng thái**: XONG (03/12/2026) - **Mức**: CAO - **Chuẩn**: bộ quy ước `v12.0.0`, `docs/adr/0008-du-lieu-tuyet-doi-o-thiet-bi.md`,
  `PRODUCT_POLICY.md` v5.0.0 mục 7, `APP_INTEGRITY.md` v2.0.0, `SECURITY_BASELINE.md` 12.8
- **Hạn**: trước bản phát hành kế tiếp của repo (cổng `check-standards.sh` 5f đang LƯU Ý, sẽ TRƯỢT khi có `network-egress.json`)

## 1. Quyết định chủ dự án (02/12/2026, D-NB1)

"Tuyệt đối - chỉ kiểm phiên bản": KHÔNG có đường đưa dữ liệu/tài nguyên người dùng lên internet. Mạng chỉ dùng: E1 GET bản kê phiên bản
có chữ ký, E2 tải gói đã ký, E3 cơ chế cửa hàng, E4 mạng nội bộ (`LOCAL_SYNC.md`), E5 ngoại lệ chức năng chính có ADR repo + chủ dự án
duyệt. Bỏ tài khoản/đăng nhập, telemetry, báo lỗi qua mạng (thay bằng "Xuất báo lỗi ra tệp"), chứng thực gửi máy chủ, SDK bên thứ ba có
mạng, phông/CDN tải lúc chạy, cấu hình từ xa. Pro: cửa hàng hoặc mã kích hoạt ngoại tuyến `.tsulic`.

## 2. Đo trên máy (02/12/2026, cổng egress với tệp khai tạm chỉ có `tsumind.com`/`github.com`)

4 vị trí - `www.rust-lang.org` ×1, `sh.rustup.rs` ×1, `<application> thiếu android:allowBackup="false" (sao lưu đám` ×1, `quyền CHANGE_WIFI_MULTICAST_STATE mà network-egress.json khô` ×1

Số đo là điểm khởi đầu: có thể gồm liên kết tài liệu, không gian tên định dạng tệp (khai `neutral_hosts`), công cụ dựng (khai
`scan_exclude` + lý do). Mỗi vị trí còn lại là một đường mạng phải gỡ hoặc khai đúng E1-E5.

## 3. Việc phải làm

- [x] Kiểm kê (ghi bảng vào mục Kết quả): mọi đường mạng (URL, client HTTP/WebSocket, SDK), tài khoản/đăng nhập, báo lỗi/telemetry,
  chứng thực app, phông/CDN, vị trí dữ liệu, `allowBackup`, quyền mạng Android.
- [x] Lập Phase gỡ trong `docs/PLAN.md` (bản phát hành kế tiếp); sản phẩm đã có tài khoản trên máy chủ ⇒ thông báo trước + cho xuất + xoá
  theo Luật 91/2025/QH15, ghi nhật ký xoá (ADR-0008 mục 3); người đã mua Pro theo tài khoản ⇒ báo chủ dự án cấp `.tsulic`.
- [x] Chép `.standards/templates/network-egress.json` ra gốc repo, khai đúng; `.standards/scripts/check-network-egress.sh` đạt.
- [x] Test chế độ máy bay (đủ tính năng trừ kiểm cập nhật) + đo proxy trước phát hành: 0 yêu cầu ngoài E1-E5.
- [x] Cần internet cho chức năng chính ⇒ ADR repo theo khuôn E5 (ADR-0008 mục 2.3) + chủ dự án duyệt, khai `exceptions`.
- [x] `/privacy`: "không thu thập, không gửi dữ liệu người dùng; mạng chỉ để kiểm phiên bản/tải cập nhật".
- [x] Điền mục Kết quả, nhắn phiên điều phối.

## Kết quả (phiên repo điền)

Phiên `tsulink-10`, 03/12/2026, nhánh `chore/sync12-ut1-nb1r` (Phase SYNC12). `tsulink` là THƯ VIỆN: không tài khoản, không
updater, không website, không cửa hàng.

| Hạng mục | Kết quả | Xử lý |
| --- | --- | --- |
| URL/client HTTP, WebSocket | Không có (`Cargo.lock` không có reqwest/hyper/ureq/tungstenite; pubspec/.csproj không gói mạng) | - |
| Kết nối mạng của lõi | TCP mTLS 1.3 ghim vân tay + multicast UDP Lotus v2, CHỈ địa chỉ nội bộ (luật L1, `Error::PublicAddress`) | E4 - `local_network: true` |
| Tài khoản/đăng nhập, telemetry, báo lỗi qua mạng, chứng thực app, phông/CDN, cấu hình từ xa | Không có | - |
| Vị trí dữ liệu | `data_dir` của app (sandbox); kho của app qua `Node::open_with_store` (0.10.0) | - |
| `www.rust-lang.org`, `sh.rustup.rs` | Chuỗi thông báo lỗi của cargokit (công cụ DỰNG chạy trên máy dev, không vào app) | `scan_exclude: bindings/dart/cargokit/**` |
| `allowBackup` app thử `bindings/dart/example` | Thiếu | Thêm `android:allowBackup="false"` |
| `CHANGE_WIFI_MULTICAST_STATE` | Khám phá mạng nội bộ (E4) | `local_network: true` |
| `update_hosts` | Thư viện không có bản kê phiên bản; cổng bắt buộc khác rỗng | Khai `github.com` (nơi phát hành thẻ, app kéo lúc DỰNG) - phiếu `20261203-LO2` gửi bộ quy ước đề nghị lối cho thư viện |

- Phase gỡ: không cần (không có gì để gỡ). Không có tài khoản/Pro ⇒ không áp Luật 91/2025/QH15 mục xoá.
- Chế độ máy bay/proxy: lõi từ chối mọi địa chỉ công khai bằng mã (test `PublicAddress`, `khong_co_duong_http_thuan`);
  đo proxy làm ở app dùng thư viện. `/privacy`: không áp dụng (thư viện không có website - ARCHITECTURE mục 3).
- `check-network-egress.sh` + `check-standards.sh` (5f) đạt.
