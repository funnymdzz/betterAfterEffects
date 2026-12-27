#!/usr/bin/env bash
# The decoder component of tools/media/build-ffmpeg-macos.sh for Linux and Android:
#   build-ffmpeg-linux-android.sh linux            -> target/ffmpeg-linux/lib/lib*.so.<major>
#   build-ffmpeg-linux-android.sh android <arch>   -> target/ffmpeg-android-<arch>/lib*.so
# LGPL, shared, decoders only; versions and checks follow the macOS script.
set -euo pipefail
platform="${1:?linux or android}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
version=8.1.3
dav=dav1d-1.5.5
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

export GNUPGHOME="$work/gnupg"
mkdir -m 700 "$GNUPGHOME"
fetch() { curl --proto-redir '=https' --proto '=https' --fail --silent --show-error --location --retry 3 "$1" -o "$2"; }
fetch https://ffmpeg.org/ffmpeg-devel.asc key.asc
fetch "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz" source.tar.xz
fetch "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz.asc" source.tar.xz.asc
gpg --batch --quiet --import key.asc
gpg --batch --status-fd=1 --verify source.tar.xz.asc source.tar.xz > signature
grep -q '^\[GNUPG:\] VALIDSIG FCF986EA15E6E293A5644F10B4322F04D67658D8 ' signature
fetch "https://download.videolan.org/pub/videolan/dav1d/1.5.5/$dav.tar.xz" "$dav.tar.xz"
echo "ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e  $dav.tar.xz" | sha256sum -c -
tar -xf "$dav.tar.xz"
tar -xf source.tar.xz

meson_args=()
ffmpeg_args=()
if [[ "$platform" == android ]]; then
  arch="${2:?aarch64 or x86_64}"
  source "$root/tools/android/env.sh" "$arch"
  out="$root/target/ffmpeg-android-$arch"
  cat > cross.txt <<EOF
[binaries]
c = '$TARGET_CC'
ar = '$TOOLCHAIN/llvm-ar'
strip = '$TOOLCHAIN/llvm-strip'
nasm = 'nasm'
[host_machine]
system = 'android'
cpu_family = '$arch'
cpu = '$arch'
endian = 'little'
EOF
  meson_args=(--cross-file cross.txt)
  ffmpeg_args=(--enable-cross-compile --target-os=android "--arch=$arch" "--cc=$TARGET_CC"
    "--ar=$TOOLCHAIN/llvm-ar" "--nm=$TOOLCHAIN/llvm-nm" "--ranlib=$TOOLCHAIN/llvm-ranlib"
    "--strip=$TOOLCHAIN/llvm-strip" --pkg-config=pkg-config
    "--extra-ldflags=-Wl,-z,max-page-size=16384")
else
  [[ "$platform" == linux ]] || { echo "unknown platform: $platform" >&2; exit 2; }
  out="$root/target/ffmpeg-linux"
fi

meson setup dav-build "$dav" --prefix="$work/dav" --libdir=lib --buildtype=release \
  --default-library=static -Db_staticpic=true -Denable_tools=false \
  -Denable_tests=false -Denable_examples=false -Denable_docs=false "${meson_args[@]}"
meson install -C dav-build
export PKG_CONFIG_LIBDIR="$work/dav/lib/pkgconfig"
unset PKG_CONFIG_PATH

cd "ffmpeg-$version"
./configure --prefix="$work/ffmpeg" "${ffmpeg_args[@]}" \
  --disable-everything --disable-static --enable-shared --enable-pic --disable-programs \
  --disable-doc --disable-debug --disable-autodetect --disable-network \
  --disable-gpl --disable-nonfree --disable-version3 --disable-avfilter \
  --disable-avdevice --disable-swscale --enable-swresample --enable-zlib \
  --enable-libdav1d --pkg-config-flags=--static --enable-decoder=libdav1d \
  --enable-protocol=file \
  --enable-demuxer=mov,matroska,avi,mxf,mpegts,asf,gif,wav,aiff,mp3,aac,flac,ogg \
  --enable-demuxer=mpegps,mpegvideo,flv,dv,ac3,ape,w64,caf,dts,amr,h263 \
  --enable-parsers \
  --enable-decoder=h264,hevc,av1,vp9,vp8,prores,dnxhd,qtrle,png,mjpeg,cfhd,gif,mpeg2video,mpeg4,wmv1,wmv2,wmv3,vc1,rawvideo \
  --enable-decoder=mpeg1video,dvvideo,flv,h263,theora,ffv1,huffyuv,utvideo,hap,magicyuv,prores_raw \
  --enable-decoder=aac,aac_latm,ac3,eac3,alac,flac,vorbis,opus,mp2,mp3,wmav1,wmav2,wmapro,wmalossless \
  --enable-decoder=pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_s32be,pcm_f32le,pcm_f32be,pcm_u8 \
  --enable-decoder=pcm_alaw,pcm_mulaw,pcm_f64le,dca,amrnb,amrwb,ape ||
  { tail -40 ffbuild/config.log; exit 1; }
make -j"$(nproc)"
make install-libs

rm -rf "$out"
if [[ "$platform" == android ]]; then
  mkdir -p "$out"
  cp -L "$work"/ffmpeg/lib/lib{avutil,swresample,avcodec,avformat}.so "$out/"
else
  mkdir -p "$out/lib"
  for name in avutil.so.60 swresample.so.6 avcodec.so.62 avformat.so.62; do
    cp -L "$work/ffmpeg/lib/lib$name" "$out/lib/"
    # The libraries find each other in their own folder.
    patchelf --set-rpath '$ORIGIN' "$out/lib/lib$name"
  done
  readelf -d "$out/lib/libavformat.so.62" | grep -F 'ORIGIN' || exit 1
  python3 - "$out/lib" <<'PY'
import ctypes, sys
for name, abi in [('avutil', 60), ('swresample', 6), ('avcodec', 62), ('avformat', 62)]:
    lib = ctypes.CDLL(f'{sys.argv[1]}/lib{name}.so.{abi}')
    assert getattr(lib, name + '_version')() >> 16 == abi
PY
fi
cp COPYING.LGPLv2.1 "$out/LICENSE.txt"
cp "$work/$dav/COPYING" "$out/LICENSE.dav1d.txt"
ls -l "$out"
