# Nhật ký thay đổi

Theo [Keep a Changelog](https://keepachangelog.com/vi/1.1.0/) và SemVer.

## [Chưa phát hành]

## [0.13.2] - 25/12/2026

### Sửa

- `.tsubak` có mật khẩu và tổng tệp sát trần 2 GiB: xuất được nhưng nhập lại báo quá lớn, vì khi nhập cộng cả bản kê vào trần (phiếu
  LO-0025). Nay trần tổng chỉ tính nội dung tệp ở cả hai chiều; bản sao lưu đã lỡ xuất ở bản cũ cũng nhập được. Khuôn tệp không đổi.

### Khác

- Dựng và kiểm bằng Rust 1.100.1, Flutter 3.50.3 (HD-0241). Mức Rust tối thiểu cho app dùng thư viện vẫn là 1.97.

## [0.13.1] - 07/12/2026

### Bảo mật

- Nâng `serde_json` 1.0.154 → 1.0.157 (RUSTSEC-2026-0650: JSON không tin cậy lồng quá sâu làm tràn ngăn xếp; RUSTSEC-2026-0649:
  `RawValue` từ `Map` bỏ qua kiểm tra JSON).

### Sửa

- Plugin Flutter (`bindings/dart`): cargokit không còn vỡ ở bước cấu hình Gradle khi app đặt `compileSdk = 37` với AGP 9.1.1
  trở lên (`For input string: "37.0"`, phiếu LO-0021). Chuỗi `compileSdkVersion` có phần phụ (`android-37.0`, `android-36.1`,
  `android-36-ext19`) nay chỉ lấy số API chính. App mẫu `bindings/dart/example` dựng với `compileSdk = 37` + AGP 9.1.1 để CI bắt
  lại lỗi này. Thư viện Rust, C ABI, .NET không đổi hành vi.

## [0.13.0] - 06/12/2026

### Bảo mật

- Trao đổi khoá lai hậu lượng tử `X25519MLKEM768` cho TLS 1.3 (ADR-0009): phiên ghi lại hôm nay không giải mã được về sau bằng
  máy tính lượng tử. Hai máy cùng bản mới tự dùng nhóm lai; máy bản cũ vẫn nối được (tự lùi về `X25519`). Nhóm khoá ghim tường
  minh - nâng phụ thuộc không lặng lẽ đổi nhóm. Danh tính thiết bị đã lưu dùng tiếp, không phải ghép đôi lại.
- Thay khoá thiết bị không ghép đôi lại (ADR-0010, `LOCAL_SYNC.md` v1.2.0): `DeviceIdentity::rotate`, `Node::rotate_identity`
  sinh khoá mới kèm chứng thư thay khoá ký bằng khoá cũ; máy đã ghép đôi kiểm chuỗi (tối đa 4 bước) ở lần nối kế rồi chuyển
  nguyên tử sang vân tay mới, giữ tên, quyền, con trỏ đồng bộ. `Node::key_rotations` cho app hiện "thiết bị vừa đổi khoá".
  Chứng thư thay khoá phải tự ký đúng, không quá 10 KiB; vân tay đã thay/đã gỡ không bao giờ làm gốc. Có ở C ABI
  (`tsulink_identity_rotate`, `tsulink_node_rotate_identity`, `tsulink_node_key_rotations`), .NET và Dart. Vector chéo
  `conformance/rotation-vector-1.json` + bộ kiểm Python độc lập `check_rotation_vector.py`, đích fuzz `rotation_ext`.
  `devices.json` thêm danh sách `retired` (180 ngày); khi rỗng tệp giữ khuôn mảng cũ nên hạ cấp không hỏng.

### Thêm

- `tsubak`: nguồn/đích do app cấp, bản rõ không nạp trọn vào RAM và không ra đĩa (phiếu XD-0014, ADR-0006 sửa đổi 1).
  Ghi: trait `Input` (có sẵn cho `Source` và closure) + `write_file_from` - mỗi nguồn mở hai lần, khác nhau ⇒
  `SourceChanged`. Đọc: trait `Sink` (`begin`/`data`/`end`) + `read_file_into` - `begin` sau khi bản kê đã kiểm, mỗi tệp
  kiểm kích thước + SHA-256 trước `end`; dữ liệu chỉ đáng tin khi trả `Ok`.

### Thay đổi

- `tsubak`: zip trong của bản mã hoá phải có bản kê đứng đầu (mọi bản đã phát hành đều ghi vậy); tệp sai băm, ngoài bản kê
  hoặc sai app bị từ chối ngay khi gặp thay vì sau khi đọc hết - cùng mã lỗi.

- Nhà cung cấp mật mã TLS đổi từ `ring` sang `aws-lc-rs` (`ring` ra khỏi cây phụ thuộc). Thư viện gốc nặng thêm 0,8-2,2 MiB
  tuỳ đích (Android `arm64-v8a` +1,4 MiB, Windows x64 +1,0 MiB); dựng từ mã nguồn lâu hơn ~1-2 phút.

### Hiệu năng (phiếu DP-0007 N4, số đo `bench/KET_QUA.md`)

- Bộ đo `crates/tsulink/examples/do_hieu_nang.rs`: bắt tay, ghi/đồng bộ bản ghi, nhập/đồng bộ tệp, heap đỉnh, RAM đỉnh.
- Bản ghi nhận về được ghi theo lô: `RowStore::put_many` (mặc định gọi `put` lần lượt, kho cũ không phải sửa) +
  `Replica::merge_many`; kho trên đĩa (rõ và mã hoá) ghi cả lô rồi `fsync` một lần. Kho do app tự cấp
  (`Node::open_with_store`) nên cài đè `put_many` để có cùng tốc độ.
- Cổng nghe bật `TCP_NODELAY` cho kết nối nhận vào (phía gọi đã bật từ trước): hết khựng khoảng 40 ms mỗi lượt hỏi-đáp
  do Nagle cộng ACK trễ.
- Đường tệp nhanh hơn 2-3 lần khi ổ đĩa không phải nút thắt: lập bảng khối đọc bằng `std::fs`; `Node::file_import` kho rõ
  chép và băm trong một lượt đọc (trước là ba lượt); bên nhận băm BLAKE3 toàn tệp dần theo khối, xong không đọc lại tệp.
  Kho mã hoá nhập còn hai lượt đọc (BLAKE3 nằm trong AAD nên phải băm trước).
- Kho bản ghi trên đĩa tốn ít bộ nhớ hơn khoảng 4 lần (100 000 bản ghi: heap 114 → 27 MiB, RAM thường trú 293 → 83 MiB):
  chỉ mục giữ nội dung dạng JSON gọn thay cho cây `serde_json::Value`, khoá `(bảng, khoá)` một bản dùng chung với nhật ký,
  vân tay HLC mỗi thiết bị một bản. Khuôn tệp trên đĩa không đổi từng byte.
- `serde_json` bật `float_roundtrip`: số thực đọc lại đúng từng bit (trước có thể lệch bit cuối sau khi mở lại kho hoặc qua
  máy kia).

### Sửa lỗi

- Nội dung bản ghi lồng quá 123 tầng mảng/đối tượng nay bị từ chối khi ghi (`Error::InvalidInput`, mã 21) ở
  `Replica::write` và kho trên đĩa. Trước đây ghi được, nhưng mở lại kho báo `Corrupt` và máy kia không đọc được khung
  đồng bộ chứa phiên bản đó (`serde_json` chỉ đọc tối đa 127 tầng cho cả văn bản).

- Đồng bộ nhiều bản ghi trên ổ có `fsync` chậm có thể hỏng giữa chừng (`BrokenPipe` ở phía gọi): máy gọi gộp từng bản
  ghi một (mỗi bản ghi một `fsync`) chậm tới mức máy nghe chờ quá `MSG_TIMEOUT` (60 giây). Tái hiện bằng bộ đo: 20 000
  bản ghi trên WSL (`fsync` khoảng 11 ms). Nay mỗi lô chỉ cần một `fsync`.
- Máy vừa chỉnh đồng hồ lùi lại (trước đó chạy nhanh quá 1 giờ) không còn bị kẹt `ClockSkew` khi máy kia gửi trả chính các
  phiên bản nó đã ghi lúc giờ còn sai: phiên bản không mới hơn bản đang có được bỏ qua trước khi kiểm lệch giờ.
- Mốc HLC cực đại trong kho bị sửa (`ms = u64::MAX`, `c = u32::MAX`) làm `Clock::tick` tràn số: bản debug panic, bản
  phát hành quay về `ms = 0` nên bản sửa mới luôn thua. Nay `Replica::write`/`delete` báo `ClockSkew`; thêm `Clock::try_tick`.

### Kiểm thử

- Test theo tính chất (`proptest`): HLC luôn tăng; gộp LWW giao hoán, kết hợp, lặp lại không đổi; nhiều máy trao đổi từng phần
  bị ngắt vẫn hội tụ; kho trên đĩa (rõ + mã hoá) khớp mô hình khi mở lại bất kỳ lúc nào và khi tệp nhật ký bị cắt ở byte bất kỳ.
- Test mạng xấu: phiên đứt ở ~110 điểm (cả hai chiều), gói tin vụn và chậm, đầy đĩa giữa phiên, đồng hồ lệch - không mất dữ
  liệu cục bộ, không treo, lượt sau đồng bộ đủ.
- Fuzz thêm ba đích: `pairing_session` (tin ghép đôi, B4), `disk_store` (tệp kho trên đĩa, B8), `capi_boundary` (biên C ABI,
  B9); fuzz dài 30 phút mỗi đích hằng tuần (`fuzz-dai.yml`).
- CI thêm: `cargo deny` (giấy phép, nguồn, RustSec), độ phủ dòng ≥ 85% (`cargo llvm-cov`, hiện 90,4%), `cargo-semver-checks`
  so thẻ phát hành gần nhất, Miri cho phần thuần và biên C ABI.

## [0.12.0] - 04/12/2026

### Bảo mật

- Quyền theo thiết bị (ADR-0008): mỗi thiết bị đã ghép đôi là đọc/ghi (mặc định, cả thiết bị ghép trước bản này), chỉ đọc,
  hoặc giới hạn theo bảng và mã tài liệu. Máy NHẬN tự kiểm theo vân tay mTLS của kết nối: bản ghi và thay đổi tài liệu
  Automerge ngoài quyền bị bỏ, máy kia vẫn nhận đủ dữ liệu của máy này. Không đổi giao thức - máy cũ vẫn đồng bộ được. Ghép
  đôi lại không nâng quyền; nâng quyền thì phiên kế tiếp tải lại phần từng bị bỏ. `Node::set_device_access`, C
  `tsulink_node_set_device_access` (JSON), .NET `SetDeviceAccess`/`DeviceAccess`, Dart `setDeviceAccess`/`LinkAccess`;
  danh sách thiết bị có thêm trường `access`. Thay đổi API Rust: `SyncData` thêm trường `access`.
- Máy lạ trong mạng mở kết nối rồi im lặng không còn chặn được thiết bị thật: bắt tay chạy song song, có trần theo địa chỉ
  (8) và tổng (64), cho cả cổng đồng bộ, ghép đôi QR và so mã số. Trước đây mỗi kết nối treo chặn cổng 10-30 giây.
- Thiết bị bị gỡ ngay sau khi bắt tay xong không còn được nhận vào phiên đồng bộ.
- Kho mã hoá trên đĩa (ADR-0007): `Node::open_encrypted` / `open_with_store_encrypted` nhận khoá kho 32 byte (app lấy từ kho
  khoá hệ điều hành). Bản ghi, danh sách thiết bị, tài liệu Automerge, tệp đều mã hoá có xác thực (XChaCha20-Poly1305); sửa,
  tráo, chèn vân tay lạ, xoá hay đổi chỗ bản ghi giữa nhật ký đều bị phát hiện. Thư mục rõ cũ chuyển sang khi mở bằng khoá,
  không mất dữ liệu, tắt giữa chừng thì lần sau làm tiếp. C ABI `tsulink_node_open_encrypted`, `tsulink_storage_key_generate`;
  .NET `TsulinkNode.OpenEncrypted`, `StorageKey.Generate`; Dart `LinkNode.openEncrypted`, `generateStorageKey`.

### Sửa

- Lỗi nội bộ (`panic`) trong bản phát hành không còn làm sập app: C/.NET nhận `-1` hoặc mã 23, Dart nhận ngoại lệ. Trước đây bản
  phát hành dựng với `panic = "abort"` nên lớp chặn không chạy.
- Phiên đồng bộ bị huỷ hoặc hỏng giữa chừng: tài liệu Automerge nạp lại từ đĩa, không dùng tiếp bản dở trong bộ nhớ.
- Kho bản ghi trên đĩa không cấp lại số thứ tự (`seq`) đã dùng sau khi viết gọn/xoá bia mộ bỏ mất dòng mang số lớn nhất -
  trước đây máy kia có thể bỏ sót bản ghi mới. Ghi nhật ký hỏng giữa chừng (đầy đĩa) không còn để bản ghi dở nằm giữa nhật ký.
- Flutter: sự kiện tiến độ (đồng bộ tệp, `.tsubak`) tới Dart đúng thứ tự. Trước đây hai sự kiện gần nhau có thể bị đảo, thanh tiến độ giật lùi.

### Thêm

- `CONTRIBUTING.md` (tiếng Việt + English, chính sách kiểm thử), mẫu Issue báo lỗi/đề xuất, hồ sơ OpenSSF Best Practices
  `docs/certification/`. Phần English của README/SECURITY thêm cách dựng/kiểm thử và thời hạn phản hồi lỗ hổng.

### Đổi

- Tệp: thêm `file_has` + `file_export` ở mọi ràng buộc (dùng cho cả kho rõ); ở kho mã hoá `file_path` luôn trả rỗng.
  `SyncReport` thêm `received` (BLAKE3 tệp đã nhận); .NET `SyncReport` thêm tham số `Received`.
- Mã lỗi mới 24 `StorageKey` (khoá kho sai/`vault.json` bị sửa), 25 `StorageKeyRequired` (kho đã mã hoá mà mở không khoá).
- Mã lỗi mới `Error::Internal` = 23 (`TSULINK_E_INTERNAL`, .NET `Internal`). App Rust `match` đủ nhánh `tsulink::Error` phải thêm nhánh này.
- Fuzz (CI + `fuzz/run.sh`) dựng với debug assertions và kiểm tràn số (`cargo fuzz ... -O -a`).

## [0.11.0] - 04/12/2026

### Thay đổi

- **Tách crate `tsubak`** (`crates/tsubak`, phiếu KN10 từ tsuguard): khuôn `.tsubak` bản 1 thành crate riêng KHÔNG phụ thuộc
  tokio/rustls/automerge, để app khác (Tsu Guard) dùng thẳng thay vì chép mã. `tsulink::tsubak` re-export nguyên đường dẫn;
  C ABI, .NET, Dart không đổi API, mã lỗi giữ nguyên. Không đổi một byte mật mã/zip/kiểm đường dẫn/trần chống zip bom - 36
  vector chéo + tệp mẫu v0.8.1 vẫn đạt.
- **Đổi cho người dùng crate Rust trực tiếp**: hàm `tsubak::*` trả `tsubak::Error` (lỗi riêng, `From<tsubak::Error> for
  tsulink::Error` giữ mã `code()`/`detail()`); `tsubak::Control::cancel` nhận `tsubak::CancelToken` (đồng bộ) - thẻ
  `tsulink::node::CancelToken` chuyển bằng `.into()` và dùng CHUNG cờ huỷ.
- CI job `rust` kiểm `cargo tree -p tsubak` không có phụ thuộc mạng; fuzz `tsubak_*` dùng thẳng crate `tsubak`.

- Bộ quy ước v13.23.1; `network-egress.json` khai `kind: library`; hướng dẫn phát triển `docs/vi/PHAT-TRIEN.md` (target Windows chỉ x64).

## [0.10.0] - 03/12/2026

### Thêm

- `Node::open_with_store(cfg, Arc<dyn RowStore>, cert, key)` (phiếu HD1 từ tsutmylink): app cắm kho bản ghi của mình
  (vd. SQLite mã hoá cho dữ liệu D2+) thay vì `FileRowStore` JSON rõ - không còn `rows.jsonl`/`rows-meta.json`;
  `Node::open` giữ nguyên. `Node::row_store()` trả kho đang dùng.
- `RowStore` cài sẵn cho `Box<T>` và `Arc<T>` (kể cả `dyn RowStore`); tài liệu trait nêu hợp đồng LWW: so
  `Hlc (ms, c, node)` theo thứ tự trường, `node` so chuỗi theo byte, chuỗi do bên tạo mốc chọn.
- App thử thật `bindings/dart/example` ("TsuLink thử thật", Android + Windows) và bảng kiểm `docs/THU_THAT.md` để chạy
  mục 10 `LOCAL_SYNC.md` trên hai máy thật: ghép đôi QR/so mã số, khám phá, đồng bộ bản ghi + tệp, `.tsubak` (Phase P6).
- CI: APK app thử (artifact `tsulink-thu-apk`) và job `flutter-windows` dựng bản Windows (artifact `tsulink-thu-windows`).

### Sửa

- Plugin Flutter khai quyền `android.permission.INTERNET`: bản release của app dùng plugin không tự có quyền này (Flutter
  chỉ thêm vào manifest debug/profile) ⇒ mọi lệnh ghép đôi/đồng bộ hỏng trên Android bản phát hành.
- Ghi chú cho app Android: khám phá multicast cần app giữ `WifiManager.MulticastLock` (quyền
  `CHANGE_WIFI_MULTICAST_STATE`) khi màn đồng bộ mở - mẫu ở `bindings/dart/example/android/.../MainActivity.kt`.

### Đổi

- `Replica::write`/`delete` (và `Node::write`/`delete`) luôn tạo mốc lớn hơn phiên bản đang có của chính bản ghi đó -
  app ghi thẳng vào kho với HLC riêng (mốc lớn hơn đồng hồ của bản sao) không làm lần sửa qua `Node` bị thua.

## [0.9.0] - 02/12/2026

### Thêm

- `.tsubak` theo luồng (ADR-0006, Phase P7): `write_file_with`, `read_file_with`, `extract_with` + `tsubak::Control`
  (tiến độ `Progress { done, total }`, huỷ bằng `node::CancelToken` ⇒ `Error::Cancelled`, không để lại tệp/thư mục dở).
  Bộ nhớ đỉnh không tỉ lệ kích thước tệp: tệp 1 GiB ~1 MiB không mã hoá, ~64 MiB có mã hoá (gần như toàn bộ là Argon2id).
- `Fault::SourceChanged` (mã phụ 10): tệp nguồn bị sửa giữa lượt băm và lượt ghi.
- C ABI: `tsulink_tsubak_write_ex`, `tsulink_tsubak_extract_ex`, `tsulink_tsubak_read` (+ `TsulinkTsubakProgressCb`,
  `TSULINK_TSUBAK_SOURCE_CHANGED`).
- .NET `TsuMind.Link`: `Tsubak.Inspect/ExportAsync/ImportAsync/ExtractAsync`, `TsubakException` (`Code` + `Fault`),
  `IProgress<TsubakProgress>` + `CancellationToken`.
- Dart: `onProgress` + `cancel` (`LinkCancel`) cho `tsubakWrite/Read/Extract`; `TsubakProgress`, `TsubakCancelled`,
  `TsubakSourceChanged`.
- Vector tệp `conformance/tsubak-v1-mau-*.tsubak` (do v0.8.1 ghi) + mô tả `tsubak-v1-mau.json` chạy qua lõi, .NET và Dart;
  đích fuzz `tsubak_inner`.

### Đổi

- Khuôn `.tsubak` GIỮ `v = 1` (đọc/ghi lẫn nhau với 0.3-0.8). Zip do bộ ghi tất định riêng (`tsubak/zipw.rs`, zip64 khi
  > 65 535 mục); `payload.ts01` lưu Stored thay vì Deflated (bản mã không nén được). `inspect_file` chỉ đọc thư mục
  trung tâm + bản kê.

## [0.8.1] - 02/12/2026

### Thêm

- `docs/THREAT_MODEL.md` (STRIDE): khám phá, ghép đôi, khung đồng bộ, `.tsubak`, kho đĩa, biên FFI; bảng phiên bản + tên
  thuật toán của mọi định dạng/giao thức (`LANGUAGE_SELECTION.md` 5.2).
- Fuzz `fuzz/` (cargo-fuzz, workspace riêng): `tsubak_open`, `tsubak_payload` (`TS 01`), `sync_session` (trọn
  `sync::run` hai vai với luồng tuỳ ý), `discovery_announce`, `pairing_uri`; `fuzz/run.sh` chạy dài trước phát hành.
- CI: job `Fuzz` (mỗi đích 45 giây, nightly + cargo-fuzz ghim) và `cargo audit --deny warnings` (cả `fuzz/Cargo.lock`).
- `docs/ARCHITECTURE.md`: lớp thư viện, "Nền tảng theo giai đoạn" (GĐ1 Android + Windows), website: không áp dụng.

### Đổi

- Bộ quy ước v10.10.0 → v11.1.0 (phiếu NN1, PH1).

### Bảo mật

- Nâng `curve25519-dalek` 5.0.0 → 5.1.0 (phụ thuộc gián tiếp qua `dryoc`, mật mã `.tsubak`): vá RUSTSEC-2026-0620 (sai số
  phép nhân vô hướng ở nhánh AVX-512). Chỉ đổi `Cargo.lock`; 102 test + vector libsodium/SAS đạt.

## [0.8.0] - 01/12/2026

### Đổi

- **Phá vỡ (.NET)**: đổi tên thương hiệu TsuDEV → TsuMIND (phiếu TM7). Thư mục, dự án và namespace
  `bindings/dotnet/Tsudev.Link` → `bindings/dotnet/TsuMind.Link` (`using TsuMind.Link;`), `Tsudev.Link.Smoke` →
  `TsuMind.Link.Smoke`. Chưa repo nào tham chiếu tên cũ.
- Plugin Flutter: namespace/group Android `com.tsudev.tsulink` → `com.tsumind.tsulink` (plugin FFI, không có lớp Java/Kotlin,
  không có dữ liệu gắn với namespace - app dùng plugin không phải đổi gì). Podspec: tác giả `TsuMIND`, `https://tsumind.com`.
- Tên hiển thị `Tsu Link` → `TsuLink` (tài liệu, mô tả gói); chứng thư danh tính tạo MỚI mang CN `TsuLink` (ghim theo vân
  tay, CN không được kiểm - danh tính cũ giữ nguyên, không phải ghép đôi lại).
- Gói TS dự kiến `@tsudev/link` → `@tsumind/link`. Bộ quy ước v10.10.0; CI thêm cổng tên `check-naming` chế độ nghiêm.

## [0.7.0] - 01/12/2026

### Thêm

- `.tsubak` qua ràng buộc (phiếu TB1 - sound-db S4, qulythuchi):
  - Dart (`bindings/dart`): `tsubakWrite` (ghi nguyên tử; nguồn `TsubakSource(data:)` hoặc `TsubakSource(srcPath:)` đọc
    thẳng từ tệp, không qua bộ nhớ Dart), `tsubakRead`, `tsubakExtract` (bung ra thư mục mới, nguyên tử), `tsubakInspect`
    (app, có mã hoá, lược đồ - không cần mật khẩu), `tsubakMinPasswordLength`. Lỗi `sealed class TsubakException`:
    `TsubakWrongPassword`, `TsubakPasswordTooShort`, `TsubakNotTsubak`, `TsubakUnsupportedVersion`, `TsubakWrongApp`,
    `TsubakUnsafePath`, `TsubakTooLarge`, `TsubakChecksumMismatch`, `TsubakDuplicatePath`, `TsubakDestinationUnavailable`,
    `TsubakCorrupt`, `TsubakIo`, `TsubakInvalidArgument`, `TsubakOther`. Argon2id chạy ở luồng nền của frb.
  - Test Dart chạy lại `conformance/tsubak-vectors-v1.json` (stream, must_fail, kdf) qua thư viện đã dựng.
  - C ABI: `tsulink_tsubak_inspect`/`_write`/`_extract`, `tsulink_last_error_detail` + bảng `TSULINK_TSUBAK_*`.
  - Lõi: `tsubak::Fault` (mã phụ ổn định, `Error::detail()`), `tsubak::write_file`/`read_file`/`inspect_file`/`extract`,
    `Source`; `Info::schema_version`.

### Đổi

- **Phá vỡ (Rust)**: `Error::Backup(&'static str)` → `Error::Backup(tsubak::Fault)` (mã `code()` vẫn 11); thông điệp lỗi
  `.tsubak` gộp theo loại. Thêm trường `Info::schema_version`.

### Sửa

- `bindings/dart`: gói Rust đổi tên `tsulink-dart` → `tsulink_dart` (trùng `[lib] name`). cargokit dựng tên tệp từ `package.name`
  và lọc im lặng tệp không có ⇒ app Flutter (Linux/iOS/macOS/Android) KHÔNG được đóng gói thư viện, dù `flutter test` xanh
  (phiếu TB2, sound-db phát hiện). CI thêm job dựng app Flutter thật (`scripts/smoke-flutter-app.sh`).
- Lõi `.tsubak`: tệp bị sửa nội dung (deflate/CRC sai) báo `Corrupt` thay vì `Io` (trước đây người dùng tưởng hỏng đĩa);
  thêm test sửa từng byte.
- `tsulink-dart`: alias kết quả `.tsubak` đổi tên `TsubakResult` - flutter_rust_bridge gộp alias `R` theo tên trên toàn
  crate, gán nhầm kiểu lỗi `TsubakError` cho các hàm Link.

### Hạn chế đã biết

- Bản 1 xử lý `.tsubak` trong bộ nhớ của lõi (trần 2 GiB): chưa ghi/đọc theo luồng, chưa có tiến độ/huỷ; plugin FFI chưa
  chạy trên Flutter web.
- Kích thước Android (sound-db đo 01/12/2026): `libtsulink_dart.so` arm64 release (LTO fat, strip) = 4,59 MB, nén deflate
  ≈ 2,25 MB. Với `minSdk` >= 23, AGP lưu `.so` KHÔNG nén ⇒ APK nặng thêm trọn ~4,4 MB/ABI. App sát ngân sách APK: đặt
  `packaging { jniLibs { useLegacyPackaging = true } }` (nén `.so` trong APK, đổi lại giải nén lúc cài) hoặc phát hành AAB.
- Test nạp `.so` dựng tay PHẢI dựng từ đúng bản trong pub cache (cùng commit với mã Dart sinh) - lệch bản ⇒ flutter_rust_bridge
  panic `UnexpectedEof` (thứ tự tham số đổi giữa hai bản).

## [0.6.0] - 26/11/2026

### Thêm

- Ràng buộc (TL1 bước 5 / phase P5, ADR-0005):
  - `node`: mặt tiền một thiết bị/một app - `Node::open` (danh tính do app giữ), bảng (`write`/`delete`/`read`/
    `changes_after`), tài liệu Automerge (`doc_merge`/`doc_save`), kho tệp theo BLAKE3 (`file_import`/`file_path`),
    ghép đôi (`pairing_host` → `qr_uri`/`accept_qr`/`accept_sas`, `join_qr`, `join_sas`, `SasHandle::finish`), đồng bộ
    (`sync_with`, `listen` → `serve_one`), khám phá, `CancelToken`, runtime tokio dùng chung, `local_ips`.
  - `store`: `FileRowStore` (nhật ký nối đuôi `fsync`, cắt dòng dở, viết gọn), `FileDeviceStore`, `write_atomic`.
  - `crates/tsulink-capi`: C ABI 45 hàm + `include/tsulink.h` (test khớp tên hàm và bảng mã lỗi).
  - `bindings/dotnet/Tsudev.Link` (net8.0, LibraryImport, tương thích AOT) + kiểm thử trọn đường.
  - `bindings/dart`: plugin Flutter `tsulink` (flutter_rust_bridge 2.13.0, cargokit) + test trọn đường.
- `Error::code()` mã ổn định; lỗi mới `Cancelled`, `InvalidInput`, `Closed`.
- CI: job `.NET` và `Dart/Flutter` (mã sinh phải khớp, analyze, test); biên dịch header C99/C++.

### Đổi

- **Phá vỡ**: `RowStore::put`/`set_cursor`/`purge_tombstones`, `Replica::write`/`delete`/`purge_tombstones`,
  `DeviceStore::upsert`/`remove`/`touch`/`prune_stale` trả `Result` (kho thật hỏng được thay vì `panic`).
- `PairedDevice`, `SyncReport`, `DiscoveredPeer` có `Serialize`.
- `.standards` v7.1.1 → v7.2.0 (thêm `CONTROL_PLANE.md`); phụ thuộc: base64 0.23, sha2 0.11, getrandom (Dependabot #3).

### Sửa

- `sync::file::Receiver::push` không `flush` tệp tokio: đứt kết nối ngay sau một khối có thể làm mất khối đã đếm là
  nhận (nối lại phải tải lại; test nối lại chập chờn khi máy bận).
- (trong bản) `SyncListener::port`/`PairingHostHandle::port`/`qr_uri` không còn qua khoá mà `serve_one`/`accept_*` giữ
  suốt lúc chờ (hỏi cổng sau khi bắt đầu chờ treo tới hết 10 phút - bắt ở CI .NET).

## [0.5.0] - 26/11/2026

### Thêm

- `sync` (TL1 bước 3 / phase P4, ADR-0004): `handshake` (trao `proto`/`app`/`schema_version`, khác lược đồ ⇒ dừng),
  `pull_rows`/`serve_rows`, `sync_docs` (giao thức đồng bộ Automerge 0.12), `fetch_file`/`serve_files`/`finish_files`,
  `run` (trọn một phiên) + `SyncReport`.
- `sync::hlc`: `Hlc`, `Clock` (từ chối mốc nhanh hơn quá 1 giờ).
- `sync::table`: `Row`, `Cursor`, trait `RowStore` + `InMemoryRowStore`, `Replica` (LWW theo HLC, bia mộ, gộp
  idempotent, con trỏ theo nhật ký bên gửi nên không sót phiên bản đến muộn qua máy thứ ba, xoá bia mộ sau 180 ngày).
- `sync::file`: `Manifest`, `Receiver` - khối 1 MiB BLAKE3, nối lại từ khối thiếu/hỏng đầu tiên, `fsync` + đổi tên
  nguyên tử khi đủ và khớp BLAKE3 toàn tệp.
- `frame`: khung nhị phân/JSON lớn có giới hạn (`write_bytes`, `read_bytes`, `write_json_max`, `read_json_max`,
  trần `MAX_BLOB` 32 MiB).
- Lỗi mới `SchemaMismatch`, `ClockSkew`, `Corrupt`. Phụ thuộc mới: `automerge` 0.12.0 (MIT), `blake3` 1.8.7.

### Đổi

- `.standards` v7.0.0 → v7.1.1.

## [0.4.0] - 26/11/2026

### Thêm

- `session` (TL1 bước 2 / phase P2, ADR-0003): `PairingHost` (`qr_offer`, `accept_qr`, `accept_sas`), `join_qr`,
  `join_sas`, `SasSession::finish`; ALPN riêng `tsulink-pair/1`; so mã số có cam kết nonce (chống thử nonce của kẻ
  đứng giữa); `AttemptLimiter` 5 lần sai/10 phút ⇒ khoá 10 phút.
- `devices`: `DeviceStore`, `InMemoryDeviceStore`, `PinsFromStore` (ghim mTLS đọc thẳng kho), tự gỡ sau 180 ngày.
- `frame`: khung tin 4 byte độ dài + JSON (≤ 64 KiB).
- Lỗi mới `Locked`, `PairingRejected`.

## [0.3.0] - 26/11/2026

### Thêm

- `tsubak` (TL1 bước 4 / phase P3, ADR-0002): `export`, `inspect`, `import`, `write_atomic`. Zip định dạng mở +
  `tsubak.json` (SHA-256 từng tệp); mã hoá tuỳ chọn = `TS 01` của TsuDEV Sync (libsodium secretstream
  XChaCha20-Poly1305, Argon2id 64 MiB/3 lượt, NFKC) - qua 36 ca `conformance/tsubak-vectors-v1.json` và libsodium C.
  Chống zip bom, đường dẫn thoát thư mục, tệp lạ; sai mật khẩu ⇒ lỗi rõ.
- Lỗi mới `Backup`, `WrongPassword`, `WeakPassword`.

## [0.2.0] - 26/11/2026

### Thêm

- `identity::DeviceIdentity`: khoá ECDSA P-256 + chứng thư tự ký, vân tay SHA-256 HOA, nạp lại từ DER (kiểm khoá khớp).
- `tls`: cấu hình rustls chỉ TLS 1.3, ALPN `tsulink/1`, mTLS bắt buộc, ghim vân tay hai chiều (`PeerPins`, `PinSet`),
  tắt nối lại phiên và 0-RTT.
- `transport::connect` / `Listener`: chỉ địa chỉ mạng nội bộ (L1), cổng nghe tự hết hạn sau 10 phút (L4), bỏ qua máy
  chưa ghép đôi (L2), không có đường `http` (L3).
- `discovery`: multicast chung kênh Lotus v2 (IPv4 + IPv6), lời rao thêm trường `tsulink`, lọc nguồn/app/vân tay.
- ADR-0001: dựng lại khám phá + mTLS theo lõi Lotus v2 thay vì phụ thuộc crate `localsend`.

## [0.1.0] - 25/11/2026

### Thêm

- `addr::is_local_network` / `require_local`: chỉ nhận IPv4 RFC 1918 + link-local, IPv6 ULA + link-local (luật L1).
- `pairing::PairingOffer`: URI mã QR `tsulink:1?app=&fp=&a=&t=&exp=`, mã ghép đôi 128 bit ngẫu nhiên, hạn ≤ 120 giây,
  từ chối địa chỉ công cộng, khoá lạ/lặp, vân tay sai khuôn.
- `sas::code`: mã 6 chữ số = (4 byte đầu SHA-256, big-endian) mod 1 000 000, thứ tự theo vân tay; vector
  `conformance/sas-vector-1.txt` tính độc lập bằng Python.
- Vector `.tsubak` (`conformance/tsubak-vectors-v1.json`) chuyển từ tsusync.
