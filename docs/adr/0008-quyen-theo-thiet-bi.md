# ADR-0008 - Quyền theo thiết bị (chỉ đọc / đọc-ghi / giới hạn)

- **Trạng thái**: Chấp nhận - 04/12/2026
- **Bối cảnh**: phiếu `DP-0007` N1, Phase N1c. Tới 0.11.0 mọi thiết bị đã ghép đôi được tin để GHI mọi thứ: bản ghi của mọi
  bảng, mọi tài liệu Automerge (`THREAT_MODEL.md` 3.3 dòng "Gửi bản ghi ghi đè dữ liệu"). Một máy phụ bị chiếm, cài bản app
  hỏng, hay chỉ cần XEM (máy tính bảng của người nhà, máy trưng bày) vẫn sửa/xoá được toàn bộ dữ liệu; cách duy nhất là gỡ
  ghép đôi - mất luôn quyền xem.

## Phương án đã xét

| Phương án | Lý do không chọn / chọn |
| --- | --- |
| Ký từng bản ghi/thay đổi bằng khoá thiết bị tạo ra nó, bên nhận kiểm quyền theo người TẠO | Phải đổi khuôn bản ghi + tin trên dây (`proto` 2), mọi thiết bị cũ hết đồng bộ được; Automerge không có chữ ký từng thay đổi. Để dành nếu cần chuỗi tin cậy nhiều chặng |
| Bên GỬI tự giới hạn (máy chỉ đọc không gửi gì) | Máy bị chiếm/bản app hỏng chính là máy không tự giới hạn - vô dụng với mối đe doạ |
| Quyền ghi theo `hlc.node` (vân tay trong mốc HLC) | `hlc.node` do bên gửi tự khai, không có chữ ký ⇒ giả được |
| **Bên NHẬN kiểm theo thiết bị đang nối (vân tay mTLS), không đổi giao thức** (chọn) | Vân tay đã được mTLS xác thực; thiết bị cũ vẫn đồng bộ được; quyết định nằm ở máy của người dùng |

## Quyết định

1. **Quyền lưu cùng thiết bị** trong kho thiết bị (`devices.json`/`devices.tlk` - kho mã hoá có xác thực của ADR-0007 nên sửa
   tệp để nâng quyền bị phát hiện): trường `access` của `PairedDevice`, JSON gắn thẻ `mode`:
   - `{"mode":"read_write"}` - như cũ: nhận mọi bản ghi, mọi tài liệu;
   - `{"mode":"read_only"}` - máy đó chỉ ĐỌC: máy này vẫn GỬI đủ dữ liệu cho nó, KHÔNG nhận bản ghi hay thay đổi tài liệu nào từ nó;
   - `{"mode":"limited","tables":[...],"docs":[...]}` - chỉ nhận bản ghi của các bảng trong `tables` và thay đổi của các tài
     liệu có mã trong `docs` (so khớp đúng chuỗi); mọi thứ khác như `read_only`.
   Thiếu trường (kho cũ, thiết bị ghép trước 0.12.0) ⇒ `read_write`: **thiết bị cũ giữ quyền đọc/ghi**, không đổi hành vi.
2. **Kiểm ở bên NHẬN, theo vân tay mTLS của kết nối** (`Node::run_session` đọc quyền ngay đầu phiên - không phải theo `hlc.node`
   hay bất cứ gì bên kia khai). Không đổi tin nào trên dây (`proto` vẫn 1): máy cũ và máy mới đồng bộ được với nhau.
   - **Bản ghi**: `pull_rows` vẫn nhận đủ các lô (giữ nhịp giao thức) nhưng bản ghi ngoài quyền bị BỎ, không gộp; con trỏ vẫn
     tiến ⇒ không tải lại mỗi lần. Bia mộ là bản ghi, cùng luật bảng.
   - **Tài liệu Automerge**: tài liệu ngoài quyền chạy giao thức đồng bộ trên BẢN NHÁP (bản sao tài liệu của máy này, hoặc tài
     liệu rỗng nếu máy này chưa có) rồi bỏ bản nháp ⇒ bên kia vẫn nhận được thay đổi của máy này, máy này không giữ gì của bên
     kia, không tạo tài liệu mới theo mã bên kia khai. Giao thức Automerge hội tụ bình thường (không cần sửa tin).
   - **Tệp**: không giới hạn - tệp định danh bằng BLAKE3, chỉ xin khi app có trong `wanted` (lấy từ bản ghi đã nhận) và chỉ nhận
     khi đủ khối và khớp. Tệp lấy từ máy chỉ đọc không sửa được dữ liệu.
3. **Quyền theo máy đang nối, không theo người tạo dữ liệu.** Máy `limited`/`read_only` chuyển tiếp bản ghi nó nhận từ máy thứ
   ba vẫn bị bỏ nếu ngoài quyền của nó; máy này lấy được các bản ghi đó khi đồng bộ thẳng với máy có quyền.
4. **Đổi quyền**: `Node::set_device_access(vân tay, Access)` (C `tsulink_node_set_device_access` nhận JSON như trên, .NET
   `SetDeviceAccess`, Dart `setDeviceAccess`). Mỗi lần đổi quyền thực sự, con trỏ nhật ký của thiết bị đó bị đặt lại ⇒ phiên kế
   tiếp tải lại từ đầu và gộp các bản ghi trước đây bị bỏ (LWW idempotent nên an toàn khi hạ quyền). Ghép đôi lại cùng vân tay
   GIỮ quyền đang có - ghép lại không phải đường nâng quyền.
5. **Kiểm đầu vào** `limited`: tối đa 256 bảng + 256 tài liệu, mỗi tên 1-256 byte, không trùng ⇒ sai ⇒ `Error::InvalidInput`
   (mã có sẵn, không thêm mã lỗi). Thiết bị không có ⇒ `Ok(false)`.
6. **Ghép đôi mới mặc định `read_write`** (giữ hành vi các app đang dùng); app muốn mặc định chặt hơn gọi `set_device_access`
   ngay sau `finish`/`accept_qr`/`join_qr`.

## Hệ quả

- Máy chỉ đọc bị chiếm không còn sửa/xoá được dữ liệu của máy khác; vẫn ĐỌC được mọi thứ đã đồng bộ cho nó (giới hạn quyền đọc
  cần chọn lọc dữ liệu GỬI - ngoài phạm vi, sẽ xét ở N5 nếu app cần).
- Máy chỉ đọc vẫn tốn băng thông: bản ghi ngoài quyền tải một lần (con trỏ tiến), tài liệu ngoài quyền tải thay đổi của bên kia
  mỗi phiên vào bản nháp rồi bỏ (bộ nhớ đỉnh như hiện nay: ≤ 64 vòng × `MAX_DOC_MSG` mỗi tài liệu).
- Bên kia (máy bị chặn) không được báo bản ghi bị bỏ - giao thức không đổi; app bên này thấy qua `SyncReport.rows` và qua giao
  diện quyền. Đổi ý từ chỉ đọc sang đọc/ghi thì các sửa đổi cũ của máy kia về đủ (đặt lại con trỏ).
- Quyền đọc MỘT lần lúc bắt đầu phiên: đổi quyền khi một phiên với chính thiết bị đó đang chạy có hiệu lực từ phiên kế tiếp;
  nâng quyền đúng lúc phiên đó đang kéo bản ghi thì con trỏ có thể tiến lại qua phần bị bỏ - app đặt lại quyền lần nữa (hoặc
  đổi quyền khi không đồng bộ) để tải lại.
- Quyền nằm ở kho thiết bị: kho rõ (app chưa bật ADR-0007) ai ghi được thư mục dữ liệu thì nâng quyền được - như đã ghi ở
  `THREAT_MODEL.md` 3.5 cho việc chèn vân tay.
