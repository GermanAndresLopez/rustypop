//! The little linear algebra the card needs. Matrices are rows of columns and multiply column vectors.

use std::ops::Mul;

pub type V3 = [f32; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, k: f32) -> V3 {
    a.map(|v| v * k)
}

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn normalize(a: V3) -> V3 {
    let len = dot(a, a).sqrt();
    if len > 1e-12 { scale(a, 1.0 / len) } else { [0.0, 1.0, 0.0] }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4(pub [[f32; 4]; 4]);

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    pub fn translation(x: f32, y: f32, z: f32) -> Mat4 {
        Mat4([[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]])
    }

    pub fn scaling(x: f32, y: f32, z: f32) -> Mat4 {
        Mat4([[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, z, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    /// Turns about z first, then y, then x: the reference's "XYZ" order.
    pub fn rotation(x: f32, y: f32, z: f32) -> Mat4 {
        let ((sx, cx), (sy, cy), (sz, cz)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
        let rx = Mat4([[1.0, 0.0, 0.0, 0.0], [0.0, cx, -sx, 0.0], [0.0, sx, cx, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let ry = Mat4([[cy, 0.0, sy, 0.0], [0.0, 1.0, 0.0, 0.0], [-sy, 0.0, cy, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let rz = Mat4([[cz, -sz, 0.0, 0.0], [sz, cz, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        rx * ry * rz
    }

    /// The world as seen from `eye` towards `target`, looking along -z.
    pub fn look_at(eye: V3, target: V3) -> Mat4 {
        let z = normalize(sub(eye, target));
        let x = normalize(cross([0.0, 1.0, 0.0], z));
        let y = cross(z, x);
        let row = |a: V3| [a[0], a[1], a[2], -dot(a, eye)];
        Mat4([row(x), row(y), row(z), [0.0, 0.0, 0.0, 1.0]])
    }

    /// Direct3D's depth: 0 at `near`, 1 at `far`.
    pub fn perspective(fov_y_degrees: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        let f = 1.0 / (fov_y_degrees.to_radians() / 2.0).tan();
        let k = far / (near - far);
        Mat4([[f / aspect, 0.0, 0.0, 0.0], [0.0, f, 0.0, 0.0], [0.0, 0.0, k, near * k], [0.0, 0.0, -1.0, 0.0]])
    }

    pub fn orthographic(half: f32, near: f32, far: f32) -> Mat4 {
        let k = 1.0 / (near - far);
        Mat4([[1.0 / half, 0.0, 0.0, 0.0], [0.0, 1.0 / half, 0.0, 0.0], [0.0, 0.0, k, near * k], [0.0, 0.0, 0.0, 1.0]])
    }

    pub fn point(&self, p: V3) -> V3 {
        [0, 1, 2].map(|r| self.0[r][0] * p[0] + self.0[r][1] * p[1] + self.0[r][2] * p[2] + self.0[r][3])
    }

    /// What turns normals when this turns and stretches the points (the cofactors; the length is not kept).
    pub fn for_normals(&self) -> Mat4 {
        let row = |r: usize| [self.0[r][0], self.0[r][1], self.0[r][2]];
        let c = [cross(row(1), row(2)), cross(row(2), row(0)), cross(row(0), row(1))];
        Mat4([[c[0][0], c[0][1], c[0][2], 0.0], [c[1][0], c[1][1], c[1][2], 0.0], [c[2][0], c[2][1], c[2][2], 0.0], [0.0, 0.0, 0.0, 1.0]])
    }
}

impl Mul for Mat4 {
    type Output = Mat4;
    fn mul(self, o: Mat4) -> Mat4 {
        let mut m = [[0.0; 4]; 4];
        for (r, row) in m.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = (0..4).map(|k| self.0[r][k] * o.0[k][c]).sum();
            }
        }
        Mat4(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: V3, b: V3) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn turning_and_moving_a_point() {
        let quarter = std::f32::consts::FRAC_PI_2;
        assert!(near(Mat4::rotation(quarter, 0.0, 0.0).point([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]));
        assert!(near(Mat4::rotation(0.0, quarter, 0.0).point([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]));
        let m = Mat4::translation(1.0, 2.0, 3.0) * Mat4::scaling(2.0, 2.0, 2.0);
        assert!(near(m.point([1.0, 1.0, 1.0]), [3.0, 4.0, 5.0]));
    }

    #[test]
    fn a_normal_stays_square_to_a_stretched_surface() {
        let m = Mat4::rotation(0.3, 0.8, 0.1) * Mat4::scaling(3.0, 1.0, 0.5);
        let (along, normal) = ([1.0, -1.0, 0.0], [1.0, 1.0, 0.0]);
        assert!(dot(m.point(along), m.for_normals().point(normal)).abs() < 1e-5);
    }

    #[test]
    fn the_camera_sees_its_target_in_the_middle() {
        let v = Mat4::look_at([0.0, 0.75, 8.6], [0.0, -0.04, 0.0]);
        let p = v.point([0.0, -0.04, 0.0]);
        assert!(p[0].abs() < 1e-5 && p[1].abs() < 1e-5 && p[2] < 0.0);
    }
}
