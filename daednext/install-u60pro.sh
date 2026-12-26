#!/bin/sh
set -eu

# Deploy or uninstall DaedNext (Rust daed v3.3.0) on U60 Pro (MU5250, OpenWrt 25.12 ARM64).
# Aligned with Quan-0505/rust-daed@d9512df3a05390d3d65d0058ce77b714011fab79.
# Safe to run directly on U60 Pro with BusyBox ash.

RUST_DAED_COMMIT="d9512df3a05390d3d65d0058ce77b714011fab79"

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
BUNDLE=""
APK=""
BIN=""
WEB=""
ENABLE_DNSMASQ=0
SKIP_GEODATA=0
UNINSTALL=0
TMP_DIR=""

cleanup() {
  if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
    rm -rf "$TMP_DIR"
  fi
}
trap cleanup EXIT INT TERM

usage() {
  cat <<'EOF'
Usage:
  sh install-u60pro.sh --bundle <daednext-u60pro-*-bundle.tar.gz> [--enable-dnsmasq]
  sh install-u60pro.sh --apk <rust-daed-u60pro-v2.apk> [--enable-dnsmasq]
  sh install-u60pro.sh --bin <daed-arm64> --web <web.tar.gz> [--skip-geodata] [--enable-dnsmasq]
  sh install-u60pro.sh --uninstall

Options:
  --bundle PATH        Install offline bundle produced by scripts/build-u60pro.sh
  --apk PATH           Install from a rust-daed-u60pro.apk package (overlaid with latest LuCI view)
  --bin PATH           Path to static-pie aarch64 daed binary
  --web PATH           Path to DaedNext dist tarball (index.html at archive root)
  --skip-geodata       Skip downloading geoip.dat / geosite.dat when using --bin/--web
  --enable-dnsmasq     Back up /etc/config/dhcp and forward dnsmasq to 127.0.0.1#5353
  --uninstall          Stop/disable daed, restore dnsmasq, remove binaries/LuCI files (keeps daed.db)
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --bundle) BUNDLE="${2:-}"; shift 2 ;;
    --apk) APK="${2:-}"; shift 2 ;;
    --bin) BIN="${2:-}"; shift 2 ;;
    --web) WEB="${2:-}"; shift 2 ;;
    --skip-geodata) SKIP_GEODATA=1; shift ;;
    --enable-dnsmasq) ENABLE_DNSMASQ=1; shift ;;
    --uninstall) UNINSTALL=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage; exit 1 ;;
  esac
done

restore_dnsmasq() {
  if command -v uci >/dev/null 2>&1; then
    if [ "$(uci -q get dhcp.@dnsmasq[0].server || true)" = "127.0.0.1#5353" ]; then
      uci -q delete dhcp.@dnsmasq[0].noresolv || true
      uci -q delete dhcp.@dnsmasq[0].server || true
      uci commit dhcp
      [ -x /etc/init.d/dnsmasq ] && /etc/init.d/dnsmasq restart >/dev/null 2>&1 || true
    fi
  fi
}

refresh_luci() {
  rm -rf /tmp/luci-indexcache* /tmp/luci-modulecache/ 2>/dev/null || true
  if [ -x /etc/init.d/rpcd ]; then
    /etc/init.d/rpcd reload >/dev/null 2>&1 || true
  fi
}

if [ "$UNINSTALL" -eq 1 ]; then
  echo "==> Uninstalling DaedNext from U60 Pro (keeping /etc/daed/daed.db)..."
  if [ -x /etc/init.d/daed ]; then
    /etc/init.d/daed stop 2>/dev/null || true
    /etc/init.d/daed disable 2>/dev/null || true
  fi
  restore_dnsmasq
  rm -f /etc/init.d/daed /usr/bin/daed /usr/libexec/u60-switch-proxy
  rm -f /usr/share/luci/menu.d/luci-app-daed.json /usr/share/rpcd/acl.d/luci-app-daed.json
  rm -rf /www/luci-static/resources/view/daed /usr/share/daed
  refresh_luci
  echo "DONE: DaedNext removed. Database backup preserved at /etc/daed/ (if present)."
  exit 0
fi

TMP_DIR="$(mktemp -d /tmp/daednext-install.XXXXXX)"
OVERLAY_DIR="$SCRIPT_DIR/overlay"

if [ -n "$BUNDLE" ]; then
  [ -f "$BUNDLE" ] || { echo "Bundle not found: $BUNDLE" >&2; exit 1; }
  echo "==> Extracting bundle $BUNDLE..."
  tar -xzf "$BUNDLE" -C "$TMP_DIR"
  BIN="$TMP_DIR/bin/daed-arm64"
  WEB_DIR="$TMP_DIR/web"
  GEO_DIR="$TMP_DIR/geo"
  [ -d "$TMP_DIR/overlay" ] && OVERLAY_DIR="$TMP_DIR/overlay"
elif [ -n "$APK" ]; then
  [ -f "$APK" ] || { echo "APK not found: $APK" >&2; exit 1; }
  echo "==> Extracting APK $APK..."
  if command -v apk >/dev/null 2>&1 && apk extract --help >/dev/null 2>&1; then
    apk extract --allow-untrusted --destination "$TMP_DIR" "$APK"
  else
    tar -xzf "$APK" -C "$TMP_DIR"
  fi
  BIN="$TMP_DIR/usr/bin/daed"
  WEB_DIR="$TMP_DIR/usr/share/daed/web"
  GEO_DIR="$TMP_DIR/usr/share/daed"
elif [ -n "$BIN" ] && [ -n "$WEB" ]; then
  [ -f "$BIN" ] || { echo "Binary not found: $BIN" >&2; exit 1; }
  [ -f "$WEB" ] || { echo "Web tarball not found: $WEB" >&2; exit 1; }
  mkdir -p "$TMP_DIR/web"
  tar -xzf "$WEB" -C "$TMP_DIR/web"
  WEB_DIR="$TMP_DIR/web"
  GEO_DIR=""
else
  echo "Specify --bundle, --apk, or both --bin and --web." >&2
  usage
  exit 1
fi

[ -f "$BIN" ] || { echo "Missing daed binary in payload: $BIN" >&2; exit 1; }
[ -f "$WEB_DIR/index.html" ] || { echo "Missing web/index.html in payload: $WEB_DIR" >&2; exit 1; }

echo "==> Installing daed binary and WebUI..."
if [ -x /etc/init.d/daed ]; then
  /etc/init.d/daed stop 2>/dev/null || true
fi
mkdir -p /etc/daed /tmp/log/daed /usr/bin /usr/share/daed
cp -f "$BIN" /usr/bin/daed.new
chmod 755 /usr/bin/daed.new
mv -f /usr/bin/daed.new /usr/bin/daed

rm -rf /usr/share/daed/web.new
mkdir -p /usr/share/daed/web.new
cp -a "$WEB_DIR/." /usr/share/daed/web.new/
if [ -d /usr/share/daed/web ]; then
  rm -rf /usr/share/daed/web.old
  mv /usr/share/daed/web /usr/share/daed/web.old
fi
mv /usr/share/daed/web.new /usr/share/daed/web
rm -rf /usr/share/daed/web.old

if [ -n "$GEO_DIR" ] && [ -f "$GEO_DIR/geoip.dat" ] && [ -f "$GEO_DIR/geosite.dat" ]; then
  cp -f "$GEO_DIR/geoip.dat" /usr/share/daed/geoip.dat
  cp -f "$GEO_DIR/geosite.dat" /usr/share/daed/geosite.dat
elif [ "$SKIP_GEODATA" -eq 0 ]; then
  for kind in geoip geosite; do
    echo "==> Downloading $kind.dat..."
    if command -v curl >/dev/null 2>&1; then
      curl -fLsS --connect-timeout 15 --max-time 120 \
        "https://cdn.jsdelivr.net/gh/Loyalsoldier/v2ray-rules-dat@release/$kind.dat" \
        -o "/usr/share/daed/$kind.dat" || true
    elif command -v wget >/dev/null 2>&1; then
      wget -qO "/usr/share/daed/$kind.dat" \
        "https://cdn.jsdelivr.net/gh/Loyalsoldier/v2ray-rules-dat@release/$kind.dat" || true
    fi
  done
fi

if [ -d "$OVERLAY_DIR" ]; then
  echo "==> Installing U60 Pro procd service, LuCI Vantage view and helper scripts..."
  cp -a "$OVERLAY_DIR/." /
  chmod 755 /etc/init.d/daed /usr/libexec/u60-switch-proxy
  chmod 644 /usr/share/luci/menu.d/luci-app-daed.json \
    /usr/share/rpcd/acl.d/luci-app-daed.json \
    /www/luci-static/resources/view/daed/index.js \
    /www/luci-static/resources/view/daed/panel.js \
    /www/luci-static/resources/view/daed/console.js
  [ -f /usr/share/daed/web/embed-luci.css ] && chmod 644 /usr/share/daed/web/embed-luci.css || true
  [ -f /usr/share/daed/web/embed-luci.js ] && chmod 644 /usr/share/daed/web/embed-luci.js || true
  chmod 640 /usr/share/daed/u60pro-example.dae
fi

if [ -f /usr/share/daed/web/index.html ]; then
  if grep -q 'embed-luci\.css?v=' /usr/share/daed/web/index.html || grep -q 'embed-luci\.js?v=' /usr/share/daed/web/index.html; then
    sed -i \
      -e 's|\./embed-luci\.css?v=[^"]*|\./embed-luci.css|g' \
      -e 's|\./embed-luci\.js?v=[^"]*|\./embed-luci.js|g' \
      /usr/share/daed/web/index.html
  fi
  if ! grep -q 'embed-luci.css' /usr/share/daed/web/index.html; then
    echo "==> Injecting LuCI inline embed loader into /usr/share/daed/web/index.html..."
    awk '
      !done && (pos = index($0, "</head>")) > 0 {
        snippet = "    <script>(function(){var s=location.search||\"\",h=location.hash||\"\";if(/[?&]embed=1(?:&|$)/.test(s)||/[?&]embed=1(?:&|$)/.test(h)){document.documentElement.classList.add(\"openwrt-luci-embed\",\"u60-luci-embed\");}})();</script>\n    <link rel=\"stylesheet\" href=\"./embed-luci.css\">\n    <script defer src=\"./embed-luci.js\"></script>\n"
        print substr($0, 1, pos - 1) snippet substr($0, pos)
        done=1
        next
      }
      { print }
    ' /usr/share/daed/web/index.html > /usr/share/daed/web/index.html.new
    chmod 644 /usr/share/daed/web/index.html.new
    mv -f /usr/share/daed/web/index.html.new /usr/share/daed/web/index.html
  fi
fi

echo "==> Validating template and starting daed..."
if [ -f /usr/share/daed/u60pro-example.dae ]; then
  /usr/bin/daed validate -c /usr/share/daed/u60pro-example.dae >/dev/null
fi
refresh_luci
/etc/init.d/daed enable
/etc/init.d/daed restart
/usr/bin/daed wait-ready --timeout 30s

if [ "$ENABLE_DNSMASQ" -eq 1 ]; then
  echo "==> Backing up /etc/config/dhcp and forwarding dnsmasq to 127.0.0.1#5353..."
  mkdir -p /data/backup/daed-pre-dnsbind
  [ -f /data/backup/daed-pre-dnsbind/dhcp ] || cp -a /etc/config/dhcp /data/backup/daed-pre-dnsbind/dhcp
  uci set dhcp.@dnsmasq[0].noresolv='1'
  uci -q delete dhcp.@dnsmasq[0].server || true
  uci add_list dhcp.@dnsmasq[0].server='127.0.0.1#5353'
  uci commit dhcp
  /etc/init.d/dnsmasq restart
  echo "NOTE: Make sure DNS 'bind: '\''127.0.0.1:5353'\''' is enabled in DaedNext before relying on DNS forwarding."
fi

LAN_IP="$(uci -q get network.lan.ipaddr 2>/dev/null || echo 192.168.0.1)"
cat <<EOF
DONE: DaedNext is running on U60 Pro.
  - Embedded LuCI entry: http://$LAN_IP  -> Status -> Rust DAED (hard refresh Ctrl+F5 if needed)
  - Standalone console : http://$LAN_IP:2023
  - Example template   : /usr/share/daed/u60pro-example.dae (0640)
  - Proxy switcher     : /usr/libexec/u60-switch-proxy {daed|mihomo|status}
EOF
