#!/usr/bin/env bash
# Dựng một app Flutter tối giản phụ thuộc `bindings/dart` (path) bản release và kiểm thư viện Rust được ĐÓNG GÓI
# vào gói (phiếu TB2: cargokit lọc im lặng tệp sai tên ⇒ `flutter test` vẫn xanh nhưng app hỏng).
#
#   scripts/smoke-flutter-app.sh [linux]    # cần flutter, rustup, clang, cmake, ninja, pkg-config, libgtk-3-dev
#   scripts/smoke-flutter-app.sh apk        # cần flutter, rustup, JDK 17, Android SDK + NDK (ANDROID_HOME), unzip
# Nền tảng GĐ1 (LANGUAGE_SELECTION 5.3): Android (apk) + Windows; Linux là GĐ2 nhưng dựng rẻ trên runner Linux.
# Thoát 0 khi `libtsulink_dart.so` có mặt trong gói (apk: mọi ABI đã dựng); khác 0 khi dựng hỏng hoặc thiếu thư viện.
set -euo pipefail
platform="${1:-linux}"
case "$platform" in
  linux|apk) ;;
  *) echo "Nền tảng không hỗ trợ: $platform (linux | apk)" >&2; exit 2 ;;
esac
flutter_platform="$platform"
[[ "$platform" == apk ]] && flutter_platform=android

root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cd "$work"
flutter create --platforms="$flutter_platform" --project-name tsulink_smoke --org com.tsumind.smoke app >/dev/null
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

if [[ "$platform" == linux ]]; then
  flutter build linux --release
  lib="build/linux/x64/release/bundle/lib/libtsulink_dart.so"
  if [[ ! -f "$lib" ]]; then
    echo "THIẾU $lib - plugin không được đóng gói (xem phiếu TB2)" >&2
    ls -la build/linux/x64/release/bundle/lib >&2 || true
    exit 1
  fi
  echo "ĐẠT: $(basename "$lib") $(stat -c %s "$lib") byte trong bundle"
  exit 0
fi

# apk: điện thoại thật (arm64-v8a) là bắt buộc; armeabi-v7a/x86_64 dựng cùng để bắt lỗi đích Rust còn thiếu.
abis=(arm64-v8a armeabi-v7a x86_64)
flutter build apk --release --target-platform android-arm64,android-arm,android-x64
apk="build/app/outputs/flutter-apk/app-release.apk"
[[ -f "$apk" ]] || { echo "THIẾU $apk" >&2; exit 1; }
listing="$(unzip -l "$apk")"
fail=0
for abi in "${abis[@]}"; do
  entry="lib/$abi/libtsulink_dart.so"
  if grep -q " $entry\$" <<<"$listing"; then
    echo "ĐẠT: $entry $(awk -v e="$entry" '$4 == e {print $1}' <<<"$listing") byte trong apk"
  else
    echo "THIẾU $entry - plugin không được đóng gói (xem phiếu TB2)" >&2
    fail=1
  fi
done
if [[ "$fail" -ne 0 ]]; then
  grep ' lib/' <<<"$listing" >&2 || true
  exit 1
fi
