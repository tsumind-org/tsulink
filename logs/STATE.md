# STATE.md - Trạng thái project

> Agent đọc file này ở đầu mỗi phiên và cập nhật ở cuối mỗi phiên.
> Quy trình: `.standards/docs/AGENT_PROTOCOL.md`.

## Hàng đợi task (làm từ trên xuống)

- [ ] TL1 phase P6 (bước 6: test mục 10 LOCAL_SYNC + thử thật Android ↔ Windows); tsudev-ui-flutter màn "Đồng bộ thiết bị" dùng `bindings/dart` v0.6.0 (`logs/handover/20261125-TL1_khoi-tao-tsulink.md`) - kế hoạch phase ở mục "Phase" của phiếu

## Đang thực hiện

| Task | Agent | Bắt đầu |
| --- | --- | --- |
| TM7 đổi tên TsuMIND - nhánh `chore/tm7-doi-ten-tsumind` (WIP, đã push), xem `docs/PLAN.md` Phase TM7 | agent-tsulink | 01/12/2026 |

> **Bước tiếp (phiên sau)**: (1) chạy cổng: `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings &&
> cargo test`, `python3 conformance/check_sas_vector.py`, .NET smoke (`bindings/dotnet/TsuMind.Link.Smoke`),
> `scripts/gen-dart-bridge.sh` rồi `git diff --exit-code` (doc comment `TsuLink` đổi trong `api/mod.rs` + `api.dart`),
> test Dart; `NAMING_LEGACY=full NAMING_STRICT=1 .standards/scripts/check-naming.sh`. (2) mở PR
> `chore(brand): đổi tên TsuDEV → TsuMIND (TM7)`, CI xanh ⇒ tự merge (ADR-0002/AM1), tag `v0.8.0`. (3) PR riêng đổi tên
> job `Quy ước tsudev` → `Quy ước` + phiếu cho phiên `tsumind-standards` đổi ruleset (TM7XR 1.3). (4) điền mục 7 TM7,
> mục 3 TM7XR, mục 5 TMD1, mục 4 SEC3/GH1 (rà GitHub: code scanning/Dependabot/PR/nhánh). (5) phiếu cho `sound-db`:
> pubspec trỏ `bindings/dart` - đổi sang 0.8.0 không phải sửa mã Dart. `bindings/dart/cargokit/build_tool/pubspec.lock`
> chưa theo dõi; sound-db ghim `f245a3b` chờ thẻ `v0.7.0` (chưa có - gắn thẻ v0.7.0 tại f245a3b). Upstream cargokit commit tệp này (`!pubspec.lock`) - cân nhắc commit để ghim.

## Đã hoàn thành (mới nhất trên cùng)

- 01/12/2026 - TB1, 0.7.0: `.tsubak` qua Dart (`tsubakWrite`/`Read`/`Extract`/`Inspect`, `TsubakException` có kiểu, vector
  `tsubak-vectors-v1.json` chạy qua ràng buộc) + C ABI `tsulink_tsubak_*`, `tsulink_last_error_detail`; lõi `tsubak::Fault`.
  Còn: ghi/đọc theo luồng + tiến độ/huỷ (qulythuchi), .NET bọc `tsubak`, Flutter web - chưa có phiếu

- 26/11/2026 - TL1-P5, 0.6.0: mặt tiền `node` + kho đĩa `store`, C ABI `tsulink-capi` + .NET `Tsudev.Link`, plugin Flutter `bindings/dart` (frb 2.13.0); sửa `Receiver::push` thiếu `flush`; 100 test Rust + .NET + Dart trọn đường

- 26/11/2026 - TL1-P4, 0.5.0: khung đồng bộ (bắt tay lược đồ, HLC + LWW + bia mộ, Automerge, tệp khối BLAKE3 nối lại), 87 test; `.standards` v7.1.1

- 26/11/2026 - TL1-P2, 0.4.0: phiên ghép đôi QR + so mã số có cam kết, khoá 10 phút, kho thiết bị (62 test)

- 26/11/2026 - TL1-P3, 0.3.0: `.tsubak` (ADR-0002), 49 test, `verify_libsodium.py` 36 ca khớp libsodium 1.0.18

- 26/11/2026 - TL1 bước 1, 0.2.0: danh tính P-256, mTLS 1.3 ghim, cổng nghe L1/L4, khám phá multicast Lotus v2 (29 test)

- 25/11/2026 - Khởi tạo repo, 0.1.0: `addr`, `pairing`, `sas` + vector, CI

## Quyết định quan trọng

> Quyết định kiến trúc lớn thì viết ADR riêng theo `docs/templates/ADR.md` và chỉ
> ghi một dòng tham chiếu ở đây.

- 26/11/2026 - Ràng buộc qua mặt tiền `node`, kho do lõi giữ trên đĩa, C ABI + flutter_rust_bridge - `docs/adr/0005-rang-buoc-flutter-va-c-abi.md`

- 26/11/2026 - Khung đồng bộ: LWW/HLC, con trỏ theo nhật ký bên gửi, Automerge, tệp khối - `docs/adr/0004-khung-dong-bo.md`
- 26/11/2026 - Giao thức ghép đôi + cam kết nonce khi so mã số - `docs/adr/0003-phien-ghep-doi.md`
- 26/11/2026 - Khuôn `.tsubak` bản 1 - `docs/adr/0002-dinh-dang-tsubak.md`
- 26/11/2026 - Khám phá + mTLS dựng lại theo Lotus v2, không phụ thuộc crate `localsend` - `docs/adr/0001-kham-pha-va-mtls-tu-loi-lotus-v2.md`

## Sự cố bảo mật

> Ghi theo `.standards/docs/SECURITY_BASELINE.md` mục 9. Để trống nếu chưa có.

- (chưa có)
