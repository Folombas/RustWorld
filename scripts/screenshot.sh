#!/bin/bash
# RustWorld X11 screenshot helper (replaces the deprecated --screenshot flag).
# Usage: scripts/screenshot.sh <out.png> <cam x,y,z> <look x,y,z> [time] [fov]
# Requires: X11, xwd, ffmpeg, wmctrl. Run with a clean LD_LIBRARY_PATH.
set -euo pipefail
cd "$(dirname "$0")/.."

OUT=$1; CAM=$2; LOOK=$3; TIME=${4:-13}; FOV=${5:-55}

pkill -x rustworld 2>/dev/null || true
sleep 1
setsid nohup env -u LD_LIBRARY_PATH cargo run -- \
  --time "$TIME" --cam "$CAM" --look "$LOOK" --fov "$FOV" --hide-hud \
  > /tmp/rustworld-shot.log 2>&1 < /dev/null &

# Wait for the window (startup includes texture loading and water warm-up).
for _ in $(seq 1 20); do
  sleep 2
  WID=$(wmctrl -l | grep 'Summer City' | awk '{print $1}' | head -1 || true)
  if [[ -n "${WID:-}" ]]; then break; fi
done

if [[ -z "${WID:-}" ]]; then
  echo "game window not found; see /tmp/rustworld-shot.log" >&2
  pkill -x rustworld 2>/dev/null || true
  exit 1
fi

# Let a few frames render after the window appears.
sleep 4
xwd -id "$WID" -silent -out /tmp/rustworld-shot.xwd
env -u LD_LIBRARY_PATH ffmpeg -loglevel error -i /tmp/rustworld-shot.xwd -y "$OUT"
pkill -x rustworld 2>/dev/null || true
echo "saved $OUT"
