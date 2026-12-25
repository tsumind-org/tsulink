# PLAN.md - kế hoạch tsulink

> Nguồn sự thật cho chu trình Phase (`.standards/docs/AGENT_PROTOCOL.md` mục 4.2). Lộ trình tính năng gốc: phiếu
> `logs/handover/20261125-TL1_khoi-tao-tsulink.md` (P1-P5 xong, xem `logs/STATE.md`).

## Phase TM7 - đổi tên TsuDEV → TsuMIND (phiếu `20261130-TM7`, `20261201-TM7XR`)

- [x] B0 đồng bộ bộ quy ước v10.10.0 (TM7XR mục 1.1)
- [x] B1 kiểm kê: 235 dòng (`NAMING_LEGACY=full`, gồm `logs/`) → 0 ngoài allowlist
- [x] B2 `allowlist-legacy.txt` (mẫu BRE): `logs/`, `CHANGELOG.md`, vector đã phát hành, `NOTICE`, bản sao script trung tâm
- [x] B3 văn bản hiển thị: `Tsu Link` → `TsuLink`, `TsuDEV` → `TsuMIND`, `tsudev-standards` → `tsumind-standards`
- [x] B4 định danh code: .NET `Tsudev.Link` → `TsuMind.Link` (thư mục, csproj, namespace); `@tsudev/link` → `@tsumind/link`
- [x] B5 tài sản thương hiệu: không áp dụng (thư viện, không có logo/giao diện)
- [x] B6 đường dẫn máy cũ: 0 dòng
- [x] B7 CI: bước `NAMING_LEGACY=full NAMING_STRICT=1 check-naming.sh` trong job quy ước
- [x] B8 định danh gói: namespace plugin Android `com.tsudev.tsulink` → `com.tsumind.tsulink` (không có dữ liệu người dùng
      gắn với namespace này - không cần bước chuyển); chứng thư danh tính mới CN `TsuLink` (ghim theo vân tay, không đọc CN)
- [x] B9 tên miền: `tsumind.com` trả 200 ⇒ podspec trỏ `https://tsumind.com`; repo không còn URL `tsudev.com`
- [x] B11 URL GitHub `tsumind-org` (NOTICE lotus-share; còn lại đã làm ở PR #10)
- [x] B13 / TM7XR 1.3: đổi tên job CI bắt buộc `Quy ước tsudev` → `Quy ước` - PR #19, ruleset đổi theo phiếu `TM7XR-CK4`

Kết quả 02/12/2026: PR #18 merge `0393e21` (thẻ `v0.8.0`), #19 đổi tên job, #20 vá RUSTSEC-2026-0620.

Tiêu chí nghiệm thu: `cargo fmt/clippy/test` xanh, vector Python, .NET smoke, Dart bridge sinh lại không lệch; cổng
`check-naming` nghiêm thoát 0; PR `chore(brand): đổi tên TsuDEV → TsuMIND (TM7)` merge.

## Phase TM7b - phần chờ điều kiện

- [x] B10 updater/gói: không áp dụng (thư viện không có updater, chưa phát hành lên NuGet/pub.dev/crates.io) - chốt 02/12/2026
- [x] Đổi tên job bắt buộc (xem TM7) - ruleset `main-bao-ve` đã đổi 02/12/2026
- [x] Email `@tsumind.com` (TM10): không áp dụng - `git grep` 02/12/2026 không có địa chỉ email nào ngoài `.standards`
      (TM10 xong không đổi gì ở repo này; phiếu TM10M vẫn MỞ ở `tsumind`)

## Phase SYNC11 - đồng bộ bộ quy ước v11.x (phiếu NN1, PH1)

- [x] `./scripts/sync-standards.sh` lên v11.x, làm theo "Hướng dẫn nâng cấp" trong CHANGELOG bộ quy ước
- [x] LANGUAGE_SELECTION 5.2: `THREAT_MODEL.md` (lõi đọc dữ liệu không tin cậy: khung mạng, `.tsubak`, đồng bộ) + fuzz
      (`cargo fuzz` cho bộ giải mã `.tsubak`, khung tin nhắn đồng bộ); cảnh báo = lỗi trong CI (đã có `-D warnings`, `--fatal-infos`)
- [x] 5.3 nền tảng theo giai đoạn: rà job CI (Linux desktop đang có - giữ hay hoãn theo giai đoạn của app dùng plugin)
- [x] PRODUCT_POLICY 5.1: thư viện - không bắt buộc website riêng (ghi rõ trong `docs/ARCHITECTURE.md` nếu có)
- [x] Thẻ `v0.8.1` (gồm vá RUSTSEC-2026-0620, `c694da6`) khi có thay đổi phát hành kế

Kết quả 02/12/2026: PR #22 - `.standards` v11.1.0; `docs/THREAT_MODEL.md`, `docs/ARCHITECTURE.md`; `fuzz/` 5 đích (0 lỗi) +
job CI `Fuzz`, `cargo audit`; job `flutter-app` (Linux) giữ; thẻ `v0.8.1`. Phiếu NN1 mục 7 đã điền.

## Phase SYNC11b - đồng bộ bộ quy ước v11.4.0 (ADR-0004, ADR-0005)

- [x] `./scripts/sync-standards.sh --ref v11.3.1` (v11.2.0 ADR-0004 tài khoản máy + Dependabot, v11.3.0 ADR-0005 người duyệt,
      v11.3.1 `kiem-tai-khoan-may.sh` không bị `GH_TOKEN` che; v11.1.1 `check-naming.sh` quét UTF-16)
- [x] `dependabot.yml` thêm `cooldown: default-days: 3` (ADR-0004 `SHOULD`)
- [x] Cổng 3c của v11.4.0 (mã nguồn bị `.gitignore` giấu) chạy thử bằng bản cục bộ: đạt
- [x] Lên v11.4.0 (thẻ được phiên điều phối đẩy 02/12/2026 sau khi báo codeload 404); cổng 3c đạt

## Phase SYNC12 - bộ quy ước v12.1.0: dữ liệu tuyệt đối ở thiết bị (NB1R), thứ tự nền tảng (UT1)

- [x] `./scripts/sync-standards.sh --ref v12.1.0` (gồm `check-network-egress.sh`; cập nhật `scripts/sync-standards.sh`)
- [x] Kiểm kê đường mạng (phiếu NB1R mục Kết quả); khai `network-egress.json`; app thử `allowBackup="false"`
- [x] Không có job macOS/iOS hay đóng gói Linux; `docs/ARCHITECTURE.md` mục 2 theo ADR-0009 (Linux/macOS/iOS chờ chủ dự án)
- [x] Tiêu chí: `check-standards.sh` đạt (5f, 5g), CI xanh

## Phase P6 - thử thật và màn "Đồng bộ thiết bị" (phiếu TL1)

- [x] App thử thật `bindings/dart/example` (Android + Windows) + bảng kiểm `docs/THU_THAT.md`; CI xuất APK + bản
      Windows làm artifact; plugin khai quyền `INTERNET` (thiếu ⇒ bản release Android hỏng mạng) (02/12/2026)
- [ ] Test mục 10 `LOCAL_SYNC.md` trên thiết bị thật Android ↔ Windows (👤 cầm hai máy, chạy theo `docs/THU_THAT.md`)
- [ ] Đo đồng bộ qua Wi-Fi thật hai máy bằng `do_hieu_nang` (chuyển từ N4); QUIC thay TCP chỉ khi hơn rõ rệt, quyết bằng ADR
- [x] `tsumind-ui-flutter` màn "Đồng bộ thiết bị" dùng `bindings/dart` (việc của repo đó) - phiếu
      `20261202-TL3` xong 05/12/2026: `tsumind_ui` v0.15.0 (`TsuLinkSyncScreen`, gói con `tsumind_ui_link` bọc tsulink v0.11.0;
      nâng lên v0.12.0 ở TL4 bên đó)
- [x] Ghi/đọc `.tsubak` theo luồng + tiến độ/huỷ (qulythuchi), .NET bọc `tsubak` - tách thành Phase P7 (xong, v0.9.0)
- [x] CI dựng thử nền tảng GĐ1 cho plugin: `flutter build apk` app tối giản - job `flutter-apk` (02/12/2026)
- [x] CI dựng thử Windows: repo Public ⇒ runner `windows-2025` 0 đồng - job `flutter-windows` dựng app thử (02/12/2026)

## Phase P7 - `.tsubak` theo luồng, tiến độ/huỷ, .NET bọc `tsubak`

Lý do: `THREAT_MODEL.md` 3.4 - bản 1 xử lý trong bộ nhớ, tệp 2 GiB làm điện thoại ít RAM hết bộ nhớ; qulythuchi cần sao lưu
có tiến độ/huỷ (phiếu `20261202-TL2` ở qulythuchi). Việc mật mã + định dạng ⇒ lập phương án bằng Opus (Plan Mode) trước mã.

- [x] Khảo sát: khuôn bản 1 (ADR-0002) đọc/ghi theo luồng được tới đâu mà KHÔNG đổi định dạng (zip + secretstream theo khối);
      chỉ đổi định dạng (bản 2) nếu bắt buộc - khi đó ADR mới, giữ đọc bản 1, vector bản 1 không đổi
- [x] Lõi: API ghi/đọc/giải nén theo luồng (`Read`/`Write`), bộ nhớ đỉnh không tỉ lệ kích thước tệp; báo tiến độ (byte
      đã xử lý / tổng) + huỷ (`CancelToken`); huỷ hoặc lỗi giữa chừng ⇒ không để tệp dở (ghi tạm rồi đổi tên)
- [x] Giữ mọi giới hạn chống bom zip (≤ 100 000 mục, ≤ 2 GiB, không tin kích thước khai) + fuzz đích mới cho bộ đọc theo luồng
- [x] Ràng buộc (ADR-0005): C ABI + `tsulink.h`, Dart (`scripts/gen-dart-bridge.sh`, stream tiến độ), .NET `TsuMind.Link`
      bọc `tsubak` (export/import/inspect/extract + lỗi có kiểu); mã lỗi chỉ THÊM
- [x] Test: khớp từng byte với bản trong bộ nhớ, vector `tsubak-vectors-v1.json` vẫn đạt qua mọi ràng buộc; đo bộ nhớ đỉnh
      với tệp lớn (≥ 1 GiB, sinh lúc test, không commit); huỷ giữa chừng không để rác
- [x] Cập nhật `THREAT_MODEL.md` 3.4, CHANGELOG, thẻ phiên bản; phiếu thông tin cho qulythuchi

Nghiệm thu: `cargo test`, clippy/fmt, `python3 conformance/check_sas_vector.py`, .NET + Dart test xanh; CI xanh; bộ nhớ đỉnh
khi xuất/nhập tệp 1 GiB < 64 MiB ngoài Argon2id.

Kết quả (02/12/2026): khuôn GIỮ `v = 1` - ADR-0006 (ghi hai lượt + bộ ghi zip tất định `zipw`, đọc zip trong tuần tự sau
giải mã từng khối). Đo (`bo_nho_dinh_tep_1gib`, release): ghi/bung 1 GiB đỉnh ~1 MiB không mã hoá, ~64 MiB có mã hoá
(= Argon2id 64 MiB). Fuzz `tsubak_inner` + `tsubak_open` 2 phút mỗi đích: sạch. Dart tiến độ dùng callback `onProgress`
(không `Stream`: frb `StreamSink` làm mất giá trị trả về) - app tự đẩy vào `StreamController` nếu cần.

## Phase SYNC13 - bộ quy ước v13.23.1 (phiếu HD3, KN9R, KN5R, HD9R, DP-0001, DP-0003; HD4R/HH1 mục kế hoạch)

- [x] `./scripts/sync-standards.sh --ref v13.23.1` (cập nhật `scripts/sync-standards.sh`); bỏ `scripts/ci-cho.sh` riêng ⇒
      `.standards/scripts/ci-cho.sh` (phiếu KN1); `network-egress.json` `"kind": "library"`, `"update_hosts": []` (LO2 đã vá ở bộ quy ước)
- [x] KN5R: `docs/vi/PHAT-TRIEN.md`; target Windows chỉ `x64`, không job ARM64, không workflow nền tảng dừng (cổng 5j đạt)
- [x] HD9R + DP-0003: không áp dụng (thư viện, không updater/trình cài/biểu tượng) - ghi `docs/ARCHITECTURE.md` mục 2
- [x] DP-0001: cổng 5k đạt, `tsu-phieu don --kiem` 0 phiếu; phiếu mới cấp mã bằng `tsu-phieu`
- [x] HD3 + KN9R: quy trình gộp theo `AGENT_PROTOCOL.md` 6.3.1 + ADR-0014 ghi `AGENTS.md` B.5; STATE có mục `## Chờ chủ dự án`
- [x] HH1 mục 1 + HD4R: `## Kế hoạch huy hiệu` (dưới); C10/C11 không áp dụng (có phí)
- [x] Tiêu chí: `check-standards.sh` đạt, CI xanh, PR gộp

## Phase RQ1 - rà quét sâu bảo mật (phiếu RQ1)

- [x] `gh-ra-quet.sh --sau` đo "trước"; `cargo audit` (cả `fuzz/Cargo.lock`), `dotnet list package --vulnerable`, `flutter pub outdated`,
      gitleaks toàn lịch sử (binary ghim sha256), `tsuguard scan --history --all`
- [x] Xử lý PR Dependabot/cảnh báo code scanning (sửa nguyên nhân; rủi ro chấp nhận ghi `THREAT_MODEL.md` trước khi dismiss)
- [x] Cấu hình bảo mật repo (secret scanning, push protection, Dependabot alerts/updates, private vulnerability reporting) bật
- [x] Tiêu chí: `gh-ra-quet.sh --cong` thoát 0 (trừ dòng ruleset nếu điều phối chưa áp); điền phiếu mục 7, nhắn điều phối (PR #36 gộp 04/12/2026)

## Phase KN10 - tách crate `tsubak` không mạng (phiếu KN10 từ tsuguard)

- [x] `crates/tsubak`: chuyển `crates/tsulink/src/tsubak/` sang, không phụ thuộc tokio/rustls/automerge; lỗi kiểu riêng
      (`tsubak::Error`), huỷ đồng bộ (`CancelToken` = `Arc<AtomicBool>`); `#![forbid(unsafe_code)]`
- [x] `tsulink` dùng lại crate (`tsulink::tsubak` re-export), `From<tsubak::Error> for tsulink::Error` giữ mã lỗi; C ABI/.NET/Dart không đổi
- [x] Fuzz đích `tsubak_*` trỏ crate mới; 36 vector + test nhập/xuất/zip bom/đường dẫn thoát xanh
- [x] Phiếu trả lời tsuguard (`KN-*` ở tsuguard; thẻ `v0.11.0` gắn khi PR gộp)
- [x] Tiêu chí cục bộ: `cargo test --workspace`, clippy/fmt, `cargo tree -p tsubak` sạch, fuzz 15 giây/đích sạch, mã sinh Dart chỉ đổi chú thích
- [x] CI xanh, PR #37 gộp, thẻ + Release `v0.11.0` (04/12/2026)

## Phase HH1 - hồ sơ OpenSSF Best Practices (C1, phiếu HH1 mục 2)

- [x] Làm cho đạt tiêu chí MUST còn thiếu: `CONTRIBUTING.md` (English + chính sách test), mẫu Issue báo lỗi/đề xuất, English README/SECURITY, fuzz `-a`
- [x] `docs/certification/openssf-best-practices.{json,md}`; `bp-wsl.cjs new` (id 17460) + `fill` chạy thử 100% (04/12/2026)
- [x] Nộp 04/12/2026 (chủ dự án chạy lệnh nộp) ⇒ **passing** 100%; gắn huy hiệu README

## Phase HD7 - tên TsuMIND + bộ quy ước v13.29.0 (phiếu HD-0007)

- [x] Sync v13.29.0; `check-standards.sh` đạt
- [x] Rà tên cũ: chỉ còn phần phải giữ (NOTICE, vector `.tsubak` đã phát hành, lịch sử); cổng `NAMING_LEGACY=full` đạt, CI đã chạy cổng này

## Phase N1a - panic không làm sập app, cổng nghe không bị nghẽn (phiếu DP-0007 N1)

- [x] `panic = "unwind"` ở bản phát hành, `compile_error!` nếu dựng `abort`, CI chạy `panic_guard` trên bản `--release`
- [x] Bắt tay song song có trần cho cổng đồng bộ + ghép đôi QR + so mã số; test 50 kết nối treo
- [x] Tiêu chí: CI xanh, PR gộp - #43 (`82ab3f9`)

## Phase N1b - kho mã hoá trên đĩa (phiếu DP-0007 N1)

- [x] ADR-0007 + `THREAT_MODEL.md` bản 4 trước mã: khoá 32 byte do app lấy từ kho khoá hệ điều hành; `vault.json` + đầu tệp `TLKV` có phiên bản + tên thuật toán
- [x] Mã hoá có xác thực `rows.tlk`, `rows-meta.tlk`, `devices.tlk`, `docs/*.tlk`, `blobs/*.tlk` (XChaCha20-Poly1305, khoá con BLAKE3); sửa tệp hay chèn vân tay bị phát hiện
- [x] Chuyển dữ liệu cũ không mất mát (dừng ở mọi tổ hợp bước vẫn mở lại được); `file_path` ở kho mã hoá trả rỗng, thêm `file_has`/`file_export` - đối chiếu app: chưa app nào dùng `file_path` (tsutmylink `open_with_store`, sound-db chỉ `tsubak`)
- [x] Có ở Rust, C ABI/.NET, Dart; tiêu chí: test sửa từng loại tệp đều bị phát hiện, CI xanh, PR gộp (PR #44)

## Phase N1c - quyền theo thiết bị (phiếu DP-0007 N1)

- [x] Chỉ đọc, đọc/ghi, giới hạn theo bảng; kiểm ở bên NHẬN, gồm cả tài liệu Automerge; thiết bị cũ giữ quyền đọc/ghi - ADR-0008, `THREAT_MODEL.md` 3.3
- [x] Có ở Rust, C ABI/.NET, Dart (04/12/2026: test lõi + `Node` qua mTLS, C ABI, smoke .NET, `flutter test`; fuzz `sync_session` phủ cả ba quyền)
- [x] Phát hành `0.12.0` sau khi N1a-N1c xong: fuzz dài `./fuzz/run.sh 1800` trước, đổi phiên bản ở smoke .NET + test Dart
      (05/12/2026: 6 đích × 1800 giây sạch, ~346 triệu lượt; `cargo test`, smoke .NET, `flutter test` đạt)

## Phase N2 - mật mã cho tương lai (phiếu DP-0007 N2)

- [x] ADR-0009: đánh giá `aws-lc-rs` trên Windows x64 (chạy thật) + Android 3 ABI (dựng chéo NDK 28): dựng được, kích thước,
      thời gian bắt tay - đạt ⇒ đổi nhà cung cấp, `ring` ra khỏi cây phụ thuộc (05/12/2026)
- [x] Bật nhóm lai, ghim `[X25519MLKEM768, X25519]`; test hai bản mới THẬT SỰ thương lượng nhóm lai (cả ghép đôi), nối được với
      bản cũ hai chiều không HRR; danh tính ring đã lưu nạp được (vector `testdata/danh-tinh-ring-0.12.txt`)
- [x] ADR-0010 (đề xuất): thay khoá thiết bị bằng lời thay khoá có chữ ký khoá cũ trong phần mở rộng X.509; mất khoá ⇒ ghép lại
- [x] ML-DSA: theo dõi, chưa bật (ADR-0009 mục 5 ghi điều kiện xét lại)
- [x] Phiếu `HD-0022` tới tsumind-standards: `LOCAL_SYNC.md` mục 2 thêm nhóm khoá lai + "Thay khoá thiết bị" (đã gửi 05/12/2026)

Nghiệm thu: `cargo test`, clippy/fmt, `check_sas_vector.py`, .NET smoke + Dart test xanh; CI xanh (Android APK, Windows).

## Phase N2b - thay khoá thiết bị (ADR-0010) - phiếu HD-0022 đóng 05/12/2026 (bộ quy ước v13.39.0, `LOCAL_SYNC.md` v1.1.0)

> Phiếu `HD-0031` ĐÓNG 05/12/2026: bộ quy ước v13.40.0 (`LOCAL_SYNC.md` v1.2.0) nhận nguyên đề xuất (ADR-0010 "Sửa đổi 1") + siết 6
> điểm (mục 6 phiếu). Gộp được sau khi sync `.standards` v13.40.0 cùng PR. Nhánh `feat/n2b-thay-khoa`.

- [x] Sync `.standards` v13.39.1; khớp ADR-0010 với 4 điểm chuẩn siết thêm (mục 7 phiếu HD-0022) + OID `2.25.104718960851444369875132782593149105057`
      (05/12/2026; phát hiện lỗi thiết kế ⇒ phiếu `HD-0031`, ADR-0010 sửa đổi 1)
- [x] Lõi Rust: `rotation.rs` (DER chặt, dựng chứng thư thay khoá, `verify`), `DeviceIdentity::rotate`, `Node::rotate_identity`,
      `Node::key_rotations`, hai verifier + `Listener::accept` + `connect_rotating`, `DeviceStore::{retired,is_retired,replace}`,
      `devices.json` thêm `retired` (mảng khi rỗng - hạ cấp không hỏng), chuyển nguyên tử dưới khoá `Node` (con trỏ trước, kho sau)
- [x] Vector `conformance/rotation-vector-1.json` + `check_rotation_vector.py` (Python thuần độc lập, CI), fuzz `rotation_ext`
      (60 giây ~1,09 triệu lượt sạch, thêm vào `run.sh` + `fuzz-dai.yml`)
- [x] Ràng buộc C ABI (`tsulink_identity_rotate`, `tsulink_node_rotate_identity`, `tsulink_node_key_rotations` JSON) + `include/tsulink.h`,
      .NET `TsuMind.Link` (`DeviceIdentity.Rotate`, `Node.KeyRotations`), Dart `bindings/dart/rust/src/api` + `scripts/gen-dart-bridge.sh`;
      mã lỗi: không cần mã mới (sai ⇒ `Identity`/`PairingRejected`) (05/12/2026: test C ABI hai máy, smoke .NET, Dart 12 test;
      Dart thêm hằng `LinkErrorCode.identity`)
- [x] Mức 10 chuẩn còn lại: test tắt giữa lúc chuyển ở kho mã hoá (kho rõ đã phủ qua `update` một lần ghi), `CHANGELOG`, README (05/12/2026: `store::tat_giua_luc_chuyen_thay_khoa_ca_hai_kho`)
- [x] Sync `.standards` v13.40.0 + khớp 6 điểm siết của HD-0031: (1) SPKI liên tục giữa bước - đã đạt (chữ ký bước i băm SPKI
      chứng thư bước i+1), thêm test; (2) đầu cuối mang `TsuLinkRotation` ⇒ từ chối - đã đạt; (3) đầu cuối ĐÃ ghim ⇒ không phân tích
      chứng thư thứ hai - đã đạt (kiểm `is_paired` trước), thêm test chứng thư thứ hai hỏng vẫn nối được; (4) **THIẾU**: chứng thư
      thay khoá > 10 KiB ⇒ từ chối trước phân tích (cùng trần 2 chứng thư, phần mở rộng 8 KiB đã có); (5) **THIẾU**: kiểm chữ ký tự
      ký của chứng thư thay khoá (tách TBS + chữ ký trong `parse_cert`, kiểm bằng ECDSA P-256 aws-lc) và vân tay của nó không bao giờ
      được ghim/làm gốc; (6) chuỗi mới = 3 bước cuối + bước mới - đã đạt (`MAX_CHAIN` 4). Cập nhật cả `check_rotation_vector.py`.
      (05/12/2026: đủ 6 điểm + test từng điểm; bước chuỗi chỉ nhận chứng thư đầu cuối trơn)
- [x] Vector theo v1.2.0: giữ tên `rotation-vector-1` (chưa phát hành) - sinh lại sau khi thêm (4)(5), thêm ca sai "tự ký sai" (thêm cả `qua-10kib`,
      `dau-cuoi-mang-phan-mo-rong`; fuzz `rotation_ext` 45 giây ~316 nghìn lượt sạch)
- [x] PR → CI → gộp (PR #50, 17 check xanh, gộp squash 05/12/2026)
- [x] ADR-0010: bỏ "chờ HD-0031", ghi 6 điểm siết v1.2.0

Nghiệm thu: `cargo test`, clippy/fmt, `check_sas_vector.py`, `check_rotation_vector.py`, .NET smoke + Dart test xanh, fuzz
`rotation_ext` 45 giây sạch; CI xanh.

## Phase N3 - kiểm chứng và chuỗi cung ứng (phiếu DP-0007 N3)

- [x] `proptest` cho HLC + LWW: tick đơn điệu, gộp giao hoán/kết hợp/lặp lại không đổi, nhiều máy gộp theo thứ tự ngẫu nhiên luôn hội tụ
- [x] Mạng xấu: phiên đứt ở mọi điểm (luồng cắt sau N byte), kho lỗi khi ghi (đầy đĩa), tắt app khi đang ghi (tệp dở), đồng hồ lệch -
      không trường hợp nào mất dữ liệu cục bộ, lượt sau đồng bộ đủ (05/12/2026: `src/prop_tests.rs`, `sync/bad_net_tests.rs`;
      sửa kèm `Replica::merge` kẹt `ClockSkew` với phiên bản đã có sau khi chỉnh giờ)
- [x] Fuzz B4 (tin ghép đôi), B8 (kho rõ + kho mã hoá trên đĩa), B9 (biên C ABI); fuzz dài theo lịch (workflow hằng tuần)
      (05/12/2026: `pairing_session`, `disk_store`, `capi_boundary`, `fuzz-dai.yml`; sửa kèm tràn số `Clock::tick` từ kho hỏng)
- [x] `cargo deny` (giấy phép, nguồn, trùng, cảnh báo) + job CI (05/12/2026: `deny.toml`, job `deny`, cargo-deny 0.20.2)
- [x] Độ phủ test có ngưỡng (`cargo-llvm-cov`, ghim phiên bản) + job CI (05/12/2026: dòng 90,4% ⇒ ngưỡng 85%, cargo-llvm-cov 0.9.3)
- [x] `cargo-semver-checks` so thẻ phát hành gần nhất + job CI (05/12/2026: `tsulink`, `tsubak` so `v0.12.0` - không phá vỡ;
      `--workspace` bỏ qua crate `publish = false` ⇒ phải `-p`)
- [x] Miri cho phần thuần (HLC, LWW, khung, SAS, ghép đôi) + biên C ABI (`tsulink-capi` `miri_tests`) + job CI (05/12/2026:
      26 + 7 test sạch; `tsubak` bỏ qua - Argon2id dưới Miri quá chậm, đã phủ bằng fuzz)
- [x] C3 (SBOM + chứng thực): chưa áp dụng - chưa phát hành gói nhị phân; điều kiện đã ghi ở "Kế hoạch huy hiệu" (dòng C3)

Nghiệm thu: `cargo test`, clippy/fmt, `check_sas_vector.py`, `cargo deny check`, độ phủ ≥ ngưỡng, semver-checks, Miri, fuzz 45 giây mỗi
đích mới sạch; CI xanh.

## Phase N4 - tốc độ, có số đo (phiếu DP-0007 N4) - XONG 05/12/2026 (PR #52)

- [x] Bộ đo `crates/tsulink/examples/do_hieu_nang.rs` (bắt tay, bản ghi, tệp 1 GiB, heap/RAM đỉnh), mốc lưu ở `bench/`
- [x] Mốc 1: `TCP_NODELAY` ở cổng nghe (bắt tay 266 → 43 ms, tệp tmpfs 26 → 89 MiB/s); ghi lô `RowStore::put_many` +
      `Replica::merge_many` (đồng bộ bản ghi 20 → 3 727/s; sửa lỗi hỏng khi đồng bộ 20 000 bản ghi trên ổ `fsync` chậm)
- [x] Mốc 2: đường tệp - `Manifest::of_file` dùng `std::fs`, nhập tệp một lượt đọc, bên nhận băm dần không đọc lại (tmpfs kho rõ:
      nhập 95 → 266 MiB/s, đồng bộ 44 → 103 MiB/s; `bench/KET_QUA.md` mốc 2)
- [x] Mốc 3: bộ nhớ chỉ mục bản ghi, khuôn đĩa không đổi (100 000 bản ghi: heap 114 → 27 MiB, RAM 293 → 83 MiB; đồng bộ
      không chậm đi ngoài nhiễu; chặn nội dung lồng quá 123 tầng; `bench/KET_QUA.md` mốc 3)
- [x] Phiếu `HD-0038` cho tsutmylink (kho tự cấp nên cài đè `put_many`), đã nhắn
- [ ] ⏸ QUIC thay TCP chỉ khi số đo Wi-Fi thật hơn rõ rệt; quyết bằng ADR - CHUYỂN sang P6 (cần hai máy), không chặn nghiệm thu N4

Nghiệm thu: `cargo test`, clippy/fmt, test mới cho `put_many`/`merge_many`, mốc trước/sau trong `bench/`, CI xanh.

## Phát hành 0.13.0 (N2, N2b, N3, N4, phiếu XD-0014)

- [x] Fuzz dài `./fuzz/run.sh 1800` 10 đích sạch; đổi phiên bản ở 4 crate + .NET + Dart + smoke; CHANGELOG, README
      (06/12/2026: 10 đích × 1800 giây sạch, ~279 triệu lượt; `cargo test`, clippy/fmt, vector SAS đạt; CI PR #57 17/17)
- [x] PR gộp, CI xanh, thẻ + Release `v0.13.0`; điền mục 7 phiếu XD-0014 (thẻ + commit) và nhắn tsuscan
      (06/12/2026: PR #57 `af85e4c`, CI 17/17, Release `v0.13.0`)

## Phát hành 0.13.1 (phiếu LO-0021 - cargokit vỡ với compileSdk 37 + AGP 9.1.1)

- [x] Tái hiện ở app mẫu (`compileSdk = 37`, AGP 9.1.1 ⇒ `For input string: "37.0"`), sửa `cargokit/gradle/plugin.gradle`
      (chỉ lấy số API chính), cấu hình + dựng APK app mẫu đạt; nâng `serde_json` 1.0.157 (RUSTSEC-2026-0649/0650); đổi phiên bản 0.13.1, CHANGELOG
- [x] PR gộp, CI xanh, thẻ + Release `v0.13.1`; điền phiếu LO-0021 (thẻ + commit) và nhắn qulythuchi
      (08/12/2026: PR #61 `5e44d6b`, CI 17/17, Release `v0.13.1`)

## Phase ⏰ Play Console (sau 25/12/2026) - không áp dụng (phiếu DP-0010.tsulink)

- [x] Không phát hành lên Google Play: tsulink là thư viện (crate Rust, C ABI, .NET, plugin Flutter), không có app Android riêng; app
      thử `bindings/dart/example` chỉ là artifact CI cho thử thật, không lên cửa hàng. Không có `docs/store/google-play.md`. Hồ sơ Play
      (An toàn dữ liệu, quyền riêng tư) thuộc từng app dùng thư viện, theo `STORE_SUBMISSION.md` 4.1.1 của repo app đó (06/12/2026)

## Phase N5-N6 (phiếu DP-0007 mục 2 - chi tiết ở phiếu, chép vào đây khi mở từng Phase)

- [ ] N5 tính năng app cần (hỏi `sound-db`, `tsutmylink` trước)
  - Đầu vào đã có: XD-0028 (qulythuchi) cần giới hạn dữ liệu máy này GỬI cho từng thiết bị ghép đôi, để làm ví chung
- [ ] N6 tài liệu tích hợp, điều kiện `1.0.0`

## Kế hoạch huy hiệu

Loại sản phẩm: thư viện ⇒ C1-C3 (`CERTIFICATION.md` mục 2); C4-C9 thuộc app dùng tsulink (thư viện không có app Windows/Android
hay website riêng).

| Mã | Huy hiệu | Trạng thái | Hồ sơ | Hạn | Người làm |
| --- | --- | --- | --- | --- | --- |
| C1 | OpenSSF Best Practices | **passing** ([17460](https://www.bestpractices.dev/projects/17460), 04/12/2026) | `docs/certification/openssf-best-practices.md` | 10/12/2026 | agent (👤 đăng nhập) |
| C2 | OpenSSF Scorecard | đang chạy (`.github/workflows/scorecard.yml` ghim SHA); đích >= 7 | `docs/THREAT_MODEL.md` (cảnh báo chấp nhận) | liên tục | agent |
| C3 | Chữ ký + chứng thực bản phát hành | chưa: Release hiện chỉ có mã nguồn (thẻ git), không tệp nhị phân; phát hành gói nhị phân/NuGet/pub.dev/crates.io ⇒ attestation + SBOM trong CI cùng PR | - | bản phát hành gói đầu tiên | agent |
| C4-C9 | Store, winget, ký mã, WDSI, Play, Search Console | không áp dụng: thư viện (thuộc app dùng tsulink) | - | - | - |
| C10 | Nhãn hiệu | không áp dụng: có phí (nguyên tắc chi phí 0) | - | - | - |
| C11 | Quyền tác giả | không áp dụng: có phí (nguyên tắc chi phí 0) | - | - | - |
