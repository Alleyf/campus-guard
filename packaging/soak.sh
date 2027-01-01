#!/usr/bin/env bash
# CampusGuard 稳定性 soak（Linux / macOS，不访问真实校园网）
# 用法：packaging/soak.sh [-H 24] [-i 60] [-d 短时秒数（压过 -H，用于冒烟）] [-b ./target/release/campus_guard]
# 每轮运行 `campus_guard --school-test`（本地回环 mock 门户自检），写 CSV 到 TMPDIR。
set -euo pipefail

Hours=24
IntervalSec=60
DurationSec=""
Binary="./target/release/campus_guard"
while [ $# -gt 0 ]; do
  case "$1" in
    -H|--hours) Hours="$2"; shift 2 ;;
    -i|--interval) IntervalSec="$2"; shift 2 ;;
    -d|--duration-seconds) DurationSec="$2"; shift 2 ;;
    -b|--binary) Binary="$2"; shift 2 ;;
    -h|--help) sed -n '2,6p' "$0"; exit 0 ;;
    *) echo "未知参数：$1" >&2; exit 2 ;;
  esac
done

if [ ! -x "$Binary" ]; then
  echo "找不到可执行文件：$Binary（请先 cargo build --release）" >&2
  exit 1
fi

now_sec() { date +%s; }
log="${TMPDIR:-/tmp}/campusguard-soak-$(date +%Y%m%d-%H%M%S).csv"
echo "timestamp,iteration,exit_code,elapsed_ms,working_set_mb,private_mb" > "$log"

start="$(now_sec)"
if [ -n "$DurationSec" ]; then
  deadline=$((start + DurationSec))
else
  deadline=$((start + Hours * 3600))
fi
iterations=0
failures=0
echo "soak start: hours=$Hours duration=${DurationSec:-0}s interval=${IntervalSec}s binary=$Binary log=$log"

while [ "$(now_sec)" -lt "$deadline" ]; do
  iterations=$((iterations + 1))
  t0="$(now_sec)"
  "$Binary" --school-test >/dev/null 2>&1 &
  child=$!
  waited=0
  timed_out=0
  while kill -0 "$child" 2>/dev/null; do
    if [ "$waited" -ge 30 ]; then
      kill "$child" 2>/dev/null || true
      timed_out=1
      break
    fi
    sleep 1
    waited=$((waited + 1))
  done
  exit_code=0
  if [ "$timed_out" -eq 1 ]; then
    exit_code=124
    wait "$child" 2>/dev/null || true
  else
    wait "$child" || exit_code=$?
  fi
  t1="$(now_sec)"
  elapsed_ms=$(( (t1 - t0) * 1000 ))
  if [ "$exit_code" -ne 0 ]; then failures=$((failures + 1)); fi
  printf '%s,%s,%s,%s,%s,%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$iterations" "$exit_code" "$elapsed_ms" "0" "0" >> "$log"

  remaining=$((deadline - $(now_sec)))
  if [ "$remaining" -le 0 ]; then break; fi
  if [ "$IntervalSec" -gt 0 ]; then
    if [ "$IntervalSec" -lt "$remaining" ]; then sleep "$IntervalSec"; else sleep "$remaining"; fi
  fi
done

echo "soak done: iterations=$iterations failures=$failures log=$log"
if [ "$failures" -gt 0 ]; then exit 1; fi
