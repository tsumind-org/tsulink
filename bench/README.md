# Bộ đo hiệu năng (phiếu DP-0007 N4)

Chương trình đo: `crates/tsulink/examples/do_hieu_nang.rs`. Hai thiết bị chạy trong cùng một tiến trình và nối với nhau qua
địa chỉ mạng nội bộ của máy (luật L1 chặn loopback, giống app thật). Mọi phép đo đi trên đường thật của `Node`: TLS 1.3 mTLS,
nhóm khoá lai X25519MLKEM768, kho trên đĩa.

```bash
cargo run --release -p tsulink --example do_hieu_nang -- \
    --ban-ghi 100000 --ghi-le 1000 --tep-mib 1024 --lan-bat-tay 20 [--ma-hoa] --json bench/<tệp>.json
```

| Chỉ số | Nghĩa |
| --- | --- |
| `bat_tay_trung_vi_ms`, `bat_tay_p90_ms` | Một lượt đồng bộ rỗng: TCP + TLS + `Hello` + trao đổi rỗng + lưu `last_sync_at` |
| `ghi_le_moi_giay` | `Node::write` từng bản ghi. Mỗi lần ghi gọi một `fsync` (bền vững trước khi trả về là hợp đồng của `RowStore::put`), nên giới hạn là độ trễ `fsync` của ổ đĩa |
| `nap_lo_moi_giay` | Nạp phần còn lại bằng `RowStore::put_many` theo lô 512 |
| `dong_bo_ban_ghi_moi_giay` | Máy B kéo toàn bộ `--ban-ghi` bản ghi của máy A trong một lượt |
| `nhap_tep_mib_moi_giay` | `Node::file_import` (băm BLAKE3 + chép vào kho) |
| `dong_bo_tep_mib_moi_giay` | Máy B xin tệp `--tep-mib` MiB của máy A |
| `*_heap_dinh_mib` | Heap đỉnh tăng thêm trong bước đó (đo bằng bộ cấp phát có đếm) |
| `ram_thuong_tru_dinh_mib` | RAM thường trú đỉnh của cả tiến trình (Linux `VmHWM`) |

## Quy ước

- Chỉ so hai mốc đo **liền nhau trên cùng một máy rảnh**. Ổ đĩa ảo WSL dao động mạnh: cùng một mã đo vào hai lúc khác nhau
  có thể lệch nhau 3 lần ở các bước bị giới hạn bởi `fsync`. Không đo khi đang biên dịch.
- Đo bản cũ: `git worktree add --detach target/wt-moc <thẻ>`, rồi build với `CARGO_TARGET_DIR=target/moc` để không ghi đè
  bản đang làm.
- Tên tệp mốc: `moc-<số thứ tự>-<nội dung>.json`. Mốc đã ghi chỉ được thêm mới, không sửa.

## Kết quả

Xem `bench/KET_QUA.md`.
