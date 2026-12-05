//! Mặt tiền cho ràng buộc ngôn ngữ khác (ADR-0005): một [`Node`] = một thiết bị trong một app.
//!
//! Ràng buộc Flutter (`bindings/dart`, flutter_rust_bridge) và C ABI (`crates/tsulink-capi`, .NET) chỉ gọi module
//! này - không ràng buộc nào tự ghép các mảnh `session`/`transport`/`sync`, nên luật L1-L5 nằm ở MỘT chỗ.
//!
//! - **Dữ liệu** nằm trong `data_dir` do app chỉ: `rows.jsonl` + `rows-meta.json` ([`FileRowStore`]),
//!   `devices.json` ([`FileDeviceStore`]), `docs/<hex mã>.automerge`, `blobs/<BLAKE3>` (kho tệp định danh theo nội
//!   dung - tệp nhận về cũng vào đây). Khoá riêng của thiết bị KHÔNG nằm ở đây: app giữ trong kho bí mật của hệ điều
//!   hành và truyền vào [`Node::open`].
//! - **Kho mã hoá** (ADR-0007): [`Node::open_encrypted`] / [`Node::open_with_store_encrypted`] nhận [`StorageKey`] (app
//!   lấy từ kho khoá hệ điều hành) ⇒ `vault.json` + `rows.tlk`, `rows-meta.tlk`, `devices.tlk`, `docs/*.tlk`,
//!   `blobs/*.tlk`, mọi tệp AEAD; sửa tệp bị phát hiện. Thư mục rõ cũ được chuyển sang khi mở bằng khoá, không mất mát.
//!   Kho mã hoá rồi thì [`Node::open`] trả [`Error::StorageKeyRequired`].
//! - **Kho bản ghi của app**: [`FileRowStore`] (rõ hoặc mã hoá như trên). App đã có LWW riêng cắm kho của mình qua
//!   [`Node::open_with_store`] / [`Node::open_with_store_encrypted`] - khi đó không có nhật ký bản ghi trong `data_dir`.
//! - **Runtime**: một tokio đa luồng (2 luồng) dùng chung cho mọi `Node` ([`runtime`]); hàm `async` ở đây chạy được
//!   từ bất kỳ executor nào vì phần việc mạng được [`spawn`] lên runtime đó.
//! - **Huỷ**: các thao tác chờ lâu nhận [`CancelToken`]; huỷ ⇒ [`Error::Cancelled`], dữ liệu cục bộ không hỏng
//!   (ADR-0004 mục 8).

use crate::devices::{Access, DeviceStore, PairedDevice, PinsFromStore, RetiredDevice};
use crate::discovery::{Announcement, DiscoveredPeer, Discovery};
use crate::identity::DeviceIdentity;
use crate::session::{AttemptLimiter, PairingHost, SasSession};
use crate::store::{DocStore, Docs, FileDeviceStore, FileRowStore, sync_dir};
use crate::sync::automerge::AutoCommit;
use crate::sync::file::{self, BlobFormat, Manifest, is_valid_hash};
use crate::sync::hlc::Hlc;
use crate::sync::table::{Cursor, Replica, RowStore};
use crate::sync::{FileProvider, Role, SyncConfig, SyncData, SyncReport};
use crate::transport::{Listener, PeerConnection, connect_rotating};
use crate::vault::{self, BlobKey, StorageKey, Vault};
use crate::{Error, addr, pairing::PairingOffer};
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Runtime;
use tokio::sync::{Mutex, Notify};

static RT: OnceLock<Option<Runtime>> = OnceLock::new();

/// Runtime tokio dùng chung của TsuLink (tạo lần đầu gọi).
pub fn runtime() -> Result<&'static Runtime, Error> {
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("tsulink")
            .enable_all()
            .build()
            .ok()
    })
    .as_ref()
    .ok_or(Error::Io(std::io::ErrorKind::Other))
}

/// Chạy `fut` trên [`runtime`] và chờ kết quả từ executor bất kỳ.
pub async fn spawn<T, F>(fut: F) -> Result<T, Error>
where
    T: Send + 'static,
    F: Future<Output = Result<T, Error>> + Send + 'static,
{
    runtime()?.spawn(fut).await.map_err(|e| {
        if e.is_panic() {
            Error::Internal
        } else {
            Error::Cancelled
        }
    })?
}

/// Chặn luồng hiện tại tới khi `fut` xong (cho C ABI; KHÔNG gọi từ trong runtime).
pub fn block_on<T, F>(fut: F) -> Result<T, Error>
where
    T: Send + 'static,
    F: Future<Output = Result<T, Error>> + Send + 'static,
{
    runtime()?.block_on(spawn(fut))
}

/// Giờ hệ thống: (giây Unix, mili giây Unix).
fn now() -> (u64, u64) {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    (ms / 1000, ms)
}

/// Thẻ huỷ dùng chung giữa app và một thao tác đang chờ. Cờ huỷ là [`tsubak::CancelToken`] (đồng bộ) nên cùng một thẻ
/// huỷ được cả thao tác mạng lẫn thao tác `.tsubak` (`tsubak::Control::cancel` nhận thẻ qua `From`).
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    flag: tsubak::CancelToken,
    notify: Arc<Notify>,
}

impl CancelToken {
    /// Thẻ mới, chưa huỷ.
    pub fn new() -> Self {
        Self::default()
    }

    /// Huỷ mọi thao tác đang chờ trên thẻ này (và mọi thao tác sau đó).
    pub fn cancel(&self) {
        self.flag.cancel();
        self.notify.notify_waiters();
    }

    /// Đã huỷ chưa.
    pub fn is_cancelled(&self) -> bool {
        self.flag.is_cancelled()
    }

    async fn cancelled(&self) {
        loop {
            let n = self.notify.notified();
            tokio::pin!(n);
            n.as_mut().enable();
            if self.is_cancelled() {
                return;
            }
            n.await;
        }
    }
}

/// Thẻ huỷ cho thao tác `.tsubak`: CÙNG cờ với thẻ gốc - [`CancelToken::cancel`] dừng thao tác ở khối kế.
impl From<CancelToken> for tsubak::CancelToken {
    fn from(c: CancelToken) -> Self {
        c.flag
    }
}

async fn with_cancel<T>(
    cancel: Option<CancelToken>,
    fut: impl Future<Output = Result<T, Error>>,
) -> Result<T, Error> {
    match cancel {
        None => fut.await,
        Some(c) => tokio::select! {
            r = fut => r,
            () = c.cancelled() => Err(Error::Cancelled),
        },
    }
}

/// Tiến độ truyền tệp: `(BLAKE3, byte đã có, tổng byte)`; gọi trên luồng của runtime.
pub type ProgressFn = Box<dyn FnMut(&str, u64, u64) + Send>;

/// Cấu hình mở một [`Node`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeConfig {
    /// Thư mục dữ liệu riêng của TsuLink trong app.
    pub data_dir: PathBuf,
    /// Mã app (như trong QR và lời rao), vd. `qulythuchi`.
    pub app: String,
    /// Tên thiết bị hiện cho máy kia.
    pub alias: String,
    /// Phiên bản lược đồ dữ liệu của app (luật L5).
    pub schema_version: u32,
}

/// Một phiên bản bản ghi trong nhật ký máy này (để app chép ra kho/giao diện của mình).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Change {
    /// Số thứ tự trong nhật ký máy này - app nhớ số lớn nhất đã chép.
    pub seq: u64,
    /// Bảng.
    pub table: String,
    /// Khoá.
    pub key: String,
    /// Nội dung JSON; `None` = đã xoá.
    pub value: Option<serde_json::Value>,
    /// Mốc HLC.
    pub hlc: Hlc,
}

/// Kho tệp khối `blobs/`: rõ `<BLAKE3>`, kho mã hoá `<BLAKE3 có khoá>.tlk`.
#[derive(Debug, Clone)]
struct BlobDir {
    dir: PathBuf,
    fmt: BlobFormat,
}

impl BlobDir {
    fn path(&self, hash: &str) -> PathBuf {
        match &self.fmt {
            BlobFormat::Plain => self.dir.join(hash),
            BlobFormat::Sealed(k) => self.dir.join(k.file_name(hash)),
        }
    }
}

impl FileProvider for BlobDir {
    fn path_of(&self, hash: &str) -> Option<PathBuf> {
        let p = self.path(hash);
        (is_valid_hash(hash) && p.is_file()).then_some(p)
    }

    fn format(&self) -> BlobFormat {
        self.fmt.clone()
    }
}

/// Một thiết bị trong một app (xem tài liệu module).
#[derive(Debug)]
pub struct Node {
    cfg: NodeConfig,
    identity: DeviceIdentity,
    replica: Replica<Arc<dyn RowStore>>,
    devices: Arc<FileDeviceStore>,
    doc_store: DocStore,
    blobs: BlobDir,
    /// `None` = bản trong bộ nhớ không còn đáng tin (phiên bị huỷ, hoảng hoặc ghi đĩa hỏng giữa chừng) ⇒ nạp lại từ đĩa.
    /// Thao tác sửa lấy bản này RA, chỉ trả lại khi bộ nhớ và đĩa đã khớp.
    docs: Mutex<Option<Docs>>,
    limiter: Mutex<AttemptLimiter>,
    /// Xếp hàng các lần chuyển thay khoá của thiết bị khác (kiểm chuỗi + chuyển dưới cùng một khoá, ADR-0010 mục 3).
    rotation: std::sync::Mutex<()>,
}

fn check_name(s: &str, what: &'static str) -> Result<(), Error> {
    if s.is_empty() || s.len() > 256 {
        Err(Error::InvalidInput(what))
    } else {
        Ok(())
    }
}

impl Node {
    /// Mở thiết bị với danh tính `cert_der` + `key_pkcs8_der` (tạo bằng [`DeviceIdentity::generate`] lần đầu, app
    /// lưu khoá trong kho bí mật của hệ điều hành).
    ///
    /// Kho RÕ: bản ghi ở [`FileRowStore`] (`data_dir/rows.jsonl`), `devices.json`, `docs/`, `blobs/` đều là dữ liệu rõ.
    /// App có dữ liệu cần bảo vệ dùng [`Node::open_encrypted`]. `data_dir` đã là kho mã hoá ⇒
    /// [`Error::StorageKeyRequired`].
    pub fn open(
        cfg: NodeConfig,
        cert_der: &[u8],
        key_pkcs8_der: &[u8],
    ) -> Result<Arc<Self>, Error> {
        Self::check_config(&cfg)?;
        vault::refuse_if_vault(&cfg.data_dir)?;
        let identity = DeviceIdentity::from_der(cert_der, key_pkcs8_der)?;
        let store = Arc::new(FileRowStore::open(&cfg.data_dir)?);
        Self::assemble(cfg, store, None, identity)
    }

    /// Như [`Node::open`] nhưng bản ghi nằm trong kho `store` do app cấp (vd. SQLite mã hoá) thay vì
    /// [`FileRowStore`]; `data_dir` vẫn giữ `devices.json`, `docs/`, `blobs/` (rõ - xem
    /// [`Node::open_with_store_encrypted`]).
    ///
    /// App giữ một bản `Arc` của kho để đọc/ghi dữ liệu của mình. App ghi thẳng vào kho (không qua [`Node::write`]) thì
    /// tự cấp [`Hlc`] theo hợp đồng ở [`RowStore`]; [`Node::write`] luôn tạo mốc lớn hơn phiên bản đang có của bản ghi đó.
    /// Mỗi kho chỉ mở bởi MỘT `Node` tại một thời điểm.
    pub fn open_with_store(
        cfg: NodeConfig,
        store: Arc<dyn RowStore>,
        cert_der: &[u8],
        key_pkcs8_der: &[u8],
    ) -> Result<Arc<Self>, Error> {
        Self::check_config(&cfg)?;
        vault::refuse_if_vault(&cfg.data_dir)?;
        let identity = DeviceIdentity::from_der(cert_der, key_pkcs8_der)?;
        Self::assemble(cfg, store, None, identity)
    }

    /// Mở thiết bị trên kho MÃ HOÁ (ADR-0007): mọi tệp trong `data_dir` là AEAD XChaCha20-Poly1305 với khoá con suy từ
    /// `storage_key`; sửa tệp (gồm chèn vân tay vào danh sách thiết bị) ⇒ [`Error::Corrupt`].
    ///
    /// `storage_key` sinh một lần bằng [`StorageKey::generate`], app cất trong kho khoá hệ điều hành cùng khoá thiết bị.
    /// Sai khoá ⇒ [`Error::StorageKey`]. `data_dir` đang là kho rõ của [`Node::open`] ⇒ chuyển sang kho mã hoá ngay lúc
    /// mở (không mất dữ liệu, tắt giữa chừng thì lần mở sau làm tiếp); từ đó [`Node::open`] bị chặn.
    pub fn open_encrypted(
        cfg: NodeConfig,
        storage_key: &StorageKey,
        cert_der: &[u8],
        key_pkcs8_der: &[u8],
    ) -> Result<Arc<Self>, Error> {
        Self::check_config(&cfg)?;
        let identity = DeviceIdentity::from_der(cert_der, key_pkcs8_der)?;
        let v = Self::open_vault(&cfg, storage_key, true)?;
        let store = Arc::new(FileRowStore::open_sealed(&cfg.data_dir, v.clone())?);
        Self::assemble(cfg, store, Some(v), identity)
    }

    /// Như [`Node::open_with_store`] (bản ghi ở kho của app), còn `devices`, `docs/`, `blobs/` trong `data_dir` mã hoá
    /// như [`Node::open_encrypted`]. `rows.jsonl` cũ (nếu có) không bị đụng tới.
    pub fn open_with_store_encrypted(
        cfg: NodeConfig,
        store: Arc<dyn RowStore>,
        storage_key: &StorageKey,
        cert_der: &[u8],
        key_pkcs8_der: &[u8],
    ) -> Result<Arc<Self>, Error> {
        Self::check_config(&cfg)?;
        let identity = DeviceIdentity::from_der(cert_der, key_pkcs8_der)?;
        let v = Self::open_vault(&cfg, storage_key, false)?;
        Self::assemble(cfg, store, Some(v), identity)
    }

    /// Mở/tạo `vault.json` rồi chuyển phần còn rõ sang kho mã hoá (ADR-0007 mục 7).
    fn open_vault(cfg: &NodeConfig, key: &StorageKey, rows: bool) -> Result<Arc<Vault>, Error> {
        let (v, _) = Vault::open_or_create(&cfg.data_dir, key)?;
        crate::store::migrate_plain(&cfg.data_dir, &v, rows)?;
        migrate_blobs(&cfg.data_dir.join("blobs"), &v.blob_key())?;
        Ok(v)
    }

    fn assemble(
        cfg: NodeConfig,
        store: Arc<dyn RowStore>,
        vault: Option<Arc<Vault>>,
        identity: DeviceIdentity,
    ) -> Result<Arc<Self>, Error> {
        let docs_dir = cfg.data_dir.join("docs");
        let blobs_dir = cfg.data_dir.join("blobs");
        std::fs::create_dir_all(&docs_dir).map_err(|e| Error::Io(e.kind()))?;
        std::fs::create_dir_all(&blobs_dir).map_err(|e| Error::Io(e.kind()))?;
        let (devices, doc_store, fmt) = match &vault {
            Some(v) => (
                FileDeviceStore::open_sealed(&cfg.data_dir, v.clone())?,
                DocStore::sealed(docs_dir, v.clone()),
                BlobFormat::Sealed(v.blob_key()),
            ),
            None => {
                remove_stale_imports(&blobs_dir);
                (
                    FileDeviceStore::open(&cfg.data_dir)?,
                    DocStore::plain(docs_dir),
                    BlobFormat::Plain,
                )
            }
        };
        let docs = doc_store.load_all()?;
        let replica = Replica::new(identity.fingerprint(), store);
        Ok(Arc::new(Self {
            cfg,
            identity,
            replica,
            devices: Arc::new(devices),
            doc_store,
            blobs: BlobDir {
                dir: blobs_dir,
                fmt,
            },
            docs: Mutex::new(Some(docs)),
            limiter: Mutex::new(AttemptLimiter::default()),
            rotation: std::sync::Mutex::new(()),
        }))
    }

    /// Kho này có mã hoá không (mở bằng [`Node::open_encrypted`] / [`Node::open_with_store_encrypted`]).
    pub fn is_encrypted(&self) -> bool {
        matches!(self.blobs.fmt, BlobFormat::Sealed(_))
    }

    fn check_config(cfg: &NodeConfig) -> Result<(), Error> {
        check_name(&cfg.app, "app")?;
        if cfg.alias.trim().is_empty() {
            return Err(Error::InvalidInput("alias"));
        }
        Ok(())
    }

    /// Kho bản ghi đang dùng.
    pub fn row_store(&self) -> &Arc<dyn RowStore> {
        self.replica.store()
    }

    /// Vân tay của máy này.
    pub fn fingerprint(&self) -> &str {
        self.identity.fingerprint()
    }

    /// Cấu hình đã mở.
    pub fn config(&self) -> &NodeConfig {
        &self.cfg
    }

    // ---- Bảng ----

    /// Ghi `value` vào `(table, key)`.
    pub fn write(&self, table: &str, key: &str, value: serde_json::Value) -> Result<Hlc, Error> {
        check_name(table, "table")?;
        check_name(key, "key")?;
        self.replica.write(table, key, value, now().1)
    }

    /// Xoá `(table, key)` (bia mộ).
    pub fn delete(&self, table: &str, key: &str) -> Result<Hlc, Error> {
        check_name(table, "table")?;
        check_name(key, "key")?;
        self.replica.delete(table, key, now().1)
    }

    /// Nội dung hiện tại.
    pub fn read(&self, table: &str, key: &str) -> Option<serde_json::Value> {
        self.replica.read(table, key)
    }

    /// Nhật ký máy này sau `after` (tối đa `limit`): mọi thay đổi, kể cả nhận từ máy khác.
    pub fn changes_after(&self, after: u64, limit: usize) -> Vec<Change> {
        self.replica
            .store()
            .changes_after(after, limit)
            .into_iter()
            .map(|(seq, r)| Change {
                seq,
                table: r.table,
                key: r.key,
                value: r.value,
                hlc: r.hlc,
            })
            .collect()
    }

    /// Xoá hẳn bia mộ quá 180 ngày.
    pub fn purge_tombstones(&self) -> Result<usize, Error> {
        self.replica.purge_tombstones(now().1)
    }

    // ---- Tài liệu Automerge ----

    /// Mã các tài liệu.
    pub async fn doc_ids(&self) -> Vec<String> {
        let mut slot = self.docs.lock().await;
        let Ok(docs) = self.take_docs(&mut slot) else {
            return Vec::new();
        };
        slot.insert(docs).keys().cloned().collect()
    }

    /// Bản lưu Automerge của tài liệu `id`.
    pub async fn doc_save(&self, id: &str) -> Option<Vec<u8>> {
        let mut slot = self.docs.lock().await;
        let docs = self.take_docs(&mut slot).ok()?;
        slot.insert(docs).get_mut(id).map(AutoCommit::save)
    }

    /// Gộp bản lưu/thay đổi Automerge `bytes` (do app sửa bằng thư viện Automerge của nó) vào tài liệu `id`.
    pub async fn doc_merge(&self, id: &str, bytes: &[u8]) -> Result<(), Error> {
        check_name(id, "doc id")?;
        let mut incoming =
            AutoCommit::load(bytes).map_err(|_| Error::InvalidInput("bản lưu Automerge"))?;
        let mut slot = self.docs.lock().await;
        let mut docs = self.take_docs(&mut slot)?;
        let doc = docs.entry(id.to_owned()).or_insert_with(AutoCommit::new);
        doc.merge(&mut incoming)
            .map_err(|_| Error::InvalidInput("bản lưu Automerge"))?;
        let saved = doc.save();
        self.doc_store.save(id, &saved)?;
        *slot = Some(docs);
        Ok(())
    }

    /// Lấy tài liệu ra khỏi ô, nạp lại từ đĩa nếu ô trống.
    fn take_docs(&self, slot: &mut Option<Docs>) -> Result<Docs, Error> {
        slot.take().map_or_else(|| self.doc_store.load_all(), Ok)
    }

    async fn save_docs(&self, docs: &mut Docs) -> Result<(), Error> {
        for (id, d) in docs.iter_mut() {
            self.doc_store.save(id, &d.save())?;
        }
        Ok(())
    }

    // ---- Tệp ----

    fn blob(&self, hash: &str) -> PathBuf {
        self.blobs.path(hash)
    }

    /// Chép tệp `src` vào kho tệp (kho mã hoá: mã hoá theo đoạn); trả BLAKE3 (app lưu mã này trong bản ghi).
    pub async fn file_import(&self, src: &Path) -> Result<String, Error> {
        match &self.blobs.fmt {
            BlobFormat::Plain => self.import_plain(src).await,
            BlobFormat::Sealed(k) => self.import_sealed(src, k.clone()).await,
        }
    }

    /// Kho rõ: MỘT lượt đọc - chép sang tệp tạm tên ngẫu nhiên và băm cùng lúc, rồi đổi tên thành `<BLAKE3>` (đã có ⇒ bỏ
    /// tệp tạm). Tệp tạm sót lại do tắt giữa chừng bị dọn lúc mở kho.
    async fn import_plain(&self, src: &Path) -> Result<String, Error> {
        let mut rnd = [0u8; 16];
        getrandom::fill(&mut rnd).map_err(|_| Error::Rng)?;
        let tmp = self
            .blobs
            .dir
            .join(format!("{}.import", crate::store::hex(&rnd)));
        let (s, t) = (src.to_owned(), tmp.clone());
        let done = tokio::task::spawn_blocking(move || file::copy_with_manifest(&s, &t))
            .await
            .map_err(|_| Error::Internal)
            .and_then(|r| r);
        let m = match done {
            Ok(m) => m,
            Err(e) => {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(e);
            }
        };
        let dest = self.blob(&m.hash);
        if tokio::fs::try_exists(&dest).await.unwrap_or(false) {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Ok(m.hash);
        }
        tokio::fs::rename(&tmp, &dest)
            .await
            .map_err(|e| Error::Io(e.kind()))?;
        sync_dir(&self.blobs.dir);
        Ok(m.hash)
    }

    /// Kho mã hoá: BLAKE3 nằm trong AAD của mọi đoạn nên phải băm trước, rồi mã hoá ở lượt đọc thứ hai (kiểm lại từng khối).
    async fn import_sealed(&self, src: &Path, k: BlobKey) -> Result<String, Error> {
        let m = Manifest::of_file(src).await?;
        let dest = self.blob(&m.hash);
        if tokio::fs::try_exists(&dest).await.unwrap_or(false) {
            return Ok(m.hash);
        }
        let mut tmp = dest.clone().into_os_string();
        tmp.push(".import");
        let tmp = PathBuf::from(tmp);
        let (s, t, m2) = (src.to_owned(), tmp.clone(), m.clone());
        let done = tokio::task::spawn_blocking(move || file::seal_file(&s, &t, &k, &m2))
            .await
            .map_err(|_| Error::Internal)
            .and_then(|r| r);
        if let Err(e) = done {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e);
        }
        tokio::fs::rename(&tmp, &dest)
            .await
            .map_err(|e| Error::Io(e.kind()))?;
        sync_dir(&self.blobs.dir);
        Ok(m.hash)
    }

    /// Đường dẫn tệp RÕ có BLAKE3 `hash` nếu đã có đủ trong kho. Kho mã hoá luôn `None` (không có tệp rõ để trỏ tới) -
    /// dùng [`Node::file_has`] + [`Node::file_export`].
    pub fn file_path(&self, hash: &str) -> Option<PathBuf> {
        if self.is_encrypted() {
            return None;
        }
        self.blobs.path_of(hash)
    }

    /// Kho đã có đủ tệp BLAKE3 `hash` chưa (cả kho rõ lẫn mã hoá).
    pub fn file_has(&self, hash: &str) -> bool {
        self.blobs.path_of(hash).is_some()
    }

    /// Chép tệp BLAKE3 `hash` ra `dest` (kho mã hoá: giải mã), qua tệp tạm cạnh `dest`, kiểm BLAKE3 rồi đổi tên nguyên
    /// tử (thay `dest` cũ). Chưa có tệp ⇒ `Error::Io(NotFound)`; tệp trong kho bị sửa ⇒ [`Error::Corrupt`].
    pub async fn file_export(&self, hash: &str, dest: &Path) -> Result<(), Error> {
        if !is_valid_hash(hash) {
            return Err(Error::InvalidInput("BLAKE3"));
        }
        let src = self
            .blobs
            .path_of(hash)
            .ok_or(Error::Io(std::io::ErrorKind::NotFound))?;
        let name = dest
            .file_name()
            .ok_or(Error::InvalidInput("đường dẫn đích"))?
            .to_os_string();
        let mut tmp_name = name;
        tmp_name.push(".tsulink-export");
        let tmp = dest.with_file_name(tmp_name);
        let (fmt, h, t) = (self.blobs.fmt.clone(), hash.to_owned(), tmp.clone());
        let done = tokio::task::spawn_blocking(move || export_blocking(&src, &t, &fmt, &h))
            .await
            .map_err(|_| Error::Internal)
            .and_then(|r| r);
        if let Err(e) = done {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        std::fs::rename(&tmp, dest).map_err(|e| Error::Io(e.kind()))?;
        if let Some(d) = dest.parent() {
            sync_dir(d);
        }
        Ok(())
    }

    // ---- Thiết bị ----

    /// Thiết bị đã ghép đôi.
    pub fn devices(&self) -> Vec<PairedDevice> {
        self.devices.list()
    }

    /// Gỡ thiết bị (hết tin cậy ngay - mTLS đọc thẳng kho).
    pub fn remove_device(&self, fingerprint: &str) -> Result<bool, Error> {
        self.devices.remove(fingerprint)
    }

    /// Đặt quyền GHI của thiết bị `fingerprint` ở máy này (ADR-0008); trả `false` nếu không có thiết bị đó. Đổi quyền thực
    /// sự ⇒ đặt lại con trỏ nhật ký của thiết bị đó: phiên kế tiếp tải lại từ đầu và gộp các bản ghi trước đây bị bỏ.
    pub fn set_device_access(&self, fingerprint: &str, access: Access) -> Result<bool, Error> {
        access.validate()?;
        let Some(mut d) = self.devices.get(fingerprint) else {
            return Ok(false);
        };
        if d.access == access {
            return Ok(true);
        }
        // Con trỏ trước, quyền sau: tắt giữa chừng thì chỉ tải lại thừa, không bỏ sót bản ghi.
        if self.replica.store().cursor(fingerprint).is_some() {
            self.replica.store().set_cursor(
                fingerprint,
                Cursor {
                    log: String::new(),
                    seq: 0,
                },
            )?;
        }
        d.access = access;
        self.devices.upsert(d)?;
        Ok(true)
    }

    /// Nhật ký thay khoá của thiết bị khác (mới nhất trước; giữ 180 ngày). App `MUST` hiện mỗi mục mới cho người dùng
    /// ("Điện thoại của An vừa đổi khoá bảo mật") - cách duy nhất phát hiện kẻ giữ khoá cũ thay khoá trước chủ thật (ADR-0010).
    pub fn key_rotations(&self) -> Vec<RetiredDevice> {
        let mut v: Vec<_> = self
            .devices
            .retired()
            .into_iter()
            .rev() // ghi sau trước: cùng giây vẫn đúng thứ tự
            .filter(|r| r.replaced_by.is_some())
            .collect();
        v.sort_by_key(|r| std::cmp::Reverse(r.at));
        v
    }

    /// Thay khoá CỦA MÁY NÀY (ADR-0010 mục 5): trả danh tính mới; `Node` đang mở KHÔNG đổi. App lưu danh tính mới vào kho
    /// khoá hệ điều hành TRƯỚC, rồi đóng `Node` này và mở lại bằng danh tính mới. Thiết bị đã ghép đôi chuyển sang vân tay mới
    /// ở lần nối kế (giữ tên, quyền, con trỏ); mã QR/so mã số sau đó dùng vân tay mới.
    pub fn rotate_identity(&self) -> Result<DeviceIdentity, Error> {
        self.identity.rotate()
    }

    /// Sau bắt tay: vân tay của kết nối đã ghép đôi ⇒ dùng luôn; chưa ghim nhưng mang lời thay khoá hợp lệ ⇒ chuyển kho thiết bị
    /// sang vân tay mới rồi dùng (ADR-0010 mục 3). Kiểm lại chuỗi và chuyển dưới cùng một khoá: gỡ thiết bị chen giữa ⇒ từ chối.
    fn adopt_peer(&self, conn: &PeerConnection, expected: Option<&str>) -> Result<String, Error> {
        let new = conn.fingerprint.clone();
        if self.devices.get(&new).is_some() && expected.is_none_or(|e| e == new) {
            return Ok(new);
        }
        let _g = self.rotation.lock().unwrap_or_else(|e| e.into_inner());
        let pins = PinsFromStore(self.devices.clone());
        let old = conn
            .rotated_from(&pins, expected)
            .ok_or(Error::PairingRejected)?;
        // Con trỏ trước, kho thiết bị sau: tắt giữa chừng thì vân tay cũ còn nguyên, con trỏ thừa vô hại.
        if let Some(c) = self.replica.store().cursor(&old) {
            self.replica.store().set_cursor(&new, c)?;
        }
        if !self.devices.replace(&old, &new, now().0)? {
            return Err(Error::PairingRejected);
        }
        Ok(new)
    }

    /// Gỡ thiết bị không đồng bộ quá 180 ngày.
    pub fn prune_stale_devices(&self) -> Result<usize, Error> {
        self.devices.prune_stale(now().0)
    }

    // ---- Ghép đôi ----

    /// Mở cổng ghép đôi tạm trên `port` (0 = hệ điều hành chọn) mọi giao diện.
    pub async fn pairing_host(self: &Arc<Self>, port: u16) -> Result<PairingHostHandle, Error> {
        let me = self.clone();
        let host = spawn(async move {
            PairingHost::bind(
                &me.identity,
                SocketAddr::new(IpAddr::from([0u8, 0, 0, 0]), port),
            )
            .await
        })
        .await?;
        Ok(PairingHostHandle {
            node: self.clone(),
            port: host.local_addr()?.port(),
            host: Arc::new(Mutex::new(host)),
            offer: Arc::new(std::sync::Mutex::new(None)),
        })
    }

    /// Quét QR của máy kia và ghép đôi.
    pub async fn join_qr(
        self: &Arc<Self>,
        uri: String,
        cancel: Option<CancelToken>,
    ) -> Result<PairedDevice, Error> {
        let me = self.clone();
        spawn(with_cancel(cancel, async move {
            crate::session::join_qr(
                &me.identity,
                &uri,
                &me.cfg.alias,
                me.devices.as_ref(),
                now().0,
            )
            .await
        }))
        .await
    }

    /// Nối tới cổng ghép đôi `addr` để so mã số (khi không quét được QR).
    pub async fn join_sas(
        self: &Arc<Self>,
        addr: SocketAddr,
        cancel: Option<CancelToken>,
    ) -> Result<SasHandle, Error> {
        let me = self.clone();
        let s = spawn(with_cancel(cancel, async move {
            crate::session::join_sas(&me.identity, addr, &me.cfg.alias).await
        }))
        .await?;
        Ok(SasHandle::new(self.clone(), s))
    }

    // ---- Đồng bộ ----

    /// Đồng bộ (bên gọi) với thiết bị đã ghép đôi `peer` ở `addr`; xin thêm các tệp `wanted` (BLAKE3) còn thiếu.
    pub async fn sync_with(
        self: &Arc<Self>,
        peer: String,
        addr: SocketAddr,
        wanted: Vec<String>,
        progress: Option<ProgressFn>,
        cancel: Option<CancelToken>,
    ) -> Result<SyncReport, Error> {
        if !crate::is_valid_fingerprint(&peer) {
            return Err(Error::BadFingerprint);
        }
        if self.devices.get(&peer).is_none() {
            return Err(Error::PairingRejected);
        }
        let me = self.clone();
        spawn(with_cancel(cancel, async move {
            let pins = Arc::new(PinsFromStore(me.devices.clone()));
            let mut conn = connect_rotating(&me.identity, &peer, pins, addr).await?;
            let peer = me.adopt_peer(&conn, Some(&peer))?;
            me.run_session(&mut conn.stream, Role::Initiator, &peer, wanted, progress)
                .await
        }))
        .await
    }

    /// Mở cổng đồng bộ trên `port` (0 = hệ điều hành chọn). Cổng tự hết hạn sau 10 phút không có kết nối (L4).
    pub async fn listen(self: &Arc<Self>, port: u16) -> Result<SyncListener, Error> {
        let me = self.clone();
        let l = spawn(async move {
            Listener::bind(
                &me.identity,
                Arc::new(PinsFromStore(me.devices.clone())),
                SocketAddr::new(IpAddr::from([0u8, 0, 0, 0]), port),
            )
            .await
        })
        .await?;
        Ok(SyncListener {
            node: self.clone(),
            port: l.local_addr()?.port(),
            inner: Arc::new(Mutex::new(l)),
        })
    }

    async fn run_session<S>(
        &self,
        s: &mut S,
        role: Role,
        peer: &str,
        wanted: Vec<String>,
        progress: Option<ProgressFn>,
    ) -> Result<SyncReport, Error>
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    {
        let mut wanted_paths = Vec::new();
        for h in wanted {
            if !is_valid_hash(&h) {
                return Err(Error::InvalidInput("BLAKE3"));
            }
            if !self.file_has(&h) {
                let p = self.blob(&h);
                wanted_paths.push((h, p));
            }
        }
        let provider = self.blobs.clone();
        let cfg = SyncConfig {
            app: self.cfg.app.clone(),
            schema_version: self.cfg.schema_version,
        };
        let mut progress = progress.unwrap_or_else(|| Box::new(|_: &str, _, _| {}));
        // Quyền theo vân tay mTLS của kết nối, đọc lúc bắt đầu phiên (ADR-0008). Không có (vừa bị gỡ) ⇒ không nhận gì.
        let access = self
            .devices
            .get(peer)
            .map_or(Access::ReadOnly, |d| d.access);
        let mut slot = self.docs.lock().await;
        let mut docs = self.take_docs(&mut slot)?;
        let rep = crate::sync::run(
            s,
            role,
            &cfg,
            peer,
            SyncData {
                replica: &self.replica,
                docs: &mut docs,
                files: &provider,
                wanted: wanted_paths,
                access,
            },
            now().1,
            &mut *progress,
        )
        .await;
        // Tài liệu đã gộp tới đâu thì lưu tới đó, kể cả khi phiên đứt giữa chừng.
        self.save_docs(&mut docs).await?;
        *slot = Some(docs);
        drop(slot);
        let rep = rep?;
        self.devices.touch(peer, now().0)?;
        Ok(rep)
    }

    // ---- Khám phá ----

    /// Bắt đầu khám phá thiết bị cùng app trên mạng nội bộ.
    pub fn discovery(self: &Arc<Self>) -> Result<DiscoveryHandle, Error> {
        let _g = runtime()?.enter();
        let d = Discovery::start(
            &self.cfg.app,
            self.fingerprint(),
            Arc::new(PinsFromStore(self.devices.clone())),
        )?;
        Ok(DiscoveryHandle {
            node: self.clone(),
            inner: Arc::new(Mutex::new(d)),
        })
    }
}

/// Ghi tệp trong kho ra `tmp` (rõ: chép + kiểm BLAKE3; mã hoá: giải mã từng đoạn), `fsync`.
fn export_blocking(src: &Path, tmp: &Path, fmt: &BlobFormat, hash: &str) -> Result<(), Error> {
    use std::io::{Read, Write};
    let io = |e: std::io::Error| Error::Io(e.kind());
    let mut w = std::io::BufWriter::new(std::fs::File::create(tmp).map_err(io)?);
    match fmt {
        BlobFormat::Plain => {
            let mut rd = std::fs::File::open(src).map_err(io)?;
            let mut h = blake3::Hasher::new();
            let mut buf = vec![0u8; file::CHUNK_SIZE];
            loop {
                let n = rd.read(&mut buf).map_err(io)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                w.write_all(&buf[..n]).map_err(io)?;
            }
            if h.finalize().to_hex().as_str() != hash {
                return Err(Error::Corrupt("tệp trong kho"));
            }
        }
        BlobFormat::Sealed(k) => {
            file::sealed_manifest(src, k, hash, Some(&mut w))?;
        }
    }
    w.into_inner()
        .map_err(|e| io(e.into_error()))?
        .sync_all()
        .map_err(io)
}

/// Kho rõ: xoá tệp tạm nhập (`<ngẫu nhiên>.import`) sót lại do tắt giữa lúc [`Node::file_import`]. Lỗi bỏ qua (chỉ tốn chỗ).
fn remove_stale_imports(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".import") && !name.contains(".tlk") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Chuyển tệp khối rõ `blobs/<BLAKE3>` sang kho mã hoá (ADR-0007 mục 7): ghi bản mã qua tệp tạm, đổi tên, RỒI xoá bản
/// rõ. Tệp rõ không khớp tên (hỏng) và tệp tạm/nhận dở rõ bị xoá - lấy lại được từ máy kia.
fn migrate_blobs(dir: &Path, k: &BlobKey) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::Io(e.kind());
    let gone = |r: std::io::Result<()>| match r {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
        _ => Ok(()),
    };
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    let names: Vec<String> = rd
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    // Lượt 1: dọn tệp tạm (tạm của lần chuyển dở trùng tên với tạm lượt 2 sắp ghi).
    for name in &names {
        let sealed_tmp = name.ends_with(".migrate") || name.ends_with(".tlk.import");
        let plain_tmp = !name.contains(".tlk")
            && (name.ends_with(file::PART_SUFFIX) || name.ends_with(".import"));
        if sealed_tmp || plain_tmp {
            gone(std::fs::remove_file(dir.join(name)))?;
        }
    }
    // Lượt 2: tệp rõ `<BLAKE3>` ⇒ bản mã.
    for name in names.iter().filter(|n| is_valid_hash(n)) {
        let p = dir.join(name);
        if !p.is_file() {
            continue;
        }
        let m = file::plain_manifest(&p)?;
        if m.hash == *name {
            let dest = dir.join(k.file_name(name));
            let mut tmp = dest.clone().into_os_string();
            tmp.push(".migrate");
            let tmp = PathBuf::from(tmp);
            file::seal_file(&p, &tmp, k, &m)?;
            std::fs::rename(&tmp, &dest).map_err(io)?;
            sync_dir(dir);
        }
        gone(std::fs::remove_file(&p))?;
    }
    sync_dir(dir);
    Ok(())
}

/// Địa chỉ mạng nội bộ của máy này (để đưa vào QR). Bỏ loopback và địa chỉ công cộng (L1).
pub fn local_ips() -> Vec<IpAddr> {
    let mut v: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .map(|i| i.ip())
        .filter(|ip| addr::is_local_network(*ip))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Cổng ghép đôi đang mở.
#[derive(Debug, Clone)]
pub struct PairingHostHandle {
    node: Arc<Node>,
    // Cổng giữ sẵn: `accept_*` giữ khoá `host` suốt lúc chờ, hỏi cổng qua khoá thì treo tới khi chờ xong.
    port: u16,
    host: Arc<Mutex<PairingHost>>,
    offer: Arc<std::sync::Mutex<Option<PairingOffer>>>,
}

impl PairingHostHandle {
    /// Cổng đang nghe.
    pub async fn port(&self) -> Result<u16, Error> {
        Ok(self.port)
    }

    /// Tạo URI cho mã QR (mã một lần mới, hạn 120 giây). `ips` rỗng ⇒ dùng [`local_ips`].
    pub async fn qr_uri(&self, ips: Vec<IpAddr>) -> Result<String, Error> {
        let ips = if ips.is_empty() { local_ips() } else { ips };
        if ips.is_empty() {
            return Err(Error::Io(std::io::ErrorKind::AddrNotAvailable));
        }
        // Không qua khoá `host` (xem trường `port`): tạo mã mới được cả khi đang chờ quét mã cũ.
        let offer = PairingOffer::new(
            &self.node.cfg.app,
            self.node.fingerprint(),
            ips.iter()
                .map(|ip| SocketAddr::new(*ip, self.port))
                .collect(),
            now().0,
        )?;
        let uri = offer.to_uri();
        *self.offer.lock().unwrap_or_else(|e| e.into_inner()) = Some(offer);
        Ok(uri)
    }

    /// Chờ máy kia quét QR vừa tạo (tới khi mã hết hạn).
    pub async fn accept_qr(&self, cancel: Option<CancelToken>) -> Result<PairedDevice, Error> {
        let offer = self
            .offer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .ok_or(Error::InvalidInput("chưa tạo mã QR"))?;
        let (node, host) = (self.node.clone(), self.host.clone());
        spawn(with_cancel(cancel, async move {
            let mut limiter = node.limiter.lock().await;
            host.lock()
                .await
                .accept_qr(
                    offer,
                    &node.cfg.alias,
                    node.devices.as_ref(),
                    &mut limiter,
                    || now().0,
                )
                .await
        }))
        .await
    }

    /// Chờ máy kia nối để so mã số, tối đa `wait_secs` giây.
    pub async fn accept_sas(
        &self,
        wait_secs: u64,
        cancel: Option<CancelToken>,
    ) -> Result<SasHandle, Error> {
        let (node, host) = (self.node.clone(), self.host.clone());
        let s = spawn(with_cancel(cancel, async move {
            host.lock()
                .await
                .accept_sas(&node.cfg.alias, Duration::from_secs(wait_secs.min(600)))
                .await
        }))
        .await?;
        Ok(SasHandle::new(self.node.clone(), s))
    }
}

/// Phiên so mã số đang chờ người dùng xác nhận.
#[derive(Debug, Clone)]
pub struct SasHandle {
    node: Arc<Node>,
    code: String,
    peer_alias: String,
    peer_fingerprint: String,
    inner: Arc<std::sync::Mutex<Option<SasSession>>>,
}

impl SasHandle {
    fn new(node: Arc<Node>, s: SasSession) -> Self {
        Self {
            node,
            code: s.code().to_owned(),
            peer_alias: s.peer_alias().to_owned(),
            peer_fingerprint: s.peer_fingerprint().to_owned(),
            inner: Arc::new(std::sync::Mutex::new(Some(s))),
        }
    }

    /// Mã 6 chữ số để hai người so.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Tên máy kia.
    pub fn peer_alias(&self) -> &str {
        &self.peer_alias
    }

    /// Vân tay máy kia.
    pub fn peer_fingerprint(&self) -> &str {
        &self.peer_fingerprint
    }

    /// Người dùng bấm "Khớp" (`true`) hoặc "Không khớp" (`false`). Chỉ gọi được một lần.
    pub async fn finish(&self, confirmed: bool) -> Result<PairedDevice, Error> {
        let s = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .ok_or(Error::Closed)?;
        let node = self.node.clone();
        spawn(async move {
            let mut limiter = node.limiter.lock().await;
            s.finish(confirmed, node.devices.as_ref(), &mut limiter, now().0)
                .await
        })
        .await
    }
}

/// Cổng đồng bộ đang mở.
#[derive(Debug, Clone)]
pub struct SyncListener {
    node: Arc<Node>,
    // Cổng giữ sẵn: `serve_one` giữ khoá `inner` suốt lúc chờ kết nối (lỗi thật bắt ở CI .NET: hỏi cổng sau khi đã
    // gọi `serve_one` treo 10 phút).
    port: u16,
    inner: Arc<Mutex<Listener>>,
}

/// Kết quả một phiên phía bên nghe.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ServedSync {
    /// Vân tay máy vừa đồng bộ.
    pub peer: String,
    /// Kết quả.
    pub report: SyncReport,
}

impl SyncListener {
    /// Cổng đang nghe.
    pub async fn port(&self) -> Result<u16, Error> {
        Ok(self.port)
    }

    /// Chờ một thiết bị đã ghép đôi nối tới rồi đồng bộ trọn một phiên (bên nghe).
    pub async fn serve_one(
        &self,
        wanted: Vec<String>,
        progress: Option<ProgressFn>,
        cancel: Option<CancelToken>,
    ) -> Result<ServedSync, Error> {
        let (node, inner) = (self.node.clone(), self.inner.clone());
        spawn(with_cancel(cancel, async move {
            let mut conn = inner.lock().await.accept().await?;
            let peer = node.adopt_peer(&conn, None)?;
            let report = node
                .run_session(&mut conn.stream, Role::Responder, &peer, wanted, progress)
                .await?;
            Ok(ServedSync { peer, report })
        }))
        .await
    }
}

/// Khám phá đang chạy.
#[derive(Debug, Clone)]
pub struct DiscoveryHandle {
    node: Arc<Node>,
    inner: Arc<Mutex<Discovery>>,
}

impl DiscoveryHandle {
    /// Rao máy này (cổng đồng bộ `port`) trên mọi giao diện; trả số giao diện gửi được.
    pub async fn announce(&self, port: u16) -> Result<usize, Error> {
        let msg = Announcement::new(
            &self.node.cfg.app,
            &self.node.cfg.alias,
            self.node.fingerprint(),
            port,
        );
        let inner = self.inner.clone();
        spawn(async move { Ok(inner.lock().await.announce(&msg).await) }).await
    }

    /// Thiết bị kế tiếp nghe thấy, chờ tối đa `wait_ms`; `None` nếu hết giờ.
    pub async fn next(
        &self,
        wait_ms: u64,
        cancel: Option<CancelToken>,
    ) -> Result<Option<DiscoveredPeer>, Error> {
        let inner = self.inner.clone();
        spawn(with_cancel(cancel, async move {
            let mut d = inner.lock().await;
            Ok(
                tokio::time::timeout(Duration::from_millis(wait_ms), d.next())
                    .await
                    .ok()
                    .flatten(),
            )
        }))
        .await
    }
}

#[cfg(test)]
mod tests;
