//! Minimal 3D math for GoreCore (port of the Blood `math3.blood` module,
//! plus a small column-major `Mat4` for the GPU pipeline).
//!
//! The world is Y-up: `y` is height, so the ground plane is the XZ plane at
//! height 0. `Mat4` values are stored column-major (`m[4*col + row]`), which
//! is the layout WGSL `mat4x4<f32>` uniforms expect.

/// A 3D vector / point in Y-up world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn add(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y, self.z + b.z)
    }

    pub fn sub(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y, self.z - b.z)
    }

    pub fn scale(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k, self.z * k)
    }

    pub fn dot(self, b: Self) -> f32 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }

    pub fn cross(self, b: Self) -> Self {
        Self::new(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }

    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// Unit-length copy; the zero vector (or anything shorter than ~1e-6)
    /// is returned unchanged instead of dividing by ~0.
    pub fn normalized(self) -> Self {
        let l = self.len();
        if l > 0.000001 {
            self.scale(1.0 / l)
        } else {
            self
        }
    }

    /// Rotates around the Y (height) axis by `rad` radians. Height is
    /// unchanged, so a point resting on height 0 stays on height 0.
    pub fn rot_y(self, rad: f32) -> Self {
        let c = rad.cos();
        let s = rad.sin();
        Self::new(self.x * c + self.z * s, self.y, -self.x * s + self.z * c)
    }

    pub fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

/// A 4x4 matrix, column-major: element (row, col) lives at `m[4*col + row]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4(pub [f32; 16]);

impl Mat4 {
    pub const IDENTITY: Self = Self([
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ]);

    /// `self * o` (apply `o` first, then `self`).
    pub fn mul(self, o: Self) -> Self {
        let a = self.0;
        let b = o.0;
        let mut r = [0.0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                let mut sum = 0.0;
                for k in 0..4 {
                    sum += a[row + 4 * k] * b[k + 4 * col];
                }
                r[row + 4 * col] = sum;
            }
        }
        Self(r)
    }

    /// Right-handed perspective projection, NDC depth in [0, 1] (the wgpu /
    /// WebGPU clip convention): points `near` in front land at z = 0, points
    /// `far` in front at z = 1.
    pub fn perspective_rh(fovy: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / (fovy * 0.5).tan();
        let mut m = [0.0f32; 16];
        m[0] = f / aspect;
        m[5] = f;
        m[10] = far / (near - far);
        m[11] = -1.0;
        m[14] = near * far / (near - far);
        Self(m)
    }

    /// Transforms a point (implicit w = 1) into clip space.
    pub fn transform_point(&self, p: Vec3) -> [f32; 4] {
        let m = &self.0;
        let v = [p.x, p.y, p.z, 1.0];
        let mut out = [0.0f32; 4];
        for row in 0..4 {
            out[row] = m[row] * v[0] + m[4 + row] * v[1] + m[8 + row] * v[2] + m[12 + row] * v[3];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported from the Blood `scene_tests.blood` "vec3 dot and cross" test.
    #[test]
    fn dot_and_cross() {
        let a = Vec3::new(1.0, 2.0, 3.0);
        let b = Vec3::new(4.0, 5.0, 6.0);
        assert_eq!(a.dot(b), 32.0);
        let x = Vec3::new(1.0, 0.0, 0.0);
        let y = Vec3::new(0.0, 1.0, 0.0);
        let z = x.cross(y);
        assert_eq!(z.x, 0.0);
        assert_eq!(z.y, 0.0);
        assert_eq!(z.z, 1.0);
    }

    #[test]
    fn add_sub_scale_len() {
        let a = Vec3::new(1.0, 2.0, 3.0);
        let b = Vec3::new(-1.0, 0.5, 2.0);
        assert_eq!(a.add(b), Vec3::new(0.0, 2.5, 5.0));
        assert_eq!(a.sub(b), Vec3::new(2.0, 1.5, 1.0));
        assert_eq!(a.scale(2.0), Vec3::new(2.0, 4.0, 6.0));
        assert!((Vec3::new(3.0, 4.0, 0.0).len() - 5.0).abs() < 1e-6);
    }

    #[test]
    fn normalized_zero_safe() {
        assert_eq!(Vec3::new(0.0, 0.0, 0.0).normalized(), Vec3::new(0.0, 0.0, 0.0));
        let n = Vec3::new(0.0, 3.0, 4.0).normalized();
        assert!((n.len() - 1.0).abs() < 1e-6);
        assert!((n.y - 0.6).abs() < 1e-6 && (n.z - 0.8).abs() < 1e-6);
    }

    // Ported from the Blood "spinning the cube around Y" expectation.
    #[test]
    fn rot_y_quarter_turn() {
        // (-1, 0, -1) rotated a quarter turn around Y lands at (-1, 0, 1).
        let r = Vec3::new(-1.0, 0.0, -1.0).rot_y(std::f32::consts::FRAC_PI_2);
        assert!((r.x + 1.0).abs() < 0.001);
        assert!((r.z - 1.0).abs() < 0.001);
        assert_eq!(r.y, 0.0);
    }

    #[test]
    fn mat4_identity_and_mul() {
        let p = Vec3::new(1.0, -2.0, 3.0);
        assert_eq!(Mat4::IDENTITY.transform_point(p), [1.0, -2.0, 3.0, 1.0]);
        let m = Mat4::perspective_rh(1.0, 1.5, 0.1, 100.0);
        let left = Mat4::IDENTITY.mul(m).transform_point(p);
        let right = m.mul(Mat4::IDENTITY).transform_point(p);
        assert_eq!(left, right);
    }

    #[test]
    fn perspective_maps_near_and_far() {
        let near = 0.5;
        let far = 50.0;
        let m = Mat4::perspective_rh(1.0, 1.5, near, far);
        let at_near = m.transform_point(Vec3::new(0.0, 0.0, -near));
        let at_far = m.transform_point(Vec3::new(0.0, 0.0, -far));
        assert!(at_near[3] > 0.0 && at_far[3] > 0.0);
        assert!((at_near[2] / at_near[3]).abs() < 1e-5, "near plane at NDC z=0");
        assert!((at_far[2] / at_far[3] - 1.0).abs() < 1e-5, "far plane at NDC z=1");
    }
}
