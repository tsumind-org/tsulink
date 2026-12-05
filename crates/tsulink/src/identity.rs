//! Danh tính thiết bị (`LOCAL_SYNC.md` mục 2): mỗi bản cài một cặp khoá **ECDSA P-256** + chứng thư X.509 tự ký.
//!
//! Vân tay = SHA-256 của chứng thư DER, hex chữ HOA 64 ký tự (giống Lotus v2 mục 5.1). App giữ khoá trong kho khoá của
//! nền tảng (AndroidKeyStore, Keychain, DPAPI/CNG, Secret Service) qua [`DeviceIdentity::key_pkcs8_der`] và nạp lại bằng
//! [`DeviceIdentity::from_der`]; thư viện không tự ghi khoá ra đĩa.

use crate::Error;
use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};
use sha2::{Digest, Sha256};
use std::fmt;
use zeroize::Zeroizing;

/// Danh tính TLS của thiết bị này.
#[derive(Clone)]
pub struct DeviceIdentity {
    /// Khối app lưu: chứng thư đầu cuối DER, rồi (sau thay khoá) chứng thư thay khoá DER.
    cert_der: Vec<u8>,
    /// Độ dài chứng thư đầu cuối trong `cert_der`.
    ee_len: usize,
    key_der: Zeroizing<Vec<u8>>,
    fingerprint: String,
}

impl fmt::Debug for DeviceIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Không bao giờ in khoá riêng.
        f.debug_struct("DeviceIdentity")
            .field("fingerprint", &self.fingerprint)
            .finish_non_exhaustive()
    }
}

impl DeviceIdentity {
    /// Sinh cặp khoá ECDSA P-256 mới và chứng thư tự ký (CN `TsuLink`).
    pub fn generate() -> Result<Self, Error> {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(|_| Error::Rng)?;
        let cert = self_signed(&key)?;
        Self::from_der(&cert, &key.serialize_der())
    }

    /// Nạp lại danh tính đã lưu: khối [`DeviceIdentity::cert_der`] + khoá riêng PKCS#8 DER. Khoá phải là ECDSA P-256 và khớp
    /// chứng thư; khối có chứng thư thay khoá thì chứng thư đó phải cùng khoá và đọc được (ADR-0010 sửa đổi 1).
    pub fn from_der(cert_der: &[u8], key_pkcs8_der: &[u8]) -> Result<Self, Error> {
        let key = KeyPair::try_from(key_pkcs8_der).map_err(|_| Error::Identity)?;
        if key.algorithm() != &PKCS_ECDSA_P256_SHA256 {
            return Err(Error::Identity);
        }
        let (ee, rot) = crate::rotation::split_stored(cert_der).ok_or(Error::Identity)?;
        if let Some(rot) = rot {
            let ee_info = crate::rotation::parse_cert(ee).ok_or(Error::Identity)?;
            let ok = rot.len() <= crate::rotation::MAX_ROTATION_CERT_LEN
                && crate::rotation::parse_cert(rot).is_some_and(|r| {
                    r.spki == ee_info.spki
                        && crate::rotation::self_signed_ok(&r)
                        && r.rotation
                            .and_then(crate::rotation::parse_rotation)
                            .is_some()
                });
            if !ok {
                return Err(Error::Identity);
            }
        }
        let id = Self {
            fingerprint: fingerprint_of(ee),
            ee_len: ee.len(),
            cert_der: cert_der.to_vec(),
            key_der: Zeroizing::new(key_pkcs8_der.to_vec()),
        };
        // Khoá phải khớp chứng thư - rustls kiểm khi dựng cấu hình.
        crate::tls::certified_key(&id)?;
        Ok(id)
    }

    /// Thay khoá (ADR-0010): sinh khoá mới, chứng thư thay khoá mang chuỗi đang có + một bước ký bằng khoá hiện tại.
    ///
    /// `self` không đổi. App lưu kết quả ([`DeviceIdentity::cert_der`] + [`DeviceIdentity::key_pkcs8_der`]) vào kho khoá hệ
    /// điều hành TRƯỚC khi dùng (ghi hỏng ⇒ vẫn còn khoá cũ), rồi mở lại [`crate::node::Node`] bằng danh tính mới. Thiết bị đã
    /// ghép đôi nhận khoá mới ở lần nối kế, kể cả khi ngoại tuyến qua tối đa [`crate::rotation::MAX_CHAIN`] lần thay.
    pub fn rotate(&self) -> Result<Self, Error> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        crate::rotation::rotate(self, now)
    }

    /// Vân tay chứng thư của thiết bị này.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Khối chứng thư để app LƯU (công khai): chứng thư DER; sau [`DeviceIdentity::rotate`] nối liền thêm chứng thư thay khoá.
    /// Lưu và nạp lại nguyên khối bằng [`DeviceIdentity::from_der`].
    pub fn cert_der(&self) -> &[u8] {
        &self.cert_der
    }

    /// Chứng thư đầu cuối DER (vân tay băm khối này).
    pub(crate) fn end_entity_der(&self) -> &[u8] {
        &self.cert_der[..self.ee_len]
    }

    /// Chứng thư thay khoá DER, nếu danh tính này sinh từ một lần thay khoá.
    pub(crate) fn rotation_cert_der(&self) -> Option<&[u8]> {
        (self.ee_len < self.cert_der.len()).then(|| &self.cert_der[self.ee_len..])
    }

    /// Khoá riêng PKCS#8 DER - chỉ để app cất vào kho khoá nền tảng. Bộ nhớ được xoá khi huỷ.
    pub fn key_pkcs8_der(&self) -> &[u8] {
        &self.key_der
    }
}

/// Chứng thư tự ký CN `TsuLink` (trơn) cho `key`.
pub(crate) fn self_signed(key: &KeyPair) -> Result<Vec<u8>, Error> {
    let mut params = CertificateParams::new(Vec::<String>::new()).map_err(|_| Error::Identity)?;
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, "TsuLink");
    params.distinguished_name = dn;
    Ok(params
        .self_signed(key)
        .map_err(|_| Error::Identity)?
        .der()
        .to_vec())
}

/// Vân tay của một chứng thư DER: SHA-256, hex chữ HOA.
pub fn fingerprint_of(cert_der: &[u8]) -> String {
    use std::fmt::Write;
    Sha256::digest(cert_der)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02X}");
            s
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::is_valid_fingerprint;

    fn tu_hex(h: &str) -> Vec<u8> {
        (0..h.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Danh tính do bản <= 0.12 (ring) sinh và app đã lưu phải nạp được sau khi đổi sang aws-lc-rs (ADR-0009), giữ nguyên vân tay.
    #[test]
    fn nap_danh_tinh_cu_do_ring_sinh() {
        let dong: Vec<&str> = include_str!("../testdata/danh-tinh-ring-0.12.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .collect();
        let (cert, key) = (tu_hex(dong[0]), tu_hex(dong[1]));
        let id = DeviceIdentity::from_der(&cert, &key).unwrap();
        assert_eq!(id.fingerprint(), fingerprint_of(&cert));
        assert_eq!(id.key_pkcs8_der(), key.as_slice());
        crate::tls::certified_key(&id).unwrap();
    }

    #[test]
    fn sinh_va_nap_lai() {
        let a = DeviceIdentity::generate().unwrap();
        assert!(is_valid_fingerprint(a.fingerprint()));
        let b = DeviceIdentity::from_der(a.cert_der(), a.key_pkcs8_der()).unwrap();
        assert_eq!(a.fingerprint(), b.fingerprint());
        assert!(!format!("{a:?}").contains("key"));
    }

    #[test]
    fn hai_ban_cai_khac_van_tay() {
        let a = DeviceIdentity::generate().unwrap();
        let b = DeviceIdentity::generate().unwrap();
        assert_ne!(a.fingerprint(), b.fingerprint());
    }

    #[test]
    fn khoa_khong_khop_chung_thu_bi_tu_choi() {
        let a = DeviceIdentity::generate().unwrap();
        let b = DeviceIdentity::generate().unwrap();
        assert_eq!(
            DeviceIdentity::from_der(a.cert_der(), b.key_pkcs8_der()).unwrap_err(),
            Error::Identity
        );
        assert_eq!(
            DeviceIdentity::from_der(a.cert_der(), b"rac").unwrap_err(),
            Error::Identity
        );
    }
}
