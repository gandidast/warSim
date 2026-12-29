mod menu_ui;
mod mp_ui;
mod ui;

use menu_ui::{
    AppMode, CommandMode, ScreenBadgeHit, SkirmishSetup, UiAction, apply_tactical_theme,
    build_after_action_ex, build_battle_hud, build_direct_control_hud, build_main_menu,
    build_pause_menu_ex, draw_mp_status_badge, draw_sandbox_overlays,
};
use mp_ui::{MpAction, MpUiState, QuickMpSetup, build_mp_browser, build_mp_lobby};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use ui::{CameraBookmark, SandboxToolMode, SandboxUiState, UiState, build_hud};
use warsim_core::{
    AiDifficulty, BattleOutcome, BattleScale, Biome, BuildingGrid, Era, FormationKind, MAX_PLAYERS,
    MapData, MapSizePreset, MapType, MatchRules, MissionMode, NationCatalog, NationId,
    OrderMoveMode, PlayerCommand, PlayerId, PlayerSlotConfig, SimWorld, TeamRoster, TechUpgradeId,
    UnitId, WeatherKind, WeatherPreference, builtin_presets_for, check_los, compute_los_field,
};
use warsim_net::{
    ClientEvent, ClientToHost, DEFAULT_GAME_PORT, DiscoveredLobby, HostEvent, LanBrowser,
    LanClient, LanHost, LobbyState,
};
use warsim_mapgen::{MapGenConfig, generate_central_europe};
use warsim_render::{
    LightingPreset, OverlaySettings, RtsCamera, ShadowQuality, WorldRenderer, create_headless_gpu,
    generate_minimap_rgba, render_to_png,
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

struct DirectControlState {
    unit_id: UnitId,
    aim_yaw: f32,
    aim_pitch: f32,
    zoomed: bool,
    saved_cam: RtsCamera,
}

const FIXED_SIM_DT: f32 = 1.0 / 30.0;
const MINIMAP_RES: u32 = 256;

struct CliArgs {
    screenshot: Option<PathBuf>,
    seed: u64,
    preset: LightingPreset,
    bookmark: Option<CameraBookmark>,
    cam: Option<[f32; 5]>, // x, z, dist, yaw_deg, pitch_deg
    contours: bool,
    passability: bool,
    los: Option<[f32; 2]>,
    los_ruin: bool,
    los_radius: f32,
    los_eye_h: f32,
    size: (u32, u32),
    battle_mode: Option<String>,
    sim_seconds: f32,
    biome: Biome,
    map_type: MapType,
    map_size_m: f32,
}

fn parse_cli() -> CliArgs {
    let mut args = CliArgs {
        screenshot: None,
        seed: 19890427,
        preset: LightingPreset::Daylight,
        bookmark: None,
        cam: None,
        contours: false,
        passability: false,
        los: None,
        los_ruin: false,
        los_radius: 1400.0,
        los_eye_h: 4.5,
        size: (1280, 720),
        battle_mode: None,
        sim_seconds: 0.0,
        biome: Biome::CentralEuropeSummer,
        map_type: MapType::RiverValley,
        map_size_m: 4096.0,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--screenshot" => {
                if let Some(p) = it.next() {
                    args.screenshot = Some(PathBuf::from(p));
                }
            }
            "--seed" => {
                if let Some(v) = it.next()
                    && let Ok(n) = v.parse::<u64>()
                {
                    args.seed = n;
                }
            }
            "--preset" => {
                if let Some(v) = it.next()
                    && let Some(p) = LightingPreset::from_name(&v)
                {
                    args.preset = p;
                }
            }
            "--bookmark" => {
                if let Some(v) = it.next() {
                    args.bookmark = match v.to_ascii_lowercase().as_str() {
                        "overview" => Some(CameraBookmark::Overview),
                        "town" => Some(CameraBookmark::TownCenter),
                        "bridge" => Some(CameraBookmark::MainBridge),
                        "ruin" => Some(CameraBookmark::HilltopRuin),
                        _ => None,
                    };
                }
            }
            "--battle-mode" => {
                if let Some(v) = it.next() {
                    args.battle_mode = Some(v.to_ascii_lowercase());
                }
            }
            "--sim-seconds" => {
                if let Some(v) = it.next()
                    && let Ok(s) = v.parse::<f32>()
                {
                    args.sim_seconds = s.clamp(0.0, 300.0);
                }
            }
            "--biome" => {
                if let Some(v) = it.next()
                    && let Some(b) = Biome::from_name(&v)
                {
                    args.biome = b;
                }
            }
            "--map-type" => {
                if let Some(v) = it.next()
                    && let Some(mt) = MapType::from_name(&v)
                {
                    args.map_type = mt;
                }
            }
            "--map-size" => {
                if let Some(v) = it.next()
                    && let Ok(km) = v.parse::<f32>()
                {
                    args.map_size_m = if km >= 5.0 { 6144.0 } else { 4096.0 };
                }
            }
            "--los-ruin" => args.los_ruin = true,
            "--cam" => {
                if let Some(v) = it.next() {
                    let parts: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                    if parts.len() == 5 {
                        args.cam = Some([parts[0], parts[1], parts[2], parts[3], parts[4]]);
                    }
                }
            }
            "--contours" => args.contours = true,
            "--passability" => args.passability = true,
            "--los" => {
                if let Some(v) = it.next() {
                    let parts: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                    if parts.len() == 2 {
                        args.los = Some([parts[0], parts[1]]);
                    }
                }
            }
            "--los-radius" => {
                if let Some(v) = it.next()
                    && let Ok(r) = v.parse::<f32>()
                {
                    args.los_radius = r.clamp(200.0, 3000.0);
                }
            }
            "--los-eye" => {
                if let Some(v) = it.next()
                    && let Ok(h) = v.parse::<f32>()
                {
                    args.los_eye_h = h.clamp(1.0, 150.0);
                }
            }
            "--size" => {
                if let Some(v) = it.next() {
                    let parts: Vec<u32> = v
                        .split(['x', 'X'])
                        .filter_map(|s| s.trim().parse().ok())
                        .collect();
                    if parts.len() == 2 && parts[0] >= 64 && parts[1] >= 64 {
                        args.size = (parts[0], parts[1]);
                    }
                }
            }
            _ => {}
        }
    }
    args
}

fn load_nations() -> NationCatalog {
    let nations = NationCatalog::load_from_dir("data/nations")
        .expect("data/nations/*.ron must exist and parse");
    let summary: Vec<String> = nations
        .all()
        .iter()
        .map(|c| format!("{} ({} units)", c.short_code, c.units.len()))
        .collect();
    log::info!("Loaded nations: {}", summary.join(", "));
    nations
}

fn make_camera_for_bookmark(map: &MapData, bm: CameraBookmark) -> RtsCamera {
    let mut cam = match bm {
        CameraBookmark::Overview => RtsCamera::new(
            [map.town_center[0], 0.0, map.town_center[1]],
            1750.0,
            0.52,
            0.56,
        ),
        CameraBookmark::TownCenter => RtsCamera::new(
            [map.town_center[0], 0.0, map.town_center[1]],
            290.0,
            0.72,
            0.38,
        ),
        CameraBookmark::MainBridge => {
            if let Some(b) = map.bridges.first() {
                let mx = 0.5 * (b.start[0] + b.end[0]);
                let mz = 0.5 * (b.start[1] + b.end[1]);
                RtsCamera::new([mx, b.deck_y, mz], 210.0, 0.42, 0.34)
            } else {
                RtsCamera::new([map.size_m * 0.5, 0.0, map.size_m * 0.5], 600.0, 0.5, 0.45)
            }
        }
        CameraBookmark::HilltopRuin => {
            if let Some(r) = map.landmark_ruin {
                RtsCamera::new([r[0], 0.0, r[1]], 280.0, 2.35, 0.36)
            } else {
                RtsCamera::new([map.size_m * 0.25, 0.0, map.size_m * 0.25], 600.0, 0.5, 0.45)
            }
        }
    };
    cam.snap(map);
    cam
}

fn run_headless_screenshot(cli: &CliArgs) -> Result<(), String> {
    let out_path = cli.screenshot.as_ref().unwrap();
    let cfg = MapGenConfig {
        seed: cli.seed,
        size_m: cli.map_size_m,
        biome: cli.biome,
        map_type: cli.map_type,
        ..Default::default()
    };
    let t0 = Instant::now();
    let map = generate_central_europe(&cfg);
    let building_grid = BuildingGrid::build(&map);
    log::info!(
        "Generated map seed={} in {:.0}ms ({} trees, {} buildings, {} bridges) town=({:.0},{:.0})",
        cfg.seed,
        t0.elapsed().as_secs_f32() * 1000.0,
        map.trees.len(),
        map.buildings.len(),
        map.bridges.len(),
        map.town_center[0],
        map.town_center[1],
    );

    let (adapter, device, queue) = create_headless_gpu()?;
    let info = adapter.get_info();
    log::info!("Headless GPU adapter: {} ({:?})", info.name, info.backend);

    let (w, h) = cli.size;
    let mut renderer = WorldRenderer::new(
        &device,
        &queue,
        wgpu::TextureFormat::Rgba8Unorm,
        w,
        h,
        &map,
    );

    let mut auto_cam: Option<RtsCamera> = None;
    if let Some(mode) = cli.battle_mode.as_deref() {
        let nations = load_nations();
        let deu_cfg = nations.get(NationId::Germany).clone();
        let rus_cfg = nations.get(NationId::Russia).clone();
        let mut sim = match mode {
            "showcase-deu" => SimWorld::new_unit_showcase(&map, NationId::Germany, deu_cfg, rus_cfg),
            "showcase-rus" => SimWorld::new_unit_showcase(&map, NationId::Russia, deu_cfg, rus_cfg),
            "action" => SimWorld::new_action_showcase(&map, deu_cfg, rus_cfg, cli.seed),
            "v3-units" => {
                let mut w = SimWorld::new_unit_showcase(&map, NationId::Germany, deu_cfg, rus_cfg);
                // Requisition the 5 new V3 German units lined up cleanly beside the starters!
                let _ = w.buy_upgrade(NationId::Germany, warsim_core::TechUpgradeId::UnlockTier2);
                let _ = w.buy_upgrade(NationId::Germany, warsim_core::TechUpgradeId::UnlockTier3);
                w.cp_deu = 5000.0;
                let base_x = w.units[0].pos[0];
                let base_z = w.units[0].pos[2] + 24.0;
                for (i, aid) in ["deu_gepard", "deu_wiesel_tow", "deu_man_kat1", "deu_tiger", "deu_tornado"]
                    .iter()
                    .enumerate()
                {
                    if let Some(uid) = w.requisition_unit(&map, NationId::Germany, aid, None)
                        && let Some(u) = w.find_unit_mut(uid)
                    {
                        let x = base_x + i as f32 * 18.0;
                        let gy = warsim_core::sample_walkable_y(&map, x, base_z);
                        u.pos = [x, gy, base_z];
                        u.altitude_m = if u.archetype.role.is_helicopter() { 8.0 } else { 0.0 };
                        u.hull_yaw = 0.0;
                        u.turret_yaw = 0.0;
                        u.order = warsim_core::UnitOrder::Idle;
                        u.waypoints.clear();
                    }
                }
                w
            }
            "v3-air" => {
                let mut w = SimWorld::new_action_showcase(&map, deu_cfg, rus_cfg, cli.seed);
                let _ = w.buy_upgrade(NationId::Germany, warsim_core::TechUpgradeId::UnlockTier2);
                let _ = w.buy_upgrade(NationId::Germany, warsim_core::TechUpgradeId::UnlockTier3);
                let _ = w.buy_upgrade(NationId::Russia, warsim_core::TechUpgradeId::UnlockTier2);
                let _ = w.buy_upgrade(NationId::Russia, warsim_core::TechUpgradeId::UnlockTier3);
                w.cp_deu = 2000.0;
                w.cp_rus = 2000.0;
                let dc = w.center_of_faction(NationId::Germany);
                let rc = w.center_of_faction(NationId::Russia);
                let mid = [0.5 * (dc[0] + rc[0]), 0.5 * (dc[1] + rc[1])];
                let _ = w.requisition_unit(&map, NationId::Germany, "deu_gepard", Some(dc));
                let _ = w.requisition_unit(&map, NationId::Russia, "rus_tunguska", Some(rc));
                if let Some(h1) = w.requisition_unit(&map, NationId::Germany, "deu_tiger", Some(mid))
                    && let Some(u) = w.find_unit_mut(h1)
                {
                    u.pos = [dc[0] + 120.0, u.pos[1], dc[1]];
                }
                if let Some(h2) = w.requisition_unit(&map, NationId::Russia, "rus_ka52", Some(mid))
                    && let Some(u) = w.find_unit_mut(h2)
                {
                    u.pos = [rc[0] - 120.0, u.pos[1], rc[1]];
                }
                let _ = w.call_airstrike(&map, NationId::Germany, "deu_tornado", rc);
                w
            }
            "v4-showcase" => {
                let mut w = SimWorld::new_action_showcase(&map, deu_cfg, rus_cfg, cli.seed);
                let _ = w.buy_upgrade(NationId::Germany, TechUpgradeId::UnlockTier2);
                let _ = w.buy_upgrade(NationId::Germany, TechUpgradeId::DoctrineArmorAps);
                let _ = w.buy_upgrade(NationId::Germany, TechUpgradeId::DoctrineReconDrone);
                w.cp_deu = 3000.0;
                w.set_weather_preference(WeatherPreference::Fixed(WeatherKind::LightRain));
                // Collapse 3 town buildings so ruins & rising rubble smoke show clearly.
                let tc = map.town_center;
                let mut ruined = 0usize;
                for (bi, b) in map.buildings.iter().enumerate() {
                    if ruined >= 3 {
                        break;
                    }
                    let d = ((b.pos[0] - tc[0]).powi(2) + (b.pos[2] - tc[1]).powi(2)).sqrt();
                    if d < 120.0 && w.building_max_hp[bi] > 0.0 {
                        w.damage_building(bi, 999.0, &map);
                        ruined += 1;
                    }
                }
                let _ = w.call_recon_drone(&map, NationId::Germany, [tc[0] + 40.0, tc[1] - 30.0]);
                w.minefields.push(warsim_core::Minefield {
                    id: 1,
                    nation: NationId::Germany,
                    owner: warsim_core::PlayerId(0),
                    center: [tc[0] - 48.0, tc[1] + 22.0],
                    radius_m: 26.0,
                    charges: 4,
                    spotted_by_enemy: true,
                    spotted_mask: 0x0F,
                });
                w.minefields.push(warsim_core::Minefield {
                    id: 2,
                    nation: NationId::Russia,
                    owner: warsim_core::PlayerId(1),
                    center: [tc[0] + 68.0, tc[1] + 28.0],
                    radius_m: 26.0,
                    charges: 4,
                    spotted_by_enemy: true,
                    spotted_mask: 0x0F,
                });
                w
            }
            "v4-bridge" => {
                let mut w = SimWorld::new_battle(&map, NationId::Germany, deu_cfg, rus_cfg, BattleScale::Small, MissionMode::Conquest, cli.seed);
                if let Some(br) = map.bridges.first() {
                    let dx = br.end[0] - br.start[0];
                    let dz = br.end[1] - br.start[1];
                    let len = (dx * dx + dz * dz).sqrt().max(1.0);
                    let dir = [dx / len, dz / len];
                    let right = [-dir[1], dir[0]];
                    let goal = [br.end[0] + dir[0] * 140.0, br.end[1] + dir[1] * 140.0];
                    let mut ids = Vec::new();
                    for (i, u) in w.units.iter_mut().filter(|u| u.nation == NationId::Germany && !u.archetype.role.is_infantry() && !u.archetype.role.is_air()).take(4).enumerate() {
                        let lat = (i as f32 - 1.5) * 14.0;
                        let sx = br.start[0] - dir[0] * (28.0 + i as f32 * 16.0) + right[0] * lat;
                        let sz = br.start[1] - dir[1] * (28.0 + i as f32 * 16.0) + right[1] * lat;
                        let sy = warsim_core::sample_walkable_y(&map, sx, sz);
                        u.pos = [sx, sy, sz];
                        u.hull_yaw = dir[0].atan2(dir[1]);
                        u.turret_yaw = u.hull_yaw;
                        ids.push(u.id);
                    }
                    w.issue_move_formation(&map, &ids, goal, OrderMoveMode::Move);
                }
                w
            }
            "overview" => {
                SimWorld::new_battle(&map, NationId::Germany, deu_cfg, rus_cfg, BattleScale::Medium, MissionMode::Conquest, cli.seed)
            }
            other => return Err(format!("Unknown --battle-mode: {other}")),
        };

        let steps = (cli.sim_seconds / FIXED_SIM_DT).round().max(0.0) as usize;
        for _ in 0..steps {
            sim.step(FIXED_SIM_DT, &map, &building_grid);
            renderer.time_sec += FIXED_SIM_DT;
        }
        log::info!(
            "Battle mode '{mode}' stepped {:.1}s ({} ticks): units={} proj={} smoke={} expl={}",
            cli.sim_seconds,
            steps,
            sim.units.len(),
            sim.projectiles.len(),
            sim.smoke_clouds.len(),
            sim.explosions.len()
        );

        let selected: Vec<UnitId> = match mode {
            "showcase-deu" | "showcase-rus" => sim.units.iter().take(1).map(|u| u.id).collect(),
            _ => Vec::new(),
        };
        auto_cam = match mode {
            "showcase-deu" | "showcase-rus" => {
                let c = sim.center_of_faction(if mode == "showcase-deu" {
                    NationId::Germany
                } else {
                    NationId::Russia
                });
                let mut cam = RtsCamera::new([c[0], 0.0, c[1]], 64.0, 0.34, 0.24);
                cam.snap(&map);
                Some(cam)
            }
            "v3-units" => {
                let c = sim.center_of_faction(NationId::Germany);
                let mut cam = RtsCamera::new([c[0] + 10.0, 0.0, c[1] + 12.0], 98.0, 0.42, 0.22);
                cam.snap(&map);
                Some(cam)
            }
            "v4-showcase" => {
                let tc = map.town_center;
                let mut cam = RtsCamera::new([tc[0], 0.0, tc[1]], 250.0, 0.58, 0.36);
                cam.snap(&map);
                Some(cam)
            }
            "v4-bridge" => Some(make_camera_for_bookmark(&map, CameraBookmark::MainBridge)),
            "action" | "v3-air" => {
                let dc = sim.center_of_faction(NationId::Germany);
                let rc = sim.center_of_faction(NationId::Russia);
                let mx = 0.5 * (dc[0] + rc[0]);
                let mz = 0.5 * (dc[1] + rc[1]);
                let yaw = (rc[0] - dc[0]).atan2(rc[1] - dc[1]) + 1.15;
                let mut cam = RtsCamera::new([mx, 0.0, mz], 360.0, yaw, 0.30);
                cam.snap(&map);
                Some(cam)
            }
            _ => Some(make_camera_for_bookmark(&map, CameraBookmark::Overview)),
        };
        let eye_opt = if let Some([x, z, dist, yaw_deg, pitch_deg]) = cli.cam {
            let mut c = RtsCamera::new([x, 0.0, z], dist, yaw_deg.to_radians(), pitch_deg.to_radians());
            c.snap(&map);
            Some(c.eye_position_safe(&map))
        } else {
            auto_cam.as_ref().map(|c| c.eye_position_safe(&map))
        };
        renderer.sync_sim(&device, &queue, &sim, &map, &selected, None, None, eye_opt, None);
    }

    let cam = if let Some([x, z, dist, yaw_deg, pitch_deg]) = cli.cam {
        let mut c = RtsCamera::new([x, 0.0, z], dist, yaw_deg.to_radians(), pitch_deg.to_radians());
        c.snap(&map);
        c
    } else if let Some(ac) = auto_cam {
        ac
    } else if let Some(bm) = cli.bookmark {
        make_camera_for_bookmark(&map, bm)
    } else {
        make_camera_for_bookmark(&map, CameraBookmark::Overview)
    };

    let mut overlays = OverlaySettings {
        contours: cli.contours,
        passability: cli.passability,
        precip_is_snow: cli.biome == Biome::AlpineWinter,
        ..Default::default()
    };
    if cli.battle_mode.as_deref() == Some("v4-showcase") {
        overlays.weather_fog_mult = 1.5;
        overlays.weather_cloud_boost = 0.35;
        overlays.weather_sun_dim = 0.72;
        overlays.precip_intensity = 0.45;
    }
    let los_target = if cli.los_ruin {
        map.landmark_ruin.or(Some(map.town_center))
    } else {
        cli.los
    };
    if let Some(los_xz) = los_target {
        let field = compute_los_field(&map, los_xz, cli.los_eye_h, cli.los_radius, 384);
        renderer.upload_los_field(&device, &queue, &field);
        overlays.los_active = true;
        overlays.los_origin_xz = [field.origin[0], field.origin[2]];
        overlays.los_radius_m = field.radius_m;
    }

    render_to_png(
        &device,
        &queue,
        &mut renderer,
        &cam,
        &map,
        cli.preset,
        overlays,
        w,
        h,
        out_path,
    )?;
    log::info!("Saved screenshot to {}", out_path.display());
    Ok(())
}

struct GpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_cfg: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_name: String,
    renderer: WorldRenderer,
    egui_renderer: egui_wgpu::Renderer,
    egui_state: egui_winit::State,
    egui_ctx: egui::Context,
    minimap_tex: Option<egui::TextureHandle>,
}

enum NetSession {
    None,
    Host(LanHost),
    Client {
        client: LanClient,
        local_slot: PlayerId,
        lobby: Option<LobbyState>,
    },
}

struct App {
    gpu: Option<GpuState>,
    mode: AppMode,
    setup: SkirmishSetup,
    net_session: NetSession,
    lan_browser: Option<LanBrowser>,
    discovered_lobbies: Vec<DiscoveredLobby>,
    mp_ui: MpUiState,
    net_snapshot_accum: f32,
    net_ping_accum: f32,
    net_last_snapshot_age: f32,
    net_dc_accum: f32,
    net_dc_fire_pending: (bool, bool),
    map: MapData,
    building_grid: BuildingGrid,
    camera: RtsCamera,
    ui_state: UiState,
    nations: NationCatalog,
    sim: Option<SimWorld>,
    battle_logger: Option<warsim_core::BattleLogRecorder>,
    battle_log_saved: bool,
    sim_accum: f32,
    sim_speed: f32,
    prev_nonzero_speed: f32,
    sim_dirty: bool,
    window_focused: bool,
    window_minimized: bool,
    next_frame_at: Instant,
    fps_cap: u32,
    shadow_quality: ShadowQuality,
    last_raycast_key: ([u32; 2], [u32; 3], [u32; 3]),
    selected_units: Vec<UnitId>,
    command_mode: CommandMode,
    active_formation: FormationKind,
    hq_open: bool,
    team_builder_open: bool,
    sp_battle_config_open: bool,
    custom_presets: Vec<warsim_core::TeamPreset>,
    last_badge_hits: Vec<ScreenBadgeHit>,
    last_left_click: Option<(Instant, UnitId)>,
    direct_control: Option<DirectControlState>,
    left_down: bool,
    left_press_px: [f32; 2],
    right_down: bool,
    right_dragged: bool,
    right_press_px: [f32; 2],
    middle_drag: bool,
    cursor_px: [f32; 2],
    last_frame: Instant,
    fps_accum: f32,
    fps_frames: u32,
    keys_down: std::collections::HashSet<KeyCode>,
    last_los_origin: [f32; 2],
    los_origin_xz: [f32; 2],
    los_eye_h: f32,
    cli: CliArgs,
}

impl App {
    fn new(cli: CliArgs) -> Self {
        let map_cfg = MapGenConfig {
            seed: cli.seed,
            size_m: cli.map_size_m,
            biome: cli.biome,
            map_type: cli.map_type,
            ..Default::default()
        };
        let map = generate_central_europe(&map_cfg);
        let building_grid = BuildingGrid::build(&map);
        let camera = make_camera_for_bookmark(&map, CameraBookmark::Overview);
        let nations = load_nations();
        let los_origin = map.town_center;

        let custom_presets = warsim_core::load_custom_presets(warsim_core::CUSTOM_PRESETS_PATH);
        let init_scale = BattleScale::Medium;
        let init_mode = MissionMode::Conquest;
        let init_preset =
            warsim_core::builtin_presets_for(nations.get(NationId::Germany), init_scale, init_mode)
                .into_iter()
                .next()
                .expect("builtin preset");
        let setup = SkirmishSetup {
            player_nation: NationId::Germany,
            enemy_nation: NationId::Russia,
            era: Era::ClassicModern,
            scale: init_scale,
            seed: cli.seed,
            preset: cli.preset,
            mission_mode: init_mode,
            biome: cli.biome,
            map_type: cli.map_type,
            map_size: if cli.map_size_m >= 5000.0 {
                MapSizePreset::Km6
            } else {
                MapSizePreset::Km4
            },
            weather_pref: WeatherPreference::Dynamic,
            ai_difficulty: warsim_core::AiDifficulty::Medium,
            roster: init_preset.roster,
            roster_name: init_preset.name,
            roster_customized: false,
            sp_slots: SkirmishSetup::default_sp_slots(
                NationId::Germany,
                NationId::Russia,
                warsim_core::AiDifficulty::Medium,
            ),
            sp_rules_customized: false,
            enable_bp_economy: init_mode.uses_live_economy(),
            starting_cp: 250.0,
            cp_income_mult: 1.0,
            ai_start_cp_bonus: 0.0,
            fog_of_war: true,
            vp_limit: 1000.0,
            match_duration_min: 20,
            tech_unlocked_start: 0,
        };

        Self {
            gpu: None,
            mode: AppMode::MainMenu,
            setup,
            net_session: NetSession::None,
            lan_browser: None,
            discovered_lobbies: Vec::new(),
            mp_ui: MpUiState::default(),
            net_snapshot_accum: 0.0,
            net_ping_accum: 0.0,
            net_last_snapshot_age: 0.0,
            net_dc_accum: 0.0,
            net_dc_fire_pending: (false, false),
            map,
            building_grid,
            camera,
            ui_state: UiState {
                show_hud: true,
                panel_open: true,
                show_controls: false,
                map_cfg,
                preset: cli.preset,
                contours: cli.contours,
                passability: cli.passability,
                los_enabled: cli.los.is_some(),
                los_pinned: cli.los.is_some(),
                los_eye_height: cli.los_eye_h,
                los_radius_m: cli.los_radius,
                fps: 60.0,
                frame_ms: 16.6,
                adapter_name: String::new(),
                cursor_hit: None,
                cursor_los: None,
                status_toast: None,
                sandbox: SandboxUiState::default(),
            },
            nations,
            sim: None,
            battle_logger: None,
            battle_log_saved: false,
            sim_accum: 0.0,
            sim_speed: 1.0,
            prev_nonzero_speed: 1.0,
            sim_dirty: false,
            window_focused: true,
            window_minimized: false,
            next_frame_at: Instant::now(),
            fps_cap: 60,
            shadow_quality: ShadowQuality::High,
            last_raycast_key: ([0; 2], [0; 3], [0; 3]),
            selected_units: Vec::new(),
            command_mode: CommandMode::None,
            active_formation: FormationKind::Line,
            hq_open: false,
            team_builder_open: false,
            sp_battle_config_open: false,
            custom_presets,
            last_badge_hits: Vec::new(),
            last_left_click: None,
            direct_control: None,
            left_down: false,
            left_press_px: [0.0, 0.0],
            right_down: false,
            right_dragged: false,
            right_press_px: [0.0, 0.0],
            middle_drag: false,
            cursor_px: [640.0, 360.0],
            last_frame: Instant::now(),
            fps_accum: 0.0,
            fps_frames: 0,
            keys_down: std::collections::HashSet::new(),
            last_los_origin: [-9999.0, -9999.0],
            los_origin_xz: cli.los.unwrap_or(los_origin),
            los_eye_h: cli.los_eye_h,
            cli,
        }
    }

    fn upload_minimap(gpu: &mut GpuState, map: &MapData) {
        let rgba = generate_minimap_rgba(map, MINIMAP_RES);
        let img = egui::ColorImage::from_rgba_unmultiplied(
            [MINIMAP_RES as usize, MINIMAP_RES as usize],
            &rgba,
        );
        gpu.minimap_tex = Some(gpu.egui_ctx.load_texture(
            "tactical_minimap",
            img,
            egui::TextureOptions::LINEAR,
        ));
    }

    fn init_gpu(&mut self, window: Arc<Window>) {
        let size = window.inner_size();
        let w = size.width.max(1);
        let h = size.height.max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(window.clone())
            .expect("Failed to create wgpu surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("No suitable GPU adapter found");

        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?})", info.name, info.backend);
        log::info!("Selected GPU: {adapter_name}");

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("warsim_device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        }))
        .expect("Failed to create GPU device");

        let caps = surface.get_capabilities(&adapter);
        let surface_format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .unwrap_or(caps.formats[0]);

        let surface_cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            color_space: wgpu::SurfaceColorSpace::default(),
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_cfg);

        let renderer = WorldRenderer::new(&device, &queue, surface_format, w, h, &self.map);

        let egui_ctx = egui::Context::default();
        apply_tactical_theme(&egui_ctx);
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &*window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let egui_renderer = egui_wgpu::Renderer::new(
            &device,
            surface_format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None,
                ..Default::default()
            },
        );

        self.ui_state.adapter_name = adapter_name.clone();
        let mut gpu = GpuState {
            window,
            surface,
            surface_cfg,
            device,
            queue,
            adapter_name,
            renderer,
            egui_renderer,
            egui_state,
            egui_ctx,
            minimap_tex: None,
        };
        Self::upload_minimap(&mut gpu, &self.map);
        self.gpu = Some(gpu);
    }

    fn start_battle(&mut self, setup: SkirmishSetup) {
        self.setup = setup.clone();
        self.ui_state.preset = setup.preset;
        self.ui_state.map_cfg.seed = setup.seed;
        self.ui_state.map_cfg.biome = setup.biome;
        self.ui_state.map_cfg.map_type = setup.map_type;
        self.ui_state.map_cfg.size_m = setup.map_size.meters();
        self.ui_state.los_enabled = false;
        self.ui_state.contours = false;
        self.ui_state.passability = false;
        self.command_mode = CommandMode::None;
        self.hq_open = false;
        self.selected_units.clear();
        self.sim_accum = 0.0;
        self.sim_speed = 1.0;
        self.prev_nonzero_speed = 1.0;

        self.map = generate_central_europe(&self.ui_state.map_cfg);
        self.building_grid = BuildingGrid::build(&self.map);

        let mut setup = setup;
        setup.ensure_sp_slots();
        setup.sp_slots[0].nation = setup.player_nation;
        setup.sp_slots[0].roster = setup.roster.clone();
        setup.sp_slots[0].roster_name = setup.roster_name.clone();
        setup.sp_slots[0].active = true;
        setup.sp_slots[0].is_ai = false;

        let sim = if setup.uses_multi_slot_engine() {
            for slot in setup.sp_slots.iter_mut().skip(1) {
                if !slot.active {
                    continue;
                }
                let cfg = self.nations.get(slot.nation);
                let presets = builtin_presets_for(cfg, setup.scale, setup.mission_mode);
                let picked = if slot.roster_name == "Zufällig" || slot.roster_name.is_empty() {
                    let h = setup
                        .seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add((slot.id.0 as u64 + 1) * 1442695040888963407);
                    presets
                        .get((h as usize) % presets.len().max(1))
                        .or_else(|| presets.first())
                } else {
                    presets
                        .iter()
                        .find(|p| p.name == slot.roster_name)
                        .or_else(|| presets.first())
                };
                if let Some(pr) = picked {
                    slot.roster = pr.roster.clone();
                    slot.roster_name = pr.name.clone();
                }
            }
            let lighting_preset_idx = match setup.preset {
                LightingPreset::Daylight => 0,
                LightingPreset::GoldenHour => 1,
                LightingPreset::Overcast => 2,
                LightingPreset::Dawn => 3,
            };
            let rules = MatchRules {
                mission_mode: setup.mission_mode,
                biome: setup.biome,
                map_type: setup.map_type,
                map_size: setup.map_size,
                scale: setup.scale,
                seed: setup.seed,
                weather_pref: setup.weather_pref,
                lighting_preset_idx,
                fog_of_war: setup.fog_of_war,
                enable_bp_economy: setup.enable_bp_economy,
                starting_cp: setup.starting_cp,
                cp_income_mult: setup.cp_income_mult,
                vp_limit: setup.vp_limit,
                match_duration_min: setup.match_duration_min,
                allow_custom_rosters: true,
                tech_unlocked_start: setup.tech_unlocked_start,
            };
            let mut sim = SimWorld::new_multiplayer_battle_full(
                &self.map,
                PlayerId(0),
                self.nations.clone(),
                rules,
                &setup.sp_slots,
            );
            if setup.ai_start_cp_bonus > 0.0 && sim.uses_live_economy {
                for p in &mut sim.players {
                    if p.is_ai {
                        p.cp += setup.ai_start_cp_bonus;
                    }
                }
            }
            let fc = sim
                .player_state(PlayerId(0))
                .map(|p| p.homebase.center)
                .unwrap_or(self.map.town_center);
            let yaw_to_town = (self.map.town_center[0] - fc[0]).atan2(self.map.town_center[1] - fc[1]);
            let mut cam = RtsCamera::new([fc[0], 0.0, fc[1]], 380.0, yaw_to_town, 0.46);
            cam.snap(&self.map);
            self.camera = cam;
            sim
        } else {
            let mut sim = SimWorld::new_battle_full(
                &self.map,
                setup.player_nation,
                setup.enemy_nation,
                self.nations.clone(),
                setup.scale,
                setup.mission_mode,
                setup.seed,
                Some(&setup.roster),
            );
            sim.set_weather_preference(setup.weather_pref);
            sim.set_ai_difficulty(setup.ai_difficulty);
            if setup.ai_start_cp_bonus > 0.0 && sim.uses_live_economy {
                if sim.side_idx(setup.enemy_nation) == 0 {
                    sim.cp_deu += setup.ai_start_cp_bonus;
                } else {
                    sim.cp_rus += setup.ai_start_cp_bonus;
                }
            }
            let fc = sim.center_of_faction(setup.player_nation);
            let yaw_to_town = (self.map.town_center[0] - fc[0]).atan2(self.map.town_center[1] - fc[1]);
            let mut cam = RtsCamera::new([fc[0], 0.0, fc[1]], 340.0, yaw_to_town, 0.44);
            cam.snap(&self.map);
            self.camera = cam;
            sim
        };
        self.sim = Some(sim);
        self.last_los_origin = [-9999.0, -9999.0];

        if let Some(gpu) = self.gpu.as_mut() {
            gpu.renderer.upload_map(&gpu.device, &gpu.queue, &self.map);
            Self::upload_minimap(gpu, &self.map);
            if let Some(sim) = &self.sim {
                gpu.renderer.sync_sim(
                    &gpu.device,
                    &gpu.queue,
                    sim,
                    &self.map,
                    &self.selected_units,
                    Some(sim.local_player_id),
                    None,
                    Some(self.camera.eye_position_safe(&self.map)),
                    None,
                );
            }
        }
        self.mode = AppMode::InBattle;
        self.sim_dirty = true;
        self.start_battle_log();
    }

    fn finalize_battle_log(&mut self) {
        if let (Some(logger), Some(sim)) = (self.battle_logger.as_mut(), self.sim.as_mut()) {
            logger.finalize(sim, &self.map);
        }
        self.battle_logger = None;
    }

    fn start_battle_log(&mut self) {
        self.finalize_battle_log();
        self.battle_log_saved = false;
        if self.is_mp_client() {
            return;
        }
        if let Some(sim) = &self.sim
            && !sim.sandbox_mode
        {
            match warsim_core::BattleLogRecorder::start_new(
                sim,
                &self.map,
                warsim_core::default_battle_log_dir(),
            ) {
                Ok(rec) => {
                    log::info!("Battle telemetry log started: {}", rec.auto_path().display());
                    self.battle_logger = Some(rec);
                }
                Err(e) => log::warn!("Could not start battle telemetry log: {e}"),
            }
        }
    }

    fn is_mp_client(&self) -> bool {
        matches!(self.net_session, NetSession::Client { .. })
    }

    fn is_mp_host(&self) -> bool {
        matches!(self.net_session, NetSession::Host(_))
    }

    fn is_multiplayer_sim(&self) -> bool {
        self.sim.as_ref().is_some_and(|s| s.is_multiplayer)
    }

    fn dispatch_mp_command(&mut self, cmd: PlayerCommand) {
        if let NetSession::Client { client, .. } = &self.net_session {
            let _ = client.send(ClientToHost::PlayerCmd(cmd));
        } else if let Some(sim) = self.sim.as_mut() {
            let pid = sim.local_player_id;
            sim.apply_player_command(&self.map, &self.building_grid, pid, &cmd);
            self.sim_dirty = true;
        }
    }

    fn default_preset_for(&self, nation: NationId, scale: BattleScale, mode: MissionMode) -> (TeamRoster, String) {
        let cfg = self.nations.get(nation);
        if let Some(p) = builtin_presets_for(cfg, scale, mode).into_iter().next() {
            (p.roster, p.name)
        } else {
            (TeamRoster::empty(nation), "Ausgewogen".to_string())
        }
    }

    fn start_mp_match(
        &mut self,
        rules: MatchRules,
        slots: Vec<PlayerSlotConfig>,
        local_slot: PlayerId,
    ) {
        self.selected_units.clear();
        self.command_mode = CommandMode::None;
        self.hq_open = false;
        self.exit_direct_control();
        self.sim_accum = 0.0;
        self.sim_speed = 1.0;
        self.prev_nonzero_speed = 1.0;
        self.net_snapshot_accum = 0.0;
        self.net_last_snapshot_age = 0.0;

        let map_cfg = MapGenConfig {
            seed: rules.seed,
            size_m: rules.map_size.meters(),
            biome: rules.biome,
            map_type: rules.map_type,
            ..Default::default()
        };
        self.ui_state.map_cfg = map_cfg.clone();
        self.map = generate_central_europe(&map_cfg);
        self.building_grid = BuildingGrid::build(&self.map);
        self.ui_state.preset = match rules.lighting_preset_idx % 4 {
            0 => LightingPreset::Daylight,
            1 => LightingPreset::GoldenHour,
            2 => LightingPreset::Overcast,
            _ => LightingPreset::Dawn,
        };

        let sim = SimWorld::new_multiplayer_battle_full(
            &self.map,
            local_slot,
            self.nations.clone(),
            rules,
            &slots,
        );
        let focus = sim
            .player_state(local_slot)
            .map(|p| p.homebase.center)
            .unwrap_or(self.map.town_center);
        let to_tc_x = self.map.town_center[0] - focus[0];
        let to_tc_z = self.map.town_center[1] - focus[1];
        let yaw = to_tc_x.atan2(to_tc_z) + std::f32::consts::PI;
        self.camera = RtsCamera::new([focus[0], 0.0, focus[1]], 620.0, yaw, 0.54);
        self.camera.snap(&self.map);

        self.sim = Some(sim);
        self.last_los_origin = [-9999.0, -9999.0];
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.renderer.upload_map(&gpu.device, &gpu.queue, &self.map);
            Self::upload_minimap(gpu, &self.map);
            if let Some(sim) = &self.sim {
                gpu.renderer.sync_sim(
                    &gpu.device,
                    &gpu.queue,
                    sim,
                    &self.map,
                    &self.selected_units,
                    if sim.fog_of_war_enabled {
                        Some(sim.local_player_id)
                    } else {
                        None
                    },
                    None,
                    Some(self.camera.eye_position_safe(&self.map)),
                    None,
                );
            }
        }
        self.mode = AppMode::InBattle;
        self.sim_dirty = true;
        self.start_battle_log();
    }

    fn apply_mp_action(&mut self, action: MpAction) {
        match action {
            MpAction::BackToMainMenu => {
                self.net_session = NetSession::None;
                self.lan_browser = None;
                self.mp_ui.lobby_team_builder_open = false;
                self.mp_ui.connecting_to = None;
                self.mp_ui.error_banner = None;
                self.mode = AppMode::MainMenu;
            }
            MpAction::HostLobby {
                lobby_name,
                host_name,
                port,
            } => {
                let lname = if lobby_name.is_empty() {
                    "WarSim LAN-Gefecht".to_string()
                } else {
                    lobby_name
                };
                let hname = if host_name.is_empty() {
                    "Host".to_string()
                } else {
                    host_name
                };
                match LanHost::start(lname, hname, port, true) {
                    Ok(host) => {
                        let st = host.lobby_state();
                        let (r0, rn0) = self.default_preset_for(
                            NationId::Germany,
                            st.rules.scale,
                            st.rules.mission_mode,
                        );
                        host.update_host_slot(NationId::Germany, 0, true, r0, rn0);
                        let (r1, rn1) = self.default_preset_for(
                            NationId::Russia,
                            st.rules.scale,
                            st.rules.mission_mode,
                        );
                        host.set_slot_ai(
                            PlayerId(1),
                            true,
                            NationId::Russia,
                            1,
                            AiDifficulty::Medium,
                            r1,
                            rn1,
                        );
                        self.net_session = NetSession::Host(host);
                        self.lan_browser = None;
                        self.mp_ui.error_banner = None;
                        self.mp_ui.lobby_team_builder_open = false;
                        self.mode = AppMode::MultiplayerLobby;
                    }
                    Err(e) => {
                        self.mp_ui.error_banner =
                            Some(format!("Lobby konnte nicht erstellt werden: {e}"));
                    }
                }
            }
            MpAction::JoinLobby { addr, player_name } => {
                let normalized = if addr.contains(':') {
                    addr
                } else {
                    format!("{addr}:{DEFAULT_GAME_PORT}")
                };
                let parsed: Result<SocketAddr, _> = normalized.parse();
                match parsed {
                    Ok(sock_addr) => {
                        let pname = if player_name.is_empty() {
                            "Spieler".to_string()
                        } else {
                            player_name
                        };
                        let client = LanClient::connect_async(sock_addr, pname);
                        self.net_session = NetSession::Client {
                            client,
                            local_slot: PlayerId(1),
                            lobby: None,
                        };
                        self.mp_ui.connecting_to = Some(sock_addr.to_string());
                        self.mp_ui.error_banner = None;
                        self.mp_ui.lobby_team_builder_open = false;
                        self.ui_state.status_toast =
                            Some((format!("Verbinde mit {sock_addr}…"), 2.5));
                    }
                    Err(_) => {
                        self.mp_ui.error_banner =
                            Some(format!("Ungültige Adresse: '{normalized}' (erwartet IP:Port)"));
                    }
                }
            }
            MpAction::CancelConnect => {
                self.net_session = NetSession::None;
                self.mp_ui.connecting_to = None;
            }
            MpAction::LeaveLobby => {
                self.net_session = NetSession::None;
                self.mp_ui.lobby_team_builder_open = false;
                self.mp_ui.connecting_to = None;
                self.lan_browser = LanBrowser::start().ok();
                self.mode = AppMode::MultiplayerBrowser;
            }
            MpAction::UpdateRules(rules) => {
                if let NetSession::Host(host) = &self.net_session {
                    host.set_rules(rules);
                }
            }
            MpAction::UpdateLocalSlot {
                nation,
                team,
                ready,
                roster,
                roster_name,
            } => match &self.net_session {
                NetSession::Host(host) => {
                    host.update_host_slot(nation, team, ready, roster, roster_name);
                }
                NetSession::Client { client, .. } => {
                    let _ = client.send(ClientToHost::UpdateMySlot {
                        nation,
                        team,
                        ready,
                        roster,
                        roster_name,
                    });
                }
                NetSession::None => {}
            },
            MpAction::ApplyQuickSetup(kind) => {
                let (target_count, teams): (usize, [u8; MAX_PLAYERS]) = match kind {
                    QuickMpSetup::Vs1v1 => (2, [0, 1, 2, 3, 4, 5]),
                    QuickMpSetup::Ffa3 => (3, [0, 1, 2, 3, 4, 5]),
                    QuickMpSetup::Team2v1 => (3, [0, 0, 1, 3, 4, 5]),
                    QuickMpSetup::Team3v1 => (4, [0, 0, 0, 1, 4, 5]),
                    QuickMpSetup::Team2v2 => (4, [0, 1, 0, 1, 4, 5]),
                    QuickMpSetup::Team3v3 => (6, [0, 1, 0, 1, 0, 1]),
                    QuickMpSetup::Ffa4 => (4, [0, 1, 2, 3, 4, 5]),
                    QuickMpSetup::Ffa6 => (6, [0, 1, 2, 3, 4, 5]),
                };
                if let NetSession::Host(host) = &self.net_session {
                    let st = host.lobby_state();
                    let scale = st.rules.scale;
                    let mode = st.rules.mission_mode;
                    let mut updates: Vec<(PlayerId, bool, bool, NationId, u8, AiDifficulty)> =
                        Vec::new();
                    for (i, slot) in st.slots.iter().enumerate() {
                        if i == 0 {
                            updates.push((slot.id, true, false, slot.nation, teams[i], slot.ai_difficulty));
                        } else if !slot.active || slot.is_ai {
                            if i < target_count {
                                let nat = NationId::all()[i % NationId::COUNT];
                                updates.push((slot.id, true, true, nat, teams[i], slot.ai_difficulty));
                            } else {
                                updates.push((slot.id, false, true, slot.nation, teams[i], slot.ai_difficulty));
                            }
                        }
                    }
                    drop(st);
                    let host_cur = host.lobby_state().slots[0].clone();
                    host.update_host_slot(
                        host_cur.nation,
                        teams[0],
                        true,
                        host_cur.roster,
                        host_cur.roster_name,
                    );
                    for (pid, active, is_ai, nat, team, diff) in updates {
                        if pid == PlayerId(0) || !is_ai {
                            continue;
                        }
                        if active {
                            let (r, rn) = self.default_preset_for(nat, scale, mode);
                            host.set_slot_ai(pid, true, nat, team, diff, r, rn);
                        } else {
                            host.set_slot_open(pid);
                        }
                    }
                }
            }
            MpAction::SetSlotAi {
                slot,
                active,
                nation,
                team,
                diff,
                roster,
                roster_name,
            } => {
                if let NetSession::Host(host) = &self.net_session {
                    host.set_slot_ai(slot, active, nation, team, diff, roster, roster_name);
                }
            }
            MpAction::SetSlotOpen(slot) => {
                if let NetSession::Host(host) = &self.net_session {
                    host.set_slot_open(slot);
                }
            }
            MpAction::KickSlot(slot) => {
                if let NetSession::Host(host) = &self.net_session {
                    host.kick_player(slot, "Vom Host entfernt");
                }
            }
            MpAction::SendChat(text) => match &self.net_session {
                NetSession::Host(host) => host.send_chat(text),
                NetSession::Client { client, .. } => {
                    let _ = client.send(ClientToHost::SendChat(text));
                }
                NetSession::None => {}
            },
            MpAction::StartMatch => {
                let res = if let NetSession::Host(host) = &self.net_session {
                    Some(host.start_match())
                } else {
                    None
                };
                match res {
                    Some(Ok((rules, slots))) => {
                        self.mp_ui.error_banner = None;
                        self.start_mp_match(rules, slots, PlayerId(0));
                    }
                    Some(Err(msg)) => {
                        self.mp_ui.error_banner = Some(msg);
                    }
                    None => {}
                }
            }
        }
    }

    fn poll_network(&mut self, dt: f32) {
        if self.mode == AppMode::MultiplayerBrowser
            && let Some(browser) = self.lan_browser.as_mut()
        {
            self.discovered_lobbies = browser.poll().to_vec();
        }

        let mut host_events: Vec<HostEvent> = Vec::new();
        let mut client_events: Vec<ClientEvent> = Vec::new();
        match &mut self.net_session {
            NetSession::Host(host) => {
                host_events = host.drain_events();
            }
            NetSession::Client { client, .. } => {
                client_events = client.drain_events();
                self.net_ping_accum += dt;
                if self.net_ping_accum >= 2.0 {
                    self.net_ping_accum = 0.0;
                    client.send_ping();
                }
            }
            NetSession::None => {}
        }

        for ev in host_events {
            match ev {
                HostEvent::ClientJoined { name, .. } => {
                    self.ui_state.status_toast = Some((format!("{name} ist beigetreten."), 2.4));
                }
                HostEvent::ClientLeft { reason, .. } => {
                    self.ui_state.status_toast = Some((format!("Spieler getrennt: {reason}"), 2.4));
                }
                HostEvent::PlayerCommandReceived { slot, cmd } => {
                    if let Some(sim) = self.sim.as_mut() {
                        sim.apply_player_command(&self.map, &self.building_grid, slot, &cmd);
                        self.sim_dirty = true;
                    }
                }
                HostEvent::LobbyChanged(_) | HostEvent::ChatReceived(_) => {}
            }
        }

        let mut latest_snap = None;
        for ev in client_events {
            match ev {
                ClientEvent::Connected {
                    assigned_slot,
                    lobby,
                } => {
                    if let NetSession::Client {
                        local_slot,
                        lobby: lslot,
                        ..
                    } = &mut self.net_session
                    {
                        *local_slot = assigned_slot;
                        *lslot = Some(lobby);
                    }
                    self.lan_browser = None;
                    self.mp_ui.connecting_to = None;
                    self.mode = AppMode::MultiplayerLobby;
                    self.mp_ui.error_banner = None;
                }
                ClientEvent::Rejected(reason) => {
                    latest_snap = None;
                    self.net_session = NetSession::None;
                    self.mp_ui.connecting_to = None;
                    self.lan_browser = LanBrowser::start().ok();
                    self.mp_ui.error_banner = Some(format!("Abgelehnt: {reason}"));
                    self.mode = AppMode::MultiplayerBrowser;
                }
                ClientEvent::LobbyUpdated(lobby) => {
                    if let NetSession::Client { lobby: lslot, .. } = &mut self.net_session {
                        *lslot = Some(lobby);
                    }
                }
                ClientEvent::ChatReceived(msg) => {
                    if let NetSession::Client {
                        lobby: Some(l), ..
                    } = &mut self.net_session
                    {
                        l.chat.push(msg);
                        if l.chat.len() > 40 {
                            l.chat.remove(0);
                        }
                    }
                }
                ClientEvent::MatchStarted {
                    rules,
                    slots,
                    local_slot,
                } => {
                    latest_snap = None;
                    if let NetSession::Client {
                        local_slot: ls, ..
                    } = &mut self.net_session
                    {
                        *ls = local_slot;
                    }
                    self.start_mp_match(rules, slots, local_slot);
                }
                ClientEvent::SnapshotReceived(snap) => {
                    // Coalesce queued snapshots so the client always jumps straight to the newest state.
                    latest_snap = Some(snap);
                }
                ClientEvent::MatchEnded(reason) => {
                    latest_snap = None;
                    self.sim = None;
                    self.selected_units.clear();
                    self.command_mode = CommandMode::None;
                    self.hq_open = false;
                    self.exit_direct_control();
                    if let Some(gpu) = self.gpu.as_mut() {
                        gpu.renderer.clear_sim();
                    }
                    self.ui_state.status_toast = Some((reason, 3.0));
                    self.mode = AppMode::MultiplayerLobby;
                }
                ClientEvent::Disconnected(reason) => {
                    latest_snap = None;
                    self.net_session = NetSession::None;
                    self.mp_ui.connecting_to = None;
                    self.sim = None;
                    self.selected_units.clear();
                    self.command_mode = CommandMode::None;
                    self.hq_open = false;
                    self.exit_direct_control();
                    if let Some(gpu) = self.gpu.as_mut() {
                        gpu.renderer.clear_sim();
                    }
                    self.lan_browser = LanBrowser::start().ok();
                    self.mp_ui.error_banner = Some(reason);
                    self.mode = AppMode::MultiplayerBrowser;
                }
            }
        }
        if let Some(snap) = latest_snap {
            self.sim_speed = snap.sim_speed;
            self.net_last_snapshot_age = 0.0;
            if let Some(sim) = self.sim.as_mut() {
                sim.apply_net_snapshot(snap, &self.map);
                if !sim.sandbox_mode && sim.outcome != BattleOutcome::Ongoing {
                    self.mode = AppMode::AfterAction;
                }
                self.selected_units
                    .retain(|id| sim.find_unit(*id).is_some_and(|u| u.alive));
                self.sim_dirty = true;
            }
        }
    }

    fn apply_ui_action(&mut self, action: UiAction, event_loop: Option<&ActiveEventLoop>) {
        match action {
            UiAction::StartBattle(setup) => self.start_battle(setup),
            UiAction::OpenMultiplayer => {
                self.net_session = NetSession::None;
                self.mp_ui.connecting_to = None;
                self.mp_ui.error_banner = None;
                self.discovered_lobbies.clear();
                self.lan_browser = LanBrowser::start().ok();
                self.mode = AppMode::MultiplayerBrowser;
            }
            UiAction::ReturnToMpLobby => {
                self.finalize_battle_log();
                self.sim = None;
                self.selected_units.clear();
                self.command_mode = CommandMode::None;
                self.hq_open = false;
                self.exit_direct_control();
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.renderer.clear_sim();
                }
                if let NetSession::Host(host) = &self.net_session {
                    host.end_match("Host kehrt in die Lobby zurück".to_string());
                }
                self.mode = AppMode::MultiplayerLobby;
            }
            UiAction::OpenSandbox => {
                self.mode = AppMode::MapSandbox;
                self.selected_units.clear();
                self.command_mode = CommandMode::None;
                self.hq_open = false;
                self.sim_accum = 0.0;
                self.sim_speed = 1.0;
                self.prev_nonzero_speed = 1.0;
                self.ui_state.sandbox.fps_cap = self.fps_cap;
                self.ui_state.sandbox.shadow_quality = self.shadow_quality;
                let sim = SimWorld::new_sandbox_full(
                    &self.map,
                    self.setup.player_nation,
                    self.setup.enemy_nation,
                    self.nations.clone(),
                    self.ui_state.map_cfg.seed,
                );
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.renderer.sync_sim(
                        &gpu.device,
                        &gpu.queue,
                        &sim,
                        &self.map,
                        &self.selected_units,
                        None,
                        None,
                        Some(self.camera.eye_position_safe(&self.map)),
                        None,
                    );
                }
                self.sim = Some(sim);
                self.sim_dirty = true;
            }
            UiAction::SetFpsCap(cap) => {
                self.fps_cap = cap.clamp(24, 60);
                self.ui_state.sandbox.fps_cap = self.fps_cap;
            }
            UiAction::SetShadowQuality(q) => {
                self.shadow_quality = q;
                self.ui_state.sandbox.shadow_quality = q;
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.renderer.set_shadow_quality(q);
                }
            }
            UiAction::OpenTeamBuilder => {
                self.team_builder_open = true;
                self.sp_battle_config_open = false;
            }
            UiAction::CloseTeamBuilder => {
                self.team_builder_open = false;
            }
            UiAction::OpenSpBattleConfig => {
                self.sp_battle_config_open = true;
                self.team_builder_open = false;
            }
            UiAction::CloseSpBattleConfig => {
                self.sp_battle_config_open = false;
            }
            UiAction::SaveTeamPreset(name) => {
                let clean = name.trim().to_string();
                if !clean.is_empty() {
                    let nat = self.setup.player_nation;
                    self.custom_presets
                        .retain(|p| !(p.roster.nation == nat && p.name == clean));
                    self.custom_presets.push(warsim_core::TeamPreset {
                        name: clean.clone(),
                        description: "Eigene gespeicherte Vorlage".to_string(),
                        builtin: false,
                        roster: self.setup.roster.clone(),
                    });
                    self.setup.roster_name = clean.clone();
                    self.setup.roster_customized = true;
                    if let Err(e) = warsim_core::save_custom_presets(
                        warsim_core::CUSTOM_PRESETS_PATH,
                        &self.custom_presets,
                    ) {
                        log::error!("Failed to save custom presets: {e}");
                        self.ui_state.status_toast = Some((format!("Speicherfehler: {e}"), 3.5));
                    } else {
                        self.ui_state.status_toast =
                            Some((format!("Vorlage '{clean}' gespeichert."), 2.2));
                    }
                }
            }
            UiAction::DeleteTeamPreset(name) => {
                let nat = self.setup.player_nation;
                self.custom_presets
                    .retain(|p| !(p.roster.nation == nat && p.name == name));
                if let Err(e) = warsim_core::save_custom_presets(
                    warsim_core::CUSTOM_PRESETS_PATH,
                    &self.custom_presets,
                ) {
                    log::error!("Failed to delete custom preset: {e}");
                }
            }
            UiAction::SaveBattleLog => {
                if let (Some(logger), Some(sim)) = (self.battle_logger.as_mut(), self.sim.as_mut())
                {
                    match logger.save_permanent(sim, &self.map) {
                        Ok(path) => {
                            self.battle_log_saved = true;
                            log::info!("Battle log saved permanently: {}", path.display());
                            sim.log_event(
                                None,
                                format!(
                                    "Gefechts-Log dauerhaft gesichert ({})",
                                    path.file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("saved.log")
                                ),
                            );
                        }
                        Err(e) => log::warn!("Failed to save battle log: {e}"),
                    }
                }
            }
            UiAction::OpenBattleLogsFolder => {
                let dir = self
                    .battle_logger
                    .as_ref()
                    .map(|l| l.base_dir().to_path_buf())
                    .unwrap_or_else(warsim_core::default_battle_log_dir);
                let _ = std::fs::create_dir_all(&dir);
                #[cfg(target_os = "windows")]
                {
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                }
                #[cfg(target_os = "linux")]
                {
                    let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
                }
                #[cfg(target_os = "macos")]
                {
                    let _ = std::process::Command::new("open").arg(&dir).spawn();
                }
            }
            UiAction::ReturnToMainMenu => {
                self.finalize_battle_log();
                self.net_session = NetSession::None;
                self.mp_ui.connecting_to = None;
                self.lan_browser = None;
                self.mode = AppMode::MainMenu;
                self.sim = None;
                self.selected_units.clear();
                self.command_mode = CommandMode::None;
                self.hq_open = false;
                self.exit_direct_control();
                self.ui_state.los_enabled = false;
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.renderer.clear_sim();
                }
                self.camera = make_camera_for_bookmark(&self.map, CameraBookmark::Overview);
            }
            UiAction::ResumeBattle => {
                if self.mode == AppMode::Paused {
                    self.mode = AppMode::InBattle;
                }
            }
            UiAction::RestartBattle => {
                self.finalize_battle_log();
                self.net_session = NetSession::None;
                self.mp_ui.connecting_to = None;
                let s = self.setup.clone();
                self.start_battle(s);
            }
            UiAction::QuitApp => {
                self.finalize_battle_log();
                if let Some(el) = event_loop {
                    el.exit();
                }
            }
            UiAction::SetSimSpeed(spd) => {
                if self.is_mp_client() {
                    return;
                }
                let clamped = spd.clamp(0.0, 4.0);
                if clamped > 0.01 {
                    self.prev_nonzero_speed = clamped;
                }
                self.sim_speed = clamped;
            }
            UiAction::SelectUnits(ids, additive) => {
                if additive {
                    for id in ids {
                        if let Some(pos) = self.selected_units.iter().position(|u| *u == id) {
                            self.selected_units.remove(pos);
                        } else {
                            self.selected_units.push(id);
                        }
                    }
                } else {
                    self.selected_units = ids;
                }
            }
            UiAction::FocusWorldPos(xz) => {
                self.camera.target.x = xz[0].clamp(0.0, self.map.size_m);
                self.camera.target.z = xz[1].clamp(0.0, self.map.size_m);
            }
            UiAction::SetCommandMode(cm) => {
                self.command_mode = cm;
            }
            UiAction::TriggerPopSmoke => {
                if self.is_multiplayer_sim() {
                    let ids = self.selected_units.clone();
                    self.dispatch_mp_command(PlayerCommand::PopSmoke { unit_ids: ids });
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.issue_pop_smoke(&self.selected_units);
                }
            }
            UiAction::TriggerUnloadOrDismount => {
                if self.is_multiplayer_sim() {
                    let ids = self.selected_units.clone();
                    self.dispatch_mp_command(PlayerCommand::UnloadOrDismount { unit_ids: ids });
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.issue_dismount_or_unload(&self.map, &self.selected_units);
                }
            }
            UiAction::TriggerStop => {
                if self.is_multiplayer_sim() {
                    let ids = self.selected_units.clone();
                    self.dispatch_mp_command(PlayerCommand::Stop { unit_ids: ids });
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.issue_stop(&self.selected_units);
                }
                self.command_mode = CommandMode::None;
            }
            UiAction::TriggerUnitLos => {
                if self.ui_state.los_enabled {
                    self.ui_state.los_enabled = false;
                } else if let Some(sim) = &self.sim
                    && let Some(first_id) = self.selected_units.first()
                    && let Some(u) = sim.find_unit(*first_id)
                {
                    self.los_origin_xz = [u.pos[0], u.pos[2]];
                    self.ui_state.los_eye_height = if u.archetype.role.is_infantry() { 2.0 } else { 3.2 };
                    self.ui_state.los_radius_m = u.archetype.optics_range_m.clamp(600.0, 3000.0);
                    self.ui_state.los_enabled = true;
                    self.ui_state.los_pinned = true;
                    self.last_los_origin = [-9999.0, -9999.0];
                }
            }
            UiAction::ToggleContours => self.ui_state.contours = !self.ui_state.contours,
            UiAction::TogglePassability => self.ui_state.passability = !self.ui_state.passability,
            UiAction::SetLighting(p) => {
                self.ui_state.preset = p;
                self.setup.preset = p;
            }
            UiAction::EnterDirectControl(uid) => self.enter_direct_control(uid),
            UiAction::ExitDirectControl => self.exit_direct_control(),
            UiAction::SkipPrepTime => {
                if self.is_multiplayer_sim() {
                    self.dispatch_mp_command(PlayerCommand::SkipPrepTime);
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.skip_prep_time();
                }
            }
            UiAction::ToggleHqPanel => {
                self.hq_open = !self.hq_open;
                self.sim_dirty = true;
            }
            UiAction::BuyUpgrade(upg) => {
                if self.is_multiplayer_sim() {
                    self.dispatch_mp_command(PlayerCommand::BuyUpgrade(upg));
                } else if let Some(sim) = self.sim.as_mut() {
                    let pn = sim.player_nation;
                    sim.buy_upgrade(pn, upg);
                }
            }
            UiAction::RequisitionUnit(arch_id) => {
                if self.is_multiplayer_sim() {
                    let rally = Some([self.camera.target.x, self.camera.target.z]);
                    self.dispatch_mp_command(PlayerCommand::RequisitionUnit {
                        archetype_id: arch_id,
                        rally_xz: rally,
                    });
                } else if let Some(sim) = self.sim.as_mut() {
                    let pn = sim.player_nation;
                    let rally = Some([self.camera.target.x, self.camera.target.z]);
                    if let Some(uid) = sim.requisition_unit(&self.map, pn, &arch_id, rally) {
                        self.selected_units = vec![uid];
                    }
                }
            }
            UiAction::StartAirStrikeMode(arch_id) => {
                self.hq_open = false;
                if self.mode == AppMode::Paused {
                    self.mode = AppMode::InBattle;
                }
                self.command_mode = CommandMode::AirStrike { archetype_id: arch_id };
            }
            UiAction::StartReconDroneMode => {
                self.hq_open = false;
                if self.mode == AppMode::Paused {
                    self.mode = AppMode::InBattle;
                }
                self.command_mode = CommandMode::ReconDrone;
            }
            UiAction::CycleFireRule => {
                if self.is_multiplayer_sim() {
                    let ids = self.selected_units.clone();
                    self.dispatch_mp_command(PlayerCommand::CycleFireRule { unit_ids: ids });
                } else if let Some(sim) = self.sim.as_mut() {
                    if let Some(next) = sim.cycle_fire_rule(&self.selected_units) {
                        self.ui_state.status_toast = Some((format!("Feuerbefehl: {}", next.label_de()), 2.0));
                    }
                }
            }
            UiAction::SetFormation(f) => {
                self.active_formation = f;
                self.ui_state.status_toast = Some((format!("Formation: {}", f.label_de()), 1.8));
            }
            UiAction::SetJetMission(m) => {
                if self.is_multiplayer_sim() {
                    let ids = self.selected_units.clone();
                    self.dispatch_mp_command(PlayerCommand::JetMission {
                        unit_ids: ids,
                        mission: m,
                        target_xz: None,
                    });
                    self.ui_state.status_toast = Some((format!("Jet-Auftrag: {}", m.label_de()), 2.2));
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.issue_jet_mission(&self.selected_units, m, None);
                    self.ui_state.status_toast = Some((format!("Jet-Auftrag: {}", m.label_de()), 2.2));
                    self.sim_dirty = true;
                }
            }
            UiAction::AssignTaskforce { slot, stance } => {
                if self.is_multiplayer_sim() {
                    if !self.selected_units.is_empty() {
                        let ids = self.selected_units.clone();
                        let obj = [self.camera.target.x, self.camera.target.z];
                        self.dispatch_mp_command(PlayerCommand::AssignTaskforce {
                            slot,
                            unit_ids: ids,
                            stance,
                            objective_xz: obj,
                        });
                    }
                } else if let Some(sim) = self.sim.as_mut()
                    && !self.selected_units.is_empty()
                {
                    let obj = [self.camera.target.x, self.camera.target.z];
                    sim.assign_to_taskforce(slot, &self.selected_units, stance, obj);
                }
            }
            UiAction::SetTaskforceStance(tf_id, stance) => {
                if self.is_multiplayer_sim() {
                    self.dispatch_mp_command(PlayerCommand::SetTaskforceStance { tf_id, stance });
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.set_taskforce_stance(tf_id, stance);
                    self.sim_dirty = true;
                }
            }
            UiAction::SetTaskforceZone(tf_id, zone_id) => {
                if self.is_multiplayer_sim() {
                    let obj_opt = self
                        .sim
                        .as_ref()
                        .and_then(|s| s.zones.iter().find(|z| z.id == zone_id).map(|z| z.center));
                    if let Some(objective_xz) = obj_opt {
                        self.dispatch_mp_command(PlayerCommand::SetTaskforceObjective {
                            tf_id,
                            objective_xz,
                        });
                    }
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.set_taskforce_zone_objective(tf_id, zone_id);
                    self.sim_dirty = true;
                }
            }
            UiAction::RemoveUnitFromTaskforce(uid) => {
                if self.is_multiplayer_sim() {
                    self.dispatch_mp_command(PlayerCommand::RemoveUnitFromTaskforce(uid));
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.remove_unit_from_taskforce(uid);
                    self.sim_dirty = true;
                }
            }
            UiAction::AutoOrganizeTaskforces => {
                if self.is_multiplayer_sim() {
                    self.dispatch_mp_command(PlayerCommand::AutoOrganizeTaskforces);
                } else if let Some(sim) = self.sim.as_mut() {
                    let pn = sim.player_nation;
                    sim.auto_organize_taskforces(&self.map, pn);
                    let cnt = sim.taskforces.iter().filter(|t| t.nation == pn).count();
                    self.ui_state.status_toast = Some((
                        format!("Kommandeur: {cnt} Kampfgruppen automatisch eingeteilt!"),
                        2.5,
                    ));
                    self.sim_dirty = true;
                }
            }
            UiAction::AssignUnassignedToTaskforces => {
                if self.is_multiplayer_sim() {
                    self.dispatch_mp_command(PlayerCommand::AssignUnassignedToTaskforces);
                } else if let Some(sim) = self.sim.as_mut() {
                    let pn = sim.player_nation;
                    let cnt = sim.assign_unassigned_to_taskforces(&self.map, pn);
                    if cnt > 0 {
                        self.ui_state.status_toast = Some((
                            format!("Kommandeur: {cnt} Reserve-Einh. zugeteilt."),
                            2.2,
                        ));
                    }
                    self.sim_dirty = true;
                }
            }
            UiAction::DisbandAllTaskforces => {
                if self.is_multiplayer_sim() {
                    self.dispatch_mp_command(PlayerCommand::DisbandAllTaskforces);
                } else if let Some(sim) = self.sim.as_mut() {
                    let pn = sim.player_nation;
                    sim.disband_all_taskforces(pn);
                    self.sim_dirty = true;
                }
            }
            UiAction::DisbandTaskforce(tf_id) => {
                if self.is_multiplayer_sim() {
                    self.dispatch_mp_command(PlayerCommand::DisbandTaskforce(tf_id));
                } else if let Some(sim) = self.sim.as_mut() {
                    sim.disband_taskforce(tf_id);
                }
            }
            UiAction::SelectTaskforce(tf_id) => {
                if let Some(sim) = self.sim.as_ref()
                    && let Some(tf) = sim.taskforces.iter().find(|t| t.id == tf_id)
                {
                    self.selected_units = tf.unit_ids.clone();
                }
            }
            UiAction::RandomizeSeed => {
                let mut x = self.setup.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
                x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                self.setup.seed = (x ^ (x >> 31)) % 99_999_999;
            }
        }
    }

    /// Confirms global HQ/Commander targeting modes (AirStrike, CommanderTarget, ReconDrone, LayMinefield)
    /// without requiring any unit to be selected for global modes. Works for both Left- and Right-Click!
    fn try_confirm_targeted_mode(&mut self) -> bool {
        let mode = self.command_mode.clone();
        if !matches!(
            mode,
            CommandMode::AirStrike { .. }
                | CommandMode::CommanderTarget(_)
                | CommandMode::ReconDrone
                | CommandMode::LayMinefield
                | CommandMode::DeployBridge
        ) {
            return false;
        }
        let Some(hit) = self.ui_state.cursor_hit else {
            return true;
        };
        let is_mp = self.is_multiplayer_sim();
        if self.sim.is_none() {
            return true;
        }
        let target_xz = [hit[0], hit[2]];
        if is_mp {
            let cmd = match mode {
                CommandMode::AirStrike { archetype_id } => PlayerCommand::CallAirstrike {
                    archetype_id,
                    target_xz,
                },
                CommandMode::CommanderTarget(tf_id) => PlayerCommand::SetTaskforceObjective {
                    tf_id,
                    objective_xz: target_xz,
                },
                CommandMode::ReconDrone => PlayerCommand::CallReconDrone { target_xz },
                CommandMode::LayMinefield => PlayerCommand::LayMinefield {
                    unit_ids: self.selected_units.clone(),
                    target_xz,
                },
                CommandMode::DeployBridge => PlayerCommand::DeployBridge {
                    unit_ids: self.selected_units.clone(),
                    target_xz,
                },
                _ => return true,
            };
            self.dispatch_mp_command(cmd);
            self.command_mode = CommandMode::None;
            self.sim_dirty = true;
            return true;
        }
        let Some(sim) = self.sim.as_mut() else {
            return true;
        };
        let pn = sim.player_nation;
        match mode {
            CommandMode::AirStrike { archetype_id } => {
                sim.call_airstrike(&self.map, pn, &archetype_id, target_xz);
            }
            CommandMode::CommanderTarget(tf_id) => {
                sim.set_taskforce_objective(tf_id, target_xz);
            }
            CommandMode::ReconDrone => {
                sim.call_recon_drone(&self.map, pn, target_xz);
            }
            CommandMode::LayMinefield => {
                sim.issue_lay_minefield(&self.map, &self.selected_units, target_xz);
                sim.mark_player_override(&self.selected_units);
            }
            CommandMode::DeployBridge => {
                if !sim.issue_deploy_bridge(&self.map, &self.selected_units, target_xz) {
                    return true;
                }
                sim.mark_player_override(&self.selected_units);
            }
            _ => {}
        }
        self.command_mode = CommandMode::None;
        self.sim_dirty = true;
        true
    }

    fn handle_battle_left_click(&mut self, additive: bool) {
        let px = self.cursor_px;
        let dx = px[0] - self.left_press_px[0];
        let dy = px[1] - self.left_press_px[1];
        let drag_dist = (dx * dx + dy * dy).sqrt();

        if drag_dist <= 8.0 && self.try_confirm_targeted_mode() {
            return;
        }

        let Some(sim) = self.sim.as_ref() else {
            return;
        };
        let Some(gpu) = self.gpu.as_ref() else {
            return;
        };

        if drag_dist > 8.0 {
            // Marquee box select all visible friendly units inside rect (either nation in Sandbox!).
            let min_x = px[0].min(self.left_press_px[0]);
            let max_x = px[0].max(self.left_press_px[0]);
            let min_y = px[1].min(self.left_press_px[1]);
            let max_y = px[1].max(self.left_press_px[1]);
            let w = gpu.surface_cfg.width as f32;
            let h = gpu.surface_cfg.height as f32;
            let vp = self.camera.view_proj_matrix(w / h.max(1.0), &self.map);

            let mut hits = Vec::new();
            for u in &sim.units {
                let own_ok = sim.sandbox_mode
                    || if sim.is_multiplayer {
                        u.owner == sim.local_player_id
                    } else {
                        u.nation == sim.player_nation
                    };
                if !u.alive || !own_ok || u.is_embarked() {
                    continue;
                }
                let clip = vp * glam::Vec4::new(u.pos[0], u.pos[1] + 2.0, u.pos[2], 1.0);
                if clip.w > 0.1 {
                    let sx = (clip.x / clip.w * 0.5 + 0.5) * w;
                    let sy = (0.5 - clip.y / clip.w * 0.5) * h;
                    if sx >= min_x && sx <= max_x && sy >= min_y && sy <= max_y {
                        hits.push(u.id);
                    }
                }
            }
            if !additive {
                self.selected_units = hits;
            } else {
                for id in hits {
                    if !self.selected_units.contains(&id) {
                        self.selected_units.push(id);
                    }
                }
            }
            return;
        }

        // Single click: check projected badge hit first (in egui logical points!).
        let ppp = gpu.egui_ctx.pixels_per_point().max(0.5);
        let click_pos = egui::Pos2::new(px[0] / ppp, px[1] / ppp);
        let mut clicked_friendly = None;
        for b in self.last_badge_hits.iter().rev() {
            let own_ok = sim.sandbox_mode
                || if sim.is_multiplayer {
                    b.owner == sim.local_player_id
                } else {
                    b.nation == sim.player_nation
                };
            if own_ok && b.rect.contains(click_pos) {
                clicked_friendly = Some(b.unit_id);
                break;
            }
        }
        // Fallback: 3D ground proximity pick near cursor terrain hit
        if clicked_friendly.is_none()
            && let Some(hit) = self.ui_state.cursor_hit
        {
            let mut best_d2 = 16.0f32 * 16.0;
            for u in &sim.units {
                let own_ok = sim.sandbox_mode
                    || if sim.is_multiplayer {
                        u.owner == sim.local_player_id
                    } else {
                        u.nation == sim.player_nation
                    };
                if !u.alive || !own_ok || u.is_embarked() {
                    continue;
                }
                let ux = u.pos[0] - hit[0];
                let uz = u.pos[2] - hit[2];
                let d2 = ux * ux + uz * uz;
                if d2 < best_d2 {
                    best_d2 = d2;
                    clicked_friendly = Some(u.id);
                }
            }
        }

        if let Some(uid) = clicked_friendly {
            let now = Instant::now();
            let is_double = self
                .last_left_click
                .map_or(false, |(t, prev)| prev == uid && now.duration_since(t).as_secs_f32() < 0.35);
            self.last_left_click = Some((now, uid));

            if is_double && let Some(u) = sim.find_unit(uid) {
                let pid = u.platoon_id;
                let squad: Vec<UnitId> = sim
                    .units
                    .iter()
                    .filter(|o| o.alive && o.platoon_id == pid && !o.is_embarked())
                    .map(|o| o.id)
                    .collect();
                self.selected_units = squad;
            } else if additive {
                if let Some(pos) = self.selected_units.iter().position(|x| *x == uid) {
                    self.selected_units.remove(pos);
                } else {
                    self.selected_units.push(uid);
                }
            } else {
                self.selected_units = vec![uid];
            }
        } else if !additive {
            self.selected_units.clear();
        }
    }

    fn handle_battle_right_order(&mut self, queue_waypoint: bool) {
        // Confirm global HQ/Commander targeting modes BEFORE checking selected_units!
        if self.try_confirm_targeted_mode() {
            return;
        }
        if self.selected_units.is_empty() {
            self.command_mode = CommandMode::None;
            return;
        }
        let Some(hit) = self.ui_state.cursor_hit else {
            return;
        };
        let target_xz = [hit[0], hit[2]];
        let converge_on_point = self.keys_down.contains(&KeyCode::ControlLeft)
            || self.keys_down.contains(&KeyCode::ControlRight);
        let is_mp = self.is_multiplayer_sim();
        let active_form = self.active_formation;
        let sel_ids = self.selected_units.clone();

        if is_mp {
            let cmd = match self.command_mode.clone() {
                CommandMode::AttackMove => {
                    if !queue_waypoint {
                        self.command_mode = CommandMode::None;
                    }
                    Some(PlayerCommand::MoveFormation {
                        unit_ids: sel_ids,
                        target_xz,
                        mode: OrderMoveMode::AttackMove,
                        append: queue_waypoint,
                        converge_on_point,
                        formation: active_form,
                    })
                }
                CommandMode::Reverse => {
                    if !queue_waypoint {
                        self.command_mode = CommandMode::None;
                    }
                    Some(PlayerCommand::MoveFormation {
                        unit_ids: sel_ids,
                        target_xz,
                        mode: OrderMoveMode::Reverse,
                        append: queue_waypoint,
                        converge_on_point,
                        formation: active_form,
                    })
                }
                CommandMode::FirePosition { smoke } => {
                    self.command_mode = CommandMode::None;
                    Some(PlayerCommand::FirePosition {
                        unit_ids: sel_ids,
                        target_xz,
                        smoke,
                    })
                }
                _ => {
                    let ppp = self
                        .gpu
                        .as_ref()
                        .map_or(1.0, |g| g.egui_ctx.pixels_per_point().max(0.5));
                    let click_pos = egui::Pos2::new(self.cursor_px[0] / ppp, self.cursor_px[1] / ppp);
                    let sim = self.sim.as_ref().unwrap();
                    let mut enemy_target = None;
                    let mut friendly_transport = None;
                    for b in self.last_badge_hits.iter().rev() {
                        if b.rect.contains(click_pos) {
                            if sim.are_enemies(sim.local_player_id, b.owner) {
                                enemy_target = Some(b.unit_id);
                                break;
                            } else if sim.are_allies(sim.local_player_id, b.owner)
                                && sim.find_unit(b.unit_id).is_some_and(|u| u.archetype.can_transport_squads > 0)
                            {
                                friendly_transport = Some(b.unit_id);
                                break;
                            }
                        }
                    }
                    if enemy_target.is_none() && friendly_transport.is_none() {
                        let has_inf = sel_ids.iter().any(|id| {
                            sim.find_unit(*id).is_some_and(|u| u.alive && u.archetype.role.is_infantry())
                        });
                        if has_inf {
                            let mut best_d2 = 18.0 * 18.0;
                            for u in &sim.units {
                                if !u.alive
                                    || !sim.are_allies(sim.local_player_id, u.owner)
                                    || (u.archetype.can_transport_squads as usize) <= u.passengers.len()
                                {
                                    continue;
                                }
                                let d2 = (u.pos[0] - target_xz[0]).powi(2) + (u.pos[2] - target_xz[1]).powi(2);
                                if d2 < best_d2 {
                                    best_d2 = d2;
                                    friendly_transport = Some(u.id);
                                }
                            }
                        }
                    }
                    if enemy_target.is_none() {
                        let mut best_d2 = 16.0 * 16.0;
                        for u in &sim.units {
                            if !u.alive
                                || !sim.are_enemies(sim.local_player_id, u.owner)
                                || !sim.is_unit_visible_to(u, sim.local_player_id)
                            {
                                continue;
                            }
                            let d2 = (u.pos[0] - target_xz[0]).powi(2) + (u.pos[2] - target_xz[1]).powi(2);
                            if d2 < best_d2 {
                                best_d2 = d2;
                                enemy_target = Some(u.id);
                            }
                        }
                    }
                    if let Some(eid) = enemy_target {
                        Some(PlayerCommand::AttackTarget {
                            unit_ids: sel_ids,
                            target_id: eid,
                        })
                    } else if let Some(tid) = friendly_transport {
                        Some(PlayerCommand::Mount {
                            unit_ids: sel_ids,
                            transport_id: tid,
                        })
                    } else {
                        let has_infantry = sel_ids.iter().any(|id| {
                            sim.find_unit(*id).is_some_and(|u| u.alive && u.archetype.role.is_infantry())
                        });
                        let b_idx = if has_infantry {
                            self.map.buildings.iter().enumerate().find_map(|(i, b)| {
                                let h = b.aabb_half_extents_xz();
                                if (target_xz[0] - b.pos[0]).abs() <= h[0] + 5.0
                                    && (target_xz[1] - b.pos[2]).abs() <= h[1] + 5.0
                                {
                                    Some(i)
                                } else {
                                    None
                                }
                            })
                        } else {
                            None
                        };
                        if let Some(bi) = b_idx {
                            Some(PlayerCommand::Garrison {
                                unit_ids: sel_ids,
                                building_idx: bi,
                            })
                        } else {
                            Some(PlayerCommand::MoveFormation {
                                unit_ids: sel_ids,
                                target_xz,
                                mode: OrderMoveMode::Move,
                                append: queue_waypoint,
                                converge_on_point,
                                formation: active_form,
                            })
                        }
                    }
                }
            };
            if let Some(c) = cmd {
                self.dispatch_mp_command(c);
            }
            self.sim_dirty = true;
            return;
        }

        let Some(sim) = self.sim.as_mut() else {
            return;
        };

        match self.command_mode.clone() {
            CommandMode::AttackMove => {
                sim.issue_move_formation_ex(
                    &self.map,
                    &self.selected_units,
                    target_xz,
                    OrderMoveMode::AttackMove,
                    queue_waypoint,
                    converge_on_point,
                    self.active_formation,
                );
                sim.mark_player_override(&self.selected_units);
                if !queue_waypoint {
                    self.command_mode = CommandMode::None;
                }
                self.sim_dirty = true;
                return;
            }
            CommandMode::Reverse => {
                sim.issue_move_formation_ex(
                    &self.map,
                    &self.selected_units,
                    target_xz,
                    OrderMoveMode::Reverse,
                    queue_waypoint,
                    converge_on_point,
                    self.active_formation,
                );
                sim.mark_player_override(&self.selected_units);
                if !queue_waypoint {
                    self.command_mode = CommandMode::None;
                }
                self.sim_dirty = true;
                return;
            }
            CommandMode::FirePosition { smoke } => {
                sim.issue_fire_position(&self.selected_units, target_xz, smoke);
                sim.mark_player_override(&self.selected_units);
                self.command_mode = CommandMode::None;
                self.sim_dirty = true;
                return;
            }
            _ => {}
        }

        // Smart context order: check badge click on spotted enemy or friendly IFV first (egui logical points!)
        let ppp = self
            .gpu
            .as_ref()
            .map_or(1.0, |g| g.egui_ctx.pixels_per_point().max(0.5));
        let click_pos = egui::Pos2::new(self.cursor_px[0] / ppp, self.cursor_px[1] / ppp);
        let mut enemy_target = None;
        let mut friendly_transport = None;
        for b in self.last_badge_hits.iter().rev() {
            if b.rect.contains(click_pos) {
                if b.nation != sim.player_nation {
                    enemy_target = Some(b.unit_id);
                    break;
                } else if let Some(u) = sim.find_unit(b.unit_id)
                    && u.archetype.can_transport_squads > 0
                {
                    friendly_transport = Some(b.unit_id);
                    break;
                }
            }
        }
        // Fallback: 3D ground proximity pick for friendly IFV when infantry is selected!
        if enemy_target.is_none() && friendly_transport.is_none() {
            let has_inf = self.selected_units.iter().any(|id| {
                sim.find_unit(*id)
                    .map_or(false, |u| u.alive && u.archetype.role.is_infantry())
            });
            if has_inf {
                let mut best_d2 = 18.0 * 18.0;
                for u in &sim.units {
                    if !u.alive
                        || u.nation != sim.player_nation
                        || (u.archetype.can_transport_squads as usize) <= u.passengers.len()
                    {
                        continue;
                    }
                    let d2 = (u.pos[0] - target_xz[0]).powi(2) + (u.pos[2] - target_xz[1]).powi(2);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        friendly_transport = Some(u.id);
                    }
                }
            }
        }
        if enemy_target.is_none() {
            let mut best_d2 = 16.0 * 16.0;
            for u in &sim.units {
                if !u.alive || u.nation == sim.player_nation || !u.is_visible_to(sim.player_nation, sim.player_nation) {
                    continue;
                }
                let d2 = (u.pos[0] - target_xz[0]).powi(2) + (u.pos[2] - target_xz[1]).powi(2);
                if d2 < best_d2 {
                    best_d2 = d2;
                    enemy_target = Some(u.id);
                }
            }
        }

        if let Some(eid) = enemy_target {
            sim.issue_attack_target(&self.selected_units, eid);
            sim.mark_player_override(&self.selected_units);
            return;
        }
        if let Some(tid) = friendly_transport {
            sim.issue_mount(&self.map, &self.selected_units, tid);
            sim.mark_player_override(&self.selected_units);
            return;
        }

        // Check if player clicked a building with infantry selected -> Garrison!
        let has_infantry = self.selected_units.iter().any(|id| {
            sim.find_unit(*id)
                .map_or(false, |u| u.alive && u.archetype.role.is_infantry())
        });
        if has_infantry {
            let b_idx = self.map.buildings.iter().enumerate().find_map(|(i, b)| {
                let h = b.aabb_half_extents_xz();
                if (target_xz[0] - b.pos[0]).abs() <= h[0] + 5.0
                    && (target_xz[1] - b.pos[2]).abs() <= h[1] + 5.0
                {
                    Some(i)
                } else {
                    None
                }
            });
            if let Some(bi) = b_idx {
                sim.issue_garrison(&self.map, &self.selected_units, bi);
                sim.mark_player_override(&self.selected_units);
                return;
            }
        }

        // Default: Move formation (Shift+Right-Click appends waypoint; Ctrl+Right-Click converges on exact point!).
        sim.issue_move_formation_ex(
            &self.map,
            &self.selected_units,
            target_xz,
            OrderMoveMode::Move,
            queue_waypoint,
            converge_on_point,
            self.active_formation,
        );
        sim.mark_player_override(&self.selected_units);
        self.sim_dirty = true;
    }

    fn update_and_render(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0005, 0.1);
        self.last_frame = now;

        self.poll_network(dt);

        self.fps_accum += dt;
        self.fps_frames += 1;
        if self.fps_accum >= 0.4 {
            self.ui_state.fps = self.fps_frames as f32 / self.fps_accum;
            self.ui_state.frame_ms = (self.fps_accum / self.fps_frames as f32) * 1000.0;
            self.fps_accum = 0.0;
            self.fps_frames = 0;
        }
        if let Some((_, ttl)) = &mut self.ui_state.status_toast {
            *ttl -= dt;
            if *ttl <= 0.0 {
                self.ui_state.status_toast = None;
            }
        }

        // Slowly orbit live background camera in MainMenu / MP lobby screens (pause when modal open to save GPU/fan).
        if matches!(
            self.mode,
            AppMode::MainMenu | AppMode::MultiplayerBrowser | AppMode::MultiplayerLobby
        ) && !self.team_builder_open
            && !self.mp_ui.lobby_team_builder_open
        {
            self.camera.orbit(dt * 0.065, 0.0);
        }

        let want_kbd = self
            .gpu
            .as_ref()
            .map_or(false, |g| g.egui_ctx.egui_wants_keyboard_input());

        if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox)
            && !want_kbd
            && self.direct_control.is_none()
        {
            let speed = if self.keys_down.contains(&KeyCode::ShiftLeft)
                || self.keys_down.contains(&KeyCode::ShiftRight)
            {
                2.4
            } else {
                1.0
            };
            let mut fwd = 0.0f32;
            let mut right = 0.0f32;
            let mut yaw_d = 0.0f32;
            if self.keys_down.contains(&KeyCode::KeyW) || self.keys_down.contains(&KeyCode::ArrowUp) {
                fwd += 1.0;
            }
            if self.keys_down.contains(&KeyCode::KeyS) || self.keys_down.contains(&KeyCode::ArrowDown) {
                fwd -= 1.0;
            }
            if self.keys_down.contains(&KeyCode::KeyD) || self.keys_down.contains(&KeyCode::ArrowRight) {
                right += 1.0;
            }
            if self.keys_down.contains(&KeyCode::KeyA) || self.keys_down.contains(&KeyCode::ArrowLeft) {
                right -= 1.0;
            }
            if self.keys_down.contains(&KeyCode::KeyQ) {
                yaw_d += 1.0;
            }
            if self.keys_down.contains(&KeyCode::KeyE) {
                yaw_d -= 1.0;
            }
            if fwd != 0.0 || right != 0.0 {
                self.camera.pan(fwd * dt * speed, right * dt * speed, &self.map);
            }
            if yaw_d != 0.0 {
                self.camera.orbit(yaw_d * dt * 1.45, 0.0);
            }
        }

        // First-Person direct control update (WASD drives unit, mouse aims turret/gun).
        let is_client_dc = self.is_mp_client();
        if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox)
            && let Some(dc) = self.direct_control.as_ref()
            && let Some(sim) = self.sim.as_mut()
        {
            let uid = dc.unit_id;
            let aim_yaw = dc.aim_yaw;
            let aim_pitch = dc.aim_pitch;
            let zoomed = dc.zoomed;
            let throttle = (if self.keys_down.contains(&KeyCode::KeyW) || self.keys_down.contains(&KeyCode::ArrowUp) {
                1.0
            } else {
                0.0
            }) - (if self.keys_down.contains(&KeyCode::KeyS) || self.keys_down.contains(&KeyCode::ArrowDown) {
                1.0
            } else {
                0.0
            });
            let steer = (if self.keys_down.contains(&KeyCode::KeyD) || self.keys_down.contains(&KeyCode::ArrowRight) {
                1.0
            } else {
                0.0
            }) - (if self.keys_down.contains(&KeyCode::KeyA) || self.keys_down.contains(&KeyCode::ArrowLeft) {
                1.0
            } else {
                0.0
            });
            let climb = (if self.keys_down.contains(&KeyCode::KeyR) || self.keys_down.contains(&KeyCode::Space) {
                1.0
            } else {
                0.0
            }) - (if self.keys_down.contains(&KeyCode::KeyF) || self.keys_down.contains(&KeyCode::ControlLeft) {
                1.0
            } else {
                0.0
            });
            if is_client_dc {
                let (fp, fs) = self.net_dc_fire_pending;
                self.net_dc_accum += dt;
                if self.net_dc_accum >= 0.05 || fp || fs {
                    let step_dt = self.net_dc_accum.clamp(0.01, 0.1);
                    self.net_dc_accum = 0.0;
                    self.net_dc_fire_pending = (false, false);
                    if let NetSession::Client { client, .. } = &self.net_session {
                        let _ = client.send(ClientToHost::PlayerCmd(
                            PlayerCommand::DirectControlStep {
                                unit_id: uid,
                                move_fwd: throttle,
                                turn_right: steer,
                                climb,
                                aim_yaw,
                                aim_pitch,
                                fire_primary: fp,
                                fire_secondary: fs,
                                dt: step_dt,
                            },
                        ));
                    }
                }
            } else {
                sim.direct_control_move(&self.map, &self.building_grid, uid, throttle, steer, climb, aim_yaw, dt);
            }
            self.sim_dirty = true;
            if let Some(u) = sim.find_unit(uid)
                && u.alive
                && !u.is_embarked()
            {
                let cp = aim_pitch.cos();
                let fwd = glam::Vec3::new(aim_yaw.sin() * cp, aim_pitch.sin(), aim_yaw.cos() * cp);
                let fwd_flat = glam::Vec3::new(aim_yaw.sin(), 0.0, aim_yaw.cos());
                let eye = if u.archetype.role.is_helicopter() {
                    glam::Vec3::new(u.pos[0], u.pos[1] - 0.6, u.pos[2]) + fwd_flat * 1.8
                } else if u.archetype.role.is_infantry() {
                    glam::Vec3::new(u.pos[0], u.pos[1] + 1.75, u.pos[2]) + fwd_flat * 0.25
                } else {
                    glam::Vec3::new(u.pos[0], u.pos[1] + 2.65, u.pos[2]) + fwd_flat * 0.85
                };
                self.camera.direct_pose = Some((eye, eye + fwd * 120.0));
                self.camera.fov_y_rad = if zoomed { 18.0f32 } else { 52.0f32 }.to_radians();
            } else {
                self.exit_direct_control();
            }
        } else if self.direct_control.is_some() {
            self.exit_direct_control();
        }

        self.camera.update(dt, &self.map);

        // Fixed-timestep tactical simulation stepping in InBattle, MapSandbox, and live MP host Paused menu.
        let mut stepped_sim = false;
        let is_client = self.is_mp_client();
        let is_host = self.is_mp_host();
        let mp_live_mode = matches!(self.mode, AppMode::InBattle | AppMode::Paused);
        if (matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox)
            || ((is_host || is_client) && mp_live_mode))
            && let Some(sim) = self.sim.as_mut()
        {
            if is_client {
                self.net_last_snapshot_age += dt;
                if self.net_last_snapshot_age < 0.35 {
                    sim.extrapolate_client_visuals(dt, &self.map);
                    if !sim.units.is_empty() || !sim.projectiles.is_empty() {
                        stepped_sim = true;
                    }
                }
            } else if self.sim_speed > 0.01 {
                self.sim_accum += dt * self.sim_speed;
                let mut substeps = 0u32;
                while self.sim_accum >= FIXED_SIM_DT && substeps < 6 {
                    sim.step(FIXED_SIM_DT, &self.map, &self.building_grid);
                    self.sim_accum -= FIXED_SIM_DT;
                    substeps += 1;
                    stepped_sim = true;
                }
                if stepped_sim
                    && let Some(logger) = self.battle_logger.as_mut()
                {
                    logger.tick_if_due(sim, &self.map);
                }
                if !sim.sandbox_mode && sim.outcome != BattleOutcome::Ongoing {
                    self.mode = AppMode::AfterAction;
                    if let Some(logger) = self.battle_logger.as_mut() {
                        logger.finalize(sim, &self.map);
                    }
                    if is_host
                        && let NetSession::Host(host) = &self.net_session
                    {
                        host.broadcast_snapshot(&sim.capture_net_snapshot(self.sim_speed));
                    }
                }
                // Drop dead units from selection automatically.
                self.selected_units
                    .retain(|id| sim.find_unit(*id).map_or(false, |u| u.alive));
            }
            if is_host && mp_live_mode {
                self.net_snapshot_accum += dt;
                if self.net_snapshot_accum >= (1.0 / 15.0) {
                    self.net_snapshot_accum = 0.0;
                    if let NetSession::Host(host) = &self.net_session {
                        host.broadcast_snapshot(&sim.capture_net_snapshot(self.sim_speed));
                    }
                }
            }
        }
        if stepped_sim {
            self.sim_dirty = true;
        }

        let is_mp_host_now = self.is_mp_host();
        let mp_badge: Option<(String, egui::Color32)> = match &self.net_session {
            NetSession::Host(_) => Some((
                "LAN HOST".to_string(),
                egui::Color32::from_rgb(245, 214, 122),
            )),
            NetSession::Client { client, .. } => {
                if self.mode == AppMode::InBattle && self.net_last_snapshot_age > 2.5 {
                    Some((
                        format!("LAN VERZÖGERT ({:.0}s)", self.net_last_snapshot_age),
                        egui::Color32::from_rgb(248, 113, 113),
                    ))
                } else {
                    Some((
                        format!("LAN {} ms", client.ping_ms()),
                        egui::Color32::from_rgb(125, 211, 252),
                    ))
                }
            }
            NetSession::None => None,
        };
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        if gpu.surface_cfg.width == 0 || gpu.surface_cfg.height == 0 {
            return;
        }
        gpu.renderer.time_sec += dt;

        // Cursor terrain raycast (cached when cursor & camera are stationary!).
        let eye_now = self.camera.eye_position_safe(&self.map);
        let rc_key = (
            [self.cursor_px[0].to_bits(), self.cursor_px[1].to_bits()],
            [eye_now.x.to_bits(), eye_now.y.to_bits(), eye_now.z.to_bits()],
            [self.camera.target.x.to_bits(), self.camera.target.y.to_bits(), self.camera.target.z.to_bits()],
        );
        let cursor_moved = rc_key != self.last_raycast_key;
        if cursor_moved {
            self.last_raycast_key = rc_key;
            let (ray_o, ray_d) = self.camera.screen_ray(
                self.cursor_px[0],
                self.cursor_px[1],
                gpu.surface_cfg.width as f32,
                gpu.surface_cfg.height as f32,
                &self.map,
            );
            self.ui_state.cursor_hit = self.map.raycast_terrain(ray_o, ray_d, 8000.0);
        }

        // Live 3D LOS update (in MapSandbox or when toggled via [C] in battle).
        let mut force_los_recompute = false;
        if self.ui_state.los_enabled {
            if !self.ui_state.los_pinned
                && let Some(hit) = self.ui_state.cursor_hit
            {
                self.los_origin_xz = [hit[0], hit[2]];
            }
            self.los_eye_h = self.ui_state.los_eye_height;
            let dx = self.los_origin_xz[0] - self.last_los_origin[0];
            let dz = self.los_origin_xz[1] - self.last_los_origin[1];
            if dx * dx + dz * dz > 16.0 * 16.0 {
                force_los_recompute = true;
            }
            if let Some(hit) = self.ui_state.cursor_hit {
                let oy = self
                    .map
                    .sample_walkable_height(self.los_origin_xz[0], self.los_origin_xz[1])
                    + self.los_eye_h;
                self.ui_state.cursor_los = Some(check_los(
                    &self.map,
                    &self.building_grid,
                    [self.los_origin_xz[0], oy, self.los_origin_xz[1]],
                    [hit[0], hit[1] + 2.0, hit[2]],
                ));
            }
        } else {
            self.ui_state.cursor_los = None;
        }

        // Keep targeting reticle responsive without churning GPU buffers on idle/paused frames.
        let brush_active = self.mode == AppMode::MapSandbox
            && self.ui_state.sandbox.tool != SandboxToolMode::Command;
        if self.sim.is_some() && cursor_moved && (self.command_mode != CommandMode::None || brush_active) {
            self.sim_dirty = true;
        }
        // Upload live battle units & VFX to GPU only when simulation/selection/reticle changed.
        if self.sim_dirty && let Some(sim) = &self.sim {
            let hidden_unit = self.direct_control.as_ref().map(|d| d.unit_id);
            let target_ring = self.ui_state.cursor_hit.and_then(|hit| {
                let xz = [hit[0], hit[2]];
                if self.mode == AppMode::MapSandbox {
                    match self.ui_state.sandbox.tool {
                        SandboxToolMode::SpawnUnit => return Some((xz, 18.0, [0.96, 0.84, 0.34, 0.85])),
                        SandboxToolMode::DeleteUnit => return Some((xz, 22.0, [0.98, 0.34, 0.32, 0.88])),
                        SandboxToolMode::SpawnDrone => return Some((xz, 85.0, [0.22, 0.88, 0.96, 0.78])),
                        SandboxToolMode::Command => {}
                    }
                }
                match self.command_mode {
                    CommandMode::AirStrike { .. } => Some((xz, 48.0, [1.0, 0.42, 0.30, 0.85])),
                    CommandMode::ReconDrone => Some((xz, 85.0, [0.22, 0.88, 0.96, 0.72])),
                    CommandMode::LayMinefield => Some((xz, 26.0, [0.96, 0.74, 0.14, 0.82])),
                    CommandMode::DeployBridge => Some((xz, 24.0, [0.78, 0.86, 0.34, 0.86])),
                    CommandMode::CommanderTarget(_) => Some((xz, 36.0, [0.25, 0.85, 0.78, 0.80])),
                    CommandMode::FirePosition { smoke: false } => Some((xz, 36.0, [0.98, 0.56, 0.24, 0.76])),
                    CommandMode::FirePosition { smoke: true } => Some((xz, 44.0, [0.68, 0.82, 0.92, 0.76])),
                    _ => None,
                }
            });
            let viewer_player = if sim.fog_of_war_enabled {
                Some(sim.local_player_id)
            } else {
                None
            };
            gpu.renderer.sync_sim(
                &gpu.device,
                &gpu.queue,
                sim,
                &self.map,
                &self.selected_units,
                viewer_player,
                hidden_unit,
                Some(eye_now),
                target_ring,
            );
            self.sim_dirty = false;
        }

        let aspect = gpu.surface_cfg.width as f32 / gpu.surface_cfg.height.max(1) as f32;
        let view_proj = self.camera.view_proj_matrix(aspect, &self.map);
        let ppp = gpu.egui_ctx.pixels_per_point().max(0.5);
        let marquee = if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox)
            && self.left_down
            && self.direct_control.is_none()
            && (self.mode == AppMode::InBattle || self.ui_state.sandbox.tool == SandboxToolMode::Command)
        {
            let dx = self.cursor_px[0] - self.left_press_px[0];
            let dy = self.cursor_px[1] - self.left_press_px[1];
            if dx * dx + dy * dy > 64.0 {
                Some((
                    egui::Pos2::new(self.left_press_px[0] / ppp, self.left_press_px[1] / ppp),
                    egui::Pos2::new(self.cursor_px[0] / ppp, self.cursor_px[1] / ppp),
                ))
            } else {
                None
            }
        } else {
            None
        };
        let minimap_id = gpu.minimap_tex.as_ref().map(|t| t.id());
        let cam_target_xz = [self.camera.target.x, self.camera.target.z];

        // Build egui UI based on AppMode.
        let raw_input = gpu.egui_state.take_egui_input(&gpu.window);
        let mut menu_actions: Vec<UiAction> = Vec::new();
        let mut mp_actions: Vec<MpAction> = Vec::new();
        let mut sandbox_actions = ui::UiActions::default();
        let mut new_badge_hits: Vec<ScreenBadgeHit> = Vec::new();

        let full_output = gpu.egui_ctx.run_ui(raw_input, |ctx| {
            let viewport = ctx.content_rect();
            match self.mode {
                AppMode::MainMenu => {
                    let prev_nat = self.setup.player_nation;
                    let prev_scale = self.setup.scale;
                    let prev_mode = self.setup.mission_mode;
                    menu_actions = build_main_menu(
                        ctx,
                        &mut self.setup,
                        &self.nations,
                        &self.custom_presets,
                        self.team_builder_open,
                        self.sp_battle_config_open,
                    );
                    if self.setup.player_nation != prev_nat
                        || ((self.setup.scale != prev_scale || self.setup.mission_mode != prev_mode)
                            && !self.setup.roster_customized)
                    {
                        let cfg = self.nations.get(self.setup.player_nation);
                        if let Some(p) = warsim_core::builtin_presets_for(
                            cfg,
                            self.setup.scale,
                            self.setup.mission_mode,
                        )
                        .into_iter()
                        .next()
                        {
                            self.setup.roster = p.roster;
                            self.setup.roster_name = p.name;
                            self.setup.roster_customized = false;
                        }
                    }
                    self.ui_state.preset = self.setup.preset;
                }
                AppMode::MultiplayerBrowser => {
                    mp_actions = build_mp_browser(ctx, &mut self.mp_ui, &self.discovered_lobbies);
                }
                AppMode::MultiplayerLobby => match &self.net_session {
                    NetSession::Host(host) => {
                        let st = host.lobby_state();
                        mp_actions = build_mp_lobby(
                            ctx,
                            &mut self.mp_ui,
                            &st,
                            PlayerId(0),
                            true,
                            Some(host.local_port()),
                            None,
                            &self.nations,
                            &self.custom_presets,
                        );
                    }
                    NetSession::Client {
                        client,
                        local_slot,
                        lobby: Some(st),
                    } => {
                        mp_actions = build_mp_lobby(
                            ctx,
                            &mut self.mp_ui,
                            st,
                            *local_slot,
                            false,
                            None,
                            Some(client.ping_ms()),
                            &self.nations,
                            &self.custom_presets,
                        );
                    }
                    _ => {}
                },
                AppMode::MapSandbox => {
                    if let Some(dc) = &self.direct_control
                        && let Some(sim) = &self.sim
                        && let Some(u) = sim.find_unit(dc.unit_id)
                    {
                        let cfg = self.nations.get(u.nation);
                        menu_actions = build_direct_control_hud(ctx, u, cfg, dc.zoomed, self.ui_state.fps);
                    } else {
                        let sim_view_opt = self.sim.as_ref().map(|s| s.hud_view());
                        if let Some(sv) = &sim_view_opt {
                            let (ov_acts, hits) = draw_sandbox_overlays(
                                ctx,
                                sv,
                                &self.nations,
                                &self.selected_units,
                                self.command_mode.clone(),
                                view_proj,
                                viewport,
                                marquee,
                                minimap_id,
                                self.map.size_m,
                                cam_target_xz,
                                self.ui_state.los_enabled,
                                self.active_formation,
                            );
                            menu_actions.extend(ov_acts);
                            new_badge_hits = hits;
                        }
                        let (ai_d, ai_r, proj_n) = self
                            .sim
                            .as_ref()
                            .map_or((false, false, 0), |s| {
                                (s.ai_enabled_deu, s.ai_enabled_rus, s.projectiles.len())
                            });
                        let rus_tech_opt = self.sim.as_ref().map(|s| &s.tech_rus);
                        sandbox_actions = build_hud(
                            ctx,
                            &mut self.ui_state,
                            &self.map,
                            gpu.renderer.tree_count,
                            gpu.renderer.building_count,
                            gpu.renderer.bridge_count,
                            &self.nations,
                            sim_view_opt.as_ref(),
                            rus_tech_opt,
                            ai_d,
                            ai_r,
                            self.sim_speed,
                            proj_n,
                        );
                    }
                }
                AppMode::InBattle => {
                    if let Some(dc) = &self.direct_control
                        && let Some(sim) = &self.sim
                        && let Some(u) = sim.find_unit(dc.unit_id)
                    {
                        let cfg = self.nations.get(u.nation);
                        menu_actions = build_direct_control_hud(ctx, u, cfg, dc.zoomed, self.ui_state.fps);
                    } else if let Some(sim) = &self.sim {
                        let hud_view = sim.hud_view();
                        let (acts, hits) = build_battle_hud(
                            ctx,
                            &hud_view,
                            &self.nations,
                            &self.selected_units,
                            self.command_mode.clone(),
                            self.sim_speed,
                            self.ui_state.fps,
                            view_proj,
                            viewport,
                            marquee,
                            minimap_id,
                            self.map.size_m,
                            cam_target_xz,
                            self.ui_state.contours,
                            self.ui_state.passability,
                            self.ui_state.los_enabled,
                            self.hq_open,
                            self.map.biome,
                            self.active_formation,
                        );
                        menu_actions = acts;
                        new_badge_hits = hits;
                        if let Some((lbl, col)) = &mp_badge {
                            draw_mp_status_badge(ctx, lbl, *col);
                        }
                    }
                }
                AppMode::Paused => {
                    let mut hud_acts = Vec::new();
                    if let Some(sim) = &self.sim {
                        let hud_view = sim.hud_view();
                        let (acts, _) = build_battle_hud(
                            ctx,
                            &hud_view,
                            &self.nations,
                            &self.selected_units,
                            self.command_mode.clone(),
                            0.0,
                            self.ui_state.fps,
                            view_proj,
                            viewport,
                            None,
                            minimap_id,
                            self.map.size_m,
                            cam_target_xz,
                            self.ui_state.contours,
                            self.ui_state.passability,
                            self.ui_state.los_enabled,
                            self.hq_open,
                            self.map.biome,
                            self.active_formation,
                        );
                        hud_acts = acts;
                    }
                    menu_actions = if self.hq_open {
                        hud_acts
                    } else {
                        let is_lan = !matches!(self.net_session, NetSession::None);
                        let mut p = build_pause_menu_ex(
                            ctx,
                            self.fps_cap,
                            self.shadow_quality,
                            is_lan,
                            is_mp_host_now,
                            self.battle_log_saved,
                        );
                        p.extend(hud_acts);
                        p
                    };
                }
                AppMode::AfterAction => {
                    if let Some(sim) = &self.sim {
                        let hud_view = sim.hud_view();
                        let is_lan = !matches!(self.net_session, NetSession::None);
                        menu_actions = build_after_action_ex(
                            ctx,
                            &hud_view,
                            &self.nations,
                            is_lan,
                            self.battle_log_saved,
                        );
                    }
                }
            }
        });
        gpu.egui_state
            .handle_platform_output(&gpu.window, full_output.platform_output);
        self.last_badge_hits = new_badge_hits;

        // Handle Sandbox actions.
        if sandbox_actions.return_to_menu {
            menu_actions.push(UiAction::ReturnToMainMenu);
        }
        if sandbox_actions.los_params_changed {
            force_los_recompute = true;
        }
        if let Some(bm) = sandbox_actions.jump_bookmark {
            self.camera = make_camera_for_bookmark(&self.map, bm);
        }
        if sandbox_actions.regenerate_map {
            self.map = generate_central_europe(&self.ui_state.map_cfg);
            self.building_grid = BuildingGrid::build(&self.map);
            gpu.renderer.upload_map(&gpu.device, &gpu.queue, &self.map);
            Self::upload_minimap(gpu, &self.map);
            self.camera = make_camera_for_bookmark(&self.map, CameraBookmark::Overview);
            self.last_los_origin = [-9999.0, -9999.0];
            force_los_recompute = self.ui_state.los_enabled;
            if self.mode == AppMode::MapSandbox {
                self.selected_units.clear();
                self.sim = Some(SimWorld::new_sandbox_full(
                    &self.map,
                    self.setup.player_nation,
                    self.setup.enemy_nation,
                    self.nations.clone(),
                    self.ui_state.map_cfg.seed,
                ));
                self.sim_dirty = true;
            }
        }
        if let Some(filter) = sandbox_actions.clear_units
            && let Some(sim) = self.sim.as_mut()
        {
            sim.sandbox_clear_units(filter);
            if filter.is_none() {
                sim.sandbox_clear_temp_bridges(&self.map);
            }
            self.selected_units.clear();
            self.sim_dirty = true;
        }
        if sandbox_actions.heal_rearm_all
            && let Some(sim) = self.sim.as_mut()
        {
            sim.sandbox_heal_rearm_all();
            self.sim_dirty = true;
        }
        if let Some((nat, enabled)) = sandbox_actions.set_ai
            && let Some(sim) = self.sim.as_mut()
        {
            sim.sandbox_set_ai(nat, enabled);
            self.sim_dirty = true;
        }
        if let Some(diff) = sandbox_actions.set_ai_difficulty
            && let Some(sim) = self.sim.as_mut()
        {
            sim.set_ai_difficulty(diff);
        }
        if let Some(fow) = sandbox_actions.set_fog_of_war
            && let Some(sim) = self.sim.as_mut()
        {
            sim.fog_of_war_enabled = fow;
            self.sim_dirty = true;
        }
        if let Some(spd) = sandbox_actions.set_sim_speed {
            if spd > 0.01 {
                self.prev_nonzero_speed = spd;
            }
            self.sim_speed = spd.clamp(0.0, 4.0);
        }
        if let Some(wk) = sandbox_actions.set_weather
            && let Some(sim) = self.sim.as_mut()
        {
            sim.sandbox_set_weather(wk);
            self.sim_dirty = true;
        }
        if let Some((nat, upg)) = sandbox_actions.toggle_doctrine
            && let Some(sim) = self.sim.as_mut()
        {
            sim.sandbox_toggle_doctrine(nat, upg);
            self.sim_dirty = true;
        }
        if let Some(cap) = sandbox_actions.set_fps_cap {
            self.fps_cap = cap.clamp(24, 60);
        }
        if let Some(sq) = sandbox_actions.set_shadow_quality {
            self.shadow_quality = sq;
            gpu.renderer.set_shadow_quality(sq);
        }

        // Apply menu/HUD actions after dropping `gpu` borrow cleanly.
        let need_screenshot = sandbox_actions.save_screenshot;
        for act in menu_actions {
            self.apply_ui_action(act, Some(event_loop));
            self.sim_dirty = true;
        }
        for act in mp_actions {
            self.apply_mp_action(act);
            self.sim_dirty = true;
        }

        // Recompute LOS mask if needed.
        if self.ui_state.los_enabled && force_los_recompute
            && let Some(gpu) = self.gpu.as_mut()
        {
            let field = compute_los_field(
                &self.map,
                self.los_origin_xz,
                self.ui_state.los_eye_height,
                self.ui_state.los_radius_m,
                384,
            );
            gpu.renderer.upload_los_field(&gpu.device, &gpu.queue, &field);
            self.last_los_origin = self.los_origin_xz;
        }

        if need_screenshot {
            self.save_live_screenshot();
        }

        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };

        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => f,
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                gpu.surface.configure(&gpu.device, &gpu.surface_cfg);
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => return,
        };

        let target_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("main_encoder"),
            });

        let (wf, wc, ws, wp) = self
            .sim
            .as_ref()
            .map_or((1.0, 0.0, 1.0, 0.0), |s| s.weather_visuals());
        let overlays = OverlaySettings {
            contours: self.ui_state.contours,
            passability: self.ui_state.passability,
            los_active: self.ui_state.los_enabled,
            los_origin_xz: self.los_origin_xz,
            los_radius_m: self.ui_state.los_radius_m,
            weather_fog_mult: wf,
            weather_cloud_boost: wc,
            weather_sun_dim: ws,
            precip_intensity: wp,
            precip_is_snow: self.map.biome == Biome::AlpineWinter,
        };

        gpu.renderer.render(
            &gpu.queue,
            &mut encoder,
            &target_view,
            &self.camera,
            &self.map,
            self.ui_state.preset,
            overlays,
        );

        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [gpu.surface_cfg.width, gpu.surface_cfg.height],
            pixels_per_point: full_output.pixels_per_point,
        };
        let tris = gpu
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        for (id, image_deltas) in &full_output.textures_delta.set {
            for delta in image_deltas {
                gpu.egui_renderer
                    .update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
        let egui_cmds =
            gpu.egui_renderer
                .update_buffers(&gpu.device, &gpu.queue, &mut encoder, &tris, &screen_desc);

        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut static_pass = pass.forget_lifetime();
            gpu.egui_renderer
                .render(&mut static_pass, &tris, &screen_desc);
        }

        for id in &full_output.textures_delta.free {
            gpu.egui_renderer.free_texture(id);
        }

        let mut cmd_bufs = egui_cmds;
        cmd_bufs.push(encoder.finish());
        gpu.queue.submit(cmd_bufs);
        gpu.queue.present(frame);
        let _ = &gpu.adapter_name;
        let _ = &self.cli;
    }

    fn enter_direct_control(&mut self, uid: UnitId) {
        if self.mode != AppMode::InBattle {
            return;
        }
        let Some(sim) = &self.sim else {
            return;
        };
        let Some(u) = sim.find_unit(uid) else {
            return;
        };
        let own_ok = if sim.is_multiplayer {
            u.owner == sim.local_player_id
        } else {
            u.nation == sim.player_nation
        };
        if !u.alive || !own_ok || u.is_embarked() {
            return;
        }
        self.command_mode = CommandMode::None;
        self.direct_control = Some(DirectControlState {
            unit_id: uid,
            aim_yaw: u.turret_yaw,
            aim_pitch: -0.02,
            zoomed: false,
            saved_cam: self.camera.clone(),
        });
        if let Some(gpu) = &self.gpu {
            let _ = gpu
                .window
                .set_cursor_grab(CursorGrabMode::Confined)
                .or_else(|_| gpu.window.set_cursor_grab(CursorGrabMode::Locked));
            gpu.window.set_cursor_visible(false);
        }
    }

    fn exit_direct_control(&mut self) {
        if let Some(dc) = self.direct_control.take() {
            self.camera = dc.saved_cam;
            self.camera.direct_pose = None;
            self.camera.fov_y_rad = 50.0f32.to_radians();
        }
        if let Some(gpu) = &self.gpu {
            let _ = gpu.window.set_cursor_grab(CursorGrabMode::None);
            gpu.window.set_cursor_visible(true);
        }
    }

    fn save_live_screenshot(&mut self) {
        if self.gpu.is_none() {
            return;
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let path = PathBuf::from(format!("screenshots/warsim_{ts}.png"));
        let (wf, wc, ws, wp) = self
            .sim
            .as_ref()
            .map_or((1.0, 0.0, 1.0, 0.0), |s| s.weather_visuals());
        let overlays = OverlaySettings {
            contours: self.ui_state.contours,
            passability: self.ui_state.passability,
            los_active: self.ui_state.los_enabled,
            los_origin_xz: self.los_origin_xz,
            los_radius_m: self.ui_state.los_radius_m,
            weather_fog_mult: wf,
            weather_cloud_boost: wc,
            weather_sun_dim: ws,
            precip_intensity: wp,
            precip_is_snow: self.map.biome == Biome::AlpineWinter,
        };
        let res = {
            let gpu = self.gpu.as_mut().unwrap();
            render_to_png(
                &gpu.device,
                &gpu.queue,
                &mut gpu.renderer,
                &self.camera,
                &self.map,
                self.ui_state.preset,
                overlays,
                gpu.surface_cfg.width,
                gpu.surface_cfg.height,
                &path,
            )
        };
        match res {
            Ok(()) => {
                self.ui_state.status_toast = Some((format!("Saved {}", path.display()), 3.0));
            }
            Err(e) => {
                log::error!("Screenshot failed: {e}");
                self.ui_state.status_toast = Some((format!("Screenshot error: {e}"), 4.0));
            }
        }
    }

    fn tick_minimized_lan(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0005, 0.1);
        self.last_frame = now;
        self.poll_network(dt);
        if self.is_mp_host()
            && matches!(self.mode, AppMode::InBattle | AppMode::Paused)
            && let Some(sim) = self.sim.as_mut()
        {
            if self.sim_speed > 0.01 {
                self.sim_accum += dt * self.sim_speed;
                let mut substeps = 0u32;
                while self.sim_accum >= FIXED_SIM_DT && substeps < 6 {
                    sim.step(FIXED_SIM_DT, &self.map, &self.building_grid);
                    self.sim_accum -= FIXED_SIM_DT;
                    substeps += 1;
                }
                if !sim.sandbox_mode && sim.outcome != BattleOutcome::Ongoing {
                    self.mode = AppMode::AfterAction;
                }
                self.selected_units
                    .retain(|id| sim.find_unit(*id).is_some_and(|u| u.alive));
                self.sim_dirty = true;
            }
            self.net_snapshot_accum += dt;
            if self.net_snapshot_accum >= (1.0 / 15.0) || self.mode == AppMode::AfterAction {
                self.net_snapshot_accum = 0.0;
                if let NetSession::Host(host) = &self.net_session {
                    host.broadcast_snapshot(&sim.capture_net_snapshot(self.sim_speed));
                }
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("WarSim V2 — Taktisches Gefechtsfeld")
            .with_inner_size(PhysicalSize::new(self.cli.size.0, self.cli.size.1));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed to create window"),
        );
        self.init_gpu(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let mut egui_consumed = false;
        if let Some(gpu) = self.gpu.as_mut() {
            let resp = gpu.egui_state.on_window_event(&gpu.window, &event);
            egui_consumed = resp.consumed;
        }

        match event {
            WindowEvent::CloseRequested => {
                self.finalize_battle_log();
                event_loop.exit();
            }
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
            }
            WindowEvent::Resized(new_size) => {
                self.window_minimized = new_size.width == 0 || new_size.height == 0;
                if let Some(gpu) = self.gpu.as_mut()
                    && new_size.width > 0
                    && new_size.height > 0
                {
                    gpu.surface_cfg.width = new_size.width;
                    gpu.surface_cfg.height = new_size.height;
                    gpu.surface.configure(&gpu.device, &gpu.surface_cfg);
                    gpu.renderer.resize(&gpu.device, new_size.width, new_size.height);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_px = [position.x as f32, position.y as f32];
                if self.right_down {
                    let dx = self.cursor_px[0] - self.right_press_px[0];
                    let dy = self.cursor_px[1] - self.right_press_px[1];
                    if dx * dx + dy * dy > 36.0 {
                        self.right_dragged = true;
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                let additive = self.keys_down.contains(&KeyCode::ShiftLeft)
                    || self.keys_down.contains(&KeyCode::ShiftRight);
                match button {
                    MouseButton::Right => {
                        if self.direct_control.is_some() {
                            if pressed && let Some(dc) = self.direct_control.as_mut() {
                                dc.zoomed = !dc.zoomed;
                            }
                        } else if pressed {
                            if !egui_consumed {
                                self.right_down = true;
                                self.right_dragged = false;
                                self.right_press_px = self.cursor_px;
                            }
                        } else {
                            let was_tap = self.right_down && !self.right_dragged;
                            self.right_down = false;
                            self.right_dragged = false;
                            if was_tap && matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && !egui_consumed {
                                if self.mode == AppMode::MapSandbox
                                    && self.ui_state.sandbox.tool != SandboxToolMode::Command
                                {
                                    self.ui_state.sandbox.tool = SandboxToolMode::Command;
                                    self.sim_dirty = true;
                                } else {
                                    self.handle_battle_right_order(additive);
                                }
                            }
                        }
                    }
                    MouseButton::Middle => {
                        if self.direct_control.is_none() && (!egui_consumed || !pressed) {
                            self.middle_drag = pressed;
                        }
                    }
                    MouseButton::Left => {
                        if self.direct_control.is_some() {
                            let is_cli = self.is_mp_client();
                            if pressed
                                && let Some(dc) = &self.direct_control
                                && let Some(sim) = self.sim.as_mut()
                            {
                                if is_cli {
                                    self.net_dc_fire_pending.0 = true;
                                } else {
                                    let cp = dc.aim_pitch.cos();
                                    let dir = [dc.aim_yaw.sin() * cp, dc.aim_pitch.sin(), dc.aim_yaw.cos() * cp];
                                    sim.direct_control_fire(&self.map, dc.unit_id, dir, false);
                                }
                            }
                        } else if pressed {
                            if !egui_consumed {
                                if self.mode == AppMode::InBattle {
                                    self.left_down = true;
                                    self.left_press_px = self.cursor_px;
                                } else if self.mode == AppMode::MapSandbox {
                                    match self.ui_state.sandbox.tool {
                                        SandboxToolMode::SpawnUnit => {
                                            if let Some(hit) = self.ui_state.cursor_hit
                                                && let Some(sim) = self.sim.as_mut()
                                            {
                                                let ids = sim.sandbox_spawn_units(
                                                    &self.map,
                                                    self.ui_state.sandbox.spawn_nation,
                                                    &self.ui_state.sandbox.spawn_archetype_id,
                                                    [hit[0], hit[2]],
                                                    self.ui_state.sandbox.spawn_count,
                                                );
                                                if !ids.is_empty() {
                                                    self.selected_units = ids;
                                                }
                                                self.sim_dirty = true;
                                            }
                                        }
                                        SandboxToolMode::DeleteUnit => {
                                            if let Some(hit) = self.ui_state.cursor_hit
                                                && let Some(sim) = self.sim.as_mut()
                                            {
                                                let n = sim.sandbox_delete_near([hit[0], hit[2]], 22.0);
                                                if n > 0 {
                                                    self.selected_units.retain(|id| sim.find_unit(*id).is_some());
                                                    self.sim_dirty = true;
                                                }
                                            }
                                        }
                                        SandboxToolMode::SpawnDrone => {
                                            if let Some(hit) = self.ui_state.cursor_hit
                                                && let Some(sim) = self.sim.as_mut()
                                            {
                                                sim.sandbox_spawn_drone(
                                                    &self.map,
                                                    self.ui_state.sandbox.spawn_nation,
                                                    [hit[0], hit[2]],
                                                );
                                                self.sim_dirty = true;
                                            }
                                        }
                                        SandboxToolMode::Command => {
                                            if self.ui_state.los_enabled && additive {
                                                if self.ui_state.los_pinned {
                                                    self.ui_state.los_pinned = false;
                                                } else if let Some(hit) = self.ui_state.cursor_hit {
                                                    self.los_origin_xz = [hit[0], hit[2]];
                                                    self.ui_state.los_pinned = true;
                                                    self.last_los_origin = [-9999.0, -9999.0];
                                                }
                                            } else {
                                                self.left_down = true;
                                                self.left_press_px = self.cursor_px;
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            let was_down = self.left_down;
                            self.left_down = false;
                            if was_down && matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) {
                                self.handle_battle_left_click(additive);
                                self.sim_dirty = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if !egui_consumed && self.mode != AppMode::MainMenu {
                    let scroll_y = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => (p.y / 36.0) as f32,
                    };
                    self.camera
                        .zoom(scroll_y, self.ui_state.cursor_hit, &self.map);
                }
            }
            WindowEvent::KeyboardInput { event: key_ev, .. } => {
                if let PhysicalKey::Code(code) = key_ev.physical_key {
                    match key_ev.state {
                        ElementState::Pressed => {
                            let is_repeat = self.keys_down.contains(&code);
                            self.keys_down.insert(code);
                            let typing_text = self
                                .gpu
                                .as_ref()
                                .is_some_and(|g| g.egui_ctx.egui_wants_keyboard_input());
                            // Always allow Tab / Esc / Space / H even if egui consumed Tab for focus cycling.
                            let bypass_egui = matches!(
                                code,
                                KeyCode::Tab | KeyCode::Escape | KeyCode::Space | KeyCode::KeyH
                            ) && !typing_text;
                            if !is_repeat && (!egui_consumed || bypass_egui) {
                                match code {
                                    KeyCode::Tab if self.mode == AppMode::InBattle || self.mode == AppMode::Paused => {
                                        self.hq_open = !self.hq_open;
                                        self.sim_dirty = true;
                                    }
                                    KeyCode::KeyH if (self.mode == AppMode::InBattle || self.mode == AppMode::Paused) && self.direct_control.is_none() => {
                                        let next = self.active_formation.cycle();
                                        self.active_formation = next;
                                        self.ui_state.status_toast = Some((format!("Formation: {}", next.label_de()), 1.8));
                                    }
                                    KeyCode::Escape => {
                                        if self.mode == AppMode::MainMenu && self.team_builder_open {
                                            self.team_builder_open = false;
                                        } else if self.mode == AppMode::MultiplayerLobby && self.mp_ui.lobby_team_builder_open {
                                            self.mp_ui.lobby_team_builder_open = false;
                                        } else if self.mode == AppMode::MultiplayerLobby {
                                            self.apply_mp_action(MpAction::LeaveLobby);
                                        } else if self.mode == AppMode::MultiplayerBrowser {
                                            self.apply_mp_action(MpAction::BackToMainMenu);
                                        } else if self.direct_control.is_some() {
                                            self.exit_direct_control();
                                        } else if self.hq_open {
                                            self.hq_open = false;
                                        } else if self.mode == AppMode::InBattle {
                                            if self.command_mode != CommandMode::None {
                                                self.command_mode = CommandMode::None;
                                            } else {
                                                self.mode = AppMode::Paused;
                                            }
                                        } else if self.mode == AppMode::Paused {
                                            self.mode = AppMode::InBattle;
                                        } else if self.mode == AppMode::MapSandbox {
                                            self.apply_ui_action(UiAction::ReturnToMainMenu, None);
                                        }
                                    }
                                    KeyCode::KeyV if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) => {
                                        if self.direct_control.is_some() {
                                            self.exit_direct_control();
                                        } else if let Some(&uid) = self.selected_units.first() {
                                            self.enter_direct_control(uid);
                                        }
                                    }
                                    KeyCode::KeyQ if self.direct_control.is_some() => {
                                        let is_cli = self.is_mp_client();
                                        if let Some(dc) = &self.direct_control
                                            && let Some(sim) = self.sim.as_mut()
                                        {
                                            if is_cli {
                                                self.net_dc_fire_pending.1 = true;
                                            } else {
                                                let cp = dc.aim_pitch.cos();
                                                let dir = [dc.aim_yaw.sin() * cp, dc.aim_pitch.sin(), dc.aim_yaw.cos() * cp];
                                                sim.direct_control_fire(&self.map, dc.unit_id, dir, true);
                                            }
                                        }
                                    }
                                    KeyCode::Space if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && !self.is_mp_client() => {
                                        if self.sim_speed > 0.01 {
                                            self.prev_nonzero_speed = self.sim_speed;
                                            self.sim_speed = 0.0;
                                        } else {
                                            self.sim_speed = self.prev_nonzero_speed.max(0.5);
                                        }
                                    }
                                    KeyCode::KeyT if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && self.direct_control.is_none() && !self.selected_units.is_empty() => {
                                        self.apply_ui_action(UiAction::CycleFireRule, None);
                                    }
                                    KeyCode::KeyM if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && self.direct_control.is_none() && !self.selected_units.is_empty() => {
                                        if let Some(sim) = &self.sim
                                            && self.selected_units.iter().any(|id| {
                                                sim.find_unit(*id).is_some_and(|u| {
                                                    let own_ok = sim.sandbox_mode
                                                        || if sim.is_multiplayer {
                                                            u.owner == sim.local_player_id
                                                        } else {
                                                            u.nation == sim.player_nation
                                                        };
                                                    u.alive && own_ok && u.mine_kits > 0
                                                })
                                            })
                                        {
                                            self.command_mode = CommandMode::LayMinefield;
                                        }
                                    }
                                    KeyCode::KeyP if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && self.direct_control.is_none() && !self.selected_units.is_empty() => {
                                        if let Some(sim) = &self.sim
                                            && self.selected_units.iter().any(|id| {
                                                sim.find_unit(*id).is_some_and(|u| {
                                                    let own_ok = sim.sandbox_mode
                                                        || if sim.is_multiplayer {
                                                            u.owner == sim.local_player_id
                                                        } else {
                                                            u.nation == sim.player_nation
                                                        };
                                                    u.alive
                                                        && own_ok
                                                        && u.archetype.role.is_bridge_layer()
                                                        && u.bridge_kits > 0
                                                })
                                            })
                                        {
                                            self.command_mode = CommandMode::DeployBridge;
                                        }
                                    }
                                    KeyCode::KeyN if self.mode == AppMode::InBattle && self.direct_control.is_none() => {
                                        if let Some(sim) = &self.sim {
                                            let can_drone = if sim.is_multiplayer {
                                                sim.player_state(sim.local_player_id).is_some_and(|ps| {
                                                    ps.tech.has_recon_drone()
                                                        && !sim.drones.iter().any(|d| d.owner == sim.local_player_id)
                                                        && ps.drone_cooldown <= 0.0
                                                        && (!sim.uses_live_economy || ps.cp >= 110.0)
                                                })
                                            } else {
                                                sim.tech_for(sim.player_nation).has_recon_drone()
                                                    && !sim.drones.iter().any(|d| d.nation == sim.player_nation)
                                                    && sim.drone_cooldown_for(sim.player_nation) <= 0.0
                                                    && (!sim.mission_mode.uses_live_economy()
                                                        || sim.cp_for(sim.player_nation) >= 110.0)
                                            };
                                            if can_drone {
                                                self.command_mode = CommandMode::ReconDrone;
                                            }
                                        }
                                    }
                                    KeyCode::KeyF if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && self.direct_control.is_none() && !self.selected_units.is_empty() => {
                                        self.command_mode = CommandMode::AttackMove;
                                    }
                                    KeyCode::KeyR if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && self.direct_control.is_none() && !self.selected_units.is_empty() => {
                                        self.command_mode = CommandMode::Reverse;
                                    }
                                    KeyCode::KeyB if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && self.direct_control.is_none() && !self.selected_units.is_empty() => {
                                        self.command_mode = CommandMode::FirePosition { smoke: false };
                                    }
                                    KeyCode::KeyG if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) => {
                                        if let Some(dc) = &self.direct_control {
                                            if self.is_multiplayer_sim() {
                                                self.dispatch_mp_command(PlayerCommand::PopSmoke {
                                                    unit_ids: vec![dc.unit_id],
                                                });
                                            } else if let Some(sim) = self.sim.as_mut() {
                                                sim.issue_pop_smoke(&[dc.unit_id]);
                                            }
                                        } else {
                                            self.apply_ui_action(UiAction::TriggerPopSmoke, None);
                                        }
                                    }
                                    KeyCode::KeyU if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && self.direct_control.is_none() => {
                                        self.apply_ui_action(UiAction::TriggerUnloadOrDismount, None);
                                    }
                                    KeyCode::KeyX if matches!(self.mode, AppMode::InBattle | AppMode::MapSandbox) && self.direct_control.is_none() => {
                                        self.apply_ui_action(UiAction::TriggerStop, None);
                                    }
                                    KeyCode::KeyC if self.direct_control.is_none() => {
                                        if self.mode == AppMode::InBattle {
                                            self.apply_ui_action(UiAction::TriggerUnitLos, None);
                                        } else {
                                            self.ui_state.los_enabled = !self.ui_state.los_enabled;
                                            self.last_los_origin = [-9999.0, -9999.0];
                                        }
                                    }
                                    KeyCode::F1 => self.ui_state.contours = !self.ui_state.contours,
                                    KeyCode::F2 => self.ui_state.passability = !self.ui_state.passability,
                                    KeyCode::KeyH if self.mode == AppMode::MapSandbox => {
                                        self.ui_state.show_hud = !self.ui_state.show_hud;
                                    }
                                    KeyCode::Digit1 => self.ui_state.preset = LightingPreset::Daylight,
                                    KeyCode::Digit2 => self.ui_state.preset = LightingPreset::GoldenHour,
                                    KeyCode::Digit3 => self.ui_state.preset = LightingPreset::Overcast,
                                    KeyCode::Digit4 => self.ui_state.preset = LightingPreset::Dawn,
                                    KeyCode::F12 => self.save_live_screenshot(),
                                    _ => {}
                                }
                            }
                        }
                        ElementState::Released => {
                            self.keys_down.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.update_and_render(event_loop);
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if let Some(dc) = self.direct_control.as_mut() {
                let (min_p, max_p) = self
                    .sim
                    .as_ref()
                    .and_then(|s| s.find_unit(dc.unit_id))
                    .map_or((-0.30, 0.45), |u| {
                        if u.archetype.role.is_helicopter() {
                            (-0.85, 0.35)
                        } else if u.archetype.role.is_infantry() {
                            (-0.45, 0.55)
                        } else {
                            (-0.30, 0.45)
                        }
                    });
                let sens = if dc.zoomed { 0.0011 } else { 0.0028 };
                dc.aim_yaw -= dx as f32 * sens;
                dc.aim_pitch = (dc.aim_pitch - dy as f32 * sens).clamp(min_p, max_p);
            } else if self.right_down && self.mode != AppMode::MainMenu {
                self.camera
                    .orbit(-dx as f32 * 0.0055, dy as f32 * 0.0045);
            } else if self.middle_drag && self.mode != AppMode::MainMenu {
                let s = 0.0014;
                self.camera
                    .pan(dy as f32 * s, -dx as f32 * s, &self.map);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.window_minimized {
            if !matches!(self.net_session, NetSession::None) {
                let now = Instant::now();
                if now >= self.next_frame_at {
                    self.tick_minimized_lan();
                    self.next_frame_at = now + std::time::Duration::from_millis(50);
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame_at));
            } else {
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            return;
        }
        let target_ms = if !matches!(self.net_session, NetSession::None)
            && matches!(
                self.mode,
                AppMode::InBattle | AppMode::Paused | AppMode::MultiplayerLobby
            )
        {
            if !self.window_focused {
                33.333 // Keep LAN host/client responsive at 30 FPS even when unfocused
            } else {
                1000.0 / (self.fps_cap.clamp(24, 60) as f64)
            }
        } else if !self.window_focused {
            66.667 // 15 FPS unfocused
        } else if matches!(
            self.mode,
            AppMode::MainMenu
                | AppMode::MultiplayerBrowser
                | AppMode::MultiplayerLobby
                | AppMode::Paused
                | AppMode::AfterAction
        ) {
            41.667 // 24 FPS menu/paused (quieter fans)
        } else {
            1000.0 / (self.fps_cap.clamp(24, 60) as f64)
        };
        let budget = std::time::Duration::from_secs_f64(target_ms / 1000.0);
        let now = Instant::now();
        if now >= self.next_frame_at {
            if let Some(gpu) = self.gpu.as_ref() {
                gpu.window.request_redraw();
            }
            self.next_frame_at = now + budget;
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame_at));
    }
}

fn ensure_data_cwd() {
    if std::path::Path::new("data/nations/germany.ron").exists() {
        return;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
        && exe_dir.join("data/nations/germany.ron").exists()
    {
        let _ = std::env::set_current_dir(exe_dir);
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    ensure_data_cwd();
    let cli = parse_cli();

    if cli.screenshot.is_some() {
        if let Err(e) = run_headless_screenshot(&cli) {
            log::error!("{e}");
            std::process::exit(1);
        }
        return;
    }

    let event_loop = EventLoop::new().expect("Failed to create event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::new(cli);
    event_loop.run_app(&mut app).expect("Event loop failed");
}
