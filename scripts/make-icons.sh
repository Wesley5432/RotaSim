#!/bin/sh
# Render RotaSim's icons from assets/icons/app/*.svg: rotasim.icns (macOS), rotasim.ico
# (Windows), the PNG window icons and Android's launcher icons. Needs resvg
# (cargo install resvg) and Python 3 with Pillow. Also the pictures of the
# Windows installer and of the macOS disk image (in the launcher's Inter).
set -eu
root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$root/assets/icons/app"
tmp=$(mktemp -d)
for n in 16 32 64 128 256 512 1024; do resvg -w "$n" rotasim-macos.svg "$tmp/m$n.png"; done
for n in 16 24 32 48 64 128 256; do resvg -w "$n" rotasim.svg "$tmp/w$n.png"; done
cp "$tmp/w256.png" rotasim-256.png
resvg -w 512 rotasim.svg rotasim-512.png
for d in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
  resvg -w "${d#*:}" rotasim.svg "$root/android/res/mipmap-${d%%:*}/ic_launcher.png"
done
resvg -w 328 installer-sidebar.svg "$tmp/sidebar.png"
resvg -w 300 installer-header.svg "$tmp/header.png"
cp ../../fonts/InterVariable.ttf "$tmp/Inter.ttf"
resvg --use-font-file "$tmp/Inter.ttf" -w 540 dmg-background.svg dmg-background.png
resvg --use-font-file "$tmp/Inter.ttf" -w 1080 dmg-background.svg dmg-background@2x.png
python3 - "$tmp" <<'PY'
import sys
from PIL import Image
t = sys.argv[1]
ims = [Image.open(f"{t}/w{n}.png") for n in (256, 128, 64, 48, 32, 24, 16)]
ims[0].save("rotasim.ico", sizes=[i.size for i in ims], append_images=ims[1:])
mac = [Image.open(f"{t}/m{n}.png") for n in (1024, 512, 256, 128, 64, 32, 16)]
mac[0].save("rotasim.icns", append_images=mac[1:])
for n in ("sidebar", "header"):
    Image.open(f"{t}/{n}.png").convert("RGB").quantize(256).save(f"installer-{n}.bmp")
PY
rm -rf "$tmp"
echo "icons written to assets/icons/app and android/res"
