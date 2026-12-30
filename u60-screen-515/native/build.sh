#!/bin/bash
# Build the display library only. Cross tools and dependencies must already exist.
set -euo pipefail
cd "$(dirname "$0")"
sdk="${U60_SDK:-${WORK:-$PWD/../../.u60-sdk}}"
export STAGING_DIR="${STAGING_DIR:-$sdk/openwrt/staging_dir}"
ft="${U60_FREETYPE:-$sdk/freetype-musl}"
test -d "$ft/include/freetype2" && test -f "$ft/lib/libfreetype.a" || {
    echo "Missing FreeType. Set U60_SDK or U60_FREETYPE." >&2
    exit 1
}
shopt -s nullglob
tc=( "$STAGING_DIR"/toolchain-aarch64_generic_gcc-*_musl )
test "${#tc[@]}" = 1 || { echo "Expected one ARM64 musl toolchain under $STAGING_DIR" >&2; exit 1; }
prefix="${tc[0]}/bin/aarch64-openwrt-linux-musl-"
python3 -IB ../schema.py --check
target="$STAGING_DIR/target-aarch64_generic_musl/usr/lib"
mkdir -p out
tmp=$(mktemp -d out/build.XXXXXXXX)
trap 'rm -rf -- "$tmp"' EXIT
for unit in bridge gfx json qrcodegen; do
    "${prefix}gcc" -std=c11 -O2 -Wall -Wextra -Werror=implicit-function-declaration \
        -Wno-unused-parameter -Wno-unused-function -mno-outline-atomics -fPIC -fno-lto \
        -ffunction-sections -fdata-sections -D_GNU_SOURCE -Iinclude \
        -I"$ft/include/freetype2" -c "$unit.c" -o "$tmp/$unit.o"
done
"${prefix}ar" rcsD "$tmp/libvantage.a" "$tmp"/{bridge,gfx,json,qrcodegen}.o
cp "$ft/lib/libfreetype.a" "$target/libz.a" "$tmp/"
if test -s demo.c; then
    clock=()
    if test -f ../../tools/deploy-kit/clock.c; then
        clock=(../../tools/deploy-kit/clock.c -Wl,--wrap=time,--wrap=clock_gettime)
    fi
    "${prefix}gcc" -std=c11 -D_GNU_SOURCE -O2 -static -Iinclude demo.c \
        "${clock[@]}" -Wl,--gc-sections -L"$tmp" -lvantage -lfreetype -lz -lm -o "$tmp/render-check"
fi
# Leave identical link inputs untouched so Cargo can reuse its ARM64 release build.
for file in "$tmp"/*; do
    dest=out/${file##*/}
    cmp -s "$file" "$dest" || mv -f "$file" "$dest"
done
