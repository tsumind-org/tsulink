# PHIẾU TRAO ĐỔI LIÊN DỰ ÁN - Tách module `tsubak` thành crate không mạng (Tsu Guard đang dùng bản chép)

- **Mã phiếu**: 20261203-KN10
- **Từ**: tsuguard (phiên `tsuguard`, Phase PK1) - **Đến**: tsulink
- **Thời điểm**: 21:03 03/12/2026
- **Trạng thái**: ĐÃ XỬ LÝ (04/12/2026, PR #37, thẻ `v0.11.0`)
- **Ưu tiên / hạn**: vừa - không chặn (Tsu Guard đã chạy được bằng bản chép)
- **AKB**: không

## 1. Bối cảnh

Tsu Guard cần nút **Xuất dữ liệu** đúng `LOCAL_SYNC.md` mục 9 (một tệp `.tsubak`, mã hoá mặc định) cho modal khoá bản cũ
(`APP_INTEGRITY` I6). ADR-0015 của tsuguard chọn CHÉP NGUYÊN module `crates/tsulink/src/tsubak/` vào crate
`crates/tsuguard-tsubak` thay vì phụ thuộc crate `tsulink`, vì `tsulink` kéo tokio/rustls/automerge (mã mạng) vào một công
cụ bảo mật, và cả hai repo Private ⇒ CI cần token đọc chéo.

Bản chép lấy từ commit `75b244a594ae206f76252d7949dc11419c933994` (module đổi lần cuối ở `a54ede6`, 0.9.0). Chỉ sửa 4 chỗ
(kiểu lỗi riêng thay `crate::Error`, `CancelToken` đồng bộ thay `crate::node::CancelToken`, đường dẫn vector) - danh sách +
sha256 từng tệp ở `tsuguard/crates/tsuguard-tsubak/SOURCE.md`. 36 vector chéo + toàn bộ test nhập/xuất/zip bom/đường dẫn
thoát chạy xanh; 3 target fuzz `tsubak_*` chạy lại trên bản chép.

## 2. Việc / đề xuất cụ thể

- [ ] Cân nhắc tách `src/tsubak/` thành crate riêng trong workspace tsulink (vd. `crates/tsubak`), KHÔNG phụ thuộc tokio/mạng:
      `Control::cancel` nhận một thẻ huỷ đồng bộ (`Arc<AtomicBool>` hoặc trait `fn is_cancelled(&self) -> bool`), lỗi là kiểu
      riêng của crate (`tsulink::Error::Backup/WrongPassword/...` bọc lại bằng `From`). `tsulink` dùng lại crate đó - ràng buộc
      Dart/.NET/C ABI không đổi.
- [ ] Khi tách xong: báo tsuguard (phiếu ở `tsuguard/logs/handover/`) commit/thẻ để Tsu Guard bỏ bản chép, dùng phụ thuộc
      ghim (git + `rev`, hoặc khi repo Public).
- [ ] Trong lúc chưa tách: mọi bản sửa lỗi khuôn `.tsubak` bản 1 (mật mã, zip, kiểm đường dẫn, trần chống zip bom) ⇒ gửi
      phiếu `LO` tới tsuguard để chép lại (test `tests/nguon_ghim.rs` của tsuguard ghim sha256 các tệp chép nguyên).

## 3. Bằng chứng

- Bản chép: `tsuguard/crates/tsuguard-tsubak/` (nhánh `feat/pk1-tsubak`), `SOURCE.md` ghi commit + sha256 + 4 chỗ sửa.
- Kiểm lại chỗ sửa:

```bash
cd ~/projects/tsulink && C=75b244a594ae206f76252d7949dc11419c933994
diff <(git show $C:crates/tsulink/src/tsubak/mod.rs) ~/projects/tsuguard/crates/tsuguard-tsubak/src/lib.rs
```

- Phụ thuộc của module `tsubak` (không mạng): `dryoc =2.0.1`, `zip 9.8.2`, `flate2` zlib-rs, `crc32fast`, `sha2`, `serde`,
  `serde_json`, `unicode-normalization`, `zeroize`, `getrandom`.

## 4. Bài học rút ra

- Module định dạng tệp dùng chung toàn hệ (khuôn `.tsubak` của `LOCAL_SYNC.md`) nên là crate KHÔNG mạng, không async ngay
  từ đầu: app khác (công cụ bảo mật, CLI nhỏ) dùng lại được mà không kéo cả ngăn xếp mạng.
- Khi phải chép mã giữa repo: ghi commit + sha256 từng tệp + mọi chỗ sửa, và thêm test ghim mã băm để bản chép không trôi
  âm thầm.

## 5. Phương án và lý do

| Phương án | Ưu | Nhược | Bên đề xuất |
| --- | --- | --- | --- |
| tsulink tách crate `tsubak` không mạng | Một nguồn duy nhất, sửa lỗi lan ngay | Việc tách + đổi kiểu lỗi ở tsulink | tsuguard |
| Giữ bản chép ở mỗi app | Không đụng tsulink | Trôi phiên bản, phải chép tay khi sửa lỗi | (hiện trạng) |

## 6. Tiêu chí xong

- Có crate `tsubak` không phụ thuộc tokio/rustls trong tsulink, `tsulink` dùng lại nó, 36 vector + test nhập/xuất xanh; hoặc
  tsulink ghi **KHÔNG LÀM** kèm lý do (Tsu Guard giữ bản chép + theo dõi phiếu `LO`).

## 7. Kết quả (phiên nhận điền)

- **Đã làm**: tách `crates/tsubak` (không tokio/rustls/automerge; `tsubak::Error` 8 biến thể cùng mã, `CancelToken` đồng bộ - đúng
  thiết kế `error.rs` của bản chép); `tsulink::tsubak` re-export, `From<tsubak::Error> for tsulink::Error`, `node::CancelToken` dùng
  chung cờ (`.into()`); C ABI/.NET/Dart không đổi API; fuzz `tsubak_*` dùng thẳng crate; CI kiểm `cargo tree`. 117 test xanh. Bản 0.11.0.
- **Ngày**: 04/12/2026
- **Ghi chú cho phiên gửi**: phiếu trả lời `KN-0005` ở `tsuguard/logs/handover/` (cách đổi sang phụ thuộc git ghim thẻ `v0.11.0`).
