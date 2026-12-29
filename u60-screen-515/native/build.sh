#!/bin/bash
# Build the display library only. Cross tools and dependencies must already exist.
set -euo pipefail
cd "$(dirname "$0")"
test -d "$WORK/freetype-musl"
export STAGING_DIR="$WORK/openwrt/staging_dir"
tc=( "$STAGING_DIR"/toolchain-aarch64_generic_gcc-*_musl )
test "${#tc[@]}" = 1
prefix="${tc[0]}/bin/aarch64-openwrt-linux-musl-"
ft="$WORK/freetype-musl"
target="$STAGING_DIR/target-aarch64_generic_musl/usr/lib"
mkdir -p out
for unit in bridge gfx json qrcodegen; do
    "${prefix}gcc" -std=c11 -O2 -Wall -Wextra -Werror=implicit-function-declaration \
        -Wno-unused-parameter -Wno-unused-function -mno-outline-atomics -fPIC -fno-lto \
        -ffunction-sections -fdata-sections -D_GNU_SOURCE -Iinclude \
        -I"$ft/include/freetype2" -c "$unit.c" -o "out/$unit.o"
done
"${prefix}ar" rcsD out/libvantage.a out/{bridge,gfx,json,qrcodegen}.o
cp "$ft/lib/libfreetype.a" "$target/libz.a" out/
if test -s demo.c; then
    "${prefix}gcc" -std=c11 -D_GNU_SOURCE -O2 -static -Iinclude demo.c \
        -Wl,--gc-sections -Lout -lvantage -lfreetype -lz -lm -o out/render-check
fi
