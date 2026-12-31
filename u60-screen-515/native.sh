#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
command=${1:-preview}
if (($#)); then shift; fi
case "$command" in
    preview|snapshot)
        screen=u60-screen-515
        opts=(run --offline --locked --manifest-path "$screen/Cargo.toml")
        if [[ "$command" = snapshot ]]; then
            opts+=(--no-default-features -- --screenshot "${1:?supply an output PNG}")
            shift
        else
            opts+=(-- --prefs "${U60_SCREEN_PREFS:-$PWD/$screen/appearance.json}")
        fi
        exec "${CARGO:-cargo}" "${opts[@]}" "$@"
        ;;
    test)
        python3 -IB -X utf8 xtask check
        exec "${CARGO:-cargo}" test --locked --offline --manifest-path u60-screen-515/Cargo.toml "$@"
        ;;
    build-device) exec python3 -IB -X utf8 xtask build "$@" ;;
    trial|status|stop)
        echo 'The old ADB trial targets the M9 reference. For 5.15 see docs/phase-5.md.' >&2
        exit 2
        ;;
    *) echo 'Usage: bash u60-screen-515/native.sh {preview|snapshot FILE|test|build-device}' >&2; exit 2 ;;
esac
