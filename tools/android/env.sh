# Environment for the Android build: source tools/android/env.sh [aarch64|x86_64]
#
# Requires ANDROID_NDK_HOME (set by the GitHub runner's Android SDK image). The release
# profile settings keep linking within a 16 GB runner; upstream's default fat LTO needs
# more memory on Android.
ARCH="${1:-${ARCH:-aarch64}}"
case "$ARCH" in
  aarch64|x86_64) ;;
  *) echo "unsupported Android architecture: $ARCH" >&2; exit 2 ;;
esac
export ARCH

ndk="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
if [[ -z "$ndk" ]]; then
  echo "ANDROID_NDK_HOME is not set" >&2
  exit 1
fi
export ANDROID_NDK_HOME="$ndk"
export ANDROID_API="${ANDROID_API:-30}"
export TOOLCHAIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export RUST_TARGET="$ARCH-linux-android"
export TARGET_CC="$TOOLCHAIN/$RUST_TARGET$ANDROID_API-clang"

lower="${RUST_TARGET//-/_}"
upper="${lower^^}"
export "CC_$lower=$TARGET_CC" "CXX_$lower=$TARGET_CC++" "AR_$lower=$TOOLCHAIN/llvm-ar"
export "CARGO_TARGET_${upper}_LINKER=$TARGET_CC"
# Android 15 devices may use 16 KB pages.
export "CARGO_TARGET_${upper}_RUSTFLAGS=-Clink-arg=-Wl,-z,max-page-size=16384"

# rquickjs-sys runs bindgen from the host, so tell clang the Android target and sysroot.
ndk_sysroot="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/sysroot"
export BINDGEN_EXTRA_CLANG_ARGS="--target=${RUST_TARGET}${ANDROID_API} --sysroot=$ndk_sysroot"

# rquickjs-sys generates its bindings with the host's libclang.
if [[ -z "${LIBCLANG_PATH:-}" ]]; then
  for dir in /usr/lib/llvm-*/lib; do
    if compgen -G "$dir/libclang*.so" >/dev/null; then
      export LIBCLANG_PATH="$dir"
      break
    fi
  done
fi

export CARGO_INCREMENTAL=0
export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-thin}"
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS="${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-16}"
export CARGO_PROFILE_RELEASE_DEBUG="${CARGO_PROFILE_RELEASE_DEBUG:-false}"
export CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO="${CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO:-off}"
