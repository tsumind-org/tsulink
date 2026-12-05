// Test trọn đường qua thư viện Rust thật (target/<profile>/libtsulink_dart.*): hai thiết bị trong một tiến trình, nối
// qua địa chỉ mạng nội bộ (loopback bị luật L1 chặn). Chạy: cargo build -p tsulink_dart && flutter test
import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated_io.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tsulink/tsulink.dart';

String _libPath() {
  final profile = Platform.environment['TSULINK_PROFILE'] ?? 'debug';
  final name = Platform.isWindows
      ? 'tsulink_dart.dll'
      : Platform.isMacOS
      ? 'libtsulink_dart.dylib'
      : 'libtsulink_dart.so';
  return '${Directory.current.path}/../../target/$profile/$name';
}

void main() {
  late Directory root;

  setUpAll(() async {
    await RustLib.init(externalLibrary: ExternalLibrary.open(_libPath()));
    root = await Directory.systemTemp.createTemp('tsulink-dart-');
  });

  tearDownAll(() => root.delete(recursive: true));

  Future<LinkNode> open(String name, int schema) async => LinkNode.open(
    dataDir: '${root.path}/$name',
    app: 'qulythuchi',
    alias: 'Máy $name',
    schemaVersion: schema,
    identity: await generateIdentity(),
  );

  test('phiên bản lõi', () {
    expect(tsulinkVersion(), '0.12.0');
  });

  test('lỗi mang mã ổn định, huỷ được lệnh đang chờ', () async {
    final a = await open('loi', 1);
    await expectLater(
      a.write(table: '', key: 'k', valueJson: '1'),
      throwsA(isA<LinkError>().having((e) => e.code, 'code', LinkErrorCode.invalidInput)),
    );
    final l = await a.listen(port: 0);
    final c = LinkCancel();
    final f = l.serveOne(wanted: [], onProgress: (_, _, _) {}, cancel: c);
    await Future<void>.delayed(const Duration(milliseconds: 100));
    c.cancel();
    await expectLater(f, throwsA(isA<LinkError>().having((e) => e.code, 'code', LinkErrorCode.cancelled)));
  });

  test('ghép đôi QR rồi đồng bộ bản ghi + tệp', () async {
    final ip = localIps().where((i) => !i.contains(':')).firstOrNull;
    if (ip == null) {
      markTestSkipped('máy không có địa chỉ IPv4 mạng nội bộ');
      return;
    }
    final a = await open('a', 2);
    final b = await open('b', 2);
    final host = await a.openPairingHost(port: 0);
    final uri = await host.qrUri(ips: [ip]);
    expect(uri, startsWith('tsulink:1?'));
    final accepted = host.acceptQr(cancel: LinkCancel());
    final joined = await b.joinQr(uri: uri, cancel: LinkCancel());
    expect(joined.fingerprint, a.fingerprint);
    expect((await accepted).alias, 'Máy b');

    await b.write(table: 'chi', key: '1', valueJson: '{"so_tien":99}');
    final src = File('${root.path}/anh.bin')..writeAsBytesSync(List.filled(1200000, 5));
    final hash = await b.fileImport(path: src.path);

    final l = await b.listen(port: 0);
    final port = await l.port();
    final served = l.serveOne(wanted: [], onProgress: (_, _, _) {}, cancel: LinkCancel());
    var seen = 0;
    final rep = await a.syncWith(
      peer: b.fingerprint,
      addr: '$ip:$port',
      wanted: [hash],
      onProgress: (h, done, total) => seen = done,
      cancel: LinkCancel(),
    );
    expect((await served).peer, a.fingerprint);
    expect(rep.rows, 1);
    expect(rep.files, hasLength(1));
    expect(await a.read(table: 'chi', key: '1'), '{"so_tien":99}');
    expect(File((await a.filePath(hash: hash))!).lengthSync(), 1200000);
    final changes = await a.changesAfter(after: 0, limit: 100);
    expect(changes.single.key, '1');
    expect((await a.devices()).single.fingerprint, b.fingerprint);
    // Tiến độ gửi không chờ Dart ⇒ đợi sự kiện cuối (máy CI chậm có thể tới trễ).
    for (var i = 0; i < 100 && seen < 1200000; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    expect(seen, 1200000);

    // Quyền theo thiết bị (ADR-0008): B coi A chỉ đọc ⇒ không nhận bản ghi của A.
    expect((await b.devices()).single.access.mode, LinkAccessMode.readWrite);
    expect(
      await b.setDeviceAccess(
        fingerprint: a.fingerprint,
        access: const LinkAccess(mode: LinkAccessMode.readOnly, tables: [], docs: []),
      ),
      isTrue,
    );
    await a.write(table: 'chi', key: '2', valueJson: '1');
    final l2 = await b.listen(port: 0);
    final port2 = await l2.port();
    final served2 = l2.serveOne(wanted: [], onProgress: (_, _, _) {}, cancel: LinkCancel());
    await a.syncWith(
      peer: b.fingerprint,
      addr: '$ip:$port2',
      wanted: [],
      onProgress: (_, _, _) {},
      cancel: LinkCancel(),
    );
    expect((await served2).report.rows, 0);
    expect(await b.read(table: 'chi', key: '2'), isNull);
    await b.setDeviceAccess(
      fingerprint: a.fingerprint,
      access: const LinkAccess(mode: LinkAccessMode.limited, tables: ['chi'], docs: []),
    );
    final acc = (await b.devices()).single.access;
    expect(acc.mode, LinkAccessMode.limited);
    expect(acc.tables, ['chi']);
  });

  test('thay khoá: máy kia chuyển sang vân tay mới, giữ tên + quyền (ADR-0010)', () async {
    final id0 = await generateIdentity();
    final id1 = await rotateIdentity(identity: id0);
    expect(id1.certDer.length, greaterThan(id0.certDer.length));
    await expectLater(
      rotateIdentity(
        identity: LinkIdentity(certDer: id1.certDer, keyPkcs8Der: id0.keyPkcs8Der),
      ),
      throwsA(isA<LinkError>().having((e) => e.code, 'code', LinkErrorCode.identity)),
    );
    final ip = localIps().where((i) => !i.contains(':')).firstOrNull;
    if (ip == null) {
      markTestSkipped('máy không có địa chỉ IPv4 mạng nội bộ');
      return;
    }
    final a = await open('ra', 2);
    Future<LinkNode> openB(LinkIdentity id) =>
        LinkNode.open(dataDir: '${root.path}/rb', app: 'qulythuchi', alias: 'Máy rb', schemaVersion: 2, identity: id);
    var b = await openB(id0);
    final host = await a.openPairingHost(port: 0);
    final uri = await host.qrUri(ips: [ip]);
    final accepted = host.acceptQr(cancel: LinkCancel());
    await b.joinQr(uri: uri, cancel: LinkCancel());
    await accepted;
    final oldFp = b.fingerprint;
    expect(
      await a.setDeviceAccess(
        fingerprint: oldFp,
        access: const LinkAccess(mode: LinkAccessMode.readOnly, tables: [], docs: []),
      ),
      isTrue,
    );
    final idNew = await b.rotateIdentity();
    expect(b.fingerprint, oldFp, reason: 'nút đang mở không đổi');
    b.dispose();
    b = await openB(idNew);
    expect(b.fingerprint, isNot(oldFp));
    final l = await b.listen(port: 0);
    final port = await l.port();
    final served = l.serveOne(wanted: [], onProgress: (_, _, _) {}, cancel: LinkCancel());
    await a.syncWith(peer: oldFp, addr: '$ip:$port', wanted: [], onProgress: (_, _, _) {}, cancel: LinkCancel());
    await served;
    final dev = (await a.devices()).single;
    expect(dev.fingerprint, b.fingerprint);
    expect(dev.alias, 'Máy rb');
    expect(dev.access.mode, LinkAccessMode.readOnly);
    final log = await a.keyRotations();
    expect(log, hasLength(1));
    expect(log.single.fingerprint, oldFp);
    expect(log.single.replacedBy, b.fingerprint);
    expect(log.single.at, greaterThan(0));
    expect(await b.keyRotations(), isEmpty);
  });

  test('kho mã hoá: tệp nhập/xuất, chặn mở không khoá và sai khoá (ADR-0007)', () async {
    final dir = '${root.path}/kho-ma';
    final id = await generateIdentity();
    final key = await generateStorageKey();
    expect(key.length, 32);
    final src = File('${root.path}/bi-mat.bin')..writeAsStringSync('NOI-DUNG-BI-MAT');
    final a = await LinkNode.openEncrypted(
      dataDir: dir,
      app: 'qulythuchi',
      alias: 'Máy A',
      schemaVersion: 1,
      identity: id,
      storageKey: key,
    );
    expect(a.isEncrypted, isTrue);
    final hash = await a.fileImport(path: src.path);
    expect(await a.fileHas(hash: hash), isTrue);
    expect(await a.filePath(hash: hash), isNull);
    final out = '${root.path}/ra.bin';
    await a.fileExport(hash: hash, destPath: out);
    expect(File(out).readAsStringSync(), 'NOI-DUNG-BI-MAT');
    a.dispose();
    await expectLater(
      LinkNode.open(dataDir: dir, app: 'qulythuchi', alias: 'Máy A', schemaVersion: 1, identity: id),
      throwsA(isA<LinkError>().having((e) => e.code, 'code', LinkErrorCode.storageKeyRequired)),
    );
    await expectLater(
      LinkNode.openEncrypted(
        dataDir: dir,
        app: 'qulythuchi',
        alias: 'Máy A',
        schemaVersion: 1,
        identity: id,
        storageKey: await generateStorageKey(),
      ),
      throwsA(isA<LinkError>().having((e) => e.code, 'code', LinkErrorCode.storageKey)),
    );
    for (final f in Directory(dir).listSync(recursive: true).whereType<File>()) {
      expect(f.readAsBytesSync().length, greaterThan(0));
      expect(String.fromCharCodes(f.readAsBytesSync()).contains('NOI-DUNG-BI-MAT'), isFalse, reason: f.path);
    }
  });
}
