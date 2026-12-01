#!/usr/bin/env bash
# Dựng một app Flutter tối giản phụ thuộc `bindings/dart` (path) cho Linux release và kiểm thư viện Rust được ĐÓNG GÓI
# vào bundle (phiếu TB2: cargokit lọc im lặng tệp sai tên ⇒ `flutter test` vẫn xanh nhưng app hỏng).
#
#   scripts/smoke-flutter-app.sh            # cần flutter, rustup, clang, cmake, ninja, pkg-config, libgtk-3-dev
# Thoát 0 khi `bundle/lib/libtsulink_dart.so` có mặt; khác 0 khi dựng hỏng hoặc thiếu thư viện.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cd "$work"
flutter create --platforms=linux --project-name tsulink_smoke --org com.tsumind.smoke app >/dev/null
cd app
# Thêm phụ thuộc path tới plugin (không sửa mục dependencies bằng tay để khỏi lệch định dạng).
flutter pub add "tsulink:{\"path\":\"$root/bindings/dart\"}" >/dev/null
cat > lib/main.dart <<'EOF'
import 'package:flutter/widgets.dart';
import 'package:tsulink/tsulink.dart';

Future<void> main() async {
  await RustLib.init();
  runApp(Text('tsubak min ${tsubakMinPasswordLength}', textDirection: TextDirection.ltr));
}
EOF
flutter build linux --release
lib="build/linux/x64/release/bundle/lib/libtsulink_dart.so"
if [[ ! -f "$lib" ]]; then
  echo "THIẾU $lib - plugin không được đóng gói (xem phiếu TB2)" >&2
  ls -la build/linux/x64/release/bundle/lib >&2 || true
  exit 1
fi
echo "ĐẠT: $(basename "$lib") $(stat -c %s "$lib") byte trong bundle"
