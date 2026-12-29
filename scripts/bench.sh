#!/bin/bash
# RustWorld FPS benchmark: fixed viewpoints, warm-up, median / 1% low / max.
# Usage: scripts/bench.sh [debug|release]
# Note: the shared machine is noisy (±20%); compare medians, not single runs.
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE="${1:-debug}"
if [[ "$PROFILE" == "release" ]]; then
  BUILD=(cargo run --release --)
else
  BUILD=(cargo run --)
fi

# Number of FPS samples to collect per scene (from --bench output).
# More samples = more stable median on noisy shared machines.
SAMPLES=8
# Warm-up time before measuring (seconds).
WARMUP=4
# Total run time per scene (seconds).
RUNTIME=20

run_view() {
  local name=$1; shift
  local samples
  samples=$(env -u LD_LIBRARY_PATH timeout $((RUNTIME + 30)) "${BUILD[@]}" \
    --bench --exit-after "$RUNTIME" "$@" 2>&1 \
    | grep -oP 'fps=\K[0-9.]+' | tail -n "$SAMPLES")
  if [[ -z "$samples" ]]; then
    echo "$name: NO SAMPLES"
    return
  fi
  echo "$samples" | awk -v name="$name" '
    { v[NR] = $1; sum += $1 }
    END {
      n = NR;
      # insertion sort for median / percentiles
      for (i = 2; i <= n; i++) { key = v[i]; j = i - 1;
        while (j >= 1 && v[j] > key) { v[j+1] = v[j]; j-- } v[j+1] = key }
      median = v[int((n+1)/2)];
      low1 = v[1];
      max = v[n];
      printf "%-16s median=%5.1f  1%%low=%5.1f  max=%5.1f  avg=%5.1f  (n=%d)\n",
        name, median, low1, max, sum/n, n;
    }'
}

echo "== RustWorld benchmark ($PROFILE, GTX 1060 target, shared machine) =="
echo "== Scenes: $SAMPLES samples each, ${RUNTIME}s runtime =="

# --- Day scenes ---
run_view center-day      --time 13 --cam 190,260,80  --look 190,0,80
run_view plaza-day       --time 13 --cam 190,30,40   --look 190,0,12
run_view waterfront      --time 13 --cam 175,8,-40   --look 167.56,0.5,-48.86
run_view industry        --time 13 --cam 264,140,190 --look 264,0,327
run_view slums           --time 13 --cam 173,55,290  --look 173,8,200

# --- Night scenes (lamps on) ---
run_view plaza-night     --time 22 --cam 190,30,40   --look 190,0,12
run_view waterfront-night --time 22 --cam 175,8,-40  --look 167.56,0.5,-48.86

# --- Quality comparison (for FPS/quality tradeoff analysis) ---
run_view plaza-lowqual   --time 13 --cam 190,30,40   --look 190,0,12 --low-quality
run_view plaza-noanimals --time 13 --cam 190,30,40   --look 190,0,12 --no-animals --no-cars

echo "== Benchmark complete =="
