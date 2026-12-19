#!/usr/bin/env bash
# Development mode on Linux/macOS: backend (demonstration mode) + Vite dev server.
#   scripts/dev.sh [dev-dir]
# Web interface with hot reload: http://localhost:5173
# Backend alone (built interface): http://localhost:53380
#
# Demonstration mode simulates the NAS information (model, DSM, volumes) and
# keeps everything under .dev/ — LocalSend transfers are REAL: phones on the
# same network can send files to it.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEV="${1:-$ROOT/.dev}"
mkdir -p "$DEV/nas/volume1" "$DEV/nas/volume2" "$DEV/data"

(cd "$ROOT/frontend" && { [ -d node_modules ] || npm install; } && { [ -f dist/index.html ] || npm run build; })
cargo build --manifest-path "$ROOT/backend/Cargo.toml"

"$ROOT/backend/target/debug/localsendnas" run --demo "$DEV/nas" --data "$DEV/data" --verbose &
BACKEND=$!
trap 'kill $BACKEND 2>/dev/null || true' EXIT INT TERM
cd "$ROOT/frontend" && npm run dev
