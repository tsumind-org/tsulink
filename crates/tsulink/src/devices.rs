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

/// Vân tay đã thôi tin cậy: bị thay bằng khoá mới (ADR-0010) hoặc đã gỡ. Giữ [`STALE_AFTER_SECS`] chỉ để TỪ CHỐI - không bao giờ
/// làm gốc hay đích của chuỗi thay khoá. Mục có `replaced_by` cũng là nhật ký thay khoá app phải hiện cho người dùng.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RetiredDevice {
    /// Vân tay cũ.
    pub fingerprint: String,
    /// Vân tay mới nếu bị thay bằng thay khoá; `None` = đã gỡ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
    /// Tên hiển thị lúc đó.
    pub alias: String,
    /// Thời điểm (giây Unix).
    pub at: u64,
}

/// Danh sách thiết bị + danh sách đã thôi tin cậy - phần dùng chung của các kho trong thư viện.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeviceState {
    pub(crate) devices: BTreeMap<String, PairedDevice>,
    pub(crate) retired: Vec<RetiredDevice>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct DeviceFile {
    devices: Vec<PairedDevice>,
    #[serde(default)]
    retired: Vec<RetiredDevice>,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum DeviceFileAny {
    /// Khuôn ≤ 0.12: mảng thiết bị.
    List(Vec<PairedDevice>),
    Full(DeviceFile),
}

pub(crate) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl DeviceState {
    /// Đọc khuôn JSON: mảng (≤ 0.12) hoặc `{"devices", "retired"}`.
    pub(crate) fn from_json(b: &[u8]) -> Result<Self, Error> {
        let f = match serde_json::from_slice(b).map_err(|_| Error::Corrupt("devices"))? {
            DeviceFileAny::List(devices) => DeviceFile {
                devices,
                retired: Vec::new(),
            },
            DeviceFileAny::Full(f) => f,
        };
        Ok(Self {
            devices: f
                .devices
                .into_iter()
                .map(|d| (d.fingerprint.clone(), d))
                .collect(),
            retired: f.retired,
        })
    }

    /// Ghi JSON: chưa có mục thôi tin cậy ⇒ vẫn là mảng như ≤ 0.12 (hạ cấp không hỏng).
    pub(crate) fn to_json(&self) -> Result<Vec<u8>, Error> {
        let devices: Vec<PairedDevice> = self.devices.values().cloned().collect();
        let r = if self.retired.is_empty() {
            serde_json::to_vec_pretty(&devices)
        } else {
            serde_json::to_vec_pretty(&DeviceFile {
                devices,
                retired: self.retired.clone(),
            })
        };
        r.map_err(|_| Error::Corrupt("devices"))
    }

    fn prune_retired(&mut self, now: u64) {
        self.retired
            .retain(|r| now.saturating_sub(r.at) <= STALE_AFTER_SECS);
    }

    pub(crate) fn upsert(&mut self, d: PairedDevice) {
        // Ghép đôi lại (người dùng chủ động) ⇒ thôi coi là đã gỡ/đã thay.
        self.retired.retain(|r| r.fingerprint != d.fingerprint);
        self.devices.insert(d.fingerprint.clone(), d);
    }

    pub(crate) fn remove(&mut self, fingerprint: &str, now: u64) -> bool {
        let Some(d) = self.devices.remove(fingerprint) else {
            return false;
        };
        self.prune_retired(now);
        self.retired.push(RetiredDevice {
            fingerprint: d.fingerprint,
            replaced_by: None,
            alias: d.alias,
            at: now,
        });
        true
    }

    pub(crate) fn is_retired(&self, fingerprint: &str) -> bool {
        self.retired.iter().any(|r| r.fingerprint == fingerprint)
    }

    /// Chuyển `old` ⇒ `new` (ADR-0010 mục 3); `false` nếu `old` không còn ghép đôi hoặc `new` đã có/đã thôi tin cậy.
    pub(crate) fn replace(&mut self, old: &str, new: &str, now: u64) -> bool {
        if old == new || self.devices.contains_key(new) || self.is_retired(new) {
            return false;
        }
        let Some(d) = self.devices.remove(old) else {
            return false;
        };
        self.prune_retired(now);
        self.retired.push(RetiredDevice {
            fingerprint: d.fingerprint.clone(),
            replaced_by: Some(new.to_owned()),
            alias: d.alias.clone(),
            at: now,
        });
        // Tên, ngày ghép đôi, quyền giữ nguyên - thay khoá không nâng quyền được.
        self.devices.insert(
            new.to_owned(),
            PairedDevice {
                fingerprint: new.to_owned(),
                last_sync_at: now,
                ..d
            },
        );
        true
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

    /// Vân tay đã thôi tin cậy (đã thay hoặc đã gỡ, trong [`STALE_AFTER_SECS`]). Mặc định: không giữ.
    fn retired(&self) -> Vec<RetiredDevice> {
        Vec::new()
    }

    /// Vân tay đã thôi tin cậy?
    fn is_retired(&self, fingerprint: &str) -> bool {
        self.retired().iter().any(|r| r.fingerprint == fingerprint)
    }

    /// Chuyển thiết bị `old` sang vân tay `new` sau một lần thay khoá hợp lệ (ADR-0010 mục 3): `new` nhận tên, ngày ghép
    /// đôi, quyền của `old`; `old` vào danh sách đã thay. Trả `false` (không đổi gì) nếu `old` không còn ghép đôi hoặc `new`
    /// đã có/đã thôi tin cậy.
    ///
    /// Kho của thư viện làm trong MỘT lần ghi bền vững. Cài đặt mặc định này KHÔNG nguyên tử và không giữ danh sách đã thay -
    /// kho của app nên tự cài đè cùng [`DeviceStore::retired`].
    fn replace(&self, old: &str, new: &str, now: u64) -> Result<bool, Error> {
        if old == new || self.get(new).is_some() || self.is_retired(new) {
            return Ok(false);
        }
        let Some(d) = self.get(old) else {
            return Ok(false);
        };
        self.upsert(PairedDevice {
            fingerprint: new.to_owned(),
            last_sync_at: now,
            ..d
        })?;
        self.remove(old)?;
        Ok(true)
    }
}

/// Kho trong bộ nhớ (test, hoặc app tự đồng bộ ra kho thật).
#[derive(Debug, Default)]
pub struct InMemoryDeviceStore(RwLock<DeviceState>);

impl InMemoryDeviceStore {
    fn write(&self) -> std::sync::RwLockWriteGuard<'_, DeviceState> {
        self.0.write().unwrap_or_else(|e| e.into_inner())
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, DeviceState> {
        self.0.read().unwrap_or_else(|e| e.into_inner())
    }
}

impl DeviceStore for InMemoryDeviceStore {
    fn list(&self) -> Vec<PairedDevice> {
        self.read().devices.values().cloned().collect()
    }

    fn get(&self, fingerprint: &str) -> Option<PairedDevice> {
        self.read().devices.get(fingerprint).cloned()
    }

    fn upsert(&self, device: PairedDevice) -> Result<(), Error> {
        self.write().upsert(device);
        Ok(())
    }

    fn remove(&self, fingerprint: &str) -> Result<bool, Error> {
        Ok(self.write().remove(fingerprint, unix_now()))
    }

    fn retired(&self) -> Vec<RetiredDevice> {
        self.read().retired.clone()
    }

    fn is_retired(&self, fingerprint: &str) -> bool {
        self.read().is_retired(fingerprint)
    }

    fn replace(&self, old: &str, new: &str, now: u64) -> Result<bool, Error> {
        Ok(self.write().replace(old, new, now))
    }
}

/// Bộ ghim mTLS đọc thẳng từ kho thiết bị.
#[derive(Debug, Clone)]
pub struct PinsFromStore(pub Arc<dyn DeviceStore>);

impl PeerPins for PinsFromStore {
    fn is_paired(&self, fingerprint: &str) -> bool {
        self.0.get(fingerprint).is_some()
    }

    fn is_retired(&self, fingerprint: &str) -> bool {
        self.0.is_retired(fingerprint)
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

    #[test]
    fn khuon_tep_va_chuyen_thay_khoa() {
        let (a, b, c) = ("A".repeat(64), "B".repeat(64), "C".repeat(64));
        // Kho ≤ 0.12 (mảng) đọc được; chưa có mục thôi tin cậy ⇒ ghi lại vẫn là mảng.
        let old = br#"[{"fingerprint":"AAAA","alias":"a","paired_at":1,"last_sync_at":2}]"#;
        let st = DeviceState::from_json(old).unwrap();
        assert!(st.to_json().unwrap().starts_with(b"["));
        let mut st = DeviceState::default();
        let mut d = dev('A', 5);
        d.access = Access::ReadOnly;
        st.upsert(d);
        assert!(!st.replace(&a, &a, 9), "cùng vân tay");
        assert!(!st.replace(&c, &b, 9), "gốc không ghép đôi");
        assert!(st.replace(&a, &b, 9));
        let nb = &st.devices[&b];
        assert_eq!(
            (nb.alias.as_str(), nb.paired_at, nb.last_sync_at),
            ("A", 5, 9)
        );
        assert_eq!(nb.access, Access::ReadOnly);
        assert!(st.is_retired(&a) && !st.devices.contains_key(&a));
        assert!(!st.replace(&b, &a, 10), "đích đã thay");
        // Có mục thôi tin cậy ⇒ đối tượng; đọc lại y nguyên.
        let j = st.to_json().unwrap();
        assert!(j.starts_with(b"{"));
        assert_eq!(DeviceState::from_json(&j).unwrap(), st);
        // Gỡ ⇒ vào danh sách (không có vân tay mới); ghép lại ⇒ ra khỏi danh sách.
        assert!(st.remove(&b, 11));
        assert!(st.is_retired(&b));
        assert_eq!(st.retired.last().unwrap().replaced_by, None);
        st.upsert(dev('B', 12));
        assert!(!st.is_retired(&b));
        // Quá 180 ngày ⇒ quên khi có lần ghi kế.
        st.upsert(dev('C', 0));
        assert!(st.remove(&c, 9 + STALE_AFTER_SECS + 1));
        assert!(!st.is_retired(&a));
        assert!(st.is_retired(&c));
    }

    #[test]
    fn cai_dat_mac_dinh_replace_cho_kho_cua_app() {
        #[derive(Debug, Default)]
        struct AppStore(RwLock<BTreeMap<String, PairedDevice>>);
        impl DeviceStore for AppStore {
            fn list(&self) -> Vec<PairedDevice> {
                self.0.read().unwrap().values().cloned().collect()
            }
            fn upsert(&self, d: PairedDevice) -> Result<(), Error> {
                self.0.write().unwrap().insert(d.fingerprint.clone(), d);
                Ok(())
            }
            fn remove(&self, fp: &str) -> Result<bool, Error> {
                Ok(self.0.write().unwrap().remove(fp).is_some())
            }
        }
        let s = AppStore::default();
        s.upsert(dev('A', 1)).unwrap();
        assert!(s.replace(&"A".repeat(64), &"B".repeat(64), 7).unwrap());
        assert_eq!(s.list().len(), 1);
        assert_eq!(s.get(&"B".repeat(64)).unwrap().alias, "A");
        assert!(!s.replace(&"A".repeat(64), &"C".repeat(64), 8).unwrap());
    }
}
