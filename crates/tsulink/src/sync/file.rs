//! Truyền tệp theo khối (`LOCAL_SYNC.md` mục 4): khối [`CHUNK_SIZE`] = 1 MiB, mỗi khối kiểm BLAKE3; tệp định danh bằng
//! BLAKE3 của toàn bộ nội dung.
//!
//! Bên nhận ghi vào `<đích>.tsulink-part`. Đứt giữa chừng ⇒ lần sau đọc lại phần đã có, kiểm từng khối với bảng khối
//! ([`Manifest`]) và xin tiếp từ khối đầu tiên còn thiếu/hỏng - không nhận lại khối đã có, không nhân đôi. Đủ khối và
//! khớp BLAKE3 toàn tệp mới `fsync` rồi đổi tên nguyên tử thành tệp đích (thay bản cũ).
//!
//! Kho mã hoá ([`BlobFormat::Sealed`], ADR-0007 mục 4): tệp trên đĩa là các đoạn AEAD theo khối; trên dây vẫn là khối rõ
//! (trong mTLS) và bảng khối của bản rõ - máy rõ và máy mã hoá đồng bộ với nhau như cũ.

use crate::Error;
use crate::vault::{self, BLOB_HEAD_LEN, BlobHead, BlobKey, TAG_LEN};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

/// Cách tệp khối nằm trên đĩa.
#[derive(Debug, Clone, Default)]
pub enum BlobFormat {
    /// Tệp rõ, tên = BLAKE3.
    #[default]
    Plain,
    /// Kho mã hoá: đoạn AEAD theo khối (ADR-0007 mục 4).
    Sealed(BlobKey),
}

/// Kích thước khối (1 MiB).
pub const CHUNK_SIZE: usize = 1024 * 1024;
/// Đuôi tệp đang nhận dở.
pub const PART_SUFFIX: &str = ".tsulink-part";

fn io_err(e: std::io::Error) -> Error {
    Error::Io(e.kind())
}

/// BLAKE3 hex chữ thường (64 ký tự).
pub fn hash_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Kiểm chuỗi là BLAKE3 hex chữ thường.
pub fn is_valid_hash(h: &str) -> bool {
    h.len() == 64
        && h.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Bảng khối của một tệp.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// BLAKE3 toàn tệp (định danh tệp).
    pub hash: String,
    /// Kích thước (byte).
    pub size: u64,
    /// BLAKE3 từng khối, theo thứ tự.
    pub chunks: Vec<String>,
}

impl Manifest {
    /// Đọc tệp và lập bảng khối (đọc bằng `std::fs` trong `spawn_blocking`: nhanh gần gấp đôi `tokio::fs`, vốn chuyển
    /// từng lần đọc sang luồng nền - `bench/KET_QUA.md` mốc 2).
    pub async fn of_file(path: &Path) -> Result<Self, Error> {
        let p = path.to_owned();
        tokio::task::spawn_blocking(move || plain_manifest(&p))
            .await
            .map_err(|_| Error::Internal)?
    }

    /// Bảng khối của tệp lưu theo `fmt`; với kho mã hoá phải biết trước BLAKE3 `hash` (nằm trong AAD) - sai/sửa/tráo
    /// ⇒ `Err(Corrupt)`.
    pub async fn of_stored(path: &Path, fmt: &BlobFormat, hash: &str) -> Result<Self, Error> {
        match fmt {
            BlobFormat::Plain => Self::of_file(path).await,
            BlobFormat::Sealed(k) => {
                let (p, k, h) = (path.to_owned(), k.clone(), hash.to_owned());
                tokio::task::spawn_blocking(move || sealed_manifest(&p, &k, &h, None))
                    .await
                    .map_err(|_| Error::Internal)?
            }
        }
    }

    /// Bảng khối nhất quán: số khối khớp kích thước, mọi băm đúng khuôn.
    pub fn is_consistent(&self) -> bool {
        let expect = self.size.div_ceil(CHUNK_SIZE as u64);
        is_valid_hash(&self.hash)
            && self.chunks.len() as u64 == expect
            && self.chunks.iter().all(|c| is_valid_hash(c))
    }

    /// Độ dài khối thứ `i`.
    pub fn chunk_len(&self, i: usize) -> usize {
        let start = i as u64 * CHUNK_SIZE as u64;
        (self.size - start).min(CHUNK_SIZE as u64) as usize
    }
}

fn part_path(dest: &Path) -> Result<PathBuf, Error> {
    let mut name = dest
        .file_name()
        .ok_or(Error::Protocol("đường dẫn đích"))?
        .to_os_string();
    name.push(PART_SUFFIX);
    Ok(dest.with_file_name(name))
}

/// Đọc tới khi đầy `buf` hoặc hết tệp; trả số byte đã đọc.
async fn read_full(f: &mut tokio::fs::File, buf: &mut [u8]) -> Result<usize, Error> {
    let mut n = 0;
    while n < buf.len() {
        let k = f.read(&mut buf[n..]).await.map_err(io_err)?;
        if k == 0 {
            break;
        }
        n += k;
    }
    Ok(n)
}

/// Đọc khối thứ `i` (bản rõ) của tệp lưu theo `fmt`.
pub async fn read_chunk_as(
    path: &Path,
    m: &Manifest,
    i: usize,
    fmt: &BlobFormat,
) -> Result<Vec<u8>, Error> {
    match fmt {
        BlobFormat::Plain => read_chunk(path, m, i).await,
        BlobFormat::Sealed(k) => {
            let mut f = tokio::fs::File::open(path).await.map_err(io_err)?;
            let mut head = [0u8; BLOB_HEAD_LEN];
            if read_full(&mut f, &mut head).await? != BLOB_HEAD_LEN || !k.check_head(&head) {
                return Err(Error::Corrupt("tệp khối mã hoá"));
            }
            f.seek(std::io::SeekFrom::Start(vault::segment_offset(i as u64)))
                .await
                .map_err(io_err)?;
            let mut ct = vec![0u8; m.chunk_len(i) + TAG_LEN];
            if read_full(&mut f, &mut ct).await? != ct.len() {
                return Err(Error::Corrupt("tệp khối mã hoá"));
            }
            k.open_segment(&head, &m.hash, i as u64, i + 1 == m.chunks.len(), &ct)
        }
    }
}

/// Đọc khối thứ `i` của tệp nguồn.
pub async fn read_chunk(path: &Path, m: &Manifest, i: usize) -> Result<Vec<u8>, Error> {
    let mut f = tokio::fs::File::open(path).await.map_err(io_err)?;
    f.seek(std::io::SeekFrom::Start(i as u64 * CHUNK_SIZE as u64))
        .await
        .map_err(io_err)?;
    let mut buf = vec![0u8; m.chunk_len(i)];
    if read_full(&mut f, &mut buf).await? != buf.len() {
        return Err(Error::Corrupt("tệp nguồn đổi trong lúc gửi"));
    }
    Ok(buf)
}

/// Đọc trọn tệp khối mã hoá (đồng bộ, chạy trong `spawn_blocking`): lập bảng khối của bản rõ; `out` có thì ghi bản rõ ra.
/// Mọi đoạn phải xác thực, đoạn cuối mang cờ cuối, BLAKE3 bản rõ = `hash`.
pub(crate) fn sealed_manifest(
    path: &Path,
    k: &BlobKey,
    hash: &str,
    mut out: Option<&mut dyn Write>,
) -> Result<Manifest, Error> {
    const BAD: Error = Error::Corrupt("tệp khối mã hoá");
    let mut f = std::fs::File::open(path).map_err(io_err)?;
    let len = f.metadata().map_err(io_err)?.len();
    let n = vault::segment_count(len).ok_or(BAD)?;
    let mut head: BlobHead = [0u8; BLOB_HEAD_LEN];
    f.read_exact(&mut head).map_err(|_| BAD)?;
    if !k.check_head(&head) {
        return Err(BAD);
    }
    let mut whole = blake3::Hasher::new();
    let mut chunks = Vec::new();
    let mut size = 0u64;
    let seg = CHUNK_SIZE + TAG_LEN;
    let mut ct = vec![0u8; seg];
    for i in 0..n {
        let want = if i + 1 == n {
            (len - vault::segment_offset(i)) as usize
        } else {
            seg
        };
        f.read_exact(&mut ct[..want]).map_err(io_err)?;
        let pt = k.open_segment(&head, hash, i, i + 1 == n, &ct[..want])?;
        if pt.is_empty() && n > 1 {
            return Err(Error::Corrupt("tệp khối mã hoá"));
        }
        if !pt.is_empty() {
            whole.update(&pt);
            chunks.push(hash_hex(&pt));
            size += pt.len() as u64;
            if let Some(w) = out.as_mut() {
                w.write_all(&pt).map_err(io_err)?;
            }
        }
    }
    let m = Manifest {
        hash: whole.finalize().to_hex().to_string(),
        size,
        chunks,
    };
    if m.hash != hash {
        return Err(Error::Corrupt("tệp khối mã hoá"));
    }
    Ok(m)
}

/// Bảng khối của tệp rõ (đồng bộ).
pub(crate) fn plain_manifest(path: &Path) -> Result<Manifest, Error> {
    let mut f = std::fs::File::open(path).map_err(io_err)?;
    chunked_manifest(&mut f, |_| Ok(()))
}

/// Chép tệp rõ `src` sang `dest` trong MỘT lượt đọc, lập bảng khối cùng lúc; `fsync` `dest` trước khi trả về (đồng bộ,
/// chạy trong `spawn_blocking`). Bảng khối là của đúng các byte đã ghi, nên nguồn có đổi giữa chừng cũng không sai lệch.
pub(crate) fn copy_with_manifest(src: &Path, dest: &Path) -> Result<Manifest, Error> {
    let mut rd = std::fs::File::open(src).map_err(io_err)?;
    let mut w = std::fs::File::create(dest).map_err(io_err)?;
    let m = chunked_manifest(&mut rd, |c| w.write_all(c).map_err(io_err))?;
    w.sync_all().map_err(io_err)?;
    Ok(m)
}

/// Đọc `rd` tới hết theo khối [`CHUNK_SIZE`], gọi `each` với từng khối, trả bảng khối.
fn chunked_manifest(
    rd: &mut impl Read,
    mut each: impl FnMut(&[u8]) -> Result<(), Error>,
) -> Result<Manifest, Error> {
    let mut whole = blake3::Hasher::new();
    let mut chunks = Vec::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        let mut n = 0;
        while n < CHUNK_SIZE {
            match rd.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(io_err(e)),
            }
        }
        if n == 0 {
            break;
        }
        whole.update(&buf[..n]);
        chunks.push(hash_hex(&buf[..n]));
        each(&buf[..n])?;
        size += n as u64;
        if n < CHUNK_SIZE {
            break;
        }
    }
    Ok(Manifest {
        hash: whole.finalize().to_hex().to_string(),
        size,
        chunks,
    })
}

/// Mã hoá tệp rõ `src` (đã biết bảng khối `m`) thành `dest` (đồng bộ, chạy trong `spawn_blocking`); `fsync` trước khi
/// trả về. Nguồn đổi giữa chừng ⇒ đọc lại không khớp `m` ⇒ `Err(Corrupt)`.
pub(crate) fn seal_file(src: &Path, dest: &Path, k: &BlobKey, m: &Manifest) -> Result<(), Error> {
    let mut rd = std::fs::File::open(src).map_err(io_err)?;
    let mut w = std::io::BufWriter::new(std::fs::File::create(dest).map_err(io_err)?);
    let head = k.new_head()?;
    w.write_all(&head).map_err(io_err)?;
    let n = m.chunks.len().max(1);
    let mut buf = vec![0u8; CHUNK_SIZE];
    for i in 0..n {
        let want = if m.chunks.is_empty() {
            0
        } else {
            m.chunk_len(i)
        };
        rd.read_exact(&mut buf[..want])
            .map_err(|_| Error::Corrupt("tệp đổi trong lúc chép"))?;
        if want > 0 && hash_hex(&buf[..want]) != m.chunks[i] {
            return Err(Error::Corrupt("tệp đổi trong lúc chép"));
        }
        let ct = k.seal_segment(&head, &m.hash, i as u64, i + 1 == n, &buf[..want])?;
        w.write_all(&ct).map_err(io_err)?;
    }
    let f = w.into_inner().map_err(|e| io_err(e.into_error()))?;
    f.sync_all().map_err(io_err)?;
    Ok(())
}

/// Tệp đang nhận.
#[derive(Debug)]
pub struct Receiver {
    dest: PathBuf,
    part: PathBuf,
    manifest: Manifest,
    file: tokio::fs::File,
    next: usize,
    /// BLAKE3 toàn tệp của `next` khối đầu (bản rõ), băm dần - `finish` không phải đọc lại tệp.
    whole: blake3::Hasher,
    /// Kho mã hoá: khoá + phần đầu của tệp dở.
    sealed: Option<(BlobKey, BlobHead)>,
}

impl Receiver {
    /// Mở (hoặc nối lại) tệp nhận cho `dest`. Khối đã có trong tệp dở mà khớp bảng khối được giữ; từ khối hỏng đầu tiên
    /// trở đi bị cắt bỏ.
    pub async fn open(dest: &Path, manifest: Manifest) -> Result<Self, Error> {
        Self::open_as(dest, manifest, &BlobFormat::Plain).await
    }

    /// Như [`Receiver::open`], tệp dở và tệp đích lưu theo `fmt` (kho mã hoá: đoạn AEAD, ADR-0007).
    pub async fn open_as(dest: &Path, manifest: Manifest, fmt: &BlobFormat) -> Result<Self, Error> {
        if let BlobFormat::Sealed(k) = fmt {
            return Self::open_sealed(dest, manifest, k.clone()).await;
        }
        if !manifest.is_consistent() {
            return Err(Error::Protocol("bảng khối sai"));
        }
        let part = part_path(dest)?;
        let mut file = tokio::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&part)
            .await
            .map_err(io_err)?;
        let mut next = 0;
        let mut whole = blake3::Hasher::new();
        let mut buf = vec![0u8; CHUNK_SIZE];
        while next < manifest.chunks.len() {
            let want = manifest.chunk_len(next);
            let n = read_full(&mut file, &mut buf[..want]).await?;
            if n != want || hash_hex(&buf[..n]) != manifest.chunks[next] {
                break;
            }
            whole.update(&buf[..n]);
            next += 1;
        }
        let keep = next as u64 * CHUNK_SIZE as u64;
        file.set_len(keep.min(manifest.size))
            .await
            .map_err(io_err)?;
        file.seek(std::io::SeekFrom::Start(keep.min(manifest.size)))
            .await
            .map_err(io_err)?;
        Ok(Self {
            dest: dest.to_owned(),
            part,
            manifest,
            file,
            next,
            whole,
            sealed: None,
        })
    }

    async fn open_sealed(dest: &Path, manifest: Manifest, k: BlobKey) -> Result<Self, Error> {
        if !manifest.is_consistent() {
            return Err(Error::Protocol("bảng khối sai"));
        }
        let part = part_path(dest)?;
        let mut file = tokio::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&part)
            .await
            .map_err(io_err)?;
        let mut head: BlobHead = [0u8; BLOB_HEAD_LEN];
        let have = read_full(&mut file, &mut head).await?;
        let mut next = 0;
        let mut whole = blake3::Hasher::new();
        if have == BLOB_HEAD_LEN && k.check_head(&head) {
            let n = manifest.chunks.len();
            let mut ct = vec![0u8; CHUNK_SIZE + TAG_LEN];
            while next < n {
                let want = manifest.chunk_len(next) + TAG_LEN;
                if read_full(&mut file, &mut ct[..want]).await? != want {
                    break;
                }
                match k.open_segment(
                    &head,
                    &manifest.hash,
                    next as u64,
                    next + 1 == n,
                    &ct[..want],
                ) {
                    Ok(pt) if hash_hex(&pt) == manifest.chunks[next] => {
                        whole.update(&pt);
                        next += 1;
                    }
                    _ => break,
                }
            }
        } else {
            // Tệp dở mới hoặc hỏng phần đầu - bắt đầu lại với mã tệp mới.
            head = k.new_head()?;
            file.set_len(0).await.map_err(io_err)?;
            file.seek(std::io::SeekFrom::Start(0))
                .await
                .map_err(io_err)?;
            file.write_all(&head).await.map_err(io_err)?;
        }
        let keep = vault::segment_offset(next as u64);
        file.set_len(keep).await.map_err(io_err)?;
        file.seek(std::io::SeekFrom::Start(keep))
            .await
            .map_err(io_err)?;
        Ok(Self {
            dest: dest.to_owned(),
            part,
            manifest,
            file,
            next,
            whole,
            sealed: Some((k, head)),
        })
    }

    /// Khối kế tiếp cần nhận (= số khối đã có).
    pub fn next_chunk(&self) -> usize {
        self.next
    }

    /// Đã đủ khối chưa.
    pub fn is_complete(&self) -> bool {
        self.next == self.manifest.chunks.len()
    }

    /// Số byte đã có.
    pub fn received(&self) -> u64 {
        (self.next as u64 * CHUNK_SIZE as u64).min(self.manifest.size)
    }

    /// Bảng khối.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Ghi khối kế tiếp; `Err(Corrupt)` nếu sai độ dài hoặc BLAKE3 (khối bị bỏ, tệp dở giữ nguyên).
    pub async fn push(&mut self, chunk: &[u8]) -> Result<(), Error> {
        if self.is_complete() {
            return Err(Error::Protocol("thừa khối"));
        }
        if chunk.len() != self.manifest.chunk_len(self.next)
            || hash_hex(chunk) != self.manifest.chunks[self.next]
        {
            return Err(Error::Corrupt("khối sai BLAKE3"));
        }
        match &self.sealed {
            None => self.file.write_all(chunk).await.map_err(io_err)?,
            Some((k, head)) => {
                let last = self.next + 1 == self.manifest.chunks.len();
                let ct =
                    k.seal_segment(head, &self.manifest.hash, self.next as u64, last, chunk)?;
                self.file.write_all(&ct).await.map_err(io_err)?;
            }
        }
        // `tokio::fs::File` ghi ở luồng nền: chưa `flush` mà phiên đứt (bỏ `Receiver`) thì khối vừa nhận có thể chưa
        // xuống tệp dở ⇒ nối lại phải tải lại (test `tep_khoi_blake3_dut_giua_chung...` chập chờn khi máy bận).
        self.file.flush().await.map_err(io_err)?;
        self.whole.update(chunk);
        self.next += 1;
        Ok(())
    }

    /// Đủ khối ⇒ kiểm BLAKE3 toàn tệp (đã băm dần lúc nhận, không đọc lại), `fsync`, đổi tên nguyên tử thành tệp đích.
    /// Sai ⇒ xoá tệp dở, `Err(Corrupt)`.
    ///
    /// Mọi byte trong tệp dở đều đã qua kiểm BLAKE3 từng khối (lúc nhận hoặc lúc nối lại) và được băm vào `whole` đúng
    /// thứ tự, nên đảm bảo với dữ liệu từ mạng như khi đọc lại cả tệp: bảng khối giả (khối khớp, băm toàn tệp không khớp)
    /// vẫn bị từ chối.
    pub async fn finish(mut self) -> Result<PathBuf, Error> {
        if !self.is_complete() {
            return Err(Error::Protocol("chưa đủ khối"));
        }
        if self.whole.finalize().to_hex().as_str() != self.manifest.hash {
            drop(self.file);
            let _ = tokio::fs::remove_file(&self.part).await;
            return Err(Error::Corrupt("tệp nhận không khớp BLAKE3"));
        }
        if let Some((k, head)) = &self.sealed
            && self.manifest.chunks.is_empty()
        {
            // Tệp rỗng: đúng một đoạn rỗng mang cờ cuối.
            let ct = k.seal_segment(head, &self.manifest.hash, 0, true, &[])?;
            self.file.write_all(&ct).await.map_err(io_err)?;
        }
        self.file.flush().await.map_err(io_err)?;
        self.file.sync_all().await.map_err(io_err)?;
        drop(self.file);
        tokio::fs::rename(&self.part, &self.dest)
            .await
            .map_err(io_err)?;
        Ok(self.dest)
    }
}
