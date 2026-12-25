# STATE.md - Trạng thái project

> Agent đọc file này ở đầu mỗi phiên và cập nhật ở cuối mỗi phiên.
> Quy trình: `.standards/docs/AGENT_PROTOCOL.md`.

## Hàng đợi task (làm từ trên xuống)

- [ ] DP-0007 nâng cấp toàn diện: N1b → N1c → N2 → N3 → N4 (xong) → N5 → N6 (`docs/PLAN.md`), một ngữ cảnh một Phase
- [ ] TL1 phase P6 (bước 6: test mục 10 LOCAL_SYNC + thử thật Android ↔ Windows); `tsumind-ui-flutter` màn "Đồng bộ thiết bị" dùng `bindings/dart` v0.6.0 (`logs/handover/20261125-TL1_khoi-tao-tsulink.md`) - kế hoạch phase ở mục "Phase" của phiếu

## Đang thực hiện

| Task | Agent | Bắt đầu |
| --- | --- | --- |
| (trống) | | |

> **25/12/2026**: v0.13.2 sửa LO-0025 (`.tsubak` có mật khẩu sát trần 2 GiB không nhập lại được); đối chiếu và đóng 10 phiếu cũ; còn XD-0028 vào N5.
>
> **Bước tiếp (phiên sau)**: Phase N5 (hỏi `sound-db`, `tsutmylink` trước).
> Phase P6 chờ 👤 thử thật hai máy (kèm đo Wi-Fi + quyết QUIC chuyển từ N4).

## Chờ chủ dự án

> ADR-0014 mục 2.5-2.6: chỉ việc nhóm B/C (cần người/thiết bị/đăng nhập).

- 👤 (C) P6 thử thật hai máy Android ↔ Windows theo `docs/THU_THAT.md`: tải artifact `tsulink-thu-apk` + `tsulink-thu-windows` của
  lần chạy CI mới nhất trên `main` (artifact 14 ngày), dán nhật ký hai máy vào phiếu TL1.

## Đã hoàn thành (mới nhất trên cùng)

- 07/12/2026 - Phiếu LO-0021 (qulythuchi): cargokit vỡ khi app đặt `compileSdk = 37` + AGP 9.1.1 (`For input string: "37.0"`).
  Tái hiện ở app mẫu, sửa `bindings/dart/cargokit/gradle/plugin.gradle` (chỉ lấy số API chính); app mẫu ghim `compileSdk = 37` + AGP
  9.1.1 để CI bắt lại. Bản vá 0.13.1 (PR #61 `5e44d6b`, CI 17/17, Release `v0.13.1`) kèm `serde_json` 1.0.157 (RUSTSEC-2026-0649/0650
  do CI cargo audit bắt). Phiếu đóng, đã nhắn qulythuchi.

- 06/12/2026 - Phát hành 0.13.0 (PR #57 gộp `af85e4c`, CI 17/17, thẻ + Release `v0.13.0`): N2, N2b, N3, N4, XD-0014. Fuzz dài
  `./fuzz/run.sh 1800` 10 đích sạch (~279 triệu lượt). Phiếu XD-0014 đóng (mục 7 điền thẻ + commit), đã nhắn tsuscan.

- 06/12/2026 - Phiếu khẩn XD-0021 (ổ C đầy): dọn `target` 11,3 GiB + `fuzz/target` 5,9 GiB + build Flutter 0,9 GB, repo 17 GB → 203 MB;
  profile dev đã giới hạn debug sẵn.

- 06/12/2026 - Phiếu DP-0010.tsulink: sync bộ quy ước v13.47.0 → v13.50.0 (`STORE_SUBMISSION.md` 4.1.1 lịch Play Console sau
  25/12/2026); thư viện không phát hành Play ⇒ Phase `⏰ Play Console` ghi không áp dụng. Cổng kiểm đạt.

- 06/12/2026 - Phiếu HD-0058 (ADR-0024): sync bộ quy ước v13.45.0 → v13.47.0; `AGENTS.md` B.5 quy trình gộp theo ADR-0024 (giữ 4
  rào chắn, `duyet-pr.py` đứng riêng - KN-0028, thoát 3 ⇒ 👤 cài lại hook). Dòng bản quyền đã là TsuMIND (`NOTICE`), không PR treo
  chờ chủ dự án, STATE không có dòng "lệnh gộp bị chặn". Cổng kiểm đạt.

- 06/12/2026 - Phiếu XD-0014 (tsuscan) phần mã (PR #55 gộp `69b5530`, làn B, CI 17/17): `tsubak` trait `Input` +
  `write_file_from`, trait `Sink` công khai + `read_file_into`; `begin` sau khi bản kê đã kiểm, mỗi tệp kiểm kích thước +
  SHA-256 trước `end`; zip trong bắt buộc bản kê đứng đầu. Chỉ THÊM API (semver), khuôn/mã lỗi giữ. ADR-0006 sửa đổi 1,
  4 test mới (36 test tsubak đạt, mẫu v0.8.1 vẫn đọc được).

- 05/12/2026 - Sync bộ quy ước v13.40.0 → v13.45.0 (nhánh `chore/sync-standards-v13.45.0`): ADR-0022 mục 2.5 (XD-0008: agent tự
  duyệt + gộp mọi làn qua `duyet-pr.py`, đóng Dependabot, xử lý cảnh báo bảo mật), ADR-0023 (làn bản quyền - repo không có cổng bản
  quyền, không áp), miễn bó Sigstore; AGENTS.md B.5 viết lại quy trình gộp. Token đổi nhưng repo không dùng token. Cổng kiểm đạt.

- 05/12/2026 - Phase N4 XONG (PR #52 gộp squash, làn B, Approve bằng `duyet-pr.py`; CI 17/17 xanh): mốc 1-3 (bắt tay 266 → 43 ms,
  đồng bộ bản ghi 20 → 3 727/s, tệp tmpfs 2-3 lần, 100 000 bản ghi heap 114 → 27 MiB). Phiếu HD-0038 gửi tsutmylink (đã nhận, gộp
  vào HD-0020 bên đó). QUIC chuyển sang P6. AKB `LES-20261205-2029-c73d` (trần lồng 127 tầng của serde_json).

- 05/12/2026 - Phase N4 mốc 3 (dở, nhánh `perf/n4-do-hieu-nang`): chỉ mục `FileRowStore` gọn (nội dung `RawValue`, khoá `Arc` dùng
  chung, vân tay HLC dùng chung), khuôn đĩa không đổi từng byte; 100 000 bản ghi heap 114 → 27 MiB, RAM 293 → 83 MiB. Sửa kèm:
  nội dung lồng > 123 tầng bị từ chối (trước ghi được rồi mở lại kho báo hỏng); `serde_json` bật `float_roundtrip`. 5 test mới.

- 05/12/2026 - Phase N4 mốc 2 (dở, nhánh `perf/n4-do-hieu-nang`): đường tệp - `Manifest::of_file` dùng `std::fs`, `file_import`
  kho rõ một lượt đọc (tệp tạm tên ngẫu nhiên, dọn tàn dư lúc mở kho), `Receiver` băm dần không đọc lại; tmpfs kho rõ nhập
  95 → 266 MiB/s, đồng bộ 44 → 103 MiB/s; ổ đĩa WSL không đổi (giới hạn ghi). 3 test mới.

- 05/12/2026 - Phase N4 mốc 1 (dở, nhánh `perf/n4-do-hieu-nang`): bộ đo `do_hieu_nang` + `bench/`; `TCP_NODELAY` cổng nghe
  (bắt tay 266 → 43 ms); ghi lô `put_many`/`merge_many` (bản ghi 20 → 3 727/s), sửa lỗi hỏng `BrokenPipe` khi đồng bộ 20 000
  bản ghi trên ổ `fsync` chậm; ghim actor Automerge trong `bad_net_tests` (test chập chờn lệch vài byte).

- 05/12/2026 - Phase N2b XONG (PR #50 gộp, làn B): sync bộ quy ước v13.40.0 (`LOCAL_SYNC.md` v1.2.0, HD-0031 đóng); khớp 6 điểm siết
  (trần 10 KiB chứng thư thay khoá, kiểm tự ký, bước chỉ nhúng chứng thư trơn, đã ghim bỏ qua chứng thư thứ hai hỏng); vector
  `rotation-vector-1` sinh lại + 3 ca sai mới, `check_rotation_vector.py` cập nhật; ràng buộc C ABI/.NET/Dart
  (`tsulink_identity_rotate`, `tsulink_node_rotate_identity`, `tsulink_node_key_rotations`); test tắt giữa lúc chuyển ở cả hai
  kho; ADR-0010, CHANGELOG, README. Fuzz `rotation_ext` 45 giây sạch.

- 05/12/2026 - Phase N2b (dở, nhánh `feat/n2b-thay-khoa`): sync bộ quy ước v13.39.1; lõi Rust thay khoá thiết bị (ADR-0010 sửa đổi 1),
  vector chéo + bộ kiểm Python độc lập, fuzz `rotation_ext`. Phát hiện lỗi thiết kế chuẩn v1.1.0 (chuỗi lồng nhau gấp đôi mỗi lần thay)
  ⇒ phiếu `HD-0031` gửi tsumind-standards (đã nhận). Sửa kèm: `key_rotations` sai thứ tự khi hai lần thay cùng một giây.

- 05/12/2026 - Phase N3 (DP-0007): `proptest` HLC/LWW/kho đĩa (cắt nhật ký ở byte bất kỳ), test mạng xấu (~110 điểm cắt, gói vụn,
  đầy đĩa, đồng hồ lệch), fuzz `pairing_session`/`disk_store`/`capi_boundary` (feature `fuzzing`) + `fuzz-dai.yml` hằng tuần, CI
  `deny`/`coverage` (dòng 90,4%, ngưỡng 85%)/`semver`/`miri`. Sửa 2 lỗi thật: `Replica::merge` kẹt `ClockSkew` với phiên bản đã có
  sau khi chỉnh giờ; `Clock::tick` tràn số từ mốc cực đại trong kho hỏng (thêm `Clock::try_tick`). TL3 bên tsumind-ui-flutter xong
  (`tsumind_ui` v0.15.0).

- 05/12/2026 - Phase N2 (DP-0007): TLS `ring` → `aws-lc-rs`, nhóm khoá ghim `[X25519MLKEM768, X25519]` (ADR-0009, số đo Windows thật +
  Android dựng chéo 3 ABI); test thương lượng lai thật + nối bản cũ hai chiều + nạp danh tính ring cũ. ADR-0010 thay khoá thiết bị (đề
  xuất) + phiếu `HD-0022` ở tsumind-standards (đã nhắn). Bẫy: rustls 0.23.48 đưa P-384 lên đầu mặc định ring ⇒ ghim tường minh.

- 05/12/2026 - Phát hành 0.12.0 (cuối Phase N1c, DP-0007): N1a + N1b + N1c. Fuzz dài `./fuzz/run.sh 1800` 6 đích sạch (~346 triệu
  lượt); phiên bản ở 4 crate + .NET + Dart + smoke; CHANGELOG, README. PR #46 (`808c630`), thẻ + Release `v0.12.0`.

- 04/12/2026 - Phase N1c (DP-0007): quyền theo thiết bị ADR-0008 (`read_write` mặc định/`read_only`/`limited` bảng + mã tài liệu), kiểm ở
  bên NHẬN theo vân tay mTLS, không đổi giao thức; tài liệu ngoài quyền đồng bộ trên bản nháp rồi bỏ; ghép lại giữ quyền; nâng quyền đặt
  lại con trỏ. Rust `Node::set_device_access`, C ABI, .NET `DeviceAccess`, Dart `LinkAccess`; fuzz `sync_session` chọn quyền theo cờ.

- 04/12/2026 - Phase N1b (DP-0007): kho mã hoá trên đĩa ADR-0007 (`vault.rs`; `Node::open_encrypted`, `open_with_store_encrypted`,
  `file_has`, `file_export`, mã lỗi 24/25) ở Rust, C ABI, .NET, Dart; chuyển kho rõ không mất mát; sửa kèm cấp lại `seq` sau viết gọn
  (AKB `ISS-20261204-2045-b298`). PR #44. AKB `DEC-20261204-2045-cb01`, `LES-20261204-2045-c212`.
- 04/12/2026 - Phase HD7 (phiếu HD-0007): bộ quy ước v13.29.0, tên cũ chỉ còn phần phải giữ. Phase N1a (DP-0007): `panic = "unwind"` +
  `panic_guard` trên CI, `inbound.rs` bắt tay song song có trần, tài liệu Automerge nạp lại từ đĩa sau phiên bị ngắt, mã lỗi 23.
  PR #43, làn B, đã rà: `ci.yml` chỉ thêm một bước chạy, `check-standards.sh` + `.standards` trùng thẻ v13.29.0. Phiếu KN-0021 đã gửi bộ quy ước.
- 04/12/2026 - PR #42: sự kiện tiến độ tới Dart đúng thứ tự (`bindings/dart/rust/src/ordered.rs`, AKB `ISS-20261204-1140-46a1`). PR #41 đã gộp.
- 04/12/2026 - Trang chủ + mô tả repo trên GitHub chuyển sang `tsumind.com`/TsuLink (chủ dự án yêu cầu). Phiếu `HD-0006` gửi phiên điều phối:
  quy tắc tên miền/tên gọi TsuMIND cho mọi dự án.
- 04/12/2026 - Sync bộ quy ước v13.24.1 (ci-cho sửa LO-0002; không phiếu con mới cho tsulink). Phase HH1: thêm `CONTRIBUTING.md`
  (VI + English, chính sách test), mẫu Issue báo lỗi/đề xuất, phần English README/SECURITY, fuzz `-O -a` (debug assertions);
  hồ sơ `docs/certification/openssf-best-practices.{json,md}` (64 Met, 3 N/A); bestpractices.dev **17460** đã nộp, đạt **passing**.
  PR #39 làn B: agent rà, Approve bằng `duyet-pr.py`, gộp squash (chủ dự án ủy quyền); lệnh nộp hồ sơ do chủ dự án chạy.
- 04/12/2026 - KN10, 0.11.0 (PR #37, thẻ + Release `v0.11.0`; báo tsuguard KN-0005): crate `crates/tsubak` không mạng; `tsulink::tsubak` re-export, mã lỗi giữ nguyên, thẻ huỷ
  dùng chung cờ; CI kiểm `cargo tree -p tsubak`; phiếu `KN-0005` gửi tsuguard. RQ1 (PR #36; Scorecard #3 Maintained dismiss "won't fix" theo `THREAT_MODEL.md` mục 6): tsuguard lịch sử 7 → 0 (dương
  tính giả cho qua theo vân tay), `THREAT_MODEL.md` mục 6; Dependabot/secret/audit/gitleaks đều 0.

- 04/12/2026 - SYNC13: bộ quy ước v12.1.0 → v13.23.1; bỏ `scripts/ci-cho.sh` riêng; `network-egress.json` `kind: library`; phiếu KN5R
  (`docs/vi/PHAT-TRIEN.md`, chỉ x64, cổng 5j đạt), HD9R + DP-0003 (không áp dụng - thư viện), DP-0001 (cổng 5k đạt, 0 phiếu dọn),
  HD3 + KN9R (quy trình gộp ghi `AGENTS.md` B.5; không có PR mở, không PR ngoài máy), `## Kế hoạch huy hiệu` (HH1 mục 1, HD4R).

- 03/12/2026 - HD1, 0.10.0: `Node::open_with_store(cfg, Arc<dyn RowStore>, ...)` cho app cắm kho mã hoá (tsutmylink D2),
  `RowStore` cho `Box`/`Arc`, `Node::write` vượt mốc phiên bản đang có; test hai `Node` với `InMemoryRowStore` qua mạng nội bộ.
  PR #31 (`8afaf74`), thẻ + Release `v0.10.0`; phiếu trả lời `20261203-HD1R` đặt ở tsutmylink. PR #32 SYNC12 (`bf9352c`).
  Sự cố GitHub Actions 02-03/12: thêm `workflow_dispatch` + `scripts/ci-cho.sh` (AKB ISS-20261203-0124-95b0, phiếu bộ quy ước KN3);
  `pin-project-lite` 0.2.18 bị yank ⇒ 0.2.19 ở CẢ `Cargo.lock` và `fuzz/Cargo.lock` (cargo audit kiểm cả hai).
- 03/12/2026 - SYNC12: bộ quy ước v11.4.0 → v12.1.0 (ADR-0007/0008/0009); phiếu NB1R (`network-egress.json`, `local_network`,
  app thử `allowBackup="false"`, cargokit `scan_exclude`) và UT1 (không job macOS/iOS/đóng gói Linux; ARCHITECTURE theo ADR-0009) XONG.
  `update_hosts: ["github.com"]` tạm vì cổng chưa có lối thư viện - phiếu `20261203-LO2` ở tsumind-standards (bẫy sync cũ bỏ sót script: phiếu LO1 của tsuguard, cùng gặp).

- 02/12/2026 - SYNC11b: `.standards` v11.1.0 → v11.4.0 (ADR-0004/0005, cổng 3c GI1, `check-naming` UTF-16), `dependabot.yml` thêm `cooldown` 3 ngày;
  thẻ v11.4.0 lúc đầu chưa có trên remote (codeload 404) - báo điều phối, đã đẩy. `kiem-tai-khoan-may.sh` chưa phân phối vào `.standards` (v11.4.1 sẽ vá).

- 02/12/2026 - PR #28 merge squash `7262066` (chủ dự án chạy lệnh merge sau khi agent kiểm điều kiện ADR-0002: 15/15 check xanh,
  CLEAN, workflow chỉ thêm job dựng + artifact). Chủ dự án uỷ quyền agent tự chọn phương án cho các việc còn lại.

- 02/12/2026 - P6: app thử thật `bindings/dart/example` (Android + Windows; ghép đôi QR/so mã số, khám phá + `MulticastLock`,
  bản ghi/tệp, đồng bộ hai lượt để lấy tệp, `.tsubak` xuất/nhập, nhật ký chép được) + bảng kiểm `docs/THU_THAT.md` (đối chiếu
  mã lõi). Sửa: plugin thiếu quyền `INTERNET` ⇒ bản release Android hỏng mạng. CI: artifact `tsulink-thu-apk`, job
  `flutter-windows` (runner Windows 0 đồng cho repo Public).

- 02/12/2026 - Dependabot #11 (upload-sarif 4.39.5, SHA `915412ff` khớp thẻ) và #23 (nhóm cargo) đã gộp squash bởi phiên điều phối
  `projects-20` theo yêu cầu chủ dự án; P7 rebase lên `06891aa`.

- 02/12/2026 - P7, 0.9.0: `.tsubak` theo luồng GIỮ khuôn `v = 1` (ADR-0006): ghi hai lượt + bộ ghi zip tất định `tsubak/zipw.rs`
  (zip64 > 65 535 mục), `TS 01` theo khối (`StreamEncryptor/Decryptor`, khớp 36 vector + mọi `must_fail`), đọc zip trong tuần tự;
  `tsubak::Control` (tiến độ + huỷ), `Fault::SourceChanged` = 10. C ABI `tsulink_tsubak_{write_ex,extract_ex,read}`; .NET `Tsubak.*`
  (lỗi có kiểu `TsubakException`); Dart `onProgress` + `LinkCancel`. Vector tệp `conformance/tsubak-v1-mau-*.tsubak` (do v0.8.1 ghi)
  chạy qua lõi/.NET/Dart. Đo 1 GiB: đỉnh ~1 MiB (+ Argon2id 64 MiB khi mã hoá). Fuzz `tsubak_inner` mới. Bẫy: deflate cho
  ra byte khác khi chia đầu vào khác ⇒ hai lượt phải nạp cùng khối 64 KiB.

- 02/12/2026 - TM7b đóng (B10 + email TM10: không áp dụng - repo không có updater, không có địa chỉ email); P6: job CI
  `flutter-apk` dựng APK tối giản, kiểm `libtsulink_dart.so` arm64-v8a/armeabi-v7a/x86_64 (`scripts/smoke-flutter-app.sh apk`), không bắt buộc trong ruleset (job nặng
  ~20 phút, như `flutter-app`). Phiếu TL3 → `tsudev-ui-flutter` (màn "Đồng bộ thiết bị"), đã báo điều phối `projects-20`. PR #24 tự merge theo
  ADR-0002 (`2acbb44`, mọi check xanh; `flutter-apk` 9m38s, cache Gradle + thử lại khi Maven 429 - AKB ISS-20261202-1204-8c52).

- 02/12/2026 - SYNC11, 0.8.1: PR #22 - bộ quy ước v11.1.0 (phiếu NN1, PH1); `docs/THREAT_MODEL.md` (STRIDE), `docs/ARCHITECTURE.md`
  (nền tảng theo giai đoạn: GĐ1 Android + Windows; website không áp dụng); `fuzz/` 5 đích + job CI `Fuzz`, `cargo audit`; thẻ `v0.8.1`
  (gồm vá RUSTSEC-2026-0620). Phiếu NN1 XONG.

- 02/12/2026 - TM7, 0.8.0: PR #18 đổi tên TsuDEV → TsuMIND (merge `0393e21`, thẻ `v0.8.0`; `v0.7.0` = `f245a3b`); #19 job CI
  `Quy ước` (ruleset đổi theo phiếu `TM7XR-CK4`); #20 vá RUSTSEC-2026-0620 (`curve25519-dalek` 5.1.0, `c694da6`). Tự merge theo
  ADR-0002. Phiếu TM7/TM7XR/TMD1 đã điền; phiếu sound-db TL8.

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
