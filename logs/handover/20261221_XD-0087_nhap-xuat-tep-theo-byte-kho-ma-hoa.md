# PHIẾU TRAO ĐỔI LIÊN DỰ ÁN - Nhập/xuất tệp của kho mã hoá theo mảng byte (không qua tệp rõ)

- **Mã phiếu**: XD-0087
- **Từ**: tsutmylink (phiên `agent-tsutmylink`) - **Đến**: tsulink
- **Thời điểm**: 11:30 21/12/2026
- **Trạng thái**: MỞ - **ưu tiên hạ xuống thấp 21/12/2026**: tsutmylink chuyển đồng bộ sang máy chủ theo đơn vị (ADR-0022 của tsutmylink), không còn cần API này. Giữ phiếu như đề xuất cải tiến chung (kho blob mã hoá không nên buộc ghi tệp rõ); phiên tsulink được đóng KHÔNG LÀM nếu không có sản phẩm khác cần.
- **Ưu tiên / hạn**: vừa - chặn phần "truyền nội dung tệp đính kèm" của Phase DK2 (tsutmylink); không chặn phát hành hiện tại
- **AKB**: không

## 1. Bối cảnh

Tsu Tmy LINK (Phase DK2, ADR-0021 của tsutmylink) đồng bộ tệp đính kèm qua lớp tệp TsuLink. Nội dung tệp nằm dạng BLOB trong kho
SQLCipher của app; `Node` mở bằng `open_with_store_encrypted` (kho blob `Sealed`). Hiện `Node` chỉ có:

- `file_import(&self, src: &Path)` - đọc một tệp **rõ** trên đĩa;
- `file_export(&self, hash, dest: &Path)` - giải mã ra một tệp **rõ** trên đĩa.

Muốn phục vụ/nhận tệp, app phải ghi bản rõ ra đĩa rồi xoá - đúng điều ADR-0016 của tsutmylink đã loại (bản rõ ngoài khoá app, lọt sao
lưu HĐH, không xoá an toàn được trên SSD/flash). `BlobKey`, `Node::blob()` không công khai nên app không tự dựng bản `Sealed` được.

## 2. Việc / đề xuất cụ thể

- [ ] `Node::file_import_bytes(&self, data: &[u8]) -> Result<String, Error>`: tính `Manifest` (BLAKE3 tệp + khối) trong bộ nhớ, ghi bản
  `Sealed` (hoặc rõ với kho rõ) vào `blobs/` qua tệp tạm + đổi tên nguyên tử như `import_sealed`; trả BLAKE3. Trần cỡ do thư viện đặt
  (gợi ý `frame::MAX_BLOB` = 32 MiB; app tối đa 30 MiB một tệp).
- [ ] `Node::file_read(&self, hash: &str, max: u64) -> Result<Vec<u8>, Error>`: giải mã toàn tệp vào bộ nhớ, kiểm BLAKE3, từ chối khi
  cỡ > `max` (không cấp phát trước khi kiểm cỡ).
- [ ] `Node::file_remove(&self, hash: &str) -> Result<(), Error>`: xoá bản trong `blobs/` (app dọn sau khi đã chuyển nội dung vào kho
  của nó, và dọn bản phục vụ sau phiên).
- [ ] Test: khứ hồi bytes ↔ `Sealed`; `file_read` từ chối tệp bị sửa (`Error::Corrupt`) và tệp vượt `max`; không có tệp rõ nào được tạo
  trong `data_dir` (quét thư mục sau thao tác).
- [ ] Phát hành nhãn mới (vd. `v0.14.0`) và báo tsutmylink (phiếu ngược hoặc dòng "Kết quả" dưới đây).

## 3. Bằng chứng

- `crates/tsulink/src/node.rs:477` (`file_import` nhận `&Path`), `:559` (`file_export` ghi `dest: &Path`), `:472` (`fn blob` riêng tư),
  `crates/tsulink/src/vault.rs:424` (`BlobKey` không có cách lấy từ `Node`). Nhãn `v0.13.1` (`aa04b9f`, mới nhất 21/12/2026).
- tsutmylink: `docs/adr/ADR-0021-dinh-kem-trong-sao-luu-va-dong-bo.md` mục 2.2 (nhánh `dk2/dinh-kem-sao-luu-dong-bo`).

## 4. Bài học rút ra

- Thư viện có kho blob mã hoá nên có cả đường vào/ra **trong bộ nhớ** cho tệp nhỏ: app nào giữ dữ liệu trong CSDL mã hoá cũng cần, và
  thiếu nó thì app dễ chọn đường tắt ghi bản rõ ra đĩa.

## 5. Phương án và lý do (bắt buộc với phiếu XD)

| Phương án | Ưu | Nhược | Bên đề xuất |
| --- | --- | --- | --- |
| Thêm `file_import_bytes` / `file_read` / `file_remove` vào `Node` | Không có bản rõ trên đĩa; tái dùng định dạng `Sealed`, nối lại khi đứt | Cần một bản phát hành tsulink | tsutmylink (chọn) |
| App ghi tệp rõ tạm rồi `file_import`, xoá ngay | Không cần đổi thư viện | Hạ tư thế bảo mật (bản rõ trên đĩa); trái ADR-0016 | loại |
| Công khai `BlobKey` + đường dẫn blob để app tự ghi `Sealed` | Ít mã ở thư viện | Lộ chi tiết định dạng nội bộ ra app, dễ gãy khi đổi định dạng | loại |

## 6. Tiêu chí xong

- Nhãn tsulink mới có ba hàm trên + test; tsutmylink nâng `tsulink` lên nhãn đó và đóng phần "truyền nội dung qua TsuLink" của DK2.

## 7. Kết quả (phiên nhận điền)

- **Đã làm**:
- **Ngày**:
- **Ghi chú cho phiên gửi**:
