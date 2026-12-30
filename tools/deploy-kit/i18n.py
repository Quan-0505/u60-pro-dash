"""Run the frozen catalog validator against the active screen in isolation."""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCREEN = ROOT / 'u60-screen-515'


def check(write=False):
    catalog = {}
    for path in (ROOT / 'locales/screen.json', SCREEN / 'locale-additions.json'):
        additions = json.loads(path.read_bytes())
        if additions.keys() & catalog.keys():
            raise ValueError(f'{path.name}: duplicate translations')
        catalog.update(additions)
    raw = (json.dumps(catalog, indent=2, ensure_ascii=False) + '\n').encode()
    with tempfile.TemporaryDirectory(prefix='u60-i18n-') as tmp:
        stage = Path(tmp)
        generator = stage / 'scripts/i18n/build.py'
        generator.parent.mkdir(parents=True)
        shutil.copyfile(ROOT / 'scripts/i18n/build.py', generator)
        (stage / 'locales').mkdir()
        shutil.copyfile(ROOT / 'locales/web.json', stage / 'locales/web.json')
        (stage / 'locales/screen.json').write_bytes(raw)
        screen = stage / 'u60-screen'
        for part in ('src', 'ui'):
            shutil.copytree(SCREEN / part, screen / part)
        (screen / 'assets').mkdir()
        shutil.copyfile(SCREEN / 'assets/catalog.json', screen / 'assets/catalog.json')
        subprocess.run([sys.executable, '-IB', '-X', 'utf8', str(generator)], check=True)
        expected = {'supplement/locales/screen.json': raw}
        for path in (screen / 'translations').rglob('*.po'):
            expected[path.relative_to(screen).as_posix()] = path.read_bytes().replace(b'\r\n', b'\n')
        if len(expected) != 6:
            raise ValueError('expected five generated PO catalogs')
        stale = []
        for name, data in expected.items():
            target = SCREEN / name
            if target.is_file() and target.read_bytes().replace(b'\r\n', b'\n') == data:
                continue
            if not write:
                stale.append(name)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
        if stale:
            raise ValueError(f'Stale 5.15 resources {stale}. Run ./xtask generate')


if __name__ == '__main__':
    check(sys.argv[1:] == ['--write'])
