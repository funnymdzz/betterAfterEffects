# Sourced by the build scripts: upstream's release profile with settings a hosted runner
# (16 GB) can link.
export CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never
export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-thin}"
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_DEBUG=false
export CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO=off
source "$(dirname "${BASH_SOURCE[0]}")/../upstream.env"
export BAE_BUILD_SHA="$UPSTREAM_REV"

# android_env <aarch64|x86_64>: the NDK's compiler for cargo, cc and FFmpeg.
ANDROID_API=30
android_env() {
  local arch="$1"
  local ndk="${ANDROID_NDK_HOME:?the Android NDK}"
  export TOOLCHAIN="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
  export RUST_TARGET="$arch-linux-android"
  export TARGET_CC="$TOOLCHAIN/$RUST_TARGET$ANDROID_API-clang"
  local lower="${RUST_TARGET//-/_}"
  local upper="${lower^^}"
  export "CC_$lower=$TARGET_CC" "CXX_$lower=$TARGET_CC++" "AR_$lower=$TOOLCHAIN/llvm-ar"
  export "CARGO_TARGET_${upper}_LINKER=$TARGET_CC"
  # Android 15 devices may have 16 KB pages.
  export "CARGO_TARGET_${upper}_RUSTFLAGS=-Clink-arg=-Wl,-z,max-page-size=16384"
}
