// `.tsubak` (LOCAL_SYNC.md mục 9, ADR-0002) - lớp viết tay bọc mã sinh `rust/api/tsubak.dart`: đổi `TsubakError`
// (mã số) sang `TsubakException` có kiểu để app `switch` đầy đủ.
import 'dart:async';

import 'rust/api.dart' show LinkCancel;
import 'rust/api/tsubak.dart' as raw;
import 'rust/api/tsubak.dart' show TsubakBackup, TsubakInfo, TsubakManifest, TsubakSource;

export 'rust/api/tsubak.dart' show TsubakBackup, TsubakEntry, TsubakEntryInfo, TsubakInfo, TsubakManifest, TsubakSource;

/// Lỗi `.tsubak` có kiểu. [code]/[detail] khớp C ABI (`TSULINK_E_*`, `TSULINK_TSUBAK_*` trong `tsulink.h`).
sealed class TsubakException implements Exception {
  const TsubakException(this.code, this.detail, this.message);

  /// Mã ổn định (như `LinkError.code`).
  final int code;

  /// Mã phụ ổn định khi [code] = 11, 0 nếu không có.
  final int detail;

  /// Thông điệp tiếng Việt (ghi nhật ký; giao diện dịch theo kiểu lỗi).
  final String message;

  /// Đổi lỗi thô từ lõi sang kiểu.
  static TsubakException from(raw.TsubakError e) {
    final (c, d, m) = (e.code, e.detail, e.message);
    return switch ((c, d)) {
      (20, _) => TsubakCancelled(c, d, m),
      (12, _) => TsubakWrongPassword(c, d, m),
      (13, _) => TsubakPasswordTooShort(c, d, m),
      (11, 1) => TsubakNotTsubak(c, d, m),
      (11, 2) => TsubakUnsupportedVersion(c, d, m),
      (11, 3) => TsubakWrongApp(c, d, m),
      (11, 4) => TsubakUnsafePath(c, d, m),
      (11, 5) => TsubakTooLarge(c, d, m),
      (11, 6) => TsubakChecksumMismatch(c, d, m),
      (11, 8) => TsubakDuplicatePath(c, d, m),
      (11, 9) => TsubakDestinationUnavailable(c, d, m),
      (11, 10) => TsubakSourceChanged(c, d, m),
      (11, _) => TsubakCorrupt(c, d, m),
      (8, _) => TsubakIo(c, d, m),
      (1 || 21, _) => TsubakInvalidArgument(c, d, m),
      _ => TsubakOther(c, d, m),
    };
  }

  @override
  String toString() => '$runtimeType($code/$detail): $message';
}

/// Sai mật khẩu, hoặc tệp có mã hoá mà không đưa mật khẩu.
final class TsubakWrongPassword extends TsubakException {
  /// Dùng nội bộ.
  const TsubakWrongPassword(super.code, super.detail, super.message);
}

/// Mật khẩu ngắn hơn [tsubakMinPasswordLength] ký tự.
final class TsubakPasswordTooShort extends TsubakException {
  /// Dùng nội bộ.
  const TsubakPasswordTooShort(super.code, super.detail, super.message);
}

/// Tệp không phải `.tsubak` (hoặc hỏng tới mức không đọc được bản kê).
final class TsubakNotTsubak extends TsubakException {
  /// Dùng nội bộ.
  const TsubakNotTsubak(super.code, super.detail, super.message);
}

/// `.tsubak` của phiên bản khuôn mới hơn - nhắc cập nhật app.
final class TsubakUnsupportedVersion extends TsubakException {
  /// Dùng nội bộ.
  const TsubakUnsupportedVersion(super.code, super.detail, super.message);
}

/// Bản sao lưu của ứng dụng khác.
final class TsubakWrongApp extends TsubakException {
  /// Dùng nội bộ.
  const TsubakWrongApp(super.code, super.detail, super.message);
}

/// Đường dẫn tệp không an toàn (thoát thư mục, tuyệt đối...).
final class TsubakUnsafePath extends TsubakException {
  /// Dùng nội bộ.
  const TsubakUnsafePath(super.code, super.detail, super.message);
}

/// Quá trần số tệp/dung lượng (chống zip bom; trần 2 GiB, 100 000 tệp).
final class TsubakTooLarge extends TsubakException {
  /// Dùng nội bộ.
  const TsubakTooLarge(super.code, super.detail, super.message);
}

/// Tệp hỏng hoặc bị sửa (sai SHA-256/kích thước, thiếu/thừa tệp, bản mã không xác thực được).
final class TsubakChecksumMismatch extends TsubakException {
  /// Dùng nội bộ.
  const TsubakChecksumMismatch(super.code, super.detail, super.message);
}

/// Hai tệp trùng đường dẫn.
final class TsubakDuplicatePath extends TsubakException {
  /// Dùng nội bộ.
  const TsubakDuplicatePath(super.code, super.detail, super.message);
}

/// Nơi lưu/thư mục đích không dùng được (thư mục đích của [tsubakExtract] đã có).
final class TsubakDestinationUnavailable extends TsubakException {
  /// Dùng nội bộ.
  const TsubakDestinationUnavailable(super.code, super.detail, super.message);
}

/// Tệp nguồn bị sửa trong lúc sao lưu (khác giữa lượt băm và lượt ghi) - sao lưu lại.
final class TsubakSourceChanged extends TsubakException {
  /// Dùng nội bộ.
  const TsubakSourceChanged(super.code, super.detail, super.message);
}

/// Đã huỷ bằng [LinkCancel.cancel] - không để lại tệp/thư mục dở.
final class TsubakCancelled extends TsubakException {
  /// Dùng nội bộ.
  const TsubakCancelled(super.code, super.detail, super.message);
}

/// Bản kê hỏng hoặc khuôn bên trong không hợp lệ.
final class TsubakCorrupt extends TsubakException {
  /// Dùng nội bộ.
  const TsubakCorrupt(super.code, super.detail, super.message);
}

/// Lỗi đọc/ghi đĩa (tệp nguồn không có, hết chỗ, không có quyền).
final class TsubakIo extends TsubakException {
  /// Dùng nội bộ.
  const TsubakIo(super.code, super.detail, super.message);
}

/// Tham số không hợp lệ (mã `app` sai khuôn, nguồn tệp thiếu cả `data` lẫn `srcPath`).
final class TsubakInvalidArgument extends TsubakException {
  /// Dùng nội bộ.
  const TsubakInvalidArgument(super.code, super.detail, super.message);
}

/// Lỗi khác (xem [code]).
final class TsubakOther extends TsubakException {
  /// Dùng nội bộ.
  const TsubakOther(super.code, super.detail, super.message);
}

Future<T> _wrap<T>(Future<T> f) async {
  try {
    return await f;
  } on raw.TsubakError catch (e) {
    throw TsubakException.from(e);
  }
}

/// Độ dài mật khẩu tối thiểu (ký tự sau NFKC).
int get tsubakMinPasswordLength => raw.tsubakMinPasswordLength();

/// Tiến độ một thao tác `.tsubak`: [done] / [total] byte (xuất: hai lượt đọc nguồn; nhập/bung: byte tệp đã đọc).
final class TsubakProgress {
  /// Dùng nội bộ.
  const TsubakProgress(this.done, this.total);

  /// Đã xử lý.
  final int done;

  /// Tổng.
  final int total;

  /// Tỉ lệ 0..1 (cho thanh tiến độ).
  double get fraction => total <= 0 ? 1 : done / total;

  @override
  String toString() => 'TsubakProgress($done/$total)';
}

/// Chuyển tiến độ thô (có thể tới lệch thứ tự - lõi không chờ Dart) thành dãy tăng dần.
FutureOr<void> Function(int, int) _progress(void Function(TsubakProgress)? onProgress) {
  var best = -1;
  return (done, total) {
    if (onProgress == null || done < best) return null;
    best = done;
    onProgress(TsubakProgress(done, total));
  };
}

/// Ghi `.tsubak` nguyên tử ra [outPath] theo luồng (bộ nhớ không tỉ lệ kích thước tệp; Argon2id 64 MiB chạy ở luồng
/// nền). [password] `null` ⇒ không mã hoá - chỉ khi người dùng chủ động tắt hoặc dữ liệu D1 (mặc định BẬT cho D2+).
/// Tệp lớn (ảnh/PDF) nên đưa bằng `TsubakSource(srcPath: ...)` để không nạp vào bộ nhớ Dart. [cancel] huỷ giữa chừng
/// ⇒ [TsubakCancelled], không để lại tệp dở; tệp nguồn bị sửa trong lúc ghi ⇒ [TsubakSourceChanged].
Future<TsubakManifest> tsubakWrite({
  required String app,
  required int schemaVersion,
  required List<TsubakSource> entries,
  String? password,
  required String outPath,
  void Function(TsubakProgress)? onProgress,
  LinkCancel? cancel,
}) => _wrap(
  raw.tsubakWrite(
    app: app,
    schemaVersion: schemaVersion,
    entries: entries,
    password: password,
    outPath: outPath,
    onProgress: _progress(onProgress),
    cancel: cancel ?? LinkCancel(),
  ),
);

/// Mở `.tsubak` của [app] vào bộ nhớ; mọi tệp đã kiểm SHA-256. Tệp lớn dùng [tsubakExtract].
Future<TsubakBackup> tsubakRead({
  required String path,
  required String app,
  String? password,
  void Function(TsubakProgress)? onProgress,
  LinkCancel? cancel,
}) => _wrap(
  raw.tsubakRead(
    path: path,
    app: app,
    password: password,
    onProgress: _progress(onProgress),
    cancel: cancel ?? LinkCancel(),
  ),
);

/// Mở `.tsubak` của [app] và bung ra thư mục MỚI [destDir] (chưa tồn tại) theo luồng - nguyên tử, lỗi/huỷ giữa chừng
/// không để lại thư mục dở. Trả bản kê (kích thước từng tệp).
Future<TsubakManifest> tsubakExtract({
  required String path,
  required String app,
  String? password,
  required String destDir,
  void Function(TsubakProgress)? onProgress,
  LinkCancel? cancel,
}) => _wrap(
  raw.tsubakExtract(
    path: path,
    app: app,
    password: password,
    destDir: destDir,
    onProgress: _progress(onProgress),
    cancel: cancel ?? LinkCancel(),
  ),
);

/// Đọc phần công khai (app, có cần mật khẩu không, lược đồ nếu không mã hoá) - để màn nhập hỏi mật khẩu đúng lúc.
Future<TsubakInfo> tsubakInspect(String path) => _wrap(raw.tsubakInspect(path: path));
