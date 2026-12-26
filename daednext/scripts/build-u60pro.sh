#!/usr/bin/env bash
set -euo pipefail

# Build DaedNext v3.3.0 WebUI + Rust daed-arm64 static-pie binary + overlay bundle for U60 Pro.
# Aligned with Quan-0505/rust-daed@d9512df3a05390d3d65d0058ce77b714011fab79.
# Run on a Linux build host (x86_64 or aarch64) with Rust (rustup), Node.js/pnpm, curl,
# tar and aarch64 cross-compilers (gcc-aarch64-linux-gnu g++-aarch64-linux-gnu).

RUST_DAED_COMMIT="d9512df3a05390d3d65d0058ce77b714011fab79"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/release}"
OUT="$(realpath -m "$OUT")"
WORK="${WORK_DIR:-$OUT/work}"

version="$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["version"])' "$ROOT/source/upstream.json")"
ui_rev="$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["ui"]["revision"][:12])' "$ROOT/source/upstream.json")"
core_rev="$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["core"]["revision"][:12])' "$ROOT/source/upstream.json")"

export PATH="$HOME/.cargo/bin:/usr/local/go/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1

for cmd in git python3 node pnpm rustup cargo curl tar aarch64-linux-gnu-gcc aarch64-linux-gnu-g++; do
  command -v "$cmd" >/dev/null 2>&1 || { echo "Missing required tool: $cmd" >&2; exit 1; }
done

mkdir -p "$OUT/stage/bin" "$OUT/stage/geo" "$OUT/stage/web" "$OUT/stage/overlay"
if [ -d "$WORK/ui" ]; then
  echo "ERROR: $WORK/ui already exists; remove it or set WORK_DIR to a clean path." >&2
  exit 1
fi

echo "==> Preparing pinned DaedNext v$version UI & DaeNext core + 8 patches..."
python3 "$ROOT/scripts/prepare-sources.py" "$WORK/ui"

echo "==> Building DaedNext WebUI..."
pnpm --dir "$WORK/ui" install --frozen-lockfile
python3 -c 'import json,pathlib,sys; p=pathlib.Path(sys.argv[1]); d=json.loads(p.read_text(encoding="utf-8")); d["version"]=sys.argv[2]; p.write_text(json.dumps(d,indent=2)+"\n",encoding="utf-8")' \
  "$WORK/ui/apps/web/package.json" "$version"
pnpm --dir "$WORK/ui" build --filter daed
cp -a "$WORK/ui/apps/web/dist/." "$OUT/stage/web/"
cp -f "$ROOT/overlay/usr/share/daed/web/embed-luci.css" "$OUT/stage/web/embed-luci.css"
cp -f "$ROOT/overlay/usr/share/daed/web/embed-luci.js" "$OUT/stage/web/embed-luci.js"
python3 - "$OUT/stage/web/index.html" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
html = p.read_text(encoding="utf-8")
if "embed-luci.css" not in html:
    snippet = (
        '    <script>(function(){var s=location.search||"",h=location.hash||"";'
        'if(/[?&]embed=1(?:&|$)/.test(s)||/[?&]embed=1(?:&|$)/.test(h))'
        '{document.documentElement.classList.add("openwrt-luci-embed","u60-luci-embed");}})();</script>\n'
        '    <link rel="stylesheet" href="./embed-luci.css">\n'
        '    <script defer src="./embed-luci.js"></script>\n'
    )
    if "</head>" not in html:
        raise SystemExit("index.html missing </head>")
    html = html.replace("</head>", snippet + "</head>", 1)
    p.write_text(html, encoding="utf-8")
PY

echo "==> Cross-compiling static-pie daed-arm64..."
cd "$WORK/ui/DaeNext"
toolchain="$(rustup show active-toolchain | awk '{print $1}')"
rustup component add --toolchain "$toolchain" rust-src
rustup target add --toolchain "$toolchain" aarch64-unknown-linux-gnu
cargo fetch --locked

export DAE_DAEMON_VERSION="daed rust-native product version=v$version ui=$ui_rev core=$core_rev+sticky+sipa-rawip+bpf-lpm-retry+direct-tcp-accounting+kdae-sniff+kdae-dns-tc+kdae-param-check+kdae-thp features=native-ebpf,jemalloc,boringssl profile=release,lto-off"
cache="${RUST_RELEASE_CACHE:-$WORK/target-arm64}"

CARGO_TARGET_DIR="$cache" \
RUSTFLAGS='-C target-feature=+crt-static -C target-cpu=generic' \
CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++ \
AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar \
  cargo build --locked --release -p dae-daemon --bin daed --target aarch64-unknown-linux-gnu

cp "$cache/aarch64-unknown-linux-gnu/release/daed" "$OUT/stage/bin/daed-arm64"
chmod 755 "$OUT/stage/bin/daed-arm64"

echo "==> Downloading geoip.dat / geosite.dat..."
for kind in geoip geosite; do
  curl -fLsS --connect-timeout 15 --max-time 120 --retry 2 \
    "https://cdn.jsdelivr.net/gh/Loyalsoldier/v2ray-rules-dat@release/$kind.dat" \
    -o "$OUT/stage/geo/$kind.dat" || \
  curl -fLsS --connect-timeout 15 --max-time 120 --retry 2 \
    "https://github.com/Loyalsoldier/v2ray-rules-dat/releases/latest/download/$kind.dat" \
    -o "$OUT/stage/geo/$kind.dat"
done

echo "==> Bundling U60 Pro overlay & installer..."
cp -a "$ROOT/overlay/." "$OUT/stage/overlay/"
cp "$ROOT/install-u60pro.sh" "$OUT/stage/install-u60pro.sh"
chmod 755 "$OUT/stage/install-u60pro.sh"

bundle="$OUT/daednext-u60pro-v$version-bundle.tar.gz"
tar -czf "$bundle" -C "$OUT/stage" .
sha256sum "$bundle" > "$bundle.sha256"

echo "DONE: $bundle"
cat "$bundle.sha256"
