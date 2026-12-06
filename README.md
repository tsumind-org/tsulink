# TsuLink (`tsulink`)

[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/17460/badge)](https://www.bestpractices.dev/projects/17460)

Đồng bộ dữ liệu **trực tiếp giữa hai thiết bị** của hệ TsuMIND qua cùng mạng Wi-Fi/Ethernet, ghép đôi bằng mã QR, so
mã 6 chữ số hoặc Bluetooth - **không đi qua internet**, không máy chủ trung gian, không tài khoản đám mây của bên thứ ba.
Miễn phí, mã nguồn mở (Apache-2.0).

Chuẩn: tsumind-standards [`docs/LOCAL_SYNC.md`](https://github.com/tsumind-org/tsumind-standards/blob/main/docs/LOCAL_SYNC.md)
(bản sao chỉ-đọc ở `.standards/docs/LOCAL_SYNC.md`). Nền kỹ thuật: giao thức Lotus v2 của
[Lotus Share](https://github.com/tsumind-org/lotus-share) (khám phá multicast, TLS hai chiều, ghim vân tay chứng thư).

## Trạng thái

| Phần | Trạng thái |
| --- | --- |
| `addr` - chỉ nhận địa chỉ mạng nội bộ (luật L1) | ✅ 0.1.0 |
| `pairing` - URI mã QR `tsulink:1?...`, mã một lần hạn 120 giây | ✅ 0.1.0 |
| `sas` - mã 6 chữ số so trên hai máy, vector đối chiếu chéo | ✅ 0.1.0 |
| `identity`, `tls`, `transport`, `discovery` - danh tính P-256, mTLS 1.3 ghim vân tay, khám phá multicast (theo lõi Lotus v2, ADR-0001) | ✅ 0.2.0 |
| `session`, `devices`, `frame` - phiên ghép đôi QR/so mã số (cam kết nonce), khoá 10 phút, kho thiết bị (ADR-0003) | ✅ 0.4.0 |
| `sync` - khung đồng bộ: bắt tay `schema_version`, bảng LWW theo HLC + bia mộ, Automerge, tệp khối 1 MiB BLAKE3 nối lại (ADR-0004) | ✅ 0.5.0 |
| `tsubak` - sao lưu `.tsubak`: zip mở, mã hoá tuỳ chọn `TS 01` (Argon2id + secretstream), vector chéo (ADR-0002) | ✅ 0.3.0 |
| `node` + `store` - mặt tiền cho ràng buộc: kho bền vững trên đĩa, runtime riêng, huỷ được, mã lỗi ổn định (ADR-0005) | ✅ 0.6.0 |
| C ABI `crates/tsulink-capi` (`include/tsulink.h`) + .NET `bindings/dotnet/TsuMind.Link` | ✅ 0.6.0 |
| Flutter `bindings/dart` (flutter_rust_bridge 2.13.0, gói Dart `tsulink`) | ✅ 0.6.0 |
| Tauri: dùng thẳng crate `tsulink` (`node`) | ✅ 0.6.0 |
| `.tsubak` qua ràng buộc: Dart `tsubakWrite`/`tsubakRead`/`tsubakExtract`/`tsubakInspect` (`TsubakException` có kiểu), C ABI `tsulink_tsubak_*` (phiếu TB1) | ✅ 0.7.0 |
| Kho mã hoá trên đĩa (XChaCha20-Poly1305, ADR-0007), quyền theo thiết bị kiểm ở bên nhận (ADR-0008), panic không làm sập app, cổng nghe chịu kết nối treo | ✅ 0.12.0 |
| Trao đổi khoá lai hậu lượng tử `X25519MLKEM768` (ADR-0009); thay khoá thiết bị không ghép đôi lại, giữ tên/quyền/con trỏ (ADR-0010, `LOCAL_SYNC.md` v1.2.0); `tsubak` nguồn/đích do app cấp (`Input`/`Sink`) | ✅ 0.13.0 |
| Gói TS `@tsumind/link` (WebRTC host-only) | ⬜ thử nghiệm riêng |

Lộ trình: [`logs/handover/20261125-TL1_khoi-tao-tsulink.md`](logs/handover/20261125-TL1_khoi-tao-tsulink.md).

## Phát triển

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
python3 conformance/check_sas_vector.py   # vector mã 6 chữ số tính độc lập

# Ràng buộc
./scripts/gen-dart-bridge.sh                                   # sinh lại cầu Dart (flutter_rust_bridge 2.13.0)
cargo build -p tsulink_dart && (cd bindings/dart && flutter test)
cargo build --release -p tsulink-capi && (cd bindings/dotnet/TsuMind.Link.Smoke && \
  TSULINK_NATIVE_DIR=$PWD/../../../target/release dotnet run -c Release)
```

## Dùng trong app

- **Flutter**: `tsulink: {git: {url: https://github.com/tsumind-org/tsulink, path: bindings/dart, ref: v0.7.0}}`;
  `await RustLib.init()`, rồi `LinkNode.open(...)`; sao lưu `.tsubak`: `tsubakWrite(...)`/`tsubakInspect`/`tsubakRead`/
  `tsubakExtract` (Argon2id chạy luồng nền; tệp lớn đưa bằng `TsubakSource(srcPath: ...)`). Chưa chạy trên Flutter web
  (plugin FFI) - app web cần đường thay thế. Cần Rust trên máy dựng (cargokit dựng lõi theo đích).
  Android: khám phá cần app giữ `MulticastLock` khi màn đồng bộ mở. App mẫu đầy đủ: `bindings/dart/example`
  (app thử thật, bảng kiểm `docs/THU_THAT.md`).
- **.NET**: tham chiếu `bindings/dotnet/TsuMind.Link`, đặt `tsulink.dll`/`libtsulink.so` (dựng từ `tsulink-capi`) cạnh
  tệp chạy; `TsulinkNode.Open(...)`.
- **C**: `crates/tsulink-capi/include/tsulink.h`.

Danh tính (`generate_identity`) giữ khoá riêng trong kho bí mật của hệ điều hành; `data_dir` chỉ chứa dữ liệu đồng bộ.
Thay khoá (`rotateIdentity` / `DeviceIdentity.Rotate` / `tsulink_identity_rotate`): lưu danh tính mới vào kho bí mật TRƯỚC, rồi
mở lại nút bằng nó; máy đã ghép đôi tự chuyển sang vân tay mới ở lần nối kế. Hiện `keyRotations()` cho người dùng mỗi lần một
thiết bị đổi khoá.

## Bảo mật

Báo lỗ hổng: [`SECURITY.md`](SECURITY.md) - không mở issue công khai.

## English summary

`tsulink` lets two TsuMIND apps sync user data **directly between devices on the same local network** (QR / 6-digit
comparison / Bluetooth pairing, mutual TLS 1.3 with pinned certificate fingerprints) - never over the internet, no relay,
no third-party cloud account. Spec: tsumind-standards `docs/LOCAL_SYNC.md`. Built on the Lotus v2 protocol of Lotus Share.
Version 0.5.0 added the sync framework (`schema_version` handshake, HLC last-writer-wins tables with tombstones,
Automerge, resumable BLAKE3-chunked files); 0.6.0 adds bindings: a C ABI (`include/tsulink.h`) with a .NET wrapper and
a Flutter plugin (flutter_rust_bridge), both over one safe `node` facade with durable on-disk stores; 0.7.0 exposes `.tsubak` backup files to Dart and the C
ABI with typed errors; 0.9.0 streams `.tsubak` files with progress and cancellation; 0.10.0 lets apps plug in their own
encrypted record store; 0.11.0 splits the network-free `tsubak` crate; 0.12.0 adds an encrypted on-disk
store, per-device access (read-only or limited) checked by the receiver, and survives panics and stalled connections; 0.13.0
adds hybrid post-quantum key exchange (`X25519MLKEM768`), device key rotation without re-pairing, batched sync writes and
app-supplied `.tsubak` sources and sinks. Apache-2.0.

- **Build and test**: `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test` (Rust 1.97,
  pinned in `rust-toolchain.toml`); the bindings are built and tested as shown in *Phát triển* above.
- **Releases**: semantic versioning, git tags `vX.Y.Z`, notes in [`CHANGELOG.md`](CHANGELOG.md) and
  [GitHub Releases](https://github.com/tsumind-org/tsulink/releases).
- **Contributing / bug reports**: [`CONTRIBUTING.md`](CONTRIBUTING.md#english) and the
  [issue forms](https://github.com/tsumind-org/tsulink/issues/new/choose); security issues: [`SECURITY.md`](SECURITY.md#english-summary).
- **Design and threat model**: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/THREAT_MODEL.md`](docs/THREAT_MODEL.md).
