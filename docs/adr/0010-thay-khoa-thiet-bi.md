# ADR-0010 - Thay khoá thiết bị mà không ghép đôi lại

- **Trạng thái**: Đề xuất - 05/12/2026. Mã làm sau khi bộ quy ước nhận phần chuẩn (`LOCAL_SYNC.md` mục 2, phiếu `HD` gửi
  tsumind-standards cùng ngày): đây là hành vi giao thức mới, AGENTS.md B.5 "đổi giao thức ⇒ sửa chuẩn TRƯỚC".
- **Bối cảnh**: phiếu `DP-0007` N2. Danh tính thiết bị (ECDSA P-256 + chứng thư tự ký, ADR-0001) sống suốt đời bản cài; vân
  tay = SHA-256 chứng thư là khoá của mọi thứ ở máy kia: ghim mTLS (`PeerPins`), kho thiết bị (`PairedDevice`, quyền ADR-0008),
  con trỏ đồng bộ (`rows-meta.json` `cursors`), mốc HLC. Muốn đổi khoá (định kỳ, nghi lộ, nâng thuật toán - ML-DSA về sau,
  ADR-0009 mục 5) thì nay chỉ có cách gỡ và ghép đôi lại trên MỌI máy, mất quyền đã đặt và tải lại toàn bộ.

## Các tình huống và giới hạn

| Tình huống | Khoá cũ còn? | Cách xử lý |
| --- | --- | --- |
| Xoay định kỳ / nâng thuật toán | Còn | Thay khoá có chữ ký khoá cũ (quyết định dưới) |
| Nghi khoá lộ nhưng máy vẫn trong tay | Còn | Như trên, rồi khuyên người dùng kiểm danh sách thiết bị: kẻ giữ khoá cũ có thể "thay khoá" trước (mục Hệ quả) |
| Cài lại app, khoá đã sao lưu trong kho khoá hệ điều hành / `.tsubak` của app | Còn (khôi phục) | Không cần thay - nạp lại `DeviceIdentity::from_der` |
| Cài lại / đổi máy, mất khoá | Mất | **Không thể** thay khoá có chữ ký - phải ghép đôi lại. Không có "khôi phục không cần chứng minh": đó chính là đường cho kẻ mạo danh |
| Máy bị mất/bị trộm | Kẻ trộm giữ | Gỡ thiết bị đó trên các máy còn lại (đã có `Node::remove_device`); vân tay đã gỡ bị từ chối cả khi trình lời thay khoá |

## Phương án đã xét

| Phương án | Lý do không chọn / chọn |
| --- | --- |
| Tin mới trong phiên đồng bộ (`rotate`) qua kết nối mTLS bằng khoá cũ | Đổi khung đồng bộ (`proto` 2); máy đổi khoá phải giữ hai danh tính và chọn chứng thư theo từng máy kia - máy chủ TLS 1.3 gửi chứng thư TRƯỚC khi biết máy khách là ai ⇒ phải ở lại khoá cũ cho tới khi mọi máy đã nhận |
| Thiết bị thứ ba bảo lãnh (A mất khoá, B ký cho khoá mới của A) | Một máy bị chiếm bảo lãnh được mọi khoá giả; cần chuỗi tin cậy nhiều chặng - để dành nếu có nhu cầu thật |
| **Lời thay khoá có chữ ký khoá cũ nằm trong phần mở rộng X.509 của chứng thư mới** (chọn) | Không đổi khung/ALPN/QR; chạy được ở cả vai máy khách lẫn máy chủ; máy kia ngoại tuyến lúc đổi vẫn nhận được ở lần nối kế; máy đổi khoá chuyển hẳn sang khoá mới ngay |

## Quyết định (đề xuất)

1. **Lời thay khoá** (`TsuLinkRotation`) là phần mở rộng X.509 **không tới hạn** (non-critical) trong chứng thư tự ký mới, OID
   riêng (cấp khi viết chuẩn), nội dung DER:
   - `v = 1`, `alg` = lược đồ chữ ký (`ecdsa-p256-sha256`, sau này thêm);
   - `chain`: tối đa **4** bước, cũ nhất trước; mỗi bước = chứng thư DER cũ (máy kia băm ra vân tay để so ghim, lấy khoá công
     khai từ đó) + `issued_at` (giây Unix) + chữ ký của khoá cũ trên
     `"tsulink-rotate/1" ‖ SHA-256(chứng thư cũ) ‖ SHA-256(SubjectPublicKeyInfo của khoá kế tiếp) ‖ issued_at` (8 byte big-endian);
   - Ký trên khoá công khai (SPKI) kế tiếp, không ký trên chứng thư mới (chứng thư mới chứa chính phần mở rộng này).
   Bước cuối trỏ tới khoá của chứng thư đang trình. Máy ngoại tuyến qua tối đa 4 lần đổi vẫn theo kịp; quá 4 ⇒ ghép đôi lại.
2. **Bên kiểm** (cả `PinnedClientVerifier` và `PinnedServerVerifier`): vân tay trình ra chưa ghim ⇒ tìm phần mở rộng; đi
   `chain` từ bước có vân tay ĐANG ghim cho thiết bị đó, kiểm từng chữ ký bằng `rustls`/aws-lc (không tự viết thuật toán) tới
   khoá của chứng thư đang trình; mọi bước phải đúng, `issued_at` tăng dần, không ở tương lai quá 1 ngày. Đạt ⇒ chấp nhận
   bắt tay **và** đánh dấu "chờ chuyển"; không đạt ⇒ từ chối như vân tay lạ (`rejected()`), không phân biệt lý do với bên kia.
   Chữ ký bắt tay TLS vẫn chứng minh máy kia giữ khoá MỚI.
3. **Chuyển trạng thái nguyên tử** sau khi bắt tay xong, trước khi chạy phiên: trong một lần ghi bền vững của kho thiết bị
   (ADR-0007 kho mã hoá), vân tay mới nhận `alias`, `paired_at`, `access` (quyền KHÔNG đổi - không nâng được bằng thay khoá),
   con trỏ đồng bộ của vân tay cũ; vân tay cũ chuyển sang danh sách **đã thay** (giữ 180 ngày như luật tự gỡ, chỉ để từ chối).
   Ghim mTLS đổi theo. Tắt giữa chừng ⇒ hoặc còn nguyên vân tay cũ (lần sau kiểm lại từ đầu), hoặc đã chuyển xong.
4. **Vân tay đã thay hoặc đã gỡ không bao giờ là gốc của chuỗi**: kẻ giữ khoá cũ không "thay khoá" lần hai được sau khi chủ thật
   đã đổi trước ở máy đó; thiết bị đã gỡ (máy mất) không quay lại bằng thay khoá.
5. **Máy đổi khoá**: `Node::rotate_identity()` sinh khoá mới, dựng chứng thư có `chain` (nối thêm vào chuỗi đang mang, cắt còn 4
   bước), trả danh tính mới cho app lưu vào kho khoá hệ điều hành TRƯỚC khi dùng (app ghi hỏng ⇒ vẫn còn khoá cũ, chưa đổi gì).
   Từ đó chỉ trình chứng thư mới. Mã QR/so mã số sau đó dùng vân tay mới. Ghép đôi mới vẫn như cũ (chuỗi không cần cho máy lạ).
6. **Tương thích**: bản ≤ 0.13 bỏ qua phần mở rộng không tới hạn ⇒ thấy vân tay lạ ⇒ từ chối; người dùng ghép đôi lại với máy đó
   (thông báo rõ trong app: "thiết bị X đã đổi khoá, cập nhật app trên máy này"). Cổng phiên bản L5 làm trường hợp này hiếm.
7. Mọi thay khoá được chấp nhận ghi nhật ký cục bộ (vân tay cũ → mới, thời điểm); app nên hiện cho người dùng ("Điện thoại của
   An vừa đổi khoá bảo mật") để phát hiện thay khoá lạ.
8. Mã lỗi mới chỉ THÊM (`Error::code()`); ràng buộc C ABI/.NET/Dart theo ADR-0005; vector chéo `conformance/rotation-vector-1`
   (chứng thư + chữ ký cố định) để app ngoài Rust kiểm được; fuzz đích mới cho bộ đọc phần mở rộng (dữ liệu từ máy lạ trước khi
   tin - biên B3).

## Hệ quả

- (+) Xoay khoá, nâng thuật toán (đường đi tới ML-DSA) mà không ghép đôi lại, giữ quyền và con trỏ.
- (+) Không đổi khung/ALPN/QR; thiết bị ngoại tuyến theo kịp tới 4 lần đổi.
- (-) Ai có khoá cũ (máy bị chiếm, khoá lộ) cũng "thay khoá" được - như việc họ vốn đã mạo danh được bằng khoá cũ; ai tới máy
  kia trước thì thắng ở máy đó (mục 4). Biện pháp: thông báo thay khoá cho người dùng (mục 7) + gỡ thiết bị khi nghi ngờ.
- (-) Chứng thư lớn dần (≤ 4 chứng thư cũ ~ 4 × 400 byte) - không đáng kể so với bắt tay lai 3,4 KB (ADR-0009).
- (-) Mất khoá vẫn phải ghép đôi lại - giới hạn có chủ ý.
- Việc kế: phiếu `HD` tới tsumind-standards (thêm "Thay khoá thiết bị" vào `LOCAL_SYNC.md` mục 2 + dòng nhóm khoá lai);
  nhận xong ⇒ Phase N2b làm mã + vector + fuzz, đổi trạng thái ADR này thành Chấp nhận.
