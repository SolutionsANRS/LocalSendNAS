#!/usr/bin/env bash
# Sends files to a LocalSend receiver (a LocalSendNAS destination) using the
# LocalSend v2 protocol, from any computer with bash and curl. Useful to check
# a NAS installation, a firewall rule or a destination's rules without a phone.
#
#   tests/localsend-send.sh [--pin PIN] [--http] HOST PORT FILE...
#
# Example: tests/localsend-send.sh 192.168.1.20 53317 photo.jpg video.mp4
#
# The sender has no client certificate, so LocalSendNAS records its fingerprint
# as "declared" (like old LocalSend versions). Exit code 0 = every file accepted.
set -euo pipefail

PIN="" SCHEME="https"
while [ $# -gt 0 ]; do
    case "$1" in
        --pin) PIN="$2"; shift 2 ;;
        --http) SCHEME="http"; shift ;;
        -h|--help) sed -n '2,13p' "$0"; exit 0 ;;
        *) break ;;
    esac
done
[ $# -ge 3 ] || { sed -n '2,13p' "$0"; exit 2; }
HOST="$1" PORT="$2"; shift 2
BASE="${SCHEME}://${HOST}:${PORT}/api/localsend/v2"
CURL=(curl -sS -k --connect-timeout 5)

json_escape() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'; }
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
size_of() { wc -c < "$1" | tr -d ' '; }

echo "== info"
"${CURL[@]}" "${BASE}/info" && echo

FILES="" i=0
for f in "$@"; do
    [ -f "$f" ] || { echo "fichier introuvable : $f" >&2; exit 2; }
    i=$((i + 1))
    name="$(json_escape "$(basename "$f")")"
    FILES="${FILES}\"f${i}\":{\"id\":\"f${i}\",\"fileName\":\"${name}\",\"size\":$(size_of "$f"),\"fileType\":\"application/octet-stream\",\"sha256\":\"$(sha256 "$f")\"},"
done
FP="TESTSCRIPT$(date +%s)$$"
BODY="{\"info\":{\"alias\":\"Script de test\",\"version\":\"2.1\",\"deviceModel\":\"curl\",\"deviceType\":\"headless\",\"fingerprint\":\"${FP}\",\"port\":53317,\"protocol\":\"${SCHEME}\",\"download\":false},\"files\":{${FILES%,}}}"

URL="${BASE}/prepare-upload"
[ -n "$PIN" ] && URL="${URL}?pin=${PIN}"
echo "== prepare-upload (${i} fichier(s))"
RESP="$("${CURL[@]}" -w '\n%{http_code}' -X POST "$URL" -H 'Content-Type: application/json' -d "$BODY")"
CODE="${RESP##*$'\n'}" RESP="${RESP%$'\n'*}"
echo "HTTP ${CODE} ${RESP}"
case "$CODE" in
    200) ;;
    204) echo "Rien à envoyer (fichiers identiques déjà présents)."; exit 0 ;;
    *) exit 1 ;;
esac

SID="$(printf '%s' "$RESP" | sed -E 's/.*"sessionId":"([^"]+)".*/\1/')"
FAIL=0 i=0
for f in "$@"; do
    i=$((i + 1))
    TOKEN="$(printf '%s' "$RESP" | sed -nE "s/.*\"f${i}\":\"([^\"]+)\".*/\1/p")"
    if [ -z "$TOKEN" ]; then
        echo "f${i} $(basename "$f") : refusé par les règles de la destination"
        FAIL=1
        continue
    fi
    C="$("${CURL[@]}" -o /dev/null -w '%{http_code}' -X POST \
        "${BASE}/upload?sessionId=${SID}&fileId=f${i}&token=${TOKEN}" --data-binary "@${f}")"
    echo "f${i} $(basename "$f") : HTTP ${C}"
    [ "$C" = "200" ] || FAIL=1
done
exit "$FAIL"
