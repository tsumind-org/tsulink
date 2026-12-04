# Đóng góp cho tsulink

Cảm ơn bạn quan tâm. Repo theo bộ quy ước chung
[tsumind-standards](https://github.com/tsumind-org/tsumind-standards) (bản sao chỉ-đọc ở `.standards/`, không sửa).

## Báo lỗi, đề xuất

- Lỗi: mở Issue theo mẫu **Báo lỗi** (<https://github.com/tsumind-org/tsulink/issues/new/choose>) - phiên bản (thẻ git),
  thành phần, nền tảng, bước tái hiện, mong đợi và thực tế. Tiếng Việt hoặc tiếng Anh.
- Tính năng: mẫu **Đề xuất**. Đổi giao thức trên dây phải sửa chuẩn `LOCAL_SYNC.md` ở tsumind-standards TRƯỚC.
- Lỗ hổng bảo mật: KHÔNG mở Issue - theo [`SECURITY.md`](SECURITY.md).
- Người duy trì đọc mọi Issue và phản hồi trong vài ngày.

## Quy trình PR

1. Tách nhánh từ `main` (`feat/...`, `fix/...`, `docs/...`); commit dạng `type(scope): mô tả`.
2. Mở PR vào `main`; check CI bắt buộc phải xanh; người duy trì rà PR của người đóng góp trước khi gộp (squash). Không đẩy thẳng `main`.
3. Cập nhật `CHANGELOG.md` mục `[Chưa phát hành]` cho mọi thay đổi người dùng thấy được.

## Yêu cầu để PR được nhận

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings   # 0 cảnh báo
cargo test
python3 conformance/check_sas_vector.py
```

- **Chính sách kiểm thử (BẮT BUỘC)**: mọi tính năng hoặc thay đổi hành vi phải kèm test tự động trong cùng PR; sửa lỗi phải kèm
  test hồi quy tái hiện lỗi đó. Mã đọc dữ liệu không tin cậy (khung mạng, URI ghép đôi, lời rao, `.tsubak`) thêm/cập nhật đích
  fuzz ở `fuzz/` (CI chạy mỗi đích 45 giây mỗi PR).
- Vector đối chiếu ở `conformance/` chỉ THÊM, không sửa vector đã phát hành.
- Đổi API `node` ⇒ sửa cả C ABI + `include/tsulink.h`, `bindings/dotnet`, `bindings/dart` rồi `scripts/gen-dart-bridge.sh` (ADR-0005).
- Lõi `#![forbid(unsafe_code)]`; không tự cài đặt mật mã; không thêm phụ thuộc gọi mạng ra internet; phụ thuộc ghim trong
  `Cargo.lock`. Mã mới viết bằng Rust (không C/C++).
- Đóng góp theo giấy phép Apache-2.0 của repo.

## English

- **Bugs**: open an issue with the *Bug report* form (<https://github.com/tsumind-org/tsulink/issues/new/choose>): version
  (git tag), component, platform, steps to reproduce, expected vs actual. Vietnamese or English are both fine.
- **Features**: use the *Feature request* form. Wire-protocol changes must first change the `LOCAL_SYNC.md` specification in
  tsumind-standards.
- **Security vulnerabilities**: never in a public issue - follow [`SECURITY.md`](SECURITY.md#english-summary).
- **Pull requests**: branch from `main`, open a PR against `main`; the required CI checks must pass and the maintainer reviews
  contributors' pull requests before a squash merge. Update `CHANGELOG.md` (`[Chưa phát hành]` = Unreleased) for any user-visible change.
- **Acceptance requirements**: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` (zero warnings),
  `cargo test`, `python3 conformance/check_sas_vector.py`.
- **Test policy (mandatory)**: every new feature or behaviour change MUST add automated tests in the same pull request, and
  every bug fix MUST add a regression test. Code that parses untrusted input (network frames, pairing URIs, discovery
  announcements, `.tsubak` files) must add or update a fuzz target in `fuzz/`; CI fuzzes every target on every pull request.
- Conformance vectors in `conformance/` are append-only. Changing the `node` API requires updating the C ABI, the header,
  the .NET and Dart bindings (ADR-0005). The core crates forbid `unsafe`; no home-made cryptography; no dependency that
  talks to the internet; new code is Rust only.
- Contributions are licensed under Apache-2.0.
