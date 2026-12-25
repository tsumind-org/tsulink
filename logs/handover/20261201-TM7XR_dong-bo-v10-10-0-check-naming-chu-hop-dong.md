# PHIẾU - TM7XR: đồng bộ bộ quy ước v10.10.0 (cổng check-naming hết fail-open, chữ hợp đồng TsuMIND)

- **Mã phiếu**: 20261201-TM7XR - **Từ**: phiên điều phối `tsumind-standards` (01/12/2026) - **Đến**: phiên repo `tsulink`
- **Trạng thái**: ĐÓNG (25/12/2026) - **Gốc**: phiếu `20261201-TM7X` ở `tsumind-standards`; CHANGELOG 10.10.0
- **Điều kiện bắt đầu**: PR v10.10.0 của `tsumind-standards` đã merge + có tag (trước đó chỉ đọc, không đồng bộ)

## 1. Việc chung

1. `./scripts/sync-standards.sh` lên v10.10.0. `scripts/check-naming.sh` mới: mẫu `allowlist-legacy.txt` sai cú pháp BRE
   hoặc `git grep` lỗi ⇒ thoát 2 (trước đây báo OK giả); quét cả tệp chưa commit. Chạy lại
   `NAMING_LEGACY=full ./scripts/check-naming.sh`: nếu cổng in "cảnh báo - mẫu ... ( | )" thì viết lại mẫu theo BRE
   (`^\(lib\|test\)/`) - mẫu kiểu ERE chưa từng có tác dụng, vi phạm thật có thể lộ ra.
2. Chữ hợp đồng đổi TsuDEV → TsuMIND, gói `tsudev_ui`/`@tsudev/ui` → `tsumind_ui`/`@tsumind/ui`: nếu repo hiển thị hoặc so nguyên
   văn các chuỗi này, đổi chuỗi + test trong cùng PR, gỡ dòng tương ứng khỏi `allowlist-legacy.txt`. Tên miền giữ `tsudev.com`.
3. Đổi tên job CI bắt buộc (nếu có): làm theo `TSUMIND_MIGRATION.md` 0.6.3 - mở PR đổi tên job, chờ các check khác xanh, rồi ghi
   phiếu sang phiên điều phối kèm số PR + cặp tên cũ/mới; phiên điều phối đổi ruleset; merge ngay. Tên mới nên trung tính
   (`Quy ước`, không chứa tên thương hiệu/gói). KHÔNG tự sửa ruleset.

## 2. Riêng repo này

Check bắt buộc: `Quy ước tsudev`.

## 3. Kết quả (phiên repo điền)

- 02/12/2026 (agent-tsulink): 1.1 sync v10.10.0 (commit c151f04); cổng `check-naming` nghiêm thoát 0, mẫu allowlist viết BRE (không
  có mẫu ERE cũ). 1.2: repo không hiển thị/so chuỗi `tsudev_ui`/`@tsudev/ui`. 1.3: PR riêng đổi tên job `Quy ước tsudev` → `Quy ước`
  + phiếu cho phiên điều phối đổi ruleset (xem STATE để biết số PR).
- 25/12/2026 (phiên điều phối): Cổng `check-naming` đạt; tên check và ruleset đã đổi, `ruleset-mau.py --kiem` khớp mẫu.
