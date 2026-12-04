# ADR-0007 - Kho mã hoá có xác thực trên đĩa (`vault` bản 1)

- **Trạng thái**: Chấp nhận - 04/12/2026
- **Bối cảnh**: phiếu `DP-0007` N1, Phase N1b. `Node` lưu dữ liệu D3 RÕ trong `data_dir`: `rows.jsonl` + `rows-meta.json`
  (`FileRowStore`), `devices.json`, `docs/<hex mã>.automerge`, `blobs/<BLAKE3>` (`THREAT_MODEL.md` 3.5). Ai đọc được thư mục
  (máy tính dùng chung, bản sao lưu hệ điều hành, điện thoại đã root, ổ bị tháo) đọc được dữ liệu; ai ghi được thì chèn vân
  tay lạ vào `devices.json` ⇒ thiết bị của kẻ tấn công được mTLS tin như đã ghép đôi. `Node::open_with_store` (0.10.0) chỉ
  cho app tự mã hoá phần bản ghi; ba phần còn lại không có lối nào.

## Phương án đã xét

| Phương án | Lý do không chọn / chọn |
| --- | --- |
| Để app tự mã hoá cả thư mục (mã hoá ổ đĩa, SQLCipher) | Không có lối cho `devices.json`/`docs`/`blobs`; mỗi app làm lại một lần, dễ sai |
| SQLCipher / SQLite mã hoá trong thư viện | Kéo mã C (cấm viết mới C/C++, `LANGUAGE_SELECTION.md` 5.2); thay cả khuôn lưu |
| Mật khẩu người dùng + Argon2id | Mở app phải gõ mật khẩu; đồng bộ nền không chạy được. Kho khoá hệ điều hành đã bảo vệ khoá tốt hơn |
| **Khoá 32 byte do app giữ trong kho khoá hệ điều hành + AEAD từng tệp** (chọn) | Không đổi cách app dùng thư viện ngoài một hàm mở; thuần Rust; dùng lại `dryoc` đã ghim cho `.tsubak` |

## Quyết định

1. **Chọn bật, không phá app cũ.** Hàm mở mới `Node::open_encrypted(cfg, StorageKey, cert, key)` và
   `Node::open_with_store_encrypted(cfg, store, StorageKey, cert, key)`; `Node::open`/`open_with_store` giữ nguyên hành vi.
   `StorageKey` = 32 byte ngẫu nhiên (`StorageKey::generate`), app cất trong kho khoá hệ điều hành (AndroidKeyStore bọc khoá,
   DPAPI/CNG trên Windows) như khoá thiết bị - thư viện không ghi khoá ra đĩa, giữ trong `Zeroizing`.
2. **Tệp đầu kho `vault.json`** (rõ, có xác thực), có tên thuật toán + phiên bản (`LANGUAGE_SELECTION.md` 5.2 điểm 6):
   `{"format":"tsulink-vault","v":1,"aead":"xchacha20poly1305-ietf","kdf":"blake3-derive-key","id":"<32 hex>","check":"<64 hex>"}`.
   `id` = 16 byte ngẫu nhiên của kho; `check` = BLAKE3 có khoá (`K_check`) trên chuỗi chuẩn của các trường kia. Sai khoá hoặc
   sửa tệp đầu ⇒ `Error::StorageKey` (mã **24**) trước khi chạm tệp nào. Thư mục đã có `vault.json` mà mở bằng hàm không khoá
   ⇒ `Error::StorageKeyRequired` (mã **25**) - không bao giờ tạo lại kho rõ đè lên kho mã hoá.
3. **Khoá con** `K_x = BLAKE3.derive_key("tsulink kho v1 <x>", khoá ‖ id)` với `x` ∈ {`check`, `file`, `log`, `blob`, `name`}:
   mỗi khoá một việc, đổi kho (id khác) ⇒ khoá con khác. Không tự viết thuật toán: BLAKE3 (KDF + MAC có khoá) và
   XChaCha20-Poly1305-IETF (`dryoc` 2.0.1, khớp libsodium) đều đã được kiểm định.
4. **Đầu tệp chung 8 byte** `"TLKV" ‖ v=1 ‖ alg=1 (XChaCha20-Poly1305-IETF) ‖ loại ‖ 0`, luôn nằm trong dữ liệu xác thực (AAD).
   - **Loại 1 - tệp nhỏ** (`devices.tlk`, `rows-meta.tlk`, `docs/*.tlk`): đầu ‖ nonce 24 ngẫu nhiên ‖ AEAD(`K_file`). AAD =
     đầu ‖ tên logic của tệp ⇒ tráo tệp này sang tên khác bị phát hiện. Ghi nguyên tử như cũ.
   - **Loại 2 - nhật ký bản ghi** (`rows.tlk`): đầu ‖ hạt 16 ngẫu nhiên, rồi từng bản ghi `độ dài u32 LE ‖ nonce 24 ‖ bản mã`
     (bản rõ = dòng JSON cũ `{seq,row}`, ≤ 64 MiB). AAD bản ghi `i` = đầu ‖ `c_i`; `c_0` = BLAKE3 có khoá `K_log`(đầu ‖ hạt),
     `c_{i+1}` = BLAKE3 có khoá `K_log`(`c_i` ‖ nonce ‖ bản mã). Sửa, xoá, chèn hay đổi chỗ một bản ghi giữa nhật ký ⇒ chuỗi gãy ⇒
     `Error::Corrupt`. Bản ghi cuối thiếu byte (mất điện) bị cắt như nhật ký rõ. Viết gọn = ghi lại cả tệp với hạt mới.
   - **Loại 3 - tệp khối** (`blobs/<tên>.tlk`): đầu ‖ mã tệp 16 ngẫu nhiên, rồi các đoạn: đoạn `i` = AEAD(`K_blob`, nonce =
     mã tệp ‖ `i` u64 LE, khối `i` của bản rõ 1 MiB, AAD = đầu ‖ mã tệp ‖ BLAKE3 bản rõ (32 byte) ‖ `i` ‖ cờ cuối). Đọc ngẫu nhiên
     theo khối (phục vụ đồng bộ, nối lại tệp nhận dở) mà không giải mã cả tệp; cắt cụt ở ranh giới đoạn ⇒ cờ cuối sai ⇒ lỗi;
     tệp rỗng có đúng một đoạn rỗng mang cờ cuối. Tệp nhận dở `<tên>.tlk.tsulink-part` cũng là bản mã.
5. **Tên tệp không lộ nội dung**: `docs/<hex BLAKE3 có khoá K_name("doc:" ‖ mã)>.tlk` (bản rõ = độ dài mã u32 LE ‖ mã ‖ bản lưu
   Automerge; nạp lại kiểm tên khớp mã), `blobs/<hex BLAKE3 có khoá K_name("blob:" ‖ BLAKE3)>.tlk` - người đọc thư mục không
   dò được "máy này có tệp X không" từ BLAKE3 đã biết.
6. **Tệp trong kho mã hoá**: `Node::file_path` trả `None` (không có tệp rõ để trỏ tới); thêm `Node::file_has(hash)` và
   `Node::file_export(hash, dest)` (giải mã ra `dest` qua tệp tạm, kiểm BLAKE3, đổi tên nguyên tử) - có ở CẢ kho rõ.
   `SyncReport` thêm `received` (BLAKE3 các tệp đã nhận); `files` ở kho mã hoá trỏ tới bản mã. Đối chiếu app dùng
   (04/12/2026): `tsutmylink` không dùng tệp (`open_with_store`), `sound-db` chỉ dùng `tsubak` ⇒ chưa app nào phụ thuộc
   `file_path`, không phải hỏi trước.
7. **Chuyển dữ liệu cũ, không mất mát, chịu tắt giữa chừng**: `open_encrypted` trên thư mục rõ ⇒ (a) ghi `vault.json` TRƯỚC
   (từ đây hàm không khoá bị chặn, mục 2); (b) từng phần: ghi bản mã nguyên tử RỒI mới xoá bản rõ - `devices.json`,
   `rows.jsonl` + `rows-meta.json` (đọc bằng `FileRowStore` rõ, giữ nguyên `log`, `seq`, con trỏ), `docs/*.automerge`,
   `blobs/<BLAKE3>`; tệp tạm/nhận dở rõ bị xoá (tải lại được). Bản rõ còn ⇒ chuyển lại từ đầu phần đó (ghi đè bản mã cùng nội
   dung) ⇒ chạy lại bao nhiêu lần cũng ra cùng kết quả. Không có đường ngược mã hoá → rõ.
8. **Trần**: bản ghi nhật ký ≤ 64 MiB, tệp nhỏ ≤ 256 MiB (đọc trọn bộ nhớ như hiện nay).

## Hệ quả

- Ngoài phạm vi (ghi `THREAT_MODEL.md` 3.5): **quay lui** cả tệp/cả thư mục về bản cũ hợp lệ, xoá trọn một tệp, hay cắt đuôi
  nhật ký đúng ranh giới bản ghi - phát hiện cần bộ đếm đơn điệu đáng tin ngoài đĩa (hệ điều hành chưa cho thư viện chung trên
  mọi đích); siêu dữ liệu (số tệp, kích thước, thời điểm); khoá trong bộ nhớ tiến trình app; mất khoá ở kho khoá hệ điều hành
  (cài lại app) ⇒ dữ liệu cục bộ không mở được, ghép đôi lại rồi đồng bộ về từ máy kia.
- Đổi khoá kho (`rekey`) chưa làm - chưa app nào cần; khuôn đã chừa (`vault.v`, `id` mới ⇒ khoá con mới).
- Mã lỗi chỉ THÊM: 24 `StorageKey`, 25 `StorageKeyRequired`.
- Ràng buộc (ADR-0005): C ABI `tsulink_storage_key_generate`, `tsulink_node_open_encrypted`, `tsulink_node_file_has`,
  `tsulink_node_file_export`; .NET `Node.OpenEncrypted`, `GenerateStorageKey`, `FileHas`, `FileExport`; Dart
  `LinkNode.openEncrypted`, `generateStorageKey`, `fileHas`, `fileExport`.
- Nghiệm thu: test sửa từng loại tệp (`vault.json`, `devices.tlk` gồm chèn vân tay, `rows-meta.tlk`, `rows.tlk` sửa/xoá/đổi
  chỗ bản ghi, `docs/*.tlk` sửa/tráo, `blobs/*.tlk` sửa/tráo/cắt cụt) đều bị phát hiện; chuyển dữ liệu cũ dừng ở mọi bước rồi
  mở lại không mất bản ghi/tài liệu/tệp/thiết bị; hai `Node` mã hoá đồng bộ được với nhau và với `Node` rõ.
