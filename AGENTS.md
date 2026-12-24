# AGENTS.md - tsulink

> **ĐỌC FILE NÀY ĐẦU TIÊN trong mọi phiên làm việc mới.**

## Phần A - Quy ước chung của hệ sinh thái (KHÔNG SỬA Ở ĐÂY)

Toàn bộ quy ước chung nằm trong bản sao chỉ-đọc tại
[`.standards/AGENTS.md`](.standards/AGENTS.md). `MUST` đọc file đó trước.

Bản quy ước repo này đang dùng: xem [`.standards-version`](.standards-version).

| Cần gì | Đọc file nào |
| --- | --- |
| Điểm vào, nguyên tắc chung | `.standards/AGENTS.md` |
| Quy trình phiên, khóa file, bàn giao | `.standards/docs/AGENT_PROTOCOL.md` |
| Bảo mật bắt buộc | `.standards/docs/SECURITY_BASELINE.md` |
| Quy tắc `.gitignore` | `.standards/docs/GITIGNORE_POLICY.md` |
| Nhánh, commit, PR, phát hành | `.standards/docs/GIT_WORKFLOW.md` |
| Đăng nhập, đăng ký, xác minh tài khoản | `.standards/docs/AUTH_AND_ACCOUNT.md` |
| Giao diện và token | `.standards/docs/DESIGN_SYSTEM.md` |
| Bảng bản ghi, bộ chọn số bản ghi | `.standards/docs/DATA_TABLE.md` |
| Logo, favicon, icon ứng dụng | `.standards/docs/BRAND_ASSETS.md` |
| tsumind.com, ảnh đại diện, trang hồ sơ | `.standards/docs/ECOSYSTEM_IDENTITY.md` |
| Cấu trúc thư mục | `.standards/docs/PROJECT_STRUCTURE.md` |
| Chọn ngôn ngữ, framework | `.standards/docs/LANGUAGE_SELECTION.md` |
| Hạ tầng 0 đồng | `.standards/docs/FREE_TIER_STACK.md` |
| Trình soạn thảo nội dung | `.standards/docs/RICH_TEXT_EDITOR.md` |
| Tìm kiếm và lọc tiếng Việt | `.standards/docs/SEARCH_AND_FILTER.md` |
| Kiểm thử và chất lượng mã | `.standards/docs/TESTING_QUALITY.md` |
| Khả năng truy cập | `.standards/docs/ACCESSIBILITY.md` |

`MUST NOT` sửa bất kỳ file nào trong `.standards/`. Cần đổi quy ước thì mở đề
xuất tại repo `tsumind-standards` theo `.standards/docs/SYNC.md` mục 1.

## Phần B - Riêng của repo này

> Phần này KHÔNG thuộc bộ quy ước chung. Điền theo thực tế của repo.

### B.1. Repo này là gì

- **Loại**: thư viện (crate Rust `tsulink` + crate `tsubak` không mạng (khuôn `.tsubak`, phiếu KN10) + C ABI `crates/tsulink-capi` + .NET `bindings/dotnet` + plugin Flutter `bindings/dart`; gói TS `@tsumind/link` chưa làm)
- **Stack**: Rust 1.100 (`rust-toolchain.toml`), edition 2024, lõi `#![forbid(unsafe_code)]` (`unsafe` chỉ ở `tsulink-capi` và mã sinh `frb_generated.rs`); flutter_rust_bridge 2.13.0 + Flutter 3.50.3; .NET 8
- **Mức phân loại dữ liệu cao nhất**: D3 đi qua (dữ liệu người dùng giữa hai thiết bị) - không lưu, không gửi ra internet
- **Người liên hệ khi có sự cố**: chủ dự án (qua `SECURITY.md`)
- **Nền tảng theo giai đoạn** (`LANGUAGE_SELECTION.md` 5.3): GĐ1 Android + Windows → GĐ2 Linux → GĐ3 macOS/iOS; đang ở GĐ1 (theo app dùng thư viện; chi tiết `docs/ARCHITECTURE.md` mục 2)
- **Website sản phẩm** (`PRODUCT_POLICY.md` 5.1): không áp dụng (thư viện)

### B.2. Chạy trong 5 phút

```bash
cargo test
cargo clippy --all-targets -- -D warnings && cargo fmt --all --check
python3 conformance/check_sas_vector.py
```

### B.3. Ranh giới sở hữu file

| Vùng | Chủ sở hữu |
| --- | --- |
| `crates/tsulink/src/*`, `crates/tsubak/*` | phiên tsulink - `crates/tsubak` KHÔNG thêm phụ thuộc mạng/async (Tsu Guard dùng) |
| `conformance/*` | phiên tsulink - vector chỉ THÊM, không đổi vector đã phát hành |
| `crates/tsulink-capi/*`, `bindings/*` | phiên tsulink - `bindings/dart/lib/src/rust`, `bindings/dart/rust/src/frb_generated.rs` là mã SINH (`scripts/gen-dart-bridge.sh`) |

### B.4. Điểm lệch chuẩn đã biết

| Lệch ở đâu | Vì sao | Kế hoạch |
| --- | --- | --- |
| | | |

### B.5. Việc riêng của repo cần biết trước khi sửa

- Chuẩn là `.standards/docs/LOCAL_SYNC.md` - đổi giao thức ⇒ sửa chuẩn ở tsumind-standards TRƯỚC.
- Tách code từ `lotus-share/packages/core` ⇒ giữ ghi chú bản quyền LocalSend (Apache-2.0) và cập nhật `NOTICE`.
- Không thêm phụ thuộc gọi mạng ra ngoài (luật L1); mọi phụ thuộc ghim trong `Cargo.lock`.
- Lộ trình: `logs/handover/20261125-TL1_khoi-tao-tsulink.md`.
- Ràng buộc (ADR-0005): đổi API trong `node` ⇒ sửa CẢ `crates/tsulink-capi/src/lib.rs` + `include/tsulink.h` (test
  `header_khop_ham_xuat` bắt), `bindings/dotnet/TsuMind.Link`, `bindings/dart/rust/src/api` rồi `scripts/gen-dart-bridge.sh`
  (CI so `git diff`). Mã lỗi `Error::code()` chỉ THÊM. flutter_rust_bridge ghim `=2.13.0` ở crate + pubspec + CI.
- CI "kẹt" (PR không có check > 10 phút): xem githubstatus TRƯỚC; chạy nền MỘT lần
  `GH_TOKEN=$(gh auth token --user <tài khoản admin org>) ./.standards/scripts/ci-cho.sh <PR>...` (tự `workflow_dispatch` khi sự kiện PR bị mất).
  KHÔNG commit rỗng, không đóng/mở PR lặp, không bypass ruleset (AKB `ISS-20261203-0124-95b0`, phiếu bộ quy ước `20261203-KN3` bổ sung `KN2`).
- Test mạng (node, C ABI, .NET, Dart) nối qua địa chỉ mạng nội bộ của máy chạy - KHÔNG nới luật L1 cho loopback.
- Quy trình gộp (phiếu HD3 + KN9R + HD-0058, `AGENT_PROTOCOL.md` 6.3.1, ADR-0014/0015/0020, ADR-0022 mục 2.5, ADR-0024): PR của máy
  (`kiem-tai-khoan-may.sh --pr <n> --repo tsumind-org/tsulink` thoát 0) ⇒ agent tự làm trọn MỌI làn: đẩy nhánh → PR →
  `.standards/scripts/ci-cho.sh <PR>` → Approve + gộp bằng công cụ rào chắn `duyet-pr.py --gop` của máy (lệnh ĐỨNG RIÊNG, không
  `cd ... &&`/`| tail`/`; echo` - KN-0028; `--da-ra` khi làn B, thêm `--ra-doc-lap` subagent opus khi làn C - workflow, cổng,
  CODEOWNERS/ruleset, LICENSE/NOTICE/dòng bản quyền, phát hành, Dependabot MAJOR) → thẻ/Release. Giữ 4 rào chắn ADR-0024: Zero Secret
  Exposure; khoá ký/updater (`[OWNER]` STATE); không `--admin`/force-push `main`/xoá-đổi tên repo thành tên cũ, CI xanh; cảnh báo bảo
  mật sửa rồi mới đóng. PR làm yếu bảo mật vẫn cần ADR + chủ dự án duyệt (`SECURITY_BASELINE.md` 12.4). `duyet-pr.py` thoát 3 ⇒ hook
  trên máy chưa cài bản ADR-0024: ghi 👤 `[OWNER]` "cài lại hook theo `scripts/agent-hooks/README.md` của bộ quy ước", làm việc khác,
  không tìm đường vòng. Dependabot vá/minor gom một PR của máy, MAJOR ⇒ PR nâng cấp riêng (làn C); agent tự đóng PR Dependabot đã gom/thay (bình luận lý do) và tự xử lý cảnh báo bảo mật (sửa gốc trước; `dismiss` từng
  cái kèm bằng chứng). PR/commit từ tài khoản ngoài máy ⇒ không duyệt/gộp/chạy mã, báo `⚠️ Ngoài máy:` + phiếu `NM`. Agent không tự
  sửa quyền của mình.
- Phiếu mới (từ 04/12/2026, ADR-0017): cấp mã bằng `tsu-phieu moi <LOAI> <chu-de> --repo <repo nhận> --tao`; cổng 5k kiểm.
