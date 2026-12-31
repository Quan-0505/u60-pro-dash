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


def upgrade(base, binary, directory, trusted):
    """Promote the last candidate, or retain its actual predecessor on a bit-identical rebuild."""
    install, rollback, pins = verify(directory, trusted)
    if install['m7-init'] != regular(base / 'u60-native-dash', 65536):
        raise ValueError('Different M7 parent')
    identical = binary == install['screen-candidate']
    with tempfile.TemporaryDirectory(prefix='u60-prior-') as tmp:
        prior = Path(tmp).resolve()
        if identical and pins['PREVIOUS'] == M7:
            result = payloads(base, binary)
        else:
            sources = {
                'u60-native-dash': rollback['previous-init'] if identical else install['u60-native-dash'],
                'screen-candidate': rollback['previous-screen'] if identical else install['screen-candidate'],
                'display.sh': rollback['previous-display.sh'] if identical else install['display.sh'],
                'm7-init': install['m7-init'],
            }
            for name, data in sources.items():
                (prior / name).write_bytes(data)
            result = payloads(base, binary, prior, pins['PREV_INIT' if identical else 'INIT'])
    if identical and result != (install, rollback, pins):
        raise ValueError('Same binary but service or recovery contents changed')
    return result, 'identical-rebuild' if identical else 'upgrade'


def archive(path, files, mode=0o700):
    with path.open('xb') as raw, gzip.GzipFile(filename='', fileobj=raw, mode='wb',
                                               compresslevel=6, mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode='w|', format=tarfile.USTAR_FORMAT) as tar:
            for name, data in sorted(files.items()):
                item = tarfile.TarInfo(name)
                item.mode = mode
                item.size = len(data)
                tar.addfile(item, io.BytesIO(data))


def inspect(path, expected, mode=0o700):
    result = {}
    with tarfile.open(path, 'r:gz') as tar:
        for member in tar:
            name = member.name
            if (name in result or name not in expected or not member.isfile() or member.mode != mode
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


def framework_name(report):
    name = report['framework']['file']
    if not re.fullmatch(r'u60-framework-\d+\.\d+\.\d+\.tar\.gz', name):
        raise ValueError('Invalid framework filename')
    return name


def delivery_files(folder, report):
    if (report['device'] != 'not-run' or not report['lab'] or report['backend'] != 'native-rgb565'
            or report['command'] not in ('gate', 'release')
            or report['source']['inputs_sha256'] != report['source_sha256']):
        raise ValueError('Incomplete release evidence')
    kit = framework_name(report)
    screen = regular(folder / 'u60-screen')
    executable(screen)
    if sha(screen) != report['binary_sha256'] or sha(regular(folder / kit)) != report['framework']['sha256']:
        raise ValueError('Mismatched screen or framework')
    demo = report['visual']['demo']
    if (demo['captures'] != 4320 or demo['variants'] != 2160 or demo['native_sha256'] != sha(screen)
            or demo['slint_sha256'] == demo['native_sha256']
            or sha(regular(folder / 'demo.sha256')) != demo['sha256']):
        raise ValueError('Invalid demo checksums')
    pair = folder / 'pair'
    install, _, pins = verify(pair, report['archive'])
    if (screen != install['screen-candidate'] or pins['BINARY'] != sha(screen)
            or json.loads(regular(pair / 'manifest.json', 65536))['source'] != report['source']):
        raise ValueError('Archive does not match this build')
    values = {'u60-screen': sha(screen), kit: report['framework']['sha256'], 'demo.sha256': demo['sha256']}
    for name in ('install.tar.gz', 'rollback.tar.gz', 'manifest.json', 'SHA256SUMS'):
        values['pair/' + name] = sha(regular(pair / name, LIMIT * 2))
    return values


def finalize(folder, report):
    data = canonical(report)
    values = delivery_files(folder, report)
    values['report.json'] = sha(data)
    with (folder / 'SHA256SUMS').open('xb') as sums:
        sums.write(checksums(values))
    with (folder / 'report.json').open('xb') as out:
        out.write(data)
    return values['report.json']


def publish(out, report, payload):
    """Expose one closed, verified directory only after all checks passed."""
    delivery = out / 'delivery'
    if delivery.exists() or delivery.is_symlink():
        raise FileExistsError(delivery)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        stage = Path(tmp)
        for name in ('u60-screen', 'demo.sha256', framework_name(report)):
            (stage / name).write_bytes(regular(out / name))
        (stage / 'u60-screen').chmod(0o700)
        manifest = prepare(stage / 'pair', payload, report['source'])
        digest = finalize(stage, {**report, 'archive': manifest})
        verify_release(stage, digest)
        if delivery.exists() or delivery.is_symlink():
            raise FileExistsError(delivery)
        stage.rename(delivery)
    return delivery, manifest, digest


def verify_release(folder, expected):
    data = regular(folder / 'report.json', 65536)
    if sha(data) != expected:
        raise ValueError('Release report SHA-256 mismatch')
    values = delivery_files(folder, json.loads(data))
    values['report.json'] = expected
    if {p.relative_to(folder).as_posix() for p in folder.rglob('*')} != {*values, 'pair', 'SHA256SUMS'}:
        raise ValueError('Unexpected file in delivery')
    if regular(folder / 'SHA256SUMS', 4096) != checksums(values):
        raise ValueError('Incomplete delivery checksums')
