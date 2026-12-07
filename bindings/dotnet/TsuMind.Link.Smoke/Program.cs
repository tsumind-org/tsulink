// Kiểm thử trọn đường TsuMind.Link qua thư viện native thật: hai thiết bị trong một tiến trình, nối qua địa chỉ mạng
// nội bộ (loopback bị luật L1 chặn). Thoát mã khác 0 nếu sai. Chạy: TSULINK_NATIVE_DIR=<thư mục libtsulink> dotnet run
using System.Runtime.InteropServices;
using TsuMind.Link;

var nativeDir = Environment.GetEnvironmentVariable("TSULINK_NATIVE_DIR");
if (nativeDir is not null)
{
    NativeLibrary.SetDllImportResolver(typeof(TsulinkNode).Assembly, (name, _, _) =>
        name == "tsulink"
            ? NativeLibrary.Load(Path.Combine(nativeDir, OperatingSystem.IsWindows() ? "tsulink.dll"
                : OperatingSystem.IsMacOS() ? "libtsulink.dylib" : "libtsulink.so"))
            : 0);
}

var failures = 0;
void Check(bool ok, string what)
{
    Console.WriteLine($"{(ok ? "ĐẠT " : "SAI ")} {what}");
    if (!ok) failures++;
}

Console.WriteLine($"tsulink {Tsulink.Version}");
Check(Tsulink.Version == "0.13.1", "phiên bản native = 0.13.1");
var ip = Tsulink.LocalIps().FirstOrDefault(i => !i.Contains(':'));
var root = Path.Combine(Path.GetTempPath(), "tsulink-dotnet-" + Guid.NewGuid().ToString("N"));

using (var a = TsulinkNode.Open(Path.Combine(root, "a"), "qulythuchi", "Máy A", 2, DeviceIdentity.Generate()))
using (var b = TsulinkNode.Open(Path.Combine(root, "b"), "qulythuchi", "Máy B", 2, DeviceIdentity.Generate()))
{
    // Lỗi có mã ổn định.
    try { a.Write("", "k", "1"); Check(false, "bảng rỗng bị từ chối"); }
    catch (TsulinkException e) { Check(e.Code == TsulinkError.InvalidInput, $"bảng rỗng ⇒ InvalidInput ({e.Message})"); }

    // Huỷ bằng CancellationToken.
    using (var l = a.Listen())
    using (var cts = new CancellationTokenSource(TimeSpan.FromMilliseconds(200)))
    {
        try { await l.ServeOneAsync(ct: cts.Token); Check(false, "huỷ chờ"); }
        catch (OperationCanceledException) { Check(true, "CancellationToken huỷ được lệnh đang chặn"); }
    }

    if (ip is null)
    {
        Console.WriteLine("bỏ qua phần mạng: máy không có địa chỉ IPv4 mạng nội bộ");
    }
    else
    {
        // Ghép đôi bằng so mã số.
        using var host = a.OpenPairingHost();
        var accept = host.AcceptSasAsync(TimeSpan.FromSeconds(30));
        using var sb = await b.JoinSasAsync($"{ip}:{host.Port}");
        using var sa = await accept;
        Check(sa.Code == sb.Code && sa.Code.Length == 6, $"hai máy cùng mã {sa.Code}");
        var fa = sa.FinishAsync(true);
        var devB = await sb.FinishAsync(true);
        await fa;
        Check(devB.Fingerprint == a.Fingerprint && a.Devices().Length == 1, "ghép đôi lưu hai chiều");

        b.Write("chi", "1", """{"so_tien":250}""");
        var file = Path.Combine(root, "anh.bin");
        File.WriteAllBytes(file, new byte[1_300_000]);
        var hash = b.FileImport(file);

        using var listener = b.Listen();
        var served = listener.ServeOneAsync();
        ulong seen = 0;
        var progress = new SyncProgress(p => seen = p.Done);
        var rep = await a.SyncWithAsync(b.Fingerprint, $"{ip}:{listener.Port}", [hash], progress);
        var srv = await served;
        Check(rep.Rows == 1 && rep.Files.Length == 1, $"đồng bộ: {rep.Rows} bản ghi, {rep.Files.Length} tệp");
        Check(srv.Peer == a.Fingerprint, "bên nghe biết máy gọi");
        Check(seen == 1_300_000, $"tiến độ tới {seen}");
        Check(a.Read("chi", "1") == """{"so_tien":250}""", "đọc bản ghi nhận về");
        Check(a.FilePath(hash) is { } p && new FileInfo(p).Length == 1_300_000, "tệp nhận đủ");
        Check(a.ChangesAfter(0).Single().Value?.GetProperty("so_tien").GetInt32() == 250, "nhật ký thay đổi");

        // Quyền theo thiết bị (ADR-0008): B coi A chỉ đọc ⇒ không nhận bản ghi của A.
        Check(b.Devices().Single().Access?.Mode == "read_write", "quyền: ghép mới đọc/ghi");
        Check(b.SetDeviceAccess(a.Fingerprint, DeviceAccess.ReadOnly), "quyền: đặt chỉ đọc");
        Check(b.Devices().Single().Access?.Mode == "read_only", "quyền: lưu chỉ đọc");
        Check(!b.SetDeviceAccess(new string('C', 64), DeviceAccess.ReadOnly), "quyền: thiết bị không có");
        a.Write("chi", "2", """{"so_tien":1}""");
        using var l2 = b.Listen();
        var served2 = l2.ServeOneAsync();
        await a.SyncWithAsync(b.Fingerprint, $"{ip}:{l2.Port}", []);
        var srv2 = await served2;
        Check(srv2.Report.Rows == 0 && b.Read("chi", "2") is null, "quyền: B không nhận bản ghi của máy chỉ đọc");
        Check(b.SetDeviceAccess(a.Fingerprint, DeviceAccess.Limited(["chi"])), "quyền: giới hạn bảng");
        Check(b.Devices().Single().Access?.Tables?.SequenceEqual(["chi"]) == true, "quyền: lưu bảng giới hạn");
    }
}
// ---- Thay khoá thiết bị (ADR-0010): B đổi khoá, mở lại; A nối tới vân tay cũ, chuyển sang vân tay mới, giữ quyền.
{
    var id0 = DeviceIdentity.Generate();
    var id1 = id0.Rotate();
    Check(id1.CertDer.Length > id0.CertDer.Length && !id1.KeyPkcs8Der.SequenceEqual(id0.KeyPkcs8Der), "thay khoá: danh tính mới");
    try { new DeviceIdentity(id1.CertDer, id0.KeyPkcs8Der).Rotate(); Check(false, "thay khoá: khoá lệch"); }
    catch (TsulinkException e) { Check(e.Code == TsulinkError.Identity, "thay khoá: khoá lệch chứng thư ⇒ Identity"); }
    if (ip is not null)
    {
        var dirB = Path.Combine(root, "rb");
        using var a = TsulinkNode.Open(Path.Combine(root, "ra"), "qulythuchi", "Máy A", 2, DeviceIdentity.Generate());
        var b = TsulinkNode.Open(dirB, "qulythuchi", "Máy B", 2, id0);
        using (var host = a.OpenPairingHost())
        {
            var accept = host.AcceptSasAsync(TimeSpan.FromSeconds(30));
            using var sb = await b.JoinSasAsync($"{ip}:{host.Port}");
            using var sa = await accept;
            var fa = sa.FinishAsync(true);
            await sb.FinishAsync(true);
            await fa;
        }
        var oldFp = b.Fingerprint;
        Check(a.SetDeviceAccess(oldFp, DeviceAccess.ReadOnly), "thay khoá: A đặt B chỉ đọc");
        var idNew = b.RotateIdentity();
        Check(b.Fingerprint == oldFp, "thay khoá: nút đang mở không đổi");
        b.Dispose();
        b = TsulinkNode.Open(dirB, "qulythuchi", "Máy B", 2, idNew);
        try
        {
            Check(b.Fingerprint != oldFp, "thay khoá: mở lại bằng vân tay mới");
            using var l = b.Listen();
            var served = l.ServeOneAsync();
            await a.SyncWithAsync(oldFp, $"{ip}:{l.Port}", []);
            await served;
            var dev = a.Devices().Single();
            Check(dev.Fingerprint == b.Fingerprint && dev.Alias == "Máy B" && dev.Access?.Mode == "read_only",
                "thay khoá: A chuyển sang vân tay mới, giữ tên + quyền");
            var log = a.KeyRotations();
            Check(log.Length == 1 && log[0].Fingerprint == oldFp && log[0].ReplacedBy == b.Fingerprint && log[0].At > 0,
                "thay khoá: nhật ký đổi khoá");
            Check(b.KeyRotations().Length == 0, "thay khoá: máy tự đổi khoá không ghi nhật ký thiết bị");
        }
        finally { b.Dispose(); }
    }
}
// ---- Kho mã hoá (ADR-0007): mở bằng khoá, tệp nhập/xuất, chặn mở không khoá / sai khoá.
{
    var dir = Path.Combine(root, "kho-ma");
    var id = DeviceIdentity.Generate();
    var sk = StorageKey.Generate();
    Check(sk.Length == 32 && sk.Any(x => x != 0), "kho mã: sinh khoá 32 byte");
    var src = Path.Combine(root, "bi-mat.bin");
    File.WriteAllText(src, "NOI-DUNG-BI-MAT");
    string h;
    using (var n = TsulinkNode.OpenEncrypted(dir, "qulythuchi", "Máy A", 2, id, sk))
    {
        h = n.FileImport(src);
        Check(n.FileHas(h) && n.FilePath(h) is null, "kho mã: có tệp, không trỏ tệp rõ");
        var outPath = Path.Combine(root, "ra.bin");
        n.FileExport(h, outPath);
        Check(File.ReadAllText(outPath) == "NOI-DUNG-BI-MAT", "kho mã: xuất tệp khớp");
    }
    try { TsulinkNode.Open(dir, "qulythuchi", "Máy A", 2, id).Dispose(); Check(false, "kho mã: mở không khoá"); }
    catch (TsulinkException e) { Check(e.Code == TsulinkError.StorageKeyRequired, "kho mã: mở không khoá ⇒ StorageKeyRequired"); }
    try { TsulinkNode.OpenEncrypted(dir, "qulythuchi", "Máy A", 2, id, StorageKey.Generate()).Dispose(); Check(false, "kho mã: sai khoá"); }
    catch (TsulinkException e) { Check(e.Code == TsulinkError.StorageKey, "kho mã: sai khoá ⇒ StorageKey"); }
    var leak = Directory.EnumerateFiles(dir, "*", SearchOption.AllDirectories)
        .Any(f => File.ReadAllText(f).Contains("NOI-DUNG-BI-MAT"));
    Check(!leak, "kho mã: không tệp nào chứa bản rõ");
}
// ---- .tsubak (ADR-0002 + ADR-0006): xuất/nhập theo luồng, tiến độ, huỷ, lỗi có kiểu.
{
    var dir = Path.Combine(root, "tsubak");
    Directory.CreateDirectory(dir);
    var csv = Path.Combine(dir, "a.csv");
    File.WriteAllText(csv, "ngay,so_tien\n01/12/2026,-45000\n");
    var big = Path.Combine(dir, "b.bin");
    var bigBytes = new byte[700_000];
    new Random(7).NextBytes(bigBytes);
    File.WriteAllBytes(big, bigBytes);
    var pw = "mật khẩu thử " + Environment.ProcessId;
    var outPath = Path.Combine(dir, "sao-luu.tsubak");
    var last = new TsubakProgress();
    var m = await Tsubak.ExportAsync(outPath, "qulythuchi", 2,
        [new TsubakSource("data/a.csv", csv), new TsubakSource("files/b.bin", big)], pw,
        new SyncTsubakProgress(p => last = p));
    Check(m.Encrypted && m.Entries.Length == 2 && m.Entries[1].Size == 700_000, "tsubak: xuất có mã hoá, bản kê đủ");
    Check(last.Done == last.Total && last.Total == 2 * (ulong)(new FileInfo(csv).Length + 700_000),
        $"tsubak: tiến độ xuất tới {last.Done}/{last.Total}");
    Check(Tsubak.Inspect(outPath) == new TsubakInfo("qulythuchi", true, null), "tsubak: inspect không cần mật khẩu");
    var b = await Tsubak.ImportAsync(outPath, "qulythuchi", pw);
    Check(b.Entries[1].Data.AsSpan().SequenceEqual(bigBytes) && b.Entries[0].Path == "data/a.csv",
        "tsubak: nhập khớp từng byte");
    try { await Tsubak.ImportAsync(outPath, "qulythuchi", "sai mật khẩu rồi"); Check(false, "tsubak: sai mật khẩu"); }
    catch (TsubakException e) { Check(e.Code == TsulinkError.WrongPassword, "tsubak: sai mật khẩu ⇒ WrongPassword"); }
    try { await Tsubak.ImportAsync(outPath, "sound-db", pw); Check(false, "tsubak: sai app"); }
    catch (TsubakException e) { Check(e is { Code: TsulinkError.Backup, Fault: TsubakFault.WrongApp }, "tsubak: sai app ⇒ Backup/WrongApp"); }
    try { Tsubak.Inspect(csv); Check(false, "tsubak: không phải .tsubak"); }
    catch (TsubakException e) { Check(e.Fault == TsubakFault.NotTsubak, "tsubak: không phải .tsubak ⇒ NotTsubak"); }
    var dest = Path.Combine(dir, "bung");
    using (var cts = new CancellationTokenSource())
    {
        cts.Cancel();
        try { await Tsubak.ExtractAsync(outPath, "qulythuchi", pw, dest, ct: cts.Token); Check(false, "tsubak: huỷ"); }
        catch (OperationCanceledException) { Check(!Directory.Exists(dest), "tsubak: huỷ ⇒ không để thư mục dở"); }
    }
    await Tsubak.ExtractAsync(outPath, "qulythuchi", pw, dest);
    Check(File.ReadAllBytes(Path.Combine(dest, "files", "b.bin")).AsSpan().SequenceEqual(bigBytes), "tsubak: bung khớp từng byte");
    try { await Tsubak.ExtractAsync(outPath, "qulythuchi", pw, dest); Check(false, "tsubak: đích đã có"); }
    catch (TsubakException e) { Check(e.Fault == TsubakFault.Destination, "tsubak: đích đã có ⇒ Destination"); }

    // Tệp mẫu do v0.8.1 ghi (conformance/, vector chỉ THÊM) vẫn mở được qua .NET.
    var conf = Directory.GetCurrentDirectory();
    while (conf is not null && !Directory.Exists(Path.Combine(conf, "conformance"))) conf = Path.GetDirectoryName(conf);
    if (conf is null) { Check(false, "tsubak: không tìm thấy conformance/"); }
    else
    {
        var mau = Path.Combine(conf, "conformance", "tsubak-v1-mau-enc-nhieu-khoi.tsubak");
        // Mật khẩu thử công khai của tệp mẫu đọc từ vector (không gõ cứng trong mã).
        using var meta = System.Text.Json.JsonDocument.Parse(File.ReadAllText(Path.Combine(conf, "conformance", "tsubak-v1-mau.json")));
        var old = await Tsubak.ImportAsync(mau, meta.RootElement.GetProperty("app").GetString()!,
            meta.RootElement.GetProperty("password").GetString());
        Check(old.Entries.Length == 5 && old.Entries[4].Data.Length == 150_000 && old.Manifest.CreatedAt == 1_795_000_000,
            "tsubak: mở tệp mẫu v0.8.1 (nhiều khối secretstream)");
    }
}

Directory.Delete(root, true);
Console.WriteLine(failures == 0 ? "TẤT CẢ ĐẠT" : $"{failures} SAI");
return failures == 0 ? 0 : 1;

sealed class SyncTsubakProgress(Action<TsubakProgress> f) : IProgress<TsubakProgress>
{
    public void Report(TsubakProgress value) => f(value);
}

/// <summary>IProgress gọi ngay trên luồng báo (Progress&lt;T&gt; đẩy qua SynchronizationContext - chậm/khó kiểm).</summary>
sealed class SyncProgress(Action<TransferProgress> f) : IProgress<TransferProgress>
{
    public void Report(TransferProgress value) => f(value);
}
