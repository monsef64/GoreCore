# GoreCore

FPS game engine written in **Rust** for **Linux** (native Vulkan via
wgpu + winit — no web/wasm target). Y-up world:
height 0 is the XZ ground plane.

> GoreCore began as a Blood prototype and was ported to Rust on
> 2026-12-30 — see `changes.txt` for the full history. The Blood-era
> ecosystem research is kept in `docs/TECH_STACK.md` (marked superseded).

## The window: height-0 grid + cube

A native Rust window showing a **32×32 grid on the height-0 plane** with a
**2×2×2 cube resting at the origin** — a freecam (WASD + pointer-lock
mouse-look), red/teal centre axes, and a Lambert-shaded cube you can spin.
Rendering is GPU-driven (wgpu): the grid is a line list and the cube is
depth-tested triangles, so hardware clipping and the depth buffer replaced
the Blood version's CPU software painter entirely.

| File | What it is |
|---|---|
| `src/main.rs` | Window + input + wgpu renderer (winit `ApplicationHandler`, real pointer lock) |
| `src/render.rs` | Freecam (`yaw`/`pitch`), view/projection matrices, Lambert shading, vertex building (66 grid segments, 12 cube triangles) |
| `src/scene.rs` | The scene: 32×32 grid definition (`GROUND_Y = 0.0`), cube geometry, sRGB colours |
| `src/math3.rs` | Y-up `Vec3` math + column-major `Mat4` |
| `Cargo.toml` | Package manifest (wgpu 22, winit 0.30, pollster, bytemuck) |
| `build.sh` | cargo wrapper: test + build, `--dev` / `--run` / `-o` |

### Run it

**Linux only.** Requirements: a Rust stable toolchain (via
[rustup](https://rustup.rs)) and a GPU with a Vulkan driver (Mesa on
Linux Mint works). The old wgpu-native/Clang setup from the Blood era
is no longer needed.

```sh
./build.sh                # cargo test + release build -> ./gorecore
./build.sh --run          # build and launch the window
./build.sh --dev          # debug build -> ./gorecore-dev
```

Or directly:

```sh
cargo run --release       # opens the Gore Core window
cargo test                # 17 unit tests (math, scene, camera, shading)
```

Freecam controls: **click window** to capture the mouse (real OS pointer
lock) · **WASD** fly · **Q/E** down/up · **Esc** release capture (again to
quit) · **arrow keys** also look · **wheel** fly speed ·
**Space** spin cube on/off · **R** reset camera.

## Engine stack

- Rust 2021 + [wgpu](https://github.com/gfx-rs/wgpu) 22 (Linux native,
  Vulkan backend only) +
  [winit](https://github.com/rust-windowing/winit) 0.30 — a real GPU
  pipeline instead of the Blood `ui.canvas` painter (which capped at
  256 strokes / 128 triangles and had no pointer lock).
- Historical Blood research: [docs/TECH_STACK.md](docs/TECH_STACK.md).

## Next steps

- Walk-mode FPS controller (gravity/collision on the height-0 plane)
  built on the freecam — the pointer-lock mouse-look is already in place.
- Textures/materials and more entities: the renderer is a plain
  vertex-buffer pipeline now, so these are additive.
- A HUD overlay (e.g. egui) for speed/spin state and engine stats.
