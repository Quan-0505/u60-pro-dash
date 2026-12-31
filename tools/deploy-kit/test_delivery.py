"""Offline archive, separation and rollback contracts."""
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import checks
import demo
import framework
import history
import package
import pipeline
from test_contracts import Fixtures, elf


class Recovery(Fixtures):
    def pair(self, upgrade=True):
        folder = self.path / 'pair'
        expected = self.payload(upgrade)
        source = dict(inputs_sha256='a' * 64)
        digest = package.prepare(folder, expected, source)
        return folder, digest, expected

    def test_identical_candidate_retains_last_distinct_binary(self):
        folder, digest, expected = self.pair()
        rebuilt, mode = package.upgrade(self.base, self.binary, folder, digest)
        self.assertEqual(mode, 'identical-rebuild')
        self.assertEqual(rebuilt, expected)
        self.assertEqual(rebuilt[1]['previous-screen'], self.prior)

    def test_rebuild_of_first_install_keeps_m7_as_rollback(self):
        folder, digest, expected = self.pair(False)
        rebuilt, mode = package.upgrade(self.base, self.binary, folder, digest)
        self.assertEqual(mode, 'identical-rebuild')
        self.assertEqual(rebuilt, expected)
        self.assertNotIn('previous-screen', rebuilt[1])

    def test_promotion_accepts_only_a_verified_pair(self):
        folder, digest, expected = self.pair()
        new = elf(b'newer')
        with self.assertRaises(ValueError):
            package.upgrade(self.base, new, folder, '0' * 64)
        (install, rollback, pins), mode = package.upgrade(self.base, new, folder, digest)
        self.assertEqual(mode, 'upgrade')
        self.assertEqual(rollback['previous-screen'], self.binary)
        self.assertEqual(rollback['previous-init'], expected[0]['u60-native-dash'])
        self.assertEqual(install['screen-candidate'], new)
        self.assertEqual(pins['PREVIOUS'], expected[2]['SLOT'])
        (folder / 'rollback.tar.gz').write_bytes(b'bad')
        with self.assertRaises(ValueError):
            package.upgrade(self.base, new, folder, digest)

    def test_untrusted_same_slot_is_still_rejected(self):
        with self.assertRaises(ValueError):
            package.payloads(self.base, self.prior, self.old, self.prior_sha)

    def report(self):
        _, digest, _ = self.pair()
        kit = self.path / 'u60-framework-0.1.0.tar.gz'
        kit.write_bytes(b'kit')
        (self.path / 'u60-screen').write_bytes(self.binary)
        (self.path / 'demo.sha256').write_bytes(b'proof')
        visual = dict(demo=dict(captures=4320, variants=2160, sha256=package.sha(b'proof'),
                                native_sha256=package.sha(self.binary), slint_sha256='1' * 64))
        return dict(device='not-run', lab=True, archive=digest, command='release',
                    backend='native-rgb565', visual=visual, binary_sha256=package.sha(self.binary),
                    source=dict(inputs_sha256='a' * 64), source_sha256='a' * 64,
                    framework=dict(file=kit.name, sha256=package.sha(b'kit')))

    def test_delivery_uses_a_separate_trust_anchor(self):
        report = self.report()
        self.path, manifest, digest = package.publish(self.path, report, self.payload(True))
        self.assertEqual(report['archive'], manifest)
        package.verify_release(self.path, digest)
        with self.assertRaises(ValueError):
            package.verify_release(self.path, '0' * 64)
        for name in ('report.json', 'SHA256SUMS', 'u60-screen', 'demo.sha256', report['framework']['file'],
                     'pair/manifest.json', 'pair/SHA256SUMS', 'pair/install.tar.gz', 'pair/rollback.tar.gz'):
            with self.subTest(name=name):
                path = self.path / name
                original = path.read_bytes()
                path.write_bytes(original + b'!')
                with self.assertRaises(ValueError):
                    package.verify_release(self.path, digest)
                path.write_bytes(original)

    def test_atomic_delivery_does_not_mix_files_or_replace_an_old_kit(self):
        report = self.report()
        payload = self.payload(True)
        original = set(self.path.iterdir())
        with self.assertRaises(ValueError):
            package.publish(self.path, {**report, 'lab': False}, payload)
        self.assertEqual(set(self.path.iterdir()), original)
        delivery, _, digest = package.publish(self.path, report, payload)
        with self.assertRaises(FileExistsError):
            package.publish(self.path, report, payload)
        package.verify_release(delivery, digest)
        (delivery / 'stray').write_bytes(b'extra')
        with self.assertRaises(ValueError):
            package.verify_release(delivery, digest)

    def test_bad_delivery_has_no_success_report(self):
        report = self.report()
        for field, value in [('backend', 'slint'), ('lab', False), ('device', 'passed'),
                             ('source_sha256', 'b' * 64), ('binary_sha256', '0' * 64)]:
            with self.assertRaises(ValueError):
                package.finalize(self.path, {**report, field: value})
        report['framework']['file'] = '../u60-framework-0.1.0.tar.gz'
        with self.assertRaises(ValueError):
            package.finalize(self.path, report)
        self.assertFalse((self.path / 'report.json').exists())


class Boundaries(unittest.TestCase):
    def test_legacy_cannot_become_active_again(self):
        live = checks.inputs()
        for name in ('web', 'refactor', 'u60-screen', 'setup.sh', 'deploy.sh', 'dash.sh',
                     '.github/workflows/release.yml', 'scripts/release', 'scripts/dash',
                     'scripts/sync-upstream.sh'):
            self.assertFalse(any(p == name or p.startswith(name + '/') for p in live), name)
        self.assertEqual(history.reference()['m9'], checks.baseline()['m9_tree'])

    def test_parent_paths_and_exact_console_relocations(self):
        root = checks.ROOT
        self.assertEqual(checks.local_path(root / 'archive' / '..'), root)
        diff = (b'R100\0refactor/a\0observatory/a\0R100\0refactor/a\0observatory/b\0'
                b'R100\0other/x\0observatory/x\0R090\0refactor/c\0observatory/c\0')
        with patch.object(checks, 'git', return_value=diff):
            self.assertEqual(checks.observatory_moves('base'), {'observatory/a'})

    def test_embedded_locale_encoding(self):
        data = (checks.ROOT / 'zte-agent/ui/locales.js').read_bytes()
        self.assertTrue(data.endswith(b'\r\n'))
        self.assertNotIn(b'\n', data.replace(b'\r\n', b''))

    def test_entry_points_link_to_versioned_files(self):
        files = checks.inputs()
        for doc in ('README.md', 'CONTRIBUTING.md', 'FORK.md', 'docs/phase-5.md', 'archive/README.md',
                    'observatory/README.md', 'u60-screen-515/README.md', 'u60-screen-515/NATIVE.md'):
            path = checks.ROOT / doc
            for link in re.findall(r'\]\(([^)\n]+)\)', path.read_text(encoding='utf8')):
                name = link.partition('#')[0]
                if not name or '://' in name:
                    continue
                target = (path.parent / name).resolve().relative_to(checks.ROOT).as_posix()
                self.assertTrue(target in files or any(p.startswith(target + '/') for p in files),
                                (doc, link))

    def test_history_requires_exact_sources(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            file = root / 'payload'
            file.write_bytes(b'example')
            digest = checks.assembly_hash(root)
            history.verify_tree(root, digest)
            file.write_bytes(b'other')
            with self.assertRaises(ValueError):
                history.verify_tree(root, digest)
            file.write_bytes(b'example')
            file.rename(root / 'renamed')
            with self.assertRaises(ValueError):
                history.verify_tree(root, digest)
            with self.assertRaises(ValueError):
                history.export(root)

    def test_proxy_rejects_untrusted_inputs_before_running(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(pipeline, 'executable') as start:
            root = Path(tmp).resolve()
            for name in ('mihomo', 'geoip.dat', 'geosite.dat'):
                (root / name).write_bytes(b'unknown')
            with self.assertRaisesRegex(ValueError, 'Unexpected sample'):
                pipeline.proxy_tests(root, root)
            start.assert_not_called()

    def test_previous_commit_cannot_overwrite_checkout(self):
        with self.assertRaises(ValueError):
            history.export(checks.ROOT / 'old')

    def test_demo_pages_reject_changed_or_disagreeing_backends(self):
        self.assertEqual(len(demo.baseline()['pages']), 108)
        self.assertEqual(len(set(demo.VARIANTS)), 20)
        binaries = ('native', 'slint')
        rows = {'/'.join((*v, 'lock')): 'a' * 64 for v in demo.VARIANTS}
        expected = package.sha(package.checksums(rows))
        with patch.object(demo, 'capture', return_value='a' * 64):
            self.assertEqual(demo.page('lock', binaries, None, expected), rows)
            with self.assertRaises(ValueError):
                demo.page('lock', binaries, None, '0' * 64)
        with patch.object(demo, 'capture', side_effect=['a' * 64, 'b' * 64]):
            with self.assertRaises(ValueError):
                demo.page('lock', binaries, None, expected)

    def test_four_crates_only(self):
        files = framework.sources()
        self.assertIn('screen-engine/examples/headless.rs', files)
        self.assertTrue(set(framework.PARITY) <= files.keys())
        self.assertEqual({key.split('/')[0] for key in files if key.endswith('/Cargo.toml')},
                         set(framework.SHARED))
        self.assertFalse(any(k.startswith(('zte-agent/', 'u60-screen', 'archive/')) for k in files))
        with patch.object(checks, 'inputs', return_value={'screen-engine/data.key'}):
            with self.assertRaises(ValueError):
                framework.sources()

    def test_release_rejects_dirty_checkout(self):
        with patch.object(checks, 'git', return_value=b'?? untracked\n'):
            with self.assertRaises(ValueError):
                checks.require_clean()

    def test_lockfile_cannot_pull_other_workspace_members(self):
        with self.assertRaises(ValueError):
            framework.dependencies((checks.ROOT / 'Cargo.lock').read_bytes())


if __name__ == '__main__':
    unittest.main()
