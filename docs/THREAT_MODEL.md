# THREAT_MODEL - tsulink

> Mô hình mối đe doạ (STRIDE) cho thư viện `tsulink` theo `LANGUAGE_SELECTION.md` 5.2 điểm 5 và `SECURITY_BASELINE.md`.
> Chuẩn giao thức: `.standards/docs/LOCAL_SYNC.md`. Cập nhật file này TRƯỚC khi đổi mã chạm mạng, định dạng tệp hay quyền.
>
> Phiên bản tài liệu: 4 - 04/12/2026 (Phase N1b: kho mã hoá trên đĩa, ADR-0007; trước đó N1a: bắt tay song song có trần, chặn panic; P7: `.tsubak` theo luồng, ADR-0006). Rà lại khi: thêm vận chuyển mới (BLE,
> WebRTC cho `@tsumind/link`), `.tsubak` v2, đổi bộ mật mã, hay một nền tảng mới tới giai đoạn (`docs/ARCHITECTURE.md`).

## 1. Phạm vi và tài sản

`tsulink` là thư viện; app (Flutter qua `bindings/dart`, .NET qua `crates/tsulink-capi`) gọi vào. Thư viện không có máy
chủ, không gọi internet (luật L1), không giữ khoá riêng của thiết bị lâu dài - app đưa vào dạng DER và giữ trong kho khoá
nền tảng (`LOCAL_SYNC.md` mục 2).

| Tài sản | Mức | Ở đâu |
| --- | --- | --- |
| Dữ liệu người dùng đi qua (bản ghi, tài liệu Automerge, tệp) | D3 | Trên dây (mTLS), trong bộ nhớ khi gộp, trên đĩa trong thư mục dữ liệu app (`store`) |
| Khoá riêng ECDSA P-256 của thiết bị | Bí mật | App cấp vào `node` dạng PKCS#8 DER; lõi chỉ giữ trong bộ nhớ |
| Danh sách vân tay đã ghép đôi (`devices.json`, kho mã hoá: `devices.tlk`) | Toàn vẹn | Thư mục dữ liệu app; sửa được ⇒ ghép đôi giả - kho mã hoá phát hiện (ADR-0007) |
| Khoá kho `StorageKey` (32 byte) | Bí mật | App cấp từ kho khoá hệ điều hành; lõi chỉ giữ khoá con trong bộ nhớ (`Zeroizing`) |
| Mã ghép đôi QR (128 bit, 120 giây, một lần), nonce so mã số | Bí mật ngắn hạn | Bộ nhớ |
| Mật khẩu + khoá suy ra của `.tsubak` mã hoá | Bí mật | Bộ nhớ, xoá bằng `Zeroizing` |
| Tính sẵn sàng của app khi nhận dữ liệu hỏng | Sẵn sàng | Mọi bộ đọc bên dưới |

## 2. Ranh giới tin cậy và mã đọc dữ liệu không tin cậy

| # | Đầu vào không tin cậy | Ai gửi được | Mã đọc | Fuzz (`fuzz/`) |
| --- | --- | --- | --- | --- |
| B1 | Lời rao multicast UDP (`224.0.0.168:53420`, `ff12::1075:5ea0`) | Mọi máy cùng mạng | `discovery::parse` (JSON, ≤ 2048 byte) | `discovery_announce` |
| B2 | Chuỗi quét từ mã QR `tsulink:1?...` | Ai in được mã QR | `pairing::PairingOffer::parse` | `pairing_uri` |
| B3 | Bắt tay TLS 1.3 trên cổng nghe | Mọi máy cùng mạng khi màn đồng bộ mở | rustls (không tự viết) + `tls` ghim vân tay | - (rustls tự fuzz) |
| B4 | Tin ghép đôi (`tsulink-pair/1`): mã, cam kết, nonce | Máy chưa ghép đôi đã qua TLS | `session` (khung JSON ≤ 64 KiB) | `pairing_session` (cả bốn vai: hiện QR, quét QR, được gọi/gọi so mã số + xác nhận) |
| B5 | Phiên đồng bộ: khung độ dài + JSON, lô bản ghi, tin Automerge, bảng khối, khối tệp | Thiết bị ĐÃ ghép đôi (có thể bị chiếm/hỏng) | `frame`, `sync`, `sync::file`, `automerge` | `sync_session` |
| B6 | Tệp `.tsubak` người dùng chọn: zip ngoài, `tsubak.json`, các mục | Bất kỳ ai gửi được tệp cho người dùng | `tsubak::inspect`/`import`/`extract` | `tsubak_open` |
| B7 | Bản mã `TS 01` (`payload.ts01`) + zip trong đọc tuần tự | Như B6 | `tsubak::crypto::decrypt`, `StreamDecryptor`, `read_sequential` | `tsubak_payload`, `tsubak_inner` |
| B8 | Tệp trên đĩa của chính app: kho rõ (`rows.jsonl`, `rows-meta.json`, `devices.json`, `docs/`, `blobs/`, `.tsulink-part`) hoặc kho mã hoá (`vault.json`, `*.tlk`) | Mã độc cùng người dùng hệ điều hành, người cầm máy/ổ, bản sao lưu hệ điều hành, đĩa hỏng | `store`, `vault`, `sync::file::Receiver::open` | `disk_store` (kho rõ: byte tuỳ ý; kho mã hoá: dựng hợp lệ rồi sửa/cắt ở vị trí tuỳ ý) + `proptest` cắt nhật ký ở byte bất kỳ |
| B9 | Lời gọi qua C ABI / Dart (con trỏ, độ dài, chuỗi UTF-8) | App gọi sai | `tsulink-capi` (`unsafe` có `// SAFETY:`), mã sinh frb | `capi_boundary` (chuỗi UTF-8 hỏng, JSON hỏng, NULL, mảng độ dài tuỳ ý) + test .NET/Dart trọn đường |

Ngôn ngữ: lõi Rust `#![forbid(unsafe_code)]`; `unsafe` chỉ ở `tsulink-capi` và `frb_generated.rs` (mã sinh). Không có
C/C++ tự viết; phụ thuộc mật mã: rustls + aws-lc-rs (TLS, nhóm khoá lai `X25519MLKEM768`, ADR-0009), dryoc thuần Rust (`.tsubak`, vector chéo libsodium; AEAD kho mã hoá), BLAKE3 (KDF/MAC có khoá của kho mã hoá).

## 3. STRIDE theo thành phần

### 3.1. Khám phá + vận chuyển (B1, B3)

| Mối | Kịch bản | Biện pháp | Còn lại |
| --- | --- | --- | --- |
| S - giả thiết bị | Máy lạ rao trùng tên/vân tay máy đã ghép đôi | Lời rao chỉ là gợi ý địa chỉ; kết nối luôn qua mTLS 1.3 ghim vân tay hai chiều (L3), sai ⇒ đóng | Lộ tên máy, vân tay, cổng trong mạng (công khai theo thiết kế Lotus v2) |
| T - sửa trên dây | Kẻ đứng giữa trong Wi-Fi | TLS 1.3 + ghim chứng thư, không có đường `http` | - |
| I - lộ | Nghe lén Wi-Fi | Mã hoá TLS; lời rao không chứa dữ liệu người dùng | Siêu dữ liệu: thời điểm, kích thước luồng |
| D - từ chối dịch vụ | Dội lời rao/kết nối | Datagram > 2048 byte bỏ; IP công cộng bỏ (L1, `addr`); cổng chỉ mở khi màn đồng bộ mở, tự đóng sau 10 phút (L4) | Dội trong mạng nội bộ vẫn làm chậm được khi màn mở |
| D - từ chối dịch vụ | Mở kết nối rồi im lặng (trước hoặc sau bắt tay TLS) để chặn thiết bị thật | `inbound`: mở đầu song song, trần 8/địa chỉ và 64 tổng, chạm trần bỏ kết nối chờ lâu nhất; hạn đóng cổng (L4) xét trước kết nối mới | Nhiều máy cùng dội nhanh hơn thời gian bắt tay thật vẫn chen được |
| E - leo quyền | Máy chưa ghép đôi gọi API đồng bộ | ALPN `tsulink/1` chỉ chấp nhận vân tay đã ghim (L2); máy lạ chỉ vào được ALPN ghép đôi | - |

### 3.2. Ghép đôi (B2, B4)

| Mối | Kịch bản | Biện pháp | Còn lại |
| --- | --- | --- | --- |
| S | QR giả trỏ tới máy kẻ gian | QR chứa vân tay `fp` bên hiện mã; bên quét ghim đúng `fp`; app hiện tên máy để người dùng xác nhận | Người dùng quét QR của kẻ gian chủ động đưa ra |
| S | Kẻ đứng giữa so mã số | Cam kết SHA-256 nonce TRƯỚC khi lộ nonce; 6 chữ số so trên CẢ HAI máy (vector `conformance/sas-vector-1.txt`) | Xác suất trùng ngẫu nhiên 1/10⁶ mỗi lần thử |
| T/R | Dùng lại mã ghép đôi | Mã 128 bit một lần, hạn 120 giây, `exp` quá xa bị từ chối | - |
| D/E | Đoán mã / so mã số | 5 lần sai / 10 phút ⇒ khoá 10 phút (`session`) | Máy lạ cố ý gửi 5 mã sai khoá được ghép đôi 10 phút (không lộ dữ liệu) |

### 3.3. Đồng bộ (B5)

Giả định: thiết bị bên kia đã ghép đôi nhưng có thể bị chiếm, cài bản app hỏng hoặc gửi nhầm dữ liệu.

| Mối | Kịch bản | Biện pháp | Còn lại |
| --- | --- | --- | --- |
| T | Gửi bản ghi ghi đè dữ liệu | LWW theo HLC; bia mộ 180 ngày. Quyền theo thiết bị (ADR-0008, 0.12.0): `read_only`/`limited` ⇒ bên NHẬN bỏ bản ghi ngoài quyền, kiểm theo vân tay mTLS của kết nối (không theo `hlc.node` tự khai) | Thiết bị `read_write` (mặc định, cả thiết bị cũ) bị chiếm sửa/xoá được dữ liệu - app hạ quyền hoặc gỡ ghép đôi |
| T | Sửa tài liệu Automerge từ máy không được ghi | Tài liệu ngoài quyền đồng bộ trên bản nháp rồi bỏ (ADR-0008) ⇒ máy kia vẫn nhận thay đổi của máy này, máy này không giữ gì của máy kia, không tạo tài liệu theo mã máy kia khai | Máy chỉ đọc vẫn tốn băng thông/bộ nhớ như máy đọc/ghi |
| E | Nâng quyền | Quyền lưu ở kho thiết bị (kho mã hoá ADR-0007 có xác thực); ghép đôi lại cùng vân tay giữ quyền cũ; chỉ `Node::set_device_access` của app đổi được | Kho rõ: ai ghi được thư mục dữ liệu thì sửa được (như dòng `devices.json` ở 3.5) |
| T | Tệp nhận về bị tráo | Bảng khối BLAKE3 1 MiB, tệp chỉ thay khi đủ khối và khớp; ghi tệp tạm rồi đổi tên | - |
| T | Đường dẫn trong tin tệp thoát thư mục | App chọn đường lưu (`wanted`); bên kia chỉ gửi BLAKE3 | - |
| D | Khung khổng lồ / lồng sâu / vòng lặp | Trần khung: 64 KiB (ghép đôi), 1 MiB (lô bản ghi), 32 MiB (`MAX_BLOB`); ≤ 512 bản ghi/lô; ≤ 64 vòng Automerge/tài liệu; chờ mỗi tin ≤ 60 giây; `serde_json` giới hạn độ sâu 128 | Bộ nhớ đỉnh ~ 32 MiB/khung từ thiết bị đã ghép đôi |
| D | Hoảng (`panic`) khi dữ liệu hỏng | Không `unwrap` trên dữ liệu vào; fuzz `sync_session` chạy trọn `sync::run` cả hai vai với luồng tuỳ ý | `automerge` là phụ thuộc ngoài - fuzz phủ qua `sync_docs` |
| E | Khác lược đồ gây hỏng dữ liệu | Bắt tay `proto` + `app` + `schema_version`; khác ⇒ dừng (L5) | - |

### 3.4. Sao lưu `.tsubak` (B6, B7) - ADR-0002, ADR-0006

| Mối | Kịch bản | Biện pháp | Còn lại |
| --- | --- | --- | --- |
| T | Zip Slip (`../`, đường tuyệt đối, ổ Windows, `\`) | `valid_path` + `enclosed_name`; từ chối tên trùng, tệp lạ ngoài bản kê; `extract` ghi thư mục tạm rồi đổi tên | - |
| T | Sửa nội dung tệp không mã hoá | SHA-256 + kích thước từng mục theo bản kê | Bản không mã hoá không có chữ ký - ai sửa cả bản kê thì app nhận (người dùng chọn không mã hoá) |
| T/I | Sửa/đọc bản mã hoá | XChaCha20-Poly1305 secretstream, AAD gắn `app` + loại + id; Argon2id ≥ 64 MiB/3 lượt; sai ⇒ `WrongPassword`/`ChecksumMismatch`, không trả dữ liệu dở | Mật khẩu yếu: chặn < 10 ký tự sau NFKC |
| D | Bom zip, quá nhiều mục | ≤ 100 000 mục, ≤ 2 GiB sau giải nén đếm trên byte thực (không tin kích thước khai); bản kê ≤ 128 MiB, `payload.ts01` ≤ 2,5 GiB | - |
| D | Tệp lớn làm điện thoại ít RAM hết bộ nhớ | Theo luồng (ADR-0006, 0.9.0): khối 64 KiB, đỉnh ~1 MiB + Argon2id; `extract_with` cho tệp lớn | `read_file`/`import` vẫn trả nội dung trong bộ nhớ (theo ý nghĩa API) - app dùng `extract` cho tệp lớn |
| T | Cắt cụt bản mã khi đọc theo luồng (bản rõ ra trước khi biết hết tệp) | Mỗi khối secretstream tự xác thực; phải đọc tới `TAG_FINAL` + khớp SHA-256/bản kê mới trả `Ok`; `extract` bung vào thư mục tạm, chỉ đổi tên khi đạt | - |
| T | Tệp nguồn bị sửa trong lúc sao lưu (hai lượt) | Lượt ghi tính lại SHA-256/CRC/kích thước/kích thước nén ⇒ `SourceChanged`, xoá tệp tạm | - |
| D | Zip trong độc sau AEAD (người có mật khẩu tự dựng) | Đọc tuần tự với cùng trần + từ chối data descriptor; fuzz `tsubak_inner` | - |
| D | Tham số KDF độc (`ops`/`mem` khổng lồ) | `parse_kdf_params` kiểm trần trước khi suy khoá | - |
| I | Lộ tên/số tệp trong bản mã hoá | Chỉ `tsubak.json` công khai (`format`, `v`, `app`, `kdf`) | Kích thước bản mã lộ cỡ dữ liệu |

### 3.5. Kho trên đĩa + ranh giới FFI (B8, B9)

| Mối | Kịch bản | Biện pháp | Còn lại |
| --- | --- | --- | --- |
| T | Sửa `devices.json` để thêm vân tay | Thư mục dữ liệu riêng của app (sandbox Android/MSIX); ghi nguyên tử. Kho mã hoá (`Node::open_encrypted`, ADR-0007): `devices.tlk` AEAD XChaCha20-Poly1305, AAD có tên tệp ⇒ chèn/sửa/tráo bị phát hiện (`Error::Corrupt`) | Kho rõ (app chưa bật mã hoá): như cũ. Quay lui `devices.tlk` về bản cũ hợp lệ (thiết bị đã gỡ trở lại) - cần bộ đếm đơn điệu ngoài đĩa, ngoài phạm vi |
| I | Dữ liệu D3 lưu rõ trên đĩa | Kho mã hoá (ADR-0007): khoá 32 byte do app lấy từ kho khoá hệ điều hành; khoá con BLAKE3 `derive_key` theo việc; mọi tệp `*.tlk` AEAD; tên tài liệu/tệp khối là BLAKE3 có khoá (không lộ mã tài liệu hay BLAKE3 nội dung). Kho rõ cũ chuyển sang mã hoá khi mở bằng khoá, không mất mát, chịu tắt giữa chừng. Thư viện không ghi nội dung vào nhật ký | App chưa bật mã hoá ⇒ vẫn rõ (giữ tương thích); siêu dữ liệu: số tệp, kích thước, thời điểm sửa |
| T | Sửa/xoá/chèn/đổi chỗ bản ghi trong nhật ký, tráo tài liệu hay tệp khối | `rows.tlk`: AAD mỗi bản ghi nối chuỗi BLAKE3 có khoá với bản ghi trước; `docs/*.tlk`: AAD có tên, bản rõ có mã khớp tên; `blobs/*.tlk`: AAD từng đoạn có BLAKE3 bản rõ + số thứ tự + cờ cuối ⇒ tráo/cắt cụt bị phát hiện | Cắt đuôi nhật ký đúng ranh giới bản ghi, xoá trọn một tệp, quay lui cả thư mục - như dòng trên |
| S | Mở kho mã hoá bằng hàm không khoá (app cũ, lỗi app) rồi ghi đè thành kho rõ | `vault.json` có ⇒ hàm không khoá trả `Error::StorageKeyRequired` (25) trước khi chạm tệp nào; sai khoá/sửa `vault.json` ⇒ `Error::StorageKey` (24) | Mất khoá ở kho khoá hệ điều hành (cài lại app) ⇒ dữ liệu cục bộ không mở được; ghép đôi lại rồi đồng bộ về |
| D | Tệp `.tsulink-part`/nhật ký hỏng | Khối không khớp BLAKE3 bị cắt; dòng nhật ký hỏng ⇒ `Error::Corrupt` | - |
| E | Con trỏ sai qua C ABI | Kiểm null/độ dài/UTF-8 ở biên, mỗi khối `unsafe` có `// SAFETY:`; test header `header_khop_ham_xuat` | App gọi sai hợp đồng ⇒ hành vi không xác định ở phía app |
| D | Hoảng (`panic`) trong thư viện làm sập app | `panic = "unwind"` + `catch_unwind` ở biên C/Dart; `compile_error!` nếu dựng `abort`; CI chạy `panic_guard` trên bản `--release`; tài liệu nạp lại từ đĩa sau phiên bị ngắt | Tràn ngăn xếp, hết bộ nhớ vẫn dừng tiến trình |

## 4. Phòng thủ cho tương lai (crypto-agility)

Mọi định dạng/giao thức mang số phiên bản + tên thuật toán (`LANGUAGE_SELECTION.md` 5.2 điểm 6):

| Định dạng / giao thức | Phiên bản | Tên thuật toán |
| --- | --- | --- |
| URI QR | `tsulink:1?...` | vân tay SHA-256 (64 hex) |
| ALPN | `tsulink/1`, `tsulink-pair/1` | TLS 1.3; nhóm khoá ghim `X25519MLKEM768`, `X25519` (ADR-0009); chữ ký ECDSA P-256 |
| Khung đồng bộ | `hello.proto = 1` + `schema_version` | - |
| Lời rao | `tsulink.v = 1` | - |
| `.tsubak` | `format = "tsubak"`, `v = 1` | `kdf.alg = "argon2id13"`, `kdf.v = 1`; payload `TS 01` (XChaCha20-Poly1305 secretstream) |
| Kho mã hoá trên đĩa (ADR-0007) | `vault.json` `format = "tsulink-vault"`, `v = 1`; đầu tệp `TLKV` + `v = 1` | `aead = "xchacha20poly1305-ietf"` (mã `alg = 1` ở đầu tệp), `kdf = "blake3-derive-key"` |

Hậu lượng tử (ADR-0009): TLS dùng nhà cung cấp `aws-lc-rs`, trao đổi khoá lai `X25519MLKEM768` giữa hai bản ≥ 0.13 (chống
"thu trước, giải mã sau"), lùi về `X25519` với bản cũ. Chữ ký vẫn ECDSA P-256 - xác thực lúc bắt tay, không bị giải mã về sau;
ML-DSA chờ hệ sinh thái X.509/rustls ổn định. Thay khoá thiết bị không ghép đôi lại: ADR-0010 (đề xuất, chờ chuẩn).
`.tsubak` dùng mật khẩu đối xứng (Argon2id + XChaCha20) - không phụ thuộc mật mã khoá công khai.

## 5. Kiểm chứng

- Fuzz (`fuzz/`, nightly + `cargo-fuzz`): `tsubak_open`, `tsubak_inner`, `tsubak_payload`, `sync_session`, `discovery_announce`,
  `pairing_uri`, `pairing_session` (B4), `disk_store` (B8), `capi_boundary` (B9); lối vào riêng ở feature `_fuzzing` của crate
  `tsulink` (không thuộc API). CI chạy mỗi đích 45 giây ở mọi PR (job `Fuzz`), 30 phút mỗi đích hằng tuần (`fuzz-dai.yml`); trước phát hành chạy dài:
  `./fuzz/run.sh 1800`.
- Test tệp hỏng: `tsubak/tests.rs` (Zip Slip, bom, sai mật khẩu, vector chéo), `store` (nhật ký hỏng), `sync/tests.rs`
  (đứt giữa chừng, khối hỏng), `sync/bad_net_tests.rs` (phiên đứt ở ~110 điểm, gói vụn, đầy đĩa, đồng hồ lệch).
- Test theo tính chất (`proptest`, `src/prop_tests.rs`): HLC luôn tăng, LWW giao hoán/kết hợp/lặp lại không đổi, nhiều máy
  hội tụ, kho trên đĩa khớp mô hình khi mở lại và khi nhật ký bị cắt ở byte bất kỳ.
- Miri (job `miri`): test thuần của `sync::hlc`, `sync::table`, `sas`, `pairing`, `frame` và `tsulink-capi` `miri_tests` (chuỗi/mảng
  vào, con trỏ kết quả NULL, cấp/giải phóng, chặn panic, thẻ huỷ khác luồng). Phần gọi mạng hay aws-lc không chạy được dưới Miri.
- Độ phủ dòng ≥ 85% (job `coverage`, `cargo llvm-cov`); chuỗi cung ứng: `cargo deny` (giấy phép, nguồn chỉ crates.io, RustSec)
  cùng `cargo audit`; API công khai so với thẻ phát hành gần nhất bằng `cargo-semver-checks` (job `semver`).
- Kho mã hoá (ADR-0007): `vault` (sai khoá, sửa `vault.json`, chuỗi nhật ký), `store` (sửa/xoá/đổi chỗ/lặp bản ghi, chèn vân tay,
  tráo tệp, tài liệu bị tráo, chuyển kho rõ dừng ở mọi tổ hợp bước), `node` (tệp khối sửa/tráo/cắt cụt, chuyển kho có tệp, đồng bộ
  mã hoá ↔ rõ/mã hoá qua mạng nội bộ, không tệp nào chứa bản rõ), `sync` (nhận dở vào kho mã hoá rồi nối lại), C ABI/.NET/Dart.
- CI: `cargo clippy -D warnings`, `cargo audit` (RUSTSEC), gitleaks, Scorecard; `flutter analyze --fatal-infos`.

## 6. Rủi ro chấp nhận (cảnh báo quy trình không sửa được ở mức repo)

Rà quét RQ1 04/12/2026 (`.standards/scripts/gh-ra-quet.sh --sau`): 0 cảnh báo Dependabot, 0 secret scanning, `cargo audit` 0 (cả
`fuzz/Cargo.lock`), gitleaks toàn lịch sử 0. Còn lại:

| Cảnh báo | Lý do chấp nhận | Hết khi |
| --- | --- | --- |
| Scorecard `Maintained` (cao) | Scorecard cho 0 điểm mọi repo tạo dưới 90 ngày (repo tạo 25/11/2026) dù hoạt động hằng ngày - không có hành động nào ở mức repo sửa được | tự hết sau 23/02/2027; dismiss "won't fix" trỏ mục này |
| Scorecard `CodeReview`, `BranchProtection` (cao) | KHÔNG dismiss (phiếu RQ1 mục 2.4): ruleset 1 người duyệt + 0 bypass do phiên điều phối áp theo ADR-0011 mục 2.4 | điều phối áp ruleset |
| Scorecard `CIIBestPractices` (thấp) | Hồ sơ OpenSSF Best Practices đang làm (Phase HH1, `docs/PLAN.md` Kế hoạch huy hiệu C1) | khi có huy hiệu |
| tsuguard `generic-api-key` (7, thấp) | Dương tính giả đã xác minh: tên trường trong mã Dart sinh tự động + khoá thử CÔNG KHAI của vector chuẩn `.tsubak` - cho qua theo vân tay ở `.tsuguard.toml` (không loại trừ theo đường dẫn) | - |
