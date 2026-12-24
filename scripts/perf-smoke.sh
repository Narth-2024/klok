#!/usr/bin/env bash
# Idle CPU/memory smoke test for a real Klok desktop process.
#
# Usage:
#   scripts/perf-smoke.sh [path-to-klok-binary]
#
# Environment:
#   KLOK_PERF_SECONDS   total measurement duration after warm-up (default: 300)
#   KLOK_PERF_WARMUP    warm-up seconds before samples (default: 15)
#   KLOK_PERF_INTERVAL  sample interval in seconds (default: 5)
#   KLOK_PERF_OUT       output directory (default: <repo>/artifacts/perf)
#   KLOK_PERF_STRICT=1  fail when the documented smoke budgets are exceeded
#   KLOK_PERF_KEEP=1    keep the isolated XDG sandbox directory for inspection
#
# The process runs with isolated XDG_DATA_HOME/XDG_CONFIG_HOME/XDG_CACHE_HOME so
# it never touches the real Klok database, settings, autostart files or units.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BINARY="${1:-${KLOK_BINARY:-$ROOT/target/release/klok-tauri}}"
DURATION="${KLOK_PERF_SECONDS:-300}"
WARMUP="${KLOK_PERF_WARMUP:-15}"
INTERVAL="${KLOK_PERF_INTERVAL:-5}"
OUT_DIR="${KLOK_PERF_OUT:-$ROOT/artifacts/perf}"

if [[ ! -x "$BINARY" ]]; then
  echo "Binary not found or not executable: $BINARY" >&2
  echo "Build it first with: pnpm tauri build --no-bundle (or cargo build --release -p klok-tauri)" >&2
  exit 2
fi

if [[ ! "$DURATION" =~ ^[0-9]+$ || ! "$WARMUP" =~ ^[0-9]+$ || ! "$INTERVAL" =~ ^[0-9]+$ ]]; then
  echo "KLOK_PERF_SECONDS, KLOK_PERF_WARMUP and KLOK_PERF_INTERVAL must be integers." >&2
  exit 2
fi
if (( INTERVAL < 1 )); then
  echo "KLOK_PERF_INTERVAL must be at least 1 second." >&2
  exit 2
fi

CLK_TCK="$(getconf CLK_TCK)"
SANDBOX="$(mktemp -d "${TMPDIR:-/tmp}/klok-perf.XXXXXX")"
mkdir -p "$SANDBOX/data" "$SANDBOX/config" "$SANDBOX/cache" "$OUT_DIR"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
CSV="$OUT_DIR/perf-$STAMP.csv"
LOG="$OUT_DIR/perf-$STAMP.log"
SUMMARY="$OUT_DIR/perf-$STAMP.txt"
PID=""

cleanup() {
  if [[ -n "$PID" ]] && kill -0 "$PID" 2>/dev/null; then
    kill -TERM "$PID" 2>/dev/null || true
    for _ in $(seq 1 20); do
      kill -0 "$PID" 2>/dev/null || break
      sleep 0.1
    done
    kill -KILL "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
  if [[ "${KLOK_PERF_KEEP:-0}" != "1" ]]; then
    rm -rf "$SANDBOX"
  else
    echo "Sandbox kept at $SANDBOX"
  fi
}
trap cleanup EXIT

process_tree() {
  local root="$1" frontier="$1" all="$1" next child
  while [[ -n "$frontier" ]]; do
    next=""
    for pid in $frontier; do
      while IFS= read -r child; do
        [[ -n "$child" ]] || continue
        all="$all $child"
        next="$next $child"
      done < <(awk -v parent="$pid" '{
        line=$0; sub(/^.*\) /, "", line); split(line, f, " ");
        if (f[2] == parent) print $1
      }' /proc/[0-9]*/stat 2>/dev/null)
    done
    frontier="$next"
  done
  echo "$all"
}

read_cpu_ticks() {
  local total=0 stat_line after
  for pid in $(process_tree "$PID"); do
    [[ -r "/proc/$pid/stat" ]] || continue
    stat_line="$(cat "/proc/$pid/stat" 2>/dev/null)" || continue
    after="${stat_line##*) }"
    # After the comm field: 12=utime, 13=stime.
    # shellcheck disable=SC2086
    set -- $after
    total=$(( total + ${12} + ${13} ))
  done
  echo "$total"
}

read_metric() {
  local field="$1" total=0 pid value
  for pid in $(process_tree "$PID"); do
    [[ -r "/proc/$pid/status" ]] || continue
    value="$(awk -v field="$field" '{ sub(/:$/, "", $1); if ($1 == field) { print $2; exit } }' "/proc/$pid/status" 2>/dev/null)"
    total=$(( total + ${value:-0} ))
  done
  echo "$total"
}

read_open_fds() {
  local total=0 pid count
  for pid in $(process_tree "$PID"); do
    count="$(ls "/proc/$pid/fd" 2>/dev/null | wc -l | tr -d ' ')"
    total=$(( total + count ))
  done
  echo "$total"
}

cpu_percent_between() {
  local start_ticks="$1" end_ticks="$2" seconds="$3"
  awk -v start="$start_ticks" -v end="$end_ticks" -v hz="$CLK_TCK" -v sec="$seconds" \
    'BEGIN { if (sec <= 0) { print "0.00"; exit } printf "%.2f", (end - start) / hz / sec * 100 }'
}

echo "Klok performance smoke"
echo "  binary:   $BINARY"
echo "  warmup:   ${WARMUP}s"
echo "  duration: ${DURATION}s"
echo "  interval: ${INTERVAL}s"
echo "  sandbox:  $SANDBOX"
echo "  csv:      $CSV"
echo "  log:      $LOG"

START_EPOCH="$(date +%s)"
XDG_DATA_HOME="$SANDBOX/data" \
XDG_CONFIG_HOME="$SANDBOX/config" \
XDG_CACHE_HOME="$SANDBOX/cache" \
  "$BINARY" >"$LOG" 2>&1 &
PID=$!

echo "Started Klok PID $PID; warming up for ${WARMUP}s..."
for _ in $(seq 1 "$WARMUP"); do
  if ! kill -0 "$PID" 2>/dev/null; then
    echo "Klok exited during warm-up." >&2
    tail -n 30 "$LOG" >&2 || true
    exit 1
  fi
  sleep 1
done

if ! kill -0 "$PID" 2>/dev/null; then
  echo "Klok exited before sampling started." >&2
  tail -n 30 "$LOG" >&2 || true
  exit 1
fi

echo "timestamp_epoch,elapsed_s,cpu_percent,rss_kib,threads,open_fds" >"$CSV"
MEASURE_START="$(date +%s)"
PREV_EPOCH="$MEASURE_START"
PREV_TICKS="$(read_cpu_ticks)"
END_AT=$(( MEASURE_START + DURATION ))
SAMPLES=0

while :; do
  NOW="$(date +%s)"
  if (( NOW >= END_AT )); then
    break
  fi
  SLEEP_FOR="$INTERVAL"
  if (( NOW + SLEEP_FOR > END_AT )); then
    SLEEP_FOR=$(( END_AT - NOW ))
  fi
  if (( SLEEP_FOR <= 0 )); then
    break
  fi
  sleep "$SLEEP_FOR"
  if ! kill -0 "$PID" 2>/dev/null; then
    echo "Klok exited during measurement." >&2
    tail -n 30 "$LOG" >&2 || true
    exit 1
  fi
  NOW="$(date +%s)"
  TICKS="$(read_cpu_ticks)"
  RSS_KIB="$(read_metric VmRSS)"
  THREADS="$(read_metric Threads)"
  FDS="$(read_open_fds)"
  ELAPSED=$(( NOW - MEASURE_START ))
  CPU="$(cpu_percent_between "$PREV_TICKS" "$TICKS" "$(( NOW - PREV_EPOCH ))")"
  echo "$NOW,$ELAPSED,$CPU,$RSS_KIB,$THREADS,$FDS" >>"$CSV"
  SAMPLES=$(( SAMPLES + 1 ))
  PREV_EPOCH="$NOW"
  PREV_TICKS="$TICKS"
done

if (( SAMPLES == 0 )); then
  echo "No samples collected (duration shorter than interval?)." >&2
  exit 1
fi

# Final summary computed from the CSV.
read -r MEAN_CPU MAX_CPU FIRST_RSS LAST_RSS MIN_RSS MAX_RSS MAX_THREADS MAX_FDS < <(
  awk -F, 'NR > 1 {
    n++; cpu += $3; if ($3 > maxcpu) maxcpu = $3;
    if (n == 1) { first = $4; min = $4; max = $4; }
    last = $4; if ($4 < min) min = $4; if ($4 > max) max = $4;
    if ($5 > maxthreads) maxthreads = $5;
    if ($6 > maxfds) maxfds = $6;
  }
  END {
    if (n == 0) n = 1;
    printf "%.2f %.2f %d %d %d %d %d %d\n", cpu / n, maxcpu, first, last, min, max, maxthreads, maxfds
  }' "$CSV"
)
RSS_GROWTH_KIB=$(( LAST_RSS - FIRST_RSS ))
PEAK_GROWTH_KIB=$(( MAX_RSS - FIRST_RSS ))

{
  echo "Klok idle performance smoke summary"
  echo "date_utc=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "host=$(uname -srm)"
  echo "binary=$BINARY"
  echo "samples=$SAMPLES"
  echo "duration_s=$DURATION"
  echo "interval_s=$INTERVAL"
  echo "warmup_s=$WARMUP"
  echo "cpu_mean_percent_one_core=$MEAN_CPU"
  echo "cpu_max_percent_one_core=$MAX_CPU"
  echo "rss_first_mib=$(awk -v k="$FIRST_RSS" 'BEGIN { printf "%.1f", k / 1024 }')"
  echo "rss_last_mib=$(awk -v k="$LAST_RSS" 'BEGIN { printf "%.1f", k / 1024 }')"
  echo "rss_peak_mib=$(awk -v k="$MAX_RSS" 'BEGIN { printf "%.1f", k / 1024 }')"
  echo "rss_first_to_last_mib=$(awk -v k="$RSS_GROWTH_KIB" 'BEGIN { printf "%.1f", k / 1024 }')"
  echo "rss_first_to_peak_mib=$(awk -v k="$PEAK_GROWTH_KIB" 'BEGIN { printf "%.1f", k / 1024 }')"
  echo "threads_max=$MAX_THREADS"
  echo "open_fds_max=$MAX_FDS"
  echo "csv=$CSV"
  echo "log=$LOG"
} | tee "$SUMMARY"

# Documented smoke budgets in docs/PERFORMANCE.md.
if [[ "${KLOK_PERF_STRICT:-0}" == "1" ]]; then
  FAILED=0
  awk -v cpu="$MAX_CPU" 'BEGIN { exit !(cpu > 10.0) }' && {
    echo "Budget exceeded: max CPU ${MAX_CPU}% > 10% of one core" >&2
    FAILED=1
  }
  awk -v growth="$PEAK_GROWTH_KIB" 'BEGIN { exit !(growth > 16384) }' && {
    echo "Budget exceeded: peak RSS growth ${PEAK_GROWTH_KIB} KiB > 16 MiB" >&2
    FAILED=1
  }
  exit "$FAILED"
fi
