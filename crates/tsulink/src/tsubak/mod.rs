//! Sao lưu `.tsubak` (`LOCAL_SYNC.md` mục 9): dữ liệu định dạng mở (CSV/JSON + tệp gốc) đóng trong MỘT tệp zip do
//! người dùng chọn nơi lưu; mã hoá tuỳ chọn (mặc định BẬT cho dữ liệu D2+) bằng bộ mật mã `TS 01` của TsuDEV Sync cũ
//! (libsodium secretstream XChaCha20-Poly1305, Argon2id ≥ 64 MiB / 3 lượt, mật khẩu NFKC).
//!
//! Khuôn (ADR-0002):
//!
//! - **Không mã hoá**: zip gồm `tsubak.json` (bản kê) + các tệp dữ liệu ở đúng đường dẫn của chúng - mở được bằng mọi
//!   trình giải nén.
//! - **Có mã hoá**: zip ngoài gồm `tsubak.json` (chỉ phần công khai: định dạng, app, `encrypted`, tham số KDF) +
//!   `payload.ts01` = `TS 01` (loại `file`, không gian tên = app, id `tsubak`) của zip trong (khuôn không mã hoá ở trên).
//!
//! Bản kê ghi SHA-256 + kích thước từng tệp; nhập lại kiểm từng tệp ⇒ khớp từng byte hoặc lỗi rõ ràng.
//! Nhập chống zip bom và đường dẫn thoát thư mục; sai mật khẩu ⇒ [`Error::WrongPassword`], không trả dữ liệu dở.

// Chép nguyên từ tsusync để giữ vector: vài mục (bản ghi `rec`, hằng ngữ cảnh) chỉ dùng trong test vector.
#[allow(dead_code)]
mod crypto;
#[cfg(test)]
mod crypto_vectors;

use crate::Error;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Cursor, Read, Write};
use zeroize::Zeroizing;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Giá trị trường `format` của bản kê.
pub const FORMAT: &str = "tsubak";
/// Phiên bản khuôn `.tsubak`.
pub const VERSION: u32 = 1;
/// Tên bản kê trong zip.
pub const MANIFEST: &str = "tsubak.json";
/// Tên phần bản mã trong zip ngoài khi có mã hoá.
pub const PAYLOAD: &str = "payload.ts01";
/// Trần số tệp khi nhập (chống zip bom).
pub const MAX_ENTRIES: usize = 100_000;
/// Trần tổng dung lượng sau giải nén khi nhập: 2 GiB (bản 1 xử lý trong bộ nhớ).
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Độ dài tối thiểu của mật khẩu sao lưu (ký tự sau NFKC).
pub const MIN_PASSWORD_LENGTH: usize = crypto::MIN_PASSWORD_LENGTH;

/// Loại lỗi `.tsubak` (mang trong [`Error::Backup`]). Mã [`Fault::code`] ỔN ĐỊNH cho ràng buộc (C ABI
/// `tsulink_last_error_detail`, Dart `TsubakException`, .NET) - chỉ THÊM, không đổi mã đã phát hành. Sai/thiếu mật
/// khẩu và mật khẩu quá ngắn là lỗi riêng [`Error::WrongPassword`], [`Error::WeakPassword`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Fault {
    /// Không phải `.tsubak` (không phải zip, thiếu bản kê, `format` khác).
    NotTsubak,
    /// `.tsubak` của phiên bản khuôn khác (app cũ mở tệp của app mới hơn).
    UnsupportedVersion,
    /// Bản sao lưu của ứng dụng khác.
    WrongApp,
    /// Đường dẫn tệp không an toàn (thoát thư mục, tuyệt đối, ký tự điều khiển, tên dành riêng).
    UnsafePath,
    /// Quá trần số tệp hoặc dung lượng (chống zip bom).
    TooLarge,
    /// Tệp hỏng hoặc bị sửa: sai SHA-256/kích thước, thiếu/thừa tệp so với bản kê, bản mã không xác thực được.
    ChecksumMismatch,
    /// Bản kê hỏng hoặc khuôn bên trong không hợp lệ.
    Corrupt,
    /// Hai tệp trùng đường dẫn.
    DuplicatePath,
    /// Đường dẫn lưu/thư mục đích không dùng được (thư mục đích đã có, thiếu tên tệp).
    Destination,
}

impl Fault {
    /// Mã ổn định (> 0).
    pub fn code(self) -> i32 {
        match self {
            Fault::NotTsubak => 1,
            Fault::UnsupportedVersion => 2,
            Fault::WrongApp => 3,
            Fault::UnsafePath => 4,
            Fault::TooLarge => 5,
            Fault::ChecksumMismatch => 6,
            Fault::Corrupt => 7,
            Fault::DuplicatePath => 8,
            Fault::Destination => 9,
        }
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Fault::NotTsubak => "tệp không phải .tsubak hoặc đã hỏng",
            Fault::UnsupportedVersion => "tệp .tsubak của phiên bản mới hơn - cần cập nhật app",
            Fault::WrongApp => "bản sao lưu của ứng dụng khác",
            Fault::UnsafePath => "đường dẫn tệp không an toàn",
            Fault::TooLarge => "tệp sao lưu quá lớn hoặc quá nhiều tệp",
            Fault::ChecksumMismatch => "tệp bị hỏng hoặc bị sửa",
            Fault::Corrupt => "bản kê hỏng",
            Fault::DuplicatePath => "tệp trùng tên",
            Fault::Destination => "nơi lưu không dùng được",
        })
    }
}

/// Một tệp trong bản sao lưu.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    /// Đường dẫn tương đối, phân cách `/` (vd `data/thu-chi.csv`, `files/hoa-don/1.jpg`).
    pub path: String,
    /// Nội dung.
    pub data: Vec<u8>,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Không in nội dung người dùng.
        f.debug_struct("Entry")
            .field("path", &self.path)
            .field("len", &self.data.len())
            .finish()
    }
}

/// Mô tả một tệp trong bản kê.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryInfo {
    /// Đường dẫn.
    pub path: String,
    /// Kích thước (byte).
    pub size: u64,
    /// SHA-256 hex chữ thường.
    pub sha256: String,
}

/// Bản kê đầy đủ (trong zip không mã hoá, hoặc trong zip bên trong bản mã).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Luôn [`FORMAT`].
    pub format: String,
    /// Luôn [`VERSION`].
    pub v: u32,
    /// Mã sản phẩm.
    pub app: String,
    /// Phiên bản lược đồ dữ liệu của app (L5: khác ⇒ app quyết chuyển đổi hay từ chối).
    pub schema_version: u32,
    /// Thời điểm tạo (giây Unix).
    pub created_at: u64,
    /// `false` ở bản kê trong; [`write_file`] trả `true` khi tệp vừa ghi có mã hoá.
    pub encrypted: bool,
    /// Danh sách tệp.
    pub entries: Vec<EntryInfo>,
}

/// Bản kê công khai của zip ngoài khi có mã hoá (không lộ tên/số tệp).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct OuterManifest {
    format: String,
    v: u32,
    app: String,
    encrypted: bool,
    kdf: serde_json::Value,
}

/// Thông tin đọc được TRƯỚC khi hỏi mật khẩu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// Mã sản phẩm đã tạo bản sao lưu.
    pub app: String,
    /// Có cần mật khẩu không.
    pub encrypted: bool,
    /// Phiên bản lược đồ - chỉ đọc được khi KHÔNG mã hoá (bản mã giấu bản kê trong), `None` khi có mã hoá.
    pub schema_version: Option<u32>,
}

/// Bản sao lưu đã mở.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// Bản kê.
    pub manifest: Manifest,
    /// Các tệp (đã kiểm SHA-256 + kích thước).
    pub entries: Vec<Entry>,
}

/// Các tệp của một zip: (tên, nội dung).
type Files = Vec<(String, Vec<u8>)>;

fn bad(f: Fault) -> Error {
    Error::Backup(f)
}

fn sha256_hex(data: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(data)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Đường dẫn an toàn: tương đối, `/`, không `..`/`.`/rỗng, không `\`, không ký tự điều khiển, không trùng tên
/// dành riêng, ≤ 512 byte.
fn valid_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 512
        && p != MANIFEST
        && p != PAYLOAD
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.chars().any(char::is_control)
        && !(p.len() >= 2 && p.as_bytes()[1] == b':')
        && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

fn valid_app(app: &str) -> bool {
    (1..=64).contains(&app.len())
        && app
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn zip_err(_: zip::result::ZipError) -> Error {
    bad(Fault::NotTsubak)
}

fn io_err(e: std::io::Error) -> Error {
    Error::Io(e.kind())
}

fn opts() -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o600)
        .last_modified_time(zip::DateTime::default())
}

fn write_zip(files: &[(&str, &[u8])]) -> Result<Vec<u8>, Error> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in files {
        w.start_file(*name, opts()).map_err(zip_err)?;
        w.write_all(data).map_err(io_err)?;
    }
    Ok(w.finish().map_err(zip_err)?.into_inner())
}

/// Đọc mọi tệp của zip với trần chống zip bom. Trả (tên, nội dung) theo thứ tự trong zip.
fn read_zip(bytes: &[u8]) -> Result<Files, Error> {
    let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(zip_err)?;
    if z.len() > MAX_ENTRIES + 1 {
        return Err(bad(Fault::TooLarge));
    }
    let mut total = 0u64;
    let mut out = Vec::with_capacity(z.len());
    let mut seen = BTreeSet::new();
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(zip_err)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().map_err(zip_err)?.into_owned();
        if f.enclosed_name().is_none()
            || (name != MANIFEST && name != PAYLOAD && !valid_path(&name))
        {
            return Err(bad(Fault::UnsafePath));
        }
        if !seen.insert(name.clone()) {
            return Err(bad(Fault::DuplicatePath));
        }
        let mut data = Vec::new();
        // Đọc tối đa phần còn lại của trần + 1 byte: không tin kích thước khai trong zip.
        let limit = MAX_TOTAL_BYTES - total + 1;
        // Zip đã nằm trọn trong bộ nhớ: lỗi đọc ở đây là nội dung hỏng (deflate/CRC sai), không phải lỗi đĩa.
        f.take(limit)
            .read_to_end(&mut data)
            .map_err(|_| bad(Fault::Corrupt))?;
        total += data.len() as u64;
        if total > MAX_TOTAL_BYTES {
            return Err(bad(Fault::TooLarge));
        }
        out.push((name, data));
    }
    Ok(out)
}

fn take(files: &mut Files, name: &str) -> Option<Vec<u8>> {
    let i = files.iter().position(|(n, _)| n == name)?;
    Some(files.remove(i).1)
}

fn plain_zip(manifest: &Manifest, entries: &[Entry]) -> Result<Vec<u8>, Error> {
    let m = serde_json::to_vec_pretty(manifest).map_err(|_| bad(Fault::Corrupt))?;
    let mut files: Vec<(&str, &[u8])> = vec![(MANIFEST, &m)];
    files.extend(entries.iter().map(|e| (e.path.as_str(), e.data.as_slice())));
    write_zip(&files)
}

fn manifest_of(app: &str, schema_version: u32, entries: &[Entry], now: u64) -> Manifest {
    Manifest {
        format: FORMAT.into(),
        v: VERSION,
        app: app.into(),
        schema_version,
        created_at: now,
        encrypted: false,
        entries: entries
            .iter()
            .map(|e| EntryInfo {
                path: e.path.clone(),
                size: e.data.len() as u64,
                sha256: sha256_hex(&e.data),
            })
            .collect(),
    }
}

/// Tạo `.tsubak`. `password` = `None` ⇒ không mã hoá (chỉ dùng khi người dùng chủ động tắt, hoặc dữ liệu D1).
pub fn export(
    app: &str,
    schema_version: u32,
    entries: &[Entry],
    password: Option<&str>,
    now: u64,
) -> Result<Vec<u8>, Error> {
    export_with_cost(
        app,
        schema_version,
        entries,
        password,
        now,
        crypto::KDF_DEFAULT,
    )
}

fn export_with_cost(
    app: &str,
    schema_version: u32,
    entries: &[Entry],
    password: Option<&str>,
    now: u64,
    cost: crypto::KdfCost,
) -> Result<Vec<u8>, Error> {
    if !valid_app(app) {
        return Err(Error::Malformed("app"));
    }
    if entries.len() > MAX_ENTRIES {
        return Err(bad(Fault::TooLarge));
    }
    let mut seen = BTreeSet::new();
    let mut total = 0u64;
    for e in entries {
        if !valid_path(&e.path) {
            return Err(bad(Fault::UnsafePath));
        }
        if !seen.insert(e.path.as_str()) {
            return Err(bad(Fault::DuplicatePath));
        }
        total += e.data.len() as u64;
    }
    if total > MAX_TOTAL_BYTES {
        return Err(bad(Fault::TooLarge));
    }
    let manifest = manifest_of(app, schema_version, entries, now);
    let inner = Zeroizing::new(plain_zip(&manifest, entries)?);
    let Some(pw) = password else {
        return Ok(inner.to_vec());
    };
    let keys = crypto::create_keys(pw, Some(cost)).map_err(map_crypto)?;
    let ct = crypto::encrypt(&keys.data_key, &payload_ctx(app), &inner).map_err(map_crypto)?;
    let outer = OuterManifest {
        format: FORMAT.into(),
        v: VERSION,
        app: app.into(),
        encrypted: true,
        kdf: keys.params.to_json(),
    };
    let m = serde_json::to_vec_pretty(&outer).map_err(|_| bad(Fault::Corrupt))?;
    write_zip(&[(MANIFEST, &m), (PAYLOAD, &ct)])
}

fn payload_ctx(app: &str) -> crypto::CipherContext {
    crypto::CipherContext::new(app, crypto::Kind::File, "tsubak")
}

fn map_crypto(e: crypto::Error) -> Error {
    match e {
        crypto::Error::WeakPassword => Error::WeakPassword,
        crypto::Error::WrongPassword => Error::WrongPassword,
        crypto::Error::Crypto(_) => bad(Fault::ChecksumMismatch),
    }
}

fn read_outer(bytes: &[u8]) -> Result<(Files, serde_json::Value), Error> {
    let mut files = read_zip(bytes)?;
    let m = take(&mut files, MANIFEST).ok_or(bad(Fault::NotTsubak))?;
    let v: serde_json::Value = serde_json::from_slice(&m).map_err(|_| bad(Fault::Corrupt))?;
    if v["format"] != FORMAT {
        return Err(bad(Fault::NotTsubak));
    }
    if v["v"] != VERSION {
        return Err(bad(Fault::UnsupportedVersion));
    }
    Ok((files, v))
}

/// Đọc phần công khai (app, có mã hoá không) để biết có cần hỏi mật khẩu.
pub fn inspect(bytes: &[u8]) -> Result<Info, Error> {
    let (_, v) = read_outer(bytes)?;
    let encrypted = v["encrypted"] == true;
    Ok(Info {
        app: v["app"].as_str().unwrap_or_default().to_owned(),
        encrypted,
        schema_version: if encrypted {
            None
        } else {
            v["schema_version"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
        },
    })
}

/// Mở `.tsubak` của đúng `app`. Có mã hoá mà `password` = `None` ⇒ [`Error::WrongPassword`].
pub fn import(bytes: &[u8], app: &str, password: Option<&str>) -> Result<Backup, Error> {
    let (files, v) = read_outer(bytes)?;
    if v["app"] != app {
        return Err(bad(Fault::WrongApp));
    }
    if v["encrypted"] == true {
        let outer: OuterManifest = serde_json::from_value(v).map_err(|_| bad(Fault::Corrupt))?;
        let mut files = files;
        let ct = take(&mut files, PAYLOAD).ok_or(bad(Fault::Corrupt))?;
        if !files.is_empty() {
            return Err(bad(Fault::Corrupt));
        }
        let pw = password.ok_or(Error::WrongPassword)?;
        let keys = crypto::unlock_keys(pw, &outer.kdf).map_err(map_crypto)?;
        let inner = Zeroizing::new(
            crypto::decrypt(&keys.data_key, &payload_ctx(app), &ct).map_err(map_crypto)?,
        );
        let backup = open_plain(&inner, app)?;
        return Ok(backup);
    }
    open_plain_files(files, v, app)
}

fn open_plain(bytes: &[u8], app: &str) -> Result<Backup, Error> {
    let (files, v) = read_outer(bytes)?;
    if v["encrypted"] == true {
        return Err(bad(Fault::Corrupt));
    }
    open_plain_files(files, v, app)
}

fn open_plain_files(mut files: Files, v: serde_json::Value, app: &str) -> Result<Backup, Error> {
    let manifest: Manifest = serde_json::from_value(v).map_err(|_| bad(Fault::Corrupt))?;
    if manifest.app != app || manifest.encrypted {
        return Err(bad(Fault::Corrupt));
    }
    if files.iter().any(|(n, _)| n == PAYLOAD) || files.len() != manifest.entries.len() {
        return Err(bad(Fault::ChecksumMismatch));
    }
    let mut entries = Vec::with_capacity(files.len());
    for info in &manifest.entries {
        let data = take(&mut files, &info.path).ok_or(bad(Fault::ChecksumMismatch))?;
        if data.len() as u64 != info.size || sha256_hex(&data) != info.sha256 {
            return Err(bad(Fault::ChecksumMismatch));
        }
        entries.push(Entry {
            path: info.path.clone(),
            data,
        });
    }
    Ok(Backup { manifest, entries })
}

/// Ghi tệp an toàn: ghi ra tệp tạm cùng thư mục, `fsync`, rồi đổi tên nguyên tử (`LOCAL_SYNC.md` mục 4).
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), Error> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let name = path
        .file_name()
        .ok_or(bad(Fault::Destination))?
        .to_string_lossy();
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).map_err(|_| Error::Rng)?;
    let tmp = dir.join(format!(".{name}.{:016x}.tmp", u64::from_le_bytes(rnd)));
    let res = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map_err(io_err)
}

/// Nguồn nội dung một tệp khi ghi `.tsubak` từ ràng buộc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Nội dung có sẵn trong bộ nhớ.
    Bytes(Vec<u8>),
    /// Đọc từ tệp trên đĩa (app không phải nạp tệp lớn - ảnh/PDF - vào bộ nhớ Dart/.NET).
    File(std::path::PathBuf),
}

fn read_capped(path: &std::path::Path, cap: u64) -> Result<Vec<u8>, Error> {
    let f = std::fs::File::open(path).map_err(io_err)?;
    let mut data = Vec::new();
    f.take(cap + 1).read_to_end(&mut data).map_err(io_err)?;
    if data.len() as u64 > cap {
        return Err(bad(Fault::TooLarge));
    }
    Ok(data)
}

/// Tạo `.tsubak` rồi ghi nguyên tử ra `out` ([`write_atomic`]); trả bản kê (đường dẫn, kích thước, SHA-256 từng tệp).
pub fn write_file(
    out: &std::path::Path,
    app: &str,
    schema_version: u32,
    sources: Vec<(String, Source)>,
    password: Option<&str>,
    now: u64,
) -> Result<Manifest, Error> {
    if sources.len() > MAX_ENTRIES {
        return Err(bad(Fault::TooLarge));
    }
    let mut total = 0u64;
    let mut entries = Vec::with_capacity(sources.len());
    for (path, src) in sources {
        let data = match src {
            Source::Bytes(b) => b,
            Source::File(p) => read_capped(&p, MAX_TOTAL_BYTES - total)?,
        };
        total += data.len() as u64;
        if total > MAX_TOTAL_BYTES {
            return Err(bad(Fault::TooLarge));
        }
        entries.push(Entry { path, data });
    }
    let bytes = export(app, schema_version, &entries, password, now)?;
    write_atomic(out, &bytes)?;
    Ok(Manifest {
        encrypted: password.is_some(),
        ..manifest_of(app, schema_version, &entries, now)
    })
}

/// Đọc tệp `.tsubak` (trần [`MAX_TOTAL_BYTES`]) rồi [`import`].
pub fn read_file(
    path: &std::path::Path,
    app: &str,
    password: Option<&str>,
) -> Result<Backup, Error> {
    import(&read_capped(path, MAX_TOTAL_BYTES)?, app, password)
}

/// [`inspect`] một tệp trên đĩa.
pub fn inspect_file(path: &std::path::Path) -> Result<Info, Error> {
    inspect(&read_capped(path, MAX_TOTAL_BYTES)?)
}

/// Mở `.tsubak` và bung các tệp ra thư mục MỚI `dest` (chưa tồn tại): bung vào thư mục tạm cạnh `dest`, `fsync`, rồi
/// đổi tên nguyên tử - lỗi giữa chừng không để lại thư mục dở. Mọi tệp đã kiểm SHA-256 + đường dẫn an toàn trước khi
/// ghi. Trả bản kê.
pub fn extract(
    path: &std::path::Path,
    app: &str,
    password: Option<&str>,
    dest: &std::path::Path,
) -> Result<Manifest, Error> {
    if dest.exists() {
        return Err(bad(Fault::Destination));
    }
    let backup = read_file(path, app, password)?;
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let name = dest
        .file_name()
        .ok_or(bad(Fault::Destination))?
        .to_string_lossy();
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).map_err(|_| Error::Rng)?;
    let tmp = parent.join(format!(".{name}.{:016x}.tmp", u64::from_le_bytes(rnd)));
    let res = (|| -> std::io::Result<()> {
        std::fs::create_dir(&tmp)?;
        for e in &backup.entries {
            // Đường dẫn đã qua `valid_path` (tương đối, không `..`) khi mở.
            let p = e.path.split('/').fold(tmp.clone(), |acc, s| acc.join(s));
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d)?;
            }
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&p)?;
            f.write_all(&e.data)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, dest)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(io_err(e));
    }
    Ok(backup.manifest)
}

/// Vector đối chiếu `conformance/tsubak-vectors-v1.json` cho ràng buộc (Dart/.NET chạy lại cùng vector qua thư viện
/// đã dựng). KHÔNG dùng trong app: sai mật mã ở đây trả [`Fault::ChecksumMismatch`].
#[doc(hidden)]
pub mod conformance {
    use super::{Error, crypto, map_crypto};

    /// Giải mã `TS 01` với khoá dữ liệu 32 byte và ngữ cảnh `(namespace, kind, id)`; `kind` là `rec`/`file`.
    pub fn stream_decrypt(
        data_key: &[u8],
        namespace: &str,
        kind: &str,
        id: &str,
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let key: [u8; 32] = data_key
            .try_into()
            .map_err(|_| Error::InvalidInput("khoá 32 byte"))?;
        let kind = crypto::Kind::from_name(kind).ok_or(Error::InvalidInput("kind"))?;
        let ctx = crypto::CipherContext::new(namespace, kind, id);
        crypto::decrypt(&key, &ctx, ciphertext).map_err(map_crypto)
    }

    /// Suy khoá Argon2id: trả `(data_key, check)`.
    pub fn derive(
        password: &str,
        salt: &[u8],
        ops: u64,
        mem: u64,
    ) -> Result<(Vec<u8>, Vec<u8>), Error> {
        let d = crypto::derive_raw(password, salt, ops, mem).map_err(map_crypto)?;
        Ok((d.data_key.to_vec(), d.check.to_vec()))
    }

    /// Mở khoá theo tham số KDF JSON: trả `data_key`.
    pub fn unlock(password: &str, params_json: &str) -> Result<Vec<u8>, Error> {
        let v: serde_json::Value = serde_json::from_str(params_json)
            .map_err(|_| Error::InvalidInput("JSON tham số KDF"))?;
        let k = crypto::unlock_keys(password, &v).map_err(map_crypto)?;
        Ok(k.data_key.to_vec())
    }
}

#[cfg(test)]
mod tests;
