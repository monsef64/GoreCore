#!/usr/bin/env bash
# GoreCore build wrapper (Rust/cargo).
#   ./build.sh              cargo test + release build -> ./gorecore
#   ./build.sh --dev        debug build -> ./gorecore-dev
#   ./build.sh --run        build (after tests) and launch the window
#   ./build.sh -o OUT       copy the binary to OUT instead of ./gorecore
#   ./build.sh --skip-tests skip `cargo test`
set -euo pipefail
cd "$(dirname "$0")"

MODE=release
OUT=
RUN=0
SKIP_TESTS=0
while [ $# -gt 0 ]; do
  case "$1" in
    --dev) MODE=debug ;;
    --release) MODE=release ;;
    --run) RUN=1 ;;
    --skip-tests) SKIP_TESTS=1 ;;
    -o)
      shift
      if [ $# -lt 1 ]; then echo "error: -o needs an output path" >&2; exit 2; fi
      OUT="$1"
      ;;
    -h|--help) sed -n '2,7p' "$0"; exit 0 ;;
    *) echo "error: unknown option '$1' (try --help)" >&2; exit 2 ;;
  esac
  shift
done

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo not found. Install Rust via rustup:" >&2
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh" >&2
  exit 1
fi

if [ "$SKIP_TESTS" -eq 0 ]; then
  echo "==> Running unit tests (cargo test)"
  cargo test
fi

if [ "$RUN" -eq 1 ]; then
  echo "==> Running GoreCore ($MODE)"
  if [ "$MODE" = release ]; then cargo run --release; else cargo run; fi
  exit 0
fi

echo "==> Building GoreCore ($MODE)"
if [ "$MODE" = release ]; then cargo build --release; else cargo build; fi

BIN="target/$MODE/gorecore"
if [ -z "$OUT" ]; then
  if [ "$MODE" = release ]; then OUT="./gorecore"; else OUT="./gorecore-dev"; fi
fi
cp "$BIN" "$OUT"
echo "==> Built $OUT"
