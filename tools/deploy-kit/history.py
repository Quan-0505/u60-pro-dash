"""Frozen compatibility fixtures. Only this module knows the retired source layout."""
import io
import json
import shutil
import subprocess
import tarfile
import tempfile
from pathlib import Path

import checks
from checks import PY, ROOT


def reference():
    pins = json.loads((ROOT / 'archive/phase4.json').read_bytes())
    return {**pins, 'm9': checks.baseline()['m9_tree']}


def verify_tree(folder, digest):
    if not folder.is_dir() or folder.resolve() != folder or any(p.is_symlink() for p in folder.rglob('*')):
        raise ValueError(f'Invalid history directory: {folder.name}')
    if checks.assembly_hash(folder) != digest:
        raise ValueError(f'Historical source mismatch: {folder.name}')


def checkout(folder, pins):
    revision = pins['phase4']
    try:
        tree = checks.git('--no-replace-objects', 'rev-parse', revision + '^{tree}').decode().strip()
    except subprocess.CalledProcessError as error:
        raise ValueError('Need Phase 4 history. Use a full clone or supply --history.') from error
    if tree != pins['git_tree']:
        raise ValueError('Unexpected historical Git tree')
    raw = checks.git('--no-replace-objects', 'archive', '--format=tar', revision)
    with tarfile.open(fileobj=io.BytesIO(raw), mode='r:') as archive:
        for item in archive:
            path = folder / item.name
            if (folder not in path.resolve().parents or '\\' in item.name
                    or ':' in item.name or '..' in Path(item.name).parts):
                raise ValueError('Invalid history path')
            if item.isdir():
                continue
            if not item.isfile():
                raise ValueError('Expected regular historical sources')
            path.parent.mkdir(exist_ok=True, parents=True)
            with path.open('xb') as out:
                shutil.copyfileobj(archive.extractfile(item), out)
            if item.mode & 0o111:
                path.chmod(0o755)


def stage(destination, source=None):
    """Always run tests in a private copy. Never mutate the archive or a live tree."""
    pins = reference()
    legacy = destination / 'legacy'
    if source is None:
        checkout(legacy, pins)
    else:
        source = checks.local_path(source)
        if {p.name for p in source.iterdir()} != {'legacy', 'm9', 'lab'}:
            raise ValueError('Expected a complete compatibility archive')
        for name in ('legacy', 'm9', 'lab'):
            verify_tree(source / name, pins[name])
            shutil.copytree(source / name, destination / name, symlinks=True)
    verify_tree(legacy, pins['legacy'])
    for name, digest in pins['files'].items():
        if checks.sha(checks.read(legacy / name)) != digest:
            raise ValueError(f'Historical input mismatch: {name}')
    for name in ('m9', 'lab'):
        path = destination / name
        if source is None:
            subprocess.run([*PY, 'refactor/prepare.py', path, *(['--lab'] if name == 'lab' else [])],
                           cwd=legacy, check=True)
        verify_tree(path, pins[name])
    m9 = destination / 'm9'
    for cmd in ([*PY, 'scripts/i18n/build.py', '--check'], ['node', 'u60-screen/scripts/export-catalog.cjs', '--check']):
        subprocess.run(cmd, cwd=legacy, check=True)
        subprocess.run(cmd, cwd=m9, check=True)
    print('OK Phase 4, M9 and isolated M9 test fixtures')
    return {key: pins[key] for key in ('phase4', 'legacy', 'm9', 'lab')}


def export(path):
    path = checks.local_path(path)
    if path.is_relative_to(ROOT) or path.exists():
        raise ValueError('Choose a new archive directory outside the checkout')
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        output = Path(tmp).resolve()
        stage(output)
        if path.exists() or path.is_symlink():
            raise FileExistsError(path)
        output.rename(path)
