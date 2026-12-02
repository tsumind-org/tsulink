# Thử thật mục 10 `LOCAL_SYNC.md` - Android ↔ Windows

> Dùng app thử `bindings/dart/example` ("TsuLink thử thật", `com.tsumind.tsulink_thu`) - KHÔNG phải sản phẩm; màn thật là
> "Đồng bộ thiết bị" của `tsumind_ui` (phiếu TL3). Kết quả điền vào cột "Đạt?" rồi dán nhật ký (thẻ **Nhật ký** →
> "Chép toàn bộ nhật ký") vào phiếu bàn giao.

## 0. Chuẩn bị

1. Tải bản dựng của commit cần thử: GitHub → Actions → CI → lần chạy trên nhánh → mục **Artifacts**:
   `tsulink-thu-apk` (Android) và `tsulink-thu-windows` (Windows, giải nén rồi chạy `tsulink_thu.exe`).
   Dựng tay: `cd bindings/dart/example && flutter build apk --release` / `flutter build windows --release`.
2. Hai máy cùng một mạng Wi-Fi (không dùng mạng khách có "cách ly thiết bị" - AP isolation).
3. Windows lần đầu mở cổng sẽ hỏi tường lửa: chọn **Mạng riêng (Private)**. Không cho phép ⇒ máy kia không nối được.
4. Thẻ **Máy này**: đặt tên hiển thị dễ nhận (vd. "Android", "Windows"), bấm "Mở lại". Muốn chạy lại từ đầu:
   "Xoá toàn bộ dữ liệu thử".

Ký hiệu: **A** = Android, **W** = Windows. Mã lỗi: bảng ở `crates/tsulink-capi/include/tsulink.h`.

## 1. Ghép đôi

| # | Bước | Kỳ vọng | Đạt? |
| --- | --- | --- | --- |
| G1 | W: Ghép đôi → "Mở cổng ghép đôi" → "Tạo mã QR mới". Chép URI sang A (tin nhắn/email cho chính mình). A: dán → "Ghép bằng mã QR" | Hai máy ghi "Đã ghép đôi (QR)"; danh sách thiết bị có máy kia | |
| G2 | Dùng lại đúng URI của G1 lần nữa trên A | Lỗi (mã 4 hết hạn, 15 từ chối hoặc 9 quá thời hạn tuỳ lúc) - KHÔNG ghép thêm, danh sách thiết bị không đổi | |
| G3 | W tạo mã QR mới, chờ quá 120 giây rồi A mới dán | Lỗi mã 4 (hết hạn) | |
| G4 | W: "Chờ so mã số". A: nhập `ip:cổng` W đang hiện → "Nối để so mã số" | Hai máy hiện CÙNG mã 6 chữ số; bấm "Khớp" cả hai ⇒ ghép đôi | |
| G5 | Như G4 nhưng một máy bấm "Không khớp" | Cả hai huỷ, không thêm thiết bị (lỗi mã 15 ở máy kia) | |
| G6 | Lặp G5 năm lần trong 10 phút, lần thứ sáu W "Chờ so mã số" lại | W báo mã 14 (tạm khoá 10 phút); A không nối được | |
| G7 | Vân tay giả (MITM với chứng thư khác) | Không thử tay được - test tự động `crates/tsulink/tests` (ghép đôi + mTLS ghim) | ✅ CI |

## 2. Luật L1-L4

| # | Bước | Kỳ vọng | Đạt? |
| --- | --- | --- | --- |
| L1 | Địa chỉ công cộng | Không thử tay được (cần IP công cộng) - test tự động `addr` + cổng nghe | ✅ CI |
| L2 | Bỏ ghép đôi máy kia (biểu tượng ⛓ ở danh sách) trên A rồi W đồng bộ tới A | Lỗi mã 15; A không nhận dữ liệu. Ghép lại bằng G4 trước khi sang mục 3 | |
| L3 | Mở trình duyệt trên W gõ `http://<ip A>:<cổng đồng bộ>` | Không có trang nào (kết nối bị đặt lại/không phản hồi) | |
| L4a | A: Đồng bộ → "Mở cổng đồng bộ", rồi chuyển sang thẻ khác | Nhật ký "Đã đóng cổng đồng bộ"; W đồng bộ tới cổng cũ ⇒ lỗi | |
| L4b | A mở cổng đồng bộ, để yên 10 phút không ai nối | Lỗi mã 10 (hết 10 phút chờ), cổng tự đóng | |

## 3. Đồng bộ bản ghi (CRDT/LWW)

Trước mỗi ca: một máy mở cổng đồng bộ (bên nghe), máy kia bấm vào máy đó ở "Máy nghe thấy qua khám phá" hoặc nhập địa chỉ.

| # | Bước | Kỳ vọng | Đạt? |
| --- | --- | --- | --- |
| D1 | Khám phá: A và W cùng mở thẻ Đồng bộ + "Mở cổng đồng bộ" | Mỗi máy thấy máy kia trong vòng vài giây. Không thấy ⇒ ghi lại, dùng địa chỉ (mạng chặn multicast) | |
| D2 | W ghi `chi/1`; A đồng bộ với W | A có `chi/1` đúng giá trị | |
| D3 | Tắt Wi-Fi cả hai. A sửa `chi/1` = X, SAU ĐÓ W sửa `chi/1` = Y. Bật Wi-Fi, đồng bộ hai chiều | Cả hai máy còn Y (mốc sau thắng - ADR-0004 mục 4, LWW theo HLC) | |
| D4 | Tắt Wi-Fi. A xoá `chi/2`, W sửa `chi/2` (sửa SAU khi xoá). Bật lại, đồng bộ | Cả hai còn bản sửa của W; làm ngược thứ tự (sửa trước, xoá sau) ⇒ cả hai thấy "đã xoá - bia mộ" | |
| D5 | W "Tạo tệp 50 MiB"; A đồng bộ, đang truyền (thanh tiến độ) thì tắt Wi-Fi của A | Lỗi giữa chừng, không treo app | |
| D6 | Bật lại Wi-Fi, A đồng bộ lại | Tiến độ bắt đầu từ phần đã có (không từ 0); xong tệp đủ, danh sách bản ghi không nhân đôi | |
| D7 | A: Máy này → lược đồ 2 → "Mở lại"; W giữ lược đồ 1; đồng bộ | Lỗi mã 17 (khác phiên bản dữ liệu), dữ liệu hai máy không đổi. Trả A về 1 | |
| D8 | W tắt "đặt giờ tự động", chỉnh nhanh 2 giờ, ghi một bản ghi; A đồng bộ với W. Xong trả giờ W về tự động | A báo mã 18 (đồng hồ lệch quá 1 giờ), không nhận bản ghi đó | |

## 4. `.tsubak`

| # | Bước | Kỳ vọng | Đạt? |
| --- | --- | --- | --- |
| B1 | W: Sao lưu → mật khẩu ≥ 10 ký tự → "Xuất". Nhật ký liệt kê SHA-256 từng tệp | Xuất xong, "có mã hoá" | |
| B2 | Đồng bộ A với W (app tự đồng bộ hai lượt để lấy tệp `.tsubak`) | A thấy bản xuất ở "Nhập .tsubak có trên máy này" | |
| B3 | A: nhập với SAI mật khẩu | Lỗi `TsubakWrongPassword` (mã tsubak trong nhật ký), không tạo thư mục nhập | |
| B4 | A: nhập với đúng mật khẩu | Nhập xong; SHA-256 từng tệp trên A TRÙNG W (B1) - khớp từng byte | |
| B5 | Lặp B1-B4 theo chiều A → W | Như trên | |

## 5. Kết quả

- Ngày thử, phiên bản (`TsuLink x.y.z` trên thanh tiêu đề), máy A (hãng, Android mấy), máy W (Windows mấy), loại mạng.
- Ca không đạt ⇒ dán nhật ký hai máy vào phiếu, mở issue; ca đạt hết ⇒ đánh `[x]` mục thử thật ở `docs/PLAN.md` Phase P6
  và báo điều phối (qulythuchi bắt đầu pilot - phiếu TL1 bước 6).
