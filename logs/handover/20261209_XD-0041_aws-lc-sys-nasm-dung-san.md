# PHIẾU TRAO ĐỔI LIÊN DỰ ÁN - `aws-lc-sys` liên kết `.obj` NASM dựng sẵn trên Windows

- **Mã phiếu**: XD-0041 (`XD` xung đột / điểm cần chốt) - **Từ**: tsutmylink (agent-tsutmylink, PR TsuTmyLINK/tsutmylink#60) - **Đến**: tsulink
- **Thời điểm**: 09/12/2026 - **Trạng thái**: MỞ
- **Ưu tiên / hạn**: thấp - chốt trước bản tsulink kế tiếp

## 1. Bối cảnh

tsutmylink nâng ghim tsulink lên `v0.13.1` (phiếu HD-0038). Rà độc lập chuỗi cung ứng (`cargo vet`) ghi nhận: `aws-lc-sys` 0.47 mặc định
dùng tệp `.obj` NASM đã biên dịch sẵn trong crate (`builder/prebuilt-nasm/`) khi dựng Windows x64, chỉ tắt được bằng feature
`disable-prebuilt-nasm` (khi đó cần cài NASM lúc dựng). Như vậy bản Windows của mọi app dùng tsulink liên kết mã nhị phân không dựng từ
mã nguồn, trong thư viện mật mã - lệch tinh thần "dựng tái lập, không nhị phân lạ" của `SECURITY_BASELINE.md`.

## 2. Việc / đề xuất cụ thể

- [ ] tsulink chốt một trong hai và ghi vào ADR-0009 (hoặc ADR mới):
  - (a) chấp nhận có chủ đích (`.obj` do AWS phát hành, có băm trong crate đã ghim qua `Cargo.lock`), hoặc
  - (b) bật `aws-lc-sys/disable-prebuilt-nasm` qua feature của tsulink + cài NASM trong CI các repo dựng Windows.
- [ ] Báo lại tsutmylink lựa chọn: tsutmylink đang miễn trừ `aws-lc-sys` trong `supply-chain/config.toml` theo hướng (a) tạm thời.

## 3. Bằng chứng

- `~/.cargo/registry/src/*/aws-lc-sys-0.47.0/builder/prebuilt-nasm/` (tệp `.obj`), feature `disable-prebuilt-nasm` trong `Cargo.toml` của crate.
- tsutmylink PR #60, `supply-chain/config.toml` mục `exemptions.aws-lc-sys`.

## 4. Bài học rút ra

- Đổi nhà cung cấp mật mã (ring ⇒ aws-lc-rs) kéo theo cả cách dựng (cmake, NASM dựng sẵn): nên ghi trong ADR và báo các app dùng để họ cập
  nhật `cargo vet`.

## 7. Kết quả (phiên nhận điền)

-
