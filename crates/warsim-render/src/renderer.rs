use crate::building_mesh::{
    build_altstadt_rowhouse_mesh, build_bridge_mesh, build_church_mesh,
    build_corner_townhouse_mesh, build_courtyard_shed_mesh, build_fachwerk_house_mesh,
    build_farmhouse_barn_mesh, build_fountain_mesh, build_garden_hedge_mesh, build_hay_bale_mesh,
    build_plattenbau_mesh, build_rathaus_mesh, build_ruin_mesh, build_shipping_container_mesh,
    build_stone_wall_mesh, build_street_lamp_mesh, build_suburban_house_mesh, build_warehouse_mesh,
};
use crate::camera::{Frustum, RtsCamera};
use crate::foliage_mesh::{
    build_grass_tuft_mesh, build_realistic_beech_mesh, build_realistic_birch_mesh,
    build_realistic_bush_mesh, build_realistic_oak_mesh, build_realistic_pine_mesh,
    build_river_reed_mesh,
};
use crate::lighting::LightingPreset;
use crate::mesh::{InstVertex, InstanceRaw, MeshData};
use crate::textures::{
    apply_biome_to_textures, building_tex::generate_building_textures,
    foliage_tex::generate_foliage_textures, road_tex::generate_road_textures,
    terrain_tex::generate_terrain_textures, upload_texture_array,
};
use crate::unit_mesh::{
    UnitMeshKind, build_ring_mesh, build_sphere_mesh, build_tactical_bridge_mesh,
    build_tracer_mesh, build_unit_mesh,
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use std::collections::HashMap;
use warsim_core::{
    Biome, Bridge, BuildingKind, ExplosionKind, LosField, MapData, NationId, PlayerId,
    ProjectileKind, PropKind, SimWorld, TerrainKind, TreeKind, UnitId, is_on_any_bridge_deck,
    sample_walkable_normal, sample_walkable_normal_with_temp, sample_walkable_y,
    sample_walkable_y_with_temp,
};
use wgpu::util::DeviceExt;

pub const MSAA_SAMPLE_COUNT: u32 = 4;
pub const SHADOW_MAP_SIZE: u32 = 1024;
const TERRAIN_CHUNKS_PER_SIDE: u32 = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct FrameUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub light_view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 4],
    pub sun_dir: [f32; 4],
    pub sun_color: [f32; 4],
    pub sky_zenith: [f32; 4],
    pub sky_horizon: [f32; 4],
    pub ground_ambient: [f32; 4],
    pub map_params: [f32; 4],
    pub los_params: [f32; 4],
    pub screen_params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ShadowUniforms {
    light_view_proj: [[f32; 4]; 4],
    time: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct TerrainVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct RoadVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    tangent: [f32; 3],
    uv: [f32; 2],
    layer: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct WaterVertex {
    pos: [f32; 3],
    depth_m: f32,
}

struct TerrainChunk {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    aabb_min: Vec3,
    aabb_max: Vec3,
}

/// Controls directional shadow map workload (useful for quieter fans / lower GPU draw).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ShadowQuality {
    #[default]
    High,
    Medium,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ShadowCacheKey {
    snapped_x: u32,
    snapped_z: u32,
    half_extent_q: i32,
    preset: LightingPreset,
    sim_sync_version: u32,
    building_damage_version: u32,
    map_version: u32,
    shadow_quality: ShadowQuality,
    draw_foliage_shadows: bool,
}

struct InstanceChunk {
    aabb_min: Vec3,
    aabb_max: Vec3,
    first_instance: u32,
    instance_count: u32,
}

struct InstancedBatch {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    instance_buffer: wgpu::Buffer,
    instance_count: u32,
    /// If true, skips shadow casting (e.g. tiny grass tufts & river reeds).
    casts_shadow: bool,
    chunks: Vec<InstanceChunk>,
    /// `0.0` = unlimited draw distance.
    max_draw_dist: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct UnitInstanceRaw {
    pub m0: [f32; 4],
    pub m1: [f32; 4],
    pub m2: [f32; 4],
    pub m3: [f32; 4],
    /// rgb = primary camo tint (sRGB), a = selection rim factor (0..1)
    pub tint_primary: [f32; 4],
    /// rgb = secondary camo tint (sRGB), a = wreck factor (0 = alive, 1 = wreck)
    pub tint_secondary: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct VfxInstanceRaw {
    pub m0: [f32; 4],
    pub m1: [f32; 4],
    pub m2: [f32; 4],
    pub m3: [f32; 4],
    /// rgb = HDR color, a = opacity
    pub color_alpha: [f32; 4],
}

struct GpuMeshPart {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

struct GpuUnitMesh {
    hull: GpuMeshPart,
    turret: Option<GpuMeshPart>,
    turret_pivot: [f32; 3],
}

struct DynamicUnitBatch {
    part_is_turret: bool,
    kind: UnitMeshKind,
    instances: Vec<UnitInstanceRaw>,
    instance_buffer: wgpu::Buffer,
    capacity: usize,
}

struct DynamicVfxBatch {
    mesh: GpuMeshPart,
    instances: Vec<VfxInstanceRaw>,
    instance_buffer: wgpu::Buffer,
    capacity: usize,
}

struct TerrainZoneRing {
    center_xz: [f32; 2],
    radius_m: f32,
    map_size_m: f32,
    batch: DynamicVfxBatch,
}

#[derive(Clone, Copy, Debug)]
pub struct OverlaySettings {
    pub contours: bool,
    pub passability: bool,
    pub los_active: bool,
    pub los_origin_xz: [f32; 2],
    pub los_radius_m: f32,
    pub weather_fog_mult: f32,
    pub weather_cloud_boost: f32,
    pub weather_sun_dim: f32,
    pub precip_intensity: f32,
    pub precip_is_snow: bool,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            contours: false,
            passability: false,
            los_active: false,
            los_origin_xz: [0.0, 0.0],
            los_radius_m: 1500.0,
            weather_fog_mult: 1.0,
            weather_cloud_boost: 0.0,
            weather_sun_dim: 1.0,
            precip_intensity: 0.0,
            precip_is_snow: false,
        }
    }
}

/// Custom `wgpu 30.0` 3D engine featuring:
/// - 4x MSAA + Alpha-to-Coverage botanical foliage + dappled alpha-tested leafy shadows
/// - Seamless mipmapped 16x-anisotropic PBR texture arrays (terrain 7L, road 2L, building 5L, foliage 8L)
/// - Height-based terrain blending, analytical farmland parcels & dual-scale anti-tiling
/// - Endless undulating horizon terrain skirt fading cleanly into atmospheric fog
/// - Crisp 3D alpha-feathered road ribbons clipped cleanly flush against every bridge abutment
/// - Realistic Central European town architecture (10 building types + 7 urban/rural props)
pub struct WorldRenderer {
    surface_format: wgpu::TextureFormat,
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    shadow_uniform_buffer: wgpu::Buffer,
    shadow_uniform_bind_group: wgpu::BindGroup,

    shadow_texture: wgpu::Texture,
    shadow_view: wgpu::TextureView,
    shadow_bind_group: wgpu::BindGroup,
    shadow_fol_bind_group: wgpu::BindGroup,

    terrain_alb_view: wgpu::TextureView,
    terrain_nrm_view: wgpu::TextureView,
    _terrain_alb_tex: wgpu::Texture,
    _terrain_nrm_tex: wgpu::Texture,
    road_bind_group: wgpu::BindGroup,
    _road_alb_tex: wgpu::Texture,
    _road_nrm_tex: wgpu::Texture,
    bld_bind_group: wgpu::BindGroup,
    _bld_alb_tex: wgpu::Texture,
    _bld_nrm_tex: wgpu::Texture,
    fol_bind_group: wgpu::BindGroup,
    _fol_alb_tex: wgpu::Texture,
    _fol_nrm_tex: wgpu::Texture,

    terrain_bgl: wgpu::BindGroupLayout,
    arr_pair_bgl: wgpu::BindGroupLayout,
    shadow_fol_bgl: wgpu::BindGroupLayout,
    shadow_sampler: wgpu::Sampler,
    current_biome: Biome,
    terrain_bind_group: wgpu::BindGroup,
    splat_tex: wgpu::Texture,
    tac_tex: wgpu::Texture,
    los_tex: wgpu::Texture,
    los_res: u32,
    linear_sampler: wgpu::Sampler,
    aniso_sampler: wgpu::Sampler,

    sky_pipeline: wgpu::RenderPipeline,
    horizon_pipeline: wgpu::RenderPipeline,
    terrain_pipeline: wgpu::RenderPipeline,
    road_pipeline: wgpu::RenderPipeline,
    instanced_pipeline: wgpu::RenderPipeline,
    foliage_pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    unit_pipeline: wgpu::RenderPipeline,
    vfx_alpha_pipeline: wgpu::RenderPipeline,
    vfx_additive_pipeline: wgpu::RenderPipeline,
    shadow_terrain_pipeline: wgpu::RenderPipeline,
    shadow_instanced_pipeline: wgpu::RenderPipeline,
    shadow_foliage_pipeline: wgpu::RenderPipeline,
    shadow_unit_pipeline: wgpu::RenderPipeline,

    unit_meshes: HashMap<UnitMeshKind, GpuUnitMesh>,
    unit_batches: Vec<DynamicUnitBatch>,
    temp_bridge_mesh: GpuMeshPart,
    temp_bridge_batch: DynamicUnitBatch,
    vfx_tracer_alpha: DynamicVfxBatch,
    vfx_tracer_add: DynamicVfxBatch,
    vfx_sphere_alpha: DynamicVfxBatch,
    vfx_sphere_add: DynamicVfxBatch,
    vfx_ring_alpha: DynamicVfxBatch,
    zone_rings: Vec<TerrainZoneRing>,

    msaa_color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    target_width: u32,
    target_height: u32,

    terrain_chunks: Vec<TerrainChunk>,
    horizon_vb: wgpu::Buffer,
    horizon_ib: wgpu::Buffer,
    horizon_index_count: u32,
    road_vb: Option<wgpu::Buffer>,
    road_ib: Option<wgpu::Buffer>,
    road_index_count: u32,
    solid_batches: Vec<InstancedBatch>,
    foliage_batches: Vec<InstancedBatch>,
    water_vb: Option<wgpu::Buffer>,
    water_ib: Option<wgpu::Buffer>,
    water_index_count: u32,
    pub map_size_m: f32,
    pub water_level: f32,
    pub tree_count: usize,
    pub building_count: usize,
    pub bridge_count: usize,
    pub time_sec: f32,
    pub shadow_quality: ShadowQuality,
    map_version: u32,
    sim_sync_version: u32,
    last_shadow_key: Option<ShadowCacheKey>,
    last_building_damage_version: u32,
}

impl WorldRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        map: &MapData,
    ) -> Self {
        let w = width.max(1);
        let h = height.max(1);

        let t_tex = std::time::Instant::now();
        let mut terrain_pbr = generate_terrain_textures();
        let road_pbr = generate_road_textures();
        let mut bld_pbr = generate_building_textures();
        let mut fol_pbr = generate_foliage_textures();
        apply_biome_to_textures(map.biome, &mut terrain_pbr, &mut fol_pbr, &mut bld_pbr);
        log::info!(
            "Generated {} PBR textures ({} terrain, {} road, {} building, {} foliage) in {:.0}ms",
            terrain_pbr.len() + road_pbr.len() + bld_pbr.len() + fol_pbr.len(),
            terrain_pbr.len(),
            road_pbr.len(),
            bld_pbr.len(),
            fol_pbr.len(),
            t_tex.elapsed().as_secs_f32() * 1000.0
        );

        let make_arr = |label_a: &str, label_n: &str, list: &[crate::textures::PbrTexture]| {
            let a_layers: Vec<&[u8]> = list.iter().map(|t| t.albedo.as_slice()).collect();
            let n_layers: Vec<&[u8]> = list.iter().map(|t| t.normal.as_slice()).collect();
            let ta = upload_texture_array(device, queue, label_a, &a_layers, 512, 512, false);
            let tn = upload_texture_array(device, queue, label_n, &n_layers, 512, 512, true);
            let va = ta.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            let vn = tn.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            (ta, tn, va, vn)
        };

        let (terrain_alb_tex, terrain_nrm_tex, terrain_alb_view, terrain_nrm_view) =
            make_arr("terrain_alb_arr", "terrain_nrm_arr", &terrain_pbr);
        let (road_alb_tex, road_nrm_tex, road_alb_view, road_nrm_view) =
            make_arr("road_alb_arr", "road_nrm_arr", &road_pbr);
        let (bld_alb_tex, bld_nrm_tex, bld_alb_view, bld_nrm_view) =
            make_arr("bld_alb_arr", "bld_nrm_arr", &bld_pbr);
        let (fol_alb_tex, fol_nrm_tex, fol_alb_view, fol_nrm_view) =
            make_arr("fol_alb_arr", "fol_nrm_arr", &fol_pbr);

        // Uniform buffers & bind groups.
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame_uniforms"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame_bg"),
            layout: &frame_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_buffer.as_entire_binding(),
            }],
        });

        let shadow_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow_uniforms"),
            size: std::mem::size_of::<ShadowUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_u_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_u_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let shadow_uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow_u_bg"),
            layout: &shadow_u_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: shadow_uniform_buffer.as_entire_binding(),
            }],
        });

        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow_depth_tex"),
            size: wgpu::Extent3d {
                width: SHADOW_MAP_SIZE,
                height: SHADOW_MAP_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow_cmp_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_sample_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow_sample_bg"),
            layout: &shadow_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });

        // Samplers.
        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear_clamp_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let aniso_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aniso_repeat_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let clamp_aniso_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("foliage_clamp_aniso"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let road_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("road_aniso_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });

        // Shadow foliage alpha-test bind group (group 1 of shadow_foliage_pipeline).
        let shadow_fol_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_fol_bgl"),
            entries: &[tex2d_arr_entry(0), sampler_entry(1)],
        });
        let shadow_fol_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow_fol_bg"),
            layout: &shadow_fol_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&fol_alb_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&clamp_aniso_sampler),
                },
            ],
        });

        let terrain_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain_bgl"),
            entries: &[
                tex2d_entry(0),
                tex2d_entry(1),
                tex2d_entry(2),
                tex2d_arr_entry(3),
                tex2d_arr_entry(4),
                sampler_entry(5),
                sampler_entry(6),
            ],
        });

        let arr_pair_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("arr_pair_bgl"),
            entries: &[tex2d_arr_entry(0), tex2d_arr_entry(1), sampler_entry(2)],
        });
        let road_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("road_bg"),
            layout: &arr_pair_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&road_alb_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&road_nrm_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&road_sampler),
                },
            ],
        });
        let bld_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bld_bg"),
            layout: &arr_pair_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&bld_alb_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&bld_nrm_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&aniso_sampler),
                },
            ],
        });
        let fol_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fol_bg"),
            layout: &arr_pair_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&fol_alb_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&fol_nrm_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&clamp_aniso_sampler),
                },
            ],
        });

        let los_res = 384u32;
        let los_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("los_mask_tex"),
            size: wgpu::Extent3d {
                width: los_res,
                height: los_res,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        // Compile all shaders.
        let sky_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/sky.wgsl").into()),
        });
        let horizon_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("horizon_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/horizon.wgsl").into()),
        });
        let terrain_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/terrain.wgsl").into()),
        });
        let road_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("road_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/road.wgsl").into()),
        });
        let inst_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("instanced_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/instanced.wgsl").into()),
        });
        let fol_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("foliage_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/foliage.wgsl").into()),
        });
        let water_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("water_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/water.wgsl").into()),
        });
        let shadow_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow_depth_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/shadow_depth.wgsl").into()),
        });
        let unit_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("unit_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/unit.wgsl").into()),
        });
        let vfx_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vfx_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/vfx.wgsl").into()),
        });

        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky_pl"),
            bind_group_layouts: &[Some(&frame_bgl)],
            immediate_size: 0,
        });
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky_pipeline"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState {
                module: &sky_mod,
                entry_point: Some("vs_sky"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_mod,
                entry_point: Some("fs_sky"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let terrain_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TerrainVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
        };
        let horizon_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("horizon_pipeline"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState {
                module: &horizon_mod,
                entry_point: Some("vs_horizon"),
                buffers: &[Some(terrain_vbl.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &horizon_mod,
                entry_point: Some("fs_horizon"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let terrain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain_pl"),
            bind_group_layouts: &[Some(&frame_bgl), Some(&shadow_bgl), Some(&terrain_bgl)],
            immediate_size: 0,
        });
        let terrain_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain_pipeline"),
            layout: Some(&terrain_layout),
            vertex: wgpu::VertexState {
                module: &terrain_mod,
                entry_point: Some("vs_terrain"),
                buffers: &[Some(terrain_vbl.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &terrain_mod,
                entry_point: Some("fs_terrain"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let road_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("road_pl"),
            bind_group_layouts: &[Some(&frame_bgl), Some(&shadow_bgl), Some(&arr_pair_bgl)],
            immediate_size: 0,
        });
        let road_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<RoadVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3,
                1 => Float32x3,
                2 => Float32x3,
                3 => Float32x2,
                4 => Float32
            ],
        };
        let road_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("road_pipeline"),
            layout: Some(&road_layout),
            vertex: wgpu::VertexState {
                module: &road_mod,
                entry_point: Some("vs_road"),
                buffers: &[Some(road_vbl)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &road_mod,
                entry_point: Some("fs_road"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: -2,
                    slope_scale: -1.5,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let inst_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3,
                1 => Float32x3,
                2 => Float32x3,
                3 => Float32x2,
                4 => Float32x2,
                5 => Float32
            ],
        };
        let inst_ibl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                6 => Float32x4,
                7 => Float32x4,
                8 => Float32x4,
                9 => Float32x4
            ],
        };

        let inst_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("inst_pl"),
            bind_group_layouts: &[Some(&frame_bgl), Some(&shadow_bgl), Some(&arr_pair_bgl)],
            immediate_size: 0,
        });
        let instanced_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("instanced_pipeline"),
            layout: Some(&inst_layout),
            vertex: wgpu::VertexState {
                module: &inst_mod,
                entry_point: Some("vs_instanced"),
                buffers: &[Some(inst_vbl.clone()), Some(inst_ibl.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &inst_mod,
                entry_point: Some("fs_instanced"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        // 4x MSAA Alpha-to-Coverage PBR Foliage pipeline!
        let foliage_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("foliage_pipeline"),
            layout: Some(&inst_layout),
            vertex: wgpu::VertexState {
                module: &fol_mod,
                entry_point: Some("vs_foliage"),
                buffers: &[Some(inst_vbl.clone()), Some(inst_ibl.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &fol_mod,
                entry_point: Some("fs_foliage"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: true,
            },
            multiview_mask: None,
            cache: None,
        });

        let water_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<WaterVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32],
        };
        let water_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water_pipeline"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState {
                module: &water_mod,
                entry_point: Some("vs_water"),
                buffers: &[Some(water_vbl)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &water_mod,
                entry_point: Some("fs_water"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let shadow_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_pl"),
            bind_group_layouts: &[Some(&shadow_u_bgl)],
            immediate_size: 0,
        });
        let shadow_terrain_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_terrain_pipeline"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shadow_mod,
                    entry_point: Some("vs_shadow_terrain"),
                    buffers: &[Some(terrain_vbl)],
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 1.8,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });
        let shadow_instanced_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_instanced_pipeline"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shadow_mod,
                    entry_point: Some("vs_shadow_instanced"),
                    buffers: &[Some(inst_vbl.clone()), Some(inst_ibl.clone())],
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 1,
                        slope_scale: 1.5,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        // Alpha-tested foliage shadow caster pipeline for dappled leafy shadows!
        let shadow_fol_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_fol_pl"),
            bind_group_layouts: &[Some(&shadow_u_bgl), Some(&shadow_fol_bgl)],
            immediate_size: 0,
        });
        let shadow_foliage_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_foliage_pipeline"),
                layout: Some(&shadow_fol_pl),
                vertex: wgpu::VertexState {
                    module: &shadow_mod,
                    entry_point: Some("vs_shadow_foliage"),
                    buffers: &[Some(inst_vbl.clone()), Some(inst_ibl)],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shadow_mod,
                    entry_point: Some("fs_shadow_foliage"),
                    targets: &[],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 1.6,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        // 3D Unit & VFX Vertex Layouts + Pipelines.
        let unit_ibl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<UnitInstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                6 => Float32x4,
                7 => Float32x4,
                8 => Float32x4,
                9 => Float32x4,
                10 => Float32x4,
                11 => Float32x4
            ],
        };
        let unit_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("unit_pl"),
            bind_group_layouts: &[Some(&frame_bgl), Some(&shadow_bgl)],
            immediate_size: 0,
        });
        let unit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("unit_pipeline"),
            layout: Some(&unit_pl),
            vertex: wgpu::VertexState {
                module: &unit_mod,
                entry_point: Some("vs_unit"),
                buffers: &[Some(inst_vbl.clone()), Some(unit_ibl.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &unit_mod,
                entry_point: Some("fs_unit"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let shadow_unit_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_unit_pipeline"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shadow_mod,
                    entry_point: Some("vs_shadow_unit"),
                    buffers: &[Some(inst_vbl.clone()), Some(unit_ibl)],
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 1,
                        slope_scale: 1.5,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        let vfx_ibl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<VfxInstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                6 => Float32x4,
                7 => Float32x4,
                8 => Float32x4,
                9 => Float32x4,
                10 => Float32x4
            ],
        };
        let vfx_alpha_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vfx_alpha_pipeline"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState {
                module: &vfx_mod,
                entry_point: Some("vs_vfx"),
                buffers: &[Some(inst_vbl.clone()), Some(vfx_ibl.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &vfx_mod,
                entry_point: Some("fs_vfx_alpha"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: -2,
                    slope_scale: -1.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let vfx_additive_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("vfx_additive_pipeline"),
                layout: Some(&sky_layout),
                vertex: wgpu::VertexState {
                    module: &vfx_mod,
                    entry_point: Some("vs_vfx"),
                    buffers: &[Some(inst_vbl), Some(vfx_ibl)],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &vfx_mod,
                    entry_point: Some("fs_vfx_additive"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: surface_format,
                        blend: Some(additive_blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: MSAA_SAMPLE_COUNT,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview_mask: None,
                cache: None,
            });

        // Pre-upload all 10 unit meshes & VFX primitives.
        let mut unit_meshes = HashMap::new();
        let mut unit_batches = Vec::new();
        for &kind in UnitMeshKind::all() {
            let pair = build_unit_mesh(kind);
            let hull_gpu = upload_mesh_part(device, &format!("unit_{kind:?}_hull"), &pair.hull);
            let turret_gpu = pair
                .turret
                .as_ref()
                .map(|tm| upload_mesh_part(device, &format!("unit_{kind:?}_turret"), tm));
            let has_turret = turret_gpu.is_some();
            unit_meshes.insert(
                kind,
                GpuUnitMesh {
                    hull: hull_gpu,
                    turret: turret_gpu,
                    turret_pivot: pair.turret_pivot,
                },
            );
            unit_batches.push(make_dynamic_unit_batch(device, kind, false, 16));
            if has_turret {
                unit_batches.push(make_dynamic_unit_batch(device, kind, true, 16));
            }
        }
        let temp_bridge_mesh =
            upload_mesh_part(device, "temp_bridge_mesh", &build_tactical_bridge_mesh());
        let temp_bridge_batch =
            make_dynamic_unit_batch(device, UnitMeshKind::BiberAvlb, false, 8);
        let vfx_tracer_alpha = make_dynamic_vfx_batch(device, "vfx_tracer_a", &build_tracer_mesh(), 32);
        let vfx_tracer_add = make_dynamic_vfx_batch(device, "vfx_tracer_add", &build_tracer_mesh(), 64);
        let vfx_sphere_alpha = make_dynamic_vfx_batch(device, "vfx_sphere_a", &build_sphere_mesh(8, 12), 128);
        let vfx_sphere_add = make_dynamic_vfx_batch(device, "vfx_sphere_add", &build_sphere_mesh(8, 12), 64);
        let vfx_ring_alpha = make_dynamic_vfx_batch(device, "vfx_ring_a", &build_ring_mesh(0.88, 1.0, 48), 48);

        let (msaa_color_view, depth_view) = create_render_targets(device, surface_format, w, h);
        let assets = build_map_gpu_assets(device, queue, map);
        let terrain_bind_group = make_terrain_bind_group(
            device,
            &terrain_bgl,
            &assets.splat_tex,
            &assets.tac_tex,
            &los_tex,
            &terrain_alb_view,
            &terrain_nrm_view,
            &linear_sampler,
            &aniso_sampler,
        );

        Self {
            surface_format,
            frame_buffer,
            frame_bind_group,
            shadow_uniform_buffer,
            shadow_uniform_bind_group,
            shadow_texture,
            shadow_view,
            shadow_bind_group,
            shadow_fol_bind_group,
            terrain_alb_view,
            terrain_nrm_view,
            _terrain_alb_tex: terrain_alb_tex,
            _terrain_nrm_tex: terrain_nrm_tex,
            road_bind_group,
            _road_alb_tex: road_alb_tex,
            _road_nrm_tex: road_nrm_tex,
            bld_bind_group,
            _bld_alb_tex: bld_alb_tex,
            _bld_nrm_tex: bld_nrm_tex,
            fol_bind_group,
            _fol_alb_tex: fol_alb_tex,
            _fol_nrm_tex: fol_nrm_tex,
            terrain_bgl,
            arr_pair_bgl,
            shadow_fol_bgl,
            shadow_sampler: linear_sampler.clone(),
            current_biome: map.biome,
            terrain_bind_group,
            splat_tex: assets.splat_tex,
            tac_tex: assets.tac_tex,
            los_tex,
            los_res,
            linear_sampler,
            aniso_sampler,
            sky_pipeline,
            horizon_pipeline,
            terrain_pipeline,
            road_pipeline,
            instanced_pipeline,
            foliage_pipeline,
            water_pipeline,
            unit_pipeline,
            vfx_alpha_pipeline,
            vfx_additive_pipeline,
            shadow_terrain_pipeline,
            shadow_instanced_pipeline,
            shadow_foliage_pipeline,
            shadow_unit_pipeline,
            unit_meshes,
            unit_batches,
            temp_bridge_mesh,
            temp_bridge_batch,
            vfx_tracer_alpha,
            vfx_tracer_add,
            vfx_sphere_alpha,
            vfx_sphere_add,
            vfx_ring_alpha,
            zone_rings: Vec::new(),
            msaa_color_view,
            depth_view,
            target_width: w,
            target_height: h,
            terrain_chunks: assets.chunks,
            horizon_vb: assets.horizon_vb,
            horizon_ib: assets.horizon_ib,
            horizon_index_count: assets.horizon_index_count,
            road_vb: assets.road_vb,
            road_ib: assets.road_ib,
            road_index_count: assets.road_index_count,
            solid_batches: assets.solid_batches,
            foliage_batches: assets.foliage_batches,
            water_vb: assets.water_vb,
            water_ib: assets.water_ib,
            water_index_count: assets.water_index_count,
            map_size_m: map.size_m,
            water_level: map.water_level,
            tree_count: map.trees.len(),
            building_count: map.buildings.len(),
            bridge_count: map.bridges.len(),
            time_sec: 0.0,
            shadow_quality: ShadowQuality::High,
            map_version: 1,
            sim_sync_version: 0,
            last_shadow_key: None,
            last_building_damage_version: 0,
        }
    }

    pub fn set_shadow_quality(&mut self, q: ShadowQuality) {
        if self.shadow_quality != q {
            self.shadow_quality = q;
            self.last_shadow_key = None;
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.target_width && h == self.target_height {
            return;
        }
        let (msaa_view, depth_view) = create_render_targets(device, self.surface_format, w, h);
        self.msaa_color_view = msaa_view;
        self.depth_view = depth_view;
        self.target_width = w;
        self.target_height = h;
    }

    pub fn upload_map(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, map: &MapData) {
        if map.biome != self.current_biome {
            let mut terrain_pbr = generate_terrain_textures();
            let mut bld_pbr = generate_building_textures();
            let mut fol_pbr = generate_foliage_textures();
            apply_biome_to_textures(map.biome, &mut terrain_pbr, &mut fol_pbr, &mut bld_pbr);
            let make_arr = |label_a: &str, label_n: &str, list: &[crate::textures::PbrTexture]| {
                let a_layers: Vec<&[u8]> = list.iter().map(|t| t.albedo.as_slice()).collect();
                let n_layers: Vec<&[u8]> = list.iter().map(|t| t.normal.as_slice()).collect();
                let ta = upload_texture_array(device, queue, label_a, &a_layers, 512, 512, false);
                let tn = upload_texture_array(device, queue, label_n, &n_layers, 512, 512, true);
                let va = ta.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                });
                let vn = tn.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                });
                (ta, tn, va, vn)
            };
            let (ta, tn, va, vn) = make_arr("terrain_alb_arr", "terrain_nrm_arr", &terrain_pbr);
            self._terrain_alb_tex = ta;
            self._terrain_nrm_tex = tn;
            self.terrain_alb_view = va;
            self.terrain_nrm_view = vn;

            let (ba, bn, bva, bvn) = make_arr("bld_alb_arr", "bld_nrm_arr", &bld_pbr);
            self.bld_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bld_arr_bg"),
                layout: &self.arr_pair_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&bva) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&bvn) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.aniso_sampler) },
                ],
            });
            self._bld_alb_tex = ba;
            self._bld_nrm_tex = bn;

            let (fa, fn_, fva, fvn) = make_arr("fol_alb_arr", "fol_nrm_arr", &fol_pbr);
            self.fol_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fol_arr_bg"),
                layout: &self.arr_pair_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&fva) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&fvn) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.aniso_sampler) },
                ],
            });
            self.shadow_fol_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shadow_fol_bg"),
                layout: &self.shadow_fol_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&fva) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.shadow_sampler) },
                ],
            });
            self._fol_alb_tex = fa;
            self._fol_nrm_tex = fn_;
            self.current_biome = map.biome;
        }
        let assets = build_map_gpu_assets(device, queue, map);
        self.terrain_bind_group = make_terrain_bind_group(
            device,
            &self.terrain_bgl,
            &assets.splat_tex,
            &assets.tac_tex,
            &self.los_tex,
            &self.terrain_alb_view,
            &self.terrain_nrm_view,
            &self.linear_sampler,
            &self.aniso_sampler,
        );
        self.splat_tex = assets.splat_tex;
        self.tac_tex = assets.tac_tex;
        self.terrain_chunks = assets.chunks;
        self.horizon_vb = assets.horizon_vb;
        self.horizon_ib = assets.horizon_ib;
        self.horizon_index_count = assets.horizon_index_count;
        self.road_vb = assets.road_vb;
        self.road_ib = assets.road_ib;
        self.road_index_count = assets.road_index_count;
        self.solid_batches = assets.solid_batches;
        self.foliage_batches = assets.foliage_batches;
        self.water_vb = assets.water_vb;
        self.water_ib = assets.water_ib;
        self.water_index_count = assets.water_index_count;
        self.map_size_m = map.size_m;
        self.water_level = map.water_level;
        self.tree_count = map.trees.len();
        self.building_count = map.buildings.len();
        self.bridge_count = map.bridges.len();
        self.last_building_damage_version = 0;
        self.map_version = self.map_version.wrapping_add(1);
        self.last_shadow_key = None;
    }

    pub fn upload_los_field(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, field: &LosField) {
        if field.grid_res != self.los_res {
            self.los_res = field.grid_res;
            self.los_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("los_mask_tex"),
                size: wgpu::Extent3d {
                    width: self.los_res,
                    height: self.los_res,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.terrain_bind_group = make_terrain_bind_group(
                device,
                &self.terrain_bgl,
                &self.splat_tex,
                &self.tac_tex,
                &self.los_tex,
                &self.terrain_alb_view,
                &self.terrain_nrm_view,
                &self.linear_sampler,
                &self.aniso_sampler,
            );
        }

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.los_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &field.values,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(field.grid_res),
                rows_per_image: Some(field.grid_res),
            },
            wgpu::Extent3d {
                width: field.grid_res,
                height: field.grid_res,
                depth_or_array_layers: 1,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        camera: &RtsCamera,
        map: &MapData,
        preset: LightingPreset,
        overlays: OverlaySettings,
    ) {
        let lp = preset.params();
        let aspect = self.target_width as f32 / self.target_height.max(1) as f32;
        let view_proj = camera.view_proj_matrix(aspect, map);
        let inv_view_proj = view_proj.inverse();
        let eye = camera.eye_position_safe(map);

        let half_extent = (camera.distance * 1.15).clamp(580.0, 1750.0);
        let texel_world = (half_extent * 2.0) / SHADOW_MAP_SIZE as f32;
        let snapped_x = (camera.target.x / texel_world).round() * texel_world;
        let snapped_z = (camera.target.z / texel_world).round() * texel_world;
        let shadow_center = Vec3::new(snapped_x, camera.target.y, snapped_z);
        let light_pos = shadow_center + lp.sun_dir * 2200.0;
        let light_view = crate::camera::look_at_rh(light_pos, shadow_center, Vec3::Y);
        let light_proj = crate::camera::orthographic_rh(
            -half_extent,
            half_extent,
            -half_extent,
            half_extent,
            100.0,
            4800.0,
        );
        let light_view_proj = light_proj * light_view;

        let fog_mix = ((overlays.weather_fog_mult - 1.0) / 3.0).clamp(0.0, 0.75);
        let mist_gray = [0.50f32, 0.54, 0.58];
        let horizon = [
            lp.sky_horizon[0] + (mist_gray[0] - lp.sky_horizon[0]) * fog_mix,
            lp.sky_horizon[1] + (mist_gray[1] - lp.sky_horizon[1]) * fog_mix,
            lp.sky_horizon[2] + (mist_gray[2] - lp.sky_horizon[2]) * fog_mix,
        ];
        let uniforms = FrameUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: inv_view_proj.to_cols_array_2d(),
            light_view_proj: light_view_proj.to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, self.time_sec],
            sun_dir: [lp.sun_dir.x, lp.sun_dir.y, lp.sun_dir.z, lp.shadow_bias],
            sun_color: [
                lp.sun_color[0],
                lp.sun_color[1],
                lp.sun_color[2],
                lp.sun_intensity * overlays.weather_sun_dim.clamp(0.25, 1.2),
            ],
            sky_zenith: [
                lp.sky_zenith[0],
                lp.sky_zenith[1],
                lp.sky_zenith[2],
                lp.fog_density * overlays.weather_fog_mult.max(0.5),
            ],
            sky_horizon: [horizon[0], horizon[1], horizon[2], lp.fog_height_falloff],
            ground_ambient: [
                lp.ground_ambient[0],
                lp.ground_ambient[1],
                lp.ground_ambient[2],
                lp.exposure,
            ],
            map_params: [
                self.map_size_m,
                if map.river_enabled { self.water_level } else { -1000.0 },
                if overlays.contours { 1.0 } else { 0.0 },
                if overlays.passability { 1.0 } else { 0.0 },
            ],
            los_params: [
                overlays.los_origin_xz[0],
                overlays.los_origin_xz[1],
                overlays.los_radius_m,
                if overlays.los_active { 1.0 } else { 0.0 },
            ],
            screen_params: [
                self.target_width as f32,
                self.target_height as f32,
                1.0 / SHADOW_MAP_SIZE as f32,
                (lp.cloud_amount + overlays.weather_cloud_boost).clamp(0.0, 1.0),
            ],
        };
        queue.write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&uniforms));

        let su = ShadowUniforms {
            light_view_proj: light_view_proj.to_cols_array_2d(),
            time: [self.time_sec, 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&self.shadow_uniform_buffer, 0, bytemuck::bytes_of(&su));

        // 1. Directional Shadow Map Pass with smart dirty-caching & chunked frustum culling!
        let draw_foliage_shadows =
            self.shadow_quality == ShadowQuality::High && camera.distance <= 900.0;
        let shadow_key = ShadowCacheKey {
            snapped_x: snapped_x.to_bits(),
            snapped_z: snapped_z.to_bits(),
            half_extent_q: (half_extent * 0.5).round() as i32,
            preset,
            sim_sync_version: self.sim_sync_version,
            building_damage_version: self.last_building_damage_version,
            map_version: self.map_version,
            shadow_quality: self.shadow_quality,
            draw_foliage_shadows,
        };
        if self.last_shadow_key != Some(shadow_key) {
            self.last_shadow_key = Some(shadow_key);
            if self.shadow_quality == ShadowQuality::Off {
                // Clear shadow depth once to 1.0 (fully lit) and skip all shadow draws.
                let _sp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow_clear_off"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.shadow_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            } else {
                let mut sp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow_pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.shadow_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                sp.set_bind_group(0, &self.shadow_uniform_bind_group, &[]);

                sp.set_pipeline(&self.shadow_terrain_pipeline);
                let shadow_frustum = Frustum::from_view_proj(light_view_proj);
                for chunk in &self.terrain_chunks {
                    if !shadow_frustum.intersects_aabb(chunk.aabb_min, chunk.aabb_max) {
                        continue;
                    }
                    sp.set_vertex_buffer(0, chunk.vertex_buffer.slice(..));
                    sp.set_index_buffer(chunk.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    sp.draw_indexed(0..chunk.index_count, 0, 0..1);
                }

                sp.set_pipeline(&self.shadow_instanced_pipeline);
                for b in &self.solid_batches {
                    if !b.casts_shadow || b.instance_count == 0 {
                        continue;
                    }
                    sp.set_vertex_buffer(0, b.vertex_buffer.slice(..));
                    sp.set_vertex_buffer(1, b.instance_buffer.slice(..));
                    sp.set_index_buffer(b.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    for c in &b.chunks {
                        if shadow_frustum.intersects_aabb(c.aabb_min, c.aabb_max) {
                            sp.draw_indexed(
                                0..b.index_count,
                                0,
                                c.first_instance..(c.first_instance + c.instance_count),
                            );
                        }
                    }
                }

                // Alpha-tested leafy shadows only on High quality & close/mid range.
                if draw_foliage_shadows {
                    sp.set_pipeline(&self.shadow_foliage_pipeline);
                    sp.set_bind_group(1, &self.shadow_fol_bind_group, &[]);
                    for b in &self.foliage_batches {
                        if !b.casts_shadow || b.instance_count == 0 {
                            continue;
                        }
                        sp.set_vertex_buffer(0, b.vertex_buffer.slice(..));
                        sp.set_vertex_buffer(1, b.instance_buffer.slice(..));
                        sp.set_index_buffer(b.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        for c in &b.chunks {
                            if shadow_frustum.intersects_aabb(c.aabb_min, c.aabb_max) {
                                sp.draw_indexed(
                                    0..b.index_count,
                                    0,
                                    c.first_instance..(c.first_instance + c.instance_count),
                                );
                            }
                        }
                    }
                }

                // Dynamic 3D Unit Shadows (hulls, turrets, squads & deployed temp bridges).
                sp.set_pipeline(&self.shadow_unit_pipeline);
                if !self.temp_bridge_batch.instances.is_empty() {
                    sp.set_vertex_buffer(0, self.temp_bridge_mesh.vertex_buffer.slice(..));
                    sp.set_vertex_buffer(1, self.temp_bridge_batch.instance_buffer.slice(..));
                    sp.set_index_buffer(
                        self.temp_bridge_mesh.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    sp.draw_indexed(
                        0..self.temp_bridge_mesh.index_count,
                        0,
                        0..self.temp_bridge_batch.instances.len() as u32,
                    );
                }
                for b in &self.unit_batches {
                    if b.instances.is_empty() {
                        continue;
                    }
                    if let Some(um) = self.unit_meshes.get(&b.kind) {
                        let part = if b.part_is_turret {
                            um.turret.as_ref()
                        } else {
                            Some(&um.hull)
                        };
                        if let Some(part) = part {
                            sp.set_vertex_buffer(0, part.vertex_buffer.slice(..));
                            sp.set_vertex_buffer(1, b.instance_buffer.slice(..));
                            sp.set_index_buffer(part.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                            sp.draw_indexed(0..part.index_count, 0, 0..b.instances.len() as u32);
                        }
                    }
                }
            }
        }

        // 2. Main 3D Scene Pass (4x MSAA -> Resolve).
        let frustum = Frustum::from_view_proj(view_proj);
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.msaa_color_view,
                    resolve_target: Some(target_view),
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.25,
                            g: 0.38,
                            b: 0.52,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            // Atmospheric Sky.
            rp.set_pipeline(&self.sky_pipeline);
            rp.set_bind_group(0, &self.frame_bind_group, &[]);
            rp.draw(0..3, 0..1);

            // Seamless Distant Horizon Terrain Skirt (eliminates floating tile edges!).
            rp.set_pipeline(&self.horizon_pipeline);
            rp.set_bind_group(0, &self.frame_bind_group, &[]);
            rp.set_vertex_buffer(0, self.horizon_vb.slice(..));
            rp.set_index_buffer(self.horizon_ib.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..self.horizon_index_count, 0, 0..1);

            // Height-Blended PBR Terrain.
            rp.set_pipeline(&self.terrain_pipeline);
            rp.set_bind_group(0, &self.frame_bind_group, &[]);
            rp.set_bind_group(1, &self.shadow_bind_group, &[]);
            rp.set_bind_group(2, &self.terrain_bind_group, &[]);
            for chunk in &self.terrain_chunks {
                if frustum.intersects_aabb(chunk.aabb_min, chunk.aabb_max) {
                    rp.set_vertex_buffer(0, chunk.vertex_buffer.slice(..));
                    rp.set_index_buffer(chunk.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    rp.draw_indexed(0..chunk.index_count, 0, 0..1);
                }
            }

            // Crisp 3D Road Ribbons (alpha-feathered shoulders, depth bias, flush against bridges).
            if let (Some(rvb), Some(rib)) = (&self.road_vb, &self.road_ib)
                && self.road_index_count > 0
            {
                rp.set_pipeline(&self.road_pipeline);
                rp.set_bind_group(0, &self.frame_bind_group, &[]);
                rp.set_bind_group(1, &self.shadow_bind_group, &[]);
                rp.set_bind_group(2, &self.road_bind_group, &[]);
                rp.set_vertex_buffer(0, rvb.slice(..));
                rp.set_index_buffer(rib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..self.road_index_count, 0, 0..1);
            }

            // Solid European Buildings, Bridges & Urban Props (chunk frustum-culled).
            rp.set_pipeline(&self.instanced_pipeline);
            rp.set_bind_group(0, &self.frame_bind_group, &[]);
            rp.set_bind_group(1, &self.shadow_bind_group, &[]);
            rp.set_bind_group(2, &self.bld_bind_group, &[]);
            for b in &self.solid_batches {
                if b.instance_count == 0 {
                    continue;
                }
                rp.set_vertex_buffer(0, b.vertex_buffer.slice(..));
                rp.set_vertex_buffer(1, b.instance_buffer.slice(..));
                rp.set_index_buffer(b.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                for c in &b.chunks {
                    if frustum.intersects_aabb(c.aabb_min, c.aabb_max) {
                        rp.draw_indexed(
                            0..b.index_count,
                            0,
                            c.first_instance..(c.first_instance + c.instance_count),
                        );
                    }
                }
            }

            // 3D Military Units, Infantry Squads & Deployed Temporary Bridges.
            rp.set_pipeline(&self.unit_pipeline);
            rp.set_bind_group(0, &self.frame_bind_group, &[]);
            rp.set_bind_group(1, &self.shadow_bind_group, &[]);
            if !self.temp_bridge_batch.instances.is_empty() {
                rp.set_vertex_buffer(0, self.temp_bridge_mesh.vertex_buffer.slice(..));
                rp.set_vertex_buffer(1, self.temp_bridge_batch.instance_buffer.slice(..));
                rp.set_index_buffer(
                    self.temp_bridge_mesh.index_buffer.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                rp.draw_indexed(
                    0..self.temp_bridge_mesh.index_count,
                    0,
                    0..self.temp_bridge_batch.instances.len() as u32,
                );
            }
            for b in &self.unit_batches {
                if b.instances.is_empty() {
                    continue;
                }
                if let Some(um) = self.unit_meshes.get(&b.kind) {
                    let part = if b.part_is_turret {
                        um.turret.as_ref()
                    } else {
                        Some(&um.hull)
                    };
                    if let Some(part) = part {
                        rp.set_vertex_buffer(0, part.vertex_buffer.slice(..));
                        rp.set_vertex_buffer(1, b.instance_buffer.slice(..));
                        rp.set_index_buffer(part.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        rp.draw_indexed(0..part.index_count, 0, 0..b.instances.len() as u32);
                    }
                }
            }

            // Alpha-to-Coverage Botanical Trees, Bushes, Grass Tufts & River Reeds (chunk frustum + distance culled!).
            rp.set_pipeline(&self.foliage_pipeline);
            rp.set_bind_group(0, &self.frame_bind_group, &[]);
            rp.set_bind_group(1, &self.shadow_bind_group, &[]);
            rp.set_bind_group(2, &self.fol_bind_group, &[]);
            for b in &self.foliage_batches {
                if b.instance_count == 0 {
                    continue;
                }
                let max_d2 = if b.max_draw_dist > 0.0 {
                    b.max_draw_dist * b.max_draw_dist
                } else {
                    f32::INFINITY
                };
                rp.set_vertex_buffer(0, b.vertex_buffer.slice(..));
                rp.set_vertex_buffer(1, b.instance_buffer.slice(..));
                rp.set_index_buffer(b.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                for c in &b.chunks {
                    if aabb_dist_sq(eye, c.aabb_min, c.aabb_max) > max_d2 {
                        continue;
                    }
                    if frustum.intersects_aabb(c.aabb_min, c.aabb_max) {
                        rp.draw_indexed(
                            0..b.index_count,
                            0,
                            c.first_instance..(c.first_instance + c.instance_count),
                        );
                    }
                }
            }

            // 4-Octave Flowing River Water.
            if let (Some(wvb), Some(wib)) = (&self.water_vb, &self.water_ib)
                && self.water_index_count > 0
            {
                rp.set_pipeline(&self.water_pipeline);
                rp.set_bind_group(0, &self.frame_bind_group, &[]);
                rp.set_vertex_buffer(0, wvb.slice(..));
                rp.set_index_buffer(wib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..self.water_index_count, 0, 0..1);
            }

            // Alpha-Blended VFX (ground selection/capture rings, smoke clouds, shock puffs).
            rp.set_pipeline(&self.vfx_alpha_pipeline);
            rp.set_bind_group(0, &self.frame_bind_group, &[]);
            for vb in [&self.vfx_ring_alpha, &self.vfx_sphere_alpha, &self.vfx_tracer_alpha] {
                if vb.instances.is_empty() {
                    continue;
                }
                rp.set_vertex_buffer(0, vb.mesh.vertex_buffer.slice(..));
                rp.set_vertex_buffer(1, vb.instance_buffer.slice(..));
                rp.set_index_buffer(vb.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..vb.mesh.index_count, 0, 0..vb.instances.len() as u32);
            }
            for zr in &self.zone_rings {
                if zr.batch.instances.is_empty() {
                    continue;
                }
                rp.set_vertex_buffer(0, zr.batch.mesh.vertex_buffer.slice(..));
                rp.set_vertex_buffer(1, zr.batch.instance_buffer.slice(..));
                rp.set_index_buffer(zr.batch.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..zr.batch.mesh.index_count, 0, 0..zr.batch.instances.len() as u32);
            }

            // Additive Glowing VFX (APFSDS/autocannon/ATGM tracers, muzzle flashes, fireballs).
            rp.set_pipeline(&self.vfx_additive_pipeline);
            rp.set_bind_group(0, &self.frame_bind_group, &[]);
            for vb in [&self.vfx_tracer_add, &self.vfx_sphere_add] {
                if vb.instances.is_empty() {
                    continue;
                }
                rp.set_vertex_buffer(0, vb.mesh.vertex_buffer.slice(..));
                rp.set_vertex_buffer(1, vb.instance_buffer.slice(..));
                rp.set_index_buffer(vb.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..vb.mesh.index_count, 0, 0..vb.instances.len() as u32);
            }
        }
    }

    pub fn clear_sim(&mut self) {
        for b in &mut self.unit_batches {
            b.instances.clear();
        }
        self.temp_bridge_batch.instances.clear();
        self.vfx_tracer_alpha.instances.clear();
        self.vfx_tracer_add.instances.clear();
        self.vfx_sphere_alpha.instances.clear();
        self.vfx_sphere_add.instances.clear();
        self.vfx_ring_alpha.instances.clear();
        for zr in &mut self.zone_rings {
            zr.batch.instances.clear();
        }
        self.sim_sync_version = self.sim_sync_version.wrapping_add(1);
    }

    /// Rebuilds the 10 building instance buffers whenever combat collapses or chars buildings.
    fn sync_building_damage(
        &mut self,
        device: &wgpu::Device,
        map: &MapData,
        building_hp: &[f32],
        building_max_hp: &[f32],
        version: u32,
    ) {
        if version == self.last_building_damage_version || self.solid_batches.len() < 10 {
            return;
        }
        self.last_building_damage_version = version;

        let mut buckets: [Vec<InstanceRaw>; 10] = Default::default();
        for (bi, b) in map.buildings.iter().enumerate() {
            let max_hp = building_max_hp.get(bi).copied().unwrap_or(0.0);
            let hp = building_hp.get(bi).copied().unwrap_or(max_hp);
            if max_hp > 0.0 && hp <= 0.0 {
                // Collapsed building -> charred low rubble in `ruin` batch (index 9)!
                let tint = srgb_to_linear([0.32, 0.30, 0.28]);
                buckets[9].push(InstanceRaw {
                    pos_scale: [b.pos[0], b.pos[1], b.pos[2], 1.0],
                    rot_scale: [b.yaw, b.size[0], (b.size[1] * 0.44).max(2.6), b.size[2]],
                    tint_a: [tint[0], tint[1], tint[2], 1.0],
                    tint_b: [tint[0] * 0.78, tint[1] * 0.78, tint[2] * 0.78, 1.0],
                });
                continue;
            }
            let dmg_dim = if max_hp > 0.0 && hp <= max_hp * 0.55 {
                0.60
            } else {
                1.0
            };
            let wc = srgb_to_linear(b.wall_color);
            let rc = srgb_to_linear(b.roof_color);
            let inst = InstanceRaw {
                pos_scale: [b.pos[0], b.pos[1], b.pos[2], 1.0],
                rot_scale: [b.yaw, b.size[0], b.size[1], b.size[2]],
                tint_a: [wc[0] * dmg_dim, wc[1] * dmg_dim, wc[2] * dmg_dim, 1.0],
                tint_b: [rc[0] * dmg_dim, rc[1] * dmg_dim, rc[2] * dmg_dim, 1.0],
            };
            let idx = match b.kind {
                BuildingKind::AltstadtRowhouse => 0,
                BuildingKind::FachwerkHouse => 1,
                BuildingKind::CornerTownhouse => 2,
                BuildingKind::Rathaus => 3,
                BuildingKind::SuburbanHouse => 4,
                BuildingKind::PlattenbauBlock => 5,
                BuildingKind::FarmhouseBarn => 6,
                BuildingKind::Church => 7,
                BuildingKind::IndustrialWarehouse => 8,
                BuildingKind::HilltopRuin => 9,
            };
            buckets[idx].push(inst);
        }

        let dummy = [InstanceRaw {
            pos_scale: [0.0, -9999.0, 0.0, 0.0],
            rot_scale: [0.0, 0.0, 0.0, 0.0],
            tint_a: [1.0; 4],
            tint_b: [1.0; 4],
        }];
        for (idx, list) in buckets.iter().enumerate() {
            let (sorted, chunks) = sort_instances_into_chunks(list, map.size_m, 34.0, 14.0);
            let bytes: &[u8] = if sorted.is_empty() {
                bytemuck::cast_slice(&dummy)
            } else {
                bytemuck::cast_slice(sorted.as_slice())
            };
            self.solid_batches[idx].instance_buffer =
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("bld_damaged_ib"),
                    contents: bytes,
                    usage: wgpu::BufferUsages::VERTEX,
                });
            self.solid_batches[idx].instance_count = sorted.len() as u32;
            self.solid_batches[idx].chunks = chunks;
        }
    }

    /// Uploads current simulation state (units, turrets, squads, tracers, explosions, smoke, rings,
    /// minefields, recon drones, damaged building ruins, targeting reticle, and rain/snow weather).
    /// Pass `viewer_player = Some(player)` for Fog of War, or `None` to draw everything.
    /// Pass `hidden_unit = Some(uid)` in First-Person POV so the controlled unit never blocks its own camera!
    #[allow(clippy::too_many_arguments)]
    pub fn sync_sim(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sim: &SimWorld,
        map: &MapData,
        selected_units: &[UnitId],
        viewer_player: Option<PlayerId>,
        hidden_unit: Option<UnitId>,
        camera_eye: Option<Vec3>,
        target_ring: Option<([f32; 2], f32, [f32; 4])>,
    ) {
        self.clear_sim();
        self.sync_building_damage(
            device,
            map,
            &sim.building_hp,
            &sim.building_max_hp,
            sim.building_damage_version,
        );

        // 1. Units (terrain-aligned hulls, independent turrets + recoil, 5-soldier squads).
        for unit in &sim.units {
            if unit.is_embarked() || hidden_unit == Some(unit.id) {
                continue;
            }
            if let Some(viewer) = viewer_player
                && !sim.is_unit_visible_to(unit, viewer)
            {
                continue;
            }

            let kind = UnitMeshKind::from_silhouette_id(&unit.archetype.silhouette_id);
            let badge = match unit.nation {
                NationId::Germany => &sim.deu_cfg.badge,
                NationId::Russia => &sim.rus_cfg.badge,
            };
            let selected = selected_units.contains(&unit.id) && unit.alive;
            let sel_rim = if selected {
                1.0
            } else if unit.hit_flash > 0.05 {
                (unit.hit_flash * 1.4).min(1.0)
            } else {
                0.0
            };
            let wreck_f = if unit.alive { 0.0 } else { 1.0 };

            let up = Vec3::from_array(sample_walkable_normal_with_temp(
                map,
                &sim.temp_bridges,
                unit.pos[0],
                unit.pos[2],
            ))
            .normalize_or(Vec3::Y);

            if kind.is_infantry() {
                if !unit.alive {
                    continue;
                }
                let soldier_count = ((unit.hp_frac() * 5.0).ceil() as usize).clamp(1, 5);
                let offsets: [[f32; 2]; 5] = [
                    [0.0, 2.2],
                    [-2.4, 0.3],
                    [2.4, 0.3],
                    [-1.6, -2.0],
                    [1.6, -2.0],
                ];
                let cy = unit.hull_yaw.cos();
                let sy = unit.hull_yaw.sin();
                for off in offsets.iter().take(soldier_count) {
                    let wx = unit.pos[0] + off[0] * cy + off[1] * sy;
                    let wz = unit.pos[2] - off[0] * sy + off[1] * cy;
                    let wy = sample_walkable_y_with_temp(map, &sim.temp_bridges, wx, wz);
                    let m = Mat4::from_translation(Vec3::new(wx, wy, wz))
                        * Mat4::from_rotation_y(unit.turret_yaw)
                        * Mat4::from_scale(Vec3::splat(1.75));
                    let cols = m.to_cols_array_2d();
                    push_unit_instance(
                        &mut self.unit_batches,
                        kind,
                        false,
                        UnitInstanceRaw {
                            m0: cols[0],
                            m1: cols[1],
                            m2: cols[2],
                            m3: cols[3],
                            tint_primary: [badge.primary_camo[0], badge.primary_camo[1], badge.primary_camo[2], sel_rim],
                            tint_secondary: [badge.secondary_camo[0], badge.secondary_camo[1], badge.secondary_camo[2], 0.0],
                        },
                    );
                }
                // Compact squad selection ring
                if selected {
                    let gy = sample_walkable_y_with_temp(
                        map,
                        &sim.temp_bridges,
                        unit.pos[0],
                        unit.pos[2],
                    ) + 0.35;
                    let rm = aligned_basis(Vec3::new(unit.pos[0], gy, unit.pos[2]), up, 0.0, Vec3::splat(5.8));
                    let ac = sim.player_accent_color(unit.owner);
                    self.vfx_ring_alpha.instances.push(make_vfx_raw(rm, [ac[0], ac[1], ac[2], 0.85]));
                }
                continue;
            }

            let veh_scale = if kind.is_aircraft() {
                1.75f32
            } else if kind.is_helicopter() {
                1.35f32
            } else {
                1.32f32
            };
            let on_any_br =
                is_on_any_bridge_deck(map, &sim.temp_bridges, unit.pos[0], unit.pos[2]).is_some();
            let raw_terrain_y = map.sample_height(unit.pos[0], unit.pos[2]);
            let is_swimming = unit.archetype.is_amphibious
                && !on_any_br
                && map.river_enabled
                && raw_terrain_y < map.water_level - 0.1;
            let gy = if is_swimming {
                (map.water_level - 0.35).max(raw_terrain_y)
            } else {
                sample_walkable_y_with_temp(map, &sim.temp_bridges, unit.pos[0], unit.pos[2])
            };
            let wy = gy + unit.altitude_m;
            let hull_mat = if kind.is_aircraft() && unit.altitude_m > 2.0 {
                let vel = Vec3::from_array(unit.vel);
                let dir = if vel.length_squared() > 9.0 {
                    vel.normalize()
                } else {
                    Vec3::new(unit.hull_yaw.sin(), 0.0, unit.hull_yaw.cos())
                };
                orient_along_dir(Vec3::new(unit.pos[0], wy, unit.pos[2]), dir, Vec3::splat(veh_scale))
                    * Mat4::from_rotation_z(unit.bank_angle)
            } else if kind.is_helicopter() && unit.altitude_m > 1.0 {
                let spd = (unit.vel[0] * unit.vel[0] + unit.vel[2] * unit.vel[2]).sqrt();
                let pitch_down = (spd * 0.0045).clamp(0.0, 0.22);
                Mat4::from_translation(Vec3::new(unit.pos[0], wy, unit.pos[2]))
                    * Mat4::from_rotation_y(unit.hull_yaw)
                    * Mat4::from_rotation_x(pitch_down)
                    * Mat4::from_scale(Vec3::splat(veh_scale))
            } else if is_swimming {
                // Keep swimming amphibious hulls level on the water plane.
                Mat4::from_translation(Vec3::new(unit.pos[0], gy, unit.pos[2]))
                    * Mat4::from_rotation_y(unit.hull_yaw)
                    * Mat4::from_scale(Vec3::splat(veh_scale))
            } else {
                aligned_basis(
                    Vec3::new(unit.pos[0], gy, unit.pos[2]),
                    up,
                    unit.hull_yaw,
                    Vec3::splat(veh_scale),
                )
            };
            // White foamy wake puffs behind moving swimming amphibious vehicles.
            if is_swimming && unit.alive && unit.cur_speed_mps > 0.6 {
                let fwd = Vec3::new(unit.hull_yaw.sin(), 0.0, unit.hull_yaw.cos());
                let right = Vec3::new(unit.hull_yaw.cos(), 0.0, -unit.hull_yaw.sin());
                let t_wake = self.time_sec;
                for side in [-1.0f32, 1.0] {
                    let phase = ((t_wake * 1.4 + if side > 0.0 { 0.5 } else { 0.0 }) % 1.0).max(0.0);
                    let wpos = Vec3::new(unit.pos[0], map.water_level + 0.12, unit.pos[2])
                        - fwd * (4.2 + phase * 5.8)
                        + right * (side * (1.8 + phase * 2.4));
                    let wm = Mat4::from_translation(wpos)
                        * Mat4::from_scale(Vec3::new(1.2 + phase * 1.4, 0.35, 1.4 + phase * 1.6));
                    self.vfx_sphere_alpha.instances.push(make_vfx_raw(
                        wm,
                        [0.86, 0.92, 0.96, (1.0 - phase) * 0.48],
                    ));
                }
            }
            let hc = hull_mat.to_cols_array_2d();
            push_unit_instance(
                &mut self.unit_batches,
                kind,
                false,
                UnitInstanceRaw {
                    m0: hc[0],
                    m1: hc[1],
                    m2: hc[2],
                    m3: hc[3],
                    tint_primary: [badge.primary_camo[0], badge.primary_camo[1], badge.primary_camo[2], sel_rim],
                    tint_secondary: [badge.secondary_camo[0], badge.secondary_camo[1], badge.secondary_camo[2], wreck_f],
                },
            );

            // Twin dynamic multi-layer afterburners, wingtip contrails, and Mach vapor cone on supersonic jets.
            if kind.is_aircraft() && unit.alive && unit.altitude_m > 4.0 {
                let jet_rot = Mat4::from_rotation_y(unit.hull_yaw)
                    * Mat4::from_rotation_z(unit.bank_angle);
                let fwd = (jet_rot * Vec3::Z.extend(0.0)).truncate().normalize_or_zero();
                let right = (jet_rot * Vec3::X.extend(0.0)).truncate().normalize_or_zero();
                let base_pos = Vec3::new(unit.pos[0], wy, unit.pos[2]);
                let ab = unit.afterburner.clamp(0.25, 1.0);
                let pulse = 0.90 + 0.10 * (self.time_sec * 34.0 + unit.id.0 as f32).sin();
                let plume_len = (3.5 + ab * 8.0) * pulse;
                let core_len = plume_len * 0.52;
                for sx in [-1.32f32, 1.32] {
                    // Outer orange-violet plume
                    let outer_pos = base_pos - fwd * (13.0 + plume_len * 0.35) + right * sx;
                    let outer_m = orient_along_dir(
                        outer_pos,
                        -fwd,
                        Vec3::new(0.72 + ab * 0.35, 0.72 + ab * 0.35, plume_len),
                    );
                    self.vfx_tracer_add.instances.push(make_vfx_raw(
                        outer_m,
                        [3.4, 1.45 + ab * 0.65, 2.8 + ab * 2.2, 0.88],
                    ));
                    // Hot white-cyan core
                    let core_pos = base_pos - fwd * (12.6 + core_len * 0.30) + right * sx;
                    let core_m = orient_along_dir(
                        core_pos,
                        -fwd,
                        Vec3::new(0.40 + ab * 0.18, 0.40 + ab * 0.18, core_len),
                    );
                    self.vfx_tracer_add.instances.push(make_vfx_raw(
                        core_m,
                        [2.8, 3.4, 4.8, 0.96],
                    ));
                }
                // Wingtip vortex / condensation contrails when pulling G or flying fast.
                if unit.bank_angle.abs() > 0.22 || unit.cur_speed_mps > 195.0 {
                    let c_alpha = ((unit.bank_angle.abs() * 0.65)
                        + ((unit.cur_speed_mps - 185.0) * 0.004))
                        .clamp(0.14, 0.46);
                    for side in [-1.0f32, 1.0] {
                        let tip = base_pos - fwd * 14.5 + right * (side * 8.6);
                        let cm = orient_along_dir(tip, -fwd, Vec3::new(0.32, 0.32, 22.0));
                        self.vfx_sphere_alpha.instances.push(make_vfx_raw(
                            cm,
                            [0.92, 0.96, 1.0, c_alpha],
                        ));
                    }
                }
                // Subtle transonic / Mach vapor flash puff.
                if unit.cur_speed_mps > 265.0 {
                    let m_phase = ((self.time_sec * 3.8 + unit.id.0 as f32 * 0.7) % 1.0).max(0.0);
                    let m_pos = base_pos - fwd * (1.2 + m_phase * 3.0);
                    let m_rad = 4.6 + m_phase * 2.8;
                    let m_mat = orient_along_dir(m_pos, -fwd, Vec3::new(m_rad, m_rad, 0.55));
                    self.vfx_ring_alpha.instances.push(make_vfx_raw(
                        m_mat,
                        [0.92, 0.97, 1.0, (1.0 - m_phase) * 0.26],
                    ));
                }
            }

            if let Some(um) = self.unit_meshes.get(&kind)
                && um.turret.is_some()
            {
                let rel_yaw = if kind.is_helicopter() {
                    unit.rotor_angle
                } else {
                    unit.turret_yaw - unit.hull_yaw
                };
                let recoil_z = if kind.is_helicopter() {
                    0.0
                } else {
                    -(unit.recoil * 0.48).clamp(0.0, 0.65)
                };
                let turret_mat = hull_mat
                    * Mat4::from_translation(Vec3::from_array(um.turret_pivot))
                    * Mat4::from_rotation_y(rel_yaw)
                    * Mat4::from_translation(Vec3::new(0.0, 0.0, recoil_z));
                let tc = turret_mat.to_cols_array_2d();
                push_unit_instance(
                    &mut self.unit_batches,
                    kind,
                    true,
                    UnitInstanceRaw {
                        m0: tc[0],
                        m1: tc[1],
                        m2: tc[2],
                        m3: tc[3],
                        tint_primary: [badge.primary_camo[0], badge.primary_camo[1], badge.primary_camo[2], sel_rim],
                        tint_secondary: [badge.secondary_camo[0], badge.secondary_camo[1], badge.secondary_camo[2], wreck_f],
                    },
                );
            }

            if selected {
                let ring_r = if kind.is_helicopter() { 9.5 } else { 7.2 };
                let rm = aligned_basis(Vec3::new(unit.pos[0], gy + 0.35, unit.pos[2]), up, 0.0, Vec3::splat(ring_r));
                let ac = sim.player_accent_color(unit.owner);
                self.vfx_ring_alpha.instances.push(make_vfx_raw(rm, [ac[0], ac[1], ac[2], 0.88]));
            }

            // Rising dark smoke column over destroyed burning wrecks.
            if !unit.alive {
                let t = self.time_sec;
                for p in 0..4 {
                    let phase = ((t * 0.35 + p as f32 * 0.25 + unit.id.0 as f32 * 0.17) % 1.0).max(0.0);
                    let sy_pos = gy + 2.2 + phase * 18.0;
                    let drift_x = (phase * 4.5) + (t * 0.8 + p as f32).sin() * 0.9;
                    let drift_z = phase * 2.4;
                    let rad = 1.6 + phase * 4.2;
                    let alpha = (1.0 - phase) * 0.48;
                    let sm = Mat4::from_translation(Vec3::new(unit.pos[0] + drift_x, sy_pos, unit.pos[2] + drift_z))
                        * Mat4::from_scale(Vec3::splat(rad));
                    self.vfx_sphere_alpha.instances.push(make_vfx_raw(sm, [0.06, 0.055, 0.052, alpha]));
                }
            }
        }

        // 2. Terrain-Hugging Capture Zone Perimeter Rings (snapped cleanly to terrain/bridges!).
        if sim.zones.is_empty() {
            self.zone_rings.clear();
        } else {
            let mut next_rings = Vec::with_capacity(sim.zones.len());
            let mut old = std::mem::take(&mut self.zone_rings);
            for (i, zone) in sim.zones.iter().enumerate() {
                let color = if zone.contested {
                    [1.0, 0.58, 0.10, 0.72]
                } else if let Some(op) = zone.owner_player {
                    let ac = sim.player_accent_color(op);
                    [ac[0], ac[1], ac[2], 0.68]
                } else {
                    match zone.owner {
                        Some(NationId::Germany) => [0.95, 0.78, 0.16, 0.68],
                        Some(NationId::Russia) => [0.90, 0.22, 0.20, 0.68],
                        None => [0.88, 0.91, 0.95, 0.58],
                    }
                };
                let mut reused = if i < old.len()
                    && (old[i].center_xz[0] - zone.center[0]).abs() < 0.05
                    && (old[i].center_xz[1] - zone.center[1]).abs() < 0.05
                    && (old[i].radius_m - zone.radius_m).abs() < 0.05
                    && (old[i].map_size_m - map.size_m).abs() < 0.05
                {
                    let mut r = old.swap_remove(i);
                    r.batch.instances.clear();
                    r
                } else {
                    let mesh = build_terrain_zone_ring_mesh(map, zone.center, zone.radius_m, 72);
                    TerrainZoneRing {
                        center_xz: zone.center,
                        radius_m: zone.radius_m,
                        map_size_m: map.size_m,
                        batch: make_dynamic_vfx_batch(device, "zone_ring", &mesh, 4),
                    }
                };
                reused
                    .batch
                    .instances
                    .push(make_vfx_raw(Mat4::IDENTITY, color));
                upload_dynamic_vfx(device, queue, &mut reused.batch);
                next_rings.push(reused);
            }
            self.zone_rings = next_rings;
        }

        // 3. Ballistic Projectiles & Glowing Tracers.
        for proj in &sim.projectiles {
            let pos = Vec3::from_array(proj.pos);
            let vel = Vec3::from_array(proj.vel);
            let dir = vel.normalize_or(Vec3::Z);
            let (len, rad, col) = match proj.kind {
                ProjectileKind::Apfsds => (18.0, 2.2, [3.8, 1.85, 0.25, 1.0]),
                ProjectileKind::Autocannon => (9.5, 1.45, [3.6, 1.25, 0.16, 0.95]),
                ProjectileKind::Atgm => (11.0, 2.4, [4.2, 0.68, 0.12, 1.0]),
                ProjectileKind::SmallArms => (6.0, 0.8, [2.8, 1.7, 0.35, 0.85]),
                ProjectileKind::ArtilleryHe => (16.0, 3.0, [4.4, 0.95, 0.14, 1.0]),
                ProjectileKind::ArtillerySmoke => (12.0, 2.4, [1.8, 1.85, 1.9, 0.9]),
                ProjectileKind::SamMissile => (14.0, 2.5, [4.5, 3.2, 2.6, 1.0]),
                ProjectileKind::AamMissile => (18.0, 2.7, [2.6, 4.4, 5.2, 1.0]),
                ProjectileKind::BombCluster => (10.0, 3.4, [4.8, 1.35, 0.18, 1.0]),
                ProjectileKind::AaTracer => (13.0, 1.75, [4.4, 2.1, 0.28, 0.98]),
            };
            let tm = orient_along_dir(pos, dir, Vec3::new(rad, rad, len));
            self.vfx_tracer_add.instances.push(make_vfx_raw(tm, col));
            if matches!(
                proj.kind,
                ProjectileKind::Atgm
                    | ProjectileKind::ArtilleryHe
                    | ProjectileKind::SamMissile
                    | ProjectileKind::AamMissile
            ) {
                let tail = pos - dir * (len * 0.72);
                let sm = Mat4::from_translation(tail) * Mat4::from_scale(Vec3::splat(2.1));
                self.vfx_sphere_alpha.instances.push(make_vfx_raw(sm, [0.85, 0.82, 0.76, 0.48]));
            }
        }

        // 4. Defensive & Artillery Smoke Clouds (9-puff lush billowing clusters).
        for sc in &sim.smoke_clouds {
            let life = (sc.age / sc.duration.max(0.01)).clamp(0.0, 1.0);
            let fade = if life < 0.08 {
                life / 0.08
            } else if life > 0.78 {
                (1.0 - life) / 0.22
            } else {
                1.0
            };
            let r = sc.radius_m.max(2.0);
            let base = Vec3::from_array(sc.pos);
            let puffs: [(f32, f32, f32, f32); 9] = [
                (0.0, 0.24, 0.0, 0.92),
                (0.46, 0.16, 0.28, 0.78),
                (-0.48, 0.18, 0.22, 0.82),
                (0.24, 0.20, -0.46, 0.76),
                (-0.28, 0.14, -0.44, 0.74),
                (0.16, 0.56, 0.12, 0.72),
                (-0.20, 0.48, -0.16, 0.68),
                (0.36, 0.42, -0.20, 0.64),
                (-0.34, 0.36, 0.32, 0.66),
            ];
            for (ox, oy, oz, sr) in puffs {
                let p = base + Vec3::new(ox * r, oy * r, oz * r);
                let sm = Mat4::from_translation(p) * Mat4::from_scale(Vec3::splat(r * sr));
                self.vfx_sphere_alpha.instances.push(make_vfx_raw(sm, [0.84, 0.85, 0.86, 0.48 * fade]));
            }
        }

        // 5. Explosions, Ricochets & Muzzle Flashes.
        for ex in &sim.explosions {
            let t = (ex.age / ex.duration.max(0.01)).clamp(0.0, 1.0);
            let inv = 1.0 - t;
            let pos = Vec3::from_array(ex.pos);
            match ex.kind {
                ExplosionKind::MuzzleFlash => {
                    let r = ex.radius_m * (0.45 + t * 0.9);
                    let m = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(r));
                    self.vfx_sphere_add.instances.push(make_vfx_raw(m, [5.5, 3.3, 1.0, inv]));
                }
                ExplosionKind::ArmorRicochet => {
                    let r = ex.radius_m * (0.3 + t * 1.1);
                    let m = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(r));
                    self.vfx_sphere_add.instances.push(make_vfx_raw(m, [4.8, 4.2, 2.2, inv * 0.9]));
                }
                ExplosionKind::ApsIntercept => {
                    let r = ex.radius_m * (0.35 + t * 1.15);
                    let m = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(r));
                    self.vfx_sphere_add.instances.push(make_vfx_raw(m, [2.2, 5.2, 6.5, inv]));
                }
                ExplosionKind::ArmorPenetration | ExplosionKind::HeBlast | ExplosionKind::UnitDestroyed => {
                    let grow = 0.25 + (t.powf(0.45)) * 1.05;
                    let r_core = ex.radius_m * grow;
                    let m_core = Mat4::from_translation(pos + Vec3::Y * (r_core * 0.22))
                        * Mat4::from_scale(Vec3::splat(r_core));
                    let glow = match ex.kind {
                        ExplosionKind::UnitDestroyed => [6.5, 2.2, 0.45, inv.powf(0.75)],
                        ExplosionKind::HeBlast => [5.8, 2.6, 0.55, inv.powf(0.85)],
                        _ => [5.2, 2.8, 0.75, inv],
                    };
                    self.vfx_sphere_add.instances.push(make_vfx_raw(m_core, glow));
                    let r_dust = ex.radius_m * (0.4 + t * 1.35);
                    let m_dust = Mat4::from_translation(pos + Vec3::Y * (r_dust * 0.42))
                        * Mat4::from_scale(Vec3::splat(r_dust));
                    self.vfx_sphere_alpha.instances.push(make_vfx_raw(m_dust, [0.16, 0.14, 0.12, inv * 0.62]));
                }
            }
        }

        // 6. Visible Minefields (terrain-aligned warning ring + metallic mine discs).
        for mf in &sim.minefields {
            if let Some(viewer) = viewer_player {
                let is_enemy_mf = sim.are_enemies(viewer, mf.owner);
                let team_bit = 1u8 << (sim.player_team(viewer) & 7);
                let spotted = (mf.spotted_mask & team_bit) != 0
                    || (!sim.is_multiplayer && mf.spotted_by_enemy);
                if is_enemy_mf && !spotted {
                    continue;
                }
            }
            let gy = sample_walkable_y(map, mf.center[0], mf.center[1]);
            let up = Vec3::from_array(sample_walkable_normal(map, mf.center[0], mf.center[1]))
                .normalize_or(Vec3::Y);
            let is_enemy = viewer_player.is_some_and(|v| sim.are_enemies(v, mf.owner));
            let col = if is_enemy {
                [0.96, 0.22, 0.18, 0.65]
            } else {
                [0.95, 0.72, 0.14, 0.55]
            };
            let rm = aligned_basis(
                Vec3::new(mf.center[0], gy + 0.42, mf.center[1]),
                up,
                0.0,
                Vec3::splat(mf.radius_m),
            );
            self.vfx_ring_alpha.instances.push(make_vfx_raw(rm, col));
            for ci in 0..mf.charges {
                let a = ci as f32 * 1.57 + mf.id as f32 * 0.7;
                let r_off = mf.radius_m * 0.42;
                let mx = mf.center[0] + a.cos() * r_off;
                let mz = mf.center[1] + a.sin() * r_off;
                let my = sample_walkable_y(map, mx, mz);
                let mm = Mat4::from_translation(Vec3::new(mx, my + 0.35, mz))
                    * Mat4::from_scale(Vec3::new(1.3, 0.45, 1.3));
                self.vfx_sphere_alpha.instances.push(make_vfx_raw(mm, [0.10, 0.11, 0.12, 0.92]));
            }
        }

        // 7. Recon Drones (light-gray UAV cross-wing silhouette + ground cyan scan ring).
        for drone in &sim.drones {
            let dp = Vec3::from_array(drone.pos);
            let fwd = Vec3::new(drone.yaw.sin(), 0.0, drone.yaw.cos());
            let right = Vec3::new(drone.yaw.cos(), 0.0, -drone.yaw.sin());
            let fuselage = orient_along_dir(dp, fwd, Vec3::new(0.85, 0.6, 4.8));
            let wings = orient_along_dir(dp, right, Vec3::new(0.35, 0.25, 7.6));
            self.vfx_tracer_alpha.instances.push(make_vfx_raw(fuselage, [0.78, 0.84, 0.90, 0.95]));
            self.vfx_tracer_alpha.instances.push(make_vfx_raw(wings, [0.72, 0.80, 0.88, 0.95]));

            let pulse = 0.24 + 0.12 * (self.time_sec * 2.4 + drone.id as f32).sin().abs();
            let gy = sample_walkable_y(map, drone.center[0], drone.center[1]);
            let rm = aligned_basis(
                Vec3::new(drone.center[0], gy + 0.5, drone.center[1]),
                Vec3::Y,
                0.0,
                Vec3::splat(130.0),
            );
            self.vfx_ring_alpha.instances.push(make_vfx_raw(rm, [0.22, 0.88, 0.96, pulse]));
        }

        // 8. Rising rubble smoke over collapsed buildings (capped at 16 for perf).
        let mut rubble_smoked = 0usize;
        let t = self.time_sec;
        for (bi, b) in map.buildings.iter().enumerate() {
            if rubble_smoked >= 16 {
                break;
            }
            let max_hp = sim.building_max_hp.get(bi).copied().unwrap_or(0.0);
            let hp = sim.building_hp.get(bi).copied().unwrap_or(max_hp);
            if max_hp > 0.0 && hp <= 0.0 {
                rubble_smoked += 1;
                for p in 0..2 {
                    let phase = ((t * 0.22 + p as f32 * 0.5 + bi as f32 * 0.19) % 1.0).max(0.0);
                    let sy = b.pos[1] + 2.5 + phase * 14.0;
                    let sm = Mat4::from_translation(Vec3::new(
                        b.pos[0] + phase * 4.0,
                        sy,
                        b.pos[2] + phase * 2.0,
                    )) * Mat4::from_scale(Vec3::splat(2.2 + phase * 4.8));
                    self.vfx_sphere_alpha
                        .instances
                        .push(make_vfx_raw(sm, [0.22, 0.21, 0.20, (1.0 - phase) * 0.34]));
                }
            }
        }

        // 9. Ground Targeting Reticle Ring (AirStrike / ReconDrone / Minefield / FirePos).
        if let Some((xz, rad, col)) = target_ring {
            let gy = sample_walkable_y(map, xz[0], xz[1]);
            let up = Vec3::from_array(sample_walkable_normal(map, xz[0], xz[1]))
                .normalize_or(Vec3::Y);
            let rm = aligned_basis(Vec3::new(xz[0], gy + 0.55, xz[1]), up, 0.0, Vec3::splat(rad.max(8.0)));
            self.vfx_ring_alpha.instances.push(make_vfx_raw(rm, col));
            let inner = aligned_basis(Vec3::new(xz[0], gy + 0.60, xz[1]), up, 0.0, Vec3::splat((rad * 0.25).max(4.0)));
            self.vfx_ring_alpha.instances.push(make_vfx_raw(inner, [col[0], col[1], col[2], (col[3] * 1.2).min(1.0)]));
        }

        // 10. Animated Rain / Snow precipitation around camera eye!
        let precip = sim.weather_visuals().3;
        if let Some(eye) = camera_eye
            && precip > 0.05
        {
            let count = (140.0 * precip).round() as usize;
            let is_snow = map.biome == Biome::AlpineWinter;
            let span = 150.0f32;
            let h_span = 70.0f32;
            let hash01 = |n: u32| -> f32 {
                let mut x = n.wrapping_mul(747796405).wrapping_add(2891336453);
                x = ((x >> ((x >> 28).wrapping_add(4))) ^ x).wrapping_mul(277803737);
                ((x ^ (x >> 22)) & 0xFFFF) as f32 / 65535.0
            };
            for i in 0..count {
                let fi = i as u32;
                let hx = hash01(fi * 3 + 1);
                let hy = hash01(fi * 3 + 2);
                let hz = hash01(fi * 3 + 3);
                if is_snow {
                    let drift_x = (t * 3.8 + hx * span + (t * 0.9 + fi as f32).sin() * 2.5).rem_euclid(span) - span * 0.5;
                    let fall_y = (hy * h_span - t * 6.5).rem_euclid(h_span) - h_span * 0.45;
                    let drift_z = (hz * span + t * 2.2).rem_euclid(span) - span * 0.5;
                    let pos = eye + Vec3::new(drift_x, fall_y, drift_z);
                    let m = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(0.35 + (hx * 0.25)));
                    self.vfx_sphere_alpha.instances.push(make_vfx_raw(m, [0.92, 0.95, 1.0, 0.52 * precip]));
                } else {
                    let ox = (hx * span + t * 8.0).rem_euclid(span) - span * 0.5;
                    let oy = (hy * h_span - t * 48.0).rem_euclid(h_span) - h_span * 0.45;
                    let oz = (hz * span + t * 3.0).rem_euclid(span) - span * 0.5;
                    let pos = eye + Vec3::new(ox, oy, oz);
                    let dir = Vec3::new(0.16, -1.0, 0.06).normalize();
                    let m = orient_along_dir(pos, dir, Vec3::new(0.08, 0.08, 3.6));
                    self.vfx_tracer_alpha.instances.push(make_vfx_raw(m, [0.68, 0.78, 0.90, 0.36 * precip]));
                }
            }
        }

        // Sync deployed temporary bridges into dynamic GPU batch.
        for tb in &sim.temp_bridges {
            let s = Vec2::from_array(tb.start);
            let e = Vec2::from_array(tb.end);
            let diff = e - s;
            let len = diff.length().max(1.0);
            let mid = (s + e) * 0.5;
            let yaw = diff.x.atan2(diff.y);
            let hp_frac = (tb.hp / tb.max_hp.max(1.0)).clamp(0.0, 1.0);
            let base_col = match tb.nation {
                NationId::Germany => [0.36, 0.42, 0.30],
                NationId::Russia => [0.32, 0.38, 0.28],
            };
            let shade = 0.42 + 0.58 * hp_frac;
            let bm = Mat4::from_translation(Vec3::new(mid.x, tb.deck_y + 0.15, mid.y))
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_scale(Vec3::new(tb.width, 1.0, len));
            let cols = bm.to_cols_array_2d();
            self.temp_bridge_batch.instances.push(UnitInstanceRaw {
                m0: cols[0],
                m1: cols[1],
                m2: cols[2],
                m3: cols[3],
                tint_primary: [base_col[0] * shade, base_col[1] * shade, base_col[2] * shade, 0.0],
                tint_secondary: [0.22 * shade, 0.24 * shade, 0.22 * shade, (1.0 - hp_frac) * 0.6],
            });
        }

        // Upload all dynamic GPU instance buffers (auto-grow if needed).
        for b in &mut self.unit_batches {
            upload_dynamic_units(device, queue, b);
        }
        upload_dynamic_units(device, queue, &mut self.temp_bridge_batch);
        upload_dynamic_vfx(device, queue, &mut self.vfx_tracer_alpha);
        upload_dynamic_vfx(device, queue, &mut self.vfx_tracer_add);
        upload_dynamic_vfx(device, queue, &mut self.vfx_sphere_alpha);
        upload_dynamic_vfx(device, queue, &mut self.vfx_sphere_add);
        upload_dynamic_vfx(device, queue, &mut self.vfx_ring_alpha);
        self.sim_sync_version = self.sim_sync_version.wrapping_add(1);
    }

    pub fn shadow_texture_size(&self) -> u32 {
        self.shadow_texture.width()
    }
}

struct MapGpuAssets {
    splat_tex: wgpu::Texture,
    tac_tex: wgpu::Texture,
    chunks: Vec<TerrainChunk>,
    horizon_vb: wgpu::Buffer,
    horizon_ib: wgpu::Buffer,
    horizon_index_count: u32,
    road_vb: Option<wgpu::Buffer>,
    road_ib: Option<wgpu::Buffer>,
    road_index_count: u32,
    solid_batches: Vec<InstancedBatch>,
    foliage_batches: Vec<InstancedBatch>,
    water_vb: Option<wgpu::Buffer>,
    water_ib: Option<wgpu::Buffer>,
    water_index_count: u32,
}

fn tex2d_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn tex2d_arr_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn create_render_targets(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> (wgpu::TextureView, wgpu::TextureView) {
    let size = wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    };
    let msaa_color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("msaa_color"),
        size,
        mip_level_count: 1,
        sample_count: MSAA_SAMPLE_COUNT,
        dimension: wgpu::TextureDimension::D2,
        format: color_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene_depth"),
        size,
        mip_level_count: 1,
        sample_count: MSAA_SAMPLE_COUNT,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    (
        msaa_color.create_view(&wgpu::TextureViewDescriptor::default()),
        depth.create_view(&wgpu::TextureViewDescriptor::default()),
    )
}

#[allow(clippy::too_many_arguments)]
fn make_terrain_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    splat_tex: &wgpu::Texture,
    tac_tex: &wgpu::Texture,
    los_tex: &wgpu::Texture,
    alb_arr_view: &wgpu::TextureView,
    nrm_arr_view: &wgpu::TextureView,
    linear_sampler: &wgpu::Sampler,
    aniso_sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terrain_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &splat_tex.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(
                    &tac_tex.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(
                    &los_tex.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(alb_arr_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(nrm_arr_view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(linear_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(aniso_sampler),
            },
        ],
    })
}

fn build_map_gpu_assets(device: &wgpu::Device, queue: &wgpu::Queue, map: &MapData) -> MapGpuAssets {
    let sr = map.surface_res;
    let s_count = (sr * sr) as usize;
    let mut splat_rgba = vec![0u8; s_count * 4];
    let mut tac_rgba = vec![0u8; s_count * 4];
    let spacing = map.surface_spacing();
    let seed_byte = ((map.seed.wrapping_mul(2654435761) >> 24) & 0xFF) as u8;

    for iz in 0..sr {
        let z = (iz as f32 + 0.5) * spacing;
        for ix in 0..sr {
            let x = (ix as f32 + 0.5) * spacing;
            let idx = (iz * sr + ix) as usize;
            let tk = map.terrain_kind[idx];

            let w_forest = map.forest_density[idx];
            let w_farm = if map.field_id[idx] > 0 { 255 } else { 0 };
            let w_cobble = if tk == TerrainKind::UrbanPavement { 245 } else { 0 };
            let w_bank = if tk == TerrainKind::RiverBed { 255 } else { 0 };

            splat_rgba[idx * 4] = w_forest;
            splat_rgba[idx * 4 + 1] = w_farm;
            splat_rgba[idx * 4 + 2] = w_cobble;
            splat_rgba[idx * 4 + 3] = w_bank;

            tac_rgba[idx * 4] = (map.passability_score(x, z) * 255.0).clamp(0.0, 255.0) as u8;
            tac_rgba[idx * 4 + 1] = (map.cover_score(x, z) * 255.0).clamp(0.0, 255.0) as u8;
            tac_rgba[idx * 4 + 2] = map.road_mask[idx];
            tac_rgba[idx * 4 + 3] = seed_byte;
        }
    }

    let make_tex_desc = |label: &'static str| wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: sr,
            height: sr,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    };
    let splat_tex = device.create_texture(&make_tex_desc("terrain_splat_tex"));
    let tac_tex = device.create_texture(&make_tex_desc("terrain_tac_tex"));

    let upload = |tex: &wgpu::Texture, bytes: &[u8]| {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(sr * 4),
                rows_per_image: Some(sr),
            },
            wgpu::Extent3d {
                width: sr,
                height: sr,
                depth_or_array_layers: 1,
            },
        );
    };
    upload(&splat_tex, &splat_rgba);
    upload(&tac_tex, &tac_rgba);

    let chunks = build_terrain_chunks(device, map);
    let (horizon_vb, horizon_ib, horizon_index_count) = build_horizon_skirt_mesh(device, map);
    let (road_vb, road_ib, road_index_count) = build_road_ribbon_mesh(device, map);

    // Foliage batches (Alpha-to-Coverage PBR).
    let mut oaks = Vec::new();
    let mut beeches = Vec::new();
    let mut birches = Vec::new();
    let mut pines = Vec::new();
    let mut bushes = Vec::new();
    for t in &map.trees {
        let inst = InstanceRaw {
            pos_scale: [t.pos[0], t.pos[1], t.pos[2], 0.0], // 0.0 = never distance-fade trees
            rot_scale: [t.yaw, t.scale, t.scale, t.scale],
            tint_a: [t.tint[0], t.tint[1], t.tint[2], 1.0],
            tint_b: [1.0, 1.0, 1.0, 1.0],
        };
        match t.kind {
            TreeKind::Oak => oaks.push(inst),
            TreeKind::Beech => beeches.push(inst),
            TreeKind::Birch => birches.push(inst),
            TreeKind::Pine => pines.push(inst),
            TreeKind::HedgerowBush => bushes.push(inst),
        }
    }

    let mut grass_tufts = Vec::new();
    let mut reeds = Vec::new();
    let mut hedges = Vec::new();
    let mut stone_walls = Vec::new();
    let mut lamps = Vec::new();
    let mut sheds = Vec::new();
    let mut fountains = Vec::new();
    let mut containers = Vec::new();
    let mut hay_bales = Vec::new();

    for p in &map.props {
        let tc = srgb_to_linear(p.tint);
        let fade_dist = match p.kind {
            PropKind::GrassTuft => 560.0,
            PropKind::RiverReed => 880.0,
            _ => 0.0,
        };
        let inst = InstanceRaw {
            pos_scale: [p.pos[0], p.pos[1], p.pos[2], fade_dist],
            rot_scale: [p.yaw, p.scale[0], p.scale[1], p.scale[2]],
            tint_a: [tc[0], tc[1], tc[2], 1.0],
            tint_b: [1.0, 1.0, 1.0, 1.0],
        };
        match p.kind {
            PropKind::GrassTuft => grass_tufts.push(inst),
            PropKind::RiverReed => reeds.push(inst),
            PropKind::GardenHedge => hedges.push(inst),
            PropKind::StoneWall => stone_walls.push(inst),
            PropKind::StreetLamp => lamps.push(inst),
            PropKind::CourtyardShed => sheds.push(inst),
            PropKind::Fountain => fountains.push(inst),
            PropKind::ShippingContainer => containers.push(inst),
            PropKind::HayBale => hay_bales.push(inst),
        }
    }

    let foliage_batches = vec![
        make_chunked_batch(device, "oak", &build_realistic_oak_mesh(), &oaks, true, map.size_m, 26.0, 12.0, 0.0),
        make_chunked_batch(device, "beech", &build_realistic_beech_mesh(), &beeches, true, map.size_m, 26.0, 12.0, 0.0),
        make_chunked_batch(device, "birch", &build_realistic_birch_mesh(), &birches, true, map.size_m, 24.0, 10.0, 0.0),
        make_chunked_batch(device, "pine", &build_realistic_pine_mesh(), &pines, true, map.size_m, 30.0, 10.0, 0.0),
        make_chunked_batch(device, "bush", &build_realistic_bush_mesh(), &bushes, true, map.size_m, 10.0, 6.0, 1400.0),
        make_chunked_batch(device, "grass_tuft", &build_grass_tuft_mesh(), &grass_tufts, false, map.size_m, 4.0, 3.0, 580.0),
        make_chunked_batch(device, "river_reed", &build_river_reed_mesh(), &reeds, false, map.size_m, 6.0, 3.0, 900.0),
    ];

    // Building & solid urban prop batches.
    let mut altstadt = Vec::new();
    let mut fachwerk = Vec::new();
    let mut corner = Vec::new();
    let mut rathaus = Vec::new();
    let mut suburban = Vec::new();
    let mut plattenbau = Vec::new();
    let mut farm = Vec::new();
    let mut churches = Vec::new();
    let mut warehouses = Vec::new();
    let mut ruins = Vec::new();
    for b in &map.buildings {
        let wc = srgb_to_linear(b.wall_color);
        let rc = srgb_to_linear(b.roof_color);
        let inst = InstanceRaw {
            pos_scale: [b.pos[0], b.pos[1], b.pos[2], 1.0],
            rot_scale: [b.yaw, b.size[0], b.size[1], b.size[2]],
            tint_a: [wc[0], wc[1], wc[2], 1.0],
            tint_b: [rc[0], rc[1], rc[2], 1.0],
        };
        match b.kind {
            BuildingKind::AltstadtRowhouse => altstadt.push(inst),
            BuildingKind::FachwerkHouse => fachwerk.push(inst),
            BuildingKind::CornerTownhouse => corner.push(inst),
            BuildingKind::Rathaus => rathaus.push(inst),
            BuildingKind::SuburbanHouse => suburban.push(inst),
            BuildingKind::PlattenbauBlock => plattenbau.push(inst),
            BuildingKind::FarmhouseBarn => farm.push(inst),
            BuildingKind::Church => churches.push(inst),
            BuildingKind::IndustrialWarehouse => warehouses.push(inst),
            BuildingKind::HilltopRuin => ruins.push(inst),
        }
    }

    let mut bridges = Vec::new();
    for br in &map.bridges {
        let s = Vec2::from_array(br.start);
        let e = Vec2::from_array(br.end);
        let mid = (s + e) * 0.5;
        let diff = e - s;
        let len = diff.length();
        let yaw = diff.x.atan2(diff.y);
        bridges.push(InstanceRaw {
            pos_scale: [mid.x, br.deck_y + 0.22, mid.y, 1.0],
            rot_scale: [yaw, br.width, 1.0, len],
            tint_a: [1.0, 1.0, 1.0, 1.0],
            tint_b: [1.0, 1.0, 1.0, 1.0],
        });
    }

    let solid_batches = vec![
        make_chunked_batch(device, "altstadt", &build_altstadt_rowhouse_mesh(), &altstadt, true, map.size_m, 34.0, 14.0, 0.0),
        make_chunked_batch(device, "fachwerk", &build_fachwerk_house_mesh(), &fachwerk, true, map.size_m, 34.0, 14.0, 0.0),
        make_chunked_batch(device, "corner", &build_corner_townhouse_mesh(), &corner, true, map.size_m, 34.0, 14.0, 0.0),
        make_chunked_batch(device, "rathaus", &build_rathaus_mesh(), &rathaus, true, map.size_m, 42.0, 16.0, 0.0),
        make_chunked_batch(device, "suburban", &build_suburban_house_mesh(), &suburban, true, map.size_m, 26.0, 12.0, 0.0),
        make_chunked_batch(device, "plattenbau", &build_plattenbau_mesh(), &plattenbau, true, map.size_m, 42.0, 18.0, 0.0),
        make_chunked_batch(device, "farm", &build_farmhouse_barn_mesh(), &farm, true, map.size_m, 28.0, 14.0, 0.0),
        make_chunked_batch(device, "church", &build_church_mesh(), &churches, true, map.size_m, 48.0, 18.0, 0.0),
        make_chunked_batch(device, "warehouse", &build_warehouse_mesh(), &warehouses, true, map.size_m, 32.0, 20.0, 0.0),
        make_chunked_batch(device, "ruin", &build_ruin_mesh(), &ruins, true, map.size_m, 32.0, 16.0, 0.0),
        make_chunked_batch(device, "bridge", &build_bridge_mesh(), &bridges, true, map.size_m, 16.0, 48.0, 0.0),
        make_chunked_batch(device, "hedge", &build_garden_hedge_mesh(), &hedges, true, map.size_m, 6.0, 8.0, 1100.0),
        make_chunked_batch(device, "stone_wall", &build_stone_wall_mesh(), &stone_walls, true, map.size_m, 6.0, 8.0, 1200.0),
        make_chunked_batch(device, "street_lamp", &build_street_lamp_mesh(), &lamps, false, map.size_m, 12.0, 4.0, 850.0),
        make_chunked_batch(device, "shed", &build_courtyard_shed_mesh(), &sheds, true, map.size_m, 12.0, 8.0, 1100.0),
        make_chunked_batch(device, "fountain", &build_fountain_mesh(), &fountains, true, map.size_m, 8.0, 8.0, 1100.0),
        make_chunked_batch(device, "container", &build_shipping_container_mesh(), &containers, true, map.size_m, 12.0, 10.0, 1500.0),
        make_chunked_batch(device, "hay_bale", &build_hay_bale_mesh(), &hay_bales, true, map.size_m, 6.0, 5.0, 1000.0),
    ];

    let (water_vb, water_ib, water_index_count) = build_water_mesh(device, map);

    MapGpuAssets {
        splat_tex,
        tac_tex,
        chunks,
        horizon_vb,
        horizon_ib,
        horizon_index_count,
        road_vb,
        road_ib,
        road_index_count,
        solid_batches,
        foliage_batches,
        water_vb,
        water_ib,
        water_index_count,
    }
}

/// Checks whether `(x, z)` lies inside a bridge's oriented deck footprint (expanded slightly longitudinally
/// so road ribbons terminate flush right at the bridge abutment with zero stray asphalt).
fn point_inside_bridge_deck(bridges: &[Bridge], x: f32, z: f32) -> bool {
    for br in bridges {
        let s = Vec2::from_array(br.start);
        let e = Vec2::from_array(br.end);
        let ab = e - s;
        let len = ab.length();
        if len < 1.0 {
            continue;
        }
        let dir = ab / len;
        let nrm = Vec2::new(-dir.y, dir.x);
        let rel = Vec2::new(x, z) - s;
        let along = rel.dot(dir);
        let across = rel.dot(nrm).abs();
        if along >= -1.2 && along <= len + 1.2 && across <= br.width * 0.65 {
            return true;
        }
    }
    false
}

/// Builds a crisp, surface-conforming 3D ribbon mesh for every road segment.
fn build_road_ribbon_mesh(
    device: &wgpu::Device,
    map: &MapData,
) -> (Option<wgpu::Buffer>, Option<wgpu::Buffer>, u32) {
    let mut verts: Vec<RoadVertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for road in &map.roads {
        if road.points.len() < 2 {
            continue;
        }
        let mut pts: Vec<Vec2> = Vec::new();
        for seg in road.points.windows(2) {
            let a = Vec2::from_array(seg[0]);
            let b = Vec2::from_array(seg[1]);
            let d = a.distance(b);
            let steps = (d / 3.5).ceil().max(1.0) as usize;
            for s in 0..steps {
                pts.push(a.lerp(b, s as f32 / steps as f32));
            }
        }
        pts.push(Vec2::from_array(*road.points.last().unwrap()));

        let half_w = road.width * 0.62;
        let layer = if road.is_asphalt { 0.0f32 } else { 1.0f32 };
        let v_scale = 1.0 / 14.0;
        let mut dist_accum = 0.0f32;
        let mut prev_ok = false;
        let mut prev_pair_idx = 0u32;

        for i in 0..pts.len() {
            let p = pts[i];
            if i > 0 {
                dist_accum += p.distance(pts[i - 1]);
            }
            let prev_p = pts[i.saturating_sub(1)];
            let next_p = pts[(i + 1).min(pts.len() - 1)];
            let tan2 = (next_p - prev_p).normalize_or(Vec2::X);
            let right2 = Vec2::new(-tan2.y, tan2.x);

            let cx = p.x.clamp(0.0, map.size_m);
            let cz = p.y.clamp(0.0, map.size_m);
            let ground_y = map.sample_height(cx, cz);

            // Cleanly clip road ribbon inside every bridge's exact oriented deck rectangle (and open water).
            if point_inside_bridge_deck(&map.bridges, cx, cz)
                || (map.river_enabled && ground_y < map.water_level + 0.9)
            {
                prev_ok = false;
                continue;
            }

            let left_xz = p - right2 * half_w;
            let right_xz = p + right2 * half_w;
            let yl = map.sample_height(left_xz.x.clamp(0.0, map.size_m), left_xz.y.clamp(0.0, map.size_m)) + 0.16;
            let yr = map.sample_height(right_xz.x.clamp(0.0, map.size_m), right_xz.y.clamp(0.0, map.size_m)) + 0.16;
            let nrm = map.sample_normal(cx, cz);
            let tan3 = [right2.x, 0.0, right2.y];
            let v_uv = dist_accum * v_scale;

            let cur_idx = verts.len() as u32;
            verts.push(RoadVertex {
                pos: [left_xz.x, yl, left_xz.y],
                normal: nrm,
                tangent: tan3,
                uv: [0.0, v_uv],
                layer,
            });
            verts.push(RoadVertex {
                pos: [right_xz.x, yr, right_xz.y],
                normal: nrm,
                tangent: tan3,
                uv: [1.0, v_uv],
                layer,
            });

            if prev_ok {
                let a = prev_pair_idx;
                let b = prev_pair_idx + 1;
                let c = cur_idx;
                let d = cur_idx + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
            prev_pair_idx = cur_idx;
            prev_ok = true;
        }
    }

    if verts.is_empty() || indices.is_empty() {
        return (None, None, 0);
    }

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("road_ribbon_vb"),
        contents: bytemuck::cast_slice(&verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("road_ribbon_ib"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (Some(vb), Some(ib), indices.len() as u32)
}

    // Seamless outer countryside skirt extending 4,800 m past all 4 map borders into horizon fog!
fn build_horizon_skirt_mesh(
    device: &wgpu::Device,
    map: &MapData,
) -> (wgpu::Buffer, wgpu::Buffer, u32) {
    let sz = map.size_m;
    let out = 4800.0f32;
    let n = 48usize;
    let total = sz + out * 2.0;

    let mut verts = Vec::with_capacity((n + 1) * (n + 1));
    let mut indices = Vec::new();

    for iz in 0..=n {
        let wz = -out + (iz as f32 / n as f32) * total;
        for ix in 0..=n {
            let wx = -out + (ix as f32 / n as f32) * total;
            let cx = wx.clamp(0.0, sz);
            let cz = wz.clamp(0.0, sz);
            let dx = (wx - cx).abs();
            let dz = (wz - cz).abs();
            let d = (dx * dx + dz * dz).sqrt();
            let rf = (d / out).clamp(0.0, 1.0);
            let bh = if map.map_type == warsim_core::MapType::CoastalPeninsula && wz > sz * 0.96 {
                map.water_level - 7.5
            } else {
                map.sample_height(cx, cz) - 0.6
            };
            let wave = if map.map_type == warsim_core::MapType::CoastalPeninsula && wz > sz * 0.96 {
                0.0
            } else {
                ((wx * 0.0007).sin() * (wz * 0.0009).cos() * 24.0
                    + ((wx + wz) * 0.00045).sin() * 16.0)
                    * rf
            };
            verts.push(TerrainVertex {
                pos: [wx, bh + wave, wz],
                normal: [0.0, 1.0, 0.0],
                uv: [wx * 0.0005, wz * 0.0005],
            });
        }
    }

    let stride = (n + 1) as u32;
    for iz in 0..(n as u32) {
        for ix in 0..(n as u32) {
            // Skip quads completely inside the high-res terrain footprint.
            let x0 = -out + (ix as f32 / n as f32) * total;
            let x1 = -out + ((ix + 1) as f32 / n as f32) * total;
            let z0 = -out + (iz as f32 / n as f32) * total;
            let z1 = -out + ((iz + 1) as f32 / n as f32) * total;
            if x0 > 10.0 && x1 < sz - 10.0 && z0 > 10.0 && z1 < sz - 10.0 {
                continue;
            }
            let a = iz * stride + ix;
            let b = a + 1;
            let c = a + stride + 1;
            let d = a + stride;
            indices.extend_from_slice(&[a, d, b, b, d, c]);
        }
    }

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("horizon_vb"),
        contents: bytemuck::cast_slice(&verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("horizon_ib"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (vb, ib, indices.len() as u32)
}

fn build_terrain_chunks(device: &wgpu::Device, map: &MapData) -> Vec<TerrainChunk> {
    let hr = map.height_res;
    let spacing = map.height_spacing();
    let cells_per_chunk = ((hr - 1) / TERRAIN_CHUNKS_PER_SIDE).max(1);
    let mut chunks = Vec::new();

    for cz in 0..TERRAIN_CHUNKS_PER_SIDE {
        let z0 = cz * cells_per_chunk;
        let z1 = if cz + 1 == TERRAIN_CHUNKS_PER_SIDE {
            hr - 1
        } else {
            (z0 + cells_per_chunk).min(hr - 1)
        };
        for cx in 0..TERRAIN_CHUNKS_PER_SIDE {
            let x0 = cx * cells_per_chunk;
            let x1 = if cx + 1 == TERRAIN_CHUNKS_PER_SIDE {
                hr - 1
            } else {
                (x0 + cells_per_chunk).min(hr - 1)
            };

            let w = x1 - x0 + 1;
            let h = z1 - z0 + 1;
            let mut verts = Vec::with_capacity((w * h) as usize);
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;

            for iz in z0..=z1 {
                let wz = iz as f32 * spacing;
                let v = wz / map.size_m;
                for ix in x0..=x1 {
                    let wx = ix as f32 * spacing;
                    let u = wx / map.size_m;
                    let wy = map.heights[(iz * hr + ix) as usize];
                    if wy < min_y {
                        min_y = wy;
                    }
                    if wy > max_y {
                        max_y = wy;
                    }
                    let normal = map.sample_normal(wx, wz);
                    verts.push(TerrainVertex {
                        pos: [wx, wy, wz],
                        normal,
                        uv: [u, v],
                    });
                }
            }

            let mut indices = Vec::with_capacity(((w - 1) * (h - 1) * 6) as usize);
            for lz in 0..(h - 1) {
                for lx in 0..(w - 1) {
                    let a = lz * w + lx;
                    let b = a + 1;
                    let c = a + w + 1;
                    let d = a + w;
                    indices.extend_from_slice(&[a, d, b, b, d, c]);
                }
            }

            let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("terrain_chunk_vb"),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("terrain_chunk_ib"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            });

            chunks.push(TerrainChunk {
                vertex_buffer,
                index_buffer,
                index_count: indices.len() as u32,
                aabb_min: Vec3::new(x0 as f32 * spacing, min_y - 2.0, z0 as f32 * spacing),
                aabb_max: Vec3::new(x1 as f32 * spacing, max_y + 2.0, z1 as f32 * spacing),
            });
        }
    }
    chunks
}

fn build_water_mesh(
    device: &wgpu::Device,
    map: &MapData,
) -> (Option<wgpu::Buffer>, Option<wgpu::Buffer>, u32) {
    if !map.river_enabled {
        return (None, None, 0);
    }

    let water_y = map.water_level;
    let grid_n = 144u32;
    let cell = map.size_m / grid_n as f32;
    let mut verts: Vec<WaterVertex> = Vec::with_capacity(((grid_n + 1) * (grid_n + 1) / 4) as usize);
    let mut indices: Vec<u32> = Vec::new();
    let mut vert_map: Vec<u32> = vec![u32::MAX; ((grid_n + 1) * (grid_n + 1)) as usize];
    let stride = grid_n + 1;

    // Precompute sample heights once for the sparse height-driven water grid.
    let mut heights = vec![0.0f32; ((grid_n + 1) * (grid_n + 1)) as usize];
    for iz in 0..=grid_n {
        let wz = (iz as f32 * cell).min(map.size_m);
        for ix in 0..=grid_n {
            let wx = (ix as f32 * cell).min(map.size_m);
            heights[(iz * stride + ix) as usize] = map.sample_height(wx, wz);
        }
    }

    let mut get_or_push = |ix: u32, iz: u32| -> u32 {
        let slot = (iz * stride + ix) as usize;
        if vert_map[slot] != u32::MAX {
            return vert_map[slot];
        }
        let wx = (ix as f32 * cell).min(map.size_m);
        let wz = (iz as f32 * cell).min(map.size_m);
        let depth_m = (water_y - heights[slot]).max(0.0);
        let id = verts.len() as u32;
        verts.push(WaterVertex {
            pos: [wx, water_y, wz],
            depth_m,
        });
        vert_map[slot] = id;
        id
    };

    for iz in 0..grid_n {
        for ix in 0..grid_n {
            let h00 = heights[(iz * stride + ix) as usize];
            let h10 = heights[(iz * stride + ix + 1) as usize];
            let h01 = heights[((iz + 1) * stride + ix) as usize];
            let h11 = heights[((iz + 1) * stride + ix + 1) as usize];
            let thresh = water_y + 1.4;
            if h00 < thresh || h10 < thresh || h01 < thresh || h11 < thresh {
                let a = get_or_push(ix, iz);
                let b = get_or_push(ix + 1, iz);
                let c = get_or_push(ix + 1, iz + 1);
                let d = get_or_push(ix, iz + 1);
                indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
    }

    // Southern open-ocean extension skirt for CoastalPeninsula maps.
    if map.map_type == warsim_core::MapType::CoastalPeninsula {
        let pad = 3600.0f32;
        let x0 = -pad;
        let x1 = map.size_m + pad;
        let z0 = map.size_m;
        let z1 = map.size_m + pad;
        let base = verts.len() as u32;
        verts.push(WaterVertex { pos: [x0, water_y, z0], depth_m: 14.0 });
        verts.push(WaterVertex { pos: [x1, water_y, z0], depth_m: 14.0 });
        verts.push(WaterVertex { pos: [x1, water_y, z1], depth_m: 14.0 });
        verts.push(WaterVertex { pos: [x0, water_y, z1], depth_m: 14.0 });
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    if indices.is_empty() {
        return (None, None, 0);
    }

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("water_vb"),
        contents: bytemuck::cast_slice(&verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("water_ib"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (Some(vb), Some(ib), indices.len() as u32)
}

#[inline]
fn aabb_dist_sq(p: Vec3, min: Vec3, max: Vec3) -> f32 {
    let cx = p.x.clamp(min.x, max.x);
    let cy = p.y.clamp(min.y, max.y);
    let cz = p.z.clamp(min.z, max.z);
    let dx = p.x - cx;
    let dy = p.y - cy;
    let dz = p.z - cz;
    dx * dx + dy * dy + dz * dz
}

fn sort_instances_into_chunks(
    instances: &[InstanceRaw],
    map_size_m: f32,
    y_pad: f32,
    xz_pad: f32,
) -> (Vec<InstanceRaw>, Vec<InstanceChunk>) {
    if instances.is_empty() {
        return (Vec::new(), Vec::new());
    }
    const GRID: usize = 8;
    let cell_sz = (map_size_m.max(1.0)) / GRID as f32;
    let mut buckets: Vec<Vec<InstanceRaw>> = vec![Vec::new(); GRID * GRID];
    for &inst in instances {
        let cx = (inst.pos_scale[0] / cell_sz)
            .floor()
            .clamp(0.0, (GRID - 1) as f32) as usize;
        let cz = (inst.pos_scale[2] / cell_sz)
            .floor()
            .clamp(0.0, (GRID - 1) as f32) as usize;
        buckets[cz * GRID + cx].push(inst);
    }

    let mut sorted = Vec::with_capacity(instances.len());
    let mut chunks = Vec::new();
    for bucket in buckets {
        if bucket.is_empty() {
            continue;
        }
        let first = sorted.len() as u32;
        let mut min_p = Vec3::splat(f32::INFINITY);
        let mut max_p = Vec3::splat(f32::NEG_INFINITY);
        for inst in &bucket {
            let p = Vec3::new(inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]);
            let s = inst.rot_scale[1].max(inst.rot_scale[2]).max(inst.rot_scale[3]).max(1.0);
            let rxz = s * 1.35 + xz_pad;
            let min_c = Vec3::new(p.x - rxz, p.y - 6.0, p.z - rxz);
            let max_c = Vec3::new(p.x + rxz, p.y + s * 1.5 + y_pad, p.z + rxz);
            min_p = min_p.min(min_c);
            max_p = max_p.max(max_c);
        }
        let count = bucket.len() as u32;
        sorted.extend(bucket);
        chunks.push(InstanceChunk {
            aabb_min: min_p,
            aabb_max: max_p,
            first_instance: first,
            instance_count: count,
        });
    }
    (sorted, chunks)
}

#[allow(clippy::too_many_arguments)]
fn make_chunked_batch(
    device: &wgpu::Device,
    label: &str,
    mesh: &MeshData,
    instances: &[InstanceRaw],
    casts_shadow: bool,
    map_size_m: f32,
    y_pad: f32,
    xz_pad: f32,
    max_draw_dist: f32,
) -> InstancedBatch {
    let (sorted, chunks) = sort_instances_into_chunks(instances, map_size_m, y_pad, xz_pad);
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_vb")),
        contents: bytemuck::cast_slice(&mesh.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_ib")),
        contents: bytemuck::cast_slice(&mesh.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let instance_bytes: &[u8] = if sorted.is_empty() {
        &[0u8; std::mem::size_of::<InstanceRaw>()]
    } else {
        bytemuck::cast_slice(&sorted)
    };
    let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_inst")),
        contents: instance_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    InstancedBatch {
        vertex_buffer,
        index_buffer,
        index_count: mesh.indices.len() as u32,
        instance_buffer,
        instance_count: sorted.len() as u32,
        casts_shadow,
        chunks,
        max_draw_dist,
    }
}

#[inline]
fn srgb_to_linear(c: [f32; 3]) -> [f32; 3] {
    [
        c[0].max(0.0).powf(2.2),
        c[1].max(0.0).powf(2.2),
        c[2].max(0.0).powf(2.2),
    ]
}

fn upload_mesh_part(device: &wgpu::Device, label: &str, mesh: &MeshData) -> GpuMeshPart {
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_vb")),
        contents: bytemuck::cast_slice(&mesh.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_ib")),
        contents: bytemuck::cast_slice(&mesh.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    GpuMeshPart {
        vertex_buffer,
        index_buffer,
        index_count: mesh.indices.len() as u32,
    }
}

fn make_dynamic_unit_batch(
    device: &wgpu::Device,
    kind: UnitMeshKind,
    part_is_turret: bool,
    initial_cap: usize,
) -> DynamicUnitBatch {
    let cap = initial_cap.max(4);
    let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(&format!("dyn_unit_{kind:?}_{part_is_turret}")),
        size: (cap * std::mem::size_of::<UnitInstanceRaw>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    DynamicUnitBatch {
        part_is_turret,
        kind,
        instances: Vec::with_capacity(cap),
        instance_buffer,
        capacity: cap,
    }
}

fn make_dynamic_vfx_batch(
    device: &wgpu::Device,
    label: &str,
    mesh: &MeshData,
    initial_cap: usize,
) -> DynamicVfxBatch {
    let cap = initial_cap.max(8);
    let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(&format!("dyn_vfx_{label}")),
        size: (cap * std::mem::size_of::<VfxInstanceRaw>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    DynamicVfxBatch {
        mesh: upload_mesh_part(device, label, mesh),
        instances: Vec::with_capacity(cap),
        instance_buffer,
        capacity: cap,
    }
}

fn push_unit_instance(
    batches: &mut [DynamicUnitBatch],
    kind: UnitMeshKind,
    is_turret: bool,
    raw: UnitInstanceRaw,
) {
    if let Some(b) = batches
        .iter_mut()
        .find(|b| b.kind == kind && b.part_is_turret == is_turret)
    {
        b.instances.push(raw);
    }
}

fn upload_dynamic_units(device: &wgpu::Device, queue: &wgpu::Queue, b: &mut DynamicUnitBatch) {
    if b.instances.is_empty() {
        return;
    }
    if b.instances.len() > b.capacity {
        b.capacity = (b.instances.len() * 2).max(16);
        b.instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("dyn_unit_grown"),
            size: (b.capacity * std::mem::size_of::<UnitInstanceRaw>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
    }
    queue.write_buffer(&b.instance_buffer, 0, bytemuck::cast_slice(&b.instances));
}

fn upload_dynamic_vfx(device: &wgpu::Device, queue: &wgpu::Queue, b: &mut DynamicVfxBatch) {
    if b.instances.is_empty() {
        return;
    }
    if b.instances.len() > b.capacity {
        b.capacity = (b.instances.len() * 2).max(32);
        b.instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("dyn_vfx_grown"),
            size: (b.capacity * std::mem::size_of::<VfxInstanceRaw>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
    }
    queue.write_buffer(&b.instance_buffer, 0, bytemuck::cast_slice(&b.instances));
}

fn aligned_basis(pos: Vec3, up: Vec3, yaw: f32, scale: Vec3) -> Mat4 {
    let fwd_flat = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let right = up.cross(fwd_flat).normalize_or(Vec3::X);
    let forward = right.cross(up).normalize_or(Vec3::Z);
    Mat4::from_cols(
        (right * scale.x).extend(0.0),
        (up * scale.y).extend(0.0),
        (forward * scale.z).extend(0.0),
        pos.extend(1.0),
    )
}

fn orient_along_dir(pos: Vec3, dir: Vec3, scale: Vec3) -> Mat4 {
    let fwd = dir.normalize_or(Vec3::Z);
    let up_ref = if fwd.y.abs() > 0.92 { Vec3::X } else { Vec3::Y };
    let right = up_ref.cross(fwd).normalize_or(Vec3::X);
    let up = fwd.cross(right).normalize_or(Vec3::Y);
    Mat4::from_cols(
        (right * scale.x).extend(0.0),
        (up * scale.y).extend(0.0),
        (fwd * scale.z).extend(0.0),
        pos.extend(1.0),
    )
}

fn make_vfx_raw(m: Mat4, color_alpha: [f32; 4]) -> VfxInstanceRaw {
    let c = m.to_cols_array_2d();
    VfxInstanceRaw {
        m0: c[0],
        m1: c[1],
        m2: c[2],
        m3: c[3],
        color_alpha,
    }
}

fn build_terrain_zone_ring_mesh(
    map: &MapData,
    center: [f32; 2],
    radius_m: f32,
    segs: u32,
) -> MeshData {
    let mut m = MeshData::new();
    let inner_r = (radius_m - 2.6).max(1.0);
    let outer_r = radius_m + 0.8;
    for i in 0..=segs {
        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        let ix = (center[0] + ca * inner_r).clamp(0.0, map.size_m);
        let iz = (center[1] + sa * inner_r).clamp(0.0, map.size_m);
        let ox = (center[0] + ca * outer_r).clamp(0.0, map.size_m);
        let oz = (center[1] + sa * outer_r).clamp(0.0, map.size_m);
        let iy = sample_walkable_y(map, ix, iz) + 0.72;
        let oy = sample_walkable_y(map, ox, oz) + 0.72;
        m.vertices.push(InstVertex {
            pos: [ix, iy, iz],
            normal: [0.0, 1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            uv: [i as f32 / segs as f32, 0.0],
            wind_and_role: [2.0, 0.0],
            mat_id: -1.0,
        });
        m.vertices.push(InstVertex {
            pos: [ox, oy, oz],
            normal: [0.0, 1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            uv: [i as f32 / segs as f32, 1.0],
            wind_and_role: [2.0, 0.0],
            mat_id: -1.0,
        });
    }
    for i in 0..segs {
        let a = i * 2;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        m.indices.extend_from_slice(&[a, c, b, b, c, d]);
    }
    m
}

/// Fast top-down tactical minimap RGBA generator for `egui`.
pub fn generate_minimap_rgba(map: &MapData, res: u32) -> Vec<u8> {
    let r = res.max(32);
    let mut rgba = vec![0u8; (r * r * 4) as usize];
    let sun = Vec3::new(0.55, 0.72, 0.42).normalize();

    for py in 0..r {
        for px in 0..r {
            let x = (px as f32 + 0.5) / r as f32 * map.size_m;
            let z = (py as f32 + 0.5) / r as f32 * map.size_m;
            let h = map.sample_height(x, z);
            let n = Vec3::from_array(map.sample_normal(x, z));
            let shade = (n.dot(sun) * 0.45 + 0.62).clamp(0.45, 1.18);
            let surf = map.terrain_kind[map.surface_index(x, z)];

            let mut rgb = if map.river_enabled && h < map.water_level + 0.08 {
                if map.biome == Biome::AlpineWinter {
                    [58.0, 92.0, 128.0]
                } else {
                    [38.0, 74.0, 118.0]
                }
            } else {
                match (map.biome, surf) {
                    (Biome::AlpineWinter, TerrainKind::GrassMeadow | TerrainKind::CropField) => [205.0, 214.0, 224.0],
                    (Biome::AlpineWinter, TerrainKind::ForestFloor) => [92.0, 112.0, 108.0],
                    (Biome::AlpineWinter, TerrainKind::PlowedSoil) => [146.0, 148.0, 154.0],
                    (Biome::EasternSteppeAutumn, TerrainKind::GrassMeadow) => [138.0, 114.0, 62.0],
                    (Biome::EasternSteppeAutumn, TerrainKind::CropField) => [168.0, 134.0, 64.0],
                    (Biome::EasternSteppeAutumn, TerrainKind::ForestFloor) => [102.0, 72.0, 38.0],
                    (_, TerrainKind::GrassMeadow) => [86.0, 114.0, 62.0],
                    (_, TerrainKind::CropField) => [138.0, 128.0, 72.0],
                    (_, TerrainKind::PlowedSoil) => [112.0, 90.0, 66.0],
                    (_, TerrainKind::ForestFloor) => [44.0, 72.0, 38.0],
                    (_, TerrainKind::RockSlope) => [118.0, 114.0, 108.0],
                    (_, TerrainKind::AsphaltRoad) => [78.0, 82.0, 88.0],
                    (_, TerrainKind::DirtTrack) => [132.0, 110.0, 84.0],
                    (_, TerrainKind::RiverBed) => [88.0, 94.0, 78.0],
                    (_, TerrainKind::UrbanPavement) => [136.0, 132.0, 124.0],
                    (_, TerrainKind::BridgeDeck) => [146.0, 146.0, 142.0],
                }
            };
            for c in &mut rgb {
                *c = (*c * shade).clamp(0.0, 255.0);
            }
            let idx = ((py * r + px) * 4) as usize;
            rgba[idx] = rgb[0] as u8;
            rgba[idx + 1] = rgb[1] as u8;
            rgba[idx + 2] = rgb[2] as u8;
            rgba[idx + 3] = 255;
        }
    }

    // Stamp buildings in crisp warm terracotta/stone.
    for b in &map.buildings {
        let px = ((b.pos[0] / map.size_m) * r as f32) as i32;
        let py = ((b.pos[2] / map.size_m) * r as f32) as i32;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let x = px + dx;
                let y = py + dy;
                if x >= 0 && x < r as i32 && y >= 0 && y < r as i32 {
                    let idx = ((y as u32 * r + x as u32) * 4) as usize;
                    rgba[idx] = 176;
                    rgba[idx + 1] = 104;
                    rgba[idx + 2] = 82;
                }
            }
        }
    }
    rgba
}
