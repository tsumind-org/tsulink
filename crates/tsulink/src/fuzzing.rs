//! Lối vào cho các đích fuzz trong `fuzz/` (feature `_fuzzing`; KHÔNG phải API công khai, có thể đổi bất kỳ lúc nào).
//!
//! - B4 tin ghép đôi: [`pairing`].
//! - B8 tệp trên đĩa của app: [`store`] - kho rõ (`rows.jsonl`, `rows-meta.json`, `devices.json`, `docs/`) nhận byte
//!   tuỳ ý; kho mã hoá (`rows.tlk`, `devices.tlk`, `vault.json`, `docs/*.tlk`) dựng hợp lệ trước rồi sửa/cắt ở vị trí
//!   tuỳ ý (byte ngẫu nhiên thuần chỉ chạm lớp xác thực đầu tiên). Mở được thì phải dùng tiếp được: ghi một bản ghi,
//!   mở lại, bản ghi còn đó.
//! - B3 lời thay khoá (ADR-0010) từ máy chưa tin: [`rotation`].

use crate::devices::{DeviceStore, PairedDevice};
use crate::store::{DocStore, FileDeviceStore, FileRowStore};
use crate::sync::automerge::AutoCommit;
use crate::sync::automerge::transaction::Transactable;
use crate::sync::table::{Replica, RowStore};
use crate::vault::{StorageKey, Vault};
use std::path::Path;
use std::sync::Arc;

pub use crate::session::fuzz_pairing as pairing;

/// Chạy một ca B3 thay khoá. Byte đầu chọn: 0 = byte thô vào bộ đọc DER/X.509/phần mở rộng; 1 = chứng thư thay khoá thật bị
/// sửa; 2 = chứng thư đầu cuối thật bị sửa; 3 = chứng thư thay khoá tuỳ ý. "Sửa": phần còn lại là các bộ 3 byte (vị trí u16
/// LE, byte XOR) rồi cắt ở độ dài byte cuối nếu lẻ (kho mẫu không lưu trong git ⇒ bắt đầu từ chứng thư hợp lệ, không cần mẫu).
/// Bất biến: không panic; nhận thì gốc phải đúng vân tay đang ghim.
pub fn rotation(data: &[u8]) {
    use crate::identity::DeviceIdentity;
    use crate::tls::PinSet;
    use std::sync::OnceLock;
    static FIX: OnceLock<(DeviceIdentity, DeviceIdentity)> = OnceLock::new();
    let (old, new) = FIX.get_or_init(|| {
        let old = DeviceIdentity::generate().expect("danh tính");
        let new = crate::rotation::rotate(&old, 1_800_000_000).expect("thay khoá");
        (old, new)
    });
    let Some((&sel, rest)) = data.split_first() else {
        return;
    };
    let pins = PinSet::new([old.fingerprint()]);
    let now = 1_800_000_000;
    let ee = new.end_entity_der();
    let rot = new.rotation_cert_der().expect("chứng thư thay khoá");
    let edit = |base: &[u8]| {
        let mut v = base.to_vec();
        let mut it = rest.chunks_exact(3);
        for c in it.by_ref() {
            let pos = usize::from(u16::from_le_bytes([c[0], c[1]])) % v.len().max(1);
            if let Some(b) = v.get_mut(pos) {
                *b ^= c[2];
            }
        }
        if let [.., cut] = it.remainder() {
            v.truncate(v.len().saturating_sub(usize::from(*cut)));
        }
        v
    };
    let got = match sel % 4 {
        0 => {
            let _ = crate::rotation::parse_rotation(rest);
            let _ = crate::rotation::parse_cert(rest);
            let _ = crate::rotation::split_stored(rest);
            None
        }
        1 => crate::rotation::verify(ee, &[&edit(rot)], &pins, None, now),
        2 => crate::rotation::verify(&edit(ee), &[rot], &pins, None, now),
        _ => crate::rotation::verify(ee, &[rest], &pins, None, now),
    };
    if let Some(root) = got {
        assert_eq!(root, old.fingerprint());
    }
}

const NOW: u64 = 1_795_000_000_000;

/// Chạy một ca B8 trong thư mục `dir` (bị xoá và tạo lại). Byte đầu chọn tệp, phần còn lại là nội dung hoặc lệnh sửa.
pub fn store(dir: &Path, data: &[u8]) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).expect("thư mục fuzz");
    let Some((&sel, rest)) = data.split_first() else {
        return;
    };
    let key = StorageKey::from_bytes(&[7u8; 32]).expect("khoá");
    match sel % 8 {
        0 => {
            write(&dir.join("rows.jsonl"), rest);
            rows_usable(dir, None);
        }
        1 => {
            write(&dir.join("rows-meta.json"), rest);
            rows_usable(dir, None);
        }
        2 => {
            write(&dir.join("devices.json"), rest);
            if let Ok(s) = FileDeviceStore::open(dir) {
                devices_usable(&s);
            }
        }
        3 => {
            let docs = dir.join("docs");
            std::fs::create_dir_all(&docs).expect("docs");
            write(&docs.join("64.automerge"), rest);
            let _ = DocStore::plain(docs).load_all();
        }
        4 => {
            let v = vault(dir, &key);
            {
                let r = Replica::new("A", FileRowStore::open_sealed(dir, v.clone()).expect("kho"));
                for i in 0..3 {
                    r.write("t", &format!("k{i}"), serde_json::json!(i), NOW)
                        .expect("ghi");
                }
            }
            splice(&dir.join("rows.tlk"), rest);
            rows_usable(dir, Some(v));
        }
        5 => {
            let v = vault(dir, &key);
            {
                let s = FileDeviceStore::open_sealed(dir, v.clone()).expect("kho thiết bị");
                devices_usable(&s);
            }
            splice(&dir.join("devices.tlk"), rest);
            if let Ok(s) = FileDeviceStore::open_sealed(dir, v) {
                devices_usable(&s);
            }
        }
        6 => {
            let _ = vault(dir, &key);
            splice(&dir.join("vault.json"), rest);
            let _ = Vault::open_or_create(dir, &key);
        }
        _ => {
            let v = vault(dir, &key);
            let docs = dir.join("docs");
            std::fs::create_dir_all(&docs).expect("docs");
            let ds = DocStore::sealed(docs, v);
            let mut d = AutoCommit::new();
            d.put(crate::sync::automerge::ROOT, "k", "v").expect("doc");
            ds.save("doc-1", &d.save()).expect("lưu doc");
            if let Some(Ok(p)) = std::fs::read_dir(dir.join("docs"))
                .expect("docs")
                .next()
                .map(|e| e.map(|e| e.path()))
            {
                splice(&p, rest);
            }
            let _ = ds.load_all();
        }
    }
}

fn write(p: &Path, b: &[u8]) {
    std::fs::write(p, b).expect("ghi tệp fuzz");
}

fn vault(dir: &Path, key: &StorageKey) -> Arc<Vault> {
    Vault::open_or_create(dir, key).expect("kho mã hoá").0
}

/// Sửa tệp: `[vị trí u16 LE][chế độ][byte...]`; chế độ lẻ ⇒ cắt tại vị trí, chẵn ⇒ ghi đè/nối tại vị trí.
fn splice(p: &Path, cmd: &[u8]) {
    let Ok(mut b) = std::fs::read(p) else { return };
    let [o0, o1, mode, payload @ ..] = cmd else {
        return;
    };
    let at = usize::from(u16::from_le_bytes([*o0, *o1])) % (b.len() + 1);
    if mode & 1 == 1 {
        b.truncate(at);
    } else {
        let end = at + payload.len();
        if end > b.len() {
            b.resize(end, 0);
        }
        b[at..end].copy_from_slice(payload);
    }
    write(p, &b);
}

/// Kho bản ghi mở được thì phải nhất quán và ghi tiếp được.
fn rows_usable(dir: &Path, v: Option<Arc<Vault>>) {
    let open = |v: &Option<Arc<Vault>>| match v {
        None => FileRowStore::open(dir),
        Some(v) => FileRowStore::open_sealed(dir, v.clone()),
    };
    let Ok(s) = open(&v) else { return };
    let seqs: Vec<u64> = s
        .changes_after(0, usize::MAX)
        .iter()
        .map(|(q, _)| *q)
        .collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "seq không tăng dần");
    let r = Replica::new("FUZZ", s);
    // Mốc HLC trong tệp có thể là bất kỳ; ghi tại máy luôn vượt phiên bản đang có (hoặc tràn bộ đếm thì thôi).
    let Ok(h) = r.write("fuzz", "k", serde_json::json!(1), NOW) else {
        return;
    };
    drop(r);
    let s = open(&v).expect("vừa ghi xong phải mở lại được");
    assert_eq!(s.get("fuzz", "k").map(|x| x.hlc), Some(h));
}

fn devices_usable(s: &dyn DeviceStore) {
    let d = PairedDevice {
        fingerprint: "F".repeat(64),
        alias: "fuzz".into(),
        paired_at: 1,
        last_sync_at: 1,
        access: Default::default(),
    };
    let _ = s.upsert(d);
    let _ = s.list();
}
