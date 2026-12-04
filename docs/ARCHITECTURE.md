# ARCHITECTURE - tsulink

> Kiến trúc tổng quát của thư viện. Chi tiết từng quyết định ở `docs/adr/`; mối đe doạ ở `docs/THREAT_MODEL.md`;
> chuẩn giao thức `.standards/docs/LOCAL_SYNC.md`.

## 1. Lớp

```text
App (Flutter / .NET / Tauri)            ← giao diện "Đồng bộ thiết bị" ở tsumind-ui-flutter, không ở repo này
  │
  ├─ bindings/dart (flutter_rust_bridge 2.13.0)   bindings/dotnet/TsuMind.Link (P/Invoke)
  │                                     │
  │                       crates/tsulink-capi (C ABI, include/tsulink.h) - nơi DUY NHẤT có `unsafe` tự viết
  │                                     │
  └──────────────► crates/tsulink (lõi Rust thuần, #![forbid(unsafe_code)], không phụ thuộc nền tảng)
                     node (mặt tiền, ADR-0005) → session/pairing/sas (ghép đôi, ADR-0003)
                     → tls/transport/discovery (mTLS 1.3 ghim + multicast Lotus v2, ADR-0001)
                     → sync (bảng LWW/HLC, Automerge, tệp khối BLAKE3, ADR-0004) → store (đĩa)
                     tsulink::tsubak = re-export crate dưới
                                     │
                   crates/tsubak (khuôn .tsubak bản 1, ADR-0002/0006) - crate riêng KHÔNG mạng, không async (phiếu KN10):
                     app khác (Tsu Guard, CLI) dùng thẳng mà không kéo tokio/rustls/automerge; CI kiểm bằng `cargo tree`
```

Lõi không gọi API riêng của hệ điều hành ngoài socket/tệp qua `tokio`/`std`; khoá thiết bị do app giữ trong kho khoá nền
tảng và đưa vào dạng DER. Nhờ vậy cùng một lõi chạy cho mọi nền tảng ở mục 2.

## 2. Nền tảng theo giai đoạn

Chuẩn: `LANGUAGE_SELECTION.md` 5.3 (bộ quy ước v11.1.0). Ghi 02/12/2026 (phiếu NN1).

- **Loại sản phẩm**: thư viện cho sản phẩm đa nền tảng (máy tính + điện thoại). Giai đoạn của `tsulink` đi theo app dùng
  nó (sound-db, qulythuchi, ...): thư viện không đi trước app.
- **GĐ1 (hiện tại)**: Android + Windows - lõi Rust, C ABI cho .NET (Windows), plugin Flutter (Android, Windows).
  Web/PWA qua gói `@tsumind/link` (WebRTC, `LOCAL_SYNC.md` mục 5) chưa làm - mở Phase khi có app web cần.
- **Thứ tự TUYỆT ĐỐI (ADR-0009, bộ quy ước v12.0.0, 03/12/2026 - phiếu UT1)**: Windows → Android. Thư viện không có
  website riêng (mục 3) nên bước "Website" thuộc app dùng `tsulink`. Ngày đạt cổng Windows: chưa (theo app đầu tiên
  phát hành ổn định trên Windows có dùng `tsulink`).
- **Linux, macOS, iOS: tạm dừng phát triển - chờ chủ dự án ấn định** (không tự chọn ngày). Có ngày ⇒ Phase `⏰` trong
  `docs/PLAN.md` + dòng `Lịch nền tảng (ADR-0009): <nền tảng> từ DD/MM/YYYY` ở đây. Lotus Share (ngoại lệ Linux song
  song) chưa dùng `tsulink`.

**Đã có sẵn, giữ nguyên (điểm 4)**: plugin `bindings/dart` đã khai cả `linux`, `ios`, `macos` (khung cargokit) - giữ, không
gỡ, không thêm việc mới cho các nền tảng đó trước giai đoạn. Chưa phát hành lên NuGet/pub.dev/crates.io; app dùng qua thẻ git.

**CI theo giai đoạn (điểm 3)**:

| Job | Nền tảng | Quyết định |
| --- | --- | --- |
| `rust`, `dart`, `dotnet`, `fuzz`, `audit` | Kiểm lõi + ràng buộc trên runner Linux (lõi không phụ thuộc nền tảng) | Giữ |
| `flutter-app` (dựng app tối giản `flutter build linux`) | Linux - tạm dừng | Giữ (ADR-0009: job dựng/kiểm trên runner Linux không phải đóng gói; không `.deb`/`.rpm`/AppImage): runner Ubuntu 0 đồng, là job duy nhất bắt lỗi cargokit chép thư viện vào bundle (phiếu TB2) - lỗi đó chung mọi nền tảng |
| macOS / iOS | Tạm dừng (ADR-0009) | Không có, không thêm (cổng 5g) |
| `flutter-apk` (dựng APK tối giản + APK app thử thật `bindings/dart/example`, kiểm `libtsulink_dart.so` cho arm64-v8a, armeabi-v7a, x86_64) | Android - GĐ1 | Có (Phase P6); APK app thử là artifact `tsulink-thu-apk` (14 ngày) |
| `flutter-windows` (dựng app thử thật `flutter build windows`, kiểm `tsulink_dart.dll`) | Windows - GĐ1 | Có (Phase P6): repo Public ⇒ runner `windows-2025` của GitHub 0 đồng; artifact `tsulink-thu-windows` (14 ngày). Không bắt buộc trong ruleset (job nặng, như `flutter-apk`) |

**Target Windows (ADR-0009 mục 2.2.1, phiếu KN5R)**: chỉ `x64`. Ngoại lệ ARM64: không có. Vòng phát triển: `docs/vi/PHAT-TRIEN.md`.

**Vị trí cài đặt + cập nhật một chạm (`INSTALL_LOCATIONS.md`, `APP_INTEGRITY.md` mục 2.6-2.7, phiếu DP-0003 + HD9R)**: không áp dụng -
thư viện không có trình cài đặt, updater, bản kê phiên bản hay biểu tượng riêng; không có `app-integrity.json` (cổng 5e chỉ đòi khi có
workflow phát hành sản phẩm chạy được). Kho bản ghi đĩa (`store`) ghi vào `NodeConfig::data_dir` do app truyền vào - app tự đặt theo
`%APPDATA%\TsuMIND\<Sp>` (và tương đương mỗi nền tảng); huy hiệu "bản cũ" + "Cập nhật ngay" là việc của app.

**Cổng sang giai đoạn kế (điểm 2)** - thư viện sang GĐ kế khi ĐỦ:

1. Ít nhất một app dùng `tsulink` đã qua cổng giai đoạn của chính app đó (phát hành ổn định trên kênh chính của GĐ hiện tại).
2. Test mục 10 `LOCAL_SYNC.md` đạt trên thiết bị thật của nền tảng mới, ghép với một nền tảng GĐ1.
3. 0 lỗi mức cao đang mở ở repo; `cargo audit` sạch.
4. `docs/THREAT_MODEL.md` đã rà cho nền tảng mới (kho khoá, sandbox, quyền mạng nội bộ/multicast của hệ điều hành đó).

Không đảo thứ tự (không có quyết định đảo; không cần AKB `decision`).

## 3. Website sản phẩm

Không áp dụng (thư viện) - `PRODUCT_POLICY.md` mục 5.1 không bắt buộc website riêng cho thư viện. Người dùng cuối thấy
TsuLink qua màn "Đồng bộ thiết bị" trong từng app; tài liệu cho nhà phát triển là README + `docs/` của repo.
