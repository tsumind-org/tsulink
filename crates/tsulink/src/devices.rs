//! Danh sách thiết bị đã ghép đôi (`LOCAL_SYNC.md` mục 3): app cấp kho lưu (trait [`DeviceStore`]), xem/xoá được
//! trong Cài đặt; thiết bị không đồng bộ quá [`STALE_AFTER_SECS`] tự bị gỡ. [`PinsFromStore`] nối kho vào bộ ghim
//! mTLS ([`crate::tls::PeerPins`]) nên gỡ thiết bị có hiệu lực ngay ở kết nối kế tiếp.

use crate::Error;
use crate::tls::PeerPins;
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

/// 180 ngày không đồng bộ ⇒ tự gỡ.
pub const STALE_AFTER_SECS: u64 = 180 * 24 * 3600;

/// Một thiết bị đã ghép đôi.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PairedDevice {
    /// Vân tay chứng thư (hex HOA).
    pub fingerprint: String,
    /// Tên hiển thị bên kia tự khai (≤ 64 ký tự) - chỉ để hiện, không dùng để xác thực.
    pub alias: String,
    /// Thời điểm ghép đôi (giây Unix).
    pub paired_at: u64,
    /// Lần đồng bộ gần nhất (giây Unix); bằng `paired_at` khi chưa đồng bộ lần nào.
    pub last_sync_at: u64,
    /// Máy này nhận gì từ thiết bị đó (ADR-0008). Kho cũ thiếu trường ⇒ [`Access::ReadWrite`].
    #[serde(default)]
    pub access: Access,
}

/// Tối đa bấy nhiêu bảng (và bấy nhiêu tài liệu) trong [`Access::Limited`].
pub const MAX_ACCESS_NAMES: usize = 256;
/// Độ dài tối đa (byte) của một tên bảng/mã tài liệu trong [`Access::Limited`].
pub const MAX_ACCESS_NAME_LEN: usize = 256;

/// Quyền GHI của một thiết bị đã ghép đôi, kiểm ở bên NHẬN theo vân tay mTLS của kết nối (ADR-0008). Máy này luôn GỬI đủ
/// dữ liệu cho thiết bị đó; quyền chỉ quyết máy này nhận bản ghi và thay đổi tài liệu nào từ nó. Tệp (BLAKE3) không giới hạn.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Access {
    /// Nhận mọi bản ghi, mọi tài liệu (mặc định, như trước 0.12.0).
    #[default]
    ReadWrite,
    /// Không nhận bản ghi hay thay đổi tài liệu nào.
    ReadOnly,
    /// Chỉ nhận bản ghi của các bảng `tables` và thay đổi của các tài liệu có mã trong `docs` (so khớp đúng chuỗi).
    Limited {
        /// Bảng được ghi.
        #[serde(default)]
        tables: Vec<String>,
        /// Mã tài liệu Automerge được ghi.
        #[serde(default)]
        docs: Vec<String>,
    },
}

impl Access {
    /// Nhận bản ghi (kể cả bia mộ) của `table` từ thiết bị này?
    pub fn can_write_table(&self, table: &str) -> bool {
        match self {
            Self::ReadWrite => true,
            Self::ReadOnly => false,
            Self::Limited { tables, .. } => tables.iter().any(|t| t == table),
        }
    }

    /// Nhận thay đổi của tài liệu `id` từ thiết bị này?
    pub fn can_write_doc(&self, id: &str) -> bool {
        match self {
            Self::ReadWrite => true,
            Self::ReadOnly => false,
            Self::Limited { docs, .. } => docs.iter().any(|d| d == id),
        }
    }

    /// Kiểm giới hạn của [`Access::Limited`]: ≤ [`MAX_ACCESS_NAMES`] tên mỗi loại, mỗi tên 1-[`MAX_ACCESS_NAME_LEN`] byte,
    /// không trùng.
    pub fn validate(&self) -> Result<(), Error> {
        let Self::Limited { tables, docs } = self else {
            return Ok(());
        };
        for names in [tables, docs] {
            if names.len() > MAX_ACCESS_NAMES {
                return Err(Error::InvalidInput("quá nhiều tên trong quyền"));
            }
            let mut seen = std::collections::BTreeSet::new();
            for n in names {
                if n.is_empty() || n.len() > MAX_ACCESS_NAME_LEN {
                    return Err(Error::InvalidInput("tên trong quyền"));
                }
                if !seen.insert(n.as_str()) {
                    return Err(Error::InvalidInput("tên trùng trong quyền"));
                }
            }
        }
        Ok(())
    }
}

/// Bản ghi thiết bị vừa ghép đôi: giữ quyền đang có nếu vân tay đã có trong kho (ghép lại không nâng quyền, ADR-0008).
pub(crate) fn paired_now(
    store: &dyn DeviceStore,
    fingerprint: String,
    alias: String,
    now: u64,
) -> PairedDevice {
    let access = store
        .get(&fingerprint)
        .map(|d| d.access)
        .unwrap_or_default();
    PairedDevice {
        fingerprint,
        alias,
        paired_at: now,
        last_sync_at: now,
        access,
    }
}

/// Kho thiết bị đã ghép đôi do app cấp (mỗi app một kho). Cài đặt phải an toàn luồng.
pub trait DeviceStore: Send + Sync + std::fmt::Debug {
    /// Toàn bộ thiết bị.
    fn list(&self) -> Vec<PairedDevice>;
    /// Thêm hoặc thay theo vân tay (ghi bền vững trước khi trả về).
    fn upsert(&self, device: PairedDevice) -> Result<(), Error>;
    /// Gỡ theo vân tay; trả `true` nếu có.
    fn remove(&self, fingerprint: &str) -> Result<bool, Error>;

    /// Tìm theo vân tay.
    fn get(&self, fingerprint: &str) -> Option<PairedDevice> {
        self.list()
            .into_iter()
            .find(|d| d.fingerprint == fingerprint)
    }

    /// Ghi nhận vừa đồng bộ xong với thiết bị.
    fn touch(&self, fingerprint: &str, now: u64) -> Result<(), Error> {
        match self.get(fingerprint) {
            Some(mut d) => {
                d.last_sync_at = now;
                self.upsert(d)
            }
            None => Ok(()),
        }
    }

    /// Gỡ thiết bị không đồng bộ quá 180 ngày; trả số thiết bị đã gỡ.
    fn prune_stale(&self, now: u64) -> Result<usize, Error> {
        let stale: Vec<_> = self
            .list()
            .into_iter()
            .filter(|d| now.saturating_sub(d.last_sync_at) > STALE_AFTER_SECS)
            .collect();
        for d in &stale {
            self.remove(&d.fingerprint)?;
        }
        Ok(stale.len())
    }
}

/// Kho trong bộ nhớ (test, hoặc app tự đồng bộ ra kho thật).
#[derive(Debug, Default)]
pub struct InMemoryDeviceStore(RwLock<BTreeMap<String, PairedDevice>>);

impl DeviceStore for InMemoryDeviceStore {
    fn list(&self) -> Vec<PairedDevice> {
        self.0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect()
    }

    fn upsert(&self, device: PairedDevice) -> Result<(), Error> {
        self.0
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(device.fingerprint.clone(), device);
        Ok(())
    }

    fn remove(&self, fingerprint: &str) -> Result<bool, Error> {
        Ok(self
            .0
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(fingerprint)
            .is_some())
    }
}

/// Bộ ghim mTLS đọc thẳng từ kho thiết bị.
#[derive(Debug, Clone)]
pub struct PinsFromStore(pub Arc<dyn DeviceStore>);

impl PeerPins for PinsFromStore {
    fn is_paired(&self, fingerprint: &str) -> bool {
        self.0.get(fingerprint).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(c: char, t: u64) -> PairedDevice {
        PairedDevice {
            fingerprint: c.to_string().repeat(64),
            alias: c.into(),
            paired_at: t,
            last_sync_at: t,
            access: Access::ReadWrite,
        }
    }

    #[test]
    fn quyen_json_va_mac_dinh() {
        // Kho cũ (trước 0.12.0) không có `access` ⇒ đọc/ghi.
        let old: PairedDevice = serde_json::from_str(
            r#"{"fingerprint":"AA","alias":"a","paired_at":1,"last_sync_at":2}"#,
        )
        .unwrap();
        assert_eq!(old.access, Access::ReadWrite);
        let ro = serde_json::to_string(&Access::ReadOnly).unwrap();
        assert_eq!(ro, r#"{"mode":"read_only"}"#);
        let lim: Access = serde_json::from_str(r#"{"mode":"limited","tables":["notes"]}"#).unwrap();
        assert!(lim.can_write_table("notes"));
        assert!(!lim.can_write_table("accounts"));
        assert!(!lim.can_write_doc("notes"));
        assert!(!Access::ReadOnly.can_write_table("notes"));
        assert!(Access::ReadWrite.can_write_doc("x"));
        assert!(serde_json::from_str::<Access>(r#"{"mode":"admin"}"#).is_err());
    }

    #[test]
    fn kiem_gioi_han_quyen() {
        let lim = |t: Vec<&str>| Access::Limited {
            tables: t.into_iter().map(String::from).collect(),
            docs: vec![],
        };
        assert!(lim(vec!["a", "b"]).validate().is_ok());
        assert!(lim(vec![""]).validate().is_err());
        assert!(lim(vec!["a", "a"]).validate().is_err());
        let long = "x".repeat(MAX_ACCESS_NAME_LEN + 1);
        assert!(lim(vec![&long]).validate().is_err());
        let many: Vec<String> = (0..=MAX_ACCESS_NAMES).map(|i| i.to_string()).collect();
        assert!(
            lim(many.iter().map(String::as_str).collect())
                .validate()
                .is_err()
        );
    }

    #[test]
    fn ghep_lai_giu_quyen() {
        let s = InMemoryDeviceStore::default();
        let mut d = dev('A', 0);
        d.access = Access::ReadOnly;
        s.upsert(d).unwrap();
        let again = paired_now(&s, "A".repeat(64), "a2".into(), 9);
        assert_eq!(again.access, Access::ReadOnly);
        assert_eq!(again.paired_at, 9);
        assert_eq!(
            paired_now(&s, "B".repeat(64), "b".into(), 9).access,
            Access::ReadWrite
        );
    }

    #[test]
    fn them_go_va_tu_go_sau_180_ngay() {
        let s = Arc::new(InMemoryDeviceStore::default());
        s.upsert(dev('A', 0)).unwrap();
        s.upsert(dev('B', 0)).unwrap();
        let pins = PinsFromStore(s.clone());
        assert!(pins.is_paired(&"A".repeat(64)));
        s.touch(&"B".repeat(64), STALE_AFTER_SECS).unwrap();
        assert_eq!(s.prune_stale(STALE_AFTER_SECS + 1).unwrap(), 1);
        assert!(!pins.is_paired(&"A".repeat(64)), "gỡ có hiệu lực ngay");
        assert!(pins.is_paired(&"B".repeat(64)));
        assert!(s.remove(&"B".repeat(64)).unwrap());
        assert!(s.list().is_empty());
    }
}
