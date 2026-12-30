#!/usr/bin/env bash
# Gore Core — build script.
#
# Builds the native Blood window (gorecore.main): a 32x32 grid at height 0
# with a cube resting on it. The project pins Blood 0.0.28 (see package.blood).
#
# Usage:
#   ./build.sh                 run tests, then an optimized build -> ./gorecore
#   ./build.sh --dev           debug build -> ./gorecore-dev
#   ./build.sh --run           build, then launch the window
#   ./build.sh --skip-tests    skip `blood test`
#   ./build.sh -o PATH         choose the output binary path
#   ./build.sh --install-deps  (Linux) apt-install Clang + ui dev libraries
#   ./build.sh --no-install    never download Blood; fail if it is missing
#   ./build.sh --offline       pass --offline to blood pkg/test/build
#   ./build.sh --install-wgpu  download wgpu-native v29 into /usr/local (Linux renderer, sudo)
#   ./build.sh --help
set -euo pipefail

cd "$(dirname "$0")"

MODE="release"
OUT=""
OUT_SET=0
RUN_AFTER=0
SKIP_TESTS=0
NO_INSTALL=0
INSTALL_DEPS=0
OFFLINE=0
INSTALL_WGPU=0

usage() {
    cat <<'EOF'
Gore Core build script

  ./build.sh                 tests + optimized build -> ./gorecore
  ./build.sh --dev           debug build -> ./gorecore-dev
  ./build.sh --release       optimized build (default)
  ./build.sh --run           build, then launch the window
  ./build.sh --skip-tests    skip `blood test`
  ./build.sh -o PATH         output binary path (default: gorecore / gorecore-dev)
  ./build.sh --install-deps  Linux only: apt install Clang 19 + ui dev libraries
  ./build.sh --no-install    fail instead of downloading Blood if it is missing
  ./build.sh --offline       pass --offline to blood pkg lock / test / build
  ./build.sh --install-wgpu  download wgpu-native v29 into /usr/local (Linux, needs sudo)
  -h, --help                 show this help

If `blood` is not installed, the official installer is fetched
(curl -fsSL https://blood-lang.org/install.sh | sh) unless --no-install is given.
The pinned toolchain (0.0.28, see package.blood) is downloaded automatically
(BLOOD_TOOLCHAIN_AUTO=1) when needed.
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --dev) MODE="dev" ;;
        --release) MODE="release" ;;
        --run) RUN_AFTER=1 ;;
        --skip-tests) SKIP_TESTS=1 ;;
        --no-install) NO_INSTALL=1 ;;
        --install-deps) INSTALL_DEPS=1 ;;
        --offline) OFFLINE=1 ;;
        --install-wgpu) INSTALL_WGPU=1 ;;
        -o|--output)
            [ $# -ge 2 ] || { echo "error: -o/--output needs a path" >&2; exit 2; }
            OUT="$2"; OUT_SET=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "error: unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

if [ "$OUT_SET" = 0 ]; then
    if [ "$MODE" = "dev" ]; then OUT="gorecore-dev"; else OUT="gorecore"; fi
fi
MODE_FLAG="--$MODE"

export PATH="$HOME/.blood/bin:$PATH"
export BLOOD_TOOLCHAIN_AUTO="${BLOOD_TOOLCHAIN_AUTO:-1}"

log()  { printf '\n==> %s\n' "$*"; }
warn() { printf 'warning: %s\n' "$*" >&2; }
die()  { printf 'error: %s\n' "$*" >&2; exit 1; }

ensure_blood() {
    if command -v blood >/dev/null 2>&1; then
        return 0
    fi
    if [ "$NO_INSTALL" = 1 ]; then
        die "blood not found on PATH and --no-install was given. Install it with:
  curl -fsSL https://blood-lang.org/install.sh | sh
  export PATH=\"\$HOME/.blood/bin:\$PATH\""
    fi
    command -v curl >/dev/null 2>&1 \
        || die "blood not found and curl is missing. Install Blood manually: https://blood-lang.org/install.sh"
    log "blood not found — installing with the official installer"
    curl -fsSL https://blood-lang.org/install.sh | sh \
        || die "Blood installer failed (network?). Install manually: curl -fsSL https://blood-lang.org/install.sh | sh"
    export PATH="$HOME/.blood/bin:$PATH"
    hash -r 2>/dev/null || true
    command -v blood >/dev/null 2>&1 \
        || die "installer ran but 'blood' is still not on PATH. Add it with: export PATH=\"\$HOME/.blood/bin:\$PATH\""
}

install_linux_deps() {
    if ! command -v apt-get >/dev/null 2>&1; then
        warn "--install-deps: apt-get not found; install the packages for your distro manually (see README)"
        return 0
    fi
    local sudo=""
    [ "$(id -u)" != "0" ] && sudo="sudo"
    log "Installing Linux build dependencies with apt"
    $sudo apt-get update
    if ! $sudo apt-get install -y clang-19; then
        warn "clang-19 package not available here; falling back to the default clang package"
        $sudo apt-get install -y clang
    fi
    $sudo apt-get install -y libwayland-dev libxkbcommon-dev libxcb1-dev \
        libxcb-randr0-dev libfreetype-dev libharfbuzz-dev libfontconfig1-dev \
        libdbus-1-dev libvulkan1 mesa-vulkan-drivers
}


wgpu_found() {
    [ -e "$1/include/webgpu/webgpu.h" ] && [ -e "$1/include/webgpu/wgpu.h" ] \
        && [ -e "$1/lib/libwgpu_native.so" ]
}

install_wgpu() {
    local arch asset tmp src d
    case "$(uname -m)" in
        x86_64) asset="wgpu-linux-x86_64-release.zip" ;;
        aarch64|arm64) asset="wgpu-linux-aarch64-release.zip" ;;
        *) die "no wgpu-native v29 asset for architecture $(uname -m); install manually from https://github.com/gfx-rs/wgpu-native/releases/tag/v29.0.1.1" ;;
    esac
    command -v curl >/dev/null 2>&1 || die "--install-wgpu needs curl"
    command -v unzip >/dev/null 2>&1 || die "--install-wgpu needs unzip (sudo apt install unzip)"
    tmp="$(mktemp -d)"
    log "Downloading wgpu-native v29.0.1.1 ($asset)"
    curl -fL "https://github.com/gfx-rs/wgpu-native/releases/download/v29.0.1.1/$asset" -o "$tmp/wgpu.zip" \
        || die "wgpu-native download failed"
    unzip -q "$tmp/wgpu.zip" -d "$tmp/unpacked" || die "wgpu-native unzip failed"
    src=""
    if wgpu_found "$tmp/unpacked"; then
        src="$tmp/unpacked"
    else
        for d in "$tmp"/unpacked/*/; do
            [ -d "$d" ] || continue
            if wgpu_found "${d%/}"; then src="${d%/}"; break; fi
        done
    fi
    [ -n "$src" ] || die "wgpu-native archive layout unexpected (no include/webgpu + lib/libwgpu_native.so)"
    local prefix="${WGPU_INSTALL_PREFIX:-/usr/local}"
    local sudo=""
    [ "$(id -u)" != "0" ] && [ "$prefix" = "/usr/local" ] && sudo="sudo"
    $sudo mkdir -p "$prefix"
    $sudo cp -r "$src"/. "$prefix"/
    rm -rf "$tmp"
    log "Installed wgpu-native v29 to $prefix"
}

# The ui Linux host renders through wgpu-native v29 (webgpu.h/wgpu.h +
# libwgpu_native.so). It must live under /usr/local: the ui package passes
# -I/usr/local/include -L/usr/local/lib, and Blood confines fetched-package
# native compiles to the package root + system header roots (/usr/include,
# /usr/local/include) -- a $HOME prefix via a BLOOD_CC wrapper is refused
# with 'outside package root'.
setup_wgpu() {
    local prefix="${WGPU_INSTALL_PREFIX:-/usr/local}"
    if wgpu_found "$prefix"; then
        return 0
    fi
    if [ "$INSTALL_WGPU" = 1 ]; then
        install_wgpu
        return 0
    fi
    if wgpu_found "$HOME/.local/wgpu-native"; then
        warn "wgpu-native v29 found in ~/.local/wgpu-native, but Blood confines fetched-package (ui) native compiles to the package root + system header roots (/usr/include, /usr/local/include) -- a ~/.local prefix is refused ('outside package root'). Move it into /usr/local: sudo cp -r ~/.local/wgpu-native/. /usr/local/  (or ./build.sh --install-wgpu)."
        return 0
    fi
    warn "wgpu-native v29 not found in /usr/local. The build can still succeed, but opening the window needs the renderer (ui.run returns 2). Fix: ./build.sh --install-wgpu"
}

check_platform() {
    case "$(uname -s)" in
        Linux*)
            [ "$INSTALL_DEPS" = 1 ] && install_linux_deps
            setup_wgpu
            local tool="${BLOOD_CC:-clang}"
            command -v "$tool" >/dev/null 2>&1 \
                || die "Clang 19+ not found (looked for '$tool'). The ui window needs it on Linux. Try: ./build.sh --install-deps  (or point BLOOD_CC at a Clang 19+ wrapper)"
            local ver major
            ver="$($tool --version 2>/dev/null | head -n 1)"
            major="$(printf '%s' "$ver" | sed -n 's/.*[Cc]lang version \([0-9][0-9]*\).*/\1/p')"
            if [ -n "$major" ] && [ "$major" -lt 19 ]; then
                die "Clang $major is too old for pkg/ui on Linux (need 19+): $ver — install Clang 19+ or set BLOOD_CC to a Clang 19+ wrapper"
            fi
            # The ui Linux host compiles only the pieces whose headers exist
            # (__has_include): without Wayland/XCB/xkbcommon/FreeType/HarfBuzz/
            # Fontconfig headers it builds 'headless-only' and the window host
            # is unavailable at runtime, even though the build succeeds.
            local missing=""
            [ -e /usr/include/wayland-client.h ] || missing="$missing libwayland-dev"
            [ -e /usr/include/xkbcommon/xkbcommon.h ] || missing="$missing libxkbcommon-dev"
            [ -e /usr/include/xcb/xcb.h ] || missing="$missing libxcb1-dev"
            [ -e /usr/include/xcb/randr.h ] || missing="$missing libxcb-randr0-dev"
            [ -e /usr/include/fontconfig/fontconfig.h ] || missing="$missing libfontconfig1-dev"
            [ -e /usr/include/freetype2/ft2build.h ] || missing="$missing libfreetype-dev"
            [ -e /usr/include/harfbuzz/hb.h ] || missing="$missing libharfbuzz-dev"
            if [ -n "$missing" ]; then
                warn "ui Linux dev headers missing:$missing — without them the build is headless-only ('native window host unavailable'). Fix: sudo apt install$missing (or ./build.sh --install-deps), then rebuild."
            fi
            ;;
        Darwin)
            command -v clang >/dev/null 2>&1 \
                || die "Clang not found — install Xcode Command Line Tools 16.3+: xcode-select --install"
            ;;
        MINGW*|MSYS*|CYGWIN*)
            warn "Windows support is experimental; this script assumes a POSIX shell."
            ;;
    esac
}

ensure_blood
check_platform

log "Blood: $(blood --version 2>/dev/null | head -n 1 || echo unknown)"

OFFLINE_FLAG=()
[ "$OFFLINE" = 1 ] && OFFLINE_FLAG=(--offline)

# A fresh clone has no package.lock; blood test/build refuse external deps
# ('ui') until `blood pkg lock` resolves them. Always lock first (idempotent).
log "Locking package dependencies (blood pkg lock${OFFLINE_FLAG[*]:+ ${OFFLINE_FLAG[*]}})"
blood pkg lock "${OFFLINE_FLAG[@]}"

if [ "$SKIP_TESTS" = 0 ]; then
    log "Running tests (blood test $MODE_FLAG)"
    blood test "$MODE_FLAG" "${OFFLINE_FLAG[@]}"
fi

log "Building gorecore.main.main ($MODE) -> $OUT"
blood build gorecore.main.main "$MODE_FLAG" -o "$OUT" "${OFFLINE_FLAG[@]}"
chmod +x "$OUT" 2>/dev/null || true

log "Built $OUT ($(du -h "$OUT" 2>/dev/null | cut -f1))"
case "$OUT" in
    /*) echo "Run it with:  $OUT" ;;
    *)  echo "Run it with:  ./$OUT" ;;
esac

if [ "$RUN_AFTER" = 1 ]; then
    case "$OUT" in
        /*) exec "$OUT" ;;
        *)  exec "./$OUT" ;;
    esac
fi
