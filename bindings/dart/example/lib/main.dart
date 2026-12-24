// TsuLink thử thật - app tối giản để chạy mục 10 `LOCAL_SYNC.md` trên hai máy thật (Android ↔ Windows cùng Wi-Fi).
// Bảng kiểm từng bước: docs/THU_THAT.md. Không phải sản phẩm: giao diện thật là màn "Đồng bộ thiết bị" của tsumind_ui.
// ignore: deprecated_member_use
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:tsulink/tsulink.dart';

import 'phien.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final p = Phien();
  await p.khoiDong();
  runApp(UngDung(p));
}

class UngDung extends StatelessWidget {
  const UngDung(this.p, {super.key});
  final Phien p;

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'TsuLink thử thật',
    theme: ThemeData(colorSchemeSeed: Colors.teal, useMaterial3: true),
    home: ManChinh(p),
  );
}

class ManChinh extends StatefulWidget {
  const ManChinh(this.p, {super.key});
  final Phien p;

  @override
  State<ManChinh> createState() => _ManChinhState();
}

class _ManChinhState extends State<ManChinh> with SingleTickerProviderStateMixin {
  static const _theDongBo = 3;
  late final TabController _tab = TabController(length: 6, vsync: this)..addListener(_doiThe);

  // L4: rời màn đồng bộ ⇒ đóng cổng nghe ngay.
  void _doiThe() {
    if (!_tab.indexIsChanging && _tab.index != _theDongBo) widget.p.dongCongDongBo();
  }

  @override
  void dispose() {
    _tab.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.p,
    builder: (context, _) => Scaffold(
      appBar: AppBar(
        title: Text('TsuLink ${tsulinkVersion()} - ${widget.p.bietDanh}'),
        bottom: TabBar(
          controller: _tab,
          isScrollable: true,
          tabs: const [
            Tab(text: 'Máy này'),
            Tab(text: 'Ghép đôi'),
            Tab(text: 'Dữ liệu'),
            Tab(text: 'Đồng bộ'),
            Tab(text: 'Sao lưu'),
            Tab(text: 'Nhật ký'),
          ],
        ),
      ),
      body: Column(
        children: [
          if (widget.p.dangChay || widget.p.tienDo != null) const LinearProgressIndicator(),
          if (widget.p.tienDo != null) Padding(padding: const EdgeInsets.all(4), child: Text(widget.p.tienDo!)),
          if (widget.p.nhatKy.isNotEmpty)
            Material(
              color: widget.p.nhatKy.first.loi
                  ? Theme.of(context).colorScheme.errorContainer
                  : Theme.of(context).colorScheme.surfaceContainerHighest,
              child: ListTile(dense: true, title: Text(widget.p.nhatKy.first.toString())),
            ),
          Expanded(
            child: TabBarView(
              controller: _tab,
              children: [
                TheMayNay(widget.p),
                TheGhepDoi(widget.p),
                TheDuLieu(widget.p),
                TheDongBo(widget.p),
                TheSaoLuu(widget.p),
                TheNhatKy(widget.p),
              ],
            ),
          ),
        ],
      ),
    ),
  );
}

Widget _muc(String tieuDe, List<Widget> con) => Card(
  margin: const EdgeInsets.all(8),
  child: Padding(
    padding: const EdgeInsets.all(12),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(tieuDe, style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 16)),
        const SizedBox(height: 8),
        ...con,
      ],
    ),
  ),
);

Widget _nut(String chu, VoidCallback? f) => Padding(
  padding: const EdgeInsets.only(right: 8, bottom: 8),
  child: FilledButton.tonal(onPressed: f, child: Text(chu)),
);

Widget _hang(List<Widget> c) => Wrap(crossAxisAlignment: WrapCrossAlignment.center, children: c);

// ---------------- Máy này ----------------

class TheMayNay extends StatefulWidget {
  const TheMayNay(this.p, {super.key});
  final Phien p;

  @override
  State<TheMayNay> createState() => _TheMayNayState();
}

class _TheMayNayState extends State<TheMayNay> {
  late final _ten = TextEditingController(text: widget.p.bietDanh);

  @override
  Widget build(BuildContext context) {
    final p = widget.p;
    return ListView(
      children: [
        _muc('Danh tính', [
          SelectableText('Vân tay: ${p.node?.fingerprint ?? '(chưa mở)'}'),
          SelectableText('Địa chỉ mạng nội bộ: ${localIps().join(', ')}'),
          Text('Thư mục dữ liệu: ${p.goc.path}'),
        ]),
        _muc('Cấu hình (đổi xong bấm "Mở lại")', [
          TextField(
            controller: _ten,
            decoration: const InputDecoration(labelText: 'Tên hiển thị'),
          ),
          const SizedBox(height: 8),
          _hang([
            Text('Phiên bản lược đồ: ${p.luocDo}  '),
            IconButton(
              onPressed: p.luocDo > 1 ? () => setState(() => p.luocDo--) : null,
              icon: const Icon(Icons.remove),
            ),
            IconButton(onPressed: () => setState(() => p.luocDo++), icon: const Icon(Icons.add)),
          ]),
          _hang([
            _nut('Mở lại', () {
              p.bietDanh = _ten.text.trim().isEmpty ? p.bietDanh : _ten.text.trim();
              p.moNode();
            }),
            _nut('Xoá toàn bộ dữ liệu thử', () async {
              final ok = await showDialog<bool>(
                context: context,
                builder: (c) => AlertDialog(
                  title: const Text('Xoá toàn bộ dữ liệu thử?'),
                  content: const Text('Mất danh tính, thiết bị đã ghép đôi, bản ghi, tệp và bản sao lưu trên máy này.'),
                  actions: [
                    TextButton(onPressed: () => Navigator.pop(c, false), child: const Text('Thôi')),
                    FilledButton(onPressed: () => Navigator.pop(c, true), child: const Text('Xoá')),
                  ],
                ),
              );
              if (ok == true) await p.xoaHet();
            }),
          ]),
        ]),
      ],
    );
  }
}

// ---------------- Ghép đôi ----------------

class TheGhepDoi extends StatefulWidget {
  const TheGhepDoi(this.p, {super.key});
  final Phien p;

  @override
  State<TheGhepDoi> createState() => _TheGhepDoiState();
}

class _TheGhepDoiState extends State<TheGhepDoi> {
  final _uri = TextEditingController();
  final _diaChi = TextEditingController();
  String? _qr;

  Future<void> _soMa(LinkSas? s) async {
    if (s == null || !mounted) return;
    final khop = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (c) => AlertDialog(
        title: Text('So mã với "${s.peerAlias}"'),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(s.code, style: const TextStyle(fontSize: 40, letterSpacing: 6, fontWeight: FontWeight.bold)),
            const SizedBox(height: 8),
            Text('Vân tay máy kia: ${ngan(s.peerFingerprint)}'),
            const Text('Mã trên hai máy có giống nhau không?'),
          ],
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(c, false), child: const Text('Không khớp')),
          FilledButton(onPressed: () => Navigator.pop(c, true), child: const Text('Khớp')),
        ],
      ),
    );
    await widget.p.ketThucSoMa(s, khop ?? false);
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final p = widget.p;
    final moCong = p.congGhep != null;
    return ListView(
      children: [
        _muc('Máy chủ (máy hiện mã)', [
          Text(
            moCong
                ? 'Cổng ghép đôi đang mở: ${localIps().map((i) => i.contains(':') ? '[$i]:${p.congGhepSo}' : '$i:${p.congGhepSo}').join('  ')}'
                : 'Cổng ghép đôi đang đóng',
          ),
          const SizedBox(height: 8),
          _hang([
            _nut('Mở cổng ghép đôi', moCong ? null : p.moCongGhep),
            _nut('Chờ so mã số', moCong ? () async => _soMa(await p.choSoMa()) : null),
            _nut('Đóng cổng', moCong ? p.dongCongGhep : null),
          ]),
          if (moCong)
            _hang([
              _nut('Tạo mã QR mới (hạn 120 giây)', () async {
                final u = await p.taoQr();
                setState(() => _qr = u);
              }),
            ]),
          if (_qr != null) ...[
            SelectableText(_qr!, style: const TextStyle(fontFamily: 'monospace')),
            _nut('Chép mã', () => Clipboard.setData(ClipboardData(text: _qr!))),
          ],
        ]),
        _muc('Máy khách (máy nhập mã)', [
          TextField(
            controller: _uri,
            decoration: const InputDecoration(labelText: 'Dán mã QR (tsulink:1?...)'),
          ),
          _hang([_nut('Ghép bằng mã QR', p.dangChay ? null : () => p.ghepQr(_uri.text))]),
          TextField(
            controller: _diaChi,
            decoration: const InputDecoration(labelText: 'Địa chỉ cổng ghép đôi của máy kia (ip:cổng)'),
          ),
          _hang([
            _nut('Nối để so mã số', p.dangChay ? null : () async => _soMa(await p.noiSoMa(_diaChi.text))),
            _nut('Huỷ', p.huyThaoTacGhep),
          ]),
        ]),
        _muc('Thiết bị đã ghép đôi', [
          FutureBuilder(
            future: p.thietBi(),
            builder: (context, s) => Column(
              children: [
                for (final d in s.data ?? const <LinkDevice>[])
                  ListTile(
                    title: Text(d.alias),
                    subtitle: Text(
                      '${ngan(d.fingerprint)} · ghép ${_ngay(d.pairedAt)} · đồng bộ ${d.lastSyncAt == 0 ? 'chưa' : _ngay(d.lastSyncAt)}',
                    ),
                    trailing: IconButton(icon: const Icon(Icons.link_off), onPressed: () => p.boGhep(d.fingerprint)),
                  ),
                if ((s.data ?? const []).isEmpty) const Text('(chưa có)'),
              ],
            ),
          ),
        ]),
      ],
    );
  }
}

String _ngay(int giay) => DateTime.fromMillisecondsSinceEpoch(giay * 1000).toLocal().toString().substring(0, 19);

// ---------------- Dữ liệu ----------------

class TheDuLieu extends StatefulWidget {
  const TheDuLieu(this.p, {super.key});
  final Phien p;

  @override
  State<TheDuLieu> createState() => _TheDuLieuState();
}

class _TheDuLieuState extends State<TheDuLieu> {
  final _bang = TextEditingController(text: 'chi');
  final _khoa = TextEditingController(text: '1');
  final _giaTri = TextEditingController(text: '{"so_tien": 50000, "ghi_chu": "cà phê"}');

  @override
  Widget build(BuildContext context) {
    final p = widget.p;
    return ListView(
      children: [
        _muc('Sửa bản ghi', [
          _hang([
            SizedBox(
              width: 120,
              child: TextField(
                controller: _bang,
                decoration: const InputDecoration(labelText: 'Bảng'),
              ),
            ),
            const SizedBox(width: 8),
            SizedBox(
              width: 120,
              child: TextField(
                controller: _khoa,
                decoration: const InputDecoration(labelText: 'Khoá'),
              ),
            ),
          ]),
          TextField(
            controller: _giaTri,
            decoration: const InputDecoration(labelText: 'Giá trị JSON'),
          ),
          const SizedBox(height: 8),
          _hang([
            _nut('Ghi', p.dangChay ? null : () => p.ghiBanGhi(_bang.text, _khoa.text, _giaTri.text)),
            _nut('Xoá', p.dangChay ? null : () => p.xoaBanGhi(_bang.text, _khoa.text)),
            _nut('Dọn bia mộ', p.dangChay ? null : p.donBiaMo),
          ]),
        ]),
        _muc('Tệp (bản ghi bảng "tep", khoá = BLAKE3)', [
          _hang([
            _nut('Tạo tệp 1 MiB', p.dangChay ? null : () => p.taoTepThu(1)),
            _nut('Tạo tệp 50 MiB', p.dangChay ? null : () => p.taoTepThu(50)),
          ]),
        ]),
        _muc('Bản ghi hiện có (mới sửa trên cùng)', [
          FutureBuilder(
            future: p.banGhi(),
            builder: (context, s) => Column(
              children: [
                for (final b in s.data ?? const <BanGhi>[])
                  ListTile(
                    dense: true,
                    title: Text('${b.bang}/${b.bang == bangTep ? ngan(b.khoa) : b.khoa}'),
                    subtitle: Text(b.giaTri ?? '(đã xoá - bia mộ)'),
                    onTap: b.bang == bangTep
                        ? null
                        : () => setState(() {
                            _bang.text = b.bang;
                            _khoa.text = b.khoa;
                            _giaTri.text = b.giaTri ?? '';
                          }),
                  ),
                if ((s.data ?? const []).isEmpty) const Text('(chưa có)'),
              ],
            ),
          ),
        ]),
      ],
    );
  }
}

// ---------------- Đồng bộ ----------------

class TheDongBo extends StatefulWidget {
  const TheDongBo(this.p, {super.key});
  final Phien p;

  @override
  State<TheDongBo> createState() => _TheDongBoState();
}

class _TheDongBoState extends State<TheDongBo> {
  final _diaChi = TextEditingController();
  String? _peer;

  @override
  Widget build(BuildContext context) {
    final p = widget.p;
    final mo = p.congDongBo != null;
    return ListView(
      children: [
        _muc('Bên nghe', [
          Text(
            mo
                ? 'Cổng đồng bộ đang mở: ${localIps().where((i) => !i.contains(':')).map((i) => '$i:${p.congDongBoSo}').join('  ')}'
                : 'Cổng đồng bộ đang đóng (rời thẻ này cũng đóng)',
          ),
          const SizedBox(height: 8),
          _hang([_nut('Mở cổng đồng bộ', mo ? null : p.moCongDongBo), _nut('Đóng cổng', mo ? p.dongCongDongBo : null)]),
        ]),
        _muc('Máy nghe thấy qua khám phá (bấm để đồng bộ)', [
          for (final m in p.mayThay.values)
            ListTile(
              title: Text(m.alias),
              subtitle: Text('${m.addr} · ${ngan(m.fingerprint)}${m.paired ? '' : ' · CHƯA ghép đôi'}'),
              onTap: p.dangChay ? null : () => p.dongBoVoi(m.fingerprint, m.addr),
            ),
          if (p.mayThay.isEmpty) Text(mo ? '(chưa thấy máy nào)' : '(mở cổng đồng bộ để rao và nghe)'),
        ]),
        _muc('Đồng bộ theo địa chỉ (khi mạng chặn multicast)', [
          FutureBuilder(
            future: p.thietBi(),
            builder: (context, s) => DropdownButton<String>(
              value: _peer,
              hint: const Text('Chọn máy đã ghép đôi'),
              items: [
                for (final d in s.data ?? const <LinkDevice>[])
                  DropdownMenuItem(value: d.fingerprint, child: Text('${d.alias} ${ngan(d.fingerprint)}')),
              ],
              onChanged: (v) => setState(() => _peer = v),
            ),
          ),
          TextField(
            controller: _diaChi,
            decoration: const InputDecoration(labelText: 'Địa chỉ cổng đồng bộ của máy kia (ip:cổng)'),
          ),
          const SizedBox(height: 8),
          _hang([
            _nut('Đồng bộ', p.dangChay || _peer == null ? null : () => p.dongBoVoi(_peer!, _diaChi.text)),
            _nut('Huỷ', p.huyDongBoDangChay),
          ]),
        ]),
      ],
    );
  }
}

// ---------------- Sao lưu ----------------

class TheSaoLuu extends StatefulWidget {
  const TheSaoLuu(this.p, {super.key});
  final Phien p;

  @override
  State<TheSaoLuu> createState() => _TheSaoLuuState();
}

class _TheSaoLuuState extends State<TheSaoLuu> {
  final _matKhauXuat = TextEditingController();
  final _matKhauNhap = TextEditingController();

  @override
  Widget build(BuildContext context) {
    final p = widget.p;
    return ListView(
      children: [
        _muc('Xuất .tsubak (mọi bản ghi + tệp)', [
          TextField(
            controller: _matKhauXuat,
            obscureText: true,
            decoration: InputDecoration(
              labelText: 'Mật khẩu (tối thiểu $tsubakMinPasswordLength ký tự; để trống = không mã hoá)',
            ),
          ),
          const SizedBox(height: 8),
          _nut('Xuất', p.dangChay ? null : () => p.xuatTsubak(_matKhauXuat.text)),
          const Text('Bản xuất được đưa vào kho tệp ⇒ đồng bộ hai lần là sang máy kia, không cần chép tay.'),
        ]),
        _muc('Nhập .tsubak có trên máy này', [
          TextField(
            controller: _matKhauNhap,
            obscureText: true,
            decoration: const InputDecoration(labelText: 'Mật khẩu'),
          ),
          FutureBuilder(
            future: p.dsTsubak(),
            builder: (context, s) => Column(
              children: [
                for (final (ten, duongDan) in s.data ?? const <(String, String)>[])
                  ListTile(
                    title: Text(ten),
                    trailing: const Icon(Icons.unarchive),
                    onTap: p.dangChay ? null : () => p.nhapTsubak(duongDan, _matKhauNhap.text),
                  ),
                if ((s.data ?? const []).isEmpty) const Text('(chưa có - xuất hoặc đồng bộ từ máy kia)'),
              ],
            ),
          ),
        ]),
      ],
    );
  }
}

// ---------------- Nhật ký ----------------

class TheNhatKy extends StatelessWidget {
  const TheNhatKy(this.p, {super.key});
  final Phien p;

  @override
  Widget build(BuildContext context) => Column(
    children: [
      _hang([_nut('Chép toàn bộ nhật ký', () => Clipboard.setData(ClipboardData(text: p.nhatKy.reversed.join('\n'))))]),
      Expanded(
        child: ListView.builder(
          itemCount: p.nhatKy.length,
          itemBuilder: (context, i) {
            final d = p.nhatKy[i];
            return Text(
              d.toString(),
              style: TextStyle(
                fontFamily: 'monospace',
                fontSize: 12,
                color: d.loi ? Theme.of(context).colorScheme.error : null,
              ),
            );
          },
        ),
      ),
    ],
  );
}
