use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct InstVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub uv: [f32; 2],
    /// `x`: wind sway weight (`0.0` rigid, `0.2..1.0` foliage), `y`: tint role (`0` fixed, `1` wall/foliage, `2` roof).
    pub wind_and_role: [f32; 2],
    /// Texture array layer (`0..N` selects texture array layer, `<0.0` procedural/untextured vertex color).
    pub mat_id: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct InstanceRaw {
    pub pos_scale: [f32; 4], // xyz = world pos, w = unused/marker
    pub rot_scale: [f32; 4], // x = yaw rad, yzw = scale_xyz
    pub tint_a: [f32; 4],    // rgb = primary tint (wall or foliage)
    pub tint_b: [f32; 4],    // rgb = secondary tint (roof)
}

#[derive(Clone, Debug)]
pub struct MeshData {
    pub vertices: Vec<InstVertex>,
    pub indices: Vec<u32>,
}

impl Default for MeshData {
    fn default() -> Self {
        Self::new()
    }
}

impl MeshData {
    pub fn new() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_quad_uv(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        p3: Vec3,
        uv0: [f32; 2],
        uv1: [f32; 2],
        uv2: [f32; 2],
        uv3: [f32; 2],
        color: [f32; 3],
        wind: f32,
        role: f32,
        mat_id: f32,
    ) {
        let n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y).to_array();
        let base = self.vertices.len() as u32;
        for (p, uv) in [(p0, uv0), (p1, uv1), (p2, uv2), (p3, uv3)] {
            self.vertices.push(InstVertex {
                pos: p.to_array(),
                normal: n,
                color,
                uv,
                wind_and_role: [wind, role],
                mat_id,
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_quad_custom(
        &mut self,
        verts: [InstVertex; 4],
    ) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&verts);
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_quad(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        p3: Vec3,
        color: [f32; 3],
        wind: f32,
        role: f32,
    ) {
        self.push_quad_uv(
            p0,
            p1,
            p2,
            p3,
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
            color,
            wind,
            role,
            -1.0,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_tri_uv(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        uv0: [f32; 2],
        uv1: [f32; 2],
        uv2: [f32; 2],
        color: [f32; 3],
        wind: f32,
        role: f32,
        mat_id: f32,
    ) {
        let n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y).to_array();
        let base = self.vertices.len() as u32;
        for (p, uv) in [(p0, uv0), (p1, uv1), (p2, uv2)] {
            self.vertices.push(InstVertex {
                pos: p.to_array(),
                normal: n,
                color,
                uv,
                wind_and_role: [wind, role],
                mat_id,
            });
        }
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_textured_box(
        &mut self,
        center: Vec3,
        size: Vec3,
        color: [f32; 3],
        top_ao: f32,
        bot_ao: f32,
        wind: f32,
        role: f32,
        mat_id: f32,
        uv_tile_x: f32,
        uv_tile_y: f32,
        uv_tile_z: f32,
        top_mat_id: f32,
    ) {
        let h = size * 0.5;
        let x0 = center.x - h.x;
        let x1 = center.x + h.x;
        let y0 = center.y - h.y;
        let y1 = center.y + h.y;
        let z0 = center.z - h.z;
        let z1 = center.z + h.z;
        let top_c = [color[0] * top_ao, color[1] * top_ao, color[2] * top_ao];
        let side_c = [
            color[0] * (top_ao + bot_ao) * 0.5,
            color[1] * (top_ao + bot_ao) * 0.5,
            color[2] * (top_ao + bot_ao) * 0.5,
        ];
        self.push_quad_uv(
            Vec3::new(x0, y0, z1),
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x0, y1, z1),
            [0.0, 0.0],
            [uv_tile_x, 0.0],
            [uv_tile_x, uv_tile_y],
            [0.0, uv_tile_y],
            side_c,
            wind,
            role,
            mat_id,
        );
        self.push_quad_uv(
            Vec3::new(x1, y0, z0),
            Vec3::new(x0, y0, z0),
            Vec3::new(x0, y1, z0),
            Vec3::new(x1, y1, z0),
            [0.0, 0.0],
            [uv_tile_x, 0.0],
            [uv_tile_x, uv_tile_y],
            [0.0, uv_tile_y],
            side_c,
            wind,
            role,
            mat_id,
        );
        self.push_quad_uv(
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y1, z0),
            Vec3::new(x1, y1, z1),
            [0.0, 0.0],
            [uv_tile_z, 0.0],
            [uv_tile_z, uv_tile_y],
            [0.0, uv_tile_y],
            side_c,
            wind,
            role,
            mat_id,
        );
        self.push_quad_uv(
            Vec3::new(x0, y0, z0),
            Vec3::new(x0, y0, z1),
            Vec3::new(x0, y1, z1),
            Vec3::new(x0, y1, z0),
            [0.0, 0.0],
            [uv_tile_z, 0.0],
            [uv_tile_z, uv_tile_y],
            [0.0, uv_tile_y],
            side_c,
            wind,
            role,
            mat_id,
        );
        self.push_quad_uv(
            Vec3::new(x0, y1, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y1, z0),
            Vec3::new(x0, y1, z0),
            [0.0, 0.0],
            [uv_tile_x, 0.0],
            [uv_tile_x, uv_tile_z],
            [0.0, uv_tile_z],
            top_c,
            wind,
            role,
            top_mat_id,
        );
        self.push_quad(
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y0, z1),
            Vec3::new(x0, y0, z1),
            [color[0] * bot_ao, color[1] * bot_ao, color[2] * bot_ao],
            wind,
            role,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_box(
        &mut self,
        center: Vec3,
        size: Vec3,
        color: [f32; 3],
        top_ao: f32,
        bot_ao: f32,
        wind: f32,
        role: f32,
    ) {
        self.push_textured_box(
            center, size, color, top_ao, bot_ao, wind, role, -1.0, 1.0, 1.0, 1.0, -1.0,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_gable_roof(
        &mut self,
        center_xz: Vec2,
        y_eave: f32,
        y_ridge: f32,
        half_w: f32,
        half_d: f32,
        roof_color: [f32; 3],
        gable_color: [f32; 3],
        gable_mat_id: f32,
    ) {
        let cx = center_xz.x;
        let cz = center_xz.y;
        let oh_x = half_w + 0.045;
        let oh_z = half_d + 0.045;
        let l0 = Vec3::new(cx - oh_x, y_eave, cz - oh_z);
        let l1 = Vec3::new(cx - oh_x, y_eave, cz + oh_z);
        let r0 = Vec3::new(cx + oh_x, y_eave, cz - oh_z);
        let r1 = Vec3::new(cx + oh_x, y_eave, cz + oh_z);
        let t0 = Vec3::new(cx, y_ridge, cz - oh_z);
        let t1 = Vec3::new(cx, y_ridge, cz + oh_z);

        let uv_u = (half_d * 2.4).max(1.0);
        let uv_v = 1.6;
        self.push_quad_uv(
            l1,
            t1,
            t0,
            l0,
            [0.0, 0.0],
            [0.0, uv_v],
            [uv_u, uv_v],
            [uv_u, 0.0],
            roof_color,
            0.0,
            2.0,
            2.0,
        );
        self.push_quad_uv(
            r0,
            t0,
            t1,
            r1,
            [0.0, 0.0],
            [0.0, uv_v],
            [uv_u, uv_v],
            [uv_u, 0.0],
            roof_color,
            0.0,
            2.0,
            2.0,
        );
        self.push_tri_uv(
            Vec3::new(cx - half_w, y_eave, cz + half_d),
            Vec3::new(cx + half_w, y_eave, cz + half_d),
            Vec3::new(cx, y_ridge - 0.01, cz + half_d),
            [0.0, 0.0],
            [1.0, 0.0],
            [0.5, 0.7],
            gable_color,
            0.0,
            1.0,
            gable_mat_id,
        );
        self.push_tri_uv(
            Vec3::new(cx + half_w, y_eave, cz - half_d),
            Vec3::new(cx - half_w, y_eave, cz - half_d),
            Vec3::new(cx, y_ridge - 0.01, cz - half_d),
            [0.0, 0.0],
            [1.0, 0.0],
            [0.5, 0.7],
            gable_color,
            0.0,
            1.0,
            gable_mat_id,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_hipped_roof(
        &mut self,
        center_xz: Vec2,
        y_eave: f32,
        y_ridge: f32,
        half_w: f32,
        half_d: f32,
        ridge_len: f32,
        roof_color: [f32; 3],
    ) {
        let cx = center_xz.x;
        let cz = center_xz.y;
        let ox = half_w + 0.05;
        let oz = half_d + 0.05;
        let rl = ridge_len * 0.5;
        let bl = Vec3::new(cx - ox, y_eave, cz - oz);
        let br = Vec3::new(cx + ox, y_eave, cz - oz);
        let fl = Vec3::new(cx - ox, y_eave, cz + oz);
        let fr = Vec3::new(cx + ox, y_eave, cz + oz);
        let rt = Vec3::new(cx, y_ridge, cz - rl);
        let rf = Vec3::new(cx, y_ridge, cz + rl);

        self.push_quad_uv(
            fl, rf, rt, bl, [0.0, 0.0], [0.5, 1.5], [1.5, 1.5], [2.0, 0.0], roof_color, 0.0, 2.0, 2.0,
        );
        self.push_quad_uv(
            br, rt, rf, fr, [0.0, 0.0], [0.5, 1.5], [1.5, 1.5], [2.0, 0.0], roof_color, 0.0, 2.0, 2.0,
        );
        self.push_tri_uv(
            fl, fr, rf, [0.0, 0.0], [2.0, 0.0], [1.0, 1.4], roof_color, 0.0, 2.0, 2.0,
        );
        self.push_tri_uv(
            br, bl, rt, [0.0, 0.0], [2.0, 0.0], [1.0, 1.4], roof_color, 0.0, 2.0, 2.0,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_cone(
        &mut self,
        center: Vec3,
        radius: f32,
        height: f32,
        segments: u32,
        color: [f32; 3],
        wind_base: f32,
        wind_tip: f32,
        role: f32,
        mat_id: f32,
    ) {
        let tip = center + Vec3::new(0.0, height, 0.0);
        for i in 0..segments {
            let a0 = (i as f32 / segments as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segments as f32) * std::f32::consts::TAU;
            let p0 = center + Vec3::new(a0.cos() * radius, 0.0, a0.sin() * radius);
            let p1 = center + Vec3::new(a1.cos() * radius, 0.0, a1.sin() * radius);
            let shade = 0.85 + 0.15 * (a0.cos() * 0.5 + 0.5);
            let c_bot = [color[0] * 0.72 * shade, color[1] * 0.72 * shade, color[2] * 0.72 * shade];
            let c_top = [color[0] * 1.08, color[1] * 1.08, color[2] * 1.08];
            let n = (p1 - p0).cross(tip - p0).normalize_or(Vec3::Y);
            let out_dir = (p0 + p1 - center * 2.0).normalize_or(Vec3::X);
            let (q0, q1, norm) = if n.dot(out_dir) >= 0.0 {
                (p0, p1, n.to_array())
            } else {
                (p1, p0, (-n).to_array())
            };
            let base = self.vertices.len() as u32;
            self.vertices.push(InstVertex {
                pos: q0.to_array(),
                normal: norm,
                color: c_bot,
                uv: [0.0, 0.0],
                wind_and_role: [wind_base, role],
                mat_id,
            });
            self.vertices.push(InstVertex {
                pos: q1.to_array(),
                normal: norm,
                color: c_bot,
                uv: [1.0, 0.0],
                wind_and_role: [wind_base, role],
                mat_id,
            });
            self.vertices.push(InstVertex {
                pos: tip.to_array(),
                normal: norm,
                color: c_top,
                uv: [0.5, 2.0],
                wind_and_role: [wind_tip, role],
                mat_id,
            });
            self.indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_cylinder_mat(
        &mut self,
        base_center: Vec3,
        r_bot: f32,
        r_top: f32,
        height: f32,
        segments: u32,
        color: [f32; 3],
        wind_base: f32,
        wind_top: f32,
        role: f32,
        mat_id: f32,
        uv_v_scale: f32,
    ) {
        for i in 0..segments {
            let a0 = (i as f32 / segments as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segments as f32) * std::f32::consts::TAU;
            let u0 = i as f32 / segments as f32;
            let u1 = (i + 1) as f32 / segments as f32;
            let d0 = Vec3::new(a0.cos(), 0.0, a0.sin());
            let d1 = Vec3::new(a1.cos(), 0.0, a1.sin());
            let p0 = base_center + d0 * r_bot;
            let p1 = base_center + d1 * r_bot;
            let p2 = base_center + Vec3::new(0.0, height, 0.0) + d1 * r_top;
            let p3 = base_center + Vec3::new(0.0, height, 0.0) + d0 * r_top;
            let n0 = d0.to_array();
            let n1 = d1.to_array();
            let base = self.vertices.len() as u32;
            self.vertices.push(InstVertex {
                pos: p0.to_array(),
                normal: n0,
                color,
                uv: [u0, 0.0],
                wind_and_role: [wind_base, role],
                mat_id,
            });
            self.vertices.push(InstVertex {
                pos: p1.to_array(),
                normal: n1,
                color,
                uv: [u1, 0.0],
                wind_and_role: [wind_base, role],
                mat_id,
            });
            self.vertices.push(InstVertex {
                pos: p2.to_array(),
                normal: n1,
                color,
                uv: [u1, uv_v_scale],
                wind_and_role: [wind_top, role],
                mat_id,
            });
            self.vertices.push(InstVertex {
                pos: p3.to_array(),
                normal: n0,
                color,
                uv: [u0, uv_v_scale],
                wind_and_role: [wind_top, role],
                mat_id,
            });
            self.indices
                .extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_cylinder(
        &mut self,
        base_center: Vec3,
        r_bot: f32,
        r_top: f32,
        height: f32,
        segments: u32,
        color: [f32; 3],
        wind_base: f32,
        wind_top: f32,
        role: f32,
    ) {
        self.push_cylinder_mat(
            base_center,
            r_bot,
            r_top,
            height,
            segments,
            color,
            wind_base,
            wind_top,
            role,
            -1.0,
            1.0,
        );
    }

    /// Adds a tapered cylindrical branch segment from `start` to `end` with smooth UVs for bark textures.
    #[allow(clippy::too_many_arguments)]
    pub fn push_branch(
        &mut self,
        start: Vec3,
        end: Vec3,
        r_start: f32,
        r_end: f32,
        segments: u32,
        color: [f32; 3],
        wind_start: f32,
        wind_end: f32,
        mat_id: f32,
        uv_v_scale: f32,
    ) {
        let dir = (end - start).normalize_or(Vec3::Y);
        let ref_up = if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
        let side = dir.cross(ref_up).normalize_or(Vec3::X);
        let fwd = side.cross(dir).normalize_or(Vec3::Z);

        for i in 0..segments {
            let a0 = (i as f32 / segments as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segments as f32) * std::f32::consts::TAU;
            let u0 = i as f32 / segments as f32;
            let u1 = (i + 1) as f32 / segments as f32;
            let d0 = side * a0.cos() + fwd * a0.sin();
            let d1 = side * a1.cos() + fwd * a1.sin();

            let p0 = start + d0 * r_start;
            let p1 = start + d1 * r_start;
            let p2 = end + d1 * r_end;
            let p3 = end + d0 * r_end;
            let n0 = d0.to_array();
            let n1 = d1.to_array();

            let base = self.vertices.len() as u32;
            self.vertices.push(InstVertex {
                pos: p0.to_array(),
                normal: n0,
                color,
                uv: [u0, 0.0],
                wind_and_role: [wind_start, 0.0],
                mat_id,
            });
            self.vertices.push(InstVertex {
                pos: p1.to_array(),
                normal: n1,
                color,
                uv: [u1, 0.0],
                wind_and_role: [wind_start, 0.0],
                mat_id,
            });
            self.vertices.push(InstVertex {
                pos: p2.to_array(),
                normal: n1,
                color,
                uv: [u1, uv_v_scale],
                wind_and_role: [wind_end, 0.0],
                mat_id,
            });
            self.vertices.push(InstVertex {
                pos: p3.to_array(),
                normal: n0,
                color,
                uv: [u0, uv_v_scale],
                wind_and_role: [wind_end, 0.0],
                mat_id,
            });
            self.indices
                .extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
}
