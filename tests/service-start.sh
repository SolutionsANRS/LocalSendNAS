#!/bin/sh
# Runs the package's start-stop-status the way DSM does (prestart, start,
# status, web page, prestop, stop) with a real Linux binary.
#   tests/service-start.sh path/to/localsendnas [emulator, e.g. qemu-arm]
set -eu
BIN="$(readlink -f "$1")"
EMU="${2:-}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CTL="$ROOT/packaging/synology/scripts/start-stop-status"
W="$(mktemp -d)"
export SYNOPKG_PKGDEST="$W/target" SYNOPKG_PKGVAR="$W/var"
mkdir -p "$W/target/bin" "$W/var"
printf '#!/bin/sh\nexec %s "%s" "$@"\n' "$EMU" "$BIN" > "$W/target/bin/localsendnas"
chmod 755 "$W/target/bin/localsendnas"

fail() {
    echo "FAILED: $*" >&2
    cat "$W/var/logs/"* >&2 2>/dev/null || true
    sh "$CTL" stop || true
    exit 1
}
sh "$CTL" prestart || fail "prestart"
# HEIC decoder on this CPU
"$W/target/bin/localsendnas" convert-heic "$ROOT/backend/tests/fixtures/sample.heic" "$W/sample.jpg" || fail "HEIC conversion"
[ "$(od -An -tx1 -N2 "$W/sample.jpg" | tr -d ' ')" = "ffd8" ] || fail "the converted file is not a JPEG"
sh "$CTL" start || fail "start"
ok=0
for _ in $(seq 1 30); do
    if curl -fsS -m 5 http://127.0.0.1:53380/ 2>/dev/null | grep -qi '<html'; then ok=1; break; fi
    sleep 1
done
[ "$ok" = 1 ] || fail "the web interface does not answer"
sh "$CTL" status || fail "status while running"
sh "$CTL" prestop || fail "prestop"
sh "$CTL" stop || fail "stop"
if sh "$CTL" status; then fail "still running after stop"; fi
rm -rf "$W"
echo "OK: service started, answered and stopped"
