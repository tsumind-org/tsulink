# Kết quả đo (phiếu DP-0007 N4)

Máy đo: WSL2 x86_64, 3 luồng, 8 GiB RAM, ổ ảo ext4 (ghi tuần tự khoảng 132 MB/s, mỗi `fdatasync` khoảng 11 ms). Bản
release (LTO). Mỗi bảng so hai bản **đo liền nhau** (xem `README.md` mục Quy ước).

## Mốc 1 - `TCP_NODELAY` ở cổng nghe + ghi bản ghi theo lô

Tệp `moc-0-truoc-toi-uu.json` (mã 0.12.0 + N1-N3) và `moc-1-nodelay-ghi-lo.json`; 3 000 bản ghi, tệp 1 GiB trên ổ đĩa.

| Chỉ số | Trước | Sau | Ghi chú |
| --- | ---: | ---: | --- |
| Bắt tay, trung vị | 266 ms | 43 ms | Phần còn lại phần lớn là `fsync` khi lưu `last_sync_at` ở hai máy |
| Bắt tay, p90 | 313 ms | 64 ms | |
| Đồng bộ bản ghi | 20 bản ghi/s | 3 727 bản ghi/s | Gấp khoảng 186 lần |
| Nạp lô `put_many` | 44 bản ghi/s | 8 913 bản ghi/s | Trước: kho chưa có `put_many`, đo bằng `put` từng cái |
| `Node::write` từng cái | 65/s | 76/s | Giới hạn bởi `fsync`, không đổi (đúng hợp đồng bền vững) |
| Đồng bộ tệp 1 GiB | 9 MiB/s | 16 MiB/s | Trên ổ ảo WSL nhiễu mạnh (nhập tệp cùng lúc chỉ 8-22 MiB/s) |
| Heap đỉnh đồng bộ tệp | 4,3 MiB | 4,3 MiB | Không đổi |

Tệp 512 MiB trên tmpfs (loại nhiễu ổ đĩa): đồng bộ **26 → 89 MiB/s**; nhập tệp 91 → 93 MiB/s (chưa tối ưu).

Lỗi lộ ra nhờ bộ đo: mã cũ đồng bộ **20 000 bản ghi thì hỏng** (`BrokenPipe` ở máy gọi). Máy gọi gộp mỗi lô 512 bản ghi bằng
512 lần `fsync` (khoảng 5,6 giây mỗi lô). Trong lúc đó máy nghe đã gửi hết vào bộ đệm TCP rồi chờ tin kế quá
`MSG_TIMEOUT` (60 giây).

100 000 bản ghi sau mốc 1 (`moc-1-100k-ban-ghi.json`): đồng bộ 28,8 s (3 470 bản ghi/s); heap đỉnh 116 MiB, RAM đỉnh 292 MiB.
Chỉ mục bản ghi nằm trọn trong bộ nhớ (khoảng 1,2 KB mỗi bản ghi) - ứng viên tối ưu tiếp theo.

## Mốc 2 - đường tệp

Ba thay đổi: `Manifest::of_file` đọc bằng `std::fs` trong `spawn_blocking` (thay `tokio::fs`, vốn chuyển mỗi lần đọc sang luồng
nền); `Node::file_import` kho rõ chép + băm trong **một** lượt đọc (trước: băm, chép, băm lại bản chép = ba lượt đọc); bên nhận
(`Receiver`) băm toàn tệp dần theo khối, `finish` không đọc lại tệp. Kho mã hoá vẫn phải băm trước khi mã hoá (BLAKE3 nằm trong
AAD), nên nhập còn hai lượt đọc.

Mốc 1 (`952e8df`) và mốc 2 đo liền nhau, 3 000 bản ghi. Tệp `moc-2-truoc-*.json` / `moc-2-sau-*.json`.

| Chỉ số | Trước | Sau | Ghi chú |
| --- | ---: | ---: | --- |
| Nhập tệp 512 MiB, tmpfs, kho rõ | 95 MiB/s | 266 MiB/s | Gấp khoảng 2,8 lần |
| Đồng bộ tệp 512 MiB, tmpfs, kho rõ | 44 MiB/s | 103 MiB/s | Gấp khoảng 2,3 lần |
| Nhập tệp 512 MiB, tmpfs, kho mã hoá | 75 MiB/s | 127 MiB/s | Còn hai lượt đọc (băm, mã hoá) |
| Đồng bộ tệp 512 MiB, tmpfs, kho mã hoá | 36 MiB/s | 50 MiB/s | Giới hạn bởi mã hoá AEAD từng đoạn |
| Heap đỉnh lúc nhập (kho rõ) | 2,1 MiB | 1,0 MiB | |
| Nhập / đồng bộ tệp 1 GiB trên ổ đĩa, kho rõ | 18 / 13 MiB/s | 17 / 13 MiB/s | Giới hạn bởi tốc độ ghi ổ ảo WSL: không đổi, không chậm đi |

Máy nhiễu hơn lúc đo mốc 1 (đồng bộ tmpfs của mã mốc 1 lần này 44 MiB/s, lần trước 89 MiB/s), nên chỉ so trong cùng bảng.

Đảm bảo khi bỏ bước đọc lại ở bên nhận: mọi byte vào tệp dở đều đã khớp BLAKE3 của khối (lúc nhận hoặc lúc nối lại) và được
băm vào BLAKE3 toàn tệp theo đúng thứ tự. Vì vậy bảng khối giả (từng khối khớp, BLAKE3 toàn tệp sai) vẫn bị từ chối (test
`bang_khoi_gia_khop_tung_khoi_sai_bam_toan_tep_bi_tu_choi`). Không còn bắt được tệp dở bị sửa ngay trên đĩa trong khoảng giữa lúc
ghi và lúc đổi tên. Muốn làm vậy thì kẻ tấn công phải có quyền ghi vào `data_dir`, mà khi đó họ sửa được cả tệp đích.

## Ứng viên tiếp theo (theo số đo)

| Ứng viên | Số đo dẫn tới | Trạng thái |
| --- | --- | --- |
| `Manifest::of_file` dùng `std::fs` trong `spawn_blocking` | 512 MiB tmpfs: `of_file` 4,2 s, trong khi đọc `std` + BLAKE3 chỉ khoảng 2 s | xong (mốc 2) |
| Nhập tệp một lượt đọc (băm + chép cùng lúc), thay cho ba lượt | nhập 93 MiB/s trên tmpfs | xong (mốc 2) |
| Bên nhận băm toàn tệp dần theo khối, không đọc lại khi xong | đọc lại 1 GiB mỗi tệp | xong (mốc 2) |
| Bộ nhớ chỉ mục bản ghi | 1,2 KB/bản ghi | chưa làm |
| QUIC thay TCP | chỉ khi số đo Wi-Fi thật hơn rõ rệt (cần hai máy) | chưa đo |
