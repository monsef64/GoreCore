//! Scene-to-vertices building for GoreCore (port of the Blood
//! `render.blood` software painter, retargeted at the GPU).
//!
//! The Blood version projected everything onto a 2D canvas by hand, so it
//! needed CPU near-plane clipping (`clip_segment`) and a painter's-sort for
//! the cube faces. With wgpu both jobs move to hardware: the clipper cuts
//! geometry at the near plane and the depth buffer resolves visibility, so
//! `build_frame` emits the grid as a line list and the cube as shaded
//! triangles and lets the GPU do the rest. The camera math is unchanged.

use crate::math3::{Mat4, Vec3};
use crate::scene;

/// Vertical field of view in radians (55 degrees — the Blood painter's
/// focal length was 538 = (560/2) / tan(27.5deg)).
pub const FOV_Y: f32 = 0.959_931_1;
/// Depth range of the projection: `NEAR_PLANE` units in front of the
/// camera out to `FAR_PLANE`.
pub const NEAR_PLANE: f32 = 0.1;
pub const FAR_PLANE: f32 = 200.0;

/// Freecam pitch limit in radians (|pitch| <= ~83 degrees): the camera
/// never flips over the poles.
pub const PITCH_LIMIT: f32 = 1.45;

/// Home camera (the Blood version's initial view): the old orbit position,
/// 24 units out at yaw 0.65 / pitch 0.42, so the first frame frames the
/// scene exactly as before.
pub const HOME_POS: Vec3 = Vec3::new(13.2621, 10.5863, 17.4455);
pub const HOME_YAW: f32 = 0.65;
pub const HOME_PITCH: f32 = 0.42;

/// Clear colour: the Blood window's dark-theme background (0x111113).
pub const CLEAR_RGB: [u8; 3] = [17, 17, 19];

/// Clamps a freecam pitch to the look limits.
pub fn clamp_pitch(p: f32) -> f32 {
    if p > PITCH_LIMIT {
        PITCH_LIMIT
    } else if p < -PITCH_LIMIT {
        -PITCH_LIMIT
    } else {
        p
    }
}

/// View direction for a freecam at `yaw`/`pitch` (radians): `yaw` rotates
/// around the height (Y) axis, `pitch` positive looks down. At yaw 0 the
/// camera looks along -Z. Unit length.
pub fn forward(yaw: f32, pitch: f32) -> Vec3 {
    let cp = pitch.cos();
    Vec3::new(-yaw.sin() * cp, -pitch.sin(), -yaw.cos() * cp)
}

/// Horizontal right vector for `yaw`: unit length, always in the XZ plane.
pub fn right_of(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0.0, -yaw.sin())
}

/// A freecam: position plus an orthonormal right/up/forward basis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cam {
    pub pos: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub fwd: Vec3,
}

/// Freecam at `pos` looking along `yaw`/`pitch`.
pub fn camera_from(pos: Vec3, yaw: f32, pitch: f32) -> Cam {
    let fwd = forward(yaw, pitch);
    let right = right_of(yaw);
    let up = right.cross(fwd);
    Cam { pos, right, up, fwd }
}

/// Distance from the camera to `p` along the view direction (in front: > 0).
pub fn depth_of(cam: &Cam, p: Vec3) -> f32 {
    p.sub(cam.pos).dot(cam.fwd)
}

/// World-to-view matrix for `cam` (right-handed, Y-up): the camera looks
/// down its local -Z, with `right`/`up` mapping to view-space +X/+Y.
pub fn view_matrix(cam: &Cam) -> Mat4 {
    let r = cam.right;
    let u = cam.up;
    let f = cam.fwd;
    let p = cam.pos;
    Mat4([
        r.x, u.x, -f.x, 0.0, //
        r.y, u.y, -f.y, 0.0, //
        r.z, u.z, -f.z, 0.0, //
        -r.dot(p), -u.dot(p), f.dot(p), 1.0,
    ])
}

/// Perspective projection for a surface with the given aspect ratio.
pub fn projection_matrix(aspect: f32) -> Mat4 {
    Mat4::perspective_rh(FOV_Y, aspect, NEAR_PLANE, FAR_PLANE)
}

/// Combined projection * view matrix for a freecam at `pos`/`yaw`/`pitch`.
pub fn view_projection(pos: Vec3, yaw: f32, pitch: f32, aspect: f32) -> Mat4 {
    let cam = camera_from(pos, yaw, pitch);
    projection_matrix(aspect).mul(view_matrix(&cam))
}

/// sRGB byte triple -> linear-light floats in [0, 1]. Vertex colours are
/// authored in sRGB and converted here, exactly like Blood's `Color.srgb`
/// did (the surface format is sRGB, so output matches the old painter).
pub fn srgb8(rgb: [u8; 3]) -> [f32; 3] {
    rgb.map(|c| srgb_to_linear(c as f32 / 255.0))
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The frame's clear colour in linear space.
pub fn clear_color() -> [f32; 3] {
    srgb8(CLEAR_RGB)
}

/// Fixed world-space light direction (pointing from the scene toward the
/// light): the Blood painter's (-0.45, 0.8, 0.55), normalized.
pub fn light_dir() -> Vec3 {
    Vec3::new(-0.45, 0.8, 0.55).normalized()
}

/// Lambert shading of a linear-space base colour: a 0.42 ambient floor
/// plus 0.58 of the diffuse term, like the Blood painter.
pub fn shade(base: [f32; 3], normal: Vec3) -> [f32; 3] {
    let diff = normal.dot(light_dir()).max(0.0);
    let s = 0.42 + 0.58 * diff;
    [base[0] * s, base[1] * s, base[2] * s]
}

/// One GPU vertex: world position + linear colour. `#[repr(C)]` with only
/// `f32` fields (24 bytes, no padding), so `bytemuck::cast_slice` can hand
/// a `&[Vert]` straight to wgpu.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vert {
    pub pos: [f32; 3],
    pub color: [f32; 3],
}

unsafe impl bytemuck::Zeroable for Vert {}
unsafe impl bytemuck::Pod for Vert {}

/// Everything needed to draw one frame: the grid as a line list and the
/// cube as a triangle list. Visibility is the depth buffer's job.
pub struct Frame {
    pub lines: Vec<Vert>,
    pub tris: Vec<Vert>,
}

/// Builds the frame's vertices with the cube spun by `angle` around the
/// height axis. (The camera is not a parameter: the GPU projects with the
/// view-projection matrix, so the geometry is camera-independent — unlike
/// the Blood painter, which projected on the CPU.)
///
/// Grid: 33 lines each way, 66 segments, on the height-0 plane. The two
/// centre lines are the axes through the origin: X in red (running along X
/// at z = 0), Z in teal (running along Z at x = 0).
pub fn build_frame(angle: f32) -> Frame {
    let minor = srgb8(scene::GRID_MINOR_RGB);
    let x_axis = srgb8(scene::GRID_X_AXIS_RGB);
    let z_axis = srgb8(scene::GRID_Z_AXIS_RGB);
    let half = scene::GRID_HALF;
    let h = scene::GROUND_Y;
    let mut lines = Vec::with_capacity(132);
    for i in 0..=scene::GRID_CELLS {
        let t = scene::grid_coord(i);
        // Line parallel to Z at x = t (the Z axis itself when i == 16).
        let cz = if i == 16 { z_axis } else { minor };
        lines.push(Vert { pos: [t, h, -half], color: cz });
        lines.push(Vert { pos: [t, h, half], color: cz });
        // Line parallel to X at z = t (the X axis itself when i == 16).
        let cx = if i == 16 { x_axis } else { minor };
        lines.push(Vert { pos: [-half, h, t], color: cx });
        lines.push(Vert { pos: [half, h, t], color: cx });
    }

    // The cube resting on the height-0 plane: two triangles per face (12 in
    // all), Lambert-shaded from the fixed light direction.
    let base = srgb8(scene::CUBE_BASE_RGB);
    let mut tris = Vec::with_capacity(36);
    for face in 0..6 {
        let ink = shade(base, scene::face_normal(face, angle));
        let w: [Vec3; 4] =
            std::array::from_fn(|k| scene::cube_corner(scene::face_corner(face, k), angle));
        for v in [w[0], w[1], w[2], w[0], w[2], w[3]] {
            tris.push(Vert { pos: v.to_array(), color: ink });
        }
    }

    Frame { lines, tris }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported from the Blood `render_tests.blood` depth checks.
    #[test]
    fn default_freecam_looks_at_origin_from_24_units() {
        let cam = camera_from(HOME_POS, HOME_YAW, HOME_PITCH);
        let d = depth_of(&cam, Vec3::new(0.0, 0.0, 0.0));
        assert!(d > 20.0 && d < 28.0, "origin depth {d}");
    }

    #[test]
    fn far_ground_corner_stays_in_front() {
        let cam = camera_from(HOME_POS, HOME_YAW, HOME_PITCH);
        let corner = Vec3::new(-16.0, 0.0, -16.0);
        assert!(depth_of(&cam, corner) > 0.75);
    }

    #[test]
    fn forward_right_basis_at_yaw0_pitch0() {
        let f = forward(0.0, 0.0);
        let r = right_of(0.0);
        assert!(f.x.abs() < 0.001 && f.y.abs() < 0.001 && (f.z + 1.0).abs() < 0.001);
        assert!((r.x - 1.0).abs() < 0.001 && r.y.abs() < 0.001 && r.z.abs() < 0.001);
    }

    #[test]
    fn basis_is_orthonormal_at_home() {
        let cam = camera_from(HOME_POS, HOME_YAW, HOME_PITCH);
        assert!((cam.right.len() - 1.0).abs() < 1e-5);
        assert!((cam.fwd.len() - 1.0).abs() < 1e-5);
        assert!((cam.up.len() - 1.0).abs() < 1e-5);
        assert!(cam.right.dot(cam.fwd).abs() < 1e-5);
        assert!(cam.right.cross(cam.fwd).sub(cam.up).len() < 1e-5);
    }

    // Replaces the Blood `clip_segment` test's intent: what that test
    // proved by CPU clipping, the GPU now guarantees — so assert the home
    // view-projection puts the origin in front of the camera (clip w > 0)
    // and inside the NDC cube.
    #[test]
    fn home_view_projects_origin_inside_the_frustum() {
        let aspect = 880.0 / 560.0;
        let vp = view_projection(HOME_POS, HOME_YAW, HOME_PITCH, aspect);
        let clip = vp.transform_point(Vec3::new(0.0, 0.0, 0.0));
        assert!(clip[3] > 0.0, "origin is behind the camera");
        let ndc = [clip[0] / clip[3], clip[1] / clip[3], clip[2] / clip[3]];
        assert!(ndc[0].abs() < 1.0 && ndc[1].abs() < 1.0, "off-screen: {ndc:?}");
        assert!(ndc[2] > 0.0 && ndc[2] < 1.0, "depth out of range: {ndc:?}");
    }

    #[test]
    fn frame_has_66_grid_segments_and_12_cube_triangles() {
        let frame = build_frame(0.6);
        assert_eq!(frame.lines.len(), 132);
        assert!(frame.lines.iter().all(|v| v.pos[1] == scene::GROUND_Y));
        assert_eq!(frame.tris.len(), 36);
    }

    #[test]
    fn top_face_is_brighter_than_bottom_face() {
        // The light comes from above: at angle 0 the top face's shade
        // (~0.85) beats the bottom face's ambient floor (0.42).
        let frame = build_frame(0.0);
        assert!(frame.tris[0].color[0] > frame.tris[6].color[0] * 1.5);
    }

    #[test]
    fn clamp_pitch_limits() {
        assert_eq!(clamp_pitch(2.0), PITCH_LIMIT);
        assert_eq!(clamp_pitch(-2.0), -PITCH_LIMIT);
        assert_eq!(clamp_pitch(0.3), 0.3);
    }
}
