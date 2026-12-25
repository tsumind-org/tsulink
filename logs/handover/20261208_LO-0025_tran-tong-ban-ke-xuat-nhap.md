# PHIẾU LO-0025 - Trần tổng `tsubak` tính bản kê khi nhập nhưng không tính khi xuất

- **Mã phiếu**: LO-0025
- **Từ**: `tsumind-org/tsuscan` (phiên tsuscan-b1, P8 `.tsubak` theo luồng) - **Đến**: `tsulink` (crate `tsubak`)
- **Thời điểm**: 08/12/2026
- **Trạng thái**: ĐÓNG (25/12/2026)
- **Ưu tiên / hạn**: thấp - tsuscan đã chừa lề tạm ở phía app

## 1. Bối cảnh

Rà độc lập (subagent Opus) PR P8 của tsuscan phát hiện: ở `v0.13.0` (`af85e4c`), khi NHẬP `read_manifest_bytes` (`crates/tsubak/src/lib.rs`
~dòng 1079-1091) cộng cỡ `tsubak.json` vào `total` rồi so `MAX_TOTAL_BYTES`; khi XUẤT `export_to` (~dòng 476-500) chỉ cộng nội dung các tệp.
Hệ quả: bản sao lưu có tổng tệp sát 2 GiB xuất thành công nhưng không bao giờ nhập lại được (`Fault::TooLarge`) - "xuất được thì nhập được"
bị vỡ, người dùng không được báo lúc xuất.

## 2. Việc / đề xuất cụ thể

- [ ] Xuất cũng cộng cỡ bản kê (đã tuần tự hoá) vào trần tổng trước khi ghi, HOẶC nhập không tính bản kê vào `MAX_TOTAL_BYTES` (bản kê đã có
      trần riêng `MAX_MANIFEST_BYTES`). Chọn một, giữ đối xứng, thêm test biên (tổng tệp = trần - cỡ bản kê + 1).
- [ ] Phát hành thẻ vá; báo tsuscan (và app khác dùng `tsubak`) để nâng ghim.

## 3. Bằng chứng

- tsuscan nhánh `feat/p8-tsubak-luong`: `export_backup` tạm chừa lề `Σ(đường dẫn + 160) + 1024` byte cho bản kê.

## 4. Bài học rút ra

- Mọi trần áp khi đọc dữ liệu không tin cậy phải áp y hệt (cùng công thức) khi ghi, nếu không bản ghi hợp lệ trở thành không đọc lại được.

## 5. Kết quả (phiên nhận điền)

- **Đã làm**: Sửa ở v0.13.2: khi nhập không còn cộng bản kê vào trần tổng, nên cả bản sao lưu đã lỡ xuất ở bản cũ cũng nhập được; test biên `total_limit_is_symmetric`. Lỗi chỉ ở tệp có mật khẩu. Đã phát hành thẻ v0.13.2 (`79f49a1`). tsuscan nâng ghim và bỏ phần chừa lề ở PR riêng cùng ngày. qulythuchi, sound-db (v0.13.1), tsutmylink (v0.13.1 và v0.12.0), tsuguard (v0.11.0) nâng ở lần phát hành kế: chỉ chạm lỗi khi bản sao lưu có mật khẩu gần 2 GiB.
- **Ngày**: 25/12/2026
