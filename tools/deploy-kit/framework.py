"""Pack the four portable crates and test the exported workspace as a consumer."""
import json
import os
import re
import tempfile
import tomllib
from pathlib import Path

import checks
import package
import pipeline
from checks import ROOT, sha
from pipeline import SHARED, LOCK

PARITY = ('observatory/console/ui/peers.js', 'observatory/console/ui/paths.js')
DOC = 'docs/framework.md'


def version():
    workspace = tomllib.loads((ROOT / 'Cargo.toml').read_text(encoding='utf8'))['workspace']
    value = workspace['metadata']['framework']['version']
    if not re.fullmatch(r'(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}', value):
        raise ValueError('Expected a three-component framework version')
    for crate in SHARED:
        data = tomllib.loads((ROOT / crate / 'Cargo.toml').read_text(encoding='utf8'))
        meta = data['package']
        if (meta['name'] != crate or meta['version'] != value or meta['license'] != 'MIT'
                or meta.get('publish') is not False or crate not in workspace['members']):
            raise ValueError(f'Framework manifest mismatch: {crate}')
    return value


def sources():
    names = {'LICENSE', 'Cargo.lock', *PARITY}
    for name in checks.inputs():
        root, _, rest = name.partition('/')
        if root not in SHARED:
            continue
        if (rest != 'Cargo.toml' and not re.fullmatch(r'(?:src|examples)/[\w/]+\.rs', rest)
                and name not in ('core-protocol/browser.js', 'core-protocol/browser.d.ts',
                                 'core-protocol/tests/parity.cjs')):
            raise ValueError(f'Unclassified framework input: {name}')
        names.add(name)
    items = {}
    for name in sorted(names | {DOC}):
        path = ROOT / name
        if path.resolve() != path or not path.is_file():
            raise ValueError(f'Invalid framework input: {name}')
        data = checks.read(path)
        checks.scan(name, data, data)
        items['README.md' if name == DOC else name] = data
    items['Cargo.toml'] = (
        f'[workspace]\nmembers = {json.dumps(SHARED)}\nresolver = "2"\n\n'
        f'[workspace.metadata.framework]\nversion = "{version()}"\n'
    ).encode()
    return items


def dependencies(lock):
    rows = tomllib.loads(lock.decode())['package']
    for row in rows:
        if 'source' not in row and row['name'] not in SHARED:
            raise ValueError('Unexpected local framework dependency')
    return {(p['name'], p['version'], p.get('source'), p.get('checksum')) for p in rows}


def write(folder, items):
    for name, data in items.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open('xb') as out:
            out.write(data)


def pack(output):
    items = sources()
    with tempfile.TemporaryDirectory(prefix='u60-sdk-source-') as tmp:
        folder = Path(tmp)
        write(folder, items)
        # Cargo prunes unused agent packages from a copy of the reviewed lockfile.
        pipeline.run(['cargo', 'tree', '--offline', '--workspace', '--all-features'], folder)
        locked = (folder / 'Cargo.lock').read_bytes()
    original = tomllib.loads(items['Cargo.lock'].decode())['package']
    allowed = {(p['name'], p['version'], p.get('source'), p.get('checksum')) for p in original}
    if not dependencies(locked) <= allowed:
        raise ValueError('Standalone dependency drift')
    items['Cargo.lock'] = locked
    items['SHA256SUMS'] = package.checksums({k: sha(v) for k, v in items.items()})
    name = 'u60-framework-' + version()
    files = {name + '/' + k: v for k, v in items.items()}
    with tempfile.TemporaryDirectory(dir=output) as td:
        archive = Path(td) / (name + '.tar.gz')
        package.archive(archive, files, mode=0o644)
        packed = package.inspect(archive, files.keys(), mode=0o644)
        if packed != files:
            raise ValueError('Framework archive round trip failed')
        with tempfile.TemporaryDirectory(prefix='u60-sdk-test-') as tmp:
            # Use the actual bytes in the archive in a directory outside the repository.
            write(Path(tmp), packed)
            root = Path(tmp) / name
            count = pipeline.rust('standalone', ['cargo', 'test', *LOCK, '--workspace',
                                                  '--all-features', '--lib'], root, 66)
            mock = pipeline.run(['cargo', 'run', *LOCK, '--quiet', '-p', 'screen-engine',
                                 '--example', 'headless'], root).strip()
            if not re.fullmatch(r'Mock 320x480 RGB565: [1-5] bars, one refresh', mock):
                raise ValueError('Unexpected simulator result')
            exe = pipeline.executable(['build', *LOCK, '-p', 'core-protocol', '--example', 'contract'],
                                      root, 'contract')
            cases = pipeline.parity(root, exe)
        destination = output / archive.name
        if destination.exists() or destination.is_symlink():
            raise ValueError('Refusing to replace a framework export')
        os.rename(archive, destination)
    return dict(version=version(), file=destination.name, sha256=sha(destination.read_bytes()),
                files=len(files), tests=count, mock=mock, protocol_cases=cases)
