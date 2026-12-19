#!/usr/bin/env bash
# Builds the release binaries and the Synology packages locally (Linux, macOS
# or Git Bash on Windows). Needs: Node.js, Rust (rustup), Zig and cargo-zigbuild.
#
#   scripts/build.sh                 # every architecture, DSM 7 and DSM 6.2
#   scripts/build.sh armv7           # only ARMv7 (DS216, DS218j...)
#   scripts/build.sh armv7 x86_64
#
# Output: dist/LocalSendNAS-<arch>-<version>-dsm<N>.spk
# The release published on GitHub is built by .github/workflows/release.yml;
# this script is for testing a package on your own NAS before tagging.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARCHES=("$@")
[ ${#ARCHES[@]} -eq 0 ] && ARCHES=(armv7 aarch64 x86_64)

target_of() {
    case "$1" in
        armv7) echo armv7-unknown-linux-musleabihf ;;
        aarch64) echo aarch64-unknown-linux-musl ;;
        x86_64) echo x86_64-unknown-linux-musl ;;
        *) echo "architecture inconnue : $1" >&2; exit 2 ;;
    esac
}

command -v cargo-zigbuild >/dev/null || { echo "cargo-zigbuild manquant : cargo install cargo-zigbuild" >&2; exit 1; }
command -v zig >/dev/null || { echo "zig manquant : https://ziglang.org/download/" >&2; exit 1; }
[ -s "$ROOT/keys/update-signing.pub" ] || echo "ATTENTION : keys/update-signing.pub absent, les mises à jour automatiques seront désactivées dans ce paquet." >&2

VERSION=$(grep -m1 '^version' "$ROOT/backend/Cargo.toml" | cut -d'"' -f2)
REPO="${LSN_REPO:-$(git -C "$ROOT" remote get-url origin 2>/dev/null | sed -E 's#(git@github.com:|https://github.com/)##; s#\.git$##' || true)}"

(cd "$ROOT/frontend" && npm ci && npm run build)
(cd "$ROOT/backend" && cargo build --release --bin lsn-release)
TOOL="$ROOT/backend/target/release/lsn-release"
[ -x "$TOOL" ] || TOOL="$TOOL.exe"

for arch in "${ARCHES[@]}"; do
    target=$(target_of "$arch")
    rustup target add "$target" >/dev/null
    (cd "$ROOT/backend" && LSN_BUILD_ARCH="$arch" LSN_DEFAULT_REPO="$REPO" cargo zigbuild --release --bin localsendnas --target "$target")
    for dsm in 7 6; do
        bash "$ROOT/scripts/build-spk.sh" --arch "$arch" --dsm "$dsm" --version "$VERSION" --repo "$REPO" \
            --bin "$ROOT/backend/target/$target/release/localsendnas" --release-tool "$TOOL" --out "$ROOT/dist"
    done
done
ls -l "$ROOT/dist"
