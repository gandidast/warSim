use glam::{Mat4, Vec3};
use warsim_core::MapData;

/// Right-handed look-at view matrix (matches wgpu / standard camera convention).
pub fn look_at_rh(eye: Vec3, center: Vec3, up: Vec3) -> Mat4 {
    let f = (center - eye).normalize_or(Vec3::NEG_Z);
    let s = f.cross(up).normalize_or(Vec3::X);
    let u = s.cross(f);
    Mat4::from_cols(
        glam::Vec4::new(s.x, u.x, -f.x, 0.0),
        glam::Vec4::new(s.y, u.y, -f.y, 0.0),
        glam::Vec4::new(s.z, u.z, -f.z, 0.0),
        glam::Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

/// Right-handed perspective projection mapping depth to `[0.0, 1.0]` for wgpu.
pub fn perspective_rh(fov_y_rad: f32, aspect: f32, z_near: f32, z_far: f32) -> Mat4 {
    let (sin_fov, cos_fov) = (0.5 * fov_y_rad).sin_cos();
    let h = cos_fov / sin_fov;
    let w = h / aspect.max(0.01);
    let r = z_far / (z_near - z_far);
    Mat4::from_cols(
        glam::Vec4::new(w, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, h, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, r, -1.0),
        glam::Vec4::new(0.0, 0.0, r * z_near, 0.0),
    )
}

/// Right-handed orthographic projection mapping depth to `[0.0, 1.0]` for wgpu.
pub fn orthographic_rh(
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
    near: f32,
    far: f32,
) -> Mat4 {
    let rcp_width = 1.0 / (right - left);
    let rcp_height = 1.0 / (top - bottom);
    let r = 1.0 / (near - far);
    Mat4::from_cols(
        glam::Vec4::new(rcp_width + rcp_width, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, rcp_height + rcp_height, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, r, 0.0),
        glam::Vec4::new(
            -(left + right) * rcp_width,
            -(top + bottom) * rcp_height,
            r * near,
            1.0,
        ),
    )
}

/// Smooth WARNO-style RTS 3D tactical camera.
#[derive(Clone, Debug)]
pub struct RtsCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov_y_rad: f32,
    pub near: f32,
    pub far: f32,

    // Smoothed targets for silky movement.
    pub desired_target: Vec3,
    pub desired_yaw: f32,
    pub desired_pitch: f32,
    pub desired_distance: f32,
    /// Optional first-person direct-control camera pose `(eye, look_at)`.
    pub direct_pose: Option<(Vec3, Vec3)>,
}

impl RtsCamera {
    pub fn new(target: [f32; 3], distance: f32, yaw_rad: f32, pitch_rad: f32) -> Self {
        let t = Vec3::from_array(target);
        let d = distance.clamp(28.0, 2900.0);
        let p = pitch_rad.clamp(0.18, 1.48);
        Self {
            target: t,
            yaw: yaw_rad,
            pitch: p,
            distance: d,
            fov_y_rad: 50.0f32.to_radians(),
            near: 2.0,
            far: 9000.0,
            desired_target: t,
            desired_yaw: yaw_rad,
            desired_pitch: p,
            desired_distance: d,
            direct_pose: None,
        }
    }

    /// Instantly snap smoothed camera values to desired values (useful for CLI screenshots & bookmarks).
    pub fn snap(&mut self, map: &MapData) {
        self.desired_target.x = self.desired_target.x.clamp(0.0, map.size_m);
        self.desired_target.z = self.desired_target.z.clamp(0.0, map.size_m);
        self.desired_target.y = map.sample_walkable_height(self.desired_target.x, self.desired_target.z);
        self.target = self.desired_target;
        self.yaw = self.desired_yaw;
        self.pitch = self.desired_pitch;
        self.distance = self.desired_distance;
    }

    pub fn eye_position(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let sy = self.yaw.sin();
        let cy = self.yaw.cos();
        let offset = Vec3::new(sy * cp, sp, cy * cp) * self.distance;
        self.target + offset
    }

    pub fn eye_position_safe(&self, map: &MapData) -> Vec3 {
        if let Some((eye, _)) = self.direct_pose {
            return eye;
        }
        let mut eye = self.eye_position();
        let ground = map.sample_walkable_height(eye.x, eye.z);
        if eye.y < ground + 6.0 {
            eye.y = ground + 6.0;
        }
        eye
    }

    pub fn forward_xz(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos()).normalize_or(Vec3::NEG_Z)
    }

    pub fn right_xz(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin()).normalize_or(Vec3::X)
    }

    pub fn pan(&mut self, forward_delta: f32, right_delta: f32, map: &MapData) {
        let scale = (self.distance * 0.85).max(80.0);
        let dir = self.forward_xz() * forward_delta + self.right_xz() * right_delta;
        self.desired_target += dir * scale;
        self.desired_target.x = self.desired_target.x.clamp(20.0, map.size_m - 20.0);
        self.desired_target.z = self.desired_target.z.clamp(20.0, map.size_m - 20.0);
    }

    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32) {
        self.desired_yaw += delta_yaw;
        self.desired_pitch = (self.desired_pitch + delta_pitch).clamp(0.16, 1.48);
    }

    pub fn zoom(&mut self, scroll_delta: f32, cursor_world_hit: Option<[f32; 3]>, map: &MapData) {
        let factor = (-scroll_delta * 0.14).exp();
        let old_dist = self.desired_distance;
        self.desired_distance = (self.desired_distance * factor).clamp(32.0, 2800.0);

        // Zoom toward cursor point when zooming in.
        if scroll_delta > 0.0 && let Some(hit) = cursor_world_hit {
            let ratio = 1.0 - (self.desired_distance / old_dist);
            let h = Vec3::new(hit[0], self.desired_target.y, hit[2]);
            self.desired_target = self.desired_target.lerp(h, (ratio * 0.65).clamp(0.0, 0.35));
            self.desired_target.x = self.desired_target.x.clamp(20.0, map.size_m - 20.0);
            self.desired_target.z = self.desired_target.z.clamp(20.0, map.size_m - 20.0);
        }
    }

    pub fn update(&mut self, dt: f32, map: &MapData) {
        let smooth = 1.0 - (-dt * 12.0).exp();
        self.desired_target.y =
            map.sample_walkable_height(self.desired_target.x, self.desired_target.z);
        self.target = self.target.lerp(self.desired_target, smooth);
        self.yaw += (self.desired_yaw - self.yaw) * smooth;
        self.pitch += (self.desired_pitch - self.pitch) * smooth;
        self.distance += (self.desired_distance - self.distance) * smooth;
    }

    pub fn view_matrix(&self, map: &MapData) -> Mat4 {
        if let Some((eye, look)) = self.direct_pose {
            return look_at_rh(eye, look, Vec3::Y);
        }
        look_at_rh(self.eye_position_safe(map), self.target, Vec3::Y)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        let near = if self.direct_pose.is_some() {
            0.4
        } else {
            self.near
        };
        perspective_rh(self.fov_y_rad, aspect.max(0.1), near, self.far)
    }

    pub fn view_proj_matrix(&self, aspect: f32, map: &MapData) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix(map)
    }

    /// Computes a world-space ray `(origin, direction)` passing through screen pixel `(px, py)`.
    pub fn screen_ray(
        &self,
        px: f32,
        py: f32,
        width: f32,
        height: f32,
        map: &MapData,
    ) -> ([f32; 3], [f32; 3]) {
        let aspect = width / height.max(1.0);
        let ndc_x = (px / width.max(1.0)) * 2.0 - 1.0;
        let ndc_y = 1.0 - (py / height.max(1.0)) * 2.0;
        let inv_vp = self.view_proj_matrix(aspect, map).inverse();
        let near_pt = inv_vp.project_point3(Vec3::new(ndc_x, ndc_y, 0.0));
        let far_pt = inv_vp.project_point3(Vec3::new(ndc_x, ndc_y, 1.0));
        let dir = (far_pt - near_pt).normalize_or(Vec3::NEG_Y);
        (near_pt.to_array(), dir.to_array())
    }
}

/// Extracted frustum planes `(normal.xyz, d)` for fast chunk AABB culling.
pub struct Frustum {
    planes: [glam::Vec4; 6],
}

impl Frustum {
    pub fn from_view_proj(vp: Mat4) -> Self {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);
        let mut planes = [
            r3 + r0, // Left
            r3 - r0, // Right
            r3 + r1, // Bottom
            r3 - r1, // Top
            r2,      // Near (wgpu z in [0, 1])
            r3 - r2, // Far
        ];
        for p in &mut planes {
            let len = p.truncate().length();
            if len > 1e-6 {
                *p /= len;
            }
        }
        Self { planes }
    }

    pub fn intersects_aabb(&self, bmin: Vec3, bmax: Vec3) -> bool {
        for p in &self.planes {
            let n = p.truncate();
            let px = if n.x >= 0.0 { bmax.x } else { bmin.x };
            let py = if n.y >= 0.0 { bmax.y } else { bmin.y };
            let pz = if n.z >= 0.0 { bmax.z } else { bmin.z };
            if n.dot(Vec3::new(px, py, pz)) + p.w < 0.0 {
                return false;
            }
        }
        true
    }
}
