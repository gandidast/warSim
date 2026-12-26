struct ShadowUniforms {
    light_view_proj: mat4x4<f32>,
    time: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u_shadow: ShadowUniforms;

@group(1) @binding(0)
var t_fol_albedo: texture_2d_array<f32>;
@group(1) @binding(1)
var s_fol_shadow: sampler;

struct TerrainVsIn {
    @location(0) pos: vec3<f32>,
};

@vertex
fn vs_shadow_terrain(in: TerrainVsIn) -> @builtin(position) vec4<f32> {
    return u_shadow.light_view_proj * vec4<f32>(in.pos, 1.0);
}

struct InstVsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) wind_and_role: vec2<f32>,
    @location(5) mat_id: f32,
    @location(6) inst_pos_scale: vec4<f32>,
    @location(7) inst_rot_extra: vec4<f32>,
    @location(8) inst_tint_a: vec4<f32>,
    @location(9) inst_tint_b: vec4<f32>,
};

@vertex
fn vs_shadow_instanced(in: InstVsIn) -> @builtin(position) vec4<f32> {
    let yaw = in.inst_rot_extra.x;
    let s = vec3<f32>(in.inst_rot_extra.y, in.inst_rot_extra.z, in.inst_rot_extra.w);
    let cy = cos(yaw);
    let sy = sin(yaw);

    let local = in.pos * s;
    let rx = local.x * cy + local.z * sy;
    let rz = -local.x * sy + local.z * cy;
    let world_pos = in.inst_pos_scale.xyz + vec3<f32>(rx, local.y, rz);
    return u_shadow.light_view_proj * vec4<f32>(world_pos, 1.0);
}

struct FolShadowOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) mat_id: f32,
};

@vertex
fn vs_shadow_foliage(in: InstVsIn) -> FolShadowOut {
    let yaw = in.inst_rot_extra.x;
    let s = vec3<f32>(in.inst_rot_extra.y, in.inst_rot_extra.z, in.inst_rot_extra.w);
    let cy = cos(yaw);
    let sy = sin(yaw);

    let local = in.pos * s;
    let rx = local.x * cy + local.z * sy;
    let rz = -local.x * sy + local.z * cy;
    let world_pos = in.inst_pos_scale.xyz + vec3<f32>(rx, local.y, rz);

    var out: FolShadowOut;
    out.clip_pos = u_shadow.light_view_proj * vec4<f32>(world_pos, 1.0);
    out.uv = in.uv;
    out.mat_id = in.mat_id;
    return out;
}

@fragment
fn fs_shadow_foliage(in: FolShadowOut) {
    if (in.mat_id < 5.5 && in.mat_id >= -0.1) {
        let layer = i32(round(in.mat_id));
        let a = textureSample(t_fol_albedo, s_fol_shadow, in.uv, layer).a;
        if (a < 0.24) {
            discard;
        }
    }
}

struct UnitShadowIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) wind_and_role: vec2<f32>,
    @location(5) mat_id: f32,
    @location(6) m0: vec4<f32>,
    @location(7) m1: vec4<f32>,
    @location(8) m2: vec4<f32>,
    @location(9) m3: vec4<f32>,
    @location(10) tint_primary: vec4<f32>,
    @location(11) tint_secondary: vec4<f32>,
};

@vertex
fn vs_shadow_unit(in: UnitShadowIn) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    let wp = (model * vec4<f32>(in.pos, 1.0)).xyz;
    return u_shadow.light_view_proj * vec4<f32>(wp, 1.0);
}
