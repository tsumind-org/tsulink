# PHIẾU TRAO ĐỔI LIÊN DỰ ÁN - Lọc dữ liệu GỬI theo thiết bị (để ví chung với người khác)

- **Mã phiếu**: XD-0028
- **Từ**: qulythuchi (phiên agent-qulythuchi, NB1c-2a) - **Đến**: tsulink
- **Thời điểm**: 08/12/2026
- **Trạng thái**: MỞ
- **Ưu tiên / hạn**: vừa - chặn NB1c-2b của qulythuchi (ví chung), không chặn phát hành
- **AKB**: không

## 1. Bối cảnh

qulythuchi NB1c-2a (ADR-0027 của qulythuchi) đồng bộ sổ thu chi qua `LinkNode` v0.13.1: mỗi bản ghi sổ là một khoá trong bảng
`r`. `LinkNode` GỬI toàn bộ kho cho mọi thiết bị đã ghép đôi; quyền theo thiết bị (ADR-0008 của tsulink) chỉ giới hạn phía
NHẬN. Hệ quả: ghép đôi với máy của NGƯỜI KHÁC (ví chung vợ/chồng, nhóm) = trao toàn bộ sổ, kể cả các ví riêng. qulythuchi đã
hoãn ví chung (NB1c-2b) và màn ghi rõ "chỉ ghép đôi máy của chính bạn".

## 2. Việc / đề xuất cụ thể

- [ ] Cho phép máy này giới hạn những gì nó GỬI cho từng thiết bị đã ghép đôi (vd. `PairedDevice.share`: danh sách bảng hoặc
      tiền tố khoá; mặc định = tất cả, giữ tương thích). Đây là chính sách của CHÍNH máy gửi về dữ liệu của mình - khác phương án
      "bên gửi tự giới hạn" mà ADR-0008 đã loại cho mối đe doạ máy bị chiếm.
- [ ] Hoặc nhiều kho (nhiều `dataDir`) cùng một danh tính, ghép đôi theo kho - qulythuchi mỗi ví chung một kho.

## 3. Bằng chứng

- qulythuchi `docs/adr/0027-dong-bo-mang-noi-bo.md` mục 1-2; `apps/app/lib/lan/lan_bridge.dart`.
- tsulink `docs/adr/0008-quyen-theo-thiet-bi.md` mục "Quyết định" 1: `read_only` - "máy này vẫn GỬI đủ dữ liệu cho nó".

## 4. Bài học rút ra

- Quyền theo thiết bị cần cả hai chiều: chiều NHẬN chống máy bị chiếm, chiều GỬI chống lộ dữ liệu cho người được chia sẻ một phần.
- App dùng thư viện đồng bộ nên kiểm "ghép đôi = thấy gì" trước khi thiết kế tính năng chia sẻ với người khác.

## 5. Phương án và lý do (bắt buộc với phiếu XD)

| Phương án | Ưu | Nhược | Bên đề xuất |
| --- | --- | --- | --- |
| Lọc phía gửi theo bảng/tiền tố khoá | Một kho, một lần ghép đôi; app chỉ đặt bảng theo ví | Đổi lược đồ `PairedDevice`; nhật ký `seq` phải bỏ qua bản ghi không được gửi | qulythuchi |
| Nhiều kho một danh tính | Cô lập mạnh, không đổi giao thức | App quản nhiều kho, ghép đôi lặp theo ví | qulythuchi |
| Giữ nguyên, app tự mã hoá ví chung bằng khoá riêng | Không đổi tsulink | Máy kia vẫn nhận bản mã ví riêng (lộ siêu dữ liệu, dung lượng) | - |

## 6. Tiêu chí xong

- Máy A ghép đôi máy B với giới hạn ⇒ B không nhận được (cả trên dây) bản ghi ngoài phạm vi; test ở tsulink; ghi phiên bản.

## 7. Kết quả (phiên nhận điền)

- **Đã làm**:
- **Ngày**:
- **Ghi chú cho phiên gửi**:
