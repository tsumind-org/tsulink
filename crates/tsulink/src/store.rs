//! Kho bền vững trên đĩa cho app không tự cấp kho (ràng buộc Flutter/C ABI dùng, ADR-0005).
//!
//! - [`FileRowStore`]: nhật ký nối đuôi `rows.jsonl` (một dòng một phiên bản, `fsync` trước khi trả về - xem
//!   [`RowStore::put`]) + `rows-meta.json` (mã nhật ký, con trỏ từng thiết bị; ghi nguyên tử). Mở lại thì phát lại
//!   nhật ký; dòng cuối dở dang (mất điện giữa lúc ghi) bị cắt bỏ; dòng hỏng ở giữa ⇒ [`Error::Corrupt`]. Nhật ký dài
//!   quá gấp đôi số bản ghi sống thì được viết gọn lại khi mở và khi xoá bia mộ.
//! - [`FileDeviceStore`]: `devices.json`, ghi nguyên tử mỗi lần đổi.
//!
//! Ghi nguyên tử = ghi tệp tạm, `fsync`, đổi tên, `fsync` thư mục (Unix).

use crate::Error;
use crate::devices::{DeviceState, DeviceStore, PairedDevice, RetiredDevice};
use crate::sync::automerge::AutoCommit;
use crate::sync::hlc::Hlc;
#[cfg(test)]
use crate::sync::table::MAX_JSON_DEPTH;
use crate::sync::table::{Cursor, Row, RowStore, check_depth};
use crate::vault::{self, LogChain, Vault};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

fn io(e: std::io::Error) -> Error {
    Error::Io(e.kind())
}

/// Ghi `bytes` vào `path` nguyên tử: tệp tạm cùng thư mục, `fsync`, đổi tên, `fsync` thư mục.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let dir = path
        .parent()
        .ok_or(Error::Io(std::io::ErrorKind::InvalidInput))?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = File::create(&tmp).map_err(io)?;
        f.write_all(bytes).map_err(io)?;
        f.sync_all().map_err(io)?;
    }
    fs::rename(&tmp, path).map_err(io)?;
    sync_dir(dir);
    Ok(())
}

/// `fsync` thư mục để phép đổi tên bền vững (Unix). Windows không mở được thư mục như tệp - bỏ qua.
pub(crate) fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

fn random_hex16() -> Result<String, Error> {
    let mut rnd = [0u8; 16];
    getrandom::fill(&mut rnd).map_err(|_| Error::Rng)?;
    Ok(rnd.iter().map(|b| format!("{b:02x}")).collect())
}

/// Một dòng nhật ký khi đọc: phát lại đọc nội dung thành `serde_json::Value` (giữ nguyên mức kiểm chặt của khuôn đĩa)
/// rồi chuyển sang dạng gọn của [`Index`].
#[derive(Deserialize)]
struct Line {
    seq: u64,
    row: Row,
}

/// Một dòng nhật ký khi ghi: cùng khuôn với [`Line`] (`{"seq":..,"row":{"table","key","hlc":{"ms","c","node"},"value"}}`)
/// nhưng mượn dữ liệu của [`Index`], không dựng lại cây JSON (test `dong_ghi_trung_khuon_cu`).
#[derive(Serialize)]
struct LineOut<'a> {
    seq: u64,
    row: RowOut<'a>,
}

#[derive(Serialize)]
struct RowOut<'a> {
    table: &'a str,
    key: &'a str,
    hlc: HlcOut<'a>,
    value: Option<&'a RawValue>,
}

#[derive(Serialize)]
struct HlcOut<'a> {
    ms: u64,
    c: u32,
    node: &'a str,
}

/// Nội dung bản ghi ở dạng JSON gọn (N4 mốc 3: cây `serde_json::Value` của một đối tượng nhỏ tốn vài trăm byte).
fn to_raw(v: &serde_json::Value) -> Result<Box<RawValue>, Error> {
    check_depth(v)?;
    serde_json::value::to_raw_value(v).map_err(|_| Error::InvalidInput("nội dung bản ghi"))
}

/// Khoá `(bảng, khoá)`, dùng chung giữa chỉ mục bản ghi và nhật ký (một bản trong bộ nhớ thay cho ba).
type Key = Arc<(Box<str>, Box<str>)>;

/// Phiên bản giữ trong bộ nhớ: mốc HLC tách trường, vân tay dùng chung, nội dung dạng JSON gọn.
#[derive(Debug)]
struct Slot {
    seq: u64,
    ms: u64,
    c: u32,
    node: Arc<str>,
    value: Option<Box<RawValue>>,
}

impl Slot {
    fn hlc(&self) -> Hlc {
        Hlc {
            ms: self.ms,
            c: self.c,
            node: self.node.to_string(),
        }
    }

    fn out<'a>(&'a self, k: &'a Key) -> LineOut<'a> {
        LineOut {
            seq: self.seq,
            row: RowOut {
                table: &k.0,
                key: &k.1,
                hlc: HlcOut {
                    ms: self.ms,
                    c: self.c,
                    node: &self.node,
                },
                value: self.value.as_deref(),
            },
        }
    }

    fn row(&self, k: &Key) -> Row {
        Row {
            table: k.0.to_string(),
            key: k.1.to_string(),
            hlc: self.hlc(),
            // Mọi nội dung đã qua `to_raw` (sinh từ một `Value` không lồng quá trần) nên đọc lại luôn được.
            value: self
                .value
                .as_ref()
                .map(|r| serde_json::from_str(r.get()).unwrap_or(serde_json::Value::Null)),
        }
    }
}

/// Chỉ mục bản ghi trong bộ nhớ (N4 mốc 3; khuôn đĩa không đổi): phiên bản sống theo khoá + nhật ký theo `seq`.
#[derive(Debug, Default)]
struct Index {
    rows: BTreeMap<Key, Slot>,
    log: BTreeMap<u64, Key>,
    /// Vân tay đã gặp - mỗi thiết bị một bản dùng chung cho mọi mốc của nó. Dọn khi viết gọn.
    nodes: HashSet<Arc<str>>,
}

impl Index {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn get(&self, table: &str, key: &str) -> Option<(&Key, &Slot)> {
        let k: (Box<str>, Box<str>) = (table.into(), key.into());
        self.rows.get_key_value(&k)
    }

    fn node(&mut self, n: String) -> Arc<str> {
        if let Some(a) = self.nodes.get(n.as_str()) {
            return a.clone();
        }
        let a: Arc<str> = n.into();
        self.nodes.insert(a.clone());
        a
    }

    /// Đặt phiên bản `seq` cho `(table, key)`, thay phiên bản cũ (bỏ `seq` cũ khỏi nhật ký).
    fn insert(
        &mut self,
        seq: u64,
        table: String,
        key: String,
        hlc: Hlc,
        value: Option<Box<RawValue>>,
    ) {
        let probe = (table.into_boxed_str(), key.into_boxed_str());
        let k = match self.rows.get_key_value(&probe) {
            Some((k, _)) => k.clone(),
            None => Arc::new(probe),
        };
        let slot = Slot {
            seq,
            ms: hlc.ms,
            c: hlc.c,
            node: self.node(hlc.node),
            value,
        };
        if let Some(old) = self.rows.insert(k.clone(), slot) {
            self.log.remove(&old.seq);
        }
        self.log.insert(seq, k);
    }

    fn remove(&mut self, k: &Key) {
        if let Some(old) = self.rows.remove(k) {
            self.log.remove(&old.seq);
        }
    }

    /// Bỏ vân tay không còn mốc nào dùng.
    fn prune_nodes(&mut self) {
        self.nodes.retain(|a| Arc::strong_count(a) > 1);
    }

    /// Mã toàn bộ phiên bản sống theo `seq` thành nhật ký mới (viết gọn, chuyển sang kho mã hoá).
    fn encode_all(
        &self,
        mut chain: Option<LogChain>,
        mut out: Vec<u8>,
    ) -> Result<(Vec<u8>, Option<LogChain>), Error> {
        for k in self.log.values() {
            let (b, next) = encode(chain.as_ref(), &self.rows[k].out(k))?;
            out.extend_from_slice(&b);
            if let (Some(c), Some(n)) = (chain.as_mut(), next) {
                c.commit(n);
            }
        }
        Ok((out, chain))
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Meta {
    log: String,
    #[serde(default)]
    cursors: BTreeMap<String, Cursor>,
    /// `seq` lớn nhất từng cấp - viết gọn/xoá bia mộ có thể bỏ mất dòng mang `seq` lớn nhất, mở lại không được cấp lại
    /// số đã dùng (máy kia giữ con trỏ theo số này). Bản cũ không có trường ⇒ 0.
    #[serde(default)]
    next: u64,
}

/// Cách tệp nằm trên đĩa: rõ (JSON) hay kho mã hoá (ADR-0007).
#[derive(Debug, Clone)]
enum Codec {
    Plain,
    Sealed(Arc<Vault>),
}

#[derive(Debug)]
struct State {
    idx: Index,
    next: u64,
    lines: u64,
    cursors: BTreeMap<String, Cursor>,
    file: File,
    /// Độ dài nhật ký đã ghi trọn - ghi hỏng giữa chừng thì cắt về đây (không để bản ghi dở nằm giữa nhật ký).
    len: u64,
    /// Mắt xích chuỗi của nhật ký mã hoá.
    chain: Option<LogChain>,
}

/// Kho bản ghi trên đĩa (xem tài liệu module).
#[derive(Debug)]
pub struct FileRowStore {
    dir: PathBuf,
    id: String,
    codec: Codec,
    st: Mutex<State>,
}

const ROWS: &str = "rows.jsonl";
const META: &str = "rows-meta.json";
const ROWS_SEALED: &str = "rows.tlk";
const META_SEALED: &str = "rows-meta.tlk";
const DEVICES: &str = "devices.json";
const DEVICES_SEALED: &str = "devices.tlk";

/// Kết quả phát lại nhật ký.
struct Replay {
    idx: Index,
    next: u64,
    lines: u64,
    good_len: u64,
    torn: bool,
    chain: Option<LogChain>,
}

impl Replay {
    fn new() -> Self {
        Self {
            idx: Index::default(),
            next: 0,
            lines: 0,
            good_len: 0,
            torn: false,
            chain: None,
        }
    }

    fn apply(&mut self, l: Line, n: u64) -> Result<(), Error> {
        let Row {
            table,
            key,
            hlc,
            value,
        } = l.row;
        let value = value.as_ref().map(to_raw).transpose()?;
        self.idx.insert(l.seq, table, key, hlc, value);
        self.next = self.next.max(l.seq);
        self.lines += 1;
        self.good_len += n;
        Ok(())
    }
}

/// Đọc tới khi đầy `buf` hoặc hết; trả số byte đọc được.
fn read_full(r: &mut impl Read, buf: &mut [u8]) -> Result<usize, Error> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io(e)),
        }
    }
    Ok(n)
}

/// Mã một dòng nhật ký: byte ghi ra + mắt xích kế (nhật ký mã hoá, chỉ nhận khi đã ghi xong).
fn encode(
    chain: Option<&LogChain>,
    line: &LineOut<'_>,
) -> Result<(Vec<u8>, Option<[u8; 32]>), Error> {
    let mut b = serde_json::to_vec(line).map_err(|_| Error::Corrupt("ghi nhật ký"))?;
    match chain {
        None => {
            b.push(b'\n');
            Ok((b, None))
        }
        Some(c) => {
            let b = Zeroizing::new(b);
            let (out, next) = c.seal(&b)?;
            Ok((out, Some(next)))
        }
    }
}

impl FileRowStore {
    /// Mở (hoặc tạo) kho RÕ trong thư mục `dir`. Thư mục đã là kho mã hoá ⇒ [`Error::StorageKeyRequired`].
    pub fn open(dir: &Path) -> Result<Self, Error> {
        vault::refuse_if_vault(dir)?;
        Self::open_with(dir, Codec::Plain)
    }

    /// Mở (hoặc tạo) kho mã hoá (`rows.tlk` + `rows-meta.tlk`).
    pub(crate) fn open_sealed(dir: &Path, v: Arc<Vault>) -> Result<Self, Error> {
        Self::open_with(dir, Codec::Sealed(v))
    }

    fn load_meta(dir: &Path, codec: &Codec) -> Result<Option<Meta>, Error> {
        match codec {
            Codec::Plain => match fs::read(dir.join(META)) {
                Ok(b) => serde_json::from_slice(&b)
                    .map(Some)
                    .map_err(|_| Error::Corrupt("rows-meta.json")),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(io(e)),
            },
            Codec::Sealed(v) => {
                match v.read_small(&dir.join(META_SEALED), META_SEALED, META_SEALED)? {
                    Some(b) => serde_json::from_slice(&b)
                        .map(Some)
                        .map_err(|_| Error::Corrupt(META_SEALED)),
                    None => Ok(None),
                }
            }
        }
    }

    fn write_meta(dir: &Path, codec: &Codec, m: &Meta) -> Result<(), Error> {
        let b = Zeroizing::new(serde_json::to_vec(m).map_err(|_| Error::Corrupt("rows-meta"))?);
        match codec {
            Codec::Plain => write_atomic(&dir.join(META), &b),
            Codec::Sealed(v) => v.write_small(&dir.join(META_SEALED), META_SEALED, &b),
        }
    }

    fn rows_path(&self) -> PathBuf {
        self.dir.join(match self.codec {
            Codec::Plain => ROWS,
            Codec::Sealed(_) => ROWS_SEALED,
        })
    }

    fn open_with(dir: &Path, codec: Codec) -> Result<Self, Error> {
        fs::create_dir_all(dir).map_err(io)?;
        let meta = match Self::load_meta(dir, &codec)? {
            Some(m) => m,
            None => {
                let m = Meta {
                    log: random_hex16()?,
                    ..Meta::default()
                };
                Self::write_meta(dir, &codec, &m)?;
                m
            }
        };
        let (rows_path, rp) = match &codec {
            Codec::Plain => (dir.join(ROWS), Self::replay_plain(&dir.join(ROWS))?),
            Codec::Sealed(v) => {
                let p = dir.join(ROWS_SEALED);
                if !p.exists() {
                    let (head, _) = v.log_new()?;
                    write_atomic(&p, &head)?;
                }
                let rp = Self::replay_sealed(&p, v)?;
                (p, rp)
            }
        };
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&rows_path)
            .map_err(io)?;
        if rp.torn {
            file.set_len(rp.good_len).map_err(io)?;
            file.sync_all().map_err(io)?;
        }
        let me = Self {
            dir: dir.to_owned(),
            id: meta.log,
            codec,
            st: Mutex::new(State {
                idx: rp.idx,
                next: rp.next.max(meta.next),
                lines: rp.lines,
                cursors: meta.cursors,
                file,
                len: rp.good_len,
                chain: rp.chain,
            }),
        };
        {
            let mut st = me.lock();
            if st.lines > 2 * st.idx.len() as u64 + 1024 {
                me.compact(&mut st)?;
            }
        }
        Ok(me)
    }

    fn replay_plain(path: &Path) -> Result<Replay, Error> {
        let mut rp = Replay::new();
        let Ok(f) = File::open(path) else {
            return Ok(rp);
        };
        let mut rd = BufReader::new(f);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let n = rd.read_until(b'\n', &mut buf).map_err(io)?;
            if n == 0 {
                break;
            }
            let complete = buf.last() == Some(&b'\n');
            match serde_json::from_slice::<Line>(&buf) {
                Ok(l) if complete => rp.apply(l, n as u64)?,
                // Dòng cuối chưa ghi xong (mất điện) - cắt bỏ.
                _ if !complete => {
                    rp.torn = true;
                    break;
                }
                _ => return Err(Error::Corrupt("rows.jsonl")),
            }
        }
        Ok(rp)
    }

    /// Phát lại nhật ký mã hoá: kiểm đầu, từng bản ghi giải mã theo chuỗi. Bản ghi cuối thiếu byte ⇒ cắt; bản ghi đủ
    /// byte mà sai xác thực ⇒ [`Error::Corrupt`].
    fn replay_sealed(path: &Path, v: &Arc<Vault>) -> Result<Replay, Error> {
        let mut rp = Replay::new();
        let mut rd = BufReader::new(File::open(path).map_err(io)?);
        let mut head = [0u8; vault::LOG_HEAD_LEN];
        if read_full(&mut rd, &mut head)? != head.len() {
            return Err(Error::Corrupt(ROWS_SEALED));
        }
        let mut chain = v.log_chain(&head)?;
        rp.good_len = head.len() as u64;
        let mut body = Vec::new();
        loop {
            let mut len = [0u8; 4];
            let n = read_full(&mut rd, &mut len)?;
            if n == 0 {
                break;
            }
            if n < 4 {
                rp.torn = true;
                break;
            }
            let Some(want) = LogChain::body_len(u32::from_le_bytes(len)) else {
                return Err(Error::Corrupt(ROWS_SEALED));
            };
            body.resize(want, 0);
            if read_full(&mut rd, &mut body)? != want {
                rp.torn = true;
                break;
            }
            let pt = chain.open(&body)?;
            let l: Line = serde_json::from_slice(&pt).map_err(|_| Error::Corrupt(ROWS_SEALED))?;
            rp.apply(l, (4 + want) as u64)?;
        }
        rp.chain = Some(chain);
        Ok(rp)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Viết lại nhật ký chỉ còn phiên bản sống (giữ nguyên `seq`; nhật ký mã hoá lấy hạt mới).
    fn compact(&self, st: &mut State) -> Result<(), Error> {
        // Lưu `next` TRƯỚC: dòng mang `seq` lớn nhất có thể biến mất khỏi nhật ký.
        self.save_meta(st)?;
        let (out, chain) = match &self.codec {
            Codec::Plain => (Vec::new(), None),
            Codec::Sealed(v) => {
                let (head, c) = v.log_new()?;
                (head, Some(c))
            }
        };
        let (out, chain) = st.idx.encode_all(chain, out)?;
        st.idx.prune_nodes();
        let path = self.rows_path();
        write_atomic(&path, &out)?;
        st.file = OpenOptions::new().append(true).open(&path).map_err(io)?;
        st.lines = st.idx.log.len() as u64;
        st.len = out.len() as u64;
        st.chain = chain;
        Ok(())
    }

    fn save_meta(&self, st: &State) -> Result<(), Error> {
        let m = Meta {
            log: self.id.clone(),
            cursors: st.cursors.clone(),
            next: st.next,
        };
        Self::write_meta(&self.dir, &self.codec, &m)
    }
}

impl RowStore for FileRowStore {
    fn log_id(&self) -> String {
        self.id.clone()
    }

    fn get(&self, table: &str, key: &str) -> Option<Row> {
        let st = self.lock();
        st.idx.get(table, key).map(|(k, s)| s.row(k))
    }

    fn put(&self, row: Row) -> Result<u64, Error> {
        let seqs = self.put_many(vec![row])?;
        Ok(seqs[0])
    }

    fn put_many(&self, rows: Vec<Row>) -> Result<Vec<u64>, Error> {
        // Chuyển nội dung sang dạng gọn TRƯỚC khi khoá: nội dung không hợp lệ ⇒ không ghi gì.
        let raws = rows
            .iter()
            .map(|r| r.value.as_ref().map(to_raw).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        let mut st = self.lock();
        // Mã hoá cả lô trên bản sao mắt xích; chỉ nhận mắt xích mới khi cả lô đã ghi bền vững.
        let mut chain = st.chain.clone();
        let mut bytes = Vec::new();
        let mut seqs = Vec::with_capacity(rows.len());
        for (i, (row, raw)) in rows.iter().zip(&raws).enumerate() {
            let seq = st.next + 1 + i as u64;
            let line = LineOut {
                seq,
                row: RowOut {
                    table: &row.table,
                    key: &row.key,
                    hlc: HlcOut {
                        ms: row.hlc.ms,
                        c: row.hlc.c,
                        node: &row.hlc.node,
                    },
                    value: raw.as_deref(),
                },
            };
            let (b, next) = encode(chain.as_ref(), &line)?;
            bytes.extend_from_slice(&b);
            if let (Some(c), Some(n)) = (chain.as_mut(), next) {
                c.commit(n);
            }
            seqs.push(seq);
        }
        if seqs.is_empty() {
            return Ok(seqs);
        }
        let written = st.file.write_all(&bytes).and_then(|()| st.file.sync_data());
        if let Err(e) = written {
            // Không để bản ghi dở nằm giữa nhật ký (bản ghi sau sẽ nối vào sau nó ⇒ mở lại báo hỏng).
            let _ = st.file.set_len(st.len);
            return Err(io(e));
        }
        st.len += bytes.len() as u64;
        st.chain = chain;
        for ((seq, row), raw) in seqs.iter().copied().zip(rows).zip(raws) {
            st.next = seq;
            st.lines += 1;
            st.idx.insert(seq, row.table, row.key, row.hlc, raw);
        }
        Ok(seqs)
    }

    fn changes_after(&self, after: u64, limit: usize) -> Vec<(u64, Row)> {
        let st = self.lock();
        st.idx
            .log
            .range(after.saturating_add(1)..)
            .take(limit)
            .map(|(s, k)| (*s, st.idx.rows[k].row(k)))
            .collect()
    }

    fn max_hlc(&self) -> Option<Hlc> {
        let st = self.lock();
        st.idx
            .rows
            .values()
            .max_by(|a, b| (a.ms, a.c, &*a.node).cmp(&(b.ms, b.c, &*b.node)))
            .map(Slot::hlc)
    }

    fn cursor(&self, peer: &str) -> Option<Cursor> {
        self.lock().cursors.get(peer).cloned()
    }

    fn set_cursor(&self, peer: &str, cursor: Cursor) -> Result<(), Error> {
        let mut st = self.lock();
        st.cursors.insert(peer.to_owned(), cursor);
        self.save_meta(&st)
    }

    fn purge_tombstones(&self, before_ms: u64) -> Result<usize, Error> {
        let mut st = self.lock();
        let dead: Vec<Key> = st
            .idx
            .rows
            .iter()
            .filter(|(_, s)| s.value.is_none() && s.ms < before_ms)
            .map(|(k, _)| k.clone())
            .collect();
        if dead.is_empty() {
            return Ok(0);
        }
        for k in &dead {
            st.idx.remove(k);
        }
        // Bia mộ đã xoá phải biến mất khỏi đĩa ⇒ viết gọn ngay.
        self.compact(&mut st)?;
        Ok(dead.len())
    }
}

/// Kho thiết bị đã ghép đôi trên đĩa (`devices.json`, kho mã hoá: `devices.tlk`).
#[derive(Debug)]
pub struct FileDeviceStore {
    path: PathBuf,
    codec: Codec,
    mem: Mutex<DeviceState>,
}

impl FileDeviceStore {
    /// Mở (hoặc tạo) kho RÕ trong thư mục `dir`. Thư mục đã là kho mã hoá ⇒ [`Error::StorageKeyRequired`].
    pub fn open(dir: &Path) -> Result<Self, Error> {
        vault::refuse_if_vault(dir)?;
        Self::open_with(dir, Codec::Plain)
    }

    /// Mở (hoặc tạo) kho mã hoá: sửa, chèn vân tay hay tráo tệp ⇒ [`Error::Corrupt`].
    pub(crate) fn open_sealed(dir: &Path, v: Arc<Vault>) -> Result<Self, Error> {
        Self::open_with(dir, Codec::Sealed(v))
    }

    fn open_with(dir: &Path, codec: Codec) -> Result<Self, Error> {
        fs::create_dir_all(dir).map_err(io)?;
        let (path, bytes) = match &codec {
            Codec::Plain => {
                let path = dir.join(DEVICES);
                let b = match fs::read(&path) {
                    Ok(b) => Some(Zeroizing::new(b)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => return Err(io(e)),
                };
                (path, b)
            }
            Codec::Sealed(v) => {
                let path = dir.join(DEVICES_SEALED);
                let b = v.read_small(&path, DEVICES_SEALED, DEVICES_SEALED)?;
                (path, b)
            }
        };
        let state = match bytes {
            Some(b) => DeviceState::from_json(&b)?,
            None => DeviceState::default(),
        };
        Ok(Self {
            path,
            codec,
            mem: Mutex::new(state),
        })
    }

    fn save(&self, st: &DeviceState) -> Result<(), Error> {
        let b = st.to_json()?;
        match &self.codec {
            Codec::Plain => write_atomic(&self.path, &b),
            Codec::Sealed(v) => v.write_small(&self.path, DEVICES_SEALED, &b),
        }
    }

    /// Sửa trên bản sao, ghi bền vững MỘT lần, rồi mới thay bản trong bộ nhớ. `f` trả `false` ⇒ không ghi.
    fn update(&self, f: impl FnOnce(&mut DeviceState) -> bool) -> Result<bool, Error> {
        let mut m = self.mem.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = m.clone();
        if !f(&mut next) {
            return Ok(false);
        }
        self.save(&next)?;
        *m = next;
        Ok(true)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, DeviceState> {
        self.mem.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl DeviceStore for FileDeviceStore {
    fn list(&self) -> Vec<PairedDevice> {
        self.state().devices.values().cloned().collect()
    }

    fn get(&self, fingerprint: &str) -> Option<PairedDevice> {
        self.state().devices.get(fingerprint).cloned()
    }

    fn upsert(&self, device: PairedDevice) -> Result<(), Error> {
        self.update(|st| {
            st.upsert(device);
            true
        })
        .map(|_| ())
    }

    fn remove(&self, fingerprint: &str) -> Result<bool, Error> {
        let now = crate::devices::unix_now();
        self.update(|st| st.remove(fingerprint, now))
    }

    fn retired(&self) -> Vec<RetiredDevice> {
        self.state().retired.clone()
    }

    fn is_retired(&self, fingerprint: &str) -> bool {
        self.state().is_retired(fingerprint)
    }

    fn replace(&self, old: &str, new: &str, now: u64) -> Result<bool, Error> {
        self.update(|st| st.replace(old, new, now))
    }
}

/// Tài liệu Automerge theo mã.
pub(crate) type Docs = BTreeMap<String, AutoCommit>;

/// Thư mục tài liệu Automerge `docs/`: rõ `<hex mã>.automerge`, kho mã hoá `<BLAKE3 có khoá của mã>.tlk` (bản rõ =
/// độ dài mã u32 LE ‖ mã ‖ bản lưu Automerge; ADR-0007 mục 5).
#[derive(Debug, Clone)]
pub(crate) struct DocStore {
    dir: PathBuf,
    codec: Codec,
}

impl DocStore {
    pub(crate) fn plain(dir: PathBuf) -> Self {
        Self {
            dir,
            codec: Codec::Plain,
        }
    }

    pub(crate) fn sealed(dir: PathBuf, v: Arc<Vault>) -> Self {
        Self {
            dir,
            codec: Codec::Sealed(v),
        }
    }

    fn sealed_name(v: &Vault, id: &str) -> String {
        format!(
            "{}.{}",
            v.name_hex("doc:", id.as_bytes()),
            vault::SEALED_EXT
        )
    }

    fn path(&self, id: &str) -> (PathBuf, String) {
        let name = match &self.codec {
            Codec::Plain => format!("{}.automerge", hex(id.as_bytes())),
            Codec::Sealed(v) => Self::sealed_name(v, id),
        };
        (self.dir.join(&name), format!("docs/{name}"))
    }

    /// Ghi bản lưu của tài liệu `id` (nguyên tử).
    pub(crate) fn save(&self, id: &str, bytes: &[u8]) -> Result<(), Error> {
        let (path, logical) = self.path(id);
        match &self.codec {
            Codec::Plain => write_atomic(&path, bytes),
            Codec::Sealed(v) => {
                let mut pt = Zeroizing::new(Vec::with_capacity(4 + id.len() + bytes.len()));
                let n = u32::try_from(id.len()).map_err(|_| Error::InvalidInput("mã tài liệu"))?;
                pt.extend_from_slice(&n.to_le_bytes());
                pt.extend_from_slice(id.as_bytes());
                pt.extend_from_slice(bytes);
                v.write_small(&path, &logical, &pt)
            }
        }
    }

    /// Đọc mọi tài liệu.
    pub(crate) fn load_all(&self) -> Result<Docs, Error> {
        let mut docs = Docs::new();
        for ent in fs::read_dir(&self.dir).map_err(io)? {
            let p = ent.map_err(io)?.path();
            let (Some(stem), Some(ext)) = (
                p.file_stem().and_then(|s| s.to_str()),
                p.extension().and_then(|s| s.to_str()),
            ) else {
                continue;
            };
            let (id, bytes) = match &self.codec {
                Codec::Plain if ext == "automerge" => {
                    let Some(id) = unhex(stem) else { continue };
                    (id, Zeroizing::new(fs::read(&p).map_err(io)?))
                }
                Codec::Sealed(v) if ext == vault::SEALED_EXT => {
                    let name = format!("{stem}.{ext}");
                    let pt = v
                        .read_small(&p, &format!("docs/{name}"), "docs/*.tlk")?
                        .ok_or(Error::Corrupt("docs/*.tlk"))?;
                    let (id, rest) = split_doc(&pt).ok_or(Error::Corrupt("docs/*.tlk"))?;
                    // Tên tệp phải đúng là tên của mã bên trong (chống tráo/chép đè tệp khác tên).
                    if Self::sealed_name(v, &id) != name {
                        return Err(Error::Corrupt("docs/*.tlk"));
                    }
                    (id, Zeroizing::new(rest.to_vec()))
                }
                _ => continue,
            };
            let doc = AutoCommit::load(&bytes).map_err(|_| Error::Corrupt("tài liệu Automerge"))?;
            docs.insert(id, doc);
        }
        Ok(docs)
    }
}

fn split_doc(pt: &[u8]) -> Option<(String, &[u8])> {
    let n = u32::from_le_bytes(pt.get(..4)?.try_into().ok()?) as usize;
    let id = pt.get(4..4usize.checked_add(n)?)?;
    Some((String::from_utf8(id.to_vec()).ok()?, &pt[4 + n..]))
}

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn unhex(s: &str) -> Option<String> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

fn remove_if_exists(p: &Path) -> Result<(), Error> {
    match fs::remove_file(p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(e)),
    }
}

/// Chuyển `devices.json`, `rows.jsonl` + `rows-meta.json` (khi `rows`), `docs/*.automerge` sang kho mã hoá (ADR-0007
/// mục 7): mỗi phần ghi bản mã nguyên tử RỒI mới xoá bản rõ; bản rõ còn ⇒ chuyển lại phần đó. Chạy lại bao nhiêu lần
/// cũng ra cùng kết quả, tắt giữa chừng không mất dữ liệu. Tệp khối chuyển ở `node` (cần đọc theo khối).
pub(crate) fn migrate_plain(dir: &Path, v: &Arc<Vault>, rows: bool) -> Result<(), Error> {
    // Tệp tạm rõ của lần ghi nguyên tử dở dang (bản đầy đủ vẫn còn hoặc đã chuyển).
    for n in [DEVICES, META, ROWS] {
        remove_if_exists(&dir.join(format!("{n}.tmp")))?;
    }
    let devices = dir.join(DEVICES);
    if devices.exists() {
        let plain = FileDeviceStore::open_with(dir, Codec::Plain)?;
        let sealed = FileDeviceStore::open_with(dir, Codec::Sealed(v.clone()))?;
        sealed.save(&plain.mem.lock().unwrap_or_else(|e| e.into_inner()))?;
        remove_if_exists(&devices)?;
        sync_dir(dir);
    }

    let (rows_plain, meta_plain) = (dir.join(ROWS), dir.join(META));
    if rows && (rows_plain.exists() || meta_plain.exists()) {
        if rows_plain.exists() || !dir.join(ROWS_SEALED).exists() {
            let sealed_codec = Codec::Sealed(v.clone());
            // Meta rõ đã xoá (lần chuyển trước) mà nhật ký rõ còn ⇒ giữ mã nhật ký + con trỏ của meta mã hoá đã ghi.
            let prior = if meta_plain.exists() {
                None
            } else {
                FileRowStore::load_meta(dir, &sealed_codec)?
            };
            let plain = FileRowStore::open_with(dir, Codec::Plain)?;
            let st = plain.lock();
            let (head, chain) = v.log_new()?;
            let (out, _) = st.idx.encode_all(Some(chain), head)?;
            let meta = match prior {
                Some(m) => Meta {
                    next: m.next.max(st.next),
                    ..m
                },
                None => Meta {
                    log: plain.id.clone(),
                    cursors: st.cursors.clone(),
                    next: st.next,
                },
            };
            FileRowStore::write_meta(dir, &sealed_codec, &meta)?;
            write_atomic(&dir.join(ROWS_SEALED), &out)?;
            drop(st);
            drop(plain);
        }
        remove_if_exists(&rows_plain)?;
        sync_dir(dir);
        remove_if_exists(&meta_plain)?;
        sync_dir(dir);
    }

    let docs_dir = dir.join("docs");
    if docs_dir.is_dir() {
        let sealed = DocStore::sealed(docs_dir.clone(), v.clone());
        for ent in fs::read_dir(&docs_dir).map_err(io)? {
            let p = ent.map_err(io)?.path();
            let (Some(stem), Some("automerge")) = (
                p.file_stem().and_then(|s| s.to_str()),
                p.extension().and_then(|s| s.to_str()),
            ) else {
                // Tệp tạm rõ của lần ghi dở (`*.automerge.tmp`) - bản đầy đủ vẫn còn hoặc đã chuyển.
                if p.extension().and_then(|s| s.to_str()) == Some("tmp")
                    && p.to_string_lossy().ends_with(".automerge.tmp")
                {
                    remove_if_exists(&p)?;
                }
                continue;
            };
            let Some(id) = unhex(stem) else { continue };
            let bytes = Zeroizing::new(fs::read(&p).map_err(io)?);
            AutoCommit::load(&bytes).map_err(|_| Error::Corrupt("tài liệu Automerge"))?;
            sealed.save(&id, &bytes)?;
            remove_if_exists(&p)?;
        }
        sync_dir(&docs_dir);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::table::Replica;
    use serde_json::json;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("tsulink-store-{name}-{}", random_hex16().unwrap()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn hang(table: &str, key: &str, ms: u64, node: &str, value: Option<serde_json::Value>) -> Row {
        Row {
            table: table.into(),
            key: key.into(),
            hlc: Hlc {
                ms,
                c: 7,
                node: node.into(),
            },
            value,
        }
    }

    /// Chỉ mục gọn (N4 mốc 3) ghi đúng khuôn dòng cũ từng byte: khuôn đĩa không đổi.
    #[test]
    fn dong_ghi_trung_khuon_cu() {
        #[derive(Serialize)]
        struct Cu {
            seq: u64,
            row: Row,
        }
        for v in [
            Some(
                json!({"so_tien": 1000, "ghi_chu": "khoản \"chi\" \u{1F600}", "lo": [1.5, null, {"a": true}]}),
            ),
            Some(json!(null)),
            None,
        ] {
            let row = hang("chi", "k\n1", 42, "ab:cd", v);
            let raw = row.value.as_ref().map(|v| to_raw(v).unwrap());
            let moi = LineOut {
                seq: 9,
                row: RowOut {
                    table: &row.table,
                    key: &row.key,
                    hlc: HlcOut {
                        ms: row.hlc.ms,
                        c: row.hlc.c,
                        node: &row.hlc.node,
                    },
                    value: raw.as_deref(),
                },
            };
            let moi = serde_json::to_vec(&moi).unwrap();
            assert_eq!(moi, serde_json::to_vec(&Cu { seq: 9, row }).unwrap());
        }
    }

    /// Nội dung lồng quá sâu bị từ chối khi ghi (mã cũ ghi được rồi mở lại kho báo hỏng); kho vẫn dùng tiếp được.
    #[test]
    fn noi_dung_long_qua_sau_bi_tu_choi() {
        let d = tmp("sau");
        let long = |n: usize| {
            let mut v = json!(1);
            for _ in 0..n {
                v = json!([v]);
            }
            v
        };
        {
            let s = FileRowStore::open(&d).unwrap();
            s.put(hang("t", "vua", 1, "n", Some(long(MAX_JSON_DEPTH))))
                .unwrap();
            let e = s
                .put_many(vec![
                    hang("t", "a", 2, "n", Some(json!(1))),
                    hang("t", "b", 3, "n", Some(json!({"x": long(MAX_JSON_DEPTH)}))),
                ])
                .unwrap_err();
            assert!(matches!(e, Error::InvalidInput(_)), "{e:?}");
            assert!(s.get("t", "a").is_none(), "lỗi ⇒ không ghi phần nào của lô");
        }
        let s = FileRowStore::open(&d).unwrap();
        let row = s.get("t", "vua").unwrap();
        assert_eq!(row.value, Some(long(MAX_JSON_DEPTH)));
        // Nội dung sâu nhất được nhận vẫn đọc lại được khi nằm trong khung đồng bộ.
        let khung = serde_json::to_vec(&json!({"t": "rows", "rows": [[1, row]]})).unwrap();
        serde_json::from_slice::<serde_json::Value>(&khung).unwrap();
        assert_eq!(s.changes_after(0, 10).len(), 1);
        fs::remove_dir_all(&d).unwrap();
    }

    /// Nội dung đọc lại đúng như đã ghi (số thực từng bit, số nguyên biên), trước và sau khi mở lại, kho rõ và mã hoá.
    #[test]
    fn noi_dung_doc_lai_dung_tung_bit() {
        let v = json!({"f": 0.1 + 0.2, "nho": 5e-324, "lon": 1.7976931348623157e308, "u": u64::MAX, "i": i64::MIN,
                       "s": "Tiếng Việt", "o": {"z": [], "a": {}}});
        let d = tmp("bit");
        let key = vault::StorageKey::generate().unwrap();
        for ma_hoa in [false, true] {
            let mo = || {
                if ma_hoa {
                    let dir = d.join("kin");
                    let v = Vault::open_or_create(&dir, &key).unwrap().0;
                    FileRowStore::open_sealed(&dir, v).unwrap()
                } else {
                    FileRowStore::open(&d.join("ro")).unwrap()
                }
            };
            {
                let s = mo();
                s.put(hang("t", "k", 1, "n", Some(v.clone()))).unwrap();
                assert_eq!(s.get("t", "k").unwrap().value.as_ref(), Some(&v));
            }
            let s = mo();
            assert_eq!(s.get("t", "k").unwrap().value.as_ref(), Some(&v));
            assert_eq!(s.changes_after(0, 1)[0].1.value.as_ref(), Some(&v));
        }
        fs::remove_dir_all(&d).unwrap();
    }

    /// Vân tay HLC dùng chung giữa các phiên bản; bản không còn mốc nào dùng được dọn khi viết gọn.
    #[test]
    fn van_tay_dung_chung_va_duoc_don() {
        let d = tmp("vt");
        let s = FileRowStore::open(&d).unwrap();
        s.put_many(
            (0..50)
                .map(|i| hang("t", &format!("{i}"), 10, "may-a", Some(json!(i))))
                .collect(),
        )
        .unwrap();
        s.put(hang("t", "xoa", 10, "may-b", None)).unwrap();
        assert_eq!(s.lock().idx.nodes.len(), 2);
        assert_eq!(s.purge_tombstones(11).unwrap(), 1);
        let st = s.lock();
        assert_eq!(st.idx.nodes.len(), 1);
        assert_eq!(Arc::strong_count(st.idx.nodes.iter().next().unwrap()), 51);
        drop(st);
        assert_eq!(s.max_hlc().unwrap().node, "may-a");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn mo_lai_giu_ban_ghi_seq_con_tro_va_ma_nhat_ky() {
        let d = tmp("mo-lai");
        let (id, hlc) = {
            let r = Replica::new("A", FileRowStore::open(&d).unwrap());
            r.write("chi", "1", json!({"so_tien": 1}), 1000).unwrap();
            r.write("chi", "2", json!(2), 1001).unwrap();
            let h = r.write("chi", "1", json!({"so_tien": 5}), 1002).unwrap();
            r.delete("chi", "2", 1003).unwrap();
            r.store()
                .set_cursor(
                    "B",
                    Cursor {
                        log: "x".into(),
                        seq: 7,
                    },
                )
                .unwrap();
            (r.store().log_id(), h)
        };
        let s = FileRowStore::open(&d).unwrap();
        assert_eq!(s.log_id(), id);
        assert_eq!(
            s.cursor("B"),
            Some(Cursor {
                log: "x".into(),
                seq: 7
            })
        );
        let ch = s.changes_after(0, 100);
        assert_eq!(ch.iter().map(|(q, _)| *q).collect::<Vec<_>>(), vec![3, 4]);
        let r = Replica::new("A", s);
        assert_eq!(r.read("chi", "1"), Some(json!({"so_tien": 5})));
        assert_eq!(r.read("chi", "2"), None);
        // Đồng hồ tiếp nối mốc lớn nhất trên đĩa.
        let h2 = r.write("chi", "3", json!(3), 0).unwrap();
        assert!(h2 > hlc);
        assert_eq!(
            r.store().changes_after(4, 10)[0].0,
            5,
            "seq không bị dùng lại"
        );
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn dong_cuoi_do_dang_bi_cat_dong_hong_giua_bi_tu_choi() {
        let d = tmp("do-dang");
        {
            let r = Replica::new("A", FileRowStore::open(&d).unwrap());
            r.write("t", "a", json!(1), 10).unwrap();
            r.write("t", "b", json!(2), 11).unwrap();
        }
        let p = d.join(ROWS);
        let mut f = OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(b"{\"seq\":3,\"row\":{\"tab").unwrap();
        drop(f);
        let s = FileRowStore::open(&d).unwrap();
        assert_eq!(s.changes_after(0, 10).len(), 2);
        let r = Replica::new("A", s);
        r.write("t", "c", json!(3), 12).unwrap();
        drop(r);
        assert_eq!(
            FileRowStore::open(&d).unwrap().changes_after(0, 10).len(),
            3
        );

        let txt = fs::read_to_string(&p).unwrap();
        fs::write(&p, txt.replacen("\"seq\":1", "\"seq\":x", 1)).unwrap();
        assert_eq!(
            FileRowStore::open(&d).unwrap_err(),
            Error::Corrupt("rows.jsonl")
        );
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn viet_gon_va_xoa_bia_mo_tren_dia() {
        let d = tmp("gon");
        {
            let r = Replica::new("A", FileRowStore::open(&d).unwrap());
            for i in 0..1200u64 {
                r.write("t", "k", json!(i), 10 + i).unwrap();
            }
            r.delete("t", "x", 5).unwrap();
            // HLC đơn điệu ⇒ bia mộ mang mốc ~1210 ms dù ghi "lúc 5".
            let now = crate::sync::table::TOMBSTONE_TTL_MS + 5_000;
            assert_eq!(r.purge_tombstones(now).unwrap(), 1);
        }
        let txt = fs::read_to_string(d.join(ROWS)).unwrap();
        assert_eq!(txt.lines().count(), 1, "chỉ còn phiên bản sống");
        let s = FileRowStore::open(&d).unwrap();
        assert!(s.get("t", "x").is_none());
        assert_eq!(s.get("t", "k").unwrap().value, Some(json!(1199)));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn kho_thiet_bi_mo_lai_giu_danh_sach() {
        let d = tmp("tb");
        let dev = PairedDevice {
            fingerprint: "A".repeat(64),
            alias: "Máy A".into(),
            paired_at: 1,
            last_sync_at: 1,
            access: crate::devices::Access::ReadWrite,
        };
        {
            let s = FileDeviceStore::open(&d).unwrap();
            s.upsert(dev.clone()).unwrap();
            s.touch(&dev.fingerprint, 9).unwrap();
        }
        let s = FileDeviceStore::open(&d).unwrap();
        assert_eq!(s.get(&dev.fingerprint).unwrap().last_sync_at, 9);
        assert!(s.remove(&dev.fingerprint).unwrap());
        assert!(!s.remove(&dev.fingerprint).unwrap());
        assert!(FileDeviceStore::open(&d).unwrap().list().is_empty());
        fs::remove_dir_all(d).unwrap();
    }

    // ---- Kho mã hoá (ADR-0007) ----

    fn vault_in(d: &Path) -> (Arc<Vault>, vault::StorageKey) {
        let k = vault::StorageKey::generate().unwrap();
        (Vault::open_or_create(d, &k).unwrap().0, k)
    }

    fn dev(c: char) -> PairedDevice {
        PairedDevice {
            fingerprint: c.to_string().repeat(64),
            alias: format!("Máy {c}"),
            paired_at: 1,
            last_sync_at: 1,
            access: crate::devices::Access::ReadWrite,
        }
    }

    /// Lật một bit ở vị trí `at` (tính từ cuối nếu âm).
    fn flip(p: &Path, at: i64) {
        let mut b = fs::read(p).unwrap();
        let i = if at < 0 { b.len() as i64 + at } else { at } as usize;
        b[i] ^= 0x01;
        fs::write(p, b).unwrap();
    }

    /// Các bản ghi (độ dài u32 + phần thân) của nhật ký mã hoá, sau phần đầu.
    fn records(p: &Path) -> (Vec<u8>, Vec<Vec<u8>>) {
        let b = fs::read(p).unwrap();
        let (head, mut rest) = b.split_at(vault::LOG_HEAD_LEN);
        let mut out = Vec::new();
        while !rest.is_empty() {
            let n = 4 + 24 + u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
            out.push(rest[..n].to_vec());
            rest = &rest[n..];
        }
        (head.to_vec(), out)
    }

    #[test]
    fn ghi_ca_lo_mo_lai_du_ro_va_ma_hoa() {
        for ma_hoa in [false, true] {
            let d = tmp("ca-lo");
            let v = ma_hoa.then(|| vault_in(&d).0);
            let open = || match &v {
                Some(v) => FileRowStore::open_sealed(&d, v.clone()).unwrap(),
                None => FileRowStore::open(&d).unwrap(),
            };
            let row = |k: usize| Row {
                table: "t".into(),
                key: k.to_string(),
                hlc: Hlc {
                    ms: 100 + k as u64,
                    c: 0,
                    node: "A".into(),
                },
                value: Some(json!(k)),
            };
            {
                let s = open();
                s.put(row(0)).unwrap();
                assert_eq!(
                    s.put_many((1..300).map(row).collect()).unwrap(),
                    (2..=300).collect::<Vec<u64>>()
                );
                assert!(s.put_many(vec![]).unwrap().is_empty());
                // Lô có khoá lặp: phiên bản sau thay phiên bản trước, nhật ký chỉ giữ bản mới nhất.
                let mut r = row(5);
                r.value = Some(json!("sửa"));
                r.hlc.ms = 1000;
                assert_eq!(s.put_many(vec![row(5), r]).unwrap(), vec![301, 302]);
                s.put(row(301)).unwrap();
            }
            let s = open();
            let ch = s.changes_after(0, 1000);
            assert_eq!(ch.len(), 301, "300 khoá + khoá 301 (mã hoá: {ma_hoa})");
            assert_eq!(ch.last().unwrap().0, 303);
            assert_eq!(s.get("t", "5").unwrap().value, Some(json!("sửa")));
            fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn nhat_ky_ma_hoa_mo_lai_va_khong_lo_noi_dung() {
        let d = tmp("ma-mo-lai");
        let (v, _) = vault_in(&d);
        let id = {
            let r = Replica::new("A", FileRowStore::open_sealed(&d, v.clone()).unwrap());
            r.write("chi", "1", json!({"ghi_chu": "bí mật lương"}), 1000)
                .unwrap();
            r.write("chi", "2", json!(2), 1001).unwrap();
            r.store()
                .set_cursor(
                    "B",
                    Cursor {
                        log: "x".into(),
                        seq: 7,
                    },
                )
                .unwrap();
            r.store().log_id()
        };
        for name in [ROWS_SEALED, META_SEALED] {
            let b = fs::read(d.join(name)).unwrap();
            assert!(
                !b.windows(6).any(|w| w == b"\"chi\"," || w == b"x\",\"se"),
                "{name} lộ bản rõ"
            );
        }
        assert!(
            !String::from_utf8_lossy(&fs::read(d.join(ROWS_SEALED)).unwrap()).contains("lương")
        );
        assert!(!d.join(ROWS).exists() && !d.join(META).exists());
        let s = FileRowStore::open_sealed(&d, v.clone()).unwrap();
        assert_eq!(s.log_id(), id);
        assert_eq!(s.cursor("B").unwrap().seq, 7);
        assert_eq!(s.changes_after(0, 10).len(), 2);
        // Hàm không khoá bị chặn trên kho mã hoá.
        assert_eq!(
            FileRowStore::open(&d).unwrap_err(),
            Error::StorageKeyRequired
        );
        assert_eq!(
            FileDeviceStore::open(&d).unwrap_err(),
            Error::StorageKeyRequired
        );
        // Khoá khác ⇒ tệp đầu kho từ chối trước khi chạm nhật ký.
        let other = vault::StorageKey::generate().unwrap();
        assert_eq!(
            Vault::open_or_create(&d, &other).unwrap_err(),
            Error::StorageKey
        );
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn nhat_ky_ma_hoa_bat_sua_xoa_doi_cho_cat_duoi_do_dang() {
        let d = tmp("ma-sua");
        let (v, _) = vault_in(&d);
        {
            let r = Replica::new("A", FileRowStore::open_sealed(&d, v.clone()).unwrap());
            for i in 0..4u64 {
                r.write("t", &i.to_string(), json!(i), 10 + i).unwrap();
            }
        }
        let p = d.join(ROWS_SEALED);
        let orig = fs::read(&p).unwrap();
        let (head, recs) = records(&p);
        let build = |order: &[usize]| {
            let mut b = head.clone();
            for &i in order {
                b.extend_from_slice(&recs[i]);
            }
            b
        };
        let open = |bytes: &[u8]| {
            fs::write(&p, bytes).unwrap();
            FileRowStore::open_sealed(&d, v.clone()).map(|s| s.changes_after(0, 10).len())
        };
        assert_eq!(open(&build(&[0, 1, 2, 3])), Ok(4));
        assert_eq!(
            open(&build(&[0, 2, 3])),
            Err(Error::Corrupt(ROWS_SEALED)),
            "xoá giữa"
        );
        assert_eq!(
            open(&build(&[0, 2, 1, 3])),
            Err(Error::Corrupt(ROWS_SEALED)),
            "đổi chỗ"
        );
        assert_eq!(
            open(&build(&[0, 1, 1, 3])),
            Err(Error::Corrupt(ROWS_SEALED)),
            "lặp lại"
        );
        let mut b = orig.clone();
        b[vault::LOG_HEAD_LEN + 40] ^= 1;
        assert_eq!(open(&b), Err(Error::Corrupt(ROWS_SEALED)), "sửa một bit");
        let mut b = orig.clone();
        b[2] ^= 1;
        assert_eq!(open(&b), Err(Error::Corrupt(ROWS_SEALED)), "sửa đầu tệp");
        // Bản ghi cuối thiếu byte (mất điện) ⇒ cắt, ghi tiếp được, mở lại đủ.
        assert_eq!(open(&orig[..orig.len() - 5]), Ok(3));
        {
            let r = Replica::new("A", FileRowStore::open_sealed(&d, v.clone()).unwrap());
            r.write("t", "moi", json!(9), 100).unwrap();
        }
        assert_eq!(
            FileRowStore::open_sealed(&d, v.clone())
                .unwrap()
                .changes_after(0, 10)
                .len(),
            4
        );
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn viet_gon_xoa_bia_mo_khong_cap_lai_seq_ca_hai_kho() {
        for sealed in [false, true] {
            let d = tmp("seq");
            let v = sealed.then(|| vault_in(&d).0);
            let open = || match &v {
                Some(v) => FileRowStore::open_sealed(&d, v.clone()).unwrap(),
                None => FileRowStore::open(&d).unwrap(),
            };
            {
                let r = Replica::new("A", open());
                r.write("t", "a", json!(1), 10).unwrap();
                r.delete("t", "b", 11).unwrap(); // seq 2 - bia mộ mang seq lớn nhất
                let now = crate::sync::table::TOMBSTONE_TTL_MS + 5_000;
                assert_eq!(r.purge_tombstones(now).unwrap(), 1);
            }
            let r = Replica::new("A", open());
            r.write("t", "c", json!(3), 0).unwrap();
            assert_eq!(
                r.store().changes_after(1, 10)[0].0,
                3,
                "seq 2 đã cấp cho bia mộ - không cấp lại (kho mã hoá: {sealed})"
            );
            drop(r);
            {
                let s = open();
                for _ in 0..1100 {
                    s.put(s.get("t", "a").unwrap()).unwrap();
                }
            }
            let s = open();
            assert_eq!(s.changes_after(0, 10).len(), 2, "viết gọn giữ bản sống");
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// `LOCAL_SYNC.md` mục 10 (thay khoá): tắt giữa lúc chuyển ⇒ hoặc còn nguyên vân tay cũ, hoặc đã chuyển xong - cả kho rõ
    /// lẫn kho mã hoá. Tắt trước khi đổi tên = tệp `.tmp` dở/đủ nằm cạnh tệp cũ; ghi hỏng ⇒ bản trong bộ nhớ không đổi.
    #[test]
    fn tat_giua_luc_chuyen_thay_khoa_ca_hai_kho() {
        let (a, b) = ("A".repeat(64), "B".repeat(64));
        for sealed in [false, true] {
            let d = tmp("chuyen");
            let v = sealed.then(|| vault_in(&d).0);
            let open = || match &v {
                Some(v) => FileDeviceStore::open_sealed(&d, v.clone()).unwrap(),
                None => FileDeviceStore::open(&d).unwrap(),
            };
            let name = if sealed { DEVICES_SEALED } else { DEVICES };
            let p = d.join(name);
            let tmp_p = d.join(format!("{name}.tmp"));
            let mut ro = dev('A');
            ro.access = crate::devices::Access::ReadOnly;
            open().upsert(ro.clone()).unwrap();
            let before = fs::read(&p).unwrap();
            open().replace(&a, &b, 9).unwrap().then_some(()).unwrap();
            let after = fs::read(&p).unwrap();
            let old_state = |s: &FileDeviceStore| {
                s.get(&a) == Some(ro.clone()) && s.get(&b).is_none() && !s.is_retired(&a)
            };
            let new_state = |s: &FileDeviceStore| {
                s.get(&a).is_none()
                    && s.is_retired(&a)
                    && s.get(&b).is_some_and(|n| {
                        n.alias == ro.alias && n.paired_at == ro.paired_at && n.access == ro.access
                    })
            };
            // Tắt trước khi đổi tên: tệp tạm dở hoặc đủ ⇒ vẫn trạng thái cũ, và chuyển lại được.
            for cut in [0, after.len() / 2, after.len()] {
                fs::write(&p, &before).unwrap();
                fs::write(&tmp_p, &after[..cut]).unwrap();
                let s = open();
                assert!(old_state(&s), "cắt {cut} (kho mã hoá: {sealed})");
                assert!(s.replace(&a, &b, 9).unwrap());
                assert!(
                    new_state(&open()),
                    "chuyển lại sau tắt (kho mã hoá: {sealed})"
                );
                assert!(!tmp_p.exists());
            }
            // Tắt sau khi đổi tên ⇒ đã chuyển xong.
            fs::write(&p, &after).unwrap();
            assert!(new_state(&open()));
            // Ghi hỏng (không tạo được tệp tạm) ⇒ lỗi, bộ nhớ lẫn đĩa giữ trạng thái cũ.
            fs::write(&p, &before).unwrap();
            let s = open();
            fs::create_dir(&tmp_p).unwrap();
            assert!(s.replace(&a, &b, 9).is_err());
            assert!(
                old_state(&s),
                "bộ nhớ không đổi khi ghi hỏng (kho mã hoá: {sealed})"
            );
            fs::remove_dir(&tmp_p).unwrap();
            assert!(old_state(&open()));
            fs::remove_dir_all(&d).unwrap();
        }
    }

    #[test]
    fn danh_sach_thiet_bi_ma_hoa_bat_chen_van_tay_va_trao_tep() {
        let d = tmp("ma-tb");
        let (v, _) = vault_in(&d);
        {
            let s = FileDeviceStore::open_sealed(&d, v.clone()).unwrap();
            s.upsert(dev('A')).unwrap();
        }
        // Mở lại đủ, tệp không lộ vân tay.
        let s = FileDeviceStore::open_sealed(&d, v.clone()).unwrap();
        assert_eq!(s.list(), vec![dev('A')]);
        drop(s);
        let p = d.join(DEVICES_SEALED);
        assert!(!String::from_utf8_lossy(&fs::read(&p).unwrap()).contains(&"A".repeat(64)));
        let orig = fs::read(&p).unwrap();

        // Kẻ tấn công không có khoá: thay bằng JSON rõ có vân tay của nó, hay sửa một bit.
        fs::write(&p, serde_json::to_vec(&vec![dev('A'), dev('E')]).unwrap()).unwrap();
        assert_eq!(
            FileDeviceStore::open_sealed(&d, v.clone()).unwrap_err(),
            Error::Corrupt(DEVICES_SEALED)
        );
        fs::write(&p, &orig).unwrap();
        flip(&p, -3);
        assert_eq!(
            FileDeviceStore::open_sealed(&d, v.clone()).unwrap_err(),
            Error::Corrupt(DEVICES_SEALED)
        );
        // Tráo tệp mã hoá hợp lệ khác (cùng khoá) vào chỗ devices ⇒ AAD có tên ⇒ phát hiện.
        let r = FileRowStore::open_sealed(&d, v.clone()).unwrap();
        drop(r);
        fs::copy(d.join(META_SEALED), &p).unwrap();
        assert_eq!(
            FileDeviceStore::open_sealed(&d, v.clone()).unwrap_err(),
            Error::Corrupt(DEVICES_SEALED)
        );
        // Đặt devices.json rõ bên cạnh: kho mã hoá không đọc tệp rõ.
        fs::write(&p, &orig).unwrap();
        fs::write(
            d.join(DEVICES),
            serde_json::to_vec(&vec![dev('E')]).unwrap(),
        )
        .unwrap();
        assert_eq!(
            FileDeviceStore::open_sealed(&d, v.clone()).unwrap().list(),
            vec![dev('A')]
        );
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn tai_lieu_ma_hoa_bat_sua_va_trao() {
        let d = tmp("ma-doc");
        let (v, _) = vault_in(&d);
        let docs = d.join("docs");
        fs::create_dir_all(&docs).unwrap();
        let st = DocStore::sealed(docs.clone(), v.clone());
        let mut a = AutoCommit::new();
        let mut b = AutoCommit::new();
        {
            use automerge::transaction::Transactable;
            a.put(automerge::ROOT, "x", "bí mật").unwrap();
            b.put(automerge::ROOT, "x", "khác").unwrap();
        }
        st.save("so-tay", &a.save()).unwrap();
        st.save("nhat-ky", &b.save()).unwrap();
        let loaded = st.load_all().unwrap();
        assert_eq!(
            loaded.keys().cloned().collect::<Vec<_>>(),
            vec!["nhat-ky", "so-tay"]
        );
        let names: Vec<_> = fs::read_dir(&docs)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        for p in &names {
            let n = p.file_name().unwrap().to_string_lossy().into_owned();
            assert!(
                !n.contains(&hex(b"so-tay")) && n.ends_with(".tlk"),
                "tên lộ mã: {n}"
            );
            assert!(!String::from_utf8_lossy(&fs::read(p).unwrap()).contains("bí mật"));
        }
        // Tráo: chép tệp của tài liệu này đè lên tên tài liệu kia.
        let (pa, pb) = (&names[0], &names[1]);
        let keep = fs::read(pb).unwrap();
        fs::copy(pa, pb).unwrap();
        assert_eq!(st.load_all().unwrap_err(), Error::Corrupt("docs/*.tlk"));
        fs::write(pb, &keep).unwrap();
        flip(pb, -1);
        assert_eq!(st.load_all().unwrap_err(), Error::Corrupt("docs/*.tlk"));
        fs::remove_dir_all(d).unwrap();
    }

    /// Dựng kho rõ đủ bốn phần (trừ tệp khối - test ở `node`).
    fn plain_dir(d: &Path) {
        let r = Replica::new("A", FileRowStore::open(d).unwrap());
        r.write("chi", "1", json!({"ghi_chu": "lương tháng"}), 1000)
            .unwrap();
        r.write("chi", "2", json!(2), 1001).unwrap();
        r.delete("chi", "2", 1002).unwrap();
        r.store()
            .set_cursor(
                "B",
                Cursor {
                    log: "y".into(),
                    seq: 3,
                },
            )
            .unwrap();
        FileDeviceStore::open(d).unwrap().upsert(dev('A')).unwrap();
        let docs = d.join("docs");
        fs::create_dir_all(&docs).unwrap();
        let mut am = AutoCommit::new();
        {
            use automerge::transaction::Transactable;
            am.put(automerge::ROOT, "x", "ghi chú").unwrap();
        }
        DocStore::plain(docs).save("so-tay", &am.save()).unwrap();
    }

    fn check_sealed(d: &Path, v: &Arc<Vault>, log: &str) {
        let s = FileRowStore::open_sealed(d, v.clone()).unwrap();
        assert_eq!(s.log_id(), log);
        assert_eq!(s.cursor("B").unwrap().seq, 3);
        let ch = s.changes_after(0, 10);
        assert_eq!(ch.iter().map(|(q, _)| *q).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(ch[0].1.value, Some(json!({"ghi_chu": "lương tháng"})));
        assert_eq!(
            FileDeviceStore::open_sealed(d, v.clone()).unwrap().list(),
            vec![dev('A')]
        );
        let docs = DocStore::sealed(d.join("docs"), v.clone())
            .load_all()
            .unwrap();
        assert_eq!(docs.keys().cloned().collect::<Vec<_>>(), vec!["so-tay"]);
        for p in [ROWS, META, DEVICES] {
            assert!(!d.join(p).exists(), "{p} rõ còn sót");
        }
        for e in fs::read_dir(d.join("docs")).unwrap() {
            let n = e.unwrap().file_name().to_string_lossy().into_owned();
            assert!(n.ends_with(".tlk"), "docs/{n} rõ còn sót");
        }
    }

    #[test]
    fn chuyen_kho_ro_sang_ma_hoa_chiu_tat_giua_chung() {
        let d = tmp("chuyen");
        plain_dir(&d);
        let log = FileRowStore::open(&d).unwrap().log_id();
        let (v, _) = vault_in(&d);
        migrate_plain(&d, &v, true).unwrap();
        check_sealed(&d, &v, &log);
        // Chạy lại khi đã xong: không đổi gì.
        migrate_plain(&d, &v, true).unwrap();
        check_sealed(&d, &v, &log);
        fs::remove_dir_all(d).unwrap();

        // Tắt giữa chừng ở từng bước: bản mã đã ghi nhưng bản rõ chưa xoá (mọi tổ hợp), rồi chạy lại.
        for step in 0..4 {
            let d = tmp("chuyen-do");
            plain_dir(&d);
            let log = FileRowStore::open(&d).unwrap().log_id();
            let (v, _) = vault_in(&d);
            let keep: Vec<(PathBuf, Vec<u8>)> = [ROWS, META, DEVICES]
                .iter()
                .map(|n| d.join(n))
                .chain(
                    fs::read_dir(d.join("docs"))
                        .unwrap()
                        .map(|e| e.unwrap().path()),
                )
                .map(|p| {
                    let b = fs::read(&p).unwrap();
                    (p, b)
                })
                .collect();
            migrate_plain(&d, &v, true).unwrap();
            // Trả lại một phần bản rõ như thể chưa kịp xoá.
            for (i, (p, b)) in keep.iter().enumerate() {
                if i % 4 == step || step == 3 {
                    fs::write(p, b).unwrap();
                }
            }
            if step == 1 {
                // Tệp tạm rõ của lần ghi nguyên tử dở dang.
                fs::write(d.join("devices.json.tmp"), b"[]").unwrap();
            }
            migrate_plain(&d, &v, true).unwrap();
            check_sealed(&d, &v, &log);
            assert!(!d.join("devices.json.tmp").exists(), "tệp tạm rõ còn sót");
            fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn chuyen_kho_khong_dung_rows_khi_app_tu_cap_kho() {
        let d = tmp("chuyen-app");
        plain_dir(&d);
        let (v, _) = vault_in(&d);
        migrate_plain(&d, &v, false).unwrap();
        assert!(d.join(ROWS).exists() && !d.join(ROWS_SEALED).exists());
        assert!(!d.join(DEVICES).exists());
        fs::remove_dir_all(d).unwrap();
    }
}
