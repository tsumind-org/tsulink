//! Test theo tính chất (phiếu DP-0007 N3): HLC, gộp LWW, kho bản ghi trên đĩa.
//!
//! - HLC: mốc của một máy luôn tăng, kể cả khi đồng hồ lùi hoặc nhận mốc máy khác.
//! - LWW: gộp cùng một tập phiên bản theo MỌI thứ tự, có lặp lại ⇒ cùng một kết quả = phiên bản có mốc lớn nhất của
//!   từng bản ghi (giao hoán, kết hợp, lặp lại không đổi). Nhiều máy trao đổi từng phần theo con trỏ, bị ngắt giữa
//!   chừng ở chỗ ngẫu nhiên, rồi một vòng trao đổi đủ ⇒ mọi máy giống hệt nhau.
//! - Kho trên đĩa (rõ + mã hoá): mở lại ở thời điểm bất kỳ giữ đúng nội dung như mô hình trong bộ nhớ; `seq` không
//!   bao giờ dùng lại. Cắt tệp nhật ký ở byte bất kỳ (tắt app/mất điện khi đang ghi) ⇒ mở được, nội dung đúng bằng
//!   các lần ghi đã trọn - không mất bản ghi đã ghi xong, không bản ghi nửa vời.

use crate::Error;
use crate::store::FileRowStore;
use crate::sync::hlc::{Clock, Hlc, MAX_DRIFT_MS};
use crate::sync::table::{Cursor, InMemoryRowStore, Replica, Row, RowStore};
use crate::vault::{StorageKey, Vault};
use proptest::prelude::*;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const NOW: u64 = 1_795_000_000_000;
const NODES: [&str; 4] = ["A", "B", "C", "D"];
const KEYS: [&str; 5] = ["k0", "k1", "k2", "k3", "k4"];

/// Một lần sửa tại một máy.
#[derive(Debug, Clone)]
enum Op {
    Write { key: usize, val: u8 },
    Delete { key: usize },
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => (0..KEYS.len(), any::<u8>()).prop_map(|(key, val)| Op::Write { key, val }),
        1 => (0..KEYS.len()).prop_map(|key| Op::Delete { key }),
    ]
}

/// (máy, lần sửa, bước đồng hồ so với lần trước: âm = đồng hồ lùi).
fn timeline() -> impl Strategy<Value = Vec<(usize, Op, i16)>> {
    prop::collection::vec((0..NODES.len(), op(), -50i16..200), 1..40)
}

fn apply<S: RowStore>(r: &Replica<S>, o: &Op, now: u64) -> Hlc {
    match o {
        Op::Write { key, val } => r.write("t", KEYS[*key], json!(val), now).unwrap(),
        Op::Delete { key } => r.delete("t", KEYS[*key], now).unwrap(),
    }
}

/// Toàn bộ phiên bản (kể cả bia mộ) theo khoá, để so hai kho.
fn snapshot<S: RowStore>(s: &S) -> BTreeMap<String, Row> {
    s.changes_after(0, usize::MAX)
        .into_iter()
        .map(|(_, r)| (r.key.clone(), r))
        .collect()
}

/// Mỗi máy tự sửa theo đồng hồ riêng (lệch nhau, có lùi); trả các máy + mọi phiên bản đã sinh.
fn run_local(tl: &[(usize, Op, i16)]) -> (Vec<Replica<InMemoryRowStore>>, Vec<Row>) {
    let reps: Vec<_> = NODES
        .iter()
        .map(|n| Replica::new(*n, InMemoryRowStore::new().unwrap()))
        .collect();
    let mut clocks = [NOW, NOW - 500, NOW + 300, NOW - 40];
    let mut all = Vec::new();
    for (m, o, step) in tl {
        clocks[*m] = clocks[*m].saturating_add_signed(i64::from(*step));
        apply(&reps[*m], o, clocks[*m]);
        all.push(reps[*m].store().get("t", KEYS[o_key(o)]).unwrap());
    }
    (reps, all)
}

fn o_key(o: &Op) -> usize {
    match o {
        Op::Write { key, .. } | Op::Delete { key } => *key,
    }
}

/// Kết quả LWW đúng: phiên bản mốc lớn nhất của từng khoá.
fn expected(all: &[Row]) -> BTreeMap<String, Row> {
    let mut m: BTreeMap<String, Row> = BTreeMap::new();
    for r in all {
        match m.get(&r.key) {
            Some(cur) if cur.hlc >= r.hlc => {}
            _ => {
                m.insert(r.key.clone(), r.clone());
            }
        }
    }
    m
}

/// Kéo từ `from` về `to` theo con trỏ như `sync::pull_rows`: lô `batch` phiên bản, gộp xong lô mới lưu con trỏ.
/// `cut` = dừng sau bấy nhiêu phiên bản đã gộp mà CHƯA lưu con trỏ của lô đó (đứt giữa lô).
fn pull(
    to: &Replica<InMemoryRowStore>,
    from: &Replica<InMemoryRowStore>,
    from_name: &str,
    batch: usize,
    cut: Option<usize>,
) {
    let log = from.store().log_id();
    let mut after = match to.store().cursor(from_name) {
        Some(c) if c.log == log => c.seq,
        _ => 0,
    };
    let mut merged = 0usize;
    loop {
        let lot = from.store().changes_after(after, batch);
        if lot.is_empty() {
            return;
        }
        for (seq, row) in lot {
            if cut == Some(merged) {
                return;
            }
            to.merge(row, NOW + 10_000).unwrap();
            merged += 1;
            after = seq;
        }
        to.store()
            .set_cursor(
                from_name,
                Cursor {
                    log: log.clone(),
                    seq: after,
                },
            )
            .unwrap();
    }
}

fn tmp(name: &str) -> TmpDir {
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).unwrap();
    let p = std::env::temp_dir().join(format!(
        "tsulink-prop-{name}-{:016x}",
        u64::from_le_bytes(r)
    ));
    std::fs::create_dir_all(&p).unwrap();
    TmpDir(p)
}

struct TmpDir(PathBuf);
impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open_store(dir: &Path, key: Option<&StorageKey>) -> FileRowStore {
    match key {
        None => FileRowStore::open(dir).unwrap(),
        Some(k) => {
            FileRowStore::open_sealed(dir, Vault::open_or_create(dir, k).unwrap().0).unwrap()
        }
    }
}

fn rows_file(dir: &Path, sealed: bool) -> PathBuf {
    dir.join(if sealed { "rows.tlk" } else { "rows.jsonl" })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn hlc_mot_may_luon_tang(steps in prop::collection::vec((any::<bool>(), -5000i32..5000, 0u32..3), 1..200)) {
        let mut c = Clock::new("A");
        let mut now = NOW;
        let mut last = None::<Hlc>;
        for (observe, dt, rc) in steps {
            now = now.saturating_add_signed(i64::from(dt));
            if observe {
                // Mốc máy khác trong vùng cho phép: lần tick sau phải vượt nó.
                let remote = Hlc { ms: now.saturating_add_signed(i64::from(dt)), c: rc, node: "B".into() };
                c.observe(&remote, now).unwrap();
                let h = c.tick(now);
                prop_assert!(h > remote);
                prop_assert!(last.as_ref().is_none_or(|l| h > *l));
                last = Some(h);
            } else {
                let h = c.tick(now);
                prop_assert!(last.as_ref().is_none_or(|l| h > *l));
                prop_assert!(h.ms >= now);
                last = Some(h);
            }
        }
    }

    #[test]
    fn hlc_lech_qua_nguong_bi_tu_choi_va_khong_doi_dong_ho(extra in 1u64..10_000_000, c0 in any::<u32>()) {
        let mut c = Clock::new("A");
        let before = c.tick(NOW);
        let far = Hlc { ms: NOW + MAX_DRIFT_MS + extra, c: c0, node: "B".into() };
        prop_assert_eq!(c.observe(&far, NOW), Err(Error::ClockSkew));
        let after = c.tick(NOW);
        prop_assert_eq!((after.ms, after.c), (before.ms, before.c + 1));
    }

    #[test]
    fn gop_moi_thu_tu_co_lap_lai_cung_ket_qua(
        tl in timeline(),
        perm in prop::collection::vec(any::<prop::sample::Index>(), 0..120),
    ) {
        let (_, all) = run_local(&tl);
        let want = expected(&all);
        // Thứ tự 1: đúng thứ tự sinh. Thứ tự 2: chọn ngẫu nhiên có lặp + đủ một lượt ngược.
        let r1 = Replica::new("X", InMemoryRowStore::new().unwrap());
        for r in &all {
            r1.merge(r.clone(), NOW + 10_000).unwrap();
        }
        let r2 = Replica::new("Y", InMemoryRowStore::new().unwrap());
        for i in &perm {
            r2.merge(i.get(&all).clone(), NOW + 10_000).unwrap();
        }
        for r in all.iter().rev() {
            r2.merge(r.clone(), NOW + 10_000).unwrap();
        }
        // Gộp lại toàn bộ lần nữa: không đổi gì.
        for r in &all {
            prop_assert!(!r1.merge(r.clone(), NOW + 10_000).unwrap());
        }
        prop_assert_eq!(snapshot(r1.store()), want.clone());
        prop_assert_eq!(snapshot(r2.store()), want);
    }

    #[test]
    fn nhieu_may_trao_doi_tung_phan_bi_ngat_van_hoi_tu(
        tl in timeline(),
        rounds in prop::collection::vec((0..NODES.len(), 0..NODES.len(), 1usize..4, prop::option::of(0usize..6)), 0..30),
    ) {
        let (reps, all) = run_local(&tl);
        let want = expected(&all);
        for (a, b, batch, cut) in rounds {
            if a != b {
                pull(&reps[a], &reps[b], NODES[b], batch, cut);
            }
        }
        // Vòng trao đổi đủ (mọi cặp, hai lượt để lan qua máy trung gian).
        for _ in 0..2 {
            for a in 0..NODES.len() {
                for b in 0..NODES.len() {
                    if a != b {
                        pull(&reps[a], &reps[b], NODES[b], 2, None);
                    }
                }
            }
        }
        for r in &reps {
            prop_assert_eq!(snapshot(r.store()), want.clone());
        }
        // Mỗi máy sửa tiếp sau khi hội tụ: mốc mới thắng mọi phiên bản đã thấy.
        for (i, r) in reps.iter().enumerate() {
            let h = r.write("t", "k0", json!(i), NOW).unwrap();
            prop_assert!(all.iter().all(|x| h > x.hlc));
        }
    }
}

proptest! {
    // Mỗi ca chạm đĩa (fsync) ⇒ ít ca hơn.
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn kho_dia_mo_lai_bat_ky_luc_nao_khop_mo_hinh(
        sealed in any::<bool>(),
        ops in prop::collection::vec((op(), any::<bool>(), prop::option::of(0u64..TOMB_RANGE)), 1..60),
    ) {
        let d = tmp("mo-lai");
        let key = sealed.then(|| StorageKey::generate().unwrap());
        let model = Replica::new("A", InMemoryRowStore::new().unwrap());
        let mut disk = Replica::new("A", open_store(&d.0, key.as_ref()));
        let id = disk.store().log_id();
        let mut max_seq = 0u64;
        let mut now = NOW;
        for (o, reopen, purge) in ops {
            now += 7;
            let h1 = apply(&model, &o, now);
            let h2 = apply(&disk, &o, now);
            prop_assert_eq!(h1, h2);
            if let Some(p) = purge {
                let ttl = crate::sync::table::TOMBSTONE_TTL_MS;
                let at = now + ttl - TOMB_RANGE + p;
                prop_assert_eq!(model.purge_tombstones(at).unwrap(), disk.purge_tombstones(at).unwrap());
            }
            let seqs: Vec<u64> = disk.store().changes_after(0, usize::MAX).iter().map(|(s, _)| *s).collect();
            prop_assert!(seqs.windows(2).all(|w| w[0] < w[1]));
            max_seq = max_seq.max(seqs.last().copied().unwrap_or(0));
            if reopen {
                drop(disk);
                disk = Replica::new("A", open_store(&d.0, key.as_ref()));
                prop_assert_eq!(disk.store().log_id(), id.clone());
                // seq cấp sau khi mở lại phải lớn hơn mọi seq đã cấp (kể cả của bia mộ đã xoá hẳn).
                let probe = disk.store().put(Row { table: "_".into(), key: "_".into(), hlc: Hlc { ms: 1, c: 0, node: "Z".into() }, value: None }).unwrap();
                prop_assert!(probe > max_seq);
                max_seq = probe;
                model.store().put(Row { table: "_".into(), key: "_".into(), hlc: Hlc { ms: 1, c: 0, node: "Z".into() }, value: None }).unwrap();
            }
            prop_assert_eq!(snapshot(disk.store()), snapshot(model.store()));
        }
    }

    #[test]
    fn tat_app_khi_dang_ghi_cat_tep_o_byte_bat_ky(
        sealed in any::<bool>(),
        ops in prop::collection::vec(op(), 1..25),
        cut in any::<prop::sample::Index>(),
    ) {
        let d = tmp("cat");
        let key = sealed.then(|| StorageKey::generate().unwrap());
        let path = rows_file(&d.0, sealed);
        let disk = Replica::new("A", open_store(&d.0, key.as_ref()));
        // Ảnh chụp nội dung + độ dài tệp sau mỗi lần ghi trọn.
        let mut states = vec![(std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0), BTreeMap::new())];
        let mut now = NOW;
        for o in &ops {
            now += 3;
            apply(&disk, o, now);
            states.push((std::fs::metadata(&path).unwrap().len(), snapshot(disk.store())));
        }
        drop(disk);
        let full = std::fs::read(&path).unwrap();
        let min = states[0].0 as usize;
        let at = min + cut.index(full.len() - min + 1);
        std::fs::write(&path, &full[..at]).unwrap();
        let want = states.iter().rev().find(|(len, _)| *len as usize <= at).unwrap().1.clone();
        let reopened = open_store(&d.0, key.as_ref());
        prop_assert_eq!(snapshot(&reopened), want.clone());
        // Ghi tiếp sau khi cắt rồi mở lại: nhật ký liền mạch, không báo hỏng.
        let r = Replica::new("A", reopened);
        r.write("t", "sau", json!(1), now + 1).unwrap();
        drop(r);
        let again = open_store(&d.0, key.as_ref());
        prop_assert_eq!(snapshot(&again).len(), want.len() + usize::from(!want.contains_key("sau")));
    }
}

/// Độ rộng vùng chọn ngẫu nhiên quanh mốc hết hạn bia mộ (để có ca xoá hẳn và ca chưa tới hạn).
const TOMB_RANGE: u64 = 400;
