#!/usr/bin/env bash
# target/dist/BAE-<version>-x86_64-linux.{tar.gz,AppImage} from the built program and FFmpeg.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
name="BAE-$version-x86_64-linux"
app="target/$name"
rm -rf "$app"
mkdir -p "$app/lib/bae" "$app/share/licenses/bae" target/dist
install -m755 target/release/bae "$app/lib/bae/bae"
cp -R target/ffmpeg-linux "$app/lib/bae/ffmpeg"
cp LICENSE "$app/share/licenses/bae/"
cp -R assets/licenses "$app/share/licenses/bae/third-party"
cp assets/icons/spectrum/{LICENSE,NOTICE,COPYRIGHT} "$app/share/licenses/bae/third-party/"
cp assets/icons/app/bae.svg "$app/bae.svg"
cat > "$app/bae.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=BAE
Comment=Motion graphics and compositing
Exec=bae %f
Icon=bae
Categories=AudioVideo;Video;Graphics;
EOF
cat > "$app/AppRun" <<'EOF'
#!/bin/sh
# Starts BAE with the FFmpeg libraries of this package.
here="$(dirname "$(readlink -f "$0")")"
export BAE_FFMPEG_DIR="${BAE_FFMPEG_DIR:-$here/lib/bae/ffmpeg}"
exec "$here/lib/bae/bae" "$@"
EOF
chmod 755 "$app/AppRun"
ln -s AppRun "$app/bae"
tar -czf "target/dist/$name.tar.gz" -C target "$name"

tool=target/appimagetool
[[ -x "$tool" ]] || {
  curl -fsSL --retry 3 -o "$tool" \
    https://github.com/AppImage/appimagetool/releases/download/1.9.0/appimagetool-x86_64.AppImage
  chmod +x "$tool"
}
ARCH=x86_64 "$tool" --appimage-extract-and-run "$app" "target/dist/$name.AppImage"
ls -l target/dist
