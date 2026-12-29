#!/bin/sh
# Local one-boot trial for the MU5250 paired B. No firewall, modem or Web operations.
set -eu
umask 077
export PATH=/usr/sbin:/usr/bin:/sbin:/bin TZ=CST-8
T=/tmp/u60-515-transit
H=/data/u60-screen-515
P=/tmp/u60-m2/display
S=/etc/init.d/u60-native-dash
OLD=/data/u60-m7/bin/u60-screen
NEW=$H/bin/u60-screen
oh=7d71ee031f52d1ce3de643b3f181fb6cd3ceb11a07bc6349b3ed7ea7d1708b4d
nh=9861d6091a97c7d2e51f21027ef01f55c415ee46f9f9c396e2e63971a4079bd5
bh=b5af9b68eca8ce84d9d0ef490446f18f44f58619fdd47c1ddcfb24565434cbbb
dh=c922b6bcae88ad8081b5e1874594541ec385dadbced976c0d85a80da483fae7e
valid(){ [ -f "$1" ] && [ ! -L "$1" ] && [ "$(sha256sum "$1" | cut -d' ' -f1)" = "$2" ]; }
healthy() {
 [ -f "$P/ready" ] && [ -s "$P/pid" ] && [ -s "$P/heartbeat" ] &&
 [ "$(pidof u60-screen)" = "$(cat "$P/pid")" ] &&
 [ "$(readlink "/proc/$(cat "$P/pid")/exe")" = "$1" ] &&
 [ -z "$(pidof zte_topsw_devui || :)" ] &&
 grep -q 'display: first frame submitted' "$P/screen.log" &&
 ! grep -Eiq 'panicked|artwork unavailable|application fatal' "$P/screen.log"
}
stop_one(){
 "$S" stop >/dev/null 2>&1 || :
 j=0
 while [ -n "$(pidof u60-screen || :)" ] || [ -e "$P/supervisor" ]; do
   j=$((j+1))
   [ "$j" -lt 20 ] || return 1
   sleep 1
 done
}
switch_init(){
 valid "$1" "$2" || return 1
 [ ! -L "$S.515new" ] && [ ! -e "$S.515new" ] || return 1
 cp "$1" "$S.515new" && chmod 755 "$S.515new" &&
 valid "$S.515new" "$2" && sh -n "$S.515new" && mv -f "$S.515new" "$S" && valid "$S" "$2"
}
rollback(){
 trap - EXIT HUP TERM INT
 set +e
 echo reverting
 rm -f "$H/enabled"
 if valid "$S" "$nh" || valid "$S" "$oh";then
  stop_one
  if valid "$S" "$nh";then switch_init "$H/start/m7-init" "$oh";fi
  if valid "$S" "$oh";then
    "$S" start
    j=0
    while [ "$j" -lt 40 ];do
      if healthy "$OLD";then echo m7-restored;sync;return 0;fi
      j=$((j+1));sleep 1
    done
  fi
 fi
 if [ -z "$(pidof u60-screen zte_topsw_devui || :)" ];then /etc/init.d/zte_topsw_devui start;fi
 echo check-display
}
[ "$(id -u)" = 0 ]
[ "$(uname -r)" = 5.15.170-perf ]
[ "$(/sbin/abctl --boot_slot)" = _b ]
grep -q 'root=/dev/mmcblk0p60 ' /proc/cmdline
[ "$(cat /proc/sys/kernel/hostname)" = ZTE-U60Pro ]
[ "$(stat -c '%u:%a' /data/u60-m7)" = 0:700 ] && [ ! -L /data/u60-m7 ] || exit 77
valid "$OLD" 9fe5b8b31f9bfe11e134f8f79bc5e2ae501f627ce50d2a01cdbcff6cdb744595
valid /data/u60-m7/start/display.sh 2afbcfe40d966f139c70709571cf65e392e118fac091da3cb4c8c70c5fa2992d
if [ "${1:-}" = restore-m7 ];then
 [ -d "$H" ] && [ ! -L "$H" ] && valid "$H/start/m7-init" "$oh" || exit 5
 rollback
 exit
fi
[ "${1:-}" = trial ] || exit 2
[ "$(stat -c '%u:%a' "$T")" = 0:700 ] && [ ! -L "$T" ] || exit 4
cd "$T"
valid "$S" "$oh"
valid m7-init "$oh"
valid u60-native-dash "$nh"
valid screen-candidate "$bh"
valid display.sh "$dh"
[ -S /tmp/u60-m2/screen.sock ]
[ -s /proc/sys/kernel/random/boot_id ] || [ "$(wc -c </proc/sys/kernel/random/boot_id)" -gt 30 ]
healthy "$OLD"
[ ! -e approve ] && [ ! -L approve ] || exit 3
mkdir trial.lock
if [ ! -e "$H" ] && [ ! -L "$H" ];then
 mkdir -m 700 "$H" "$H/start" "$H/bin"
 cp screen-candidate "$NEW"
 cp display.sh "$H/start/display.sh"
 cp m7-init "$H/start/m7-init"
 cp u60-native-dash "$H/start/u60-native-dash"
 cp trial515.sh "$H/start/trial515.sh"
 chmod 700 "$H/start/"* "$NEW"
fi
for dir in "$H" "$H/start" "$H/bin";do [ ! -L "$dir" ] && [ "$(stat -c %u:%a "$dir")" = 0:700 ] || exit 5;done
valid "$NEW" "$bh"
valid "$H/start/display.sh" "$dh"
valid "$H/start/u60-native-dash" "$nh"
valid "$H/start/m7-init" "$oh"
[ ! -e "$H/enabled" ] && [ ! -L "$H/enabled" ] && [ ! -e "$H/failed" ] || exit 9
echo stage-ok
trap rollback EXIT
trap 'exit 33' HUP INT TERM
cat /proc/sys/kernel/random/boot_id >"$H/enabled"
stop_one
switch_init "$H/start/u60-native-dash" "$nh"
"$S" start
j=0
until healthy "$NEW";do
 [ ! -f "$H/failed" ] || exit 10
 [ "$j" -lt 48 ] || exit 11
 j=$((j+1));sleep 1
done
echo first-frame
p=$(cat "$P/heartbeat")
sleep 7
healthy "$NEW"
[ "$p" != "$(cat "$P/heartbeat")" ]
echo ready-for-touch
# A confirmation is bound to this executable. Losing power only boots M7.
n=0
while [ "$n" -lt 300 ];do
 healthy "$NEW"
 [ ! -e "$H/failed" ] && [ ! -e cancel ] || exit 13
 if [ -f approve ] && [ ! -L approve ] && [ "$(cat approve)" = "$bh" ];then
   valid "$NEW" "$bh"
   valid "$S" "$nh"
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
