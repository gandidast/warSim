pub mod building_mesh;
pub mod camera;
pub mod foliage_mesh;
pub mod lighting;
pub mod mesh;
pub mod renderer;
pub mod screenshot;
pub mod textures;
pub mod unit_mesh;
mod unit_mesh_britain;
mod unit_mesh_china;
mod unit_mesh_france;

pub use camera::{Frustum, RtsCamera};
pub use lighting::{LightingParams, LightingPreset};
pub use renderer::{
    FrameUniforms, MSAA_SAMPLE_COUNT, OverlaySettings, SHADOW_MAP_SIZE, ShadowQuality,
    WorldRenderer, generate_minimap_rgba,
};
pub use screenshot::{create_headless_gpu, render_to_png};
