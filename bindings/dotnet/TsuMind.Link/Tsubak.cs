// Sao lưu `.tsubak` cho .NET (LOCAL_SYNC.md mục 9, ADR-0002 + ADR-0006): xuất/nhập dữ liệu ra MỘT tệp, mã hoá tuỳ
// chọn (Argon2id 64 MiB + XChaCha20-Poly1305), theo luồng (bộ nhớ không tỉ lệ kích thước tệp), tiến độ + huỷ.
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace TsuMind.Link;

/// <summary>Loại lỗi `.tsubak` (khớp TSULINK_TSUBAK_* trong tsulink.h; chỉ THÊM).</summary>
public enum TsubakFault
{
    /// <summary>Không phải lỗi tệp sao lưu (xem <see cref="TsubakException.Code"/>).</summary>
    None = 0,
    /// <summary>Không phải .tsubak hoặc đã hỏng.</summary>
    NotTsubak = 1,
    /// <summary>Tệp của phiên bản khuôn mới hơn - cần cập nhật app.</summary>
    UnsupportedVersion = 2,
    /// <summary>Bản sao lưu của ứng dụng khác.</summary>
    WrongApp = 3,
    /// <summary>Đường dẫn tệp không an toàn.</summary>
    UnsafePath = 4,
    /// <summary>Quá trần số tệp/dung lượng.</summary>
    TooLarge = 5,
    /// <summary>Tệp hỏng hoặc bị sửa.</summary>
    ChecksumMismatch = 6,
    /// <summary>Bản kê hỏng.</summary>
    Corrupt = 7,
    /// <summary>Hai tệp trùng tên.</summary>
    DuplicatePath = 8,
    /// <summary>Nơi lưu/thư mục đích không dùng được (thư mục đích đã có).</summary>
    Destination = 9,
    /// <summary>Tệp nguồn bị sửa trong lúc sao lưu - sao lưu lại.</summary>
    SourceChanged = 10,
}

/// <summary>Lỗi `.tsubak`: <see cref="Code"/> = loại chung (WrongPassword, WeakPassword, Backup, Io...),
/// <see cref="Fault"/> = loại cụ thể khi <c>Code == Backup</c>.</summary>
public sealed class TsubakException(TsulinkError code, TsubakFault fault, string message) : Exception(message)
{
    /// <summary>Mã lỗi ổn định.</summary>
    public TsulinkError Code { get; } = code;
    /// <summary>Loại lỗi tệp sao lưu.</summary>
    public TsubakFault Fault { get; } = fault;
}

/// <summary>Một tệp trong bản kê.</summary>
public sealed record TsubakEntryInfo(string Path, ulong Size, string Sha256);

/// <summary>Bản kê.</summary>
public sealed record TsubakManifest(string Format, uint V, string App, uint SchemaVersion, ulong CreatedAt,
    bool Encrypted, TsubakEntryInfo[] Entries);

/// <summary>Phần công khai đọc được TRƯỚC khi hỏi mật khẩu (<c>SchemaVersion</c> null khi có mã hoá).</summary>
public sealed record TsubakInfo(string App, bool Encrypted, uint? SchemaVersion);

/// <summary>Một tệp đọc ra (đã kiểm SHA-256 + kích thước).</summary>
public sealed record TsubakEntry(string Path, byte[] Data);

/// <summary>Bản sao lưu đã mở vào bộ nhớ.</summary>
public sealed record TsubakBackup(TsubakManifest Manifest, TsubakEntry[] Entries);

/// <summary>Một tệp đưa vào bản sao lưu: đường dẫn tương đối (<c>/</c>) + tệp nguồn trên đĩa (đọc theo luồng).</summary>
public sealed record TsubakSource(string Path, string SrcPath);

/// <summary>Tiến độ: byte đã xử lý / tổng.</summary>
public readonly record struct TsubakProgress(ulong Done, ulong Total);

internal sealed record TsubakWriteRequest(string App, uint SchemaVersion, string OutPath, TsubakSource[] Entries);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(TsubakManifest))]
[JsonSerializable(typeof(TsubakInfo))]
[JsonSerializable(typeof(TsubakWriteRequest))]
internal sealed partial class TsubakJson : JsonSerializerContext;

/// <summary>Xuất/nhập `.tsubak`. Hàm async chạy trên luồng nền (Argon2id 64 MiB vài giây); huỷ bằng
/// <see cref="CancellationToken"/> ⇒ <see cref="OperationCanceledException"/>, không để lại tệp/thư mục dở.</summary>
public static unsafe class Tsubak
{
    /// <summary>Độ dài mật khẩu tối thiểu (ký tự sau NFKC).</summary>
    public const int MinPasswordLength = 10;

    private static void Check(int rc)
    {
        if (rc == 0) return;
        var msg = Marshal.PtrToStringUTF8(Native.tsulink_last_error()) ?? "";
        var code = (TsulinkError)rc;
        var fault = code == TsulinkError.Backup ? (TsubakFault)Native.tsulink_last_error_detail() : TsubakFault.None;
        throw new TsubakException(code, fault, msg);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnProgress(nint user, ulong done, ulong total)
    {
        try
        {
            ((IProgress<TsubakProgress>)GCHandle.FromIntPtr(user).Target!).Report(new TsubakProgress(done, total));
        }
        catch
        {
            // Ngoại lệ không được vượt biên native.
        }
    }

    /// <summary>Chạy lệnh C ABI chặn trên luồng nền, nối huỷ + tiến độ.</summary>
    private static Task<T> Run<T>(IProgress<TsubakProgress>? progress,
        Func<nint, nint, nint, T> f, CancellationToken ct) => Task.Run(() =>
    {
        ct.ThrowIfCancellationRequested();
        var c = Native.tsulink_cancel_new();
        var h = progress is null ? default : GCHandle.Alloc(progress);
        try
        {
            using var reg = ct.Register(() => Native.tsulink_cancel_trigger(c));
            var cb = progress is null ? 0 : (nint)(delegate* unmanaged[Cdecl]<nint, ulong, ulong, void>)&OnProgress;
            try { return f(cb, progress is null ? 0 : GCHandle.ToIntPtr(h), c); }
            catch (TsubakException e) when (e.Code == TsulinkError.Cancelled)
            {
                throw new OperationCanceledException(e.Message, e, ct);
            }
        }
        finally
        {
            if (h.IsAllocated) h.Free();
            Native.tsulink_cancel_free(c);
        }
    }, CancellationToken.None);

    private static TsubakManifest Manifest(nint json) =>
        JsonSerializer.Deserialize(Native.Take(json)!, TsubakJson.Default.TsubakManifest)!;

    /// <summary>Đọc phần công khai (app, có mã hoá không) - không cần mật khẩu, không đọc cả tệp.</summary>
    public static TsubakInfo Inspect(string path)
    {
        Check(Native.tsulink_tsubak_inspect(path, out var j));
        return JsonSerializer.Deserialize(Native.Take(j)!, TsubakJson.Default.TsubakInfo)!;
    }

    /// <summary>Ghi `.tsubak` nguyên tử ra <paramref name="outPath"/>; <paramref name="password"/> null ⇒ không mã
    /// hoá (chỉ khi người dùng chủ động tắt hoặc dữ liệu D1). Trả bản kê.</summary>
    public static Task<TsubakManifest> ExportAsync(string outPath, string app, uint schemaVersion,
        IEnumerable<TsubakSource> entries, string? password, IProgress<TsubakProgress>? progress = null,
        CancellationToken ct = default)
    {
        var req = JsonSerializer.Serialize(new TsubakWriteRequest(app, schemaVersion, outPath, entries.ToArray()),
            TsubakJson.Default.TsubakWriteRequest);
        return Run(progress, (cb, user, c) =>
        {
            Check(Native.tsulink_tsubak_write_ex(req, password,
                (delegate* unmanaged[Cdecl]<nint, ulong, ulong, void>)cb, user, c, out var j));
            return Manifest(j);
        }, ct);
    }

    /// <summary>Mở `.tsubak` của <paramref name="app"/> vào bộ nhớ (đã kiểm SHA-256 từng tệp). Tệp lớn ⇒
    /// <see cref="ExtractAsync"/>.</summary>
    public static Task<TsubakBackup> ImportAsync(string path, string app, string? password,
        IProgress<TsubakProgress>? progress = null, CancellationToken ct = default) =>
        Run(progress, (cb, user, c) =>
        {
            Check(Native.tsulink_tsubak_read(path, app, password,
                (delegate* unmanaged[Cdecl]<nint, ulong, ulong, void>)cb, user, c,
                out var j, out var data, out var len));
            var m = Manifest(j);
            var all = Native.TakeBytes(data, len) ?? [];
            var entries = new TsubakEntry[m.Entries.Length];
            var off = 0;
            for (var i = 0; i < entries.Length; i++)
            {
                var n = checked((int)m.Entries[i].Size);
                entries[i] = new TsubakEntry(m.Entries[i].Path, all.AsSpan(off, n).ToArray());
                off += n;
            }
            return new TsubakBackup(m, entries);
        }, ct);

    /// <summary>Mở `.tsubak` của <paramref name="app"/> và bung ra thư mục MỚI <paramref name="destDir"/> theo luồng
    /// (nguyên tử, không để lại thư mục dở). Trả bản kê.</summary>
    public static Task<TsubakManifest> ExtractAsync(string path, string app, string? password, string destDir,
        IProgress<TsubakProgress>? progress = null, CancellationToken ct = default) =>
        Run(progress, (cb, user, c) =>
        {
            Check(Native.tsulink_tsubak_extract_ex(path, app, password, destDir,
                (delegate* unmanaged[Cdecl]<nint, ulong, ulong, void>)cb, user, c, out var j));
            return Manifest(j);
        }, ct);
}
