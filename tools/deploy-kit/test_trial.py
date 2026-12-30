"""Run the generated installer inside a disposable Linux root with synthetic services."""
import os
import re
import shutil
import socket
import subprocess
import sys
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_contracts import Fixtures
from package import HOME, M7, sha

T = '/tmp/u60-515-transit'
P = '/tmp/u60-m2/display'
S = '/etc/init.d/u60-native-dash'
BOOT = '/proc/sys/kernel/random/boot_id'

RC = r"""#!/bin/sh
set -eu
P=/tmp/u60-m2/display
. "$1"
procd_open_instance() { :; }
procd_set_param() {
    [ "$1" = command ] || return 0
    h=$(dirname "$(dirname "$3")")
    echo "$h" > /selected
    rm -f /proc/42/exe
    ln -s "$h/bin/u60-screen" /proc/42/exe
    touch "$P/ready"
    echo 42 > "$P/pid"
    echo initial > "$P/heartbeat"
    echo "display: first frame submitted" > "$P/screen.log"
    if [ -e /fail ] && [ "$h" = "$(cat /candidate)" ]; then
        touch "$h/failed"
        rm -f "$P/ready"
    fi
}
case "$2" in
    start) start_service ;;
    stop) rm -f "$P/ready" "$P/pid" /proc/42/exe ;;
esac
"""
SLEEP = r"""#!/bin/sh
set -eu
T=/tmp/u60-515-transit
if [ "$1" = 7 ]; then
    case "$(cat /scenario)" in
        frozen) exit 0 ;;
        cancelled) touch "$T/cancel" ;;
        wrong) echo wrong > "$T/approve" ;;
        cut) touch /cut; exec 8>&-; exec /bin/busybox sleep 1 ;;
        timeout) ;;
        *) cat /approved > "$T/approve" ;;
    esac
    echo advanced > /tmp/u60-m2/display/heartbeat
elif [ "$1" = 4 ]; then
    case "$(cat /scenario)" in
        late-freeze) exit 0 ;;
        late-cancel) touch "$T/cancel" ;;
    esac
    echo checked > /tmp/u60-m2/display/heartbeat
fi
"""


class Trial(Fixtures):
    def file(self, name, content, mode=0o700):
        path = self.root / name.lstrip('/')
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content if isinstance(content, bytes) else content.encode())
        path.chmod(mode)
        return path

    def tool(self, path, dest):
        exe = Path(path)
        self.file(dest, exe.read_bytes(), 0o755)
        deps = subprocess.check_output(['ldd', str(exe)], text=True,
                                       env={'PATH': '/usr/bin:/bin'})
        for lib in re.findall(r'(/\S+) \(0x', deps):
            self.file(lib, Path(lib).read_bytes(), 0o755)

    def invoke(self, *args):
        return subprocess.run(['chroot', str(self.root), *args], capture_output=True,
                              text=True, timeout=20, env=self.env)

    def stage(self, scenario='success', upgrade=True):
        self.root = self.path / 'root'
        self.env = {'PATH': '/usr/sbin:/usr/bin:/sbin:/bin'}
        self.tool('/bin/sh', '/bin/sh')
        self.tool(shutil.which('busybox'), '/bin/busybox')
        self.tool(shutil.which('flock'), '/bin/flock')
        for cmd in 'mkdir cat cut stat cp touch chmod grep id dirname readlink ln rm mv sha256sum'.split():
            (self.root / 'bin' / cmd).symlink_to('busybox')
        for prog, body in {
            '/sbin/abctl': 'echo _b', '/bin/uname': 'echo 5.15.170-perf',
            '/bin/pidof': '[ "$1" = u60-screen ] && cat /tmp/u60-m2/display/pid 2>/dev/null',
            '/bin/sync': ':', '/etc/init.d/zte_topsw_devui': 'touch /vendor',
        }.items():
            self.file(prog, '#!/bin/sh\n' + body + '\n')
        self.file('/bin/sleep', SLEEP)
        self.file('/etc/rc.common', RC)
        self.file('/dev/null', '')
        self.file('/proc/cmdline', 'root=/dev/mmcblk0p60 rw')
        self.file('/proc/sys/kernel/hostname', 'ZTE-U60Pro')
        self.file(BOOT, '0' * 36 + '\n')
        for folder in ('proc/42', P[1:], T[1:], M7[1:], HOME[1:]):
            d = self.root / folder
            d.mkdir(parents=True, exist_ok=True)
            d.chmod(0o700)
        with socket.socket(socket.AF_UNIX) as sock:
            sock.bind(str(self.root / 'tmp/u60-m2/screen.sock'))
        install, self.rollback, self.pins = self.payload(upgrade)
        self.slot = self.pins['SLOT']
        self.prev = self.pins['PREVIOUS']
        self.file('/approved', self.pins['BINARY'] + '\n')
        self.file('/scenario', scenario)
        self.file('/candidate', self.slot)
        self.file(HOME + '/night-theme', '2\n')
        self.file(M7 + '/bin/u60-screen', self.m7)
        self.file(M7 + '/start/display.sh', self.display)
        if upgrade:
            self.file(HOME + '/bin/u60-screen', self.prior)
            self.file(HOME + '/start/display.sh', self.prior_files['display.sh'])
            self.file(HOME + '/enabled', 'persist\n')
        self.file(S, install['previous-init'])
        for name, data in install.items():
            self.file(T + '/' + name, data)
        result = self.invoke(S, 'start')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.selected(self.prev)

    def selected(self, slot):
        self.assertEqual((self.root / 'selected').read_text().strip(), slot)
        self.assertEqual((self.root / HOME[1:] / 'night-theme').read_text(), '2\n')
        self.assertFalse((self.root / 'vendor').exists())
        self.assertEqual((self.root / M7[1:] / 'bin/u60-screen').read_bytes(), self.m7)

    def trial(self, ok=False):
        result = self.invoke('/bin/sh', T + '/trial515.sh', 'trial')
        self.assertEqual(result.returncode == 0, ok, (result.returncode, result.stdout, result.stderr))
        self.selected(self.slot if ok else self.prev)
        digest = 'INIT' if ok else 'PREV_INIT'
        self.assertEqual(sha((self.root / S[1:]).read_bytes()), self.pins[digest])
        if ok:
            self.assertIn('committed', result.stdout)
            self.assertEqual((self.root / self.slot[1:] / 'enabled').read_text(), 'persist\n')
        return result

    def restore(self, action, expected):
        result = self.invoke('/bin/sh', self.slot + '/start/trial515.sh', action)
        self.assertEqual(result.returncode, 0, (result.stdout, result.stderr))
        self.selected(expected)

    def test_m7_to_515_and_back(self):
        self.stage(upgrade=False)
        self.trial(True)
        self.restore('restore-m7', M7)

    def test_515_to_515_and_back(self):
        self.stage()
        self.trial(True)
        self.file(BOOT, '1' * 36 + '\n')
        self.assertEqual(self.invoke(S, 'start').returncode, 0)
        self.selected(self.slot)
        self.restore('restore-previous', HOME)

    def test_vendor_fallback_not_needed_when_previous_is_damaged(self):
        self.stage()
        self.trial(True)
        self.file(HOME + '/bin/u60-screen', b'damaged')
        self.restore('restore-previous', M7)

    def from_archive(self):
        shutil.rmtree(self.root / T[1:])
        (self.root / T[1:]).mkdir(mode=0o700)
        for name, data in self.rollback.items():
            self.file(T + '/' + name, data)
        return self.invoke('/bin/sh', T + '/trial515.sh', 'restore-archive')

    def test_rollback_archive_recovers_missing_files(self):
        self.stage()
        self.trial(True)
        shutil.rmtree(self.root / self.slot[1:] / 'start')
        (self.root / HOME[1:] / 'bin/u60-screen').unlink()
        (self.root / HOME[1:] / 'start/display.sh').unlink()
        result = self.from_archive()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.selected(self.prev)
        self.assertEqual((self.root / HOME[1:] / 'bin/u60-screen').read_bytes(), self.prior)
        self.assertEqual(sha((self.root / S[1:]).read_bytes()), self.pins['PREV_INIT'])

    def test_rollback_archive_does_not_overwrite_modified_files(self):
        self.stage()
        self.trial(True)
        file = self.file(HOME + '/bin/u60-screen', b'foreign')
        self.assertEqual(self.from_archive().returncode, 6)
        self.assertEqual(file.read_bytes(), b'foreign')
        self.selected(self.slot)

    def test_corrupt_recovery_material_stops_before_switch(self):
        self.stage()
        self.trial(True)
        self.rollback['previous-screen'] = b'foreign'
        self.assertEqual(self.from_archive().returncode, 6)
        self.selected(self.slot)

    def test_reusing_a_rolled_back_slot_keeps_old_files(self):
        self.stage('cancelled')
        self.trial()
        (self.root / T[1:] / 'cancel').unlink()
        self.file('/scenario', 'success')
        self.trial(True)
        self.assertEqual(len(list((self.root / self.slot[1:]).parent.glob('*.disabled.*'))), 1)

    def test_tamper_before_stop(self):
        self.stage()
        self.file(T + '/display.sh', b'damaged')
        self.assertNotIn('stage-ok', self.trial().stdout)

    def test_bad_slot_before_stop(self):
        self.stage()
        self.file('/sbin/abctl', '#!/bin/sh\necho _a\n')
        self.assertNotIn('stage-ok', self.trial().stdout)

    def test_guard_shared_preferences(self):
        self.stage()
        (self.root / HOME[1:] / 'versions').symlink_to(M7, target_is_directory=True)
        self.assertNotIn('stage-ok', self.trial().stdout)

    def test_preapproval_rejected(self):
        self.stage()
        self.file(T + '/approve', self.pins['BINARY'])
        self.assertEqual(self.trial().returncode, 3)

    def test_missing_frame_rolls_back(self):
        self.stage()
        self.file('/fail', b'1')
        self.assertIn('previous-restored', self.trial().stdout)

    def test_stale_heartbeat_rolls_back(self):
        self.stage('frozen')
        self.assertIn('previous-restored', self.trial().stdout)

    def test_freeze_at_commit_time(self):
        self.stage('late-freeze')
        self.assertEqual(self.trial().returncode, 14)

    def test_cancel_at_commit_time(self):
        self.stage('late-cancel')
        self.assertEqual(self.trial().returncode, 13)

    def test_cancellation_rolls_back(self):
        self.stage('cancelled')
        self.assertEqual(self.trial().returncode, 13)

    def test_wrong_digest_times_out(self):
        self.stage('wrong')
        self.assertEqual(self.trial().returncode, 20)

    def test_cut_during_trial_boots_previous(self):
        self.stage('cut')
        with subprocess.Popen(['chroot', str(self.root), '/bin/sh', T + '/trial515.sh', 'trial'],
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=self.env) as proc:
            deadline = time.monotonic() + 6
            while not (self.root / 'cut').exists() and proc.poll() is None and time.monotonic() < deadline:
                time.sleep(0.02)
            proc.kill()
            proc.communicate(timeout=4)
        self.assertTrue((self.root / 'cut').exists())
        self.selected(self.slot)
        self.file(BOOT, '1' * 36 + '\n')
        self.assertEqual(self.invoke(S, 'start').returncode, 0)
        self.selected(self.prev)
        self.restore('restore-previous', self.prev)


if __name__ == '__main__':
    if not sys.platform.startswith('linux') or not shutil.which('busybox'):
        sys.exit('Linux with BusyBox is required for boot simulations')
    if os.getuid() != 0:
        os.execvp('unshare', ['unshare', '--user', '--map-root-user', sys.executable,
                               '-IB', str(Path(__file__).resolve())])
    unittest.main()
