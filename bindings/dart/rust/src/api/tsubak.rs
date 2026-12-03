//! `.tsubak` cho Dart (`LOCAL_SYNC.md` mục 9, ADR-0002): xuất/nhập dữ liệu ra MỘT tệp, mã hoá tuỳ chọn (Argon2id
//! 64 MiB + XChaCha20-Poly1305). Hàm không `sync` nên flutter_rust_bridge chạy trên luồng nền (Argon2id không chặn
//! UI). Lỗi là [`TsubakError`]; lớp Dart viết tay `lib/src/tsubak.dart` đổi sang `TsubakException` có kiểu.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use tsulink::tsubak::{self, Source};
use tsulink::{Error, node};

use crate::api::LinkCancel;
use flutter_rust_bridge::DartFnFuture;

/// Lỗi `.tsubak` trả về Dart.
#[derive(Debug, Clone)]
pub struct TsubakError {
    /// Mã ổn định (như `LinkError.code`): 11 = tệp sao lưu lỗi (xem `detail`), 12 = sai/thiếu mật khẩu, 13 = mật khẩu
    /// quá ngắn, 8 = lỗi đĩa, 1/21 = tham số sai.
    pub code: i32,
    /// Mã phụ ổn định khi `code` = 11 (`tsubak::Fault::code`), 0 nếu không có.
    pub detail: i32,
    /// Thông điệp tiếng Việt (để ghi nhật ký).
    pub message: String,
}

impl From<Error> for TsubakError {
    fn from(e: Error) -> Self {
        Self {
            code: e.code(),
            detail: e.detail(),
            message: e.to_string(),
        }
    }
}

// Lỗi crate `tsubak` đi qua `tsulink::Error` để giữ nguyên mã + câu thông báo cũ.
impl From<tsubak::Error> for TsubakError {
    fn from(e: tsubak::Error) -> Self {
        Error::from(e).into()
    }
}

// Tên alias PHẢI khác `R` của mod.rs: flutter_rust_bridge gộp alias theo tên trên toàn crate (gán nhầm kiểu lỗi cho hàm Link).
type TsubakResult<T> = Result<T, TsubakError>;

/// Một tệp đưa vào bản sao lưu: đúng MỘT trong `data` (nội dung) hoặc `src_path` (đọc từ tệp, không qua bộ nhớ Dart).
#[derive(Debug, Clone)]
pub struct TsubakSource {
    /// Đường dẫn tương đối trong bản sao lưu, phân cách `/` (vd `data/lich-su.csv`).
    pub path: String,
    /// Nội dung.
    pub data: Option<Vec<u8>>,
    /// Tệp nguồn trên đĩa.
    pub src_path: Option<String>,
}

/// Một tệp đọc ra.
#[derive(Debug, Clone)]
pub struct TsubakEntry {
    /// Đường dẫn tương đối.
    pub path: String,
    /// Nội dung (đã kiểm SHA-256 + kích thước).
    pub data: Vec<u8>,
}

/// Mô tả một tệp trong bản kê.
#[derive(Debug, Clone)]
pub struct TsubakEntryInfo {
    /// Đường dẫn tương đối.
    pub path: String,
    /// Kích thước (byte).
    pub size: u64,
    /// SHA-256 hex chữ thường.
    pub sha256: String,
}

/// Bản kê.
#[derive(Debug, Clone)]
pub struct TsubakManifest {
    /// Mã sản phẩm.
    pub app: String,
    /// Phiên bản lược đồ dữ liệu của app.
    pub schema_version: u32,
    /// Thời điểm tạo (giây Unix).
    pub created_at: u64,
    /// Tệp có mã hoá không (chỉ có nghĩa ở kết quả `tsubak_write`).
    pub encrypted: bool,
    /// Danh sách tệp.
    pub entries: Vec<TsubakEntryInfo>,
}

impl From<tsubak::Manifest> for TsubakManifest {
    fn from(m: tsubak::Manifest) -> Self {
        Self {
            app: m.app,
            schema_version: m.schema_version,
            created_at: m.created_at,
            encrypted: m.encrypted,
            entries: m
                .entries
                .into_iter()
                .map(|e| TsubakEntryInfo {
                    path: e.path,
                    size: e.size,
                    sha256: e.sha256,
                })
                .collect(),
        }
    }
}

/// Bản sao lưu đã mở.
#[derive(Debug, Clone)]
pub struct TsubakBackup {
    /// Bản kê.
    pub manifest: TsubakManifest,
    /// Các tệp.
    pub entries: Vec<TsubakEntry>,
}

/// Phần công khai đọc được TRƯỚC khi hỏi mật khẩu.
#[derive(Debug, Clone)]
pub struct TsubakInfo {
    /// Mã sản phẩm đã tạo bản sao lưu.
    pub app: String,
    /// Có cần mật khẩu không.
    pub encrypted: bool,
    /// Phiên bản lược đồ; `null` khi có mã hoá (bản mã giấu bản kê trong).
    pub schema_version: Option<u32>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Điều khiển từ Dart: tiến độ `(đã xử lý, tổng)` byte (tối đa ~1000 lần, không chờ Dart) + thẻ huỷ.
fn ctl<'a>(
    on_progress: impl Fn(i64, i64) -> DartFnFuture<()> + Send + Sync + 'static,
    cancel: &LinkCancel,
) -> tsubak::Control<'a> {
    tsubak::Control {
        cancel: Some(cancel.token().into()),
        progress: Some(Box::new(move |p: tsubak::Progress| {
            // Không chờ Dart: chờ UI là làm chậm sao lưu.
            if let Ok(rt) = node::runtime() {
                rt.spawn(on_progress(p.done as i64, p.total as i64));
            }
        })),
    }
}

/// Độ dài mật khẩu tối thiểu (ký tự sau NFKC).
#[flutter_rust_bridge::frb(sync)]
pub fn tsubak_min_password_length() -> u32 {
    tsubak::MIN_PASSWORD_LENGTH as u32
}

/// Ghi `.tsubak` nguyên tử ra `out_path` theo luồng (ADR-0006); `password` = `null` ⇒ không mã hoá (chỉ khi người
/// dùng chủ động tắt hoặc dữ liệu D1). Huỷ ⇒ mã 20, không để lại tệp dở. Trả bản kê.
pub fn tsubak_write(
    app: String,
    schema_version: u32,
    entries: Vec<TsubakSource>,
    out_path: String,
    on_progress: impl Fn(i64, i64) -> DartFnFuture<()> + Send + Sync + 'static,
    cancel: &LinkCancel,
    // `password` để CUỐI: máy quét bí mật đọc `"password", "<tham số kế>"` trong mã sinh thành cặp khoá-giá trị.
    password: Option<String>,
) -> TsubakResult<TsubakManifest> {
    let sources = entries
        .into_iter()
        .map(|e| match (e.data, e.src_path) {
            (Some(d), None) => Ok((e.path, Source::Bytes(d))),
            (None, Some(p)) => Ok((e.path, Source::File(PathBuf::from(p)))),
            _ => Err(Error::InvalidInput("cần đúng một trong data/srcPath").into()),
        })
        .collect::<TsubakResult<Vec<_>>>()?;
    Ok(tsubak::write_file_with(
        &PathBuf::from(out_path),
        &app,
        schema_version,
        &sources,
        password.as_deref(),
        now_secs(),
        &mut ctl(on_progress, cancel),
    )?
    .into())
}

/// Mở `.tsubak` của `app` vào bộ nhớ (đã kiểm SHA-256 từng tệp).
pub fn tsubak_read(
    path: String,
    app: String,
    on_progress: impl Fn(i64, i64) -> DartFnFuture<()> + Send + Sync + 'static,
    cancel: &LinkCancel,
    password: Option<String>,
) -> TsubakResult<TsubakBackup> {
    let b = tsubak::read_file_with(
        &PathBuf::from(path),
        &app,
        password.as_deref(),
        &mut ctl(on_progress, cancel),
    )?;
    Ok(TsubakBackup {
        manifest: b.manifest.into(),
        entries: b
            .entries
            .into_iter()
            .map(|e| TsubakEntry {
                path: e.path,
                data: e.data,
            })
            .collect(),
    })
}

/// Mở `.tsubak` của `app` và bung ra thư mục MỚI `dest_dir` theo luồng (nguyên tử, huỷ/lỗi không để lại thư mục
/// dở). Trả bản kê.
pub fn tsubak_extract(
    path: String,
    app: String,
    dest_dir: String,
    on_progress: impl Fn(i64, i64) -> DartFnFuture<()> + Send + Sync + 'static,
    cancel: &LinkCancel,
    // `password` để CUỐI (xem tsubak_write).
    password: Option<String>,
) -> TsubakResult<TsubakManifest> {
    Ok(tsubak::extract_with(
        &PathBuf::from(path),
        &app,
        password.as_deref(),
        &PathBuf::from(dest_dir),
        &mut ctl(on_progress, cancel),
    )?
    .into())
}

/// Đọc phần công khai (app, có mã hoá không, lược đồ nếu không mã hoá) - không cần mật khẩu.
pub fn tsubak_inspect(path: String) -> TsubakResult<TsubakInfo> {
    let i = tsubak::inspect_file(&PathBuf::from(path))?;
    Ok(TsubakInfo {
        app: i.app,
        encrypted: i.encrypted,
        schema_version: i.schema_version,
    })
}
