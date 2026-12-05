#!/usr/bin/env bash
# Chạy mọi đích fuzz, mỗi đích $1 giây (mặc định 60; trước phát hành: 1800). Cần: rustup nightly + cargo-fuzz.
# Mã thoát khác 0 nếu một đích tìm ra lỗi (tệp tái hiện ở fuzz/artifacts/<đích>/).
set -euo pipefail
cd "$(dirname "$0")"
T=${1:-60}
TARGETS=(tsubak_open tsubak_inner tsubak_payload sync_session discovery_announce pairing_uri pairing_session disk_store capi_boundary rotation_ext)
cargo +nightly fuzz build -O -a
fail=0
mkdir -p logs
for t in "${TARGETS[@]}"; do
  echo "== $t ($T giây)"
  rc=0
  cargo +nightly fuzz run -O -a "$t" -- -max_total_time="$T" -max_len=65536 -timeout=10 -rss_limit_mb=2048 \
    >"logs/$t.log" 2>&1 || rc=$?
  grep -E 'Done [0-9]+ runs|ERROR|SUMMARY|Test unit written' "logs/$t.log" || true
  if [ "$rc" -ne 0 ]; then
    echo "!! $t: thoát $rc - xem fuzz/logs/$t.log, tệp tái hiện ở fuzz/artifacts/$t/"
    fail=1
  fi
done
exit "$fail"
