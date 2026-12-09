#!/usr/bin/env bash
#
# Builds LaraJobs Client: checks the code, then builds the app and its installer for this
# computer. The checks are the ones CI runs in the dentist-accounting project.
#
#   ./build.sh                 checks, then a release build (app + installer for this OS)
#   ./build.sh --fast          skip the checks, just build
#   ./build.sh --check         run the checks only, build nothing
#   ./build.sh --debug         faster, unoptimized build (to try out bundling)
#   ./build.sh -- --no-bundle  anything after `--` goes to `pnpm tauri build`
#
# Needs Node 24 (the folder's .nvmrc: `nvm use`), pnpm 12, and Rust stable. See README.md.

set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

CHECKS=1
BUILD=1
DEBUG=0
TAURI_ARGS=()

while [ $# -gt 0 ]; do
  case "$1" in
    --fast) CHECKS=0 ;;
    --check) BUILD=0 ;;
    --debug) DEBUG=1 ;;
    -h|--help) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    --) shift; TAURI_ARGS=("$@"); break ;;
    *) echo "build.sh: unknown option $1 (try --help)" >&2; exit 2 ;;
  esac
  shift
done

step() { printf '\n\033[1m==> %s\033[0m\n' "$*"; }
fail() { printf '\nbuild.sh: %s\n' "$*" >&2; exit 1; }

node_major() { node -p 'process.versions.node.split(".")[0]' 2>/dev/null || echo 0; }

step "Checking the tools"

# Node 24, as pinned in .nvmrc. Switch with nvm when it's there and the shell is on another version.
if [ "$(node_major)" -lt 24 ] && [ -s "${NVM_DIR:-$HOME/.nvm}/nvm.sh" ]; then
  # shellcheck disable=SC1091
  . "${NVM_DIR:-$HOME/.nvm}/nvm.sh"
  nvm use >/dev/null 2>&1 || nvm install >/dev/null
fi
[ "$(node_major)" -ge 24 ] || fail "Node 24 or newer is needed (found $(node -v 2>/dev/null || echo none)). Run: nvm install && nvm use"
command -v pnpm >/dev/null || fail "pnpm is missing. Install it with: npm install --global pnpm@12.16.1"
# The lockfile is written by pnpm 12; anything before 9 can't read it.
PNPM_MAJOR=$(pnpm -v | cut -d. -f1)
[ "$PNPM_MAJOR" -ge 9 ] 2>/dev/null || fail "pnpm $(pnpm -v) is too old for this project's lockfile (needs 9 or newer; 12.16.1 is what it was made with). Run: npm install --global pnpm@12.16.1  (or: corepack enable && corepack prepare pnpm@12.16.1 --activate)"
command -v cargo >/dev/null || fail "Rust is missing. Install it from https://rustup.rs, then run: rustup update stable"
echo "node $(node -v), pnpm $(pnpm -v), $(cargo --version)"

step "Installing frontend packages"
if [ -f pnpm-lock.yaml ]; then
  pnpm install --frozen-lockfile
else
  pnpm install
fi

# Cargo.lock is created by the first Rust build; once it's there, builds must match it.
LOCKED=()
[ -f src-tauri/Cargo.lock ] && LOCKED=(--locked)

if [ "$CHECKS" -eq 1 ]; then
  step "Checking the frontend (svelte-check)"
  pnpm check

  step "Building the frontend"
  pnpm build

  step "Rust format"
  (cd src-tauri && cargo fmt --check) || fail "Rust isn't formatted. Run: (cd src-tauri && cargo fmt)"

  step "Rust lint (clippy)"
  (cd src-tauri && cargo clippy ${LOCKED[@]+"${LOCKED[@]}"} --all-targets -- -D warnings)

  step "Rust tests"
  (cd src-tauri && cargo test ${LOCKED[@]+"${LOCKED[@]}"} --lib)
fi

if [ "$BUILD" -eq 1 ]; then
  step "Building the app"
  ARGS=()
  [ "$DEBUG" -eq 1 ] && ARGS+=(--debug)
  # `tauri build` runs `pnpm build` itself (beforeBuildCommand).
  pnpm tauri build ${ARGS[@]+"${ARGS[@]}"} ${TAURI_ARGS[@]+"${TAURI_ARGS[@]}"}

  PROFILE=release
  [ "$DEBUG" -eq 1 ] && PROFILE=debug
  TARGET="${CARGO_TARGET_DIR:-src-tauri/target}"
  step "Done"
  echo "Installers and app bundles: $TARGET/$PROFILE/bundle/"
  find "$TARGET/$PROFILE/bundle" -maxdepth 2 \( -name '*.app' -o -name '*.dmg' -o -name '*.exe' -o -name '*.msi' -o -name '*.deb' -o -name '*.AppImage' -o -name '*.rpm' \) 2>/dev/null | sed 's/^/  /' || true
else
  step "Checks passed"
fi
