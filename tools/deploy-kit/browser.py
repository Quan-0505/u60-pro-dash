"""Stage public web assets and fixtures in an isolated, unprivileged browser tree."""
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from checks import ROOT


def replace_once(path, old, new):
    body = path.read_text(encoding='utf-8')
    if body.count(old) != 1:
        raise ValueError(f'Unexpected fixture input: {path.name}')
    path.write_text(body.replace(old, new), encoding='utf-8')


def legacy_pages(stage, command, env):
    # Use the locked Playwright install. Only override browser launch options.
    env['NODE_PATH'] = str(stage / 'u60-web/node_modules')
    scripts = sorted((stage / 'zte-agent/ui/tests').glob('*.cjs'))
    tests = [p for p in scripts if p.name not in ('screenshots.cjs', 'proxy-panel.cjs')]
    if len(tests) < 29:
        raise ValueError('Missing offline dashboard suites')
    previews = [stage / screen / 'scripts/tests/navigation.cjs'
                for screen in ('u60-screen', 'u60-screen-515')]
    for test in previews + tests:
        print('Browser:', test.relative_to(stage), flush=True)
        subprocess.run([*command, 'node', '--require', './browser-options.cjs', test],
                       cwd=stage, env=env, check=True, timeout=150)
    return {'dashboard_suites': len(tests), 'preview_suites': len(previews)}


def browser(web, production=True, historical=None):
    import pwd

    with tempfile.TemporaryDirectory(prefix='u60-browser-') as tmp:
        stage = Path(tmp)
        app = stage / 'u60-web'
        home = stage / 'home'
        home.mkdir(mode=0o700)
        command = []
        if os.getuid() == 0:
            user = pwd.getpwnam('nobody')
            os.chown(home, user.pw_uid, user.pw_gid)
            command = ['setpriv', '--reuid', str(user.pw_uid), '--regid', str(user.pw_gid),
                       '--clear-groups']
        env = {k: os.environ[k] for k in ('PATH', 'PLAYWRIGHT_BROWSERS_PATH', 'LD_LIBRARY_PATH',
                                          'U60_TEST_BROWSER_CHANNEL') if k in os.environ}
        env.update(HOME=str(home), TMPDIR=str(home), U60_SSH_HOST='', LANG='C.UTF-8',
                   LC_ALL='C.UTF-8', TZ='UTC')
        for name in ['dist', 'tests', 'node_modules/playwright', 'node_modules/playwright-core']:
            shutil.copytree(web / name, app / name)
        if production:
            (stage / 'core-protocol').mkdir()
            shutil.copyfile(ROOT / 'core-protocol/browser.js', stage / 'core-protocol/browser.js')
            for part in ['console', 'portal']:
                shutil.copytree(ROOT / 'observatory' / part, stage / 'observatory' / part,
                                ignore=shutil.ignore_patterns('node_modules', '.git', '*.private.*'))
            if historical is not None:
                shutil.copytree(ROOT / 'zte-agent/ui', stage / 'zte-agent/ui',
                                ignore=shutil.ignore_patterns('node_modules', '*.private.*'))
                shutil.copyfile(Path(__file__).with_name('browser-options.cjs'),
                                stage / 'browser-options.cjs')
                for screen in ('u60-screen', 'u60-screen-515'):
                    source = historical if screen == 'u60-screen' else ROOT
                    shutil.copytree(source / screen / 'preview', stage / screen / 'preview')
                    dest = stage / screen / 'scripts/tests/navigation.cjs'
                    dest.parent.mkdir(parents=True)
                    shutil.copyfile(source / dest.relative_to(stage), dest)
                catalog = Path('u60-screen-515/assets/catalog.json')
                (stage / catalog.parent).mkdir()
                shutil.copyfile(ROOT / catalog, stage / catalog)
        else:
            env['U60_TEST_LEGACY_EDITOR'] = '1'
        if command:
            stage.chmod(0o711)
            for tree in [app, stage / 'core-protocol', stage / 'observatory', stage / 'zte-agent',
                         stage / 'u60-screen', stage / 'u60-screen-515']:
                for f in tree.rglob('*'):
                    f.chmod(0o755 if f.is_dir() else 0o644)
                if tree.exists():
                    tree.chmod(0o755)
        if production:
            subprocess.run([*command, 'node', 'observatory/console/tests/run.cjs', '--browser'],
                           cwd=stage, env=env, check=True, timeout=240)
        subprocess.run([*command, 'node', 'u60-web/tests/production-browser.cjs'],
                       cwd=stage, env=env, check=True, timeout=240)
        if historical is not None:
            return legacy_pages(stage, command, env)


def legacy_fixture(web):
    # Only the temporary historical fixture may expose the old writable editor.
    page = web / 'src/ServicePages.tsx'
    replace_once(page, 'if (id === "mihomo" || id === "nodebaby")', 'if (id === "nodebaby")')
    replace_once(page, 'mihomo: "/api/ufi-mihomo/status"', 'mihomo: "/api/proxy/mihomo/status"')
    subprocess.run(['npm', 'run', 'build'], cwd=web, check=True)
    browser(web, production=False)
