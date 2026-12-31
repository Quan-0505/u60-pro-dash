"""Build and test without SSH, downloads, hardware access or deployment."""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from contextlib import ExitStack, contextmanager, nullcontext
from pathlib import Path

import browser
import checks
import package
from checks import BASE, KIT, PY, ROOT, SCREEN, sha

TARGET = 'aarch64-unknown-linux-musl'
LOCK = ['--offline', '--locked']
SHARED = ('core-protocol', 'hal-device', 'adapter-firmware', 'screen-engine')
LAYERS = [('hal-device', 11, ['--all-features']), ('adapter-firmware', 16, []),
          ('screen-engine', 21, [])]
ARM_SCREEN = [*LOCK, '--release', '--no-default-features', '--target', TARGET, '--features']
DEVICE = [*ARM_SCREEN, 'device']
PORTABLE = [*ARM_SCREEN, 'device-hal']
PHASE3_CASES = {
    'device::display::tests::mock_panel_handoff_redraws_every_pixel_after_fast_path',
    'features::controller::tests::capability_loss_after_confirmation_never_dispatches_a_write',
    'features::controller::tests::unsupported_explanation_does_not_mask_transport_errors',
    'features::controller::tests::preview_cannot_poll_write_or_inherit_live_requests',
    'features::firmware_tests::capability_ids_match_every_catalog_entry',
    'features::firmware_tests::unavailable_features_cannot_be_written_from_stale_or_nested_forms',
    'features::firmware_tests::supported_switches_keep_payloads_and_recheck_before_commit',
    'features::firmware_tests::partial_vpn_and_dual_stc_endpoint_transitions',
    'features::firmware_tests::extension_and_legacy_forms_cannot_write_each_others_payloads',
    'features::firmware_tests::domain_delete_rechecks_the_reviewed_rules_and_switch_in_one_request',
}
PHASE4_CASES = {
    'features::registry::tests::home_wifi_remains_a_private_read_only_poller',
    'features::registry::tests::all_page_contracts_match_the_catalog_and_firmware',
    'features::registry::tests::only_registered_handlers_can_prepare_requests',
    'app::engine_tests::every_catalog_route_returns_through_its_own_parents',
    'app::engine_tests::locked_modal_and_sleep_callbacks_do_not_reach_page_commands',
    'app::engine_tests::backend_keeps_slint_for_modals_and_resets_after_fallback',
    'app::engine_tests::native_shade_roundtrips_all_routes_and_preserves_a_selected_detail',
}
NATIVE_CASES = {
    'vantage::tests::arm64_panel_and_real_slint_gestures',
    'app::engine_tests::native_shade_roundtrips_all_routes_and_preserves_a_selected_detail',
}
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


def capabilities():
    raw = subprocess.check_output(['cargo', 'run', '--quiet', *LOCK, '-p', 'adapter-firmware',
                                   '--example', 'manifest'], cwd=ROOT, timeout=600)
    manifest = json.loads(raw)
    checks.capabilities(manifest)
    return manifest


def parity(folder, runner):
    output = run(['node', 'core-protocol/tests/parity.cjs', runner], folder)
    count = re.search(r'PASS (\d+) Rust/browser cases', output)
    if not count or int(count[1]) < 2107:
        raise ValueError('Incomplete Rust/browser protocol coverage')
    print(output.strip(), flush=True)
    return int(count[1])


def host(fixtures, lab):
    m9 = fixtures / 'm9'
    legacy = fixtures / 'legacy'
    if not os.access('/usr/bin/sqlite3', os.X_OK):
        raise ValueError('The plugin round-trip test needs /usr/bin/sqlite3 inside the lab')
    result = {}
    # Deployment fixtures restart background daemons. Keep even orphaned children in the suite.
    isolate = ['unshare', '--pid', '--fork', '--mount-proc', '--kill-child=KILL',
               '--propagation', 'private'] if lab else []
    for key, folder, name, minimum in [
        ('gateway', ROOT, 'scripts/tests', 4),
        ('u60-screen-515/scripts/tests', ROOT, 'u60-screen-515/scripts/tests', 7),
        ('scripts/tests', legacy, 'scripts/tests', 48),
        ('u60-screen/scripts/tests', legacy, 'u60-screen/scripts/tests', 7),
    ]:
        output = run([*isolate, *PY, '-m', 'unittest', 'discover', '-s', name], folder)
        count = int(re.search(r'Ran (\d+) tests?', output)[1])
        if count < minimum or 'skipped=' in output:
            raise ValueError(f'Unexpected coverage: {key}')
        result[key] = count
    run([*PY, 'observatory/tests/retention.py'])
    result['retention'] = 'pass'
    result['protocol'] = rust('protocol', ['cargo', 'test', *LOCK, '-p', 'core-protocol', '--lib'],
                              ROOT, 18)
    for name, minimum, features in LAYERS:
        result[name] = rust(name, ['cargo', 'test', *LOCK, '-p', name, *features, '--lib'],
                            ROOT, minimum)
    result['hal_mock'] = rust('mock HAL', ['cargo', 'test', *LOCK, '-p', 'hal-device', '--lib'],
                              ROOT, 9)
    manifest = capabilities()
    result['capabilities'] = sum(len(group['pages']) for group in manifest['groups'])
    print(f"OK {result['capabilities']} capability declarations on 3 profiles", flush=True)
    runner = executable(['build', *LOCK, '-p', 'core-protocol', '--example', 'contract'],
                        ROOT, 'contract')
    result['protocol_cases'] = parity(ROOT, runner)
    excluded = [arg for name in SHARED for arg in ('--exclude', name)]
    for label, folder in [('root', ROOT), ('m9', m9)]:
        web = folder / 'u60-web'
        run(['npm', 'ci', '--offline', '--no-audit', '--no-fund'], web)
        run(['npm', 'test'], web)
        run(['npm', 'run', 'build'], web)
        result[label + '_web'] = 'pass'
        result[label] = rust(label, ['cargo', 'test', *LOCK, '--workspace', *excluded, '--', '--test-threads=2'],
                             folder, 1272 if folder == ROOT else 1320, IGNORED)
    host_screen = ['cargo', 'test', *LOCK, '--', '--test-threads=1']
    registry = m9.parent / 'pages-host.json'
    result['screen515'] = rust('screen515', host_screen, SCREEN, 110, U60_PAGE_INVENTORY=str(registry))
    result['registry_v1'] = checks.registry(registry)
    result['m9_screen'] = rust('m9_screen', host_screen, m9 / 'u60-screen', 87)
    result.update(observer(m9, fixtures / 'mesh-reference'))
    result['observatory'] = observer(ROOT / 'observatory', fixtures / 'mesh-current')
    suites = browser.browser(ROOT / 'u60-web', historical=legacy if lab else None)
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
        lab_tree = fixtures / 'lab'
        screenshots = m9.parent / 'lab-images'
        screenshots.mkdir()
        for key, path, count in [('lab_screen', 'u60-screen', 90), ('lab_mirror', 'observer/mirror', 12)]:
            result[key] = rust(key, ['cargo', 'test', *LOCK, '--', '--test-threads=1'],
                               lab_tree / path, count, M5_LAB='isolated-linux',
                               M5_SCREEN_OUTPUT=str(screenshots))
    return result


def proxy_tests(samples, m9):
    names = ['proxy::tests::external_engine_accepts_service_runtime',
             'proxy::geodata::tests::external_complete_databases_and_truncated_copy',
             'proxy::settings::tests::running_settings_restart_and_restore_after_a_failed_start']
    pins = json.loads((BASE / 'proxy.json').read_bytes())
    if set(pins) != {'mihomo', 'geoip.dat', 'geosite.dat'}:
        raise ValueError('Unexpected proxy fixtures')
    report = dict(tests=names, remaining=sorted(IGNORED - set(names)), fixtures=pins)
    with tempfile.TemporaryDirectory(prefix='u60-proxy-') as td:
        work = Path(td)
        for name, expected in pins.items():
            data = package.regular(samples / name)
            if sha(data) != expected:
                raise ValueError(f'Unexpected sample: {name}')
            (work / name).write_bytes(data)
        (work / 'mihomo').chmod(0o700)
        wrapper = work / 'validate'
        wrapper.write_text("""#!/bin/sh
set -eu
test "$1" = "-t"
base=$(dirname "$0")
echo check >> "$base/count"
exec qemu-aarch64 "$base/mihomo" "$@"
""")
        wrapper.chmod(0o700)
        opts = [*LOCK, '-p', 'zte-agent', '--bin', 'zte-agent']
        for label, folder in [('root', ROOT), ('m9', m9)]:
            app = executable(['build', *opts], folder, 'zte-agent')
            suite = executable(['test', *opts, '--no-run'], folder, 'zte-agent')
            report[label] = rust(label + ' proxy', [suite, '--ignored', '--test-threads=1', '--exact', *names],
                                 folder, len(names), U60_PROXY_TEST_ENGINE=str(wrapper),
                                 U60_GEOIP_TEST_FILE=str(work / 'geoip.dat'),
                                 U60_GEOSITE_TEST_FILE=str(work / 'geosite.dat'), U60_AGENT_TEST_BINARY=str(app))
        if (work / 'count').read_text().splitlines() != ['check'] * 4:
            raise ValueError('Incomplete proxy runtime checks')
        report['config_checks'] = 4
    return report


def observer(folder, mesh):
    result = {}
    for name, count in [('insight', 17), ('peers', 1), ('watch', 1), ('mirror', 10)]:
        result[name] = rust(name, ['cargo', 'test', *LOCK], folder / 'observer' / name, count)
    run(['rustc', '--edition', '2021', '--test', 'observer/mesh/decision.rs', '-o', mesh], folder)
    result['mesh'] = rust('mesh', [mesh], folder, 2)
    if sum(result[k] for k in ('insight', 'peers', 'watch', 'mirror', 'mesh')) < 74:
        raise ValueError('Observer coverage decreased')
    return result


def configure_sdk(sdk, *, native):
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
    if native:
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


SCREEN_INPUTS = ('src', 'build.rs', 'Cargo.lock', 'ui', 'translations', 'vendor',
                 'native', 'assets', 'supplement')


@contextmanager
def screen_workspace(screen):
    # Cargo hashes absolute paths for packages outside the standalone workspace.
    # Keep the dependency graph intact, including adapter-firmware -> core-protocol.
    work = screen.parent / '.u60-work'
    work.mkdir(mode=0o700, exist_ok=True)
    manifest = screen / 'Cargo.toml'
    if manifest.resolve() != manifest or work.resolve() != work:
        raise ValueError('Unexpected screen build path')
    text = manifest.read_text(encoding='utf8')
    if text.count('[workspace]') != 1:
        raise ValueError('Expected one standalone screen workspace')
    text = text.replace('[workspace]', '[workspace]\nexclude = ' + json.dumps(SHARED))
    for name in SHARED:
        old = f'path = "../{name}"'
        if text.count(old) != 1:
            raise ValueError(f'Expected one shared dependency: {name}')
        text = text.replace(old, f'path = "{name}"')

    with ExitStack() as cleanup:
        stage = work / 'screen-source'
        stage.mkdir(mode=0o700)
        cleanup.callback(stage.rmdir)
        for name in (*SCREEN_INPUTS, *SHARED):
            source = (screen.parent if name in SHARED else screen) / name
            if not source.exists() or source.resolve() != source:
                raise ValueError(f'Invalid screen input: {name}')
            if name in SHARED:
                cargo = source / 'Cargo.toml'
                if not cargo.is_file() or cargo.is_symlink():
                    raise ValueError(f'Invalid package: {name}')
            link = stage / name
            link.symlink_to(os.path.relpath(source, stage), target_is_directory=source.is_dir())
            cleanup.callback(link.unlink)
        derived = stage / 'Cargo.toml'
        with derived.open('x', encoding='utf8', newline='\n') as output:
            cleanup.callback(derived.unlink)
            output.write(text)
        yield stage


def check_backend(messages, artifact, native):
    scripts = [msg for msg in messages if msg.get('reason') == 'build-script-executed'
               and msg.get('package_id') == artifact['package_id']]
    features = set(artifact['features'])
    if len(scripts) != 1 or 'device-hal' not in features or ('native-rgb565' in features) != native:
        raise ValueError('Wrong screen backend or unverified build script')
    script = scripts[0]
    expected = ['static=vantage', 'static=freetype', 'static=z'] if native else []
    if ('u60_native' in script['cfgs']) != native or script['linked_libs'] != expected:
        raise ValueError('Unexpected artwork linkage')


def executable(command, folder=SCREEN, target='u60-screen'):
    # Never pick a stale binary by glob or timestamp.
    env = os.environ.copy()
    flags = device_flags(env) if TARGET in command else []
    device = folder == SCREEN and TARGET in command
    with screen_workspace(folder) if device else nullcontext() as stage:
        if stage:
            env.setdefault('CARGO_TARGET_DIR', env.get('CARGO_BUILD_TARGET_DIR', str(folder / 'target')))
            flags.extend(['--manifest-path', str(stage / 'Cargo.toml')])
        proc = subprocess.run(['cargo', command[0], *flags,
                               '--message-format=json-render-diagnostics', *command[1:]],
                              cwd=folder, env=env, stdout=subprocess.PIPE, check=True, timeout=3600)
        messages = list(map(json.loads, proc.stdout.splitlines()))
        artifacts = [item for item in messages if item.get('reason') == 'compiler-artifact']
        if stage:
            for name in SHARED:
                manifests = {Path(item['manifest_path']) for item in artifacts
                             if item['target']['name'] == name.replace('-', '_')}
                if manifests != {stage / name / 'Cargo.toml'}:
                    raise ValueError(f'Unexpected shared dependency: {name}')
    outputs = [item for item in artifacts if item.get('executable') and item['target']['name'] == target]
    if len(outputs) != 1 or not Path(outputs[0]['executable']).is_file():
        raise ValueError(f'Expected exactly one Cargo artifact for {target}')
    if device:
        check_backend(messages, outputs[0], 'device' in command or 'native-rgb565' in command)
    return Path(outputs[0]['executable'])


def check_tests(output, native=True):
    required = set((BASE / 'arm64.txt').read_text(encoding='utf8').splitlines())
    names = {line[:-6] for line in output.splitlines() if line.endswith(': test')}
    expected = required | PHASE3_CASES | PHASE4_CASES
    if not native:
        expected -= NATIVE_CASES
        if NATIVE_CASES & names:
            raise ValueError('Unexpected native tests in the Slint-only suite')
    missing = expected - names
    if len(required) != 99 or missing:
        raise ValueError(f'Missing ARM64 tests: {sorted(missing)}')
    return names


def check_frames(folder, manifest='frames.sha256', pattern='*.png', minimum=120, prefix=''):
    expected = {name: digest for digest, name in
                (row.split('  ', 1) for row in (BASE / manifest).read_text().splitlines())
                if name.startswith(prefix)}
    actual = {f.relative_to(folder).as_posix(): sha(f.read_bytes()) for f in folder.rglob(pattern)}
    bad = [name for name in expected.keys() | actual.keys() if expected.get(name) != actual.get(name)]
    if len(expected) < minimum or bad:
        raise ValueError(f'Unexpected visual frames: {sorted(bad)}')
    return len(actual)


def services():
    """Build the live 6060 and read-only workers separately from the display kit."""
    results = {}
    options = [*LOCK, '--release', '--target', TARGET]
    observer = ROOT / 'observatory/observer'
    for folder, name, count in [(ROOT, 'zte-agent', 0), (observer / 'insight', 'u60-insight', 17),
                                (observer / 'mirror', 'u60-view', 10)]:
        args = [*options, '-p', name, '--bin', name]
        record = {}
        if count:
            suite = executable(['test', *args, '--no-run'], folder, name)
            record['tests'] = rust('ARM64 ' + name, ['qemu-aarch64', suite, '--test-threads=1'], folder, count)
        binary = executable(['build', *args], folder, name)
        data = binary.read_bytes()
        package.executable(data)
        if '(NEEDED)' in run(['readelf', '-d', binary], folder, LC_ALL='C'):
            raise ValueError(f'Unexpected dynamic dependency in {name}')
        results[name] = dict(record, sha256=sha(data), bytes=len(data), static=True)
    return results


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
    layers = {}
    for name, minimum, features in LAYERS:
        suite = executable(['test', *LOCK, '--release', '--target', TARGET, '-p', name,
                            *features, '--lib', '--no-run'], ROOT, name.replace('-', '_'))
        layers[name] = rust('ARM64 ' + name, [*qemu, suite, '--test-threads=1'], ROOT, minimum)
    result = {'protocol_arm64': protocol_count, 'layers_arm64': layers, 'rgb': scenes_count}
    suites = {}
    for label, options in [('arm64', DEVICE), ('arm64_slint', PORTABLE)]:
        tests = executable(['test', *options, '--no-run'])
        suites[label] = check_tests(run([*qemu, tests, '--list']), native=options == DEVICE)
        registry = out / f'pages-{label}.json'
        result[label] = rust(label, [*qemu, tests, '--test-threads=1'], SCREEN, len(suites[label]),
                             U60_PAGE_INVENTORY=str(registry))
        result[label + '_registry_v1'] = checks.registry(registry)
    if suites['arm64'] - NATIVE_CASES != suites['arm64_slint']:
        raise ValueError('Unexpected coverage difference between the two screen backends')
    clock = out / 'clock.o'
    run([prefix + 'gcc', '-std=c11', '-Werror', '-c', KIT / 'clock.c', '-o', clock])
    # Both builds must reproduce the same Slint images, even when no C objects are linked.
    for options, name in [(DEVICE, 'frames'), (PORTABLE, 'slint_frames')]:
        capture = executable(['rustc', '--tests', *options, '--', '-C', f'link-arg={clock}',
                              '-C', 'link-arg=-Wl,--wrap=time', '-C', 'link-arg=-Wl,--wrap=clock_gettime'])
        frames = out / name
        (frames / 'slint').mkdir(parents=True)
        cases = ['tests::native_pages_touch_themes_sleep_and_rotation']
        env = {'U60_SCREEN_TEST_IMAGES': str(frames / 'slint'), 'TZ': 'UTC'}
        if options == DEVICE:
            cases.append('vantage::tests::arm64_panel_and_real_slint_gestures')
            (frames / 'native').mkdir()
            env['U60_TEST_FRAMES'] = str(frames / 'native')
        rust(name, [*qemu, capture, '--exact', *cases, '--test-threads=1'], SCREEN, len(cases), **env)
        result[name] = check_frames(frames) if options == DEVICE else check_frames(
            frames, minimum=109, prefix='slint/')
        print(f'OK {result[name]} {name} match the pinned images')
    return result


def release(*, native):
    binary = executable(['build', *(DEVICE if native else PORTABLE)])
    data = binary.read_bytes()
    for root, virtual in build_paths():
        if str(root) != virtual and os.fsencode(root) + b'/' in data:
            raise ValueError('Build path leaked into the ARM64 binary')
    return binary
