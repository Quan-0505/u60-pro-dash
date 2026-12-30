"""Offline contract and publication checks for the 5.15 production lane."""
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

import i18n
from i18n import ROOT, SCREEN

KIT = Path(__file__).resolve().parent
BASE = KIT / 'baseline'
PY = [sys.executable, '-I', '-B', '-X', 'utf8']
SPECIAL = {'wifi-master', 'mobile-modes', 'quick-controls'}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read(path):
    data = path.read_bytes()
    try:
        data.decode('utf8')
    except UnicodeDecodeError:
        return data
    return data.replace(b'\r\n', b'\n')


def tree_hash(folder, names):
    # Include relative paths so additions and renames cannot cancel each other.
    digest = hashlib.sha256()
    for name in sorted(names):
        path = folder / name
        if path.resolve() != path or folder not in path.parents or not path.is_file():
            raise ValueError(f'Invalid baseline path: {name}')
        digest.update((sha(read(path)) + '  ' + name + '\n').encode())
    return digest.hexdigest()


def assembly_hash(folder):
    return tree_hash(folder, (f.relative_to(folder).as_posix() for f in folder.rglob('*')
                              if f.is_file()))


def inventory():
    catalog = json.loads((SCREEN / 'assets/catalog.json').read_bytes())
    groups = {g['id'] for g in catalog['groups']}
    features = {f['id']: f['group'] for f in catalog['features']}
    spec = json.loads((ROOT / 'design/product-ui/src/features.json').read_bytes())
    if (len(features) != len(catalog['features']) or len(groups) != len(catalog['groups'])
            or set(features.values()) - groups - {g['root'] for g in catalog['groups']}
            or set(features) != {f['id'] for f in spec} | SPECIAL):
        raise ValueError('Feature or group mismatch')
    return features


def capabilities(manifest):
    if manifest.get('version') != 1 or not isinstance(manifest.get('groups'), list):
        raise ValueError('Unexpected capability manifest')
    ids = []
    for row in manifest['groups']:
        if (set(row) != {'capability', 'pages', '5.15', '7.3.9', 'mock'}
                or not isinstance(row['pages'], list) or not row['pages']
                or row['5.15'] not in ('local', 'agent', 'probe')
                or row['7.3.9'] not in ('local', 'read_only', 'unavailable')
                or row['mock'] not in ('local', 'simulated', 'catalog')):
            raise ValueError('Unexpected capability binding')
        ids.extend(row['pages'])
    if len(ids) != len(set(ids)) or set(ids) != set(inventory()):
        raise ValueError('Capability manifest and screen catalog disagree')
    digest = sha(json.dumps(manifest, sort_keys=True, separators=(',', ':')).encode())
    if digest != baseline()['capabilities_v1']:
        raise ValueError('Unreviewed capability change')


def registry(path):
    rows = json.loads(path.read_bytes())
    catalog = inventory()
    if (not isinstance(rows, list) or len(rows) != len(catalog)
            or any(not isinstance(r, dict) or not isinstance(r.get('id'), str) for r in rows)
            or {r['id']: r.get('category') for r in rows} != catalog):
        raise ValueError('Page registry and screen catalog disagree')
    digest = sha(json.dumps(rows, sort_keys=True, separators=(',', ':'), ensure_ascii=False).encode())
    if digest != baseline()['registry_v1']:
        raise ValueError('Unreviewed page contract change')
    return digest


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT)


def paths(raw):
    return set(raw.decode('utf8').rstrip('\0').split('\0')) - {''}


def inputs():
    return paths(git('ls-files', '-z', '--cached', '--others', '--exclude-standard'))


SENSITIVE = re.compile(
    r'-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----'
    r'|(?:vmess|vless|ssr?|trojan|hysteria2?)://[^\s]{8,}'
    r'|https?://[^\s/]*(?:[^\s/]+:[^\s/]+@)|https?://\S*(?:subscribe|[?&](?:token|key|secret)=)'
    r'|(?:gh[pousr]_|github_pat_)[a-zA-Z0-9_]{24,}'
    r'|(?:password|passwd|secret|api[_-]?key|bearer|token|private[_-]?key)["\x27]?\s*[:=]\s*["\x27][^"\x27\s{}$]{8,}["\x27]'
    r'|(?:IMEI|IMSI|ICCID|serial[_ -]?(?:no|number)?)\W{1,10}\d{12,22}\b'
    r'|(?<![\w.])(?:10|192\.168|172\.(?:1[6-9]|2\d|3[01]))(?:\.\d{1,3}){2,3}(?![\w.])',
    re.IGNORECASE)
FORBIDDEN = {'.log', '.pem', '.key', '.der', '.zip', '.gz', '.tar', '.apk', '.img', '.bin',
             '.sqlite', '.db', '.pcap', '.p12', '.o', '.a', '.exe', '.so', '.bak', '.har'}


def scan(name, data, additions):
    path = Path(name)
    if (len(data) > 1024 * 1024 or b'\0' in data or path.suffix.lower() in FORBIDDEN
            or path.name.startswith('.env') or '.private.' in name or path.name == 'HANDOFF.md'):
        raise ValueError(f'Private, binary or oversized input: {name}')
    if SENSITIVE.search(additions.decode('utf8')):
        raise ValueError(f'Check new lines for sensitive data: {name}')


def publication(commit):
    # Inspect the working tree including untracked files. Never echo matched values.
    changed = paths(git('diff', '--name-only', '-z', '--no-renames', '--diff-filter=AMT',
                        commit, '--'))
    new = paths(git('ls-files', '--others', '--exclude-standard', '-z'))
    for name in sorted(changed | new):
        path = ROOT / name
        if path.resolve() != path or not path.is_file() or path.stat().st_size > 1024 * 1024:
            raise ValueError(f'Invalid public path: {name}')
        content = path.read_bytes()
        additions = content
        if name in changed:
            diff = git('diff', '--no-ext-diff', '--no-textconv', '--no-renames', '-U0',
                       commit, '--', name)
            additions = b'\n'.join(line[1:] for line in diff.splitlines() if line.startswith(b'+'))
        scan(name, content, additions)


def assemble(path, lab=False):
    subprocess.run([*PY, ROOT / 'refactor/prepare.py', *(['--lab'] if lab else []), path],
                   cwd=ROOT, check=True)
    if not lab:
        if assembly_hash(path) != baseline()['m9_tree']:
            raise ValueError('M9 assembly differs from the pinned public reference')
        subprocess.run([*PY, 'scripts/i18n/build.py', '--check'], cwd=path, check=True)
        subprocess.run(['node', 'u60-screen/scripts/export-catalog.cjs', '--check'], cwd=path, check=True)


def baseline():
    return json.loads((BASE / 'contracts.json').read_bytes())


def check():
    pinned = baseline()
    publication(pinned['commit'])
    subprocess.run([*PY, 'schema.py', '--check'], cwd=SCREEN, check=True)
    abi = json.loads((SCREEN / 'frame-v1.json').read_bytes())
    if abi['sha256'] != pinned['frame_v1']:
        raise ValueError('Frame v1 is frozen. Version the ABI before changing the layout.')
    if inventory() != pinned['features']:
        raise ValueError('Unreviewed feature removal, addition or group change')
    subprocess.run(['node', 'scripts/export-catalog.cjs', '--check'], cwd=SCREEN, check=True)
    subprocess.run([*PY, 'scripts/i18n/build.py', '--check'], cwd=ROOT, check=True)
    subprocess.run(['node', 'u60-screen/scripts/export-catalog.cjs', '--check'], cwd=ROOT, check=True)
    for name in ('shared/screen_preferences.rs', 'design/product-ui/src/features.json'):
        if read(ROOT / name) != read(SCREEN / 'supplement' / name):
            raise ValueError(f'Stale 5.15 mirror: {name}')
    for name, digest in pinned['files'].items():
        if sha(read(ROOT / name)) != digest:
            raise ValueError(f'Frozen input changed: {name}')
    i18n.check()
    print(f"OK {len(pinned['features'])} features, frame v1, locales, pinned inputs and public diff")
