#!/usr/bin/env bash
# Fetches the pinned upstream source and applies the port: prepare.sh <linux|android>
set -euo pipefail
platform="${1:?linux or android}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
source port/upstream.env

if [[ ! -d upstream/.git ]]; then
  git init -q upstream
  git -C upstream remote add origin "$UPSTREAM_REPO"
fi
git -C upstream fetch -q --depth 1 origin "$UPSTREAM_REV"
git -C upstream checkout -q --force "$UPSTREAM_REV"
git -C upstream clean -fdq -e target

for patch in port/patches/*.patch; do
  echo "apply $patch"
  git -C upstream apply --whitespace=nowarn "$root/$patch"
done
cp -R port/overlay/. upstream/

# A crates.io package at the version and checksum of upstream's Cargo.lock, unpacked to
# build/crates/<name> to be changed there.
fetch_crate() {
  local name="$1" version sum file
  read -r version sum < <(awk -v name="$name" '
    $0 == "name = \"" name "\"" { on = 1 }
    on && $1 == "version" { gsub(/"/, "", $3); version = $3 }
    on && $1 == "checksum" { gsub(/"/, "", $3); print version, $3; exit }
  ' upstream/Cargo.lock)
  file="build/crates/$name.crate"
  mkdir -p build/crates
  rm -rf "build/crates/$name"
  curl -fsSL --retry 3 "https://static.crates.io/crates/$name/$name-$version.crate" -o "$file"
  echo "$sum  $file" | sha256sum -c - >/dev/null
  tar -xzf "$file" -C build/crates
  mv "build/crates/$name-$version" "build/crates/$name"
  echo "patched copy of $name $version"
}

if [[ "$platform" == android ]]; then
  # muda has an empty implementation for Linux without GTK: the same for Android.
  fetch_crate muda
  grep -rl 'target_os = "linux"' build/crates/muda/src |
    xargs sed -i 's/target_os = "linux"/any(target_os = "linux", target_os = "android")/g'
  # QuickJS's bindings: 64-bit Android has Linux's data model.
  fetch_crate rquickjs-sys
  for arch in aarch64 x86_64; do
    cp "build/crates/rquickjs-sys/src/bindings/$arch-unknown-linux-gnu.rs" \
      "build/crates/rquickjs-sys/src/bindings/$arch-linux-android.rs"
  done
  sed -i '/^\[patch\.crates-io\]$/a \
muda = { path = "../build/crates/muda" }\
rquickjs-sys = { path = "../build/crates/rquickjs-sys" }\
rfd = { path = "../port/crates/rfd" }\
arboard = { path = "../port/crates/arboard" }' upstream/Cargo.toml
  # The program as a library the activity loads (src/android.rs has its entry point).
  cat >> upstream/apps/bae/Cargo.toml <<'TOML'

[lib]
name = "bae_android"
path = "src/main.rs"
crate-type = ["cdylib"]
test = false
doctest = false
TOML
fi

# The dependencies this platform was last built with, where they were kept.
if [[ -f "port/locks/$platform.lock" ]]; then
  cp "port/locks/$platform.lock" upstream/Cargo.lock
fi
