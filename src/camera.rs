//! Orbit camera around the black hole at the origin. The ray marcher needs the
//! eye position and the image-plane basis rather than a view-projection matrix.

use std::f32::consts::TAU;

use crate::math::Vec3;

const DEFAULT_DISTANCE: f32 = 22.0;
const DEFAULT_YAW: f32 = 0.7;
const DEFAULT_PITCH: f32 = 0.22;
const FOV_Y_DEGREES: f32 = 50.0;
const DISTANCE_RANGE: (f32, f32) = (3.0, 200.0);
/// Keeps the view direction off the pole, where the basis would degenerate.
const MAX_PITCH: f32 = 1.55;
/// Radians per pixel of mouse drag.
const ROTATE_SPEED: f32 = 0.005;
/// Change of ln(distance) per wheel line.
const ZOOM_SPEED: f32 = 0.1;

pub struct OrbitCamera {
    distance: f32,
    yaw: f32,
    pitch: f32,
    aspect: f32,
}

/// Eye position and the vectors spanning the image plane: a pixel at NDC
/// `(x, y)` looks along `forward + x * right + y * up`.
pub struct RayBasis {
    pub eye: Vec3,
    pub forward: Vec3,
    /// Unit right vector scaled by `tan(fov / 2) * aspect`.
    pub right: Vec3,
    /// Unit up vector scaled by `tan(fov / 2)`.
    pub up: Vec3,
}

impl OrbitCamera {
    pub fn new(aspect: f32) -> Self {
        Self {
            distance: DEFAULT_DISTANCE,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            aspect,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.aspect);
    }

    pub fn set_aspect(&mut self, aspect: f32) {
        self.aspect = aspect;
    }

    /// Orbits by a mouse drag of `(dx, dy)` pixels.
    pub fn rotate(&mut self, dx: f32, dy: f32) {
        self.set_angles(self.yaw + dx * ROTATE_SPEED, self.pitch + dy * ROTATE_SPEED);
    }

    pub fn set_angles(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw.rem_euclid(TAU);
        self.pitch = pitch.clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Zooms in for positive `lines` (mouse-wheel notches), out for negative.
    pub fn zoom(&mut self, lines: f32) {
        let (min, max) = DISTANCE_RANGE;
        self.distance = (self.distance * (-ZOOM_SPEED * lines).exp()).clamp(min, max);
    }

    pub fn ray_basis(&self) -> RayBasis {
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let eye = Vec3::new(cos_pitch * cos_yaw, sin_pitch, cos_pitch * sin_yaw) * self.distance;
        let forward = (-eye).normalized();
        let right = forward.cross(Vec3::Y).normalized();
        let up = right.cross(forward);
        let tan_half = (FOV_Y_DEGREES.to_radians() * 0.5).tan();
        RayBasis {
            eye,
            forward,
            right: right * (tan_half * self.aspect),
            up: up * tan_half,
        }
    }
}
