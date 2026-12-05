# ADR-0009 - Trao đổi khoá lai hậu lượng tử `X25519MLKEM768`

- **Trạng thái**: Chấp nhận - 05/12/2026
- **Bối cảnh**: phiếu `DP-0007` N2, Phase N2. Tới 0.12.0 TLS 1.3 dùng nhà cung cấp `ring` (trao đổi khoá X25519/P-256/P-384).
  Kẻ nghe lén Wi-Fi ghi lại phiên đồng bộ hôm nay có thể giải mã về sau khi có máy tính lượng tử đủ lớn ("thu trước, giải mã
  sau"). Dữ liệu đi qua TsuLink là D3 (sổ thu chi, nhật ký, tệp riêng) - còn giá trị nhiều năm. `ring` không có ML-KEM.
  Chuẩn `LOCAL_SYNC.md` mục 2 chỉ quy định "TLS 1.3 (rustls)", không quy định nhóm khoá ⇒ đổi nhóm khoá không đổi giao thức.

## Phương án đã xét

| Phương án | Lý do không chọn / chọn |
| --- | --- |
| Giữ `ring`, chờ ring có ML-KEM | Chưa có lộ trình; dữ liệu ghi lại hôm nay vẫn lộ về sau |
| Tự ghép nhóm lai: X25519 của `ring` + crate `ml-kem` (RustCrypto) làm `SupportedKxGroup` riêng | Tự cài bộ kết hợp khoá lai = tự viết mật mã (`DP-0007` N2: MUST NOT; luật L7); `ml-kem` chưa qua kiểm định độc lập |
| `rustls-post-quantum` / nhà cung cấp thử nghiệm thuần Rust (`rustls-rustcrypto`) | `rustls` 0.23 đã có sẵn `X25519MLKEM768` trong nhà cung cấp `aws_lc_rs`; bản thuần Rust tự ghi chưa dùng cho production |
| **`rustls` + nhà cung cấp `aws-lc-rs`, ghim `[X25519MLKEM768, X25519]`** (chọn) | `X25519MLKEM768` là nhóm mặc định của rustls với aws-lc-rs, Chrome/Firefox/Cloudflare đã bật; AWS-LC có chứng nhận FIPS 140-3, bảo trì tích cực; dựng được mọi đích GĐ1 (số đo dưới) |

## Số đo (05/12/2026, rustls 0.23.46, aws-lc-rs 1.19.0 / aws-lc-sys 0.47.0, bản release `lto`, chứng thư ECDSA P-256)

Bắt tay mTLS trong bộ nhớ (không mạng), trung bình 2 000 lần, không nối lại phiên - đo phần mật mã thuần:

| Máy | ring X25519 (0.12) | aws-lc X25519 | aws-lc `X25519MLKEM768` |
| --- | --- | --- | --- |
| Linux x86_64 (WSL2) | 430 µs | 474 µs | 557 µs |
| Windows 11 x64 (cùng máy, chạy thật) | 571 µs | 971 µs | 1 612 µs |

- Bắt tay lai thêm ~1 ms trên Windows - không đáng kể so với một vòng Wi-Fi (2-20 ms) và phiên đồng bộ (hàng giây). Byte bắt
  tay: 1 133 → 3 453 (thêm khoá công khai/bản mã ML-KEM 1 184 + 1 088 byte).
- Android: dựng chéo được cả ba ABI bằng NDK 28 (không cần cmake/NASM cài sẵn); số đo trên máy thật ghi vào `docs/THU_THAT.md`
  ở lần thử thật hai máy (Phase P6).
- Kích thước tệp nhị phân thêm (chỉ aws-lc thay ring, chương trình đo tối giản; thư viện thật thêm tương đương):

| Đích | ring | aws-lc-rs | Thêm |
| --- | --- | --- | --- |
| Android `arm64-v8a` | 1,34 MiB | 2,74 MiB | +1,4 MiB |
| Android `armeabi-v7a` | 0,86 MiB | 1,66 MiB | +0,8 MiB |
| Android `x86_64` | 1,60 MiB | 3,78 MiB | +2,2 MiB |
| Windows x64 (MSVC) | 1,52 MiB | 2,49 MiB | +1,0 MiB |
| Linux x86_64 | 1,65 MiB | 3,68 MiB | +2,0 MiB |

  App Android phát hành theo gói tách ABI (AAB) ⇒ người dùng chỉ tải một dòng (+0,8-1,4 MiB). Chấp nhận được cho mức bảo vệ D3.
- Thời gian dựng sạch thêm ~1-2 phút (aws-lc-sys biên dịch C). Windows dùng `prebuilt-nasm` (rustls tự bật) ⇒ runner không cần NASM.

## Quyết định

1. `rustls` đổi nhà cung cấp `ring` → `aws_lc_rs`; `rcgen` dùng `aws_lc_rs`; `ring` ra khỏi cây phụ thuộc (CI không còn hai bộ
   mật mã). `tokio-rustls` không bật nhà cung cấp riêng (dùng cấu hình tsulink dựng).
2. Nhóm khoá **ghim tường minh** trong `tls::kx_groups()`: `[X25519MLKEM768, X25519]`, cho cả cổng đồng bộ lẫn ghép đôi.
   Không dựa vào mặc định của nhà cung cấp: rustls 0.23.48 đã đưa P-384 lên đầu danh sách mặc định của `ring` - một lần nâng
   phụ thuộc có thể lặng lẽ đổi nhóm khoá. Test `nhom_khoa_ghim_tuong_minh` khoá danh sách.
3. **Tương thích bản cũ, không HRR**: máy khách mới gửi sẵn key share của cả `X25519MLKEM768` lẫn `X25519`; máy chủ cũ (ring)
   chọn `X25519`. Máy khách cũ chỉ gửi X25519 ⇒ máy chủ mới chọn `X25519`. Bỏ P-256/P-384: mọi bản tsulink đều có X25519.
   Test `noi_duoc_voi_ban_cu_chi_co_nhom_co_dien` (hai chiều) và `hai_ban_moi_thuong_luong_nhom_lai_hau_luong_tu` (kiểm nhóm
   **thật sự** thương lượng ở cả hai đầu, cả phiên ghép đôi).
4. Danh tính đã lưu (PKCS#8 do ring sinh) nạp được bằng aws-lc, vân tay không đổi - vector `testdata/danh-tinh-ring-0.12.txt`,
   test `nap_danh_tinh_cu_do_ring_sinh`. Không phải ghép đôi lại.
5. Chữ ký vẫn ECDSA P-256 (xác thực thời điểm bắt tay - không bị "thu trước, giải mã sau"). ML-DSA chưa bật: X.509/rustls/
   nền tảng chưa ổn định; xét lại khi rustls có `ML-DSA` trong nhà cung cấp mặc định và đủ đích GĐ1. MUST NOT tự viết thuật toán.
6. Không đổi ALPN (`tsulink/1`), khung hay URI QR. Bản kê `crypto-agility` (`THREAT_MODEL.md` mục 4) ghi nhóm khoá.

## Hệ quả

- (+) Phiên đồng bộ giữa hai bản ≥ 0.13 chống "thu trước, giải mã sau"; bắt tay vẫn dưới 2 ms.
- (+) Một bộ mật mã TLS duy nhất; AWS-LC được kiểm định FIPS, bảo trì tích cực.
- (-) Mã C (AWS-LC) trong cây phụ thuộc thay cho ring (cũng có C/asm) - không phải mã mới tự viết; cập nhật qua Dependabot +
  `cargo audit` như trước. Gói nặng thêm 0,8-2,2 MiB tuỳ đích; dựng chậm hơn ~1-2 phút.
- (-) Phiên với bản ≤ 0.12 vẫn chỉ X25519 cho tới khi cả hai máy cập nhật (L5 cổng phiên bản sẽ dồn về bản mới).
- Điều kiện xét lại: ring/RustCrypto có ML-KEM được kiểm định và rustls dùng làm mặc định ⇒ cân nhắc quay về nhà cung cấp
  thuần Rust hơn; IETF chốt nhóm thay `X25519MLKEM768` ⇒ thêm vào đầu danh sách, giữ nhóm cũ một chu kỳ phát hành.
