#!/usr/bin/env bash
# ci-cho.sh - chờ CI của PR một cách bền vững khi GitHub Actions/webhook gặp sự cố (sự kiện PR bị trễ hoặc mất).
#
# Dùng (chạy NỀN một lần, không để agent kiểm lặp):
#   GH_TOKEN=$(gh auth token --user <tài khoản admin org>) ./scripts/ci-cho.sh <số PR> [<số PR>...]
#
# Mỗi vòng (5 phút, tối đa CI_CHO_GIO giờ, mặc định 6):
#   1. githubstatus.com: ghi trạng thái Actions vào nhật ký (chẩn đoán).
#   2. Commit đầu PR chưa có lần chạy CI nào sau CI_CHO_TRE phút (mặc định 10) ⇒ sự kiện `pull_request` bị trễ/mất:
#      gọi `gh workflow run <workflow> --ref <nhánh>` MỘT lần cho SHA đó (workflow phải có `workflow_dispatch`).
#      Đo 03/12/2026: lúc Actions `major_outage`, sự kiện PR không sinh run nhưng dispatch qua API vẫn tạo run ngay
#      (job xếp hàng tới khi có runner).
#   3. Mọi PR có check và không còn check nào đang chạy ⇒ in kết quả, thoát (0 = xanh hết, 1 = có check đỏ).
# KHÔNG đẩy commit rỗng, KHÔNG lách ruleset. Hết giờ ⇒ thoát 8.
set -euo pipefail

[[ $# -ge 1 ]] || { echo "dùng: $0 <số PR>..." >&2; exit 2; }
WORKFLOW="${CI_CHO_WORKFLOW:-ci.yml}"
HAN=$(( $(date +%s) + ${CI_CHO_GIO:-6} * 3600 ))
TRE=$(( ${CI_CHO_TRE:-10} * 60 ))
REPO=$(gh repo view --json nameWithOwner --jq .nameWithOwner)
declare -A DA_GOI=()
declare -A THAY_LUC=()

trang_thai_actions() {
  curl -fsS --max-time 20 https://www.githubstatus.com/api/v2/components.json 2>/dev/null |
    python3 -c 'import json,sys
try: print(next(c["status"] for c in json.load(sys.stdin)["components"] if c["name"]=="Actions"))
except Exception: print("khong_ro")' || echo khong_ro
}

while :; do
  now=$(date +%s)
  (( now < HAN )) || { echo "ci-cho: hết giờ chờ" >&2; exit 8; }
  status=$(trang_thai_actions)
  xong=0
  for pr in "$@"; do
    read -r sha nhanh < <(gh pr view "$pr" --json headRefOid,headRefName --jq '.headRefOid+" "+.headRefName')
    so_run=$(gh api "repos/$REPO/actions/runs?head_sha=$sha&per_page=1" --jq .total_count)
    if [[ "$so_run" == 0 ]]; then
      : "${THAY_LUC[$sha]:=$now}"
      if [[ -z "${DA_GOI[$sha]:-}" ]] && (( now - THAY_LUC[$sha] >= TRE )); then
        echo "ci-cho: PR #$pr ($sha) không có lần chạy sau ${TRE}s (Actions=$status) ⇒ gọi $WORKFLOW --ref $nhanh"
        gh workflow run "$WORKFLOW" --ref "$nhanh" && DA_GOI[$sha]=1
      fi
      continue
    fi
    dang_chay=$(gh api "repos/$REPO/actions/runs?head_sha=$sha" --jq '[.workflow_runs[]|select(.status!="completed")]|length')
    [[ "$dang_chay" == 0 ]] && xong=$((xong + 1))
  done
  echo "ci-cho: $(date +%H:%M) Actions=$status, xong $xong/$#"
  (( xong == $# )) && break
  sleep 300
done

ma=0
for pr in "$@"; do
  echo "== PR #$pr"
  gh pr checks "$pr" || ma=1
done
exit "$ma"
