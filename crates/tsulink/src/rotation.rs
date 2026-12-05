//! Thay khoá thiết bị không ghép đôi lại (ADR-0010 + "Sửa đổi 1", `LOCAL_SYNC.md` mục 2 "Thay khoá thiết bị", phiếu HD-0031).
//!
//! Sau khi thay khoá, thiết bị trình trong TLS hai chứng thư: chứng thư đầu cuối **trơn** của khoá mới (vân tay như mọi khi) và
//! **chứng thư thay khoá** - tự ký bằng khoá mới, cùng SubjectPublicKeyInfo, mang phần mở rộng không tới hạn `TsuLinkRotation`:
//!
//! ```text
//! TsuLinkRotation ::= SEQUENCE {
//!   v      INTEGER (1),
//!   alg    UTF8String,                       -- "ecdsa-p256-sha256"
//!   chain  SEQUENCE SIZE (1..4) OF SEQUENCE {
//!     cert      OCTET STRING,                -- chứng thư đầu cuối cũ (DER)
//!     issuedAt  INTEGER (0..2^63-1),         -- giây Unix
//!     sig       OCTET STRING } }             -- chữ ký của khoá trong `cert`
//! ```
//!
//! Bước `i` ký `"tsulink-rotate/1" ‖ SHA-256(cert_i) ‖ SHA-256(SPKI kế) ‖ issuedAt` (8 byte big-endian); SPKI kế là của
//! `cert_{i+1}`, với bước cuối là của chứng thư đầu cuối đang trình.
//!
//! Mọi byte ở đây đến từ máy CHƯA tin (biên B3): bộ đọc DER tối thiểu, chặt (độ dài xác định và tối thiểu, thẻ một byte, không
//! thừa byte), chứng thư thay khoá quá [`MAX_ROTATION_CERT_LEN`] hoặc giá trị phần mở rộng quá [`MAX_EXT_LEN`] bị từ chối
//! trước khi phân tích; chứng thư thay khoá phải tự ký đúng bằng khoá của nó. Chữ ký kiểm bằng thuật toán của nhà cung
//! cấp rustls aws-lc, ký bằng khoá rcgen/aws-lc - không tự viết thuật toán mật mã.

use crate::Error;
use crate::identity::{DeviceIdentity, fingerprint_of};
use crate::tls::PeerPins;
use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256, SigningKey};
use rustls::SignatureScheme;
use rustls::pki_types::SignatureVerificationAlgorithm;
use sha2::{Digest, Sha256};

/// OID `2.25.104718960851444369875132782593149105057` (UUID-OID, bộ quy ước cấp) - phần nội dung DER.
pub const ROTATION_OID: &[u8] = &[
    0x69, 0x81, 0x9d, 0xc8, 0x91, 0xd9, 0x80, 0xc6, 0xb2, 0x9d, 0x89, 0xb0, 0xf1, 0xe2, 0x9d, 0xa1,
    0xe3, 0xb7, 0xe7, 0x21,
];
/// Tối đa bấy nhiêu bước trong chuỗi; máy ngoại tuyến qua nhiều lần thay hơn ⇒ ghép đôi lại.
pub const MAX_CHAIN: usize = 4;
/// Giá trị phần mở rộng lớn hơn ⇒ từ chối trước khi phân tích.
pub const MAX_EXT_LEN: usize = 8 * 1024;
/// Chứng thư thay khoá (cả DER) lớn hơn ⇒ từ chối trước khi phân tích (`LOCAL_SYNC.md` v1.2.0).
pub const MAX_ROTATION_CERT_LEN: usize = 10 * 1024;
/// `issuedAt` không được ở tương lai quá 1 ngày so với đồng hồ máy kiểm.
pub const MAX_FUTURE_SECS: u64 = 24 * 3600;
/// Lược đồ chữ ký duy nhất hiện nhận (không hạ cấp).
pub const ALG: &str = "ecdsa-p256-sha256";
const DOMAIN: &[u8] = b"tsulink-rotate/1";

/// AlgorithmIdentifier (phần nội dung) của khoá EC P-256: id-ecPublicKey + secp256r1.
const P256_KEY_ALG: &[u8] = &[
    0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d,
    0x03, 0x01, 0x07,
];
/// AlgorithmIdentifier đầy đủ của ecdsa-with-SHA256.
const ECDSA_SHA256_ALG: &[u8] = &[
    0x30, 0x0a, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02,
];

const T_BOOL: u8 = 0x01;
const T_INT: u8 = 0x02;
const T_BITS: u8 = 0x03;
const T_OCTETS: u8 = 0x04;
const T_OID: u8 = 0x06;
const T_UTF8: u8 = 0x0c;
const T_SEQ: u8 = 0x30;
const T_SET: u8 = 0x31;

// ---------------------------------------------------------------- DER

/// Bộ đọc DER chặt trên một lát byte.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub(crate) fn new(b: &'a [u8]) -> Self {
        Self(b)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn peek(&self) -> Option<u8> {
        self.0.first().copied()
    }

    /// Đọc một TLV: (thẻ, nội dung, cả TLV).
    pub(crate) fn any(&mut self) -> Option<(u8, &'a [u8], &'a [u8])> {
        let b = self.0;
        let tag = *b.first()?;
        if tag & 0x1f == 0x1f {
            return None; // thẻ nhiều byte: không dùng ở đây
        }
        let first = *b.get(1)?;
        let (len, hdr) = if first < 0x80 {
            (usize::from(first), 2)
        } else {
            let n = usize::from(first & 0x7f);
            if n == 0 || n > 4 {
                return None; // độ dài không xác định hoặc quá lớn
            }
            let bytes = b.get(2..2 + n)?;
            if bytes[0] == 0 {
                return None; // không tối thiểu
            }
            let len = bytes.iter().fold(0usize, |a, &x| (a << 8) | usize::from(x));
            if len < 0x80 {
                return None; // lẽ ra dạng ngắn
            }
            (len, 2 + n)
        };
        let end = hdr.checked_add(len)?;
        let whole = b.get(..end)?;
        self.0 = &b[end..];
        Some((tag, &whole[hdr..], whole))
    }

    /// Đọc TLV có thẻ `tag`; trả (nội dung, cả TLV).
    fn take(&mut self, tag: u8) -> Option<(&'a [u8], &'a [u8])> {
        let (t, c, w) = self.any()?;
        (t == tag).then_some((c, w))
    }

    fn content(&mut self, tag: u8) -> Option<&'a [u8]> {
        self.take(tag).map(|(c, _)| c)
    }

    /// Đọc TLV `tag` nếu thẻ kế tiếp đúng là nó.
    fn optional(&mut self, tag: u8) -> Option<Option<&'a [u8]>> {
        if self.peek() == Some(tag) {
            self.content(tag).map(Some)
        } else {
            Some(None)
        }
    }

    /// INTEGER không âm, mã hoá tối thiểu, ≤ `i64::MAX`.
    fn uint(&mut self) -> Option<u64> {
        let c = self.content(T_INT)?;
        let (&first, _) = c.split_first()?;
        if first & 0x80 != 0 {
            return None;
        }
        if c.len() > 1 && first == 0 && c[1] & 0x80 == 0 {
            return None;
        }
        let digits = if first == 0 && c.len() > 1 {
            &c[1..]
        } else {
            c
        };
        if digits.len() > 8 {
            return None;
        }
        let v = digits.iter().fold(0u64, |a, &x| (a << 8) | u64::from(x));
        (v <= i64::MAX as u64).then_some(v)
    }
}

fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let len = content.len();
    let mut out = Vec::with_capacity(len + 6);
    out.push(tag);
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let bytes = len.to_be_bytes();
        let skip = bytes.iter().take_while(|&&b| b == 0).count();
        out.push(0x80 | (bytes.len() - skip) as u8);
        out.extend_from_slice(&bytes[skip..]);
    }
    out.extend_from_slice(content);
    out
}

fn uint_der(v: u64) -> Vec<u8> {
    let bytes = v.to_be_bytes();
    let skip = bytes.iter().take_while(|&&b| b == 0).count().min(7);
    let mut c = Vec::with_capacity(9);
    if bytes[skip] & 0x80 != 0 {
        c.push(0);
    }
    c.extend_from_slice(&bytes[skip..]);
    tlv(T_INT, &c)
}

fn concat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// Tách khối "chứng thư" app lưu: chứng thư đầu cuối DER, rồi (tuỳ) chứng thư thay khoá DER. Thừa byte ⇒ `None`.
pub(crate) fn split_stored(blob: &[u8]) -> Option<(&[u8], Option<&[u8]>)> {
    let mut r = Reader::new(blob);
    let (_, ee) = r.take(T_SEQ)?;
    if r.is_empty() {
        return Some((ee, None));
    }
    let (_, rot) = r.take(T_SEQ)?;
    r.is_empty().then_some((ee, Some(rot)))
}

// ---------------------------------------------------------------- X.509

/// Phần của chứng thư X.509 cần cho thay khoá.
pub(crate) struct CertInfo<'a> {
    /// TBSCertificate, cả TLV (phần được ký).
    tbs: &'a [u8],
    /// signatureAlgorithm, cả TLV.
    sig_alg: &'a [u8],
    /// signatureValue (nội dung BIT STRING, bỏ byte số bit thừa).
    sig: &'a [u8],
    /// SubjectPublicKeyInfo, cả TLV.
    pub(crate) spki: &'a [u8],
    /// AlgorithmIdentifier của khoá (phần nội dung).
    key_alg: &'a [u8],
    /// Khoá công khai (nội dung BIT STRING, bỏ byte số bit thừa).
    key: &'a [u8],
    /// Giá trị (nội dung OCTET STRING) của phần mở rộng `TsuLinkRotation`, nếu có.
    pub(crate) rotation: Option<&'a [u8]>,
}

/// Phân tích chứng thư X.509 v3 đủ để lấy SPKI và phần mở rộng `TsuLinkRotation`.
pub(crate) fn parse_cert(der: &[u8]) -> Option<CertInfo<'_>> {
    let mut outer = Reader::new(der);
    let cert = outer.content(T_SEQ)?;
    if !outer.is_empty() {
        return None;
    }
    let mut c = Reader::new(cert);
    let (tbs_c, tbs) = c.take(T_SEQ)?;
    let (_, sig_alg) = c.take(T_SEQ)?;
    let (&sig_unused, sig) = c.content(T_BITS)?.split_first()?;
    if !c.is_empty() || sig_unused != 0 {
        return None;
    }
    let mut t = Reader::new(tbs_c);
    t.optional(0xa0)?; // version
    t.content(T_INT)?; // serialNumber
    t.content(T_SEQ)?; // signature
    t.content(T_SEQ)?; // issuer
    t.content(T_SEQ)?; // validity
    t.content(T_SEQ)?; // subject
    let (spki_c, spki) = t.take(T_SEQ)?;
    t.optional(0x81)?; // issuerUniqueID
    t.optional(0x82)?; // subjectUniqueID
    let exts = t.optional(0xa3)?;
    if !t.is_empty() {
        return None;
    }
    let mut s = Reader::new(spki_c);
    let key_alg = s.content(T_SEQ)?;
    let bits = s.content(T_BITS)?;
    if !s.is_empty() {
        return None;
    }
    let (&unused, key) = bits.split_first()?;
    if unused != 0 {
        return None;
    }
    let mut rotation = None;
    if let Some(exts) = exts {
        let mut e = Reader::new(exts);
        let list = e.content(T_SEQ)?;
        if !e.is_empty() {
            return None;
        }
        let mut l = Reader::new(list);
        while !l.is_empty() {
            let mut x = Reader::new(l.content(T_SEQ)?);
            let oid = x.content(T_OID)?;
            let critical = x.optional(T_BOOL)?;
            let value = x.content(T_OCTETS)?;
            if !x.is_empty() {
                return None;
            }
            if oid == ROTATION_OID {
                // Không tới hạn (DER bỏ hẳn trường mặc định FALSE) và chỉ một lần.
                if critical.is_some() || rotation.is_some() {
                    return None;
                }
                rotation = Some(value);
            }
        }
    }
    Some(CertInfo {
        tbs,
        sig_alg,
        sig,
        spki,
        key_alg,
        key,
        rotation,
    })
}

/// Một bước của chuỗi thay khoá.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step<'a> {
    pub(crate) cert: &'a [u8],
    pub(crate) issued_at: u64,
    pub(crate) sig: &'a [u8],
}

/// Phân tích giá trị `TsuLinkRotation`. Quá [`MAX_EXT_LEN`] ⇒ từ chối trước khi đọc byte nào.
pub(crate) fn parse_rotation(ext: &[u8]) -> Option<Vec<Step<'_>>> {
    if ext.len() > MAX_EXT_LEN {
        return None;
    }
    let mut outer = Reader::new(ext);
    let body = outer.content(T_SEQ)?;
    if !outer.is_empty() {
        return None;
    }
    let mut b = Reader::new(body);
    if b.uint()? != 1 || b.content(T_UTF8)? != ALG.as_bytes() {
        return None;
    }
    let chain = b.content(T_SEQ)?;
    if !b.is_empty() {
        return None;
    }
    let mut c = Reader::new(chain);
    let mut steps = Vec::new();
    while !c.is_empty() {
        if steps.len() == MAX_CHAIN {
            return None;
        }
        let mut s = Reader::new(c.content(T_SEQ)?);
        let step = Step {
            cert: s.content(T_OCTETS)?,
            issued_at: s.uint()?,
            sig: s.content(T_OCTETS)?,
        };
        if !s.is_empty() {
            return None;
        }
        steps.push(step);
    }
    (!steps.is_empty()).then_some(steps)
}

fn encode_rotation(steps: &[Step<'_>]) -> Vec<u8> {
    let chain: Vec<u8> = steps
        .iter()
        .flat_map(|s| {
            tlv(
                T_SEQ,
                &concat(&[
                    &tlv(T_OCTETS, s.cert),
                    &uint_der(s.issued_at),
                    &tlv(T_OCTETS, s.sig),
                ]),
            )
        })
        .collect();
    tlv(
        T_SEQ,
        &concat(&[
            &uint_der(1),
            &tlv(T_UTF8, ALG.as_bytes()),
            &tlv(T_SEQ, &chain),
        ]),
    )
}

/// Thông điệp bước chuỗi ký.
fn step_message(old_cert: &[u8], next_spki: &[u8], issued_at: u64) -> Vec<u8> {
    concat(&[
        DOMAIN,
        &Sha256::digest(old_cert),
        &Sha256::digest(next_spki),
        &issued_at.to_be_bytes(),
    ])
}

fn ecdsa_p256() -> Option<&'static dyn SignatureVerificationAlgorithm> {
    rustls::crypto::aws_lc_rs::default_provider()
        .signature_verification_algorithms
        .mapping
        .iter()
        .find(|(s, _)| *s == SignatureScheme::ECDSA_NISTP256_SHA256)?
        .1
        .iter()
        .copied()
        .find(|a| a.public_key_alg_id().as_ref() == P256_KEY_ALG)
}

/// Kiểm chữ ký `sig` của khoá trong `signer` trên thông điệp bước. Khoá không phải P-256 ⇒ sai.
fn verify_step(signer: &CertInfo<'_>, msg: &[u8], sig: &[u8]) -> bool {
    signer.key_alg == P256_KEY_ALG
        && ecdsa_p256().is_some_and(|a| a.verify_signature(signer.key, msg, sig).is_ok())
}

/// Chứng thư tự ký đúng: ecdsa-with-SHA256, chữ ký trên TBSCertificate bằng khoá P-256 của chính nó.
pub(crate) fn self_signed_ok(info: &CertInfo<'_>) -> bool {
    info.sig_alg == ECDSA_SHA256_ALG && verify_step(info, info.tbs, info.sig)
}

// ---------------------------------------------------------------- dựng

fn name_tsulink() -> Vec<u8> {
    // Name ::= SEQUENCE { SET { SEQUENCE { id-at-commonName, UTF8String "TsuLink" } } }
    let atv = tlv(
        T_SEQ,
        &concat(&[&tlv(T_OID, &[0x55, 0x04, 0x03]), &tlv(T_UTF8, b"TsuLink")]),
    );
    tlv(T_SEQ, &tlv(T_SET, &atv))
}

/// Dựng chứng thư thay khoá: tự ký bằng `key`, SPKI `spki`, mang `TsuLinkRotation` = `ext`.
fn build_rotation_cert(key: &KeyPair, spki: &[u8], ext: &[u8]) -> Result<Vec<u8>, Error> {
    build_rotation_cert_with(key, spki, ext, &[])
}

/// Như [`build_rotation_cert`], thêm các phần mở rộng khác `extra` (các TLV `Extension` nối liền - chỉ test dùng).
fn build_rotation_cert_with(
    key: &KeyPair,
    spki: &[u8],
    ext: &[u8],
    extra: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut serial = [0u8; 16];
    getrandom::fill(&mut serial).map_err(|_| Error::Rng)?;
    serial[0] = (serial[0] & 0x7f) | 0x40; // dương, tối thiểu
    let validity = tlv(
        T_SEQ,
        &concat(&[&tlv(0x17, b"750101000000Z"), &tlv(0x18, b"40960101000000Z")]),
    );
    let extension = tlv(
        T_SEQ,
        &concat(&[&tlv(T_OID, ROTATION_OID), &tlv(T_OCTETS, ext)]),
    );
    let name = name_tsulink();
    let tbs = tlv(
        T_SEQ,
        &concat(&[
            &tlv(0xa0, &uint_der(2)),
            &tlv(T_INT, &serial),
            ECDSA_SHA256_ALG,
            &name,
            &validity,
            &name,
            spki,
            &tlv(0xa3, &tlv(T_SEQ, &concat(&[&extension, extra]))),
        ]),
    );
    let sig = key.sign(&tbs).map_err(|_| Error::Identity)?;
    let mut bits = Vec::with_capacity(sig.len() + 1);
    bits.push(0);
    bits.extend_from_slice(&sig);
    Ok(tlv(
        T_SEQ,
        &concat(&[&tbs, ECDSA_SHA256_ALG, &tlv(T_BITS, &bits)]),
    ))
}

/// Sinh khoá mới thay cho `id` (ADR-0010 mục 5): chuỗi đang mang + một bước ký bằng khoá hiện tại, cắt còn [`MAX_CHAIN`].
/// `id` không đổi; app lưu kết quả vào kho khoá hệ điều hành TRƯỚC khi dùng.
pub(crate) fn rotate(id: &DeviceIdentity, now: u64) -> Result<DeviceIdentity, Error> {
    let old_key = KeyPair::try_from(id.key_pkcs8_der()).map_err(|_| Error::Identity)?;
    let mut steps: Vec<Step<'_>> = match id.rotation_cert_der() {
        Some(rot) => parse_cert(rot)
            .and_then(|c| c.rotation)
            .and_then(parse_rotation)
            .ok_or(Error::Identity)?,
        None => Vec::new(),
    };
    let issued_at = steps
        .last()
        .map_or(now, |s| now.max(s.issued_at.saturating_add(1)));
    let new_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(|_| Error::Rng)?;
    let ee = crate::identity::self_signed(&new_key)?;
    let ee_info = parse_cert(&ee).ok_or(Error::Identity)?;
    let sig = old_key
        .sign(&step_message(id.end_entity_der(), ee_info.spki, issued_at))
        .map_err(|_| Error::Identity)?;
    steps.push(Step {
        cert: id.end_entity_der(),
        issued_at,
        sig: &sig,
    });
    let keep = steps.len().saturating_sub(MAX_CHAIN);
    let ext = encode_rotation(&steps[keep..]);
    if ext.len() > MAX_EXT_LEN {
        return Err(Error::Identity);
    }
    let rot = build_rotation_cert(&new_key, ee_info.spki, &ext)?;
    let mut blob = ee.clone();
    blob.extend_from_slice(&rot);
    DeviceIdentity::from_der(&blob, &new_key.serialize_der())
}

// ---------------------------------------------------------------- kiểm

/// Kiểm lời thay khoá của chứng thư đầu cuối `end_entity` (chưa ghim) kèm `others` (phần còn lại của thông điệp Certificate).
///
/// Trả vân tay ĐANG ghim mà nó thay (gốc chuỗi), hoặc `None` - mọi lỗi như nhau, không nói lý do cho bên kia. `expected_root`
/// (máy khách gọi một thiết bị cụ thể) bắt gốc phải đúng vân tay đó. `now` = giây Unix của máy kiểm.
pub(crate) fn verify(
    end_entity: &[u8],
    others: &[&[u8]],
    pins: &dyn PeerPins,
    expected_root: Option<&str>,
    now: u64,
) -> Option<String> {
    let [rot] = others else {
        return None; // không có, hoặc quá 2 chứng thư
    };
    if rot.len() > MAX_ROTATION_CERT_LEN {
        return None;
    }
    let target_fp = fingerprint_of(end_entity);
    if pins.is_paired(&target_fp) || pins.is_retired(&target_fp) {
        return None;
    }
    let ee = parse_cert(end_entity)?;
    if ee.key_alg != P256_KEY_ALG || ee.rotation.is_some() {
        return None; // không hạ thuật toán; đầu cuối phải trơn
    }
    let carrier = parse_cert(rot)?;
    if carrier.spki != ee.spki || !self_signed_ok(&carrier) {
        return None;
    }
    let steps = parse_rotation(carrier.rotation?)?;
    let fps: Vec<String> = steps.iter().map(|s| fingerprint_of(s.cert)).collect();
    // Gốc: đúng MỘT bước có vân tay đang ghim (đã thay/đã gỡ không bao giờ là gốc).
    let mut roots = fps
        .iter()
        .enumerate()
        .filter(|(_, fp)| pins.is_paired(fp) && !pins.is_retired(fp));
    let (k, root) = roots.next()?;
    if roots.next().is_some() || expected_root.is_some_and(|e| e != root) {
        return None;
    }
    // Vân tay sau gốc: không lặp, không trùng đích, không thuộc thiết bị khác, không đã thay/đã gỡ.
    for (i, fp) in fps.iter().enumerate().skip(k + 1) {
        if pins.is_paired(fp) || pins.is_retired(fp) || fps[k..i].contains(fp) {
            return None;
        }
    }
    if fps[k..].contains(&target_fp) {
        return None;
    }
    let infos: Vec<CertInfo<'_>> = steps[k..]
        .iter()
        .map(|s| parse_cert(s.cert).filter(|c| c.rotation.is_none()))
        .collect::<Option<_>>()?; // bước nhúng chứng thư đầu cuối TRƠN cũ
    let mut last: Option<u64> = None;
    for (j, (step, info)) in steps[k..].iter().zip(&infos).enumerate() {
        if last.is_some_and(|l| step.issued_at <= l)
            || step.issued_at > now.saturating_add(MAX_FUTURE_SECS)
        {
            return None;
        }
        last = Some(step.issued_at);
        let next_spki = infos.get(j + 1).map_or(ee.spki, |n| n.spki);
        if !verify_step(
            info,
            &step_message(step.cert, next_spki, step.issued_at),
            step.sig,
        ) {
            return None;
        }
    }
    Some(root.clone())
}

#[cfg(test)]
mod tests;
