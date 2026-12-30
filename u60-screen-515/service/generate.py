"""Build a B-only, reversible screen override from the exact local M7 service pair."""
from pathlib import Path
from hashlib import sha256
import re
import sys

OLD_BIN = "9fe5b8b31f9bfe11e134f8f79bc5e2ae501f627ce50d2a01cdbcff6cdb744595"
OLD_INIT = "7d71ee031f52d1ce3de643b3f181fb6cd3ceb11a07bc6349b3ed7ea7d1708b4d"
OLD_DISPLAY = "2afbcfe40d966f139c70709571cf65e392e118fac091da3cb4c8c70c5fa2992d"
def digest(s):
    return sha256(s).hexdigest()

HOME = '/data/u60-screen-515'
M7 = '/data/u60-m7'


def render(init, display, binary, *, home=HOME, previous=None):
    if digest(init)!=OLD_INIT or digest(display)!=OLD_DISPLAY:
        raise ValueError("Expect original 20261225 M7 startup files")
    if binary[:6]!=b'\x7fELF\x02\x01' or binary[18:20]!=b'\xb7\x00':
        raise ValueError('Expect a 64-bit ARM screen executable')
    if home not in (HOME, HOME + '/versions/' + digest(binary)):
        raise ValueError('Unrecognized screen slot')
    old=M7
    sh=display.decode()
    # procd retries the same command on crash, so check the marker in the
    # display script as well. Only a full SHA match may start either binary.
    sh=sh.replace('B='+old+'/bin/u60-screen','''D515=@HOME@
B=$D515/bin/u60-screen
if [ ! -f "$D515/enabled" ] || [ -f "$D515/failed" ] ||
    [ "$(uname -r)" != 5.15.170-perf ] || [ "$(/sbin/abctl --boot_slot)" != _b ] ||
    [ -L "$B" ] || [ "$(sha256sum "$B" | cut -d' ' -f1)" != @NEW_SYMBOL@ ]; then
    [ ! -L /data/u60-m7 ] && [ ! -L /data/u60-m7/start/display.sh ] &&
    [ ! -L /data/u60-m7/bin/u60-screen ] &&
    [ "$(sha256sum /data/u60-m7/start/display.sh |cut -d' ' -f1)" = @OLD_DISPLAY@ ] &&
    [ "$(sha256sum /data/u60-m7/bin/u60-screen |cut -d' ' -f1)" = @OLD_BIN@ ] || exit 42
    exec /bin/sh /data/u60-m7/start/display.sh
fi'''.replace('@HOME@',home).replace('@NEW_SYMBOL@',digest(binary)).replace('@OLD_DISPLAY@',OLD_DISPLAY).replace('@OLD_BIN@',OLD_BIN))
    sh=sh.replace("finish() {\n    trap - EXIT", """finish() {
    screen_rc=$?
    if [ "$screen_rc" -ne 0 ];then
        if grep -qx persist "$D515/enabled" 2>/dev/null;then
            now_s=$(cut -d. -f1 /proc/uptime 2>/dev/null || echo 0)
            prev_n=0; prev_t=0
            if [ -f "$P/515-strikes" ];then
                read -r prev_n prev_t < "$P/515-strikes" 2>/dev/null || :
            fi
            if [ $((now_s - ${prev_t:-0})) -gt 180 ] || [ $((now_s - ${prev_t:-0})) -lt 0 ];then
                prev_n=0
            fi
            prev_n=$((${prev_n:-0} + 1))
            printf '%s %s\\n' "$prev_n" "$now_s" > "$P/515-strikes" 2>/dev/null || :
            if [ "$prev_n" -ge 3 ];then
                printf '%s\\n' "$screen_rc" > "$D515/failed" || :
            fi
        else
            printf '%s\\n' "$screen_rc" > "$D515/failed" || :
        fi
    fi
    trap - EXIT""")
    sh=sh.replace('    if pidof zte_topsw_devui >/dev/null;then "$V" stop 9>&-;fi\n    j=0\n    while pidof zte_topsw_devui >/dev/null;do [ "$j" -lt 12 ] || exit 22;j=$((j+1));sleep 1;done',
                  '    if pidof zte_topsw_devui >/dev/null;then "$V" stop 9>&-; j=0; while pidof zte_topsw_devui >/dev/null;do [ "$j" -lt 12 ] || exit 22;j=$((j+1));sleep 1;done; sleep 1; fi')
    sh=sh.replace('touch "$P/ready"', 'touch "$P/ready"\nrm -f "$P/515-strikes"')
    if sh.count('screen_rc=$?')!=1 or sh.count('B=$D515/')!=1:
        raise ValueError('Unexpected M7 monitor')
    sb=sh.encode()
    # Reuse the checked M7 branch, leave every original fallback branch unchanged.
    base=init.decode()
    first=base.index('    if [ ! -L "$h" ]')
    end=base.index('    elif h=/data/u60-m5/theme')
    newbranch=base[first:end].replace(OLD_BIN,digest(binary)).replace(OLD_DISPLAY,digest(sb))
    newbranch=newbranch.replace('    if [ ! -L "$h" ]',"""    if h=@SLOT@ && [ "$(uname -r)" = 5.15.170-perf ] &&
        [ "$(/sbin/abctl --boot_slot)" = _b ] && [ -f "$h/enabled" ] &&
        [ ! -L "$h/enabled" ] && [ ! -e "$h/failed" ] &&
        { grep -qx persist "$h/enabled" || [ "$(cat "$h/enabled")" = "$(cat /proc/sys/kernel/random/boot_id)" ]; } &&
        [ ! -L "$h" ]""".replace('@SLOT@',home))
    fallback = ''
    if previous:
        prior, prev_bin, prev_display = previous
        if prior == home or not re.fullmatch(HOME + r'(?:/versions/[0-9a-f]{64})?', prior):
            raise ValueError('Invalid previous slot')
        if not all(re.fullmatch('[0-9a-f]{64}', h) for h in (prev_bin, prev_display)):
            raise ValueError('Invalid previous hashes')
        fallback = (newbranch.replace('    if h=' + home, '    elif h=' + prior, 1)
                    .replace(digest(binary),prev_bin).replace(digest(sb),prev_display))
    out=base[:first]+newbranch+fallback+base[first:].replace('    if [ ! -L "$h" ]', '    elif h=/data/u60-m7 && [ ! -L "$h" ]',1)
    for h in (digest(sb),digest(binary),OLD_DISPLAY,OLD_BIN):
        if out.count('= '+h+' ]')!=1:raise ValueError('Unexpected digest count')
    if out.count('procd_open_instance')!=1:raise ValueError('Duplicate service')
    return {'display.sh':sb, 'u60-native-dash':out.encode(), 'm7-init':init}

if __name__=='__main__':
    base, candidate, dest=map(Path,sys.argv[1:])
    files=render((base/'u60-native-dash').read_bytes(),(base/'display.sh').read_bytes(),candidate.read_bytes())
    dest.mkdir(mode=0o700,parents=True,exist_ok=True)
    for n,b in files.items():
        f=dest/n
        if f.is_symlink():raise ValueError(n)
        f.write_bytes(b)
        print(digest(b),n)
