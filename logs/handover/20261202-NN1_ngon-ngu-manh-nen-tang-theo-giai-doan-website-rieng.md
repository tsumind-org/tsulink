# PHIẾU - NN1: ngôn ngữ mạnh, nền tảng theo giai đoạn, website sản phẩm riêng (bộ quy ước v11.0.0 + v11.1.0)

- **Mã phiếu**: 20261202-NN1 - **Từ**: phiên điều phối (tsumind-standards) - **Đến**: phiên repo `tsulink`
- **Trạng thái**: XONG - **Gốc**: chủ dự án yêu cầu 02/12/2026; bộ quy ước phiếu `20261202-NN1`, `20261202-PH1`
- **Ưu tiên**: thường - làm sau việc đang dở; khai báo (mục 2) là PR nhỏ, phần thiếu thành Phase riêng trong `docs/PLAN.md`

## 1. Đồng bộ

`./scripts/sync-standards.sh --ref v11.1.0` (hai lượt), đọc CHANGELOG mục 11.0.0 + 11.1.0 ("Hướng dẫn nâng cấp").
Áp ngay (đã có trong `~/.claude/CLAUDE.md`): `AGENT_PROTOCOL.md` 4.3.1 ngưỡng ngữ cảnh 60/75/85% ⇒ bàn giao rồi dừng; 7.1 phối hợp giữa phiên.

## 2. Việc

### 2.1. Ngôn ngữ mạnh + kiến trúc bảo mật, nền tảng theo giai đoạn (`LANGUAGE_SELECTION.md` v3.0.0 mục 5.2, 5.3)

- `docs/ARCHITECTURE.md` (tạo nếu chưa có) thêm mục **"Nền tảng theo giai đoạn"**: loại sản phẩm, GĐ1/GĐ2/GĐ3 theo bảng 5.3, GĐ hiện tại,
  nền tảng ĐÃ phát hành (giữ nguyên, không gỡ - điểm 4), cổng sang GĐ kế (điểm 2). Đảo thứ tự ⇒ ghi lý do + AKB `decision` (điểm 6).
- `AGENTS.md` mục B.1: 2 dòng mới (theo `templates/AGENTS.downstream.md`): "Nền tảng theo giai đoạn", "Website sản phẩm".
- Đối chiếu 6 quy tắc mục 5.2 (`strict`, mã đọc dữ liệu không tin cậy an toàn bộ nhớ + fuzz, Rust `forbid(unsafe_code)` ở lõi,
  cảnh báo = lỗi trong CI, `docs/THREAT_MODEL.md`, định dạng/giao thức mới mang phiên bản + tên thuật toán). Khoảng trống ⇒ Phase trong
  `docs/PLAN.md`; bật cảnh báo = lỗi ở **PR riêng** sau khi sửa hết cảnh báo. KHÔNG viết lại stack đang chạy (mục 8 điểm 5).
- CI: không gỡ job/`ios/` đã có; không thêm job cho nền tảng chưa tới giai đoạn (điểm 3).

### 2.2. Website

- Thư viện: KHÔNG bắt buộc website riêng (mục 5.1). Ghi `Website sản phẩm: không áp dụng (thư viện)` ở `AGENTS.md` B.1.

## 3. Ranh giới

- Chỉ sửa repo này; giữ khoá ký/updater, định danh app (đổi định danh ⇒ bẫy thư mục dữ liệu `TSUMIND_MIGRATION.md` 0.5.1), tên cũ được bảo vệ.
- Việc chạm repo khác ⇒ phiếu ở repo đó + nhắn phiên giữ nó (`AGENT_PROTOCOL.md` 7.1). Cái hay có tác động toàn hệ ⇒ phiếu cho bộ quy ước.

## 7. Kết quả (phiên repo điền)

- GĐ hiện tại / GĐ1-2-3: thư viện, đi theo app dùng nó - GĐ1 Android + Windows (đang ở GĐ1) → GĐ2 Linux → GĐ3 macOS/iOS;
  cổng chuyển + bảng job CI ở `docs/ARCHITECTURE.md` mục 2. Giữ `ios/`/`macos/`/`linux/` của plugin và job `flutter-app`
  (Linux, "dựng được" rẻ, bắt lỗi cargokit TB2 chung mọi nền tảng - điểm 3 `MAY` giữ). Không đảo thứ tự.
- Website (host, kiểu hero, thứ tự khối): không áp dụng (thư viện) - `AGENTS.md` B.1 + `docs/ARCHITECTURE.md` mục 3.
- Khoảng trống 5.2 → Phase: đã đóng trong Phase SYNC11 - `docs/THREAT_MODEL.md` (STRIDE, bảng phiên bản + tên thuật toán);
  fuzz `fuzz/` 5 đích (`tsubak_open`, `tsubak_payload`, `sync_session`, `discovery_announce`, `pairing_uri`; chạy thử
  30 giây/đích: 0 lỗi) + job CI `Fuzz`; job `cargo audit --deny warnings` (thiếu trước đây, điểm 3). Đã có sẵn: lõi
  `forbid(unsafe_code)`, clippy `-D warnings`, `flutter analyze --fatal-infos`, .NET `Nullable` + `TreatWarningsAsErrors`.
  TS `strict` chưa áp (gói `@tsumind/link` chưa làm). Còn lại → Phase P6: CI dựng thử `flutter build apk` (GĐ1), `.tsubak`
  v2 theo luồng (rủi ro bộ nhớ, THREAT_MODEL 3.4); theo dõi ML-KEM lai khi rustls + nhà cung cấp hỗ trợ.
- PR: xem `logs/STATE.md` (Phase SYNC11, thẻ `v0.8.1`).
