# GoreCore — Tech Stack & Packages (Blood)

> **Superseded (2026-12-30):** GoreCore was ported from Blood to Rust
> (wgpu + winit). This report is kept as historical research into the
> Blood ecosystem; see `README.md` and `changes.txt` for the current stack.

Target: a native + browser FPS game engine written in [Blood](https://github.com/anomalyco/blood) (Anomaly's pre-alpha systems language: compile-time ownership, no GC, typed `needs`/`provide` effects, capability grants, incremental `blood check`/`blood test`).

Current toolchain at time of writing: **Blood v0.0.28** (2026-12-30). Blood is pre-alpha with no backward compatibility before 1.0 — **pin the compiler and every Git dependency**.

---

## 1. Baseline / toolchain

| Item | Choice |
|---|---|
| Language | Blood `0.0.28`, pinned in `workspace.blood` (`toolchain: "0.0.28"`) |
| Build/test | `blood check`, `blood test` (incremental + property-based), `blood lint`, `blood build`, `blood profile`, `blood pkg` |
| Supported dev platforms | Linux x86-64/arm64 (glibc 2.27+), macOS 15+ Apple Silicon. **Windows x86-64 is experimental** |
| Native toolchain | Clang 19+ recommended (C23 `#embed` for C FFI); `wasm-ld` for WebAssembly; `BLOOD_CPU=generic` if targeting older CPUs |
| Linux native window/GPU deps | Vulkan driver, `wgpu-native` v29 in `/usr/local`, Wayland/XCB/xkbcommon/FreeType/HarfBuzz/Fontconfig dev packages, ALSA + libvorbis dev for audio |
| Browser target | `--target wasm32-unknown`, WebGPU (WebGL2 fallback via Fletch), thin JS host for canvas + input + AudioWorklet |

```sh
curl -fsSL https://blood-lang.org/install.sh | sh
export PATH="$HOME/.blood/bin:$PATH"
blood --version          # 0.0.28
blood new gorecore --workspace
```

---

## 2. Two architecture routes

### Route A — Recommended: build on Fletch (fastest to a playable FPS)

[`jonathanperis/fletch`](https://github.com/jonathanperis/fletch) (MIT, Blood 0.0.22+, v0.1.0-beta.17) is already a pure-Blood, zero-FFI (`caps: []`) 2D/3D game engine with 7 backends: Headless Software, macOS/iOS Metal, Linux/Android Vulkan, Windows D3D11, and zero-import Wasm32 WebGPU/WebGL2.

What you get out of the box, mapped to FPS needs:

- **Renderer**: batched 3D, PBR (`pkg/materials`), 4-light rig, 3×3 PCF shadows, skybox/IBL, frustum culling, GPU instancing, post-FX pass, WGSL shader bridge with GLSL 450 / HLSL 5 transpiler, `pkg/shader` integration.
- **Assets**: `.obj` / `.glb`, glTF 2.0 skeletal animation, morph targets, skinning, animation blending, SDF/TrueType text, `pkg/image` textures + mipmaps.
- **Physics/collision**: 3D rigid-body `PhysicsWorld3D` (GJK+EPA, SAT, capsule/OBB/convex hull, CCD, SAP broadphase, joints), Source-inspired `Collision3D` with `SurfacePropTable` and collision filters, `Capsule3D`/`CharacterState3D` controller, BVH, LOD, ragdolls, cloth, 3D NavMesh + A*/SSFA funnel pathfinding.
- **FPS-specific bits**: `FixedStepLoop` + generational `TransformGraph3D`, `DecalPool3D` (blood splatter, bullet holes), 3D particles/trails, `RibbonTrail3D`, two-bone/FABRIK/Aim IK (viewmodel arms), QOA/FLAC/Ogg Vorbis/MP3/WAV streaming + 3D spatial audio + procedural SFX + reverb, deterministic binary `InputReplay` / `Headless` mode for tests.
- **Web build**: `pkg/fletch_web` zero-import Wasm32 cdylib (~200–400 KB) with WebGPU/WebGL2/Canvas2D + AudioWorklet bridge.

You write the FPS game layer: weapons/hitscan, damage & gore systems, AI, maps, HUD, netcode.

### Route B — From scratch: `bgpu` + `bbox3d` + first-party packages

Maximum control, more wiring:

- **[`Joseluk/bgpu`](https://github.com/Joseluk/bgpu)** (MIT, Blood 0.0.23+, v0.1.4): pure-Blood port of `wgpu` — wgpu's API for buffers, textures, command encoders, render/compute passes, bundles, queries, ray tracing, mesh shaders; backends Vulkan, D3D12, Metal, OpenGL, and WebGPU in browsers; includes `bgpu-window` (Windows/macOS/X11/Wayland), `bnaga` (pure-Blood shader compiler: WGSL/SPIR-V/GLSL → SPIR-V/HLSL/MSL/GLSL/WGSL), `bgpu-info`, `bgpu-player`. **Must be a workspace submodule** with `allow_ffi: true` because it talks to drivers; `blood pkg add` will not fetch FFI packages.
- **[`Joseluk/bbox3d`](https://github.com/Joseluk/bbox3d)** (MIT, Blood 0.0.22+, v0.2.2): Box3D port, bit-for-bit parity, zero FFI/deps. Spheres, capsules, convex hulls, trimeshes, heightfields, compounds; CCD, 13 joint types, impulses/explosions, ray/overlap/cast queries, sensors, character movers, contact events, **snapshots of any step (rollback netcode / save games)**, `step_threads(8, ...)` deterministic multithreading (needs `.Scheduler` cap).
- First-party graphics/media/math packages from `anomalyco/blood/pkg/`.

### Other viable engines to evaluate

- **[`96Ems/SANG`](https://github.com/96Ems/SANG)**: 60 Hz deterministic fixed-timestep, glTF 2.0 loader, HDR deferred PBR pipeline, directional/PCSS shadows, bloom, SSAO/FXAA, decals, 32-voice procedural audio, ALSA output. Linux x86-64 only, Blood 0.0.23.
- **[`ThreeNativeHQ/threeblood`](https://github.com/ThreeNativeHQ/threeblood)** (MIT, v1.0.0): Three.js r188 API in Blood on WebGPU, Wasm browser + Linux native, same app source both places; TSL node shader builder. GLTFLoader and animation mixer still maturing — good if you want a familiar Three.js API for browser-first.
- **[`bloodmagic`](https://github.com/)** / `serum`: GPU primitives + single-source shaders with WebGPU playground; [`basalt`](https://github.com/): CPU 3D terrain engine.

---

## 3. Package map by subsystem (first-party `anomalyco/blood`)

Add with `blood pkg add <name>` (`.Blood` source pins to your compiler's `vX.Y.Z` tag). Preview with `--dry-run`; search the offline catalog with `blood pkg search <keyword>`.

| Subsystem | Packages | What they give you |
|---|---|---|
| Core math / geometry | `math` (`vec`, `mat`, `dvec`, `dmat`, `quat`, `transform`, `geom`), `blas` | Camera transforms, bone matrices, ray/AABB/plane math, SIMD-friendly f32/f64 |
| GPU abstraction | `gpu` (`caps: []`), `shader`, `materials`, `bnaga` (from bgpu) | `gpu` = zero-FFI host-agnostic handles, `FrameRing` per-frame bump allocator, `LeaseTracker`, `CacheKey`; `shader` = WGSL as data + packed uniform schema + CPU reference interpreter for golden tests; `materials` = 20-material SI-metre OpenPBR 1.0 catalog + procedural recipes; `bnaga` = shader cross-compiler |
| Textures & color | `image` (PNG/JPEG/WebP/QOI/TGA/TIFF/BMP/GIF, mipmaps, resample), `color` (color spaces, LUTs), `noise` (seeded fractal/cellular/periodic), `bitmap` | Asset decode, texture baking, procedural gore/noise/grime, grade LUTs |
| Physics | `bbox3d` (Git) or Fletch `PhysicsWorld3D`/`Collision3D` | Character capsule mover, CCD bullets, ragdolls, debris, raycasts, triggers |
| Window, input & HUD | `ui` / `ui.web`, `motion`, `color`, `text.font` | Native GPU windows, keyboard/pointer, HUD, menus, springs/easing for weapon sway & hit markers. Linux native `ui` needs Clang 19+, Vulkan, wgpu-native v29 |
| Audio | `audio` (`core`, `dsp`, `sample`, `score`, `sfx`), `flac`, `ffv1`, `bffmpeg` (Git) | Zero-alloc DSP, oscillators, FFT, resampling, WAV in/out, synthesized gunfire/impacts, music scores; `bffmpeg` for MP4/PCM muxing & cutscenes |
| Asset & level formats | `toml`, `yaml`, `json`, `cbor`, `msgpack`, `proto`, `csv`, `binfmt`, `svg`, `regex`, `std.compress` (gzip/deflate/zstd), `zip`, `tar`, `walk`, `watch` | Weapon configs, map manifests, packed read-only asset bundles, hot reload during dev |
| Scripting / mods | `lua`, `config`, `schedule`, `cache` | Lua gameplay mods, custom game modes, map scripts |
| Determinism & testing | `verify` (`test_deps`), property-based `blood test`, `std.tasks.SimClock`, `std.sys.Clock.Test`, `std.sys.MemFs`, `std.tasks.Tasks.Deterministic`, Fletch `InputReplay` | Model-check state machines (ammo, reload, damage), replay-recorded matches, headless golden-frame PNG tests |
| Concurrency / jobs | `std.tasks` (structured concurrency, race, parallel, time limits), `std.sync`, `pool` | Async asset streaming, audio decode jobs, parallel physics via `PoolTasks` |
| Networking / backend | `quic`, `grpc`, `http` (WS/SSE), `jsonrpc`, `proto`, `cbor`, `msgpack`, `sql` + `bsqlite` / `pg`, `redis`, `kv`, `metrics`, `otel`, `log` | Low-latency transport, lobby/matchmaking server, stats & leaderboards, match telemetry |
| Dev console & tooling | `tui`, `terminal`, `vt`, `pty`, `timeline`, `time`, `diff`, `fuzzy`, `syntax` | In-engine console, log viewer, frame timing timeline |
| Security caveat | `std.crypto`, `tls`, `jwt`, `secp256k1` | **Unaudited; do not use in production.** Terminate TLS in front of your Blood server (Caddy/nginx) |

Note on capabilities: `caps` bounds host access (`.Fs .Net .Process .Env .Stdio .Tty .Clock .Random .Db .Scheduler`). Keep your simulation core `caps: []` (pure, deterministic, testable), and push window/audio/network I/O into `provide`-injected host layers in `main`.

---

## 4. Concrete manifests

### Route A (Fletch-based) — `workspace.blood` + `app/package.blood`

```blood
// workspace.blood
Workspace {
    members: ["app", "pkg/*"]
    toolchain: "0.0.28"
}
```

```blood
// app/package.blood
Package {
    name: "gorecore"
    entry: "gorecore.main"
    deps: [
        Dep {
            name: "fletch"
            source: .Git {
                url: "https://github.com/jonathanperis/fletch.git"
                tag: "v0.1.0-beta.17"
                path: "pkg/fletch"
            }
        }
        Dep { name: "math", source: .Blood }
        Dep { name: "lua", source: .Blood }
        Dep { name: "toml", source: .Blood }
        Dep { name: "cbor", source: .Blood }
        Dep { name: "std.compress", source: .Blood }
    ]
    test_deps: [
        Dep { name: "verify", source: .Blood }
    ]
    caps: [.Fs, .Env, .Stdio, .Clock, .Random, .Scheduler]
}
```

Equivalent CLI form (prints any required `Grant`s without editing):

```sh
blood pkg add github:jonathanperis/fletch@v0.1.0-beta.17 --name=fletch --path=pkg/fletch
blood pkg add github:Joseluk/bbox3d@v0.2.2 --name=bbox3d --path=pkg/bbox3d --caps=Scheduler
blood pkg add math lua toml cbor audio image
blood pkg add verify --test
blood pkg lock
```

### Route B (bgpu + bbox3d from scratch)

```sh
git submodule add https://github.com/Joseluk/bgpu vendor/bgpu
git -C vendor/bgpu checkout v0.1.4
```

```blood
// workspace.blood
Workspace {
    members: ["app", "vendor/bgpu/pkg/*"]
    toolchain: "0.0.28"
}
```

```blood
// app/package.blood
Package {
    name: "gorecore"
    src: "."
    deps: [
        Dep { name: "bgpu", allow_ffi: true, caps: [.Env] }
        Dep { name: "bgpu_types", caps: [.Env] }
        Dep { name: "bbox3d", source: .Git { url: "https://github.com/Joseluk/bbox3d.git", tag: "v0.2.2", path: "pkg/bbox3d" }, caps: [.Scheduler] }
        Dep { name: "audio", source: .Blood }
        Dep { name: "math", source: .Blood }
        Dep { name: "image", source: .Blood }
        Dep { name: "materials", source: .Blood }
        Dep { name: "shader", source: .Blood }
    ]
    caps: [.Env, .Fs, .Stdio, .Clock, .Random, .Scheduler]
    ffi: Ffi {}
}
```

---

## 5. Recommended engine layout and build order

```
gorecore/
  workspace.blood
  app/
    package.blood
    src/
      main.blood              # host: provide window/audio/clock/Fs, own the loop
      engine/                 # FixedStepLoop (60 Hz sim + interpolated render), InputReplay
      sim/                    # pure caps: [] gameplay state: player, weapons, AI, damage
      render/                 # scene graph, camera, PBR, decals, particles, viewmodel
      physics/                # capsule controller, hitscan/projectiles, collision filters
      audio/                  # 3D positional SFX, weapon/gore sound bank
      assets/                 # glTF/GLB, texture/audio bundles, TOML weapon defs
      net/                    # QUIC/gRPC transport, snapshot & rollback using bbox3d snapshots
      ui/                     # HUD, menus, console
      tools/                  # asset baker, map validator, headless capture
```

Build order:
1. Pin `toolchain: "0.0.28"` and lock deps; get a headless 60 Hz fixed-step loop + `blood test` green.
2. Capsule character controller + camera + `InputReplay` (deterministic replay test from day one).
3. Load a `.glb` level with PBR/shadows; add frustum culling + LOD.
4. Weapons: hitscan & projectiles, tracer/decal pools, recoil & viewmodel IK, damage/gore events.
5. Spatial audio + procedural SFX; HUD & menus.
6. AI (NavMesh/A*), save/load, optional QUIC multiplayer with rollback via physics snapshots.
7. Ship native (Linux/macOS) + Wasm32 WebGPU browser build; golden-frame tests in CI.

---

## 6. Risks & gotchas

- **Pre-alpha language**: no backward compatibility before 1.0; pin `toolchain`, use Git tags/SHAs, run `blood rewrite --to X.Y.Z` on upgrades.
- **Ownership checker has known gaps**; crypto/TLS unaudited — don't expose a Blood TLS server directly.
- **`blood pkg add` cannot fetch FFI packages** (bgpu, Linux native `ui`); vendor them as workspace submodules with `allow_ffi: true`.
- **Platform gaps**: Windows experimental; SANG is Linux-only and ALSA-only; `ui` on Linux needs `wgpu-native` v29 + Clang 19+.
- **Wasm builds** need Clang 19+ and `wasm-ld` (Ubuntu 24.04's Clang 18 fails on Blood's Wasm output).
- **Ecosystem maturity**: no central package registry — packages are Git repos/tags; `package.lock` pins contents. Prefer the offline catalog (`blood pkg search`) and `blood map --sig` before writing helpers.
