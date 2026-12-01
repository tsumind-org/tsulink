//! Vector đối chiếu `conformance/tsubak-vectors-v1.json` chạy qua thư viện đã dựng (test Dart). KHÔNG xuất ở
//! `package:tsulink/tsulink.dart`, app không dùng.
#![forbid(unsafe_code)]

use super::tsubak::TsubakError;
use tsulink::tsubak::conformance;

/// Khoá suy ra từ mật khẩu.
#[derive(Debug, Clone)]
pub struct ConformanceDerived {
    /// Khoá dữ liệu 32 byte.
    pub data_key: Vec<u8>,
    /// Mã kiểm 16 byte.
    pub check: Vec<u8>,
}

/// Giải mã `TS 01` (`kind` = `rec`/`file`).
pub fn conformance_stream_decrypt(
    data_key: Vec<u8>,
    namespace: String,
    kind: String,
    id: String,
    ciphertext: Vec<u8>,
) -> Result<Vec<u8>, TsubakError> {
    Ok(conformance::stream_decrypt(
        &data_key,
        &namespace,
        &kind,
        &id,
        &ciphertext,
    )?)
}

/// Suy khoá Argon2id.
pub fn conformance_derive(
    password: String,
    salt: Vec<u8>,
    ops: u64,
    mem: u64,
) -> Result<ConformanceDerived, TsubakError> {
    let (data_key, check) = conformance::derive(&password, &salt, ops, mem)?;
    Ok(ConformanceDerived { data_key, check })
}

/// Mở khoá theo tham số KDF JSON; trả khoá dữ liệu.
pub fn conformance_unlock(password: String, params_json: String) -> Result<Vec<u8>, TsubakError> {
    Ok(conformance::unlock(&password, &params_json)?)
}
