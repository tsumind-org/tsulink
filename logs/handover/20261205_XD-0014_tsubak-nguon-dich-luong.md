# PHIẾU TRAO ĐỔI LIÊN DỰ ÁN - `tsubak`: nguồn đọc theo hàm + đích nhận theo hàm (không bản rõ tạm ra đĩa)

- **Mã phiếu**: XD-0014 (`XD` xung đột)
- **Từ**: tsuscan (phiên agent-scan, Phase P8) - **Đến**: tsulink
- **Thời điểm**: 20:30 05/12/2026
- **Trạng thái**: XONG
- **Ưu tiên / hạn**: vừa - trước bản phát hành đầu của TsuScan (P12)
- **AKB**: không

## 1. Bối cảnh

TsuScan (ADR-0013 mục 2.3 repo tsuscan) dùng crate `tsubak` v0.12.0 để xuất/nhập toàn kho ra `.tsubak`. Ảnh trang trong
kho mã hoá luồng XChaCha20-Poly1305 (dữ liệu D3: CCCD, hợp đồng). API công khai của `tsubak` chỉ nhận nguồn
`Source::Bytes` (nạp hết vào RAM) hoặc `Source::File` (tệp bản rõ trên đĩa), và chỉ trả về `MemSink` (RAM) hoặc
`extract_with` (bung bản rõ ra thư mục). Với kho vài GB trên điện thoại 4 GB RAM, TsuScan buộc chọn giữa:

- nạp toàn bộ ảnh bản rõ vào RAM (giới hạn kích thước kho xuất được), hoặc
- giải mã ảnh ra tệp tạm bản rõ (trái nguyên tắc D3: bản rõ chỉ trong RAM, kể cả trong thư mục riêng của app).

Bản đầu của TsuScan chọn nạp RAM kèm trần `MAX_BACKUP_PLAIN_BYTES` (báo lỗi rõ khi kho lớn hơn).

## 2. Việc / đề xuất cụ thể

- [ ] Thêm nguồn đọc theo hàm cho ghi, ví dụ `Source::Reader(Arc<dyn Fn() -> std::io::Result<Box<dyn Read>> + Send + Sync>)`
      kèm `len_hint: u64` - hàm được gọi một lần mỗi lượt (ghi hai lượt ADR-0006 vẫn giữ nguyên: lượt băm, lượt ghi; hai
      lượt khác nhau ⇒ `Fault::SourceChanged` như `Source::File`).
- [ ] Thêm đích nhận theo hàm cho đọc, ví dụ `pub trait Sink` công khai (`begin(path)`, `data(&[u8])`, `end()`) +
      `read_file_into(path, app, password, &mut dyn Sink, &mut Control)`; giữ đúng thứ tự: bản kê đã kiểm trước khi gọi
      `begin`, SHA-256 từng tệp kiểm khi `end` (sai ⇒ lỗi, app tự huỷ phần đã nhận - TsuScan nhập trong một giao dịch).
- [ ] Không đổi khuôn tệp, không đổi mã lỗi đã phát hành (chỉ thêm).

## 3. Bằng chứng

- `crates/tsubak/src/lib.rs`: `enum Src` (riêng tư) dòng ~351, `trait Sink` (riêng tư) dòng ~809, `pub enum Source` dòng ~654.
- tsuscan `docs/PLAN.md` mục "Phase P8" (dòng cuối checklist: bỏ trần khi có API này).

## 4. Bài học rút ra

- Thư viện định dạng tệp dùng cho dữ liệu nhạy cảm nên cho app cấp nguồn/đích dạng hàm: app giữ bản rõ trong RAM theo khối,
  không phải chọn giữa RAM không giới hạn và tệp tạm bản rõ.

## 5. Phương án và lý do (bắt buộc với phiếu XD)

| Phương án | Ưu | Nhược | Bên đề xuất |
| --- | --- | --- | --- |
| A. `Source::Reader` + `Sink` công khai trong `tsubak` | Bộ nhớ cố định theo khối, không bản rõ ra đĩa; mọi app dùng chung | Thêm API công khai cần giữ ổn định | tsuscan (đề xuất) |
| B. TsuScan giữ trần RAM | Không đổi tsulink | Kho lớn không xuất được trên điện thoại | tsuscan (tạm thời) |
| C. TsuScan ghi tệp tạm bản rõ | Không giới hạn | Trái D3 (bản rõ trên đĩa, có thể còn sau khi app bị giết) | loại |

## 6. Tiêu chí xong

- `tsubak` phát hành thẻ có A; test hai lượt khác nhau ⇒ `SourceChanged`; fuzz/vector cũ giữ nguyên.
- Điền mục 7 kèm thẻ + commit để tsuscan đổi ghim và bỏ trần.

## 7. Kết quả (phiên nhận điền)

- **Đã làm**: phương án A. `tsubak` thêm trait `Input` (có sẵn cho `Source` và closure) + `write_file_from` - mỗi nguồn mở hai lần,
  khác nhau ⇒ `TsubakError::SourceChanged`; trait `Sink` công khai (`begin`/`data`/`end`) + `read_file_into` - `begin` sau khi bản kê đã
  kiểm, mỗi tệp kiểm kích thước + SHA-256 trước `end`, dữ liệu chỉ đáng tin khi trả `Ok`. Zip trong bắt buộc bản kê đứng đầu (mọi bản
  đã phát hành đều vậy). Chỉ THÊM API, khuôn `.tsubak` và mã lỗi giữ nguyên; vector cũ đạt, fuzz `tsubak_open`/`tsubak_inner` dài
  1800 giây sạch. ADR-0006 sửa đổi 1.
- **Thẻ**: `v0.13.0` (https://github.com/tsumind-org/tsulink/releases/tag/v0.13.0), commit `af85e4c` trên `main` (mã ở PR #55
  `69b5530`). Ghim `tsubak = { git = "https://github.com/tsumind-org/tsulink", tag = "v0.13.0" }` rồi bỏ trần RAM.
- **Ngày**: 06/12/2026
