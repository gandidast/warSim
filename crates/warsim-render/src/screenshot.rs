use crate::camera::RtsCamera;
use crate::lighting::LightingPreset;
use crate::renderer::{OverlaySettings, WorldRenderer};
use std::path::Path;
use warsim_core::MapData;

/// Creates a high-performance `wgpu` instance/adapter/device/queue without requiring a window.
/// Selects discrete GPU (e.g. NVIDIA RTX 3060) via `PowerPreference::HighPerformance`.
pub fn create_headless_gpu() -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))
    .map_err(|e| format!("Failed to request GPU adapter: {e}"))?;

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("warsim_headless_device"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        ..Default::default()
    }))
    .map_err(|e| format!("Failed to create GPU device: {e}"))?;

    Ok((adapter, device, queue))
}

/// Renders one frame into an offscreen `Rgba8Unorm` texture and saves it as a PNG file.
#[allow(clippy::too_many_arguments)]
pub fn render_to_png(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut WorldRenderer,
    camera: &RtsCamera,
    map: &MapData,
    preset: LightingPreset,
    overlays: OverlaySettings,
    width: u32,
    height: u32,
    out_path: &Path,
) -> Result<(), String> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot_color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let bytes_per_pixel = 4u32;
    let unpadded_bpr = width * bytes_per_pixel;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;

    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screenshot_readback"),
        size: (padded_bpr * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("screenshot_encoder"),
    });
    renderer.render(&queue, &mut encoder, &color_view, camera, map, preset, overlays);
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &color_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    rx.recv()
        .map_err(|e| format!("Readback channel failed: {e}"))?
        .map_err(|e| format!("Buffer map failed: {e}"))?;

    let mapped = slice
        .get_mapped_range()
        .map_err(|e| format!("Failed to get mapped range: {e}"))?;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for row in 0..height {
        let src_start = (row * padded_bpr) as usize;
        let src_end = src_start + unpadded_bpr as usize;
        let dst_start = (row * unpadded_bpr) as usize;
        let dst_end = dst_start + unpadded_bpr as usize;
        pixels[dst_start..dst_end].copy_from_slice(&mapped[src_start..src_end]);
    }
    drop(mapped);
    readback.unmap();

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create screenshot dir: {e}"))?;
    }

    image::save_buffer_with_format(
        out_path,
        &pixels,
        width,
        height,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|e| format!("Failed to save PNG {}: {e}", out_path.display()))?;

    Ok(())
}
