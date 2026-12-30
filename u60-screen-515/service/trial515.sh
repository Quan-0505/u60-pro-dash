#!/bin/sh
# Instantiated by deploy-kit. Unrendered templates must never switch a display.
set -eu
umask 077
export PATH=/usr/sbin:/usr/bin:/sbin:/bin TZ=CST-8
H=@SLOT@
PREV=@PREVIOUS@
bh=@BINARY@
dh=@DISPLAY@
nh=@INIT@
ph=@PREV_INIT@
pb=@PREV_BINARY@
pd=@PREV_DISPLAY@
oh=@M7_INIT@
ob=@M7_BINARY@
od=@M7_DISPLAY@
[ "$H" != '@''SLOT@' ] || exit 78

T=/tmp/u60-515-transit
ROOT=/data/u60-screen-515
M7=/data/u60-m7
P=/tmp/u60-m2/display
S=/etc/init.d/u60-native-dash
BOOT=/proc/sys/kernel/random/boot_id
NEW=$H/bin/u60-screen
copies=$H/start
action=${1:-}

private_dir() {
    [ -d "$1" ] && [ ! -L "$1" ] && [ "$(stat -c '%u:%a' "$1")" = 0:700 ]
}
absent() { [ ! -e "$1" ] && [ ! -L "$1" ]; }
valid() {
    [ -f "$1" ] && [ ! -L "$1" ] &&
    [ "$(sha256sum "$1" | cut -d' ' -f1)" = "$2" ]
}
pair() {
    private_dir "$1" && [ ! -L "$1/bin" ] && [ ! -L "$1/start" ] &&
    [ -x "$1/bin/u60-screen" ] && valid "$1/bin/u60-screen" "$2" &&
    valid "$1/start/display.sh" "$3"
}
previous() {
    pair "$PREV" "$pb" "$pd" &&
    { [ "$PREV" = "$M7" ] || {
        absent "$PREV/failed" && [ ! -L "$PREV/enabled" ] && [ "$(cat "$PREV/enabled")" = persist ]
    }; }
}
known_init() {
    valid "$S" "$nh" || valid "$S" "$ph" || valid "$S" "$oh"
}
recover_missing() {
    if ! absent "$2"; then valid "$2" "$3"; return; fi
    tmp="$2.recover.$$"
    absent "$tmp" && cp "$1" "$tmp" && chmod 700 "$tmp" &&
    valid "$tmp" "$3" && absent "$2" && mv "$tmp" "$2"
}
archive_ready() {
    private_dir "$T" && valid "$T/previous-init" "$ph" && valid "$T/m7-init" "$oh" || return 1
    if [ "$PREV" != "$M7" ]; then
        private_dir "$PREV" && absent "$PREV/failed" && [ ! -L "$PREV/enabled" ] &&
        [ "$(cat "$PREV/enabled")" = persist ] &&
        [ -d "$PREV/bin" ] && [ ! -L "$PREV/bin" ] &&
        [ -d "$PREV/start" ] && [ ! -L "$PREV/start" ] &&
        valid "$T/previous-screen" "$pb" && valid "$T/previous-display.sh" "$pd" &&
        recover_missing "$T/previous-screen" "$PREV/bin/u60-screen" "$pb" &&
        recover_missing "$T/previous-display.sh" "$PREV/start/display.sh" "$pd" || return 1
    fi
    previous
}
healthy() {
    [ -f "$P/ready" ] && [ -s "$P/pid" ] && [ -s "$P/heartbeat" ] &&
    [ "$(pidof u60-screen)" = "$(cat "$P/pid")" ] &&
    [ "$(readlink "/proc/$(cat "$P/pid")/exe")" = "$1" ] &&
    [ -z "$(pidof zte_topsw_devui || :)" ] &&
    grep -q 'display: first frame submitted' "$P/screen.log" &&
    ! grep -Eiq 'panicked|artwork unavailable|application fatal' "$P/screen.log"
}
wait_ready() {
    j=0
    until healthy "$1"; do
        [ "$1" != "$NEW" ] || absent "$H/failed" || return 1
        [ "$j" -lt 48 ] || return 1
        j=$((j+1)); sleep 1
    done
}
stop_one() {
    known_init || return 1
    "$S" stop 8>&- >/dev/null 2>&1 || :
    j=0
    while [ -n "$(pidof u60-screen || :)" ] || [ -e "$P/supervisor" ]; do
        j=$((j+1))
        [ "$j" -lt 20 ] || return 1
        sleep 1
    done
}
switch_init() {
    valid "$1" "$2" || return 1
    temp="$S.515new.$$"
    absent "$temp" || return 1
    cp "$1" "$temp" && chmod 755 "$temp" &&
    valid "$temp" "$2" && sh -n "$temp" && known_init &&
    mv -f "$temp" "$S" && valid "$S" "$2"
}
restore() {
    known_init || return 1
    valid "$1" "$2" || return 1
    stop_one && switch_init "$1" "$2" && "$S" start 8>&- &&
    wait_ready "$3/bin/u60-screen"
}
rollback() {
    trap - EXIT HUP TERM INT
    set +e
    echo reverting
    private_dir "$H" && rm -f "$H/enabled"
    if [ "$action" != restore-m7 ] && previous &&
       restore "$copies/previous-init" "$ph" "$PREV"; then
        echo previous-restored
        sync
        return 0
    fi
    if pair "$M7" "$ob" "$od" && restore "$copies/m7-init" "$oh" "$M7"; then
        echo m7-restored
        sync
        return 0
    fi
    if [ -z "$(pidof u60-screen zte_topsw_devui || :)" ]; then
        /etc/init.d/zte_topsw_devui start 8>&-
    fi
    echo check-display >&2
    return 1
}

[ "$(id -u)" = 0 ]
[ "$(uname -r)" = 5.15.170-perf ]
[ "$(/sbin/abctl --boot_slot)" = _b ]
grep -q 'root=/dev/mmcblk0p60 ' /proc/cmdline
[ "$(cat /proc/sys/kernel/hostname)" = ZTE-U60Pro ]
pair "$M7" "$ob" "$od"
if absent "$ROOT"; then
    [ "$PREV" = "$M7" ] && [ "$action" = trial ] || exit 77
    mkdir -m 700 "$ROOT"
fi
private_dir "$ROOT"
if absent "$ROOT/versions"; then mkdir -m 700 "$ROOT/versions"; fi
private_dir "$ROOT/versions"
[ ! -L "$ROOT/trial.lock" ]
exec 8>"$ROOT/trial.lock"
flock -n 8 || exit 75
case "$action" in
    restore-archive)
        valid "$S" "$nh"
        absent "$H" || private_dir "$H" || exit 5
        archive_ready || exit 6
        copies=$T
        rollback
        exit $?
        ;;
    restore-m7|restore-previous)
        valid "$S" "$nh"
        private_dir "$H" && private_dir "$H/start" || exit 5
        valid "$H/start/m7-init" "$oh"
        rollback
        exit $?
        ;;
    trial) ;;
    *) exit 2 ;;
esac
private_dir "$T"
cd "$T"
valid "$S" "$ph"
valid previous-init "$ph"
valid m7-init "$oh"
valid u60-native-dash "$nh"
valid screen-candidate "$bh"
valid display.sh "$dh"
previous
[ -S /tmp/u60-m2/screen.sock ]
grep -Eq '^[0-9a-f-]{36}$' "$BOOT"
boot=$(cat "$BOOT")
healthy "$PREV/bin/u60-screen"
absent approve && absent cancel || exit 3
if ! absent "$H"; then
    # Retry a fully staged, disabled slot without overwriting its evidence.
    absent "$H/enabled" && pair "$H" "$bh" "$dh" &&
    valid "$H/start/previous-init" "$ph" && absent "$H.disabled.$$" || exit 9
    mv "$H" "$H.disabled.$$"
fi
mkdir -m 700 "$H" "$H/start" "$H/bin"
cp screen-candidate "$NEW"
cp display.sh m7-init previous-init u60-native-dash trial515.sh "$H/start/"
chmod 700 "$H/start/"* "$NEW"
pair "$H" "$bh" "$dh"
valid "$H/start/u60-native-dash" "$nh"
valid "$H/start/m7-init" "$oh"
valid "$H/start/previous-init" "$ph"
echo stage-ok
trap rollback EXIT
trap 'exit 33' HUP INT TERM
printf '%s\n' "$boot" >"$H/enabled"
sync
stop_one
switch_init "$H/start/u60-native-dash" "$nh"
"$S" start 8>&-
wait_ready "$NEW" || exit 11
echo first-frame
pulse=$(cat "$P/heartbeat")
sleep 7
healthy "$NEW"
[ "$pulse" != "$(cat "$P/heartbeat")" ]
echo ready-for-touch
n=0
while [ "$n" -lt 300 ]; do
    healthy "$NEW"
    absent "$H/failed" && absent cancel || exit 13
    [ "$(cat "$BOOT")" = "$boot" ]
    if [ -f approve ] && [ ! -L approve ] && [ "$(cat approve)" = "$bh" ]; then
        pulse=$(cat "$P/heartbeat")
        sleep 4
        healthy "$NEW" && [ "$pulse" != "$(cat "$P/heartbeat")" ] || exit 14
        absent "$H/failed" && absent cancel && [ "$(cat "$BOOT")" = "$boot" ] || exit 13
        [ -f approve ] && [ ! -L approve ] && [ "$(cat approve)" = "$bh" ] || exit 13
        pair "$H" "$bh" "$dh"
        valid "$S" "$nh"
        valid "$H/start/previous-init" "$ph"
        valid "$H/start/m7-init" "$oh"
        previous
        absent "$H/enabled.new"
        echo persist >"$H/enabled.new"
        mv -f "$H/enabled.new" "$H/enabled"
        sync
        trap - EXIT HUP INT TERM
        echo committed
        exit 0
    fi
    n=$((n+1))
    sleep 2
done
echo trial-timeout
exit 20
