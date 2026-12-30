"""Build and test without SSH, downloads, hardware access or deployment."""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from contextlib import contextmanager, nullcontext
from pathlib import Path

import browser
import checks
from checks import BASE, KIT, PY, ROOT, SCREEN, sha

TARGET = 'aarch64-unknown-linux-musl'
LOCK = ['--offline', '--locked']
DEVICE = [*LOCK, '--release', '--no-default-features', '--features', 'device', '--target', TARGET]
IGNORED = {
    'bearer::tests::real_log',
    'esim_native::tests::operator_servers_pass_tls_with_only_the_gsma_root',
    'proxy::geodata::tests::external_bootstrap_repairs_truncation_before_real_engine_validation',
    'proxy::geodata::tests::external_complete_databases_and_truncated_copy',
    'proxy::settings::tests::running_settings_restart_and_restore_after_a_failed_start',
    'proxy::tests::external_engine_accepts_service_runtime',
    'software::releases::tests::official_proxy_metadata_has_compatible_package',
    'software::releases::tests::official_tailscale_metadata_has_compatible_package',
}


def run(args, cwd=ROOT, **env):
    print('+', Path(args[0]).name, *args[1:3], flush=True)
    result = subprocess.run(args, cwd=cwd, env={**os.environ, **env},
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=3600)
    output = result.stdout.decode('utf8', 'replace')
    if result.returncode:
        print(output[-4000:], file=sys.stderr)
        raise RuntimeError(f'{args[0]} failed with code {result.returncode}')
    return output


def rust(name, args, cwd, minimum, ignored=(), **env):
    output = run(args, cwd, **env)
    totals = re.findall(r'test result: ok\. (\d+) passed; 0 failed; (\d+) ignored;', output)
    passed = sum(int(count) for count, _ in totals)
    skipped = sum(int(count) for _, count in totals)
    names = set(re.findall(r'^test (\S+) \.\.\. ignored', output, re.M))
    if passed < minimum or skipped != len(ignored) or names != set(ignored):
        raise ValueError(f'{name}: {passed} passed, unexpected coverage or skips: {names}')
    print(f'OK {name}: {passed} passed, {skipped} ignored')
    return passed


def host(m9, lab):
    if not os.access('/usr/bin/sqlite3', os.X_OK):
        raise ValueError('The plugin round-trip test needs /usr/bin/sqlite3 inside the lab')
    result = {}
    # Deployment fixtures restart background daemons. Keep even orphaned children in the suite.
    isolate = ['unshare', '--pid', '--fork', '--mount-proc', '--kill-child=KILL',
               '--propagation', 'private'] if lab else []
    for name in ('scripts/tests', 'u60-screen-515/scripts/tests', 'u60-screen/scripts/tests'):
        output = run([*isolate, *PY, '-m', 'unittest', 'discover', '-s', name])
        count = int(re.search(r'Ran (\d+) tests?', output)[1])
        if count < (48 if name == 'scripts/tests' else 7) or 'skipped=' in output:
            raise ValueError(f'Unexpected coverage: {name}')
        result[name] = count
    run([*PY, 'refactor/tests/retention.py'])
    result['retention'] = 'pass'
    result['protocol'] = rust('protocol', ['cargo', 'test', *LOCK, '-p', 'core-protocol', '--lib'],
                              ROOT, 18)
    runner = executable(['build', *LOCK, '-p', 'core-protocol', '--example', 'contract'],
                        ROOT, 'contract')
    output = run(['node', 'core-protocol/tests/parity.cjs', runner])
    count = re.search(r'PASS (\d+) Rust/browser cases', output)
    if not count or int(count[1]) < 2107:
        raise ValueError('Incomplete Rust/browser protocol coverage')
    result['protocol_cases'] = int(count[1])
    print(output.strip(), flush=True)
    for label, folder in [('root', ROOT), ('m9', m9)]:
        web = folder / 'u60-web'
        run(['npm', 'ci', '--offline', '--no-audit', '--no-fund'], web)
        run(['npm', 'test'], web)
        run(['npm', 'run', 'build'], web)
        result[label + '_web'] = 'pass'
        result[label] = rust(label, ['cargo', 'test', *LOCK, '--workspace', '--exclude', 'core-protocol', '--', '--test-threads=2'],
                             folder, 1272 if folder == ROOT else 1320, IGNORED)
    for label, path in [('screen515', SCREEN), ('m9_screen', m9 / 'u60-screen')]:
        result[label] = rust(label, ['cargo', 'test', *LOCK, '--', '--test-threads=1'],
                             path, 95 if label == 'screen515' else 87)
    for name, count in [('insight', 17), ('peers', 1), ('watch', 1), ('mirror', 10)]:
        result[name] = rust(name, ['cargo', 'test', *LOCK], m9 / 'observer' / name, count)
    run(['rustc', '--edition', '2021', '--test', 'observer/mesh/decision.rs', '-o', 'mesh-tests'], m9)
    result['mesh'] = rust('mesh', ['./mesh-tests'], m9, 2)
    if sum(result[k] for k in ('insight', 'peers', 'watch', 'mirror', 'mesh')) < 74:
        raise ValueError('Observer coverage decreased')
    suites = browser.browser(ROOT / 'u60-web', dashboard=lab)
    if lab:
        result.update(suites)
    result['console_and_ufi'] = 'pass'
    with tempfile.TemporaryDirectory(prefix='u60-legacy-') as tmp:
        fixture = Path(tmp) / 'u60-web'
        shutil.copytree(m9 / 'u60-web', fixture, symlinks=True)
        (fixture.parent / 'core-protocol').mkdir()
        for name in ('browser.js', 'browser.d.ts'):
            shutil.copyfile(m9 / 'core-protocol' / name, fixture.parent / 'core-protocol' / name)
        shutil.copytree(m9 / 'zte-agent/ui', fixture.parent / 'zte-agent/ui')
        browser.legacy_fixture(fixture)
    result['legacy_editor_fixture'] = 'pass'
    if lab:
        lab_tree = m9.parent / 'lab'
        checks.assemble(lab_tree, lab=True)
        screenshots = m9.parent / 'lab-images'
        screenshots.mkdir()
        for key, path, count in [('lab_screen', 'u60-screen', 90), ('lab_mirror', 'observer/mirror', 12)]:
            result[key] = rust(key, ['cargo', 'test', *LOCK, '--', '--test-threads=1'],
                               lab_tree / path, count, M5_LAB='isolated-linux',
                               M5_SCREEN_OUTPUT=str(screenshots))
    return result


def native(sdk):
    if sdk:
        os.environ['U60_SDK'] = str(sdk.resolve())
        os.environ.pop('STAGING_DIR', None)
        os.environ.pop('U60_FREETYPE', None)
    cwd = os.environ.get('U60_SDK') or os.environ.get('WORK') or ROOT / '.u60-sdk'
    sdk = Path(cwd).resolve()
    staging = Path(os.environ.get('STAGING_DIR', sdk / 'openwrt/staging_dir')).resolve()
    tools = list(staging.glob('toolchain-aarch64_generic_gcc-*_musl/bin'))
    if len(tools) != 1:
        raise ValueError('Expected one ARM64 musl toolchain. Set U60_SDK or pass --sdk.')
    prefix = str(tools[0] / 'aarch64-openwrt-linux-musl-')
    os.environ.update(STAGING_DIR=str(staging), U60_SDK=str(sdk),
                      CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=prefix + 'gcc',
                      CC_aarch64_unknown_linux_musl=prefix + 'gcc',
                      AR_aarch64_unknown_linux_musl=prefix + 'ar')
    os.environ['PATH'] = str(tools[0]) + os.pathsep + os.environ['PATH']
    run(['bash', 'native/build.sh'], SCREEN)
    return prefix


def build_paths():
    # rustc applies the last matching prefix. Keep nested build roots more specific.
    roots = {ROOT: '/u60/src'}
    target = os.environ.get('CARGO_TARGET_DIR') or os.environ.get('CARGO_BUILD_TARGET_DIR', 'target')
    for directory, virtual in ((os.environ.get('CARGO_HOME', Path.home() / '.cargo'), '/u60/cargo'),
                               (target, '/u60/target'),
                               (os.environ.get('CARGO_BUILD_BUILD_DIR'), '/u60/build')):
        if directory:
            path = (SCREEN / directory).absolute()
            roots[path] = roots[path.resolve()] = virtual
    return sorted(roots.items(), key=lambda pair: len(pair[0].parts))


def device_flags(env):
    flags = [f'--remap-path-prefix={path}={virtual}' for path, virtual in build_paths()]
    # A global Rust flag override takes precedence over Cargo's target config.
    if 'CARGO_ENCODED_RUSTFLAGS' in env or 'RUSTFLAGS' in env:
        old = env.get('CARGO_ENCODED_RUSTFLAGS', '\x1f'.join(env.get('RUSTFLAGS', '').split()))
        env['CARGO_ENCODED_RUSTFLAGS'] = '\x1f'.join(([old] if old else []) + flags)
        return []
    return ['--config', f'target.{TARGET}.rustflags=' + json.dumps(flags, ensure_ascii=False)]


@contextmanager
def screen_protocol(screen):
    # Cargo hashes absolute paths for dependencies outside this standalone workspace.
    # Give the same sources a stable workspace-relative name without changing either lock.
    source = screen.parent / 'core-protocol'
    link = screen / 'native/out/core-protocol'
    if (source.resolve() != source or not (source / 'Cargo.toml').is_file()
            or link.parent.resolve() != link.parent):
        raise ValueError('Unexpected screen protocol or native output directory')
    relative = Path(os.path.relpath(source, link.parent))
    link.symlink_to(relative, target_is_directory=True)
    try:
        yield link
    finally:
        if link.is_symlink() and link.readlink() == relative:
            link.unlink()


def executable(command, folder=SCREEN, target='u60-screen'):
    # Never pick a stale binary by glob or timestamp.
    env = os.environ.copy()
    flags = device_flags(env) if TARGET in command else []
    device = folder == SCREEN and TARGET in command
    with screen_protocol(folder) if device else nullcontext() as link:
        if link:
            flags.extend(['--config', 'paths=' + json.dumps([str(link)], ensure_ascii=False)])
        proc = subprocess.run(['cargo', command[0], *flags,
                               '--message-format=json-render-diagnostics', *command[1:]],
                              cwd=folder, env=env, stdout=subprocess.PIPE, check=True, timeout=3600)
        artifacts = [item for item in map(json.loads, proc.stdout.splitlines())
                     if item.get('reason') == 'compiler-artifact']
        if link and {Path(item['manifest_path']) for item in artifacts
                     if item['target']['name'] == 'core_protocol'} != {link / 'Cargo.toml'}:
            raise ValueError('Cargo did not use the workspace-relative shared protocol')
    files = [item['executable'] for item in artifacts
             if item.get('executable') and item['target']['name'] == target]
    if len(files) != 1 or not Path(files[0]).is_file():
        raise ValueError(f'Expected exactly one Cargo artifact for {target}')
    return Path(files[0])


def check_tests(output):
    required = set((BASE / 'arm64.txt').read_text(encoding='utf8').splitlines())
    names = {line[:-6] for line in output.splitlines() if line.endswith(': test')}
    if len(required) != 99 or not required <= names:
        raise ValueError(f'Missing ARM64 tests: {sorted(required - names)}')
    return len(names)


def check_frames(folder, manifest='frames.sha256', pattern='*.png', minimum=120):
    expected = {name: digest for digest, name in
                (row.split('  ', 1) for row in (BASE / manifest).read_text().splitlines())}
    actual = {f.relative_to(folder).as_posix(): sha(f.read_bytes()) for f in folder.rglob(pattern)}
    bad = [name for name in expected.keys() | actual.keys() if expected.get(name) != actual.get(name)]
    if len(expected) < minimum or bad:
        raise ValueError(f'Unexpected visual frames: {sorted(bad)}')
    return len(actual)


def arm(prefix, out):
    fonts = out / 'qemu/usr/ui/fonts'
    fonts.mkdir(parents=True)
    for font in ('ZTEZhengYuan.ttf', 'Roboto.ttf', 'Oswald-Regular.ttf'):
        (fonts / font).symlink_to(SCREEN / 'assets/U60Sans.ttf')
    qemu = ['qemu-aarch64', '-L', str(out / 'qemu')]
    scenes = out / 'scenes'
    scenes.mkdir()
    run([*qemu, SCREEN / 'native/out/render-check'], scenes, TZ='UTC')
    scenes_count = check_frames(scenes, 'scenes.sha256', '*.rgb', 28)
    protocol = executable(['test', *LOCK, '--release', '--target', TARGET, '-p', 'core-protocol',
                           '--lib', '--no-run'], ROOT, 'core_protocol')
    protocol_count = rust('ARM64 protocol', [*qemu, protocol, '--test-threads=1'], ROOT, 18)
    tests = executable(['test', *DEVICE, '--no-run'])
    count = check_tests(run([*qemu, tests, '--list']))
    result = {'arm64': rust('ARM64', [*qemu, tests, '--test-threads=1'], SCREEN, count),
              'protocol_arm64': protocol_count, 'rgb': scenes_count}
    clock = out / 'clock.o'
    run([prefix + 'gcc', '-std=c11', '-Werror', '-c', KIT / 'clock.c', '-o', clock])
    capture = executable(['rustc', '--tests', *DEVICE, '--', '-C', f'link-arg={clock}',
                          '-C', 'link-arg=-Wl,--wrap=time', '-C', 'link-arg=-Wl,--wrap=clock_gettime'])
    frames = out / 'frames'
    (frames / 'native').mkdir(parents=True)
    (frames / 'slint').mkdir()
    rust('frames', [*qemu, capture, '--exact', 'tests::native_pages_touch_themes_sleep_and_rotation',
                    'vantage::tests::arm64_panel_and_real_slint_gestures', '--test-threads=1'],
         SCREEN, 2, U60_TEST_FRAMES=str(frames / 'native'), U60_SCREEN_TEST_IMAGES=str(frames / 'slint'),
         TZ='UTC')
    result['frames'] = check_frames(frames)
    print(f"OK {result['frames']} frames and {scenes_count} RGB/RGB565 scenes")
    return result


def release():
    binary = executable(['build', *DEVICE])
    data = binary.read_bytes()
    for root, virtual in build_paths():
        if str(root) != virtual and os.fsencode(root) + b'/' in data:
            raise ValueError('Build path leaked into the ARM64 binary')
    return binary
