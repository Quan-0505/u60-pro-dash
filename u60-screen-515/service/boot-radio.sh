#!/bin/sh
# Recover only the stale shutdown state seen on the paired 5.15.170 system.
# Run at most once, after the vendor boot and SIM initialization, never on hotplug.
set -eu
umask 077
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
T=/tmp/u60-515-first-radio
PORT=/dev/smd7
upt(){ cut -d. -f1 /proc/uptime; }
firmware(){
 [ "$(uname -r)" = 5.15.170-perf ] &&
 [ "$(/sbin/abctl --boot_slot)" = _b ] &&
 grep -q 'root=/dev/mmcblk0p60 ' /proc/cmdline
}
early(){
 [ "$(upt)" -lt 115 ] &&
 [ ! -e /etc/u60-stock-only ] && [ ! -e /etc/u60-keep-radio-state ] &&
 [ ! -e /tmp/fota_install_processing ] && [ ! -e /tmp/.u60-shutdown.lock ] &&
 [ ! -e /tmp/sysupgrade ] && [ -c "$PORT" ]
}
armed(){
 [ "$1" = SHUTTING_DOWN ] && [ "$2" = 'sim ready' ] &&
 [ "$3" = modem_init_complete ] && [ "$4" = NO_SERVICE ] &&
 [ "$5" = false ] && [ "$6" = false ]
}
stale(){
 early && [ -e /tmp/zte_boot_done ] &&
 [ "$(cat /sys/class/remoteproc/remoteproc0/state)" = running ] &&
 [ "$(ubus -t 2 call zwrt_topsw_daemon.sync get_sync_info |jsonfilter -e '@.noSyncModuleName')" = 'sync success' ] || return 1
 sim="$(ubus -t 2 call zwrt_zte_mdm.api get_sim_info)" || return 1
 armed "$(uci -q get zte_nwinfo.sys_info.operate_mode)" \
  "$(printf '%s' "$sim" |jsonfilter -e '@.sim_states')" \
  "$(printf '%s' "$sim" |jsonfilter -e '@.modem_main_state')" \
  "$(ubus -t 2 call zte_nwinfo_api nwinfo_get_netinfo |jsonfilter -e '@.network_type')" \
  "$(ifstatus zte_wan |jsonfilter -e '@.up')" \
  "$(ifstatus zte_wan6 |jsonfilter -e '@.up')"
}
cleanup(){
 if [ -n "${reader:-}" ];then
  kill "$reader" 2>/dev/null || :
  wait "$reader" 2>/dev/null || :
  reader=
 fi
 rm -f "$T/reply"
}
at(){
 case "$1" in 'AT+CFUN?'|'AT+CFUN=1') :;;*)return 2;;esac
 if ls -l /proc/[0-9]*/fd/* 2>/dev/null |grep -q ' /dev/smd7$';then return 1;fi
 cat "$PORT" > "$T/reply" &
 reader=$!
 sleep 0.3
 kill -0 "$reader" 2>/dev/null || return 1
 early && [ "$(uci -q get zte_nwinfo.sys_info.operate_mode)" = SHUTTING_DOWN ] || return 1
 printf '%s\r' "$1" >"$PORT" || return 1
 sleep "$2"
 kill "$reader" 2>/dev/null || :
 wait "$reader" 2>/dev/null || :
 reader=
 tr -d '\r' <"$T/reply" |grep -qx 'OK' || return 1
 if [ "$1" = 'AT+CFUN?' ];then
  [ "$(tr -d '\r' <"$T/reply" |grep '^+CFUN:')" = '+CFUN: 0' ] || return 1
 fi
}
firmware && early || exit 0
mkdir -m 700 "$T" 2>/dev/null || exit 0
trap cleanup EXIT
trap 'exit 2' HUP TERM INT
# Do not reinstate a radio after an operator puts the device offline.
while [ "$(upt)" -lt 85 ];do
 mode="$(uci -q get zte_nwinfo.sys_info.operate_mode || :)"
 case "$mode" in SHUTTING_DOWN|'') :;;*)echo skipped-mode;exit 0;;esac
 if [ "$(upt)" -ge 52 ] && [ -e /tmp/zte_boot_done ];then break;fi
 sleep 2
done
stale || { echo skipped-state;exit 0; }
sleep 3
stale || { echo state-changed;exit 0; }
at 'AT+CFUN?' 2 || { echo query-skipped;exit 0; }
stale || { echo state-changed;exit 0; }
at 'AT+CFUN=1' 5 || { echo unconfirmed;exit 0; }
echo radio-on-ack
