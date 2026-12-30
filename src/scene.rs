//! GoreCore's first scene (port of the Blood `scene.blood` module): a 32x32
//! grid on the height-0 plane and one cube resting on it. The world is Y-up,
//! so height 0 is the XZ ground plane.

use crate::math3::Vec3;

/// Grid size in cells, on each side (32x32 cells, 33 lines each way).
pub const GRID_CELLS: usize = 32;

/// Half the grid extent in world units: lines run from -16 to +16.
pub const GRID_HALF: f32 = 16.0;

/// The ground plane height. Every grid vertex has exactly this height.
pub const GROUND_Y: f32 = 0.0;

/// Cube edge length in world units.
pub const CUBE_SIZE: f32 = 2.0;

/// Grid line colours as sRGB byte triples (the Blood painter's values).
pub const GRID_MINOR_RGB: [u8; 3] = [56, 70, 96];
/// The X axis line (runs along X at z = 0) is red.
pub const GRID_X_AXIS_RGB: [u8; 3] = [216, 84, 70];
/// The Z axis line (runs along Z at x = 0) is teal.
pub const GRID_Z_AXIS_RGB: [u8; 3] = [70, 198, 166];
/// Cube base colour before Lambert shading.
pub const CUBE_BASE_RGB: [u8; 3] = [232, 84, 56];

/// Coordinate of grid line `i` (0..=32): -16, -15, ..., 0, ..., +16.
pub fn grid_coord(i: usize) -> f32 {
    i as f32 - GRID_HALF
}

const CUBE_X: [f32; 8] = [-1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0];
const CUBE_Y: [f32; 8] = [0.0, 0.0, 0.0, 0.0, 2.0, 2.0, 2.0, 2.0];
const CUBE_Z: [f32; 8] = [-1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0];

/// Corner `ix` (0..8) of the cube before its spin rotation. The cube rests
/// on the ground: its bottom face is at height 0, its top at height 2, and
/// it is centred on the origin in X and Z.
pub fn cube_local(ix: usize) -> Vec3 {
    Vec3::new(CUBE_X[ix], CUBE_Y[ix], CUBE_Z[ix])
}

/// Corner `ix` of the cube after spinning it around the height (Y) axis by
/// `angle` radians. Spinning around Y keeps the bottom face on height 0.
pub fn cube_corner(ix: usize, angle: f32) -> Vec3 {
    cube_local(ix).rot_y(angle)
}

/// The four corners of each cube face (0 top, 1 bottom, 2 front +Z, 3 back
/// -Z, 4 right +X, 5 left -X), as indices into `cube_local`.
pub const FACE_CORNERS: [[usize; 4]; 6] = [
    [4, 5, 6, 7],
    [3, 2, 1, 0],
    [3, 2, 6, 7],
    [1, 0, 4, 5],
    [2, 1, 5, 6],
    [0, 3, 7, 4],
];

/// Corner `k` (0..4) of cube face `face` (0..6), as an index into `cube_local`.
pub fn face_corner(face: usize, k: usize) -> usize {
    FACE_CORNERS[face][k]
}

const FACE_NORMALS: [Vec3; 6] = [
    Vec3::new(0.0, 1.0, 0.0),
    Vec3::new(0.0, -1.0, 0.0),
    Vec3::new(0.0, 0.0, 1.0),
    Vec3::new(0.0, 0.0, -1.0),
    Vec3::new(1.0, 0.0, 0.0),
    Vec3::new(-1.0, 0.0, 0.0),
];

/// Outward unit normal of cube face `face`, spun by `angle` around Y.
pub fn face_normal(face: usize, angle: f32) -> Vec3 {
    FACE_NORMALS[face].rot_y(angle)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported from the Blood `scene_tests.blood` tests.
    #[test]
    fn grid_lines_span_minus16_to_16_at_height0() {
        assert_eq!(GRID_CELLS, 32);
        assert_eq!(GRID_HALF, 16.0);
        assert_eq!(GROUND_Y, 0.0);
        assert_eq!(grid_coord(0), -16.0);
        assert_eq!(grid_coord(16), 0.0);
        assert_eq!(grid_coord(32), 16.0);
    }

    #[test]
    fn cube_rests_on_height0_with_top_at_height2() {
        let bottom = cube_corner(0, 0.0);
        let top = cube_corner(6, 0.0);
        assert_eq!(bottom.y, 0.0);
        assert_eq!(top.y, 2.0);
        assert_eq!(bottom.x, -1.0);
        assert_eq!(bottom.z, -1.0);
        assert_eq!(top.x, 1.0);
        assert_eq!(top.z, 1.0);
    }

    #[test]
    fn spinning_around_y_keeps_cube_on_height0() {
        // Quarter turn: (-1, 0, -1) rotates to (-1, 0, 1), height unchanged.
        let spun = cube_corner(0, std::f32::consts::FRAC_PI_2);
        assert!((spun.x + 1.0).abs() < 0.001 && (spun.z - 1.0).abs() < 0.001);
        assert_eq!(spun.y, 0.0);
    }
}
