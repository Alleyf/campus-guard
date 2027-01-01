#!/usr/bin/env bash
# CampusGuard 桌面端空载资源基准（Linux / macOS）
# 用法：packaging/bench_idle.sh [-s 60] [-w 5] [-b ./target/release/campus_guard]
# 说明：默认启动完整桌面壳；无图形环境（如 CI 容器）可改用 soak.sh 验证 --school-test，或用 xvfb-run 包裹本脚本。
set -euo pipefail

Seconds=60
Warmup=5
Binary="./target/release/campus_guard"
while [ $# -gt 0 ]; do
  case "$1" in
    -s|--seconds) Seconds="$2"; shift 2 ;;
    -w|--warmup) Warmup="$2"; shift 2 ;;
    -b|--binary) Binary="$2"; shift 2 ;;
    -h|--help) sed -n '2,6p' "$0"; exit 0 ;;
    *) echo "未知参数：$1" >&2; exit 2 ;;
  esac
done

if [ ! -x "$Binary" ]; then
  echo "找不到可执行文件：$Binary（请先 cargo build --release）" >&2
  exit 1
fi

"$Binary" >/dev/null 2>&1 &
pid=$!
cleanup() { kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; }
trap cleanup EXIT INT TERM
sleep "$Warmup"
if ! kill -0 "$pid" 2>/dev/null; then
  echo "基准进程在预热期间退出（pid=$pid），桌面壳可能需要图形环境；可尝试 xvfb-run 或检查日志" >&2
  exit 1
fi

os_name="$(uname -s)"
cores="$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 1)"

if [ "$os_name" = "Linux" ] && [ -r "/proc/$pid/stat" ]; then
  read_cpu_ticks() { awk '{print $14 + $15}' "/proc/$pid/stat"; }
  clk_tck="$(getconf CLK_TCK 2>/dev/null || echo 100)"
  cpu0="$(read_cpu_ticks)"
  ws0="$(awk '/VmRSS:/ {print $2 * 1024}' "/proc/$pid/status")"
  sleep "$Seconds"
  if ! kill -0 "$pid" 2>/dev/null; then echo "基准进程在采样期间退出" >&2; exit 1; fi
  cpu1="$(read_cpu_ticks)"
  ws1="$(awk '/VmRSS:/ {print $2 * 1024}' "/proc/$pid/status")"
  threads="$(awk '/Threads:/ {print $2}' "/proc/$pid/status")"
  handles="$(ls "/proc/$pid/fd" 2>/dev/null | wc -l | tr -d ' ')"
  cpu_pct="$(awk -v d="$((cpu1 - cpu0))" -v hz="$clk_tck" -v s="$Seconds" -v c="$cores" 'BEGIN { printf "%.3f", d / hz / (s * c) * 100 }')"
else
  # macOS / BSD：ps 的 time 字段解析为总 CPU 秒
  read_cpu_secs() {
    ps -p "$pid" -o time= | awk -F: '{ if (NF==3) print $1*3600+$2*60+$3; else if (NF==2) print $1*60+$2; else print $1 }'
  }
  cpu0="$(read_cpu_secs)"
  ws0="$(ps -p "$pid" -o rss= | tr -d ' ' | awk '{print $1 * 1024}')"
  sleep "$Seconds"
  if ! kill -0 "$pid" 2>/dev/null; then echo "基准进程在采样期间退出" >&2; exit 1; fi
  cpu1="$(read_cpu_secs)"
  ws1="$(ps -p "$pid" -o rss= | tr -d ' ' | awk '{print $1 * 1024}')"
  threads="$(ps -M -p "$pid" 2>/dev/null | tail -n +2 | wc -l | tr -d ' ')"
  handles="$(lsof -p "$pid" 2>/dev/null | wc -l | tr -d ' ' || echo 0)"
  cpu_pct="$(awk -v a="$cpu0" -v b="$cpu1" -v s="$Seconds" -v c="$cores" 'BEGIN { printf "%.3f", (b - a) / (s * c) * 100 }')"
fi

mb() { awk -v b="$1" 'BEGIN { printf "%.1f", b / 1048576 }'; }
echo "idle_seconds=$Seconds"
echo "cpu_usage_pct=$cpu_pct"
echo "working_set_mb_start=$(mb "$ws0")"
echo "working_set_mb_end=$(mb "$ws1")"
echo "handles=$handles"
echo "threads=$threads"
echo "platform=$os_name cores=$cores"
