//! Kho mã hoá có xác thực trên đĩa (ADR-0007): khoá kho 32 byte do app lấy từ kho khoá hệ điều hành, khoá con BLAKE3
//! `derive_key` theo việc, mỗi tệp `*.tlk` AEAD XChaCha20-Poly1305-IETF (`dryoc`, khớp libsodium).
//!
//! - `vault.json`: tệp đầu kho (rõ) - phiên bản, tên thuật toán, mã kho, mã kiểm khoá. Sai khoá/sửa ⇒ [`Error::StorageKey`].
//! - Đầu tệp chung 8 byte `TLKV ‖ v ‖ alg ‖ loại ‖ 0`, luôn nằm trong AAD.
//! - Loại 1 tệp nhỏ ([`Vault::seal_small`]), loại 2 nhật ký nối chuỗi ([`LogChain`]), loại 3 tệp khối theo đoạn
//!   ([`BlobKey`]).
//!
//! Module này chỉ lo mật mã + khuôn; vào/ra đĩa ở `store`, `sync::file` và `node`.

use crate::Error;
use dryoc::classic::crypto_aead_xchacha20poly1305_ietf::{
    crypto_aead_xchacha20poly1305_ietf_decrypt, crypto_aead_xchacha20poly1305_ietf_encrypt,
};
use std::fmt;
use std::path::Path;
use std::sync::Arc;
use zeroize::Zeroizing;

/// Tên tệp đầu kho.
pub const VAULT_FILE: &str = "vault.json";
/// Đuôi tệp đã mã hoá.
pub const SEALED_EXT: &str = "tlk";

const MAGIC: &[u8; 4] = b"TLKV";
const VERSION: u8 = 1;
/// XChaCha20-Poly1305-IETF.
const ALG_XCHACHA: u8 = 1;
pub(crate) const KIND_SMALL: u8 = 1;
pub(crate) const KIND_LOG: u8 = 2;
pub(crate) const KIND_BLOB: u8 = 3;
/// Độ dài đầu tệp chung.
pub(crate) const HEAD_LEN: usize = 8;
const NONCE_LEN: usize = 24;
/// Độ dài thẻ xác thực Poly1305.
pub const TAG_LEN: usize = 16;
/// Độ dài phần đầu của tệp khối mã hoá: đầu chung + mã tệp 16 byte.
pub const BLOB_HEAD_LEN: usize = HEAD_LEN + 16;
/// Độ dài phần đầu của nhật ký mã hoá: đầu chung + hạt 16 byte.
pub(crate) const LOG_HEAD_LEN: usize = HEAD_LEN + 16;
/// Trần một bản ghi nhật ký (ADR-0007 mục 8).
pub(crate) const MAX_RECORD: usize = 64 * 1024 * 1024;
/// Trần một tệp nhỏ.
pub(crate) const MAX_SMALL: u64 = 256 * 1024 * 1024;

const FORMAT: &str = "tsulink-vault";
const AEAD_NAME: &str = "xchacha20poly1305-ietf";
const KDF_NAME: &str = "blake3-derive-key";

fn io(e: std::io::Error) -> Error {
    Error::Io(e.kind())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex16(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| Error::Rng)?;
    Ok(b)
}

/// Khoá kho 32 byte (ADR-0007 mục 1). App sinh một lần bằng [`StorageKey::generate`], cất trong kho khoá hệ điều hành
/// (AndroidKeyStore bọc khoá, DPAPI/CNG trên Windows) và đưa lại mỗi lần mở. Mất khoá = mất dữ liệu cục bộ.
#[derive(Clone)]
pub struct StorageKey(Zeroizing<[u8; 32]>);

impl fmt::Debug for StorageKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StorageKey(..)")
    }
}

impl StorageKey {
    /// Độ dài khoá.
    pub const LEN: usize = 32;

    /// Sinh khoá ngẫu nhiên từ hệ điều hành.
    pub fn generate() -> Result<Self, Error> {
        Ok(Self(Zeroizing::new(random::<32>()?)))
    }

    /// Nạp khoá đã cất; phải đúng 32 byte.
    pub fn from_bytes(b: &[u8]) -> Result<Self, Error> {
        let a: [u8; 32] = b
            .try_into()
            .map_err(|_| Error::InvalidInput("khoá kho phải 32 byte"))?;
        Ok(Self(Zeroizing::new(a)))
    }

    /// Byte của khoá (để app cất vào kho khoá hệ điều hành).
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Header {
    format: String,
    v: u32,
    aead: String,
    kdf: String,
    id: String,
    check: String,
}

impl Header {
    fn canonical(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.format, self.v, self.aead, self.kdf, self.id
        )
    }
}

type Key = Zeroizing<[u8; 32]>;

/// Khoá con của một kho đã mở (chỉ trong bộ nhớ).
pub(crate) struct Vault {
    file: Key,
    log: Key,
    blob: Key,
    name: Key,
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Vault(..)")
    }
}

fn subkey(purpose: &str, key: &StorageKey, id: &[u8; 16]) -> Key {
    let mut material = Zeroizing::new([0u8; 48]);
    material[..32].copy_from_slice(key.as_bytes());
    material[32..].copy_from_slice(id);
    Zeroizing::new(blake3::derive_key(
        &format!("tsulink kho v1 {purpose}"),
        &*material,
    ))
}

/// Thư mục đã là kho mã hoá chưa.
pub(crate) fn is_vault(dir: &Path) -> bool {
    dir.join(VAULT_FILE).exists()
}

/// Hàm mở không khoá gọi trước khi chạm thư mục: kho đã mã hoá ⇒ [`Error::StorageKeyRequired`].
pub(crate) fn refuse_if_vault(dir: &Path) -> Result<(), Error> {
    if is_vault(dir) {
        Err(Error::StorageKeyRequired)
    } else {
        Ok(())
    }
}

fn header_bytes(kind: u8) -> [u8; HEAD_LEN] {
    [
        MAGIC[0],
        MAGIC[1],
        MAGIC[2],
        MAGIC[3],
        VERSION,
        ALG_XCHACHA,
        kind,
        0,
    ]
}

/// Kiểm đầu tệp đúng loại (và đúng bản/thuật toán đã biết).
pub(crate) fn check_head(b: &[u8], kind: u8) -> bool {
    b.len() >= HEAD_LEN && b[..HEAD_LEN] == header_bytes(kind)
}

fn seal(key: &Key, nonce: &[u8; NONCE_LEN], aad: &[u8], pt: &[u8]) -> Result<Vec<u8>, Error> {
    let mut ct = vec![0u8; pt.len() + TAG_LEN];
    crypto_aead_xchacha20poly1305_ietf_encrypt(&mut ct, pt, Some(aad), nonce, key)
        .map_err(|_| Error::InvalidInput("mã hoá quá lớn"))?;
    Ok(ct)
}

fn open(
    key: &Key,
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    ct: &[u8],
    what: &'static str,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    if ct.len() < TAG_LEN {
        return Err(Error::Corrupt(what));
    }
    let mut pt = Zeroizing::new(vec![0u8; ct.len() - TAG_LEN]);
    crypto_aead_xchacha20poly1305_ietf_decrypt(&mut pt, ct, Some(aad), nonce, key)
        .map_err(|_| Error::Corrupt(what))?;
    Ok(pt)
}

impl Vault {
    /// Mở kho trong `dir` bằng `key`; chưa có `vault.json` ⇒ tạo (ghi nguyên tử). Trả `(kho, vừa tạo)`.
    pub(crate) fn open_or_create(dir: &Path, key: &StorageKey) -> Result<(Arc<Self>, bool), Error> {
        std::fs::create_dir_all(dir).map_err(io)?;
        let path = dir.join(VAULT_FILE);
        match std::fs::read(&path) {
            Ok(b) => {
                let h: Header = serde_json::from_slice(&b).map_err(|_| Error::StorageKey)?;
                let id = unhex16(&h.id).ok_or(Error::StorageKey)?;
                let check =
                    blake3::keyed_hash(&subkey("check", key, &id), h.canonical().as_bytes());
                // So hằng thời gian (`blake3::Hash` so bằng `constant_time_eq`).
                if h.format != FORMAT
                    || h.v != u32::from(VERSION)
                    || h.aead != AEAD_NAME
                    || h.kdf != KDF_NAME
                    || blake3::Hash::from_hex(&h.check).ok() != Some(check)
                {
                    return Err(Error::StorageKey);
                }
                Ok((Arc::new(Self::derive(key, &id)), false))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let id = random::<16>()?;
                let mut h = Header {
                    format: FORMAT.into(),
                    v: u32::from(VERSION),
                    aead: AEAD_NAME.into(),
                    kdf: KDF_NAME.into(),
                    id: hex(&id),
                    check: String::new(),
                };
                h.check = blake3::keyed_hash(&subkey("check", key, &id), h.canonical().as_bytes())
                    .to_hex()
                    .to_string();
                let b = serde_json::to_vec_pretty(&h).map_err(|_| Error::Corrupt(VAULT_FILE))?;
                crate::store::write_atomic(&path, &b)?;
                Ok((Arc::new(Self::derive(key, &id)), true))
            }
            Err(e) => Err(io(e)),
        }
    }

    fn derive(key: &StorageKey, id: &[u8; 16]) -> Self {
        Self {
            file: subkey("file", key, id),
            log: subkey("log", key, id),
            blob: subkey("blob", key, id),
            name: subkey("name", key, id),
        }
    }

    /// Tên tệp không lộ nội dung: hex BLAKE3 có khoá `K_name(miền ‖ dữ liệu)`.
    pub(crate) fn name_hex(&self, domain: &str, data: &[u8]) -> String {
        let mut h = blake3::Hasher::new_keyed(&self.name);
        h.update(domain.as_bytes());
        h.update(data);
        h.finalize().to_hex().to_string()
    }

    /// Mã hoá tệp nhỏ (loại 1); `name` = tên logic, vào AAD.
    pub(crate) fn seal_small(&self, name: &str, pt: &[u8]) -> Result<Vec<u8>, Error> {
        let head = header_bytes(KIND_SMALL);
        let nonce = random::<NONCE_LEN>()?;
        let mut aad = head.to_vec();
        aad.extend_from_slice(name.as_bytes());
        let ct = seal(&self.file, &nonce, &aad, pt)?;
        let mut out = Vec::with_capacity(HEAD_LEN + NONCE_LEN + ct.len());
        out.extend_from_slice(&head);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    /// Giải mã tệp nhỏ; sai đầu/khoá/tên/nội dung ⇒ `Corrupt(what)`.
    pub(crate) fn open_small(
        &self,
        name: &str,
        b: &[u8],
        what: &'static str,
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        if !check_head(b, KIND_SMALL) || b.len() < HEAD_LEN + NONCE_LEN + TAG_LEN {
            return Err(Error::Corrupt(what));
        }
        let nonce: [u8; NONCE_LEN] = b[HEAD_LEN..HEAD_LEN + NONCE_LEN]
            .try_into()
            .map_err(|_| Error::Corrupt(what))?;
        let mut aad = b[..HEAD_LEN].to_vec();
        aad.extend_from_slice(name.as_bytes());
        open(&self.file, &nonce, &aad, &b[HEAD_LEN + NONCE_LEN..], what)
    }

    /// Đọc + giải mã tệp nhỏ; `Ok(None)` nếu chưa có.
    pub(crate) fn read_small(
        &self,
        path: &Path,
        name: &str,
        what: &'static str,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, Error> {
        match std::fs::metadata(path) {
            Ok(m) if m.len() > MAX_SMALL => return Err(Error::Corrupt(what)),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(e)),
        }
        let b = std::fs::read(path).map_err(io)?;
        self.open_small(name, &b, what).map(Some)
    }

    /// Mã hoá rồi ghi nguyên tử tệp nhỏ.
    pub(crate) fn write_small(&self, path: &Path, name: &str, pt: &[u8]) -> Result<(), Error> {
        crate::store::write_atomic(path, &self.seal_small(name, pt)?)
    }

    /// Đầu nhật ký mới (đầu chung + hạt ngẫu nhiên) và mắt xích đầu của chuỗi.
    pub(crate) fn log_new(self: &Arc<Self>) -> Result<(Vec<u8>, LogChain), Error> {
        let mut head = header_bytes(KIND_LOG).to_vec();
        head.extend_from_slice(&random::<16>()?);
        let chain = self.log_chain(&head)?;
        Ok((head, chain))
    }

    /// Mắt xích đầu từ phần đầu nhật ký đã đọc; đầu sai ⇒ `Corrupt`.
    pub(crate) fn log_chain(self: &Arc<Self>, head: &[u8]) -> Result<LogChain, Error> {
        if head.len() != LOG_HEAD_LEN || !check_head(head, KIND_LOG) {
            return Err(Error::Corrupt("rows.tlk"));
        }
        Ok(LogChain {
            vault: self.clone(),
            link: *blake3::keyed_hash(&self.log, head).as_bytes(),
        })
    }

    /// Khoá tệp khối dùng cho đồng bộ/nhập/xuất.
    pub(crate) fn blob_key(self: &Arc<Self>) -> BlobKey {
        BlobKey(self.clone())
    }
}

/// Chuỗi xác thực của nhật ký bản ghi (loại 2): AAD bản ghi `i` có mắt xích `c_i`, `c_{i+1}` = BLAKE3 có khoá
/// (`c_i` ‖ nonce ‖ bản mã).
#[derive(Clone)]
pub(crate) struct LogChain {
    vault: Arc<Vault>,
    link: [u8; 32],
}

impl fmt::Debug for LogChain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LogChain(..)")
    }
}

impl LogChain {
    fn aad(&self) -> Vec<u8> {
        let mut a = header_bytes(KIND_LOG).to_vec();
        a.extend_from_slice(&self.link);
        a
    }

    fn advance(&self, nonce: &[u8], ct: &[u8]) -> [u8; 32] {
        let mut h = blake3::Hasher::new_keyed(&self.vault.log);
        h.update(&self.link);
        h.update(nonce);
        h.update(ct);
        *h.finalize().as_bytes()
    }

    /// Mã hoá một bản ghi; trả byte ghi ra đĩa (`độ dài u32 LE ‖ nonce ‖ bản mã`) và mắt xích kế (chỉ nhận khi ghi xong).
    pub(crate) fn seal(&self, pt: &[u8]) -> Result<(Vec<u8>, [u8; 32]), Error> {
        if pt.len() > MAX_RECORD {
            return Err(Error::InvalidInput("bản ghi quá lớn"));
        }
        let nonce = random::<NONCE_LEN>()?;
        let ct = seal(&self.vault.log, &nonce, &self.aad(), pt)?;
        let next = self.advance(&nonce, &ct);
        let mut out = Vec::with_capacity(4 + NONCE_LEN + ct.len());
        out.extend_from_slice(
            &u32::try_from(ct.len())
                .map_err(|_| Error::InvalidInput("bản ghi quá lớn"))?
                .to_le_bytes(),
        );
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok((out, next))
    }

    /// Nhận mắt xích kế sau khi bản ghi đã xuống đĩa.
    pub(crate) fn commit(&mut self, next: [u8; 32]) {
        self.link = next;
    }

    /// Độ dài phần sau tiền tố độ dài của một bản ghi có bản mã `ct_len` byte; quá trần ⇒ `None`.
    pub(crate) fn body_len(ct_len: u32) -> Option<usize> {
        let n = ct_len as usize;
        (TAG_LEN..=MAX_RECORD + TAG_LEN)
            .contains(&n)
            .then_some(NONCE_LEN + n)
    }

    /// Giải mã bản ghi (`body` = nonce ‖ bản mã) và tiến chuỗi.
    pub(crate) fn open(&mut self, body: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
        if body.len() < NONCE_LEN + TAG_LEN {
            return Err(Error::Corrupt("rows.tlk"));
        }
        let (nonce, ct) = body.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| Error::Corrupt("rows.tlk"))?;
        let pt = open(&self.vault.log, &nonce, &self.aad(), ct, "rows.tlk")?;
        self.link = self.advance(&nonce, ct);
        Ok(pt)
    }
}

/// Khoá tệp khối của một kho mã hoá (loại 3, ADR-0007 mục 4) - chỉ lấy được qua [`crate::node::Node`].
#[derive(Clone)]
pub struct BlobKey(Arc<Vault>);

impl fmt::Debug for BlobKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BlobKey(..)")
    }
}

/// Phần đầu một tệp khối mã hoá (đầu chung + mã tệp).
pub type BlobHead = [u8; BLOB_HEAD_LEN];

fn raw_hash(hash: &str) -> Result<[u8; 32], Error> {
    blake3::Hash::from_hex(hash)
        .map(|h| *h.as_bytes())
        .map_err(|_| Error::InvalidInput("BLAKE3"))
}

impl BlobKey {
    /// Phần đầu mới (mã tệp ngẫu nhiên).
    pub fn new_head(&self) -> Result<BlobHead, Error> {
        let mut h = [0u8; BLOB_HEAD_LEN];
        h[..HEAD_LEN].copy_from_slice(&header_bytes(KIND_BLOB));
        h[HEAD_LEN..].copy_from_slice(&random::<16>()?);
        Ok(h)
    }

    /// Kiểm phần đầu đã đọc.
    pub fn check_head(&self, h: &[u8]) -> bool {
        h.len() == BLOB_HEAD_LEN && check_head(h, KIND_BLOB)
    }

    fn nonce_aad(
        head: &BlobHead,
        hash: &str,
        i: u64,
        last: bool,
    ) -> Result<([u8; NONCE_LEN], Vec<u8>), Error> {
        // nonce = mã tệp ngẫu nhiên 16 byte ‖ số thứ tự đoạn u64 LE: duy nhất theo (tệp, đoạn) với cùng `K_blob`.
        let file_id = &head[HEAD_LEN..];
        let idx = i.to_le_bytes();
        let nonce: [u8; NONCE_LEN] =
            std::array::from_fn(|k| if k < 16 { file_id[k] } else { idx[k - 16] });
        let mut aad = head.to_vec();
        aad.extend_from_slice(&raw_hash(hash)?);
        aad.extend_from_slice(&i.to_le_bytes());
        aad.push(u8::from(last));
        Ok((nonce, aad))
    }

    /// Mã hoá khối `i` của tệp có BLAKE3 `hash`; `last` = đoạn cuối.
    pub fn seal_segment(
        &self,
        head: &BlobHead,
        hash: &str,
        i: u64,
        last: bool,
        pt: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let (nonce, aad) = Self::nonce_aad(head, hash, i, last)?;
        seal(&self.0.blob, &nonce, &aad, pt)
    }

    /// Giải mã đoạn `i`; sai ⇒ `Corrupt`.
    pub fn open_segment(
        &self,
        head: &BlobHead,
        hash: &str,
        i: u64,
        last: bool,
        ct: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let (nonce, aad) = Self::nonce_aad(head, hash, i, last)?;
        open(&self.0.blob, &nonce, &aad, ct, "tệp khối mã hoá").map(|z| z.to_vec())
    }

    /// Tên tệp (không đuôi) của tệp có BLAKE3 `hash` trong `blobs/`.
    pub fn file_name(&self, hash: &str) -> String {
        format!("{}.{SEALED_EXT}", self.0.name_hex("blob:", hash.as_bytes()))
    }
}

/// Vị trí đoạn `i` trong tệp khối mã hoá.
pub fn segment_offset(i: u64) -> u64 {
    BLOB_HEAD_LEN as u64 + i * (crate::sync::file::CHUNK_SIZE + TAG_LEN) as u64
}

/// Số đoạn của tệp khối mã hoá có độ dài `len` (gồm đầu); sai khuôn ⇒ `None`.
pub fn segment_count(len: u64) -> Option<u64> {
    let body = len.checked_sub(BLOB_HEAD_LEN as u64)?;
    if body < TAG_LEN as u64 {
        return None;
    }
    let seg = (crate::sync::file::CHUNK_SIZE + TAG_LEN) as u64;
    let n = body.div_ceil(seg);
    // Đoạn cuối phải có ít nhất thẻ; chỉ tệp một đoạn mới được rỗng.
    let tail = body - (n - 1) * seg;
    (tail > TAG_LEN as u64 || (n == 1 && tail == TAG_LEN as u64)).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "tsulink-vault-{name}-{}",
            hex(&random::<8>().unwrap())
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn khoa_sai_va_dau_kho_bi_sua_bi_tu_choi() {
        let d = tmp("dau");
        let k = StorageKey::generate().unwrap();
        let (_, created) = Vault::open_or_create(&d, &k).unwrap();
        assert!(created);
        let (v, created) = Vault::open_or_create(&d, &k).unwrap();
        assert!(!created);
        let ct = v.seal_small("a", b"xin chao").unwrap();
        assert_eq!(&*v.open_small("a", &ct, "a").unwrap(), b"xin chao");
        assert_eq!(
            v.open_small("b", &ct, "b").unwrap_err(),
            Error::Corrupt("b"),
            "tráo tên"
        );

        let other = StorageKey::generate().unwrap();
        assert_eq!(
            Vault::open_or_create(&d, &other).unwrap_err(),
            Error::StorageKey
        );
        let p = d.join(VAULT_FILE);
        let txt = std::fs::read_to_string(&p).unwrap();
        // Hạ thuật toán / đổi mã kho mà không có khoá ⇒ mã kiểm sai.
        std::fs::write(&p, txt.replace(AEAD_NAME, "none")).unwrap();
        assert_eq!(
            Vault::open_or_create(&d, &k).unwrap_err(),
            Error::StorageKey
        );
        std::fs::write(&p, &txt[..txt.len() / 2]).unwrap();
        assert_eq!(
            Vault::open_or_create(&d, &k).unwrap_err(),
            Error::StorageKey
        );
        assert_eq!(refuse_if_vault(&d).unwrap_err(), Error::StorageKeyRequired);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn khoa_kho_dung_32_byte_va_khong_in_ra() {
        assert!(StorageKey::from_bytes(&[0u8; 31]).is_err());
        let k = StorageKey::from_bytes(&[7u8; 32]).unwrap();
        assert_eq!(format!("{k:?}"), "StorageKey(..)");
    }

    #[test]
    fn chuoi_nhat_ky_bat_sua_xoa_doi_cho() {
        let d = tmp("chuoi");
        let (v, _) = Vault::open_or_create(&d, &StorageKey::generate().unwrap()).unwrap();
        let (head, mut w) = v.log_new().unwrap();
        let mut recs = Vec::new();
        for pt in [b"mot".as_slice(), b"hai", b"ba"] {
            let (bytes, next) = w.seal(pt).unwrap();
            w.commit(next);
            recs.push(bytes[4..].to_vec());
        }
        let read = |recs: &[Vec<u8>], order: &[usize]| -> Result<Vec<Vec<u8>>, Error> {
            let mut c = v.log_chain(&head)?;
            order
                .iter()
                .map(|&i| c.open(&recs[i]).map(|z| z.to_vec()))
                .collect()
        };
        assert_eq!(read(&recs, &[0, 1, 2]).unwrap()[2], b"ba");
        assert!(read(&recs, &[0, 2]).is_err(), "xoá giữa");
        assert!(read(&recs, &[1, 0, 2]).is_err(), "đổi chỗ");
        recs[1][30] ^= 1;
        assert!(read(&recs, &[0, 1, 2]).is_err(), "sửa một byte");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn so_doan_tep_khoi() {
        let c = crate::sync::file::CHUNK_SIZE as u64;
        let t = TAG_LEN as u64;
        let h = BLOB_HEAD_LEN as u64;
        assert_eq!(segment_count(h + t), Some(1), "tệp rỗng");
        assert_eq!(segment_count(h + 1 + t), Some(1));
        assert_eq!(segment_count(h + c + t), Some(1));
        assert_eq!(segment_count(h + c + t + 1 + t), Some(2));
        assert_eq!(
            segment_count(h + c + t + t),
            None,
            "đoạn cuối rỗng sau đoạn đầy"
        );
        assert_eq!(segment_count(h + 3), None);
        assert_eq!(segment_count(3), None);
    }
}
