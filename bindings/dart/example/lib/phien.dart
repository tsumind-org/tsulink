// Trạng thái app thử thật: một LinkNode, nhật ký thao tác, cổng ghép đôi/đồng bộ đang mở.
//
// App CHỈ để chủ dự án chạy mục 10 `LOCAL_SYNC.md` trên hai máy thật (docs/THU_THAT.md) - không phải sản phẩm.
// Lệch chuẩn có chủ đích: khoá riêng của danh tính lưu ở thư mục dữ liệu riêng của app (app thật PHẢI dùng kho bí mật
// của hệ điều hành, xem `LinkIdentity`).
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';
import 'package:tsulink/tsulink.dart';

/// Mã sản phẩm dùng cho khám phá + `.tsubak` (chỉ chữ thường, số, `-`).
const appId = 'tsulink-thu';

/// Bảng giữ danh sách tệp (khoá = BLAKE3) để máy kia biết mà xin tệp.
const bangTep = 'tep';

/// Một dòng nhật ký.
class Dong {
  Dong(this.luc, this.chu, {this.loi = false});
  final DateTime luc;
  final String chu;
  final bool loi;

  @override
  String toString() {
    final t = luc.toIso8601String().substring(11, 19);
    return '$t ${loi ? '❌' : '•'} $chu';
  }
}

/// Bản ghi hiện hành (đã gộp nhật ký thay đổi theo khoá).
class BanGhi {
  BanGhi(this.bang, this.khoa, this.giaTri, this.hlcMs);
  final String bang;
  final String khoa;
  final String? giaTri;
  final int hlcMs;
}

class Phien extends ChangeNotifier {
  static const _kenh = MethodChannel('tsulink_thu/multicast');

  late Directory goc;
  LinkNode? node;
  String bietDanh = '';
  int luocDo = 1;
  final nhatKy = <Dong>[];

  LinkPairingHost? congGhep;
  int? congGhepSo;
  LinkCancel huyGhep = LinkCancel();

  LinkListener? congDongBo;
  int? congDongBoSo;
  LinkDiscovery? khamPha;
  LinkCancel huyDongBo = LinkCancel();
  final mayThay = <String, LinkPeer>{};

  bool dangChay = false;
  String? tienDo;

  File get _tepDanhTinh => File('${goc.path}/danh-tinh-thu.bin');
  File get _tepCauHinh => File('${goc.path}/cau-hinh.json');
  Directory get thuMucNode => Directory('${goc.path}/node');
  Directory get thuMucSaoLuu => Directory('${goc.path}/sao-luu');

  void ghi(String chu, {bool loi = false}) {
    nhatKy.insert(0, Dong(DateTime.now(), chu, loi: loi));
    if (nhatKy.length > 500) nhatKy.removeLast();
    notifyListeners();
  }

  /// Chạy một thao tác, ghi kết quả/lỗi (kèm mã ổn định) vào nhật ký.
  /// [nen] = việc chờ lâu chạy nền (cổng nghe, khám phá) - không khoá các nút.
  Future<T?> chay<T>(String ten, Future<T> Function() f, {bool nen = false}) async {
    if (!nen) dangChay = true;
    notifyListeners();
    try {
      final r = await f();
      return r;
    } on LinkError catch (e) {
      ghi('$ten: mã ${e.code} - ${e.message}', loi: true);
    } on TsubakException catch (e) {
      ghi('$ten: tsubak mã ${e.code}/${e.detail} (${e.runtimeType}) - ${e.message}', loi: true);
    } on Object catch (e) {
      ghi('$ten: $e', loi: true);
    } finally {
      if (!nen) {
        dangChay = false;
        tienDo = null;
      }
      notifyListeners();
    }
    return null;
  }

  Future<void> khoiDong() async {
    await RustLib.init();
    goc = Directory('${(await getApplicationSupportDirectory()).path}/tsulink-thu');
    await goc.create(recursive: true);
    bietDanh = Platform.isAndroid
        ? 'Android'
        : Platform.isWindows
        ? 'Windows'
        : Platform.operatingSystem;
    if (await _tepCauHinh.exists()) {
      final c = jsonDecode(await _tepCauHinh.readAsString()) as Map<String, dynamic>;
      bietDanh = c['bietDanh'] as String? ?? bietDanh;
      luocDo = c['luocDo'] as int? ?? 1;
    }
    await moNode();
  }

  Future<LinkIdentity> _danhTinh() async {
    final f = _tepDanhTinh;
    if (await f.exists()) {
      final b = await f.readAsBytes();
      final n = ByteData.sublistView(b, 0, 4).getUint32(0);
      return LinkIdentity(certDer: b.sublist(4, 4 + n), keyPkcs8Der: b.sublist(4 + n));
    }
    final id = await generateIdentity();
    final head = ByteData(4)..setUint32(0, id.certDer.length);
    await f.writeAsBytes([...head.buffer.asUint8List(), ...id.certDer, ...id.keyPkcs8Der], flush: true);
    return id;
  }

  /// Mở (lại) node theo biệt danh + lược đồ hiện tại.
  Future<void> moNode() async {
    await dongCongGhep();
    await dongCongDongBo();
    node?.dispose();
    node = null;
    await _tepCauHinh.writeAsString(jsonEncode({'bietDanh': bietDanh, 'luocDo': luocDo}));
    node = await chay(
      'Mở thiết bị',
      () async => LinkNode.open(
        dataDir: thuMucNode.path,
        app: appId,
        alias: bietDanh,
        schemaVersion: luocDo,
        identity: await _danhTinh(),
      ),
    );
    if (node != null) ghi('Mở thiết bị "$bietDanh", lược đồ $luocDo, vân tay ${ngan(node!.fingerprint)}');
  }

  /// Xoá mọi dữ liệu thử (danh tính, bản ghi, thiết bị đã ghép, sao lưu) - để chạy lại ca kiểm từ đầu.
  Future<void> xoaHet() async {
    await dongCongGhep();
    await dongCongDongBo();
    node?.dispose();
    node = null;
    for (final e in goc.listSync()) {
      e.deleteSync(recursive: true);
    }
    ghi('Đã xoá toàn bộ dữ liệu thử');
    await moNode();
  }

  // ---------- Ghép đôi ----------

  Future<void> moCongGhep() async {
    final n = node;
    if (n == null || congGhep != null) return;
    huyGhep = LinkCancel();
    congGhep = await chay('Mở cổng ghép đôi', () => n.openPairingHost(port: 0));
    if (congGhep != null) {
      congGhepSo = await congGhep!.port();
      ghi('Cổng ghép đôi mở ở cổng $congGhepSo');
    }
    notifyListeners();
  }

  Future<void> dongCongGhep() async {
    if (congGhep == null) return;
    huyGhep.cancel();
    congGhep!.dispose();
    congGhep = null;
    congGhepSo = null;
    ghi('Đã đóng cổng ghép đôi');
  }

  /// Tạo URI QR mới (hạn 120 giây) rồi chờ máy kia dùng.
  Future<String?> taoQr() async {
    final h = congGhep;
    if (h == null) return null;
    final uri = await chay('Tạo mã QR', () => h.qrUri(ips: []));
    if (uri == null) return null;
    ghi('Mã QR mới (hạn 120 giây): $uri');
    huyGhep = LinkCancel();
    final c = huyGhep;
    // Không chờ: màn hình vẫn dùng được trong lúc đợi máy kia.
    chay('Chờ máy kia dùng mã QR', () => h.acceptQr(cancel: c), nen: true).then((d) {
      if (d != null) ghi('Đã ghép đôi (QR) với "${d.alias}" ${ngan(d.fingerprint)}');
    });
    return uri;
  }

  Future<LinkSas?> choSoMa() async {
    final h = congGhep;
    if (h == null) return null;
    huyGhep = LinkCancel();
    final c = huyGhep;
    ghi('Chờ máy kia nối để so mã số (tối đa 300 giây)');
    return chay('Chờ so mã số', () => h.acceptSas(waitSecs: 300, cancel: c));
  }

  Future<void> ghepQr(String uri) async {
    final n = node;
    if (n == null) return;
    huyGhep = LinkCancel();
    final d = await chay('Ghép bằng mã QR', () => n.joinQr(uri: uri.trim(), cancel: huyGhep));
    if (d != null) ghi('Đã ghép đôi (QR) với "${d.alias}" ${ngan(d.fingerprint)}');
  }

  Future<LinkSas?> noiSoMa(String addr) async {
    final n = node;
    if (n == null) return null;
    huyGhep = LinkCancel();
    return chay('Nối để so mã số', () => n.joinSas(addr: addr.trim(), cancel: huyGhep));
  }

  Future<void> ketThucSoMa(LinkSas s, bool khop) async {
    final d = await chay(khop ? 'Xác nhận mã khớp' : 'Báo mã không khớp', () => s.finish(confirmed: khop));
    if (d != null) ghi('Đã ghép đôi (so mã số) với "${d.alias}" ${ngan(d.fingerprint)}');
  }

  void huyThaoTacGhep() {
    huyGhep.cancel();
    ghi('Đã bấm Huỷ (ghép đôi)');
  }

  Future<List<LinkDevice>> thietBi() async => await node?.devices() ?? const [];

  Future<void> boGhep(String fp) async {
    final n = node;
    if (n == null) return;
    final r = await chay('Bỏ ghép đôi', () => n.removeDevice(fingerprint: fp));
    if (r != null) ghi('Bỏ ghép đôi ${ngan(fp)}: $r');
    notifyListeners();
  }

  // ---------- Dữ liệu ----------

  Future<List<BanGhi>> banGhi() async {
    final n = node;
    if (n == null) return const [];
    final m = <String, BanGhi>{};
    var sau = 0;
    while (true) {
      final ds = await n.changesAfter(after: sau, limit: 500);
      for (final c in ds) {
        m['${c.table}\u0000${c.key}'] = BanGhi(c.table, c.key, c.valueJson, c.hlcMs);
        sau = max(sau, c.seq);
      }
      if (ds.length < 500) break;
    }
    final l = m.values.toList()..sort((a, b) => b.hlcMs.compareTo(a.hlcMs));
    return l;
  }

  Future<void> ghiBanGhi(String bang, String khoa, String json) async {
    final n = node;
    if (n == null) return;
    final ok = await chay('Ghi $bang/$khoa', () async {
      await n.write(table: bang, key: khoa, valueJson: json);
      return true;
    });
    if (ok == true) ghi('Đã ghi $bang/$khoa = $json');
  }

  Future<void> xoaBanGhi(String bang, String khoa) async {
    final n = node;
    if (n == null) return;
    final ok = await chay('Xoá $bang/$khoa', () async {
      await n.delete(table: bang, key: khoa);
      return true;
    });
    if (ok == true) ghi('Đã xoá $bang/$khoa (bia mộ)');
  }

  Future<void> donBiaMo() async {
    final n = node;
    if (n == null) return;
    final k = await chay('Dọn bia mộ', n.purgeTombstones);
    if (k != null) ghi('Dọn $k bia mộ');
  }

  /// Tạo tệp ngẫu nhiên [mb] MiB, đưa vào kho tệp và ghi bản ghi `tep/<BLAKE3>` để máy kia biết mà xin.
  Future<void> taoTepThu(int mb) async {
    final n = node;
    if (n == null) return;
    await chay('Tạo tệp thử $mb MiB', () async {
      final tam = File('${goc.path}/tam-${DateTime.now().microsecondsSinceEpoch}.bin');
      final r = Random.secure();
      final s = tam.openWrite();
      final khoi = Uint8List(1 << 20);
      for (var i = 0; i < mb; i++) {
        for (var j = 0; j < khoi.length; j++) {
          khoi[j] = r.nextInt(256);
        }
        s.add(khoi);
      }
      await s.close();
      final hash = await n.fileImport(path: tam.path);
      await tam.delete();
      await n.write(
        table: bangTep,
        key: hash,
        valueJson: jsonEncode({'ten': 'thu-${mb}mib.bin', 'byte': mb << 20, 'tu': bietDanh}),
      );
      ghi('Tạo tệp $mb MiB, BLAKE3 ${ngan(hash)}');
    });
  }

  /// BLAKE3 các tệp có trong bảng `tep` mà máy này chưa có.
  Future<List<String>> tepThieu() async {
    final n = node;
    if (n == null) return const [];
    final l = <String>[];
    for (final b in await banGhi()) {
      if (b.bang == bangTep && b.giaTri != null && await n.filePath(hash: b.khoa) == null) l.add(b.khoa);
    }
    return l;
  }

  // ---------- Đồng bộ ----------

  Future<void> _multicast(bool bat) async {
    if (!Platform.isAndroid) return;
    try {
      await _kenh.invokeMethod<bool>(bat ? 'acquire' : 'release');
    } on PlatformException catch (e) {
      ghi('MulticastLock: ${e.message}', loi: true);
    }
  }

  void _tienDo(String h, int xong, int tong) {
    tienDo = 'Tệp ${ngan(h)}: ${(xong / max(tong, 1) * 100).toStringAsFixed(0)}% ($xong/$tong byte)';
    notifyListeners();
  }

  /// Mở cổng đồng bộ + rao/nghe khám phá; phục vụ lần lượt từng phiên tới khi đóng hoặc hết 10 phút không ai nối (L4).
  Future<void> moCongDongBo() async {
    final n = node;
    if (n == null || congDongBo != null) return;
    huyDongBo = LinkCancel();
    final c = huyDongBo;
    final l = await chay('Mở cổng đồng bộ', () => n.listen(port: 0));
    if (l == null) return;
    congDongBo = l;
    congDongBoSo = await l.port();
    ghi('Cổng đồng bộ mở ở cổng $congDongBoSo (đóng sau 10 phút không có kết nối)');
    await _multicast(true);
    khamPha = await chay('Bắt đầu khám phá', () async => n.startDiscovery());
    notifyListeners();
    _vongKhamPha(c);
    while (identical(congDongBo, l)) {
      final muon = await tepThieu();
      final s = await chay(
        'Phục vụ đồng bộ',
        () => l.serveOne(wanted: muon, onProgress: _tienDo, cancel: c),
        nen: true,
      );
      if (s == null) break;
      ghi('Đồng bộ (bên nghe) với ${ngan(s.peer)}: ${baoCao(s.report)}');
    }
    if (identical(congDongBo, l)) await dongCongDongBo();
  }

  Future<void> _vongKhamPha(LinkCancel c) async {
    final k = khamPha;
    final port = congDongBoSo;
    if (k == null || port == null) return;
    var lanRao = DateTime.fromMillisecondsSinceEpoch(0);
    while (identical(khamPha, k)) {
      if (DateTime.now().difference(lanRao).inSeconds >= 3) {
        lanRao = DateTime.now();
        final so = await chay('Rao', () => k.announce(port: port), nen: true);
        if (so == 0) ghi('Rao: không gửi được trên giao diện nào (mạng chặn multicast?)', loi: true);
      }
      final p = await chay('Nghe khám phá', () => k.next(waitMs: 1000, cancel: c), nen: true);
      if (p != null) {
        final moi = !mayThay.containsKey(p.fingerprint);
        mayThay[p.fingerprint] = p;
        if (moi) ghi('Thấy "${p.alias}" ở ${p.addr}${p.paired ? '' : ' (chưa ghép đôi)'}');
        notifyListeners();
      } else if (!identical(khamPha, k) || congDongBo == null) {
        break;
      }
    }
  }

  Future<void> dongCongDongBo() async {
    if (congDongBo == null && khamPha == null) return;
    huyDongBo.cancel();
    congDongBo?.dispose();
    khamPha?.dispose();
    congDongBo = null;
    congDongBoSo = null;
    khamPha = null;
    mayThay.clear();
    await _multicast(false);
    ghi('Đã đóng cổng đồng bộ');
  }

  /// Đồng bộ với máy đã ghép đôi: lượt 1 lấy bản ghi, lượt 2 (nếu cần) xin tệp mới biết.
  Future<void> dongBoVoi(String peer, String addr) async {
    final n = node;
    if (n == null) return;
    huyDongBo = LinkCancel();
    final c = huyDongBo;
    final r = await chay(
      'Đồng bộ với ${ngan(peer)}',
      () async => n.syncWith(peer: peer, addr: addr.trim(), wanted: await tepThieu(), onProgress: _tienDo, cancel: c),
    );
    if (r == null) return;
    ghi('Đồng bộ (bên gọi) với ${ngan(peer)} lượt 1: ${baoCao(r)}');
    final thieu = await tepThieu();
    if (thieu.isEmpty) return;
    ghi('Còn ${thieu.length} tệp chưa có - chờ máy kia sẵn sàng phiên mới rồi xin tệp');
    // Bên nghe phục vụ lần lượt từng phiên; cho nó quay lại serveOne.
    await Future<void>.delayed(const Duration(seconds: 1));
    final r2 = await chay(
      'Đồng bộ lượt 2',
      () => n.syncWith(peer: peer, addr: addr.trim(), wanted: thieu, onProgress: _tienDo, cancel: c),
    );
    if (r2 != null) ghi('Đồng bộ lượt 2: ${baoCao(r2)}');
  }

  void huyDongBoDangChay() {
    huyDongBo.cancel();
    ghi('Đã bấm Huỷ (đồng bộ) - cổng đồng bộ cũng đóng');
    dongCongDongBo();
  }

  // ---------- .tsubak ----------

  /// Xuất mọi bản ghi + tệp trong bảng `tep` ra `.tsubak`, rồi đưa chính tệp `.tsubak` vào kho tệp (bản ghi
  /// `tep/<BLAKE3>`, loại `tsubak`) để đồng bộ sang máy kia mà khỏi chép tay.
  Future<void> xuatTsubak(String? matKhau) async {
    final n = node;
    if (n == null) return;
    await chay('Xuất .tsubak', () async {
      await thuMucSaoLuu.create(recursive: true);
      final ds = await banGhi();
      final banGhiJson = jsonEncode([
        for (final b in ds.where((b) => b.giaTri != null))
          {'bang': b.bang, 'khoa': b.khoa, 'gia_tri': jsonDecode(b.giaTri!)},
      ]);
      final nguon = <TsubakSource>[TsubakSource(path: 'data/ban-ghi.json', data: utf8.encode(banGhiJson))];
      for (final b in ds.where((b) => b.bang == bangTep && b.giaTri != null)) {
        final v = jsonDecode(b.giaTri!) as Map<String, dynamic>;
        if (v['loai'] == 'tsubak') continue;
        final p = await n.filePath(hash: b.khoa);
        if (p != null) nguon.add(TsubakSource(path: 'tep/${b.khoa}.bin', srcPath: p));
      }
      final ten = 'thu-${DateTime.now().toIso8601String().replaceAll(RegExp(r'[^0-9]'), '').substring(0, 14)}.tsubak';
      final ra = '${thuMucSaoLuu.path}/$ten';
      final m = await tsubakWrite(
        app: appId,
        schemaVersion: luocDo,
        entries: nguon,
        password: (matKhau == null || matKhau.isEmpty) ? null : matKhau,
        outPath: ra,
        onProgress: (p) {
          tienDo = 'Ghi .tsubak: ${p.done}/${p.total} byte';
          notifyListeners();
        },
      );
      final hash = await n.fileImport(path: ra);
      await n.write(
        table: bangTep,
        key: hash,
        valueJson: jsonEncode({'ten': ten, 'loai': 'tsubak', 'byte': File(ra).lengthSync(), 'tu': bietDanh}),
      );
      ghi('Xuất $ten (${m.encrypted ? 'có' : 'KHÔNG'} mã hoá, ${m.entries.length} tệp), BLAKE3 ${ngan(hash)}');
      for (final e in m.entries) {
        ghi('  ${e.path}: ${e.size} byte, SHA-256 ${e.sha256.substring(0, 16)}…');
      }
    });
  }

  /// Các bản `.tsubak` đã có trên máy (tự xuất hoặc nhận qua đồng bộ).
  Future<List<(String, String)>> dsTsubak() async {
    final n = node;
    if (n == null) return const [];
    final l = <(String, String)>[];
    for (final b in await banGhi()) {
      if (b.bang != bangTep || b.giaTri == null) continue;
      final v = jsonDecode(b.giaTri!) as Map<String, dynamic>;
      if (v['loai'] != 'tsubak') continue;
      final p = await n.filePath(hash: b.khoa);
      if (p != null) l.add(('${v['ten']} (từ ${v['tu']})', p));
    }
    return l;
  }

  Future<void> nhapTsubak(String duongDan, String? matKhau) async {
    await chay('Nhập .tsubak', () async {
      final info = await tsubakInspect(duongDan);
      ghi('Kiểm tra: app ${info.app}, ${info.encrypted ? 'cần mật khẩu' : 'không mã hoá'}');
      final dich = '${goc.path}/nhap-${DateTime.now().microsecondsSinceEpoch}';
      final m = await tsubakExtract(
        path: duongDan,
        app: appId,
        password: (matKhau == null || matKhau.isEmpty) ? null : matKhau,
        destDir: dich,
        onProgress: (p) {
          tienDo = 'Đọc .tsubak: ${p.done}/${p.total} byte';
          notifyListeners();
        },
      );
      ghi('Nhập xong (lược đồ ${m.schemaVersion}, ${m.entries.length} tệp, đã kiểm SHA-256 từng tệp) → $dich');
      for (final e in m.entries) {
        ghi('  ${e.path}: ${e.size} byte, SHA-256 ${e.sha256.substring(0, 16)}…');
      }
    });
  }
}

String ngan(String fp) => fp.length <= 12 ? fp : '${fp.substring(0, 12)}…';

String baoCao(LinkSyncReport r) =>
    '${r.rows} bản ghi, ${r.docs} tài liệu, ${r.files.length} tệp nhận${r.missing.isEmpty ? '' : ', ${r.missing.length} tệp máy kia không có'}';
