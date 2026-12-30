"""Create local, deterministic screen-only archives. Never contact a router."""
import gzip
import io
import json
import os
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

from checks import SCREEN, ROOT, baseline, sha

SERVICE = SCREEN / 'service'
sys.path.insert(0, str(SERVICE))
import generate as service

M7 = service.M7
HOME = service.HOME
SLOT = HOME + '/versions/'
FILES = {'trial515.sh', 'm7-init', 'previous-init'}
INSTALL = FILES | {'screen-candidate', 'u60-native-dash', 'display.sh'}
LIMIT = 64 * 1024 * 1024


def canonical(value):
    return (json.dumps(value, sort_keys=True, indent=2, ensure_ascii=False) + '\n').encode()


def regular(path, limit=LIMIT):
    if (path.resolve() != path.absolute() or not path.is_file()
            or not 0 < path.stat().st_size <= limit):
        raise ValueError(f'Invalid private input: {path.name}')
    return path.read_bytes()


def executable(data):
    if len(data) < 64 or not data.startswith(b'\x7fELF\x02\x01\x01'):
        raise ValueError('Expected a little-endian ELF64 executable')
    kind, cpu, version, entry, offset = struct.unpack_from('<HHIQQ', data, 16)
    size, count = struct.unpack_from('<HH', data, 54)
    if (kind not in (2, 3) or cpu != 183 or version != 1 or size != 56 or not count
            or offset < 64 or offset + size * count > len(data)):
        raise ValueError('Expected an ARM64 program header table')
    code = False
    for index in range(count):
        tag, flags, pos, addr, _, length, memory, _ = struct.unpack_from(
            '<IIQQQQQQ', data, offset + index * size)
        if tag == 3 or pos + length > len(data) or (tag == 1 and length > memory):
            raise ValueError('Dynamic interpreter or truncated ELF segment')
        if tag == 1 and flags & 1 and addr <= entry < addr + length:
            code = True
    if not code:
        raise ValueError('Missing executable entry segment')


def previous(folder, expected, m7):
    if folder is None:
        if expected:
            raise ValueError('Unexpected prior init digest')
        return M7, m7, None, None
    init = regular(folder / 'u60-native-dash', 65536)
    if not expected or sha(init) != expected:
        raise ValueError('Previous init must match an independently trusted SHA-256')
    if regular(folder / 'm7-init', 65536) != m7:
        raise ValueError('Different M7 parent')
    display = regular(folder / 'display.sh', 65536)
    binary = regular(folder / 'screen-candidate')
    executable(binary)
    first = init.decode().partition('    elif ')[0]
    match = re.search(r'^    if h=(/data/u60-screen-515(?:/versions/[0-9a-f]{64})?) && ', first, re.M)
    if (not match or sha(binary) not in first or sha(display) not in first
            or sha(binary).encode() not in display):
        raise ValueError('Previous service pair does not match the approved binary')
    slot = match[1]
    if slot != HOME and slot != SLOT + sha(binary):
        raise ValueError('Invalid prior directory')
    return slot, init, binary, display


def payloads(base, binary, prior=None, prior_sha=None):
    executable(binary)
    init = regular(base / 'u60-native-dash', 65536)
    display = regular(base / 'display.sh', 65536)
    if sha(init) != service.OLD_INIT or sha(display) != service.OLD_DISPLAY:
        raise ValueError('Unknown M7 pair')
    old, prev_init, prev_bin, prev_display = previous(prior, prior_sha, init)
    slot = SLOT + sha(binary)
    if prev_bin == binary:
        raise ValueError('Previous and candidate binaries are identical')
    fallback = (old, sha(prev_bin), sha(prev_display)) if prev_bin else None
    files = service.render(init, display, binary, home=slot, previous=fallback)
    pins = dict(SLOT=slot, PREVIOUS=old, BINARY=sha(binary), DISPLAY=sha(files['display.sh']),
                INIT=sha(files['u60-native-dash']), PREV_INIT=sha(prev_init),
                PREV_BINARY=sha(prev_bin) if prev_bin else service.OLD_BIN,
                PREV_DISPLAY=sha(prev_display) if prev_display else service.OLD_DISPLAY,
                M7_INIT=service.OLD_INIT, M7_BINARY=service.OLD_BIN, M7_DISPLAY=service.OLD_DISPLAY)
    template = (SERVICE / 'trial515.sh').read_text(encoding='utf8')
    for name, value in pins.items():
        token = '@' + name + '@'
        if template.count(token) != 1:
            raise ValueError(f'Unexpected token {token}')
        template = template.replace(token, value)
    if re.search(r'@[A-Z_0-9]+@', template):
        raise ValueError('Unresolved release pin')
    files.update({'trial515.sh': template.encode(), 'previous-init': prev_init,
                  'screen-candidate': binary})
    for name in INSTALL - {'screen-candidate'}:
        subprocess.run(['sh', '-n'], input=files[name], check=True)
    rollback = {name: files[name] for name in FILES}
    if prev_bin:
        rollback['previous-screen'] = prev_bin
        rollback['previous-display.sh'] = prev_display
    return files, rollback, pins


def archive(path, files):
    with path.open('xb') as raw, gzip.GzipFile(filename='', fileobj=raw, mode='wb',
                                               compresslevel=6, mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode='w|', format=tarfile.USTAR_FORMAT) as tar:
            for name, data in sorted(files.items()):
                item = tarfile.TarInfo(name)
                item.mode = 0o700
                item.size = len(data)
                tar.addfile(item, io.BytesIO(data))


def inspect(path, expected):
    result = {}
    with tarfile.open(path, 'r:gz') as tar:
        for member in tar:
            name = member.name
            if (name in result or name not in expected or not member.isfile() or member.mode != 0o700
                    or not 0 < member.size <= LIMIT):
                raise ValueError('Unexpected archive member')
            result[name] = tar.extractfile(member).read()
    if result.keys() != expected:
        raise ValueError('Missing archive members')
    return result


def record(files):
    return {k: {'sha256': sha(v), 'bytes': len(v), 'mode': '0700'} for k, v in files.items()}


def verify(directory, expected_sha):
    raw = regular(directory / 'manifest.json', 65536)
    if not expected_sha or sha(raw) != expected_sha:
        raise ValueError('Manifest SHA-256 mismatch')
    info = json.loads(raw)
    if info['schema'] != 1 or info['profile'] != 'u60-stock515-b' or info['frame'] != baseline()['frame_v1']:
        raise ValueError('Incompatible release profile')
    sums = {'manifest.json': expected_sha}
    content = []
    for name in ['install.tar.gz', 'rollback.tar.gz']:
        path = directory / name
        sums[name] = sha(regular(path, LIMIT * 2))
        if sums[name] != info['archives'][name]['sha256']:
            raise ValueError(f'Corrupt archive: {name}')
        expected = INSTALL if name == 'install.tar.gz' else FILES
        if name == 'rollback.tar.gz' and info['pins']['PREVIOUS'] != M7:
            expected = expected | {'previous-screen', 'previous-display.sh'}
        files = inspect(path, expected)
        if record(files) != info['archives'][name]['files']:
            raise ValueError(f'Corrupt content: {name}')
        content.append(files)
    if regular(directory / 'SHA256SUMS', 4096) != checksums(sums):
        raise ValueError('SHA256SUMS mismatch')
    if any(content[0][f] != content[1][f] for f in FILES):
        raise ValueError('Unpaired rollback kit')
    return content[0], content[1], info['pins']


def checksums(values):
    return ''.join(f'{digest}  {name}\n' for name, digest in sorted(values.items())).encode()


def prepare(output, payload, source):
    # Stage the complete pair under the destination parent, then publish atomically.
    if output.exists() or output.is_symlink():
        raise ValueError('Output directory already exists')
    output.parent.mkdir(parents=True, exist_ok=True)
    install, rollback, pins = payload
    meta = {'schema': 1, 'profile': 'u60-stock515-b', 'source': source,
            'base': baseline()['commit'], 'frame': baseline()['frame_v1'],
            'device_validation': 'not-run', 'distribution': 'local-only',
            'pins': pins, 'archives': {}}
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        folder = Path(tmp) / 'pair'
        folder.mkdir(mode=0o700)
        sums = {}
        for name, files in [('install.tar.gz', install), ('rollback.tar.gz', rollback)]:
            archive(folder / name, files)
            sums[name] = sha((folder / name).read_bytes())
            meta['archives'][name] = {'sha256': sums[name], 'files': record(files)}
        (folder / 'manifest.json').write_bytes(canonical(meta))
        sums['manifest.json'] = sha(canonical(meta))
        (folder / 'SHA256SUMS').write_bytes(checksums(sums))
        verify(folder, sums['manifest.json'])
        os.rename(folder, output)
    return sums['manifest.json']
