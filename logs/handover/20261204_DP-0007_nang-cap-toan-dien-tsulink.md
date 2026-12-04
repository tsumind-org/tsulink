# PHIẾU ĐIỀU PHỐI - Nâng cấp toàn diện TsuLink: bảo mật, độ tin cậy, tốc độ, tính năng

- **Mã phiếu**: DP-0007
- **Từ**: tsumind-standards (phiên điều phối) - **Đến**: tsulink
- **Thời điểm**: 12:51 04/12/2026
- **Trạng thái**: ĐANG XỬ LÝ
- **Ưu tiên / hạn**: cao - không ấn định ngày; làm theo thứ tự Phase ở mục 2
- **AKB**: không

## 1. Bối cảnh

Chủ dự án yêu cầu 04/12/2026: nâng cấp TsuLink toàn diện bằng giải pháp chuyên nghiệp và mạnh nhất, ngôn ngữ mạnh, kiến trúc bảo mật
chống được tấn công trong tương lai, và tuân thủ tuyệt đối bộ quy ước TsuMIND trong suốt quá trình làm.

TsuLink là thư viện nền: lỗi ở đây thành lỗi của mọi app dùng nó (hiện có `sound-db`, `tsutmylink`; `tsuguard` dùng crate `tsubak`).
Vì vậy thứ tự là **sửa điểm yếu → đo được → thêm tính năng**. "Mạnh nhất" nghĩa là giải pháp đã được kiểm định, có số đo và có test,
không phải nhiều công nghệ nhất.

Nền hiện tại đã tốt, **giữ nguyên, không viết lại**: lõi Rust `#![forbid(unsafe_code)]`, mTLS 1.3 ghim vân tay, Automerge + LWW/HLC,
tệp khối BLAKE3, `.tsubak` Argon2id + XChaCha20-Poly1305, 6 đích fuzz, `THREAT_MODEL.md`.

## 2. Việc cần làm

Mỗi mục dưới đây là một Phase trong `docs/PLAN.md`, một ngữ cảnh làm một Phase. Đối chiếu lại với mã trước khi làm; nhận định nào ở phiếu
này sai thì ghi vào mục 7 và bỏ qua. Phase P6 (thử thật hai máy) vẫn chờ chủ dự án và **không chặn** phiếu này.

### N0. Lập kế hoạch

- [x] Sync bộ quy ước bản mới nhất (repo đang ở `v13.24.1`); `check-standards.sh` đạt.
- [x] Chép N1-N6 vào `docs/PLAN.md` kèm tiêu chí nghiệm thu; chỉnh thứ tự nếu có lý do, ghi lý do.

### N1. Vá điểm yếu đã thấy trong mã

- [x] **`panic` làm sập cả app**: `Cargo.toml` đặt `panic = "abort"` ở profile `release`, nên `catch_unwind` ở
      `crates/tsulink-capi/src/lib.rs:49` không có tác dụng trong bản phát hành. Chọn cách sửa (dự kiến `panic = "unwind"` cho thư viện FFI),
      kiểm cả cầu Dart, thêm test chạy trên bản `--release`.
- [x] **Một máy lạ làm nghẽn cổng nghe**: bắt tay TLS chạy tuần tự trong `accept`, tối đa 10 giây mỗi kết nối (ADR-0001, mục Hệ quả).
      Cho bắt tay song song, có trần số kết nối tổng và theo từng IP. Test: 50 kết nối treo không cản thiết bị đã ghép đôi.
- [x] **Dữ liệu lưu rõ trên đĩa**: `rows.jsonl`, `devices.json`, `docs/`, `blobs/` (`THREAT_MODEL.md` 3.5). Thêm kho mã hoá có xác thực dùng
      sẵn cho cả bốn, khoá do app lấy từ kho khoá của hệ điều hành, có đường chuyển dữ liệu cũ không mất mát. Sửa tệp trên đĩa phải bị phát
      hiện, gồm cả việc chèn vân tay lạ vào `devices.json`.
- [ ] **Thiết bị đã ghép đôi có toàn quyền ghi** (`THREAT_MODEL.md` 3.3): thêm quyền theo thiết bị (chỉ đọc, đọc/ghi, giới hạn theo bảng),
      kiểm ở bên nhận.

### N2. Mật mã cho tương lai

- [ ] ADR: trao đổi khoá lai hậu lượng tử `X25519MLKEM768` cho TLS 1.3. Nhà cung cấp `ring` đang dùng không có ML-KEM; đánh giá `aws-lc-rs`
      trên Windows x64 và Android (arm64-v8a, armeabi-v7a, x86_64): dựng được, kích thước gói, thời gian bắt tay.
- [ ] Đạt ⇒ bật chế độ lai, vẫn nói chuyện được với bản cũ; test xác nhận hai bản mới **thật sự** thương lượng nhóm lai. Chưa đạt ⇒ ghi số đo
      và điều kiện xét lại vào ADR, không bật nửa vời.
- [ ] ADR: thay khoá thiết bị (xoay, máy mất, cài lại) mà không phải ghép đôi lại từ đầu; khoá mới phải được khoá cũ ký.
- [ ] Theo dõi chữ ký hậu lượng tử ML-DSA, chưa bật khi hệ sinh thái X.509/rustls chưa ổn định. MUST NOT tự viết thuật toán mật mã.

### N3. Kiểm chứng và chuỗi cung ứng

- [ ] Test theo tính chất (`proptest`) cho LWW/HLC và gộp: giao hoán, kết hợp, lặp lại không đổi kết quả, hai máy luôn hội tụ.
- [ ] Test mạng xấu: mất gói, đứt giữa chừng, đầy đĩa, tắt app khi đang ghi, đồng hồ lệch. Không trường hợp nào được mất dữ liệu cục bộ.
- [ ] Fuzz riêng cho tin ghép đôi (B4, hiện chỉ phủ gián tiếp), kho trên đĩa (B8) và biên C ABI (B9); fuzz dài theo lịch.
- [ ] `cargo deny` (giấy phép, nguồn, phụ thuộc trùng), độ phủ test có ngưỡng, `cargo-semver-checks` cho API công khai, Miri cho phần chạy được.
- [ ] Khi phát hành gói nhị phân: SBOM + chứng thực nguồn gốc dựng trong cùng PR (huy hiệu C3).

### N4. Tốc độ, có số đo

- [ ] Bộ đo trước khi tối ưu: thời gian bắt tay, 100 000 bản ghi, tệp 1 GiB, RAM đỉnh; lưu mốc vào repo.
- [ ] Tối ưu theo kết quả đo. Ứng viên: gửi nhiều khối gối đầu, băm song song, nén khối nén được (có trần chống bom nén), gửi phần thay đổi của
      tệp, không giữ khoá `docs` suốt phiên (`Node::run_session`) để đồng bộ nhiều thiết bị cùng lúc.
- [ ] QUIC thay TCP chỉ khi số đo trên Wi-Fi thật hơn rõ rệt; quyết bằng ADR.

### N5. Tính năng cho app dùng thư viện

- [ ] Lấy tệp mới ngay trong một lượt đồng bộ (hiện app thử phải đồng bộ hai lượt).
- [ ] Một phiên cho nhiều thiết bị; tạm dừng/tiếp tục; ưu tiên dữ liệu nhỏ trước tệp lớn; chọn phần cần đồng bộ.
- [ ] Xem trước thay đổi và xung đột, hoàn tác lần đồng bộ gần nhất trong thời hạn có giới hạn.
- [ ] Nhật ký bảo mật cục bộ (ghép đôi, gỡ, bị từ chối), không ghi nội dung; công cụ tự chẩn đoán mạng (tường lửa, multicast bị chặn, khác mạng).
- [ ] Nghe cả IPv6 nội bộ (`Node::listen` hiện chỉ mở IPv4).
- [ ] Mỗi tính năng có đủ ở Rust, C ABI/.NET và Dart. Hỏi `sound-db`, `tsutmylink` cần gì trước; không làm tính năng chưa có app nào dùng.

### N6. Tài liệu và bàn giao

- [ ] Hướng dẫn tích hợp cho từng ngôn ngữ, ví dụ chạy được, bảng mã lỗi, cách nâng cấp từ 0.11.
- [ ] Điều kiện phát hành `1.0.0`: N1-N3 xong, P6 đạt trên máy thật, API ổn định.
- [ ] Đổi giao thức/API ⇒ phiếu `HD` cho mọi repo dùng; đổi `LOCAL_SYNC.md` ⇒ phiếu `HD` cho tsumind-standards, không sửa `.standards/`.

## 3. Ràng buộc bắt buộc ở mọi Phase

| Ràng buộc | Chuẩn |
| --- | --- |
| Không internet, máy chủ trung gian, tài khoản hay telemetry; luật L1-L7 giữ nguyên | `LOCAL_SYNC.md` mục 1, ADR-0008 |
| Lõi Rust an toàn bộ nhớ; `unsafe` chỉ ở lớp FFI; không viết mới C/C++; cảnh báo là lỗi | `LANGUAGE_SELECTION.md` 5.2 |
| Cập nhật `THREAT_MODEL.md` **trước** mã chạm mạng, định dạng, quyền; thay đổi lớn có ADR | `LANGUAGE_SELECTION.md` 5.2 |
| Không làm yếu lớp bảo vệ nào, kể cả tạm thời; nếu buộc phải ⇒ dừng, ADR, chủ dự án duyệt | `SECURITY_BASELINE.md` 12.4 |
| Định dạng/giao thức mới mang số phiên bản + tên thuật toán; tệp `.tsubak` cũ luôn đọc được; `tsubak` không kéo phụ thuộc mạng | `LANGUAGE_SELECTION.md` 5.2, KN10 |
| Windows x64 rồi Android; không thêm việc cho Linux, macOS, iOS | ADR-0009 |
| Phụ thuộc mới: còn bảo trì, giấy phép hợp Apache-2.0, ghim phiên bản, miễn phí | `SECURITY_BASELINE.md` mục 5 |
| Tự chọn phương án kỹ thuật, ghi lý do; chỉ hỏi chủ dự án việc giao diện hoặc lựa chọn quan trọng | `AGENT_PROTOCOL.md` 6.5-6.6 |

## 4. Bằng chứng

Đọc mã và tài liệu lúc lập phiếu (nhánh `docs/state-truoc-khoi-dong-lai`, `fa843dc`), **chưa chạy thử để tái hiện**: `Cargo.toml` (`[profile.release]`),
`crates/tsulink-capi/src/lib.rs:49`, `crates/tsulink/src/tls.rs:83`, `crates/tsulink/src/node.rs` (`listen`, `run_session`),
`docs/adr/0001-*.md` mục Hệ quả, `docs/THREAT_MODEL.md` mục 3.3, 3.5, 4.

## 5. Bài học rút ra

- `catch_unwind` ở biên FFI vô hiệu khi profile phát hành đặt `panic = "abort"`; test ở chế độ debug không bắt được. Xác nhận xong ở N1 ⇒
  ghi AKB và gửi phiếu `KN` để các repo Rust có FFI khác tự kiểm.

## 6. Tiêu chí xong

- N0-N6 xong, hoặc mục không làm có lý do và số đo; mọi cổng CI xanh; 0 cảnh báo bảo mật mức cao chưa xử lý.
- Mọi điểm yếu ở N1 có test hồi quy; `THREAT_MODEL.md` khớp mã.
- `sound-db`, `tsutmylink`, `tsuguard` dựng được với bản mới, hoặc đã nhận phiếu hướng dẫn chuyển đổi.

## 7. Kết quả (phiên nhận điền)

- **Đã làm**: N0; N1 hai mục đầu (Phase N1a); N1 mục 3 kho mã hoá (Phase N1b, ADR-0007, PR #44) - chọn bật bằng
  `Node::open_encrypted`, app cũ không đổi hành vi; thấy thêm và sửa: kho bản ghi cấp lại `seq` đã dùng sau viết gọn. N1 tách N1a/N1b/N1c vì kho mã hoá và quyền theo thiết bị mỗi việc cần ADR riêng.
  Nhận định ở phiếu đúng; thấy thêm: cổng ghép đôi nghẽn cả SAU bắt tay (30 giây/kết nối), panic tác vụ nền bị báo là "đã huỷ".
- **Ngày**:
- **Ghi chú cho phiên gửi**:
