#!/usr/bin/env bash
# build/dist/BAE-<version>-android-<abi>.apk, with the SDK's own tools (no Gradle).
# Signed with ANDROID_KEYSTORE (path) / ANDROID_KEYSTORE_PASSWORD, or a debug key kept in
# build/keystore, which the workflow caches so that later builds install over earlier ones.
set -euo pipefail
arch="${1:?aarch64 or x86_64}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
case "$arch" in aarch64) abi=arm64-v8a ;; x86_64) abi=x86_64 ;; *) exit 2 ;; esac
version="$(sed -n 's/^version = "\(.*\)"/\1/p' upstream/Cargo.toml | head -1)"
sdk="${ANDROID_HOME:?the Android SDK}"
tools="$sdk/build-tools/35.0.0"
platform="$sdk/platforms/android-35/android.jar"
work="build/apk-$abi"
rm -rf "$work"
mkdir -p "$work"/{res,gen,classes,dex,root/lib/$abi} build/dist

"$tools/aapt2" compile --dir port/android/res -o "$work/res.zip"
"$tools/aapt2" link -I "$platform" --manifest port/android/AndroidManifest.xml \
  --min-sdk-version 30 --target-sdk-version 34 \
  --version-code "${VERSION_CODE:-1}" --version-name "$version" \
  --java "$work/gen" -o "$work/base.apk" "$work/res.zip"

find port/android/java "$work/gen" -name '*.java' > "$work/sources.txt"
javac -nowarn --release 11 -encoding UTF-8 -classpath "$platform" -d "$work/classes" "@$work/sources.txt"
find "$work/classes" -name '*.class' > "$work/classes.txt"
"$tools/d8" --release --min-api 30 --lib "$platform" --output "$work/dex" "@$work/classes.txt"

cp "upstream/target/$arch-linux-android/release/libbae_android.so" "$work/root/lib/$abi/"
cp "build/ffmpeg/android-$arch"/*.so "$work/root/lib/$abi/"
cp "$work/dex/classes.dex" "$work/root/"
mkdir -p "$work/root/assets/licenses"
cp upstream/LICENSE "$work/root/assets/licenses/BAE.txt"
cp "build/ffmpeg/android-$arch/LICENSE.txt" "$work/root/assets/licenses/FFmpeg.txt"
cp "build/ffmpeg/android-$arch/LICENSE.dav1d.txt" "$work/root/assets/licenses/dav1d.txt"
cp upstream/assets/licenses/ufbx.txt "$work/root/assets/licenses/"
(cd "$work/root" && zip -qr ../base.apk .)
"$tools/zipalign" -f -p 4 "$work/base.apk" "$work/aligned.apk"

if [[ -z "${ANDROID_KEYSTORE:-}" ]]; then
  ANDROID_KEYSTORE=build/keystore/debug.p12
  ANDROID_KEYSTORE_PASSWORD=android
  if [[ ! -f "$ANDROID_KEYSTORE" ]]; then
    mkdir -p build/keystore
    keytool -genkeypair -keystore "$ANDROID_KEYSTORE" -storetype PKCS12 -storepass android \
      -alias bae -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=BAE port debug"
  fi
fi
export ANDROID_KEYSTORE_PASSWORD
out="build/dist/BAE-$version-android-$abi.apk"
"$tools/apksigner" sign --ks "$ANDROID_KEYSTORE" --ks-pass env:ANDROID_KEYSTORE_PASSWORD \
  --out "$out" "$work/aligned.apk"
"$tools/apksigner" verify --print-certs "$out"
rm -f "$out.idsig"
ls -l "$out"
