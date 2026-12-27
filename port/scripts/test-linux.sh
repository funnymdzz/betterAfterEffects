#!/usr/bin/env bash
# Runs the packaged program on a virtual screen with Mesa's software Vulkan: the smoke test,
# FFmpeg's libraries, and a picture of the window.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
out="$root/build/test"
rm -rf "$out"
mkdir -p "$out"
tar -xzf build/dist/*.tar.gz -C "$out"
program="$(echo "$out"/BAE-*/bae)"
export BAE_HOME="$out/home" BAE_LOG=info
trap 'cp "$out"/home/logs/*.log "$out/" 2>/dev/null; rm -rf "$out"/BAE-* "$out/home"' EXIT

"$program" --version
"$program" gpu-info || echo "gpu-info failed"
timeout 300 xvfb-run -a -s "-screen 0 1600x1000x24" "$program" --smoke-test 60

export DISPLAY=:77
Xvfb :77 -screen 0 1600x1000x24 &
sleep 2
openbox &
"$program" > "$out/window.txt" 2>&1 &
pid=$!
sleep 45
kill -0 "$pid" || { echo "BAE ended by itself"; tail -50 "$out/window.txt"; exit 1; }
import -window root "$out/home.png"
# File > (the first menu), over Home.
window="$(xdotool search --name BAE | tail -1)"
xdotool windowsize "$window" 1600 960 || true
sleep 3
eval "$(xdotool getwindowgeometry --shell "$window")"
xdotool mousemove $((X + 20)) $((Y + 10)) click 1
sleep 5
import -window root "$out/menu.png"
kill "$pid"
