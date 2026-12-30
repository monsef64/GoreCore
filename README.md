# GoreCore

FPS game engine written in [Blood](https://github.com/anomalyco/blood). Y-up world:
height 0 is the XZ ground plane.

## The window: height-0 grid + cube

The first milestone is a native Blood window (`gorecore.main`) showing a
**32×32 grid on the height-0 plane** with a **2×2×2 cube resting at the origin** —
a freecam (WASD + mouse-look), red/teal centre axes, and a Lambert-shaded cube
you can spin.

| File | What it is |
|---|---|
| `main.blood` | Window, title/controls, keyboard input, spin tick loop (`ui.run`) |
| `render.blood` | Perspective camera + software painter onto `ui.canvas` (66 grid strokes, 12 cube triangles) |
| `scene.blood` | The scene: 32×32 grid definition (`GROUND_Y = 0.0`) and cube geometry |
| `math3.blood` | Small Y-up `Vec3` math (dot/cross/rotate-around-Y) |
| `scene_tests.blood`, `render_tests.blood` | `blood test` unit tests |
| `preview/index.html` | Browser preview using the identical projection math |
| `package.blood` | Package manifest (toolchain pinned to Blood `0.0.28`) |

### Run the native window

```sh
./build.sh                # tests + optimized build -> ./gorecore
./build.sh --dev          # debug build -> ./gorecore-dev
./build.sh --run          # build and launch the window
./build.sh --install-deps # Linux: apt-install Clang 19 + ui dev libraries
```

`build.sh` installs Blood 0.0.28 via the official installer if it is missing
(use `--no-install` to forbid downloads), checks the platform requirements,
runs `blood test`, and builds `gorecore.main.main`. On Linux the `ui` package also
needs Clang 19+ (or a `BLOOD_CC` wrapper pointing at one), a Vulkan driver,
wgpu-native v29, and the Wayland/XCB/xkbcommon/FreeType/HarfBuzz/Fontconfig
development packages. Without `build.sh`, the manual equivalents are:

```sh
blood run                 # opens the Gore Core window
blood test                # scene + camera unit tests
blood build gorecore.main.main -o gorecore   # standalone binary
```

Freecam controls: **click viewport** to capture the mouse · **WASD** fly · **Q/E** down/up ·
**Esc** release capture (again to quit) · **arrow keys** also look · **wheel** fly speed ·
**Space** spin cube on/off · **R** reset camera. (The spin toggle button does the same as Space.)

### Browser preview

Open `preview/index.html` in a browser (or serve the repo, e.g.
`python3 -m http.server`). It draws the exact same scene with the same camera
math — drag to look, WASD to fly, wheel for speed. Note the native window is the real build;
the preview exists so the scene can be eyeballed anywhere.

## Engine stack

- [Tech stack & packages](docs/TECH_STACK.md) — toolchain, engines (Fletch / bgpu + bbox3d), first-party package map, `package.blood` manifests, and build order.

## Next steps

- Segment clipping at the near plane (grid lines currently pop out when an endpoint crosses behind the camera).
- Walk-mode FPS controller (gravity/collision on the height-0 plane) built on the freecam;
  pointer-lock mouselook if the `ui` host gains it.
- Replace the `ui.canvas` software painter (256-stroke / 128-triangle box limits)
  with the GPU renderer (`bgpu` + `bbox3d`) from the tech-stack doc.
