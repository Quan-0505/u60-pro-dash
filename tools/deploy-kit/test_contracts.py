"""Public synthetic inputs only. No real identifiers, secrets, executables or startup files."""
import json
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import checks
import package
import pipeline
from package import service, sha

sys.path.insert(0, str(checks.SCREEN))
import schema


def elf(tag):
    data = bytearray(120)
    data[:7] = b'\x7fELF\x02\x01\x01'
    struct.pack_into('<HHIQQ', data, 16, 2, 183, 1, 4096, 64)
    struct.pack_into('<HHH', data, 52, 64, 56, 1)
    struct.pack_into('<IIQQQQQQ', data, 64, 1, 5, 120, 4096, 0, len(tag), len(tag), 4096)
    return bytes(data) + tag


class Fixtures(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name).resolve()
        self.m7 = elf(b'm7')
        self.prior = elf(b'prior')
        self.binary = elf(b'new')
        self.display = b"""#!/bin/sh
B=/data/u60-m7/bin/u60-screen
finish() {
    trap - EXIT
}
touch "$P/ready"
"""
        self.init = b"""#!/bin/sh /etc/rc.common
start_service() {
    local h=/data/u60-m7 display=
    if [ ! -L "$h" ] &&
       [ "$(sha256sum "$h/start/display.sh" | cut -d' ' -f1)" = %s ] &&
       [ "$(sha256sum "$h/bin/u60-screen" | cut -d' ' -f1)" = %s ]; then
        display=$h/start/display.sh
    elif h=/data/u60-m5/theme; then
        return 2
    fi
    procd_open_instance
    procd_set_param command /bin/sh "$display"
}
""" % (sha(self.display).encode(), sha(self.m7).encode())
        pins = patch.multiple(service, OLD_INIT=sha(self.init), OLD_DISPLAY=sha(self.display),
                              OLD_BIN=sha(self.m7))
        pins.start()
        self.addCleanup(pins.stop)
        self.base = self.path / 'base'
        self.base.mkdir()
        (self.base / 'u60-native-dash').write_bytes(self.init)
        (self.base / 'display.sh').write_bytes(self.display)
        self.old = self.path / 'prior'
        self.old.mkdir()
        self.prior_files = service.render(self.init, self.display, self.prior)
        self.prior_files['screen-candidate'] = self.prior
        self.prior_sha = sha(self.prior_files['u60-native-dash'])
        for name, data in self.prior_files.items():
            (self.old / name).write_bytes(data)

    def payload(self, upgrade=True):
        return package.payloads(self.base, self.binary, self.old if upgrade else None,
                                self.prior_sha if upgrade else None)


class PackageTests(Fixtures):
    def test_unknown_m7_cannot_supply_its_own_trust_anchor(self):
        (self.base / 'display.sh').write_bytes(b'changed')
        with self.assertRaises(ValueError):
            self.payload(False)

    def test_prior_identity_required(self):
        for digest in (None, '0' * 64):
            with self.assertRaises(ValueError):
                package.payloads(self.base, self.binary, self.old, digest)

    def test_prior_pair_mismatch(self):
        (self.old / 'screen-candidate').write_bytes(elf(b'drift'))
        with self.assertRaises(ValueError):
            self.payload()

    @unittest.skipIf(os.name == 'nt', 'symlink permissions are verified on Linux')
    def test_symlink_input(self):
        path = self.old / 'm7-init'
        path.unlink()
        path.symlink_to(self.base / 'u60-native-dash')
        with self.assertRaises(ValueError):
            self.payload()

    def test_deterministic_pair(self):
        for upgrade in (True, False):
            expected = self.payload(upgrade)
            outputs = [self.path / f'{upgrade}-{i}' for i in (1, 2)]
            digests = [package.prepare(o, expected, {'test': True}) for o in outputs]
            self.assertEqual(digests[0], digests[1])
            self.assertEqual(package.verify(outputs[0], digests[0]), expected)
            with self.assertRaises(ValueError):
                package.prepare(outputs[0], expected, {})

    def test_next_upgrade_keeps_only_one_predecessor(self):
        files, _, pins = self.payload()
        for name, data in files.items():
            (self.old / name).write_bytes(data)
        files, _, new = package.payloads(self.base, elf(b'newer'), self.old, pins['INIT'])
        self.assertEqual(new['PREVIOUS'], pins['SLOT'])
        self.assertNotIn(self.prior_sha.encode(), files['u60-native-dash'])
        self.assertNotIn(sha(self.prior).encode(), files['u60-native-dash'])

    def test_modified_pair_rejected(self):
        for name in ('manifest.json', 'SHA256SUMS', 'install.tar.gz', 'rollback.tar.gz'):
            out = self.path / name
            digest = package.prepare(out, self.payload(), {})
            (out / name).write_bytes((out / name).read_bytes() + b'!')
            with self.assertRaises(ValueError):
                package.verify(out, digest)

    def test_archive_traversal_rejected_without_extraction(self):
        path = self.path / 'bad.tar'
        package.archive(path, {'../jump': b'bad'})
        with self.assertRaises(ValueError):
            package.inspect(path, {'trial515.sh'})
        self.assertFalse((self.path.parent / 'jump').exists())

    def test_wrong_arch_or_truncated_header(self):
        for data in (b'', self.binary[:64], self.binary[:-1],
                     self.binary[:18] + b'\x3e\x00' + self.binary[20:],
                     self.binary[:64] + b'\x03' + self.binary[65:]):
            with self.assertRaises(ValueError):
                package.executable(data)


class ContractTests(unittest.TestCase):
    def test_device_build_remaps_paths_and_preserves_custom_flags(self):
        with patch.dict(os.environ, {'CARGO_TARGET_DIR': 'target with spaces', 'CARGO_HOME': 'cache'}):
            config = pipeline.device_flags({})
            flags = json.loads(config[1].split('=', 1)[1])
            self.assertTrue(any('target with spaces=/u60/target' in f for f in flags))
            self.assertTrue(any('cache=/u60/cargo' in f for f in flags))
            for env in ({'RUSTFLAGS': '-C opt-level=s'}, {'CARGO_ENCODED_RUSTFLAGS': '-C\x1fopt-level=s'}):
                self.assertEqual(pipeline.device_flags(env), [])
                self.assertEqual(env['CARGO_ENCODED_RUSTFLAGS'].split('\x1f'), ['-C', 'opt-level=s', *flags])

    @unittest.skipUnless(sys.platform.startswith('linux'), 'Device builds use Linux')
    def test_screen_protocol_uses_one_source_and_cleans_up(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            for name in ('short', 'another checkout'):
                screen = root / name / 'u60-screen-515'
                source = screen.parent / 'core-protocol'
                source.mkdir(parents=True)
                (source / 'Cargo.toml').touch()
                (screen / 'native/out').mkdir(parents=True)
                with self.assertRaisesRegex(RuntimeError, 'interrupted'):
                    with pipeline.screen_protocol(screen) as link:
                        self.assertEqual(link.relative_to(screen).as_posix(), 'native/out/core-protocol')
                        self.assertTrue(link.samefile(source))
                        raise RuntimeError('interrupted')
                self.assertFalse(link.is_symlink())
                link.write_bytes(b'keep')
                with self.assertRaises(FileExistsError), pipeline.screen_protocol(screen):
                    self.fail('existing build input replaced')
                self.assertEqual(link.read_bytes(), b'keep')

    @unittest.skipUnless(sys.platform.startswith('linux'), 'Device builds use Linux')
    def test_cargo_cannot_silently_ignore_the_protocol_override(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            screen = root / 'u60-screen-515'
            (screen / 'native/out').mkdir(parents=True)
            (root / 'core-protocol').mkdir()
            (root / 'core-protocol/Cargo.toml').touch()
            with patch.object(pipeline, 'SCREEN', screen), patch.object(pipeline.subprocess, 'run') as run:
                run.return_value.stdout = b''
                with self.assertRaisesRegex(ValueError, 'shared protocol'):
                    pipeline.executable(['build', *pipeline.DEVICE], screen)
                self.assertTrue(any(x.startswith('paths=') for x in run.call_args.args[0]))
                self.assertFalse((screen / 'native/out/core-protocol').is_symlink())

    def test_layout_unchanged_and_reordering_changes_symbols(self):
        for source in ('', 'i32', 'i32 a a', 'str[3] title', 'raw x', 'i32[0] a'):
            with self.assertRaises(ValueError):
                schema.generate(source)
        a, b = (schema.generate('i32 ' + order) for order in ('a b', 'b a'))
        first, second = (json.loads(x['frame-v1.json']) for x in (a, b))
        self.assertEqual(first['size'], second['size'])
        self.assertNotEqual(first['sha256'], second['sha256'])
        for f in ('src/frame.rs', 'native/frame.h'):
            self.assertIn(first['sha256'], a[f])
            self.assertNotIn(first['sha256'], b[f])

    def test_arm64_renames_cannot_hide_a_missing_case(self):
        cases = (checks.BASE / 'arm64.txt').read_text().splitlines()
        listing = '\n'.join(name + ': test' for name in cases)
        self.assertEqual(pipeline.check_tests(listing), 99)
        with self.assertRaises(ValueError):
            pipeline.check_tests(listing.replace(cases[0], 'other'))

    def test_missing_screenshots_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(ValueError):
                pipeline.check_frames(Path(tmp))

    def test_publication_guard(self):
        for name, value in [('x.md', b'\0'), ('notes.log', b'one'), ('new.md', b'x' * 1048577),
                            ('file.rs', b'ghp_' + b'x' * 32), ('example', b'imei=' + b'0' * 15),
                            ('src', b'https://example.test/?' + b'token=fake')]:
            with self.assertRaises(ValueError):
                checks.scan(name, value, value)


if __name__ == '__main__':
    unittest.main()
