#!/usr/bin/env bash
# Runs the packaged Linux build on a virtual screen with Mesa's software Vulkan: version
# and GPU queries, then the 60-frame smoke test of the real window and UI.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
out="$root/target/test"
rm -rf "$out"
mkdir -p "$out"
tar -xzf target/dist/*.tar.gz -C "$out"
program="$(echo "$out"/BAE-*/bae)"
export BAE_HOME="$out/home" BAE_LOG=info
cleanup() {
  cp "$out"/home/logs/*.log "$out/" 2>/dev/null || true
  rm -rf "$out"/BAE-* "$out/home"
}
trap cleanup EXIT

"$program" --version
"$program" gpu-info || echo "gpu-info failed"
timeout 300 xvfb-run -a -s "-screen 0 1600x1000x24" "$program" --smoke-test 60
