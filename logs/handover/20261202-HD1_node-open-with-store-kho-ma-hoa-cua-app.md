# PHIẾU TRAO ĐỔI LIÊN DỰ ÁN - `Node` nhận `RowStore` của app (kho mã hoá) thay vì luôn dùng `FileRowStore` rõ

- **Mã phiếu**: 20261202-HD1 (`HD` hợp đồng dùng chung - API công khai của crate `tsulink`)
- **Từ**: tsutmylink (phiên `tsutmylink-7b`, agent `agent-tsutmylink`) - **Đến**: tsulink
- **Thời điểm**: 23:40 02/12/2026
- **Trạng thái**: XONG (03/12/2026, thẻ `v0.10.0`)
- **Ưu tiên / hạn**: cao - chặn tsutmylink P7 mục 1 (đồng bộ thiết bị)
- **AKB**: không (sẽ ghi DEC ở `tsutmylink` khi chốt ADR-0008)

## 1. Bối cảnh

Tsu Tmy LINK có sổ văn bản mức **D2** (trích yếu có thể chứa tên công dân), lưu trong SQLite mã hoá (SQLite3MC, lược đồ
SQLCipher v4, khoá 256 bit từ kho khoá nền tảng - ADR-0004 của tsutmylink). Lõi đã có LWW theo HLC + bia mộ riêng.

`Node::open` (`crates/tsulink/src/node.rs:183-193`) luôn tạo `FileRowStore` ⇒ `rows.jsonl` là **JSON rõ trên đĩa**.
THREAT_MODEL của tsulink tự ghi điều này (dòng 95: "app có dữ liệu D2+ dùng kho riêng mã hoá (`RowStore`)"), nhưng
`Node` - mặt tiền duy nhất có ghép đôi/thiết bị/`sync_with` - **không cho app cấp `RowStore`** (ADR-0005 tsulink: "App không
còn tự cấp `RowStore`"). Nếu tsutmylink dùng `Node` như hiện tại thì: (1) bản sao D2 rõ trên đĩa, hạ tư thế bảo mật;
(2) hai lớp LWW độc lập (HLC của node khác HLC của lõi) có thể chọn khác nhau khi sửa đồng thời ⇒ lệch dữ liệu im lặng.

`sync::run` và `Replica<R>` đã tổng quát theo `R: RowStore`; chỉ `Node` bị ghim `FileRowStore` (`node.rs:162`).

## 2. Việc / đề xuất cụ thể

- [x] Thêm hàm khởi tạo nhận kho của app, ví dụ:
  `Node::open_with_store(cfg: NodeConfig, store: Box<dyn RowStore>, cert_der: &[u8], key_pkcs8_der: &[u8]) -> Result<Arc<Node>, Error>`
  (trường `replica: Replica<Box<dyn RowStore>>` + `impl RowStore for Box<dyn RowStore>`; `Node::open` giữ nguyên, gọi
  hàm mới với `FileRowStore`). Giữ `data_dir` cho `devices.json`, `docs/`, `blobs/`.
- [x] Giữ công khai và ổn định (semver) các kiểu app cần để cài `RowStore`: `sync::table::{RowStore, Row, Cursor}`,
  `sync::hlc::Hlc` (trường `ms`, `c`, `node`), `Error` (biến thể app trả khi kho hỏng, vd. `Error::Io`/`Error::Store`).
- [x] Nêu rõ trong tài liệu `RowStore`: `node` trong `Hlc` là chuỗi do app chọn; tsulink so `(ms, c, node)` theo thứ tự
  từ điển. (tsutmylink sẽ đưa HLC lõi `<ms>-<đếm>-<nút 16 hex>` vào đúng ba trường này ⇒ một thứ tự LWW duy nhất.)
- [x] Test: `Node` hai đầu loopback với kho trong bộ nhớ (`MemRowStore` hoặc kho test) đồng bộ đúng như `FileRowStore`.
- [x] Phát hành thẻ mới (vd. v0.10.0), ghi CHANGELOG; Dart/C ABI không bắt buộc đổi (tsutmylink gọi crate Rust trực tiếp
  từ cầu flutter_rust_bridge của mình, không qua `bindings/dart`).

## 3. Bằng chứng

- `crates/tsulink/src/node.rs:162` `replica: Replica<FileRowStore>`; `:193` `let store = FileRowStore::open(&cfg.data_dir)?;`
- `docs/THREAT_MODEL.md:95` (`rows.jsonl` của `FileRowStore` là JSON rõ).
- `docs/adr/0005-rang-buoc-flutter-va-c-abi.md:44` (app không tự cấp `RowStore`).
- tsutmylink `docs/adr/ADR-0004-*.md` mục 4 (HLC lõi), `ADR-0008-*.md` (đề xuất tích hợp, viết cùng phiếu này).

## 4. Bài học rút ra

- Mặt tiền "dễ dùng" của thư viện đồng bộ phải cho cắm kho của app: app có dữ liệu D2+ hoặc đã có LWW riêng sẽ không
  dùng được kho mặc định, và lúc đó không còn đường nào ngoài viết lại phần ghép đôi/phiên - phần nhạy cảm nhất.
- Hai lớp LWW chồng nhau (thư viện + app) không hội tụ bảo đảm; nên để một nơi quyết (kho của app qua `RowStore`).

## 5. Phương án và lý do

| Phương án | Ưu | Nhược | Bên đề xuất |
| --- | --- | --- | --- |
| A. `Node::open_with_store` (đề xuất) | Kho mã hoá của app, một thứ tự LWW, không bản sao; đổi nhỏ (Replica/sync đã tổng quát) | Thêm API công khai phải giữ semver | tsutmylink |
| B. `NodeConfig` thêm khoá mã hoá cho `FileRowStore` | App dùng Dart như cũ | Vẫn hai lớp LWW + bản sao dữ liệu; tsulink phải tự làm mã hoá lúc lưu (thêm bề mặt mật mã) | - |
| C. tsutmylink tự ghép `session`/`transport`/`sync::run` | Không đổi tsulink | Lặp lại phần ghép đôi/khoá thiết bị/giới hạn sai - dễ sai bảo mật | - (loại) |

## 6. Tiêu chí xong

- Thẻ tsulink mới có `Node::open_with_store` + test loopback với kho không phải `FileRowStore`; CHANGELOG ghi.
- Báo lại phiên tsutmylink (thẻ + commit) để ghim vào `Cargo.toml`.

## 7. Kết quả (phiên nhận điền)

- **Đã làm**: phương án A. `Node::open_with_store(cfg, store: Arc<dyn RowStore>, cert_der, key_pkcs8_der)`
  (`crates/tsulink/src/node.rs`); `Node::open` gọi hàm mới với `FileRowStore`; `Node::row_store()` trả kho. `RowStore`
  cài sẵn cho `Box<T>`/`Arc<T>` (`sync/table.rs`). Tài liệu trait nêu hợp đồng LWW `(ms, c, node)`, `node` so theo byte.
  Thêm: `Node::write`/`delete` vượt mốc phiên bản đang có của bản ghi đó (app ghi thẳng vào kho với HLC lớn hơn đồng hồ
  của node không làm lần sửa qua `Node` thua). Test: `node::tests::kho_cua_app_dong_bo_hai_chieu_va_khong_tao_rows_jsonl`
  (hai `Node` qua mạng nội bộ, kho `InMemoryRowStore`, một bên ghi thẳng vào kho với HLC `…b0`; không có `rows.jsonl`),
  `sync::table::tests::sua_tai_may_thang_phien_ban_app_ghi_thang_vao_kho`, `kho_qua_box_dyn_giong_kho_goc`.
  THREAT_MODEL 3.5, ADR-0005 (Hệ quả, bổ sung), CHANGELOG 0.10.0.
- **Ngày**: 03/12/2026
- **Ghi chú cho phiên gửi**:
  1. Dùng `Arc<dyn RowStore>` thay `Box` như đề xuất để app giữ một tay cầm tới kho (đọc/ghi sổ của mình).
  2. Kiểu công khai giữ semver từ 0.10.0: `sync::table::{RowStore, Row, Cursor, InMemoryRowStore}`, `sync::hlc::Hlc`
     (`ms: u64`, `c: u32`, `node: String`), `Error::Io`/`Error::Corrupt` cho lỗi kho.
  3. `devices.json`, `docs/*.automerge`, `blobs/` VẪN lưu rõ trong `data_dir` ⇒ không đưa dữ liệu D2 vào `doc_*`/`file_*`.
  4. Kho phải: `put` ghi bền vững rồi mới trả, `seq` tăng nghiêm ngặt kể cả qua khởi động lại, `log_id` cố định suốt đời
     kho (đổi ⇒ máy kia đọc lại từ đầu). Đồng hồ HLC của lõi app phải ghi nhận các mốc nhận về (kho thấy
     chúng qua `put`), để mốc kế tiếp lớn hơn.
  5. Lỗi lệch giờ > 1 giờ vẫn từ chối trong `merge` (`Error::ClockSkew`).
  6. Ghim: `tsulink = { git = "https://github.com/tsumind-org/tsulink", tag = "v0.10.0" }` (commit ghi ở tin nhắn báo).
