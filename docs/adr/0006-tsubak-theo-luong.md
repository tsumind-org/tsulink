# ADR-0006 - `.tsubak` đọc/ghi theo luồng, giữ khuôn bản 1

- **Trạng thái**: Chấp nhận - 02/12/2026
- **Bối cảnh**: ADR-0002 xử lý `.tsubak` trọn trong bộ nhớ (trần 2 GiB): điện thoại ít RAM hết bộ nhớ với tệp lớn
  (`THREAT_MODEL.md` 3.4); qulythuchi cần sao lưu có tiến độ + huỷ (phiếu `20261202-TL2` ở qulythuchi). Phase P7.

## Khảo sát: có phải đổi khuôn không?

Không. Ba điểm của bản 1 vốn đọc/ghi tuần tự được:

1. **`TS 01`** chia bản rõ đã đệm thành khối 64 KiB, mỗi khối secretstream tự xác thực; `TAG_FINAL` chỉ ở khối cuối.
   Khối là bội của khối đệm (4096 cho `file`, 256 cho `rec`) ⇒ `sodium_pad` nằm trọn trong khối cuối: mã hoá chỉ cần
   giữ lại một khối để biết khối nào cuối; giải mã bỏ đệm ngay ở khối mang `TAG_FINAL`.
2. **Zip** cho phép tiêu đề cục bộ ghi sẵn CRC-32 + kích thước ⇒ đọc tuần tự không cần thư mục trung tâm. Mọi tệp do
   bản 0.3-0.8 ghi đều như vậy (crate `zip` trên `Cursor` có `Seek`, không dùng data descriptor) - mẫu thật ở
   `conformance/tsubak-v1-mau-*.tsubak` (sinh bằng v0.8.1, `79a40e3`) chứng minh và là vector chỉ THÊM.
3. **Bản kê** đứng đầu zip, cần SHA-256 từng tệp ⇒ ghi hai lượt (băm trước, ghi sau) - không đổi khuôn.

## Quyết định

1. **Khuôn giữ `v = 1`** (ADR-0002 mục 1-3 nguyên vẹn, vector `tsubak-vectors-v1.json` không đổi). Bản mới ghi tệp
   đọc được bằng app cũ (0.3-0.8) và ngược lại.
2. **Ghi hai lượt**: lượt 1 đọc từng nguồn tính SHA-256, CRC-32, kích thước, kích thước nén (deflate vào bộ đếm); lượt
   2 ghi bản kê rồi từng tệp, tính lại cả bốn - khác lượt 1 ⇒ `Fault::SourceChanged` (mã 10, tệp nguồn bị sửa trong
   lúc sao lưu). Nạp từng khối 64 KiB cố định ở cả hai lượt (deflate tất định).
3. **Zip trong / zip không mã hoá** do bộ ghi riêng `tsubak/zipw.rs`: tiêu đề cục bộ có CRC + kích thước, không data
   descriptor, ghi vào `Write` không cần `Seek`; `> 65 535` mục ⇒ thêm bản ghi kết thúc zip64. Ngày giờ 1980-01-01,
   quyền `0600`, deflate mức mặc định - tất định: cùng đầu vào ⇒ cùng byte (bản trong bộ nhớ `export` dùng CHUNG đường
   ghi này với `write_file`).
4. **Zip ngoài khi mã hoá**: crate `zip` trên tệp tạm (có `Seek`); `payload.ts01` lưu kiểu **Stored** (bản mã không nén
   được - bản cũ dùng Deflated, cả hai đều là zip hợp lệ, bộ đọc nhận cả hai).
5. **Đọc**: zip ngoài bằng `ZipArchive` trên tệp (truy cập ngẫu nhiên, chỉ đọc thư mục trung tâm). Không mã hoá ⇒ đọc
   từng mục theo luồng. Có mã hoá ⇒ `payload.ts01` → giải mã từng khối → zip trong đọc tuần tự theo tiêu đề cục bộ;
   mục dùng data descriptor bị từ chối (`Corrupt`) - bản 1 chưa từng ghi kiểu đó. Sau mục cuối PHẢI đọc tới khối
   `TAG_FINAL` (chống cắt cụt).
6. **Bản rõ ra trước khi xác thực trọn tệp**: từng khối đã xác thực (sửa/tráo khối ⇒ lỗi ngay), chỉ còn cắt cụt chưa
   biết tới cuối ⇒ không API nào công bố dữ liệu trước khi `TAG_FINAL` + SHA-256/kích thước mọi tệp + bản kê khớp:
   `read` trả kết quả ở cuối, `extract` bung vào thư mục tạm rồi mới đổi tên.
7. **Tiến độ/huỷ**: `tsubak::Control { cancel: Option<node::CancelToken>, progress: Option<Box<dyn FnMut(Progress)>> }`.
   Kiểm huỷ mỗi khối ≤ 64 KiB; huỷ ⇒ `Error::Cancelled` (mã 20 sẵn có), xoá tệp/thư mục tạm. Argon2id (vài giây) không
   ngắt giữa chừng được - kiểm trước và sau. Tiến độ: xuất = byte nguồn đã đọc qua hai lượt / 2 × tổng; nhập/bung =
   byte `.tsubak` đã đọc / kích thước tệp; báo tối đa ~1000 lần (mỗi 0,1 %) + lần cuối.
8. **Trần giữ nguyên** (ADR-0002 mục 4): ≤ 100 000 mục, ≤ 2 GiB sau giải nén đếm trên byte thực; thêm: bản kê ≤ 128 MiB,
   `payload.ts01` ≤ 2 GiB + 512 MiB, phần sau mục cuối của zip trong ≤ 128 MiB.
9. **Bộ nhớ đỉnh** không tỉ lệ kích thước tệp: bộ đệm 64 KiB + trạng thái deflate/secretstream + O(số mục) cho bản kê và
   thư mục trung tâm. `read_file`/`import` vẫn trả nội dung trong bộ nhớ (theo ý nghĩa của API); app dùng `extract`
   cho tệp lớn.

## Hệ quả

- Nghiệm thu: xuất/bung tệp 1 GiB với bộ nhớ đỉnh < 64 MiB ngoài Argon2id (test `#[ignore]`, chạy tay + CI riêng).
- Fuzz thêm đích bộ đọc zip tuần tự (đường mã hoá không fuzz xuyên được AEAD).
- Mã lỗi chỉ THÊM: `Fault::SourceChanged` = 10.
- Ràng buộc (ADR-0005): C ABI thêm hàm `_ex` nhận callback tiến độ + thẻ huỷ; Dart callback `onProgress` + `LinkCancel` (không `Stream`: app tự đẩy vào `StreamController` nếu cần); .NET bọc `tsubak`.

## Sửa đổi 1 - nguồn/đích do app cấp (05/12/2026, phiếu XD-0014 từ tsuscan)

**Bối cảnh**: app giữ dữ liệu D3 đã mã hoá trong kho riêng (TsuScan: ảnh CCCD, hợp đồng) chỉ có `Source::Bytes` (nạp trọn
vào RAM) hoặc `Source::File` (bản rõ ra đĩa) khi xuất, và `read_file` (RAM) hoặc `extract` (bản rõ ra thư mục) khi nhập.

**Quyết định** (chỉ THÊM API, khuôn + mã lỗi không đổi):

1. **Ghi**: trait `tsubak::Input` (`open()` mở bộ đọc mới từ đầu, `len_hint()` cho tiến độ) + `write_file_from`. Mục 2
   giữ nguyên: `open` gọi đúng một lần mỗi lượt; hai lượt khác nhau ⇒ `Fault::SourceChanged`. Có sẵn cho `Source` và closure.
2. **Đọc**: trait `tsubak::Sink` công khai (`begin(&EntryInfo)`, `data`, `end`) + `read_file_into`. Đây là ngoại lệ có chủ
   đích của mục 6: app nhận bản rõ (từng khối đã xác thực AEAD) TRƯỚC khi biết tệp không bị cắt cụt. Bù lại:
   - `begin` chỉ sau khi bản kê đã kiểm (app, khuôn) và chỉ với tệp có trong bản kê;
   - mỗi tệp kiểm kích thước + SHA-256 TRƯỚC `end` (sai/dài hơn ⇒ lỗi, không gọi `end`);
   - hợp đồng: dữ liệu chỉ đáng tin khi hàm trả `Ok`; app nhập trong một giao dịch và bỏ hết khi lỗi/huỷ.
3. **Zip trong (bản mã hoá) bắt buộc bản kê đứng đầu** (mục 3 vốn đúng với mọi tệp do bản 0.3 trở đi ghi, mẫu
   `conformance/tsubak-v1-mau-*` vẫn đọc được): tệp đứng trước bản kê ⇒ `Fault::Corrupt`. Áp cho MỌI đường đọc để một
   đường duy nhất được kiểm; các API cũ nhận lỗi sớm hơn (cùng mã) thay vì sau khi đọc hết.
4. Chưa đưa ra C ABI/.NET/Dart (callback từng khối qua FFI chưa ai cần); app Rust liên kết thẳng `tsubak` dùng được ngay.
