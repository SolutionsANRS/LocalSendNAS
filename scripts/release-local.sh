#!/usr/bin/env bash
# Publishes a version from this computer, without GitHub Actions: builds the 6
# SPK packages, signs the manifest with the local private key
# (.secrets/update-signing.key, never uploaded) and creates the GitHub release.
# Needs: Node.js, Rust, Zig, cargo-zigbuild, GitHub CLI logged in (gh auth login).
#
#   scripts/release-local.sh            # version taken from backend/Cargo.toml
#
# The version must have its section in CHANGELOG.md and match package.json.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
GH="$(command -v gh || echo "/c/Program Files/GitHub CLI/gh.exe")"
KEY="$ROOT/.secrets/update-signing.key"
VERSION=$(grep -m1 '^version' backend/Cargo.toml | cut -d'"' -f2)
NPM=$(node -p "require('./frontend/package.json').version")
REPO=$("$GH" repo view --json nameWithOwner --jq .nameWithOwner)

[ "$VERSION" = "$NPM" ] || { echo "Cargo.toml ($VERSION) et package.json ($NPM) diffèrent" >&2; exit 1; }
grep -q "^## \[$VERSION\]" CHANGELOG.md || { echo "CHANGELOG.md n'a pas de section [$VERSION]" >&2; exit 1; }
[ -s "$KEY" ] || { echo "Clé privée absente : $KEY" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "Des modifications ne sont pas commitées." >&2; exit 1; }
if "$GH" release view "v$VERSION" >/dev/null 2>&1; then echo "La version v$VERSION existe déjà." >&2; exit 1; fi

echo "== LocalSendNAS $VERSION -> $REPO"
(cd frontend && npm ci && npm test && npm run build)
(cd backend && cargo test --release)
(cd backend && cargo build --release --bin lsn-release)
TOOL="$ROOT/backend/target/release/lsn-release"; [ -x "$TOOL" ] || TOOL="$TOOL.exe"

DIST="$ROOT/dist/v$VERSION"
rm -rf "$DIST"; mkdir -p "$DIST"
for pair in armv7:armv7-unknown-linux-musleabihf aarch64:aarch64-unknown-linux-musl x86_64:x86_64-unknown-linux-musl; do
    arch="${pair%%:*}" target="${pair#*:}"
    (cd backend && LSN_BUILD_ARCH="$arch" LSN_DEFAULT_REPO="$REPO" cargo zigbuild --release --bin localsendnas --target "$target")
    for dsm in 7 6; do
        bash scripts/build-spk.sh --arch "$arch" --dsm "$dsm" --version "$VERSION" --repo "$REPO" \
            --bin "backend/target/$target/release/localsendnas" --release-tool "$TOOL" --out "$DIST"
    done
done

awk -v v="$VERSION" '$0 ~ "^## \\[" v "\\]" {p=1; next} /^## \[/ {p=0} p' CHANGELOG.md > "$DIST/notes.md"
"$TOOL" manifest --version "$VERSION" --repo "$REPO" --dir "$DIST" --notes "$DIST/notes.md" > "$DIST/manifest.json"
"$TOOL" sign "$DIST/manifest.json" --key-file "$KEY" > "$DIST/manifest.json.sig"
"$TOOL" verify "$DIST/manifest.json" "$DIST/manifest.json.sig" keys/update-signing.pub
# Same packages without the version in the name: permanent "latest" download
# links (README, tutorial). Not listed in the manifest.
for f in "$DIST"/LocalSendNAS-*-"$VERSION"-dsm*.spk; do cp "$f" "${f/-$VERSION-/-}"; done
(cd "$DIST" && sha256sum *.spk manifest.json > SHA256SUMS)
bash scripts/release-notes.sh "$VERSION" "$REPO" > "$DIST/release-notes.md"

PRE=""; case "$VERSION" in *-*) PRE="--prerelease" ;; esac
"$GH" release create "v$VERSION" "$DIST"/*.spk "$DIST/manifest.json" "$DIST/manifest.json.sig" "$DIST/SHA256SUMS" \
    --title "LocalSendNAS $VERSION" --notes-file "$DIST/release-notes.md" --target "$(git rev-parse HEAD)" $PRE
echo "Publié : https://github.com/$REPO/releases/tag/v$VERSION"
