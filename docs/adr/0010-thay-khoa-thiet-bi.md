# ADR-0010 - Thay khoá thiết bị mà không ghép đôi lại

- **Trạng thái**: Chấp nhận - 05/12/2026 (Phase N2b); "Sửa đổi 1" được bộ quy ước nhận ở `LOCAL_SYNC.md` v1.2.0 (bộ quy ước
  v13.40.0, phiếu `HD-0031` đóng) kèm 6 điểm siết - đã khớp (mục "Sửa đổi 1"). Đề xuất cùng ngày; bộ quy ước nhận phần chuẩn ở
  `LOCAL_SYNC.md` v1.1.0 (bộ quy ước v13.39.0, phiếu `HD-0022`) và siết thêm 4 điểm - đã khớp ở mục "Quyết định" (điểm 2, 4, 7).
  Khi viết mã phát hiện chuỗi lồng nhau tăng gấp đôi mỗi lần thay (vượt 8 KiB ở lần thứ 5) ⇒ sửa: chứng thư đầu cuối luôn trơn,
  lời thay khoá đi trong **chứng thư thứ hai** (mục "Sửa đổi 1").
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

## Quyết định

1. **Lời thay khoá** (`TsuLinkRotation`) là phần mở rộng X.509 **không tới hạn** (non-critical) trong chứng thư tự ký mới, OID
   riêng (cấp khi viết chuẩn), nội dung DER:
   - `v = 1`, `alg` = lược đồ chữ ký (`ecdsa-p256-sha256`, sau này thêm);
   - `chain`: tối đa **4** bước, cũ nhất trước; mỗi bước = chứng thư DER cũ (máy kia băm ra vân tay để so ghim, lấy khoá công
     khai từ đó) + `issued_at` (giây Unix) + chữ ký của khoá cũ trên
     `"tsulink-rotate/1" ‖ SHA-256(chứng thư cũ) ‖ SHA-256(SubjectPublicKeyInfo của khoá kế tiếp) ‖ issued_at` (8 byte big-endian);
   - Ký trên khoá công khai (SPKI) kế tiếp, không ký trên chứng thư mới (chứng thư mới chứa chính phần mở rộng này).
   - OID `2.25.104718960851444369875132782593149105057` (UUID `4ec82364-0466-4744-b0e3-88ea1c6df3a1`, bộ quy ước cấp).
   - Phần mở rộng (giá trị OCTET STRING) quá **8 KiB** ⇒ từ chối TRƯỚC khi phân tích.
   Bước cuối trỏ tới khoá của chứng thư đang trình. Máy ngoại tuyến qua tối đa 4 lần đổi vẫn theo kịp; quá 4 ⇒ ghép đôi lại.
2. **Bên kiểm** (cả `PinnedClientVerifier` và `PinnedServerVerifier`): vân tay trình ra chưa ghim ⇒ tìm phần mở rộng; đi
   `chain` từ bước có vân tay ĐANG ghim cho thiết bị đó, kiểm từng chữ ký bằng `rustls`/aws-lc (không tự viết thuật toán) tới
   khoá của chứng thư đang trình; mọi bước phải đúng, `issued_at` tăng dần, không ở tương lai quá 1 ngày; khoá đích (và mọi khoá
   trung gian sau gốc) KHÔNG là vân tay đã thay/đã gỡ hay vân tay của thiết bị khác đã ghép đôi; thuật toán khoá đích thuộc danh
   sách cho phép (nay chỉ ECDSA P-256 - không hạ cấp); mọi khoá trong chuỗi có đúng thuật toán của `alg`. Đạt ⇒ chấp nhận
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
7. Mọi thay khoá được chấp nhận ghi nhật ký cục bộ (vân tay cũ → mới, thời điểm) cùng lần ghi chuyển trạng thái; app **MUST**
   hiện cho người dùng ("Điện thoại của An vừa đổi khoá bảo mật") - cách duy nhất phát hiện kẻ giữ khoá cũ thay khoá trước.
8. Mã lỗi mới chỉ THÊM (`Error::code()`); ràng buộc C ABI/.NET/Dart theo ADR-0005; vector chéo `conformance/rotation-vector-1`
   (chứng thư + chữ ký cố định) để app ngoài Rust kiểm được; fuzz đích mới cho bộ đọc phần mở rộng (dữ liệu từ máy lạ trước khi
   tin - biên B3).

## Sửa đổi 1 - chứng thư thay khoá thứ hai (05/12/2026, phiếu `HD-0031`)

Bản v1.1.0 đặt `TsuLinkRotation` trong chứng thư đầu cuối. Sau lần thay đầu, máy kia ghim CHÍNH chứng thư có phần mở rộng ⇒ bước
kế nhúng nguyên chứng thư đó (vân tay băm cả DER) ⇒ chứng thư thứ n chứa mọi chứng thư trước, kích thước gấp đôi mỗi lần (≈ 0,8 →
1,7 → 3,5 → 7 → 13,7 KB): lần thay thứ 5 vượt trần 8 KiB, cắt bớt bước chỉ đổi thành tăng tuyến tính. Sửa:

- Chứng thư đầu cuối (khoá MỚI) **trơn** - không phần mở rộng ⇒ vân tay giữ nghĩa cũ, kích thước cố định.
- Thông điệp Certificate TLS 1.3 gửi `[đầu cuối, chứng thư thay khoá]`. Chứng thư thay khoá: X.509 tự ký bằng khoá MỚI, cùng
  SPKI từng byte với chứng thư đầu cuối, mang `TsuLinkRotation`. Mỗi bước nhúng chứng thư đầu cuối CŨ (trơn) ⇒ chuỗi ≤ ~2 KB mãi.
- Bên kiểm chỉ xét đúng chứng thư thứ hai; SPKI khác đầu cuối hoặc quá 2 chứng thư ⇒ từ chối.
- App vẫn lưu hai khối: "chứng thư" = đầu cuối DER nối liền chứng thư thay khoá DER ([`DeviceIdentity::cert_der`]), khoá PKCS#8.

6 điểm siết của `LOCAL_SYNC.md` v1.2.0 (phiếu `HD-0031` mục 6) và chỗ hiện thực:

1. SPKI chứng thư bước i+1 trùng từng byte khoá kế bước i đã ký - chữ ký bước i băm đúng SPKI đó (`step_message`); test
   `spki_giua_hai_buoc_phai_khop`.
2. Chứng thư đầu cuối mang `TsuLinkRotation` ⇒ từ chối (`verify`); vector `dau-cuoi-mang-phan-mo-rong`.
3. Vân tay đầu cuối ĐÃ ghim ⇒ không phân tích chứng thư thứ hai: hai bộ kiểm TLS so ghim trước rồi mới gọi `rotation::verify`;
   test `tls::da_ghim_bo_qua_chung_thu_thu_hai_hong`.
4. Chứng thư thay khoá > 10 KiB (`MAX_ROTATION_CERT_LEN`) ⇒ từ chối trước khi phân tích (cả khi nạp danh tính); vector `qua-10kib`.
5. Chứng thư thay khoá phải tự ký đúng (ecdsa-with-SHA256 trên TBS bằng khoá của nó, kiểm bằng aws-lc); mỗi bước chỉ nhúng
   chứng thư đầu cuối trơn ⇒ vân tay chứng thư thay khoá không bao giờ là gốc chuỗi; chỉ vân tay đầu cuối được ghim. Test
   `chung_thu_thay_khoa_phai_tu_ky_dung`, `van_tay_chung_thu_thay_khoa_khong_bao_gio_lam_goc`; vector `tu-ky-sai`.
6. Chuỗi mới = tối đa 3 bước cuối + bước mới (`MAX_CHAIN` = 4); test `thay_nhieu_lan_kich_thuoc_khong_tang` (12 lần, đứng ở
   < 3 KiB từ lần 4).

## Chi tiết hiện thực (Phase N2b)

- **ASN.1** của giá trị phần mở rộng (DER):
  ```text
  TsuLinkRotation ::= SEQUENCE {
    v      INTEGER (1),
    alg    UTF8String,                       -- "ecdsa-p256-sha256"
    chain  SEQUENCE SIZE (1..4) OF SEQUENCE {
      cert      OCTET STRING,                -- chứng thư DER cũ
      issuedAt  INTEGER (0..2^63-1),         -- giây Unix
      sig       OCTET STRING } }             -- ECDSA DER (r, s) của khoá trong `cert`
  ```
  Bộ đọc là bộ đọc DER tối thiểu, chặt (độ dài xác định, mã hoá tối thiểu, không thừa byte, thẻ một byte) trong `rotation.rs`,
  an toàn bộ nhớ (`forbid(unsafe_code)`), đích fuzz `rotation_ext`. Chứng thư có phần mở rộng này dựng tay (rcgen chỉ nhận cung OID
  vừa `u64`, cung UUID 128 bit không vừa) (chứng thư đầu cuối trơn vẫn do rcgen dựng); ký TBS và ký bước chuỗi bằng khoá rcgen/aws-lc, kiểm bằng thuật toán kiểm chữ ký của
  nhà cung cấp rustls aws-lc - không tự viết thuật toán.
- **Kho thiết bị**: `devices.json`/`devices.tlk` thêm danh sách `retired` (vân tay đã thay - kèm vân tay mới - hoặc đã gỡ, thời
  điểm; giữ 180 ngày). Khi danh sách rỗng tệp vẫn là mảng như ≤ 0.12 (hạ cấp không hỏng); có mục ⇒ đối tượng
  `{"devices": [...], "retired": [...]}`. Gỡ thiết bị (tay hoặc tự gỡ 180 ngày) cũng vào `retired`; ghép đôi lại (người dùng chủ động)
  bỏ vân tay đó khỏi `retired`. `DeviceStore::replace` chuyển trong MỘT lần ghi (cài đặt mặc định cho kho của app không nguyên tử -
  ghi rõ trong tài liệu trait).
- **Thứ tự chuyển**: kiểm lại chuỗi dưới khoá của `Node` → chép con trỏ đồng bộ cũ sang vân tay mới (thừa cũng vô hại) →
  `DeviceStore::replace`. Tắt sau bước 2 ⇒ vân tay cũ còn nguyên, lần sau làm lại.
- **API**: `DeviceIdentity::rotate()` / `Node::rotate_identity()` trả danh tính mới, `Node` đang mở KHÔNG đổi - app lưu danh tính
  mới vào kho khoá hệ điều hành rồi mở lại `Node` bằng nó. `Node::key_rotations()` = nhật ký thay khoá (mới nhất trước) để app hiện.
  Khám phá: máy đã đổi khoá rao vân tay mới ⇒ máy kia thấy "chưa ghép đôi" cho tới khi một bên nối (máy đổi khoá gọi tới hoặc app
  gọi `sync_with` theo vân tay cũ) - chuyển xảy ra ở kết nối đầu tiên.

## Hệ quả

- (+) Xoay khoá, nâng thuật toán (đường đi tới ML-DSA) mà không ghép đôi lại, giữ quyền và con trỏ.
- (+) Không đổi khung/ALPN/QR; thiết bị ngoại tuyến theo kịp tới 4 lần đổi.
- (-) Ai có khoá cũ (máy bị chiếm, khoá lộ) cũng "thay khoá" được - như việc họ vốn đã mạo danh được bằng khoá cũ; ai tới máy
  kia trước thì thắng ở máy đó (mục 4). Biện pháp: thông báo thay khoá cho người dùng (mục 7) + gỡ thiết bị khi nghi ngờ.
- (-) Chứng thư lớn dần (≤ 4 chứng thư cũ ~ 4 × 400 byte) - không đáng kể so với bắt tay lai 3,4 KB (ADR-0009).
- (-) Mất khoá vẫn phải ghép đôi lại - giới hạn có chủ ý.
- Ràng buộc: C ABI `tsulink_identity_rotate`, `tsulink_node_rotate_identity`, `tsulink_node_key_rotations`; .NET
  `DeviceIdentity.Rotate`, `TsulinkNode.RotateIdentity`/`KeyRotations`; Dart `rotateIdentity`, `LinkNode.rotateIdentity`/`keyRotations`.
  Không mã lỗi mới (danh tính sai ⇒ `Identity`, chuỗi sai ⇒ như vân tay lạ).
