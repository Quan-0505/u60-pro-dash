#!/usr/bin/env bash
set -euo pipefail

# Build appdpi (pure-C ARM64 OpenWrt musl binary) + rules + LuCI panel bundle for U60 Pro
# directly from upstream source: https://github.com/appdpi/appdpi
#
# Usage:
#   OPENWRT_DIR=/path/to/openwrt bash appdpi/scripts/build-u60pro.sh [out_dir]
# Optional env overrides:
#   APPDPI_REPO, APPDPI_REV, CC, STRIP, TARGET_INC, TARGET_LIB, WORK_DIR

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/release}"
OUT="$(realpath -m "$OUT")"
WORK="${WORK_DIR:-$OUT/work}"

if [ -n "${APPDPI_SRC_DIR:-}" ]; then
  SRC_DIR="$(realpath "$APPDPI_SRC_DIR")"
  [ -f "$SRC_DIR/Makefile" ] || { echo "ERROR: invalid APPDPI_SRC_DIR: $SRC_DIR" >&2; exit 1; }
  short_rev="${APPDPI_REV:-$(git -C "$SRC_DIR" rev-parse --short=7 HEAD 2>/dev/null || python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["revision"][:7])' "$ROOT/source/upstream.json")}"
  short_rev="${short_rev:0:7}"
  echo "==> Using pre-fetched appdpi source at $SRC_DIR (rev=$short_rev)..."
else
  if [ -d "$WORK/src" ]; then
    echo "ERROR: $WORK/src already exists; remove it or set WORK_DIR to a clean path." >&2
    exit 1
  fi
  SRC_DIR="$WORK/src"
fi

for cmd in git python3 make tar sha256sum; do
  command -v "$cmd" >/dev/null 2>&1 || { echo "Missing required tool: $cmd" >&2; exit 1; }
done

# Auto-detect OpenWrt aarch64_generic musl toolchain
if [ -z "${CC:-}" ]; then
  if [ -n "${OPENWRT_DIR:-}" ] && [ -d "$OPENWRT_DIR/staging_dir" ]; then
    export STAGING_DIR="$OPENWRT_DIR/staging_dir"
    TC_DIR="$(ls -d "$STAGING_DIR"/toolchain-aarch64_generic_gcc-*_musl | head -n 1)"
    TGT_DIR="$(ls -d "$STAGING_DIR"/target-aarch64_generic_musl* | head -n 1)"
    CC="$TC_DIR/bin/aarch64-openwrt-linux-musl-gcc"
    STRIP="$TC_DIR/bin/aarch64-openwrt-linux-musl-strip"
    TARGET_INC="${TARGET_INC:-$TGT_DIR/usr/include}"
    TARGET_LIB="${TARGET_LIB:-$TGT_DIR/usr/lib}"
  elif [ -n "${STAGING_DIR:-}" ] && [ -d "$STAGING_DIR" ]; then
    TC_DIR="$(ls -d "$STAGING_DIR"/toolchain-aarch64_generic_gcc-*_musl | head -n 1)"
    TGT_DIR="$(ls -d "$STAGING_DIR"/target-aarch64_generic_musl* | head -n 1)"
    CC="$TC_DIR/bin/aarch64-openwrt-linux-musl-gcc"
    STRIP="$TC_DIR/bin/aarch64-openwrt-linux-musl-strip"
    TARGET_INC="${TARGET_INC:-$TGT_DIR/usr/include}"
    TARGET_LIB="${TARGET_LIB:-$TGT_DIR/usr/lib}"
  else
    echo "ERROR: Set OPENWRT_DIR (or STAGING_DIR, or CC/TARGET_INC/TARGET_LIB)." >&2
    exit 1
  fi
fi
STRIP="${STRIP:-aarch64-openwrt-linux-musl-strip}"

if [ -z "${APPDPI_SRC_DIR:-}" ]; then
  prep_args=()
  [ -n "${APPDPI_REPO:-}" ] && prep_args+=(--repo "$APPDPI_REPO")
  [ -n "${APPDPI_REV:-}" ] && prep_args+=(--rev "$APPDPI_REV")

  echo "==> Fetching pinned upstream appdpi source..."
  python3 "$ROOT/scripts/prepare-sources.py" "${prep_args[@]}" "$SRC_DIR"
  short_rev="$(git -C "$SRC_DIR" rev-parse --short=7 HEAD)"
fi

echo "==> Cross-compiling pure-C appdpi (arm64 musl, rev=$short_rev)..."
CFLAGS="-O2 -Wall -Wextra -Wformat -Werror=format-security -std=c11 -fstack-protector-strong -fPIE -pie -D_FORTIFY_SOURCE=2 -Wl,-z,relro,-z,now"
[ -n "${TARGET_INC:-}" ] && CFLAGS="$CFLAGS -I$TARGET_INC"
LDLIBS="-lpcap -lz"
[ -n "${TARGET_LIB:-}" ] && LDLIBS="-L$TARGET_LIB -Wl,-rpath-link,$TARGET_LIB -lpcap -lz"

make -C "$SRC_DIR" -j"$(nproc 2>/dev/null || echo 2)" \
  CC="$CC" \
  CFLAGS="$CFLAGS" \
  LDLIBS="$LDLIBS" \
  APPDPI_BUILD="$short_rev" \
  appdpi

mkdir -p "$OUT/stage/bin" "$OUT/stage/rules" "$OUT/stage/luci/res" "$OUT/stage/luci/view" \
         "$OUT/stage/luci/menu.d" "$OUT/stage/luci/acl.d" "$OUT/stage/luci/share" "$OUT/stage/overlay"

cp "$SRC_DIR/appdpi" "$OUT/stage/bin/appdpi"
"$STRIP" "$OUT/stage/bin/appdpi" 2>/dev/null || true
chmod 755 "$OUT/stage/bin/appdpi"

echo "==> Staging rulepacks and LuCI panel..."
cp "$SRC_DIR/rules/appdpi.rulepack" "$OUT/stage/rules/appdpi.rulepack"
[ -f "$SRC_DIR/rules/appdpi.urlpack" ] && cp "$SRC_DIR/rules/appdpi.urlpack" "$OUT/stage/rules/appdpi.urlpack" || true

LUCI_FILES="$SRC_DIR/openwrt/luci-app-appdpi/files/luci"
cp -a "$LUCI_FILES/htdocs/luci-static/resources/appdpi/." "$OUT/stage/luci/res/"
cp -a "$LUCI_FILES/view/appdpi/." "$OUT/stage/luci/view/"
cp "$LUCI_FILES/menu.d/luci-app-appdpi.json" "$OUT/stage/luci/menu.d/"
cp "$LUCI_FILES/acl.d/luci-app-appdpi.json" "$OUT/stage/luci/acl.d/"

if [ -f "$SRC_DIR/openwrt/luci-app-appdpi/files/apps.json" ]; then
  cp "$SRC_DIR/openwrt/luci-app-appdpi/files/apps.json" "$OUT/stage/luci/share/apps.json"
elif [ -f "$SRC_DIR/tools/export_apps.py" ]; then
  python3 "$SRC_DIR/tools/export_apps.py" --rulepack "$SRC_DIR/rules/appdpi.rulepack" --out "$OUT/stage/luci/share/apps.json" || true
fi

PO_FILE="$SRC_DIR/openwrt/luci-i18n-appdpi-zh-cn/po/zh_Hans/appdpi.po"
if [ -f "$PO_FILE" ] && command -v po2lmo >/dev/null 2>&1; then
  mkdir -p "$OUT/stage/luci/lmo"
  po2lmo "$PO_FILE" "$OUT/stage/luci/lmo/appdpi.zh-cn.lmo" || true
fi

echo "==> Overlaying U60 Pro safe read-only defaults & installer..."
cp -a "$ROOT/overlay/." "$OUT/stage/overlay/"
cp "$ROOT/install-u60pro.sh" "$OUT/stage/install-u60pro.sh"
chmod 755 "$OUT/stage/install-u60pro.sh" "$OUT/stage/overlay/etc/init.d/appdpi"

bundle="$OUT/appdpi-u60pro-$short_rev-bundle.tar.gz"
tar -czf "$bundle" -C "$OUT/stage" .
sha256sum "$bundle" > "$bundle.sha256"

echo "DONE: $bundle"
cat "$bundle.sha256"
