//! GoreCore library: math, scene data, and camera/geometry building.
//!
//! GoreCore started as a Blood prototype (`math3.blood`, `scene.blood`,
//! `render.blood`); this crate ports those modules to Rust. The library is
//! deliberately free of GPU/windowing calls (pure data in, vertex data out)
//! so the scene and camera math stay unit-testable without a GPU; the binary
//! in `main.rs` owns the winit window and the wgpu renderer.

pub mod math3;
pub mod render;
pub mod scene;
