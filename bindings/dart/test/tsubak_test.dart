// `.tsubak` qua thư viện Rust thật (target/<profile>/libtsulink_dart.*): chạy lại vector
// conformance/tsubak-vectors-v1.json + khứ hồi tệp (LOCAL_SYNC.md mục 10). Chạy: cargo build -p tsulink_dart && flutter test
import 'dart:convert';
import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated_io.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tsulink/src/rust/api/conformance.dart';
import 'package:tsulink/src/rust/api/tsubak.dart' show TsubakError;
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

Uint8List _b64u(String s) => base64Url.decode(base64Url.normalize(s));

String _enc(List<int> b) => base64Url.encode(b).replaceAll('=', '');

Uint8List _pattern(int n) => Uint8List.fromList([for (var i = 0; i < n; i++) (i * 31 + 7) & 0xff]);

// Hằng khuôn TS 01 (crypto.rs): khối 64 KiB + 17 byte xác thực; đầu = tiền tố 4 + header 24.
const _full = 64 * 1024 + 17;
const _head = 4 + 24;

/// Áp đột biến `must_fail` - CÙNG ngữ nghĩa với crypto_vectors.rs và verify_libsodium.py.
Uint8List _mutate(Uint8List src, Map<String, dynamic> m) {
  var ct = List<int>.of(src);
  if (m['flip'] case final int flip) {
    final i = flip < 0 ? ct.length + flip : flip;
    ct[i] ^= 1;
  }
  if (m['truncate'] case final int t) ct = ct.sublist(0, ct.length - t);
  if (m['keep'] case final int k) ct = ct.sublist(0, k);
  if (m['drop_last_chunk'] == true) {
    final n = ((ct.length - _head + _full - 1) ~/ _full).clamp(1, 1 << 30);
    ct = ct.sublist(0, _head + (n - 1) * _full);
  }
  if (m['append_b64'] case final String a) ct.addAll(_b64u(a));
  if (m['swap_chunks'] case [final int a, final int b]) {
    final ca = ct.sublist(_head + a * _full, _head + (a + 1) * _full);
    final cb = ct.sublist(_head + b * _full, _head + (b + 1) * _full);
    ct.setRange(_head + a * _full, _head + (a + 1) * _full, cb);
    ct.setRange(_head + b * _full, _head + (b + 1) * _full, ca);
  }
  if (m['set_byte'] case [final int i, final int v]) ct[i] = v;
  return Uint8List.fromList(ct);
}

void main() {
  late Directory root;
  late Map<String, dynamic> v;

  setUpAll(() async {
    await RustLib.init(externalLibrary: ExternalLibrary.open(_libPath()));
    root = await Directory.systemTemp.createTemp('tsulink-tsubak-');
    v = jsonDecode(File('../../conformance/tsubak-vectors-v1.json').readAsStringSync()) as Map<String, dynamic>;
  });

  tearDownAll(() => root.delete(recursive: true));

  group('vector tsubak-vectors-v1.json', () {
    test('đúng khuôn', () => expect(v['format'], 'tsusync-stream-v1'));

    test('stream: mở được mọi ca', () async {
      final s = v['stream'] as Map<String, dynamic>;
      final key = _b64u(s['data_key'] as String);
      final cases = (s['cases'] as List).cast<Map<String, dynamic>>();
      expect(cases.length, greaterThanOrEqualTo(7));
      for (final c in cases) {
        final want = c['plaintext_pattern'] is int
            ? _pattern(c['plaintext_pattern'] as int)
            : _b64u(c['plaintext_b64'] as String);
        final got = await conformanceStreamDecrypt(
          dataKey: key,
          namespace: c['namespace'] as String,
          kind: c['kind'] as String,
          id: c['id'] as String,
          ciphertext: _b64u(c['ciphertext'] as String),
        );
        expect(got, want, reason: c['name'] as String);
      }
    });

    test('stream: từ chối mọi ca must_fail', () async {
      final s = v['stream'] as Map<String, dynamic>;
      final key = _b64u(s['data_key'] as String);
      final cases = (s['cases'] as List).cast<Map<String, dynamic>>();
      final fails = (s['must_fail'] as List).cast<Map<String, dynamic>>();
      expect(fails.length, greaterThanOrEqualTo(16));
      for (final f in fails) {
        final base = cases.firstWhere((c) => c['name'] == f['base']);
        final m = f['mutation'] as Map<String, dynamic>;
        final ctx = (m['context'] as Map<String, dynamic>?) ?? const {};
        String over(String k) => (ctx[k] as String?) ?? base[k] as String;
        await expectLater(
          conformanceStreamDecrypt(
            dataKey: m['key'] is String ? _b64u(m['key'] as String) : key,
            namespace: over('namespace'),
            kind: over('kind'),
            id: over('id'),
            ciphertext: _mutate(_b64u(base['ciphertext'] as String), m),
          ),
          throwsA(isA<TsubakError>().having((e) => (e.code, e.detail), 'mã', (11, 6))),
          reason: f['name'] as String,
        );
      }
    });

    test('kdf: suy khoá, từ chối, mở khoá', () async {
      final kdf = v['kdf'] as Map<String, dynamic>;
      for (final k in (kdf['cases'] as List).cast<Map<String, dynamic>>()) {
        final d = await conformanceDerive(
          password: k['password'] as String,
          salt: _b64u(k['salt'] as String),
          ops: BigInt.from(k['ops'] as int),
          mem: BigInt.from(k['mem'] as int),
        );
        expect(_enc(d.dataKey), k['data_key'], reason: k['name'] as String);
        expect(_enc(d.check), k['check'], reason: k['name'] as String);
      }
      for (final k in (kdf['reject'] as List).cast<Map<String, dynamic>>()) {
        final code = k['error'] == 'weak_password' ? 13 : 11;
        await expectLater(
          conformanceDerive(
            password: k['password'] as String,
            salt: _b64u(k['salt'] as String),
            ops: BigInt.from(k['ops'] as int),
            mem: BigInt.from(k['mem'] as int),
          ),
          throwsA(isA<TsubakError>().having((e) => e.code, 'code', code)),
          reason: k['name'] as String,
        );
      }
      for (final k in (kdf['unlock'] as List).cast<Map<String, dynamic>>()) {
        final f = conformanceUnlock(password: k['password'] as String, paramsJson: jsonEncode(k['params']));
        if (k.containsKey('error')) {
          await expectLater(
            f,
            throwsA(isA<TsubakError>().having((e) => e.code, 'code', 12)),
            reason: k['name'] as String,
          );
        } else {
          expect(_enc(await f), k['data_key'], reason: k['name'] as String);
        }
      }
    });
  });

  group('tệp .tsubak', () {
    // Mật khẩu sinh lúc chạy (không gõ cứng giá trị mật mã).
    final pw = 'mật khẩu thử ${DateTime.now().microsecondsSinceEpoch}';
    final csv = Uint8List.fromList(utf8.encode('ngay,muc_db\n01/12/2026,63.5\n'));

    Future<(String, File)> write({String? password}) async {
      final src = File('${root.path}/anh-${password == null ? 'mo' : 'kin'}.bin')..writeAsBytesSync(_pattern(300000));
      final out = '${root.path}/sao-luu-${password == null ? 'mo' : 'kin'}.tsubak';
      final m = await tsubakWrite(
        app: 'sound-db',
        schemaVersion: 3,
        entries: [
          TsubakSource(path: 'data/lich-su.csv', data: csv),
          TsubakSource(path: 'files/anh.bin', srcPath: src.path),
        ],
        password: password,
        outPath: out,
      );
      expect(m.entries.map((e) => e.path), ['data/lich-su.csv', 'files/anh.bin']);
      expect(m.entries[1].size, BigInt.from(300000));
      expect(m.encrypted, password != null);
      return (out, src);
    }

    test('có mã hoá: xem → đọc → bung khớp từng byte; sai/thiếu mật khẩu có kiểu', () async {
      expect(tsubakMinPasswordLength, 10);
      final (out, src) = await write(password: pw);
      final info = await tsubakInspect(out);
      expect((info.app, info.encrypted, info.schemaVersion), ('sound-db', true, null));
      final b = await tsubakRead(path: out, app: 'sound-db', password: pw);
      expect(b.manifest.schemaVersion, 3);
      expect(b.entries[0].data, csv);
      expect(b.entries[1].data, src.readAsBytesSync());
      final dest = '${root.path}/bung';
      final m = await tsubakExtract(path: out, app: 'sound-db', password: pw, destDir: dest);
      expect(m.entries.length, 2);
      expect(File('$dest/files/anh.bin').readAsBytesSync(), src.readAsBytesSync());
      await expectLater(
        tsubakRead(path: out, app: 'sound-db', password: '$pw-sai'),
        throwsA(isA<TsubakWrongPassword>()),
      );
      await expectLater(tsubakRead(path: out, app: 'sound-db'), throwsA(isA<TsubakWrongPassword>()));
      await expectLater(tsubakRead(path: out, app: 'qulythuchi', password: pw), throwsA(isA<TsubakWrongApp>()));
      await expectLater(
        tsubakExtract(path: out, app: 'sound-db', password: pw, destDir: dest),
        throwsA(isA<TsubakDestinationUnavailable>()),
      );
    });

    test('theo luồng: tiến độ tăng dần, huỷ không để rác, mở tệp mẫu v0.8.1', () async {
      final big = File('${root.path}/lon.bin')..writeAsBytesSync(_pattern(2000000));
      final out = '${root.path}/luong.tsubak';
      final seen = <TsubakProgress>[];
      await tsubakWrite(
        app: 'sound-db',
        schemaVersion: 1,
        entries: [TsubakSource(path: 'files/lon.bin', srcPath: big.path)],
        password: pw,
        outPath: out,
        onProgress: seen.add,
      );
      // Tiến độ tới Dart không chờ: đợi vòng sự kiện nhận nốt.
      await Future<void>.delayed(const Duration(milliseconds: 200));
      expect(seen, isNotEmpty);
      for (var i = 1; i < seen.length; i++) {
        expect(seen[i].done >= seen[i - 1].done, isTrue);
      }
      expect((seen.last.done, seen.last.total), (4000000, 4000000));

      final cancel = LinkCancel()..cancel();
      final dest = '${root.path}/huy';
      await expectLater(
        tsubakExtract(path: out, app: 'sound-db', password: pw, destDir: dest, cancel: cancel),
        throwsA(isA<TsubakCancelled>()),
      );
      expect(Directory(dest).existsSync(), isFalse);
      expect(root.listSync().where((e) => e.path.endsWith('.tmp')), isEmpty);

      // Vector tệp: do v0.8.1 ghi (conformance/, chỉ THÊM).
      final meta = jsonDecode(File('../../conformance/tsubak-v1-mau.json').readAsStringSync()) as Map<String, dynamic>;
      final old = await tsubakRead(
        path: '../../conformance/tsubak-v1-mau-enc-nhieu-khoi.tsubak',
        app: meta['app'] as String,
        password: meta['password'] as String,
      );
      expect(old.entries.length, 5);
      expect(old.entries[2].data, _pattern(200000));
      expect(old.entries[4].data.length, 150000);
    });

    test('không mã hoá + lỗi có kiểu', () async {
      final (out, _) = await write();
      final info = await tsubakInspect(out);
      expect((info.encrypted, info.schemaVersion), (false, 3));
      await expectLater(
        tsubakWrite(
          app: 'sound-db',
          schemaVersion: 1,
          entries: [],
          password: 'x' * (tsubakMinPasswordLength - 1),
          outPath: '${root.path}/x.tsubak',
        ),
        throwsA(isA<TsubakPasswordTooShort>()),
      );
      await expectLater(
        tsubakWrite(
          app: 'sound-db',
          schemaVersion: 1,
          entries: [TsubakSource(path: '../thoat', data: csv)],
          outPath: '${root.path}/x.tsubak',
        ),
        throwsA(isA<TsubakUnsafePath>()),
      );
      await expectLater(
        tsubakWrite(
          app: 'sound-db',
          schemaVersion: 1,
          entries: [
            TsubakSource(path: 'a', data: csv),
            TsubakSource(path: 'a', data: csv),
          ],
          outPath: '${root.path}/x.tsubak',
        ),
        throwsA(isA<TsubakDuplicatePath>()),
      );
      await expectLater(
        tsubakWrite(
          app: 'sound-db',
          schemaVersion: 1,
          entries: [TsubakSource(path: 'a')],
          outPath: '${root.path}/x.tsubak',
        ),
        throwsA(isA<TsubakInvalidArgument>()),
      );
      await expectLater(
        tsubakWrite(
          app: 'sound-db',
          schemaVersion: 1,
          entries: [TsubakSource(path: 'a', srcPath: '${root.path}/khong-co')],
          outPath: '${root.path}/x.tsubak',
        ),
        throwsA(isA<TsubakIo>()),
      );
      expect(File('${root.path}/x.tsubak').existsSync(), isFalse);
      final notZip = File('${root.path}/khong-phai.tsubak')..writeAsStringSync('khong phai zip');
      await expectLater(tsubakInspect(notZip.path), throwsA(isA<TsubakNotTsubak>()));
      // Sửa một byte nội dung ⇒ zip hỏng hoặc sai SHA-256, không bao giờ trả dữ liệu dở.
      final bytes = File(out).readAsBytesSync();
      bytes[bytes.length ~/ 3] ^= 1;
      final bad = File('${root.path}/hong.tsubak')..writeAsBytesSync(bytes);
      await expectLater(
        tsubakRead(path: bad.path, app: 'sound-db'),
        throwsA(anyOf(isA<TsubakChecksumMismatch>(), isA<TsubakNotTsubak>(), isA<TsubakCorrupt>())),
      );
    });
  });
}
