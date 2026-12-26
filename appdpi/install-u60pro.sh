#!/bin/sh
set -eu

BUNDLE=""
UNINSTALL=0
SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"

usage() {
  cat <<'EOF'
Usage:
  sh install-u60pro.sh --bundle <appdpi-u60pro-*.tar.gz>
  sh install-u60pro.sh --uninstall

Options:
  --bundle PATH   Install from a bundle built by scripts/build-u60pro.sh
  --uninstall     Stop/disable appdpi and remove binaries/LuCI files (keeps /etc/appdpi/state)
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --bundle) BUNDLE="${2:-}"; shift 2 ;;
    --uninstall) UNINSTALL=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown argument: $1" >&2; usage; exit 1 ;;
  esac
done

refresh_luci() {
  rm -rf /tmp/luci-indexcache* /tmp/luci-modulecache/ 2>/dev/null || true
  [ -x /etc/init.d/rpcd ] && /etc/init.d/rpcd restart >/dev/null 2>&1 || true
}

if [ "$UNINSTALL" -eq 1 ]; then
  echo "==> Stopping and removing appdpi (preserving /etc/appdpi/state)..."
  if [ -x /etc/init.d/appdpi ]; then
    /etc/init.d/appdpi stop 2>/dev/null || true
    /etc/init.d/appdpi disable 2>/dev/null || true
  fi
  rm -f /usr/bin/appdpi /etc/init.d/appdpi         /usr/share/luci/menu.d/luci-app-appdpi.json         /usr/share/rpcd/acl.d/luci-app-appdpi.json         /usr/lib/lua/luci/i18n/appdpi.zh-cn.lmo
  rm -rf /www/luci-static/resources/appdpi /www/luci-static/resources/view/appdpi /usr/share/appdpi
  refresh_luci
  echo "DONE: appdpi removed (history kept in /etc/appdpi/state)."
  exit 0
fi

TMP_DIR=""
cleanup() { [ -n "$TMP_DIR" ] && rm -rf "$TMP_DIR"; }
trap cleanup EXIT

if [ -n "$BUNDLE" ]; then
  [ -f "$BUNDLE" ] || { echo "Bundle not found: $BUNDLE" >&2; exit 1; }
  TMP_DIR="$(mktemp -d /tmp/appdpi-install.XXXXXX)"
  tar -xzf "$BUNDLE" -C "$TMP_DIR"
  PAYLOAD="$TMP_DIR"
elif [ -f "$SCRIPT_DIR/bin/appdpi" ] && [ -d "$SCRIPT_DIR/luci" ]; then
  PAYLOAD="$SCRIPT_DIR"
else
  echo "Specify --bundle <path> or run from an extracted bundle directory." >&2
  usage
  exit 1
fi

echo "==> Installing appdpi binary..."
if [ -x /etc/init.d/appdpi ]; then
  /etc/init.d/appdpi stop 2>/dev/null || true
fi
mkdir -p /usr/bin /etc/appdpi/state /var/run/appdpi          /www/luci-static/resources/appdpi /www/luci-static/resources/view/appdpi          /usr/share/luci/menu.d /usr/share/rpcd/acl.d /usr/share/appdpi

cp -f "$PAYLOAD/bin/appdpi" /usr/bin/appdpi.new
chmod 755 /usr/bin/appdpi.new
mv -f /usr/bin/appdpi.new /usr/bin/appdpi

echo "==> Installing rulepacks and LuCI panel..."
cp -f "$PAYLOAD/rules/appdpi.rulepack" /etc/appdpi/appdpi.rulepack
[ -f "$PAYLOAD/rules/appdpi.urlpack" ] && cp -f "$PAYLOAD/rules/appdpi.urlpack" /etc/appdpi/appdpi.urlpack || true
chmod 644 /etc/appdpi/appdpi.rulepack
[ -f /etc/appdpi/appdpi.urlpack ] && chmod 644 /etc/appdpi/appdpi.urlpack || true

cp -a "$PAYLOAD/luci/res/." /www/luci-static/resources/appdpi/
cp -a "$PAYLOAD/luci/view/." /www/luci-static/resources/view/appdpi/
cp -f "$PAYLOAD/luci/menu.d/luci-app-appdpi.json" /usr/share/luci/menu.d/
cp -f "$PAYLOAD/luci/acl.d/luci-app-appdpi.json" /usr/share/rpcd/acl.d/
[ -f "$PAYLOAD/luci/share/apps.json" ] && cp -f "$PAYLOAD/luci/share/apps.json" /usr/share/appdpi/apps.json || true
if [ -f "$PAYLOAD/luci/lmo/appdpi.zh-cn.lmo" ]; then
  mkdir -p /usr/lib/lua/luci/i18n
  cp -f "$PAYLOAD/luci/lmo/appdpi.zh-cn.lmo" /usr/lib/lua/luci/i18n/
fi

echo "==> Installing U60 Pro read-only procd service..."
cp -f "$PAYLOAD/overlay/etc/init.d/appdpi" /etc/init.d/appdpi
chmod 755 /etc/init.d/appdpi
if [ ! -f /etc/config/appdpi ]; then
  cp -f "$PAYLOAD/overlay/etc/config/appdpi" /etc/config/appdpi
  chmod 644 /etc/config/appdpi
else
  echo "INFO: Existing /etc/config/appdpi preserved."
fi

refresh_luci
/etc/init.d/appdpi enable
/etc/init.d/appdpi restart

LAN_IP="$(uci -q get network.lan.ipaddr 2>/dev/null || echo 192.168.0.1)"
cat <<EOF
DONE: appdpi is running on U60 Pro (read-only capture mode).
  - LuCI entry : http://$LAN_IP  -> Status -> Application ID (状态 -> 应用识别)
  - Config     : /etc/config/appdpi (preserved on upgrade)
  - History    : /etc/appdpi/state
  - Uninstall  : sh install-u60pro.sh --uninstall
EOF
