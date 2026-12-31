"""Compare both ARM64 demo executables with the pre-migration Phase 4 output."""
from concurrent.futures import ThreadPoolExecutor
from itertools import product
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

import package
from checks import BASE, SCREEN, sha

VARIANTS = tuple(product(('zh-Hans', 'zh-Hant', 'en', 'ja', 'ko'), ('dark', 'light'), ('0', '180')))


def baseline():
    catalog = json.loads((SCREEN / 'assets/catalog.json').read_bytes())
    names = ['lock', 'overview', 'connect', 'manage']
    names += [row['id'] for group in ('groups', 'features') for row in catalog[group]]
    reference = json.loads((BASE / 'demo.json').read_bytes())
    if len(names) != 108 or set(names) != reference['pages'].keys() or len(set(names)) != len(names):
        raise ValueError('Unexpected demo inventory')
    return reference


def capture(executable, fonts, name, variant, folder):
    language, theme, angle = variant
    png = folder / 'frame.png'
    command = ['qemu-aarch64', '-L', fonts, executable, '--demo', '--page', name,
               '--language', language, '--' + theme, '--rotate', angle, '--screenshot', png]
    result = subprocess.run(command, cwd=folder, capture_output=True, timeout=45,
                            env={**os.environ, 'TZ': 'UTC'})
    if result.returncode or b'320x480' not in result.stdout:
        raise RuntimeError(f'Demo failed: {name} {variant} {executable.name}')
    data = png.read_bytes()
    png.unlink()
    if data[:8] != b'\x89PNG\r\n\x1a\n' or data[16:24] != struct.pack('>II', 320, 480):
        raise ValueError(f'Invalid demo frame: {name} {variant}')
    return sha(data)


def page(name, executables, fonts, expected):
    sums = {}
    with tempfile.TemporaryDirectory(prefix='u60-frame-') as tmp:
        for variant in VARIANTS:
            key = '/'.join((*variant, name))
            hashes = [capture(exe, fonts, name, variant, Path(tmp)) for exe in executables]
            if hashes[0] != hashes[1]:
                raise ValueError(f'Demo backends differ: {key}')
            sums[key] = hashes[0]
    if sha(package.checksums(sums)) != expected:
        raise ValueError(f'Demo differs from Phase 4: {name}')
    return sums


def replay(out, classic):
    reference = baseline()
    with tempfile.TemporaryDirectory(prefix='u60-classic-') as tmp:
        slint = Path(tmp) / 'classic'
        package.executable(classic)
        slint.write_bytes(classic)
        slint.chmod(0o700)
        binaries = (out / 'u60-screen', slint)
        digests = [sha(p.read_bytes()) for p in binaries]
        if digests[0] == digests[1]:
            raise ValueError('Expected two distinct binaries')

        def compare(name):
            return page(name, binaries, out / 'qemu', reference['pages'][name])

        results = {}
        with ThreadPoolExecutor(max_workers=3) as pool:
            for count, rows in enumerate(pool.map(compare, reference['pages']), 1):
                results.update(rows)
                if count % 12 == 0:
                    print(f'OK {count}/108 demo screens, both ARM64 builds', flush=True)
    manifest = package.checksums(results)
    if len(results) != 2160 or sha(manifest) != reference['sha256']:
        raise ValueError('Incomplete demo replay')
    (out / 'demo.sha256').write_bytes(manifest)
    return dict(variants=len(results), captures=2 * len(results), sha256=sha(manifest),
                native_sha256=digests[0], slint_sha256=digests[1])
