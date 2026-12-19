#!/usr/bin/env bash
# Builds a Synology package (SPK) from an already compiled Linux binary.
#
#   scripts/build-spk.sh --arch armv7 --dsm 7 --bin path/to/localsendnas \
#       --version 1.2.3 [--repo owner/name] [--out dist] [--release-tool path/to/lsn-release]
#
# --arch : armv7 | aarch64 | x86_64   (family of the binary)
# --dsm  : 7 (DSM 7.x) | 6 (DSM 6.2)
# Output : <out>/LocalSendNAS-<arch>-<version>-dsm<N>.spk
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARCH="" DSM="" BIN="" VERSION="" REPO="${LSN_REPO:-}" OUT="${ROOT}/dist" TOOL=""

while [ $# -gt 0 ]; do
    case "$1" in
        --arch) ARCH="$2"; shift 2 ;;
        --dsm) DSM="$2"; shift 2 ;;
        --bin) BIN="$2"; shift 2 ;;
        --version) VERSION="${2#v}"; shift 2 ;;
        --repo) REPO="$2"; shift 2 ;;
        --out) OUT="$2"; shift 2 ;;
        --release-tool) TOOL="$2"; shift 2 ;;
        -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
        *) echo "option inconnue : $1" >&2; exit 2 ;;
    esac
done

die() { echo "build-spk: $*" >&2; exit 1; }
[ -n "$ARCH" ] && [ -n "$DSM" ] && [ -n "$BIN" ] && [ -n "$VERSION" ] || die "--arch, --dsm, --bin et --version sont requis"
case "$ARCH" in armv7|aarch64|x86_64) ;; *) die "architecture inconnue : $ARCH" ;; esac
case "$DSM" in 6|7) ;; *) die "--dsm doit valoir 6 ou 7" ;; esac
[ -f "$BIN" ] || die "binaire introuvable : $BIN"

if [ -z "$TOOL" ]; then
    for c in "$ROOT/backend/target/release/lsn-release" "$ROOT/backend/target/release/lsn-release.exe" \
             "$ROOT/backend/target/debug/lsn-release" "$ROOT/backend/target/debug/lsn-release.exe"; do
        if [ -x "$c" ]; then TOOL="$c"; break; fi
    done
fi
[ -n "$TOOL" ] || die "lsn-release introuvable (cargo build --release --bin lsn-release)"

# Refuse a binary built for another CPU (ELF header check, no 'file' needed).
elf_machine() { od -An -tx1 -j18 -N2 "$1" | tr -d ' \n'; }
case "$ARCH" in
    armv7) WANT="2800" ;;   # EM_ARM
    aarch64) WANT="b700" ;; # EM_AARCH64
    x86_64) WANT="3e00" ;;  # EM_X86_64
esac
[ "$(od -An -c -N4 "$BIN" | tr -d ' \n')" = "177ELF" ] || die "$BIN n'est pas un binaire Linux (ELF)"
[ "$(elf_machine "$BIN")" = "$WANT" ] || die "$BIN n'est pas compilé pour $ARCH"

BUILD="$("$TOOL" build-number "$VERSION" | tr -d '\r')"
PLATFORMS="$("$TOOL" platforms "$ARCH" "dsm$DSM" | tr -d '\r')"
BASEVER="${VERSION%%-*}"
BETA="no"; [ "$BASEVER" != "$VERSION" ] && BETA="yes"
NAME="LocalSendNAS-${ARCH}-${VERSION}-dsm${DSM}.spk"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
PKG="$WORK/package" SPK="$WORK/spk"
mkdir -p "$PKG/bin" "$PKG/app" "$PKG/ui/images" "$SPK/scripts" "$SPK/conf" "$SPK/WIZARD_UIFILES"

# --- package.tgz (extracted to /var/packages/localsendnas/target) ---
cp "$BIN" "$PKG/bin/localsendnas"
cp "$ROOT/packaging/synology/app/localsendnas.sc" "$PKG/app/"
cp "$ROOT/packaging/synology/ui/config" "$PKG/ui/"
cp "$ROOT/packaging/synology/ui/images/"*.png "$PKG/ui/images/"
cp "$ROOT/LICENSE" "$PKG/LICENSE"

# Deterministic owner/modes whatever the build machine (Windows, Linux).
TAROPTS=()
if tar --version 2>/dev/null | grep -q GNU; then
    TAROPTS=(--owner=0 --group=0 --numeric-owner --format=gnu)
    tar_files() { local mode="$1" out="$2" dir="$3"; shift 3; tar "${TAROPTS[@]}" --mode="$mode" -C "$dir" -rf "$out" "$@"; }
else
    TAROPTS=(--uid 0 --gid 0 --format=ustar)
    tar_files() { local mode="$1" out="$2" dir="$3"; shift 3
        local tmp; tmp="$(mktemp -d)"; cp -R "$dir/." "$tmp/"
        (cd "$tmp" && chmod -R "$mode" "$@" && tar "${TAROPTS[@]}" -rf "$out" "$@"); rm -rf "$tmp"; }
fi

rm -f "$WORK/package.tar"
tar_files 0755 "$WORK/package.tar" "$PKG" bin
tar_files u=rwX,go=rX "$WORK/package.tar" "$PKG" app ui LICENSE
gzip -9n -c "$WORK/package.tar" > "$SPK/package.tgz"

# --- control files ---
cp "$ROOT/packaging/synology/scripts/"* "$SPK/scripts/"
cp "$ROOT/packaging/dsm$DSM/conf/"* "$SPK/conf/"
cp "$ROOT/packaging/synology/WIZARD_UIFILES/"* "$SPK/WIZARD_UIFILES/"
if [ "$DSM" = 7 ]; then
    cp "$ROOT/packaging/synology/PACKAGE_ICON_64.PNG" "$SPK/PACKAGE_ICON.PNG"
else
    cp "$ROOT/packaging/synology/PACKAGE_ICON_72.PNG" "$SPK/PACKAGE_ICON.PNG"
fi
cp "$ROOT/packaging/synology/PACKAGE_ICON_256.PNG" "$SPK/PACKAGE_ICON_256.PNG"
cp "$ROOT/LICENSE" "$SPK/LICENSE"

EXTRACT_KB=$(( ( $(stat -c %s "$BIN" 2>/dev/null || wc -c < "$BIN") + 1048575 ) / 1024 ))
MD5="$(md5sum "$SPK/package.tgz" | cut -d' ' -f1)"
{
    echo "package=\"localsendnas\""
    echo "version=\"${BASEVER}-${BUILD}\""
    echo "displayname=\"LocalSendNAS\""
    echo "description=\"Turns the NAS into a permanent LocalSend receiver: receive photos, videos and files from the official LocalSend apps (iOS, Android, Windows, macOS, Linux) on your local network, without Docker.\""
    echo "description_fre=\"Fait du NAS un récepteur LocalSend permanent : recevez photos, vidéos et fichiers depuis les applications LocalSend officielles (iOS, Android, Windows, macOS, Linux) sur le réseau local, sans Docker.\""
    echo "maintainer=\"Solutions ANRS\""
    if [ -n "$REPO" ]; then
        echo "maintainer_url=\"https://github.com/${REPO}\""
        echo "support_url=\"https://github.com/${REPO}/issues\""
        echo "helpurl=\"https://github.com/${REPO}#readme\""
    fi
    echo "arch=\"${PLATFORMS}\""
    if [ "$DSM" = 7 ]; then
        echo "os_min_ver=\"7.0-40000\""
        echo "ctl_stop=\"yes\""
    else
        echo "os_min_ver=\"6.2-23739\""
        echo "os_max_ver=\"7.0-40000\""
        echo "startable=\"yes\""
        echo "firmware=\"6.2-23739\""
    fi
    echo "dsmuidir=\"ui\""
    echo "dsmappname=\"SYNO.SDS._ThirdParty.App.localsendnas\""
    echo "adminprotocol=\"http\""
    echo "adminport=\"53380\""
    echo "adminurl=\"/\""
    echo "thirdparty=\"yes\""
    echo "silent_upgrade=\"yes\""
    echo "precheckstartstop=\"yes\""
    echo "beta=\"${BETA}\""
    echo "extractsize=\"${EXTRACT_KB}\""
    echo "checksum=\"${MD5}\""
    echo "create_time=\"$(date -u +%Y%m%d-%H:%M:%S)\""
} > "$SPK/INFO"

# --- SPK (plain tar) ---
mkdir -p "$OUT"
rm -f "$OUT/$NAME" "$WORK/spk.tar"
tar_files u=rwX,go=rX "$WORK/spk.tar" "$SPK" INFO package.tgz conf WIZARD_UIFILES PACKAGE_ICON.PNG PACKAGE_ICON_256.PNG LICENSE
tar_files 0755 "$WORK/spk.tar" "$SPK" scripts
mv "$WORK/spk.tar" "$OUT/$NAME"
echo "$OUT/$NAME"
