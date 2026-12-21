#!/bin/sh
# Run the real browser overlay fixture against an already-built wasm example. No build or download.
# Usage: BROWSER=/path/to/chromium [FUSUMA_HIERARCHY_SCREENSHOT=/tmp/tree.png] \
#   sh scripts/test-hierarchy-overlay.sh target/wasm32-unknown-unknown/debug/examples/hierarchy_fixture.wasm
set -eu
if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
    echo "usage: $0 path/to/hierarchy_fixture.wasm" >&2
    exit 2
fi
wasm=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
if [ -z "${BROWSER:-}" ]; then
    BROWSER=$(command -v chromium || command -v google-chrome || command -v brave || true)
fi
if [ -z "${BROWSER:-}" ] || [ ! -x "$BROWSER" ]; then
    echo 'set BROWSER to an installed Chromium-family executable' >&2
    exit 2
fi
command -v wasm-bindgen >/dev/null
command -v python3 >/dev/null
tmp=$(mktemp -d "${TMPDIR:-/tmp}/fusuma-tree-overlay.XXXXXX")
server=
cleanup() {
    if [ -n "$server" ]; then kill "$server" 2>/dev/null || true; fi
    rm -rf "$tmp"
}
trap cleanup EXIT HUP INT TERM
wasm-bindgen --target web --out-dir "$tmp" "$wasm"
cp "$root/crates/fusuma-platform-web/tests/hierarchy-overlay.html" "$tmp/index.html"
port=${FUSUMA_TEST_PORT:-18769}
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$tmp" >"$tmp/server.log" 2>&1 &
server=$!
sleep 1
if ! kill -0 "$server" 2>/dev/null; then
    cat "$tmp/server.log" >&2
    exit 1
fi
# Screenshot output is optional and should be a temporary path, never docs/screenshots.
if [ -n "${FUSUMA_HIERARCHY_SCREENSHOT:-}" ]; then
    shot="--screenshot=$FUSUMA_HIERARCHY_SCREENSHOT"
else
    shot="--screenshot=$tmp/hierarchy.png"
fi
"$BROWSER" --headless=new --disable-gpu --no-first-run --no-default-browser-check \
    --user-data-dir="$tmp/profile" --window-size=320,240 --virtual-time-budget=12000 \
    "$shot" --dump-dom "http://127.0.0.1:$port/" >"$tmp/dom.html" 2>"$tmp/browser.log"
if grep -q 'data-result="pass"' "$tmp/dom.html"; then
    echo 'PASS: hierarchy DOM overlay keyboard, focus, reveal and shortcut isolation'
else
    cat "$tmp/dom.html" >&2
    cat "$tmp/browser.log" >&2
    exit 1
fi
