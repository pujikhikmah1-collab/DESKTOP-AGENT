#!/usr/bin/env bash
# Flowork OS - build and install the React/Tauri application search launcher.
set -euo pipefail

APP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${APP_DIR}/../../.." && pwd)"
INSTALL_DIR="${FLOWORK_APP_INSTALL_DIR:-/opt/floworkos/apps/flowork-search}"

deno task --cwd "${REPO_ROOT}" build
cargo build --manifest-path "${APP_DIR}/Cargo.toml" --release --features custom-protocol
install -Dm755 \
    "${APP_DIR}/target/release/flowork-search" \
    "${INSTALL_DIR}/bin/flowork-search"
