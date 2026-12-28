use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, vec2,
};
use crate::menu_ui::draw_country_flag_styled;
use warsim_core::{
    AiDifficulty, Biome, LosResult, MapData, MapSizePreset, NationCatalog, NationId, SimHudView,
    TechUpgradeId, WeatherKind,
};
use warsim_mapgen::MapGenConfig;
use warsim_render::{LightingPreset, ShadowQuality};

/// Active click-tool inside the interactive Taktik-Sandbox / Debug Mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SandboxToolMode {
    #[default]
    Command,
    SpawnUnit,
    DeleteUnit,
    SpawnDrone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SandboxTab {
    #[default]
    Spawner,
    AiBalance,
    MapLight,
    Graphics,
}

pub struct SandboxUiState {
    pub tab: SandboxTab,
    pub tool: SandboxToolMode,
    pub spawn_nation: NationId,
    pub spawn_archetype_id: String,
    pub spawn_count: usize,
    pub fps_cap: u32,
    pub shadow_quality: ShadowQuality,
}

impl Default for SandboxUiState {
    fn default() -> Self {
        Self {
            tab: SandboxTab::Spawner,
            tool: SandboxToolMode::SpawnUnit,
            spawn_nation: NationId::Germany,
            spawn_archetype_id: "deu_leopard_2a6".to_string(),
            spawn_count: 1,
            fps_cap: 60,
            shadow_quality: ShadowQuality::High,
        }
    }
}

/// UI state & actions emitted back to the main app loop.
pub struct UiState {
    pub show_hud: bool,
    pub panel_open: bool,
    pub show_controls: bool,
    pub map_cfg: MapGenConfig,
    pub preset: LightingPreset,
    pub contours: bool,
    pub passability: bool,
    pub los_enabled: bool,
    pub los_pinned: bool,
    pub los_eye_height: f32,
    pub los_radius_m: f32,
    pub fps: f32,
    pub frame_ms: f32,
    pub adapter_name: String,
    pub cursor_hit: Option<[f32; 3]>,
    pub cursor_los: Option<LosResult>,
    pub status_toast: Option<(String, f32)>,
    pub sandbox: SandboxUiState,
}

#[derive(Default)]
pub struct UiActions {
    pub regenerate_map: bool,
    pub save_screenshot: bool,
    pub jump_bookmark: Option<CameraBookmark>,
    pub los_params_changed: bool,
    pub return_to_menu: bool,
    pub clear_units: Option<Option<NationId>>,
    pub heal_rearm_all: bool,
    pub set_ai: Option<(NationId, bool)>,
    pub set_ai_difficulty: Option<AiDifficulty>,
    pub set_fog_of_war: Option<bool>,
    pub set_sim_speed: Option<f32>,
    pub set_weather: Option<WeatherKind>,
    pub toggle_doctrine: Option<(NationId, TechUpgradeId)>,
    pub set_fps_cap: Option<u32>,
    pub set_shadow_quality: Option<ShadowQuality>,
}

#[derive(Clone, Copy, Debug)]
pub enum CameraBookmark {
    Overview,
    TownCenter,
    MainBridge,
    HilltopRuin,
}

#[allow(clippy::too_many_arguments)]
pub fn build_hud(
    ctx: &Context,
    ui_state: &mut UiState,
    map: &MapData,
    tree_count: usize,
    building_count: usize,
    bridge_count: usize,
    nations: &NationCatalog,
    sim_view: Option<&SimHudView<'_>>,
    sim_tech_rus: Option<&warsim_core::TechTreeState>,
    sim_ai_deu: bool,
    sim_ai_rus: bool,
    sim_speed: f32,
    proj_count: usize,
) -> UiActions {
    let mut actions = UiActions::default();

    let brass = Color32::from_rgb(220, 178, 72);
    let brass_bright = Color32::from_rgb(245, 214, 122);
    let card_bg = Color32::from_rgba_unmultiplied(22, 29, 38, 224);
    let card_active = Color32::from_rgba_unmultiplied(54, 46, 26, 236);
    let border_sub = Color32::from_rgba_unmultiplied(104, 122, 138, 96);
    let text_dim = Color32::from_rgb(168, 180, 192);
    let green = Color32::from_rgb(96, 224, 138);
    let cyan = Color32::from_rgb(64, 214, 198);
    let red = Color32::from_rgb(246, 112, 108);

    if !ui_state.show_hud {
        return actions;
    }

    // Ensure selected archetype belongs to spawn_nation.
    let active_cfg = nations.get(ui_state.sandbox.spawn_nation);
    if !active_cfg
        .units
        .iter()
        .any(|u| u.id == ui_state.sandbox.spawn_archetype_id)
    {
        if let Some(first) = active_cfg.units.first() {
            ui_state.sandbox.spawn_archetype_id = first.id.clone();
        }
    }

    // Top-right compact status & actions bar.
    egui::Window::new("perf_strip")
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::RIGHT_TOP, [-10.0, 10.0])
        .frame(
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(12, 16, 22, 224))
                .stroke(Stroke::new(1.0, border_sub))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 6)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("SANDBOX")
                        .font(FontId::proportional(10.5))
                        .strong()
                        .color(brass_bright),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("{:.0} FPS ({:.1} ms)", ui_state.fps, ui_state.frame_ms))
                        .monospace()
                        .strong()
                        .color(green),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "{} Bäume · {} Häuser · {} Brücken",
                        tree_count, building_count, bridge_count
                    ))
                    .small()
                    .color(text_dim),
                );
                ui.separator();
                if ui.small_button("Screenshot (F12)").clicked() {
                    actions.save_screenshot = true;
                }
                if ui.small_button("?").clicked() {
                    ui_state.show_controls = !ui_state.show_controls;
                }
                if ui.small_button("← Hauptmenü").clicked() {
                    actions.return_to_menu = true;
                }
            });
        });

    // Top-center active brush hint pill.
    let (hint_txt, hint_col) = match ui_state.sandbox.tool {
        SandboxToolMode::Command => (
            "BEFEHLSMODUS — Auswahl & Befehle (alle Nationen frei steuerbar) · [V] Ich-Perspektive".to_string(),
            green,
        ),
        SandboxToolMode::SpawnUnit => {
            let uname = active_cfg
                .units
                .iter()
                .find(|u| u.id == ui_state.sandbox.spawn_archetype_id)
                .map_or("Einheit", |u| u.name.as_str());
            let nat = ui_state.sandbox.spawn_nation.short_code();
            (
                format!(
                    "SPAWN-PINSEL: {nat} {} (×{}) — Linksklick platziert | Rechtsklick = Befehlen",
                    uname, ui_state.sandbox.spawn_count
                ),
                brass_bright,
            )
        }
        SandboxToolMode::DeleteUnit => (
            "LÖSCH-PINSEL (22 m) — Linksklick entfernt Einheiten | Rechtsklick = Befehlen".to_string(),
            red,
        ),
        SandboxToolMode::SpawnDrone => {
            let nat = ui_state.sandbox.spawn_nation.short_code();
            (
                format!("DROHNEN-TEST ({nat}) — Linksklick startet Drohne über Zielpunkt (35 s / 380 m)"),
                cyan,
            )
        }
    };
    egui::Area::new(egui::Id::unique("sandbox_brush_hint"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_TOP, [0.0, 46.0])
        .interactable(false)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(12, 16, 22, 212))
                .stroke(Stroke::new(1.0, hint_col))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(12, 4))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(hint_txt)
                            .font(FontId::proportional(10.8))
                            .strong()
                            .color(hint_col),
                    );
                });
        });

    // Left collapsible Sandbox / Debug Dock.
    if ui_state.panel_open {
        let max_h = (ctx.content_rect().height() - 96.0).clamp(260.0, 660.0);
        egui::Area::new(egui::Id::unique("sandbox_dock"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(10.0, 10.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(12, 16, 22, 230))
                    .stroke(Stroke::new(1.1, border_sub))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        let dock_w = 296.0;
                        ui.set_width(dock_w);

                        // Header row.
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("SANDBOX & DEBUG")
                                    .font(FontId::proportional(13.0))
                                    .strong()
                                    .color(brass_bright),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    ui_state.panel_open = false;
                                }
                            });
                        });
                        ui.add_space(4.0);

                        // 4 compact tabs.
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            let tw = (dock_w - 9.0) * 0.25;
                            for (tab, lbl) in [
                                (SandboxTab::Spawner, "Spawner"),
                                (SandboxTab::AiBalance, "KI & Bal."),
                                (SandboxTab::MapLight, "Karte"),
                                (SandboxTab::Graphics, "Grafik"),
                            ] {
                                let sel = ui_state.sandbox.tab == tab;
                                let b = egui::Button::new(
                                    RichText::new(lbl)
                                        .font(FontId::proportional(10.2))
                                        .strong()
                                        .color(if sel { brass_bright } else { text_dim }),
                                )
                                .min_size(vec2(tw, 24.0))
                                .fill(if sel { card_active } else { card_bg })
                                .stroke(Stroke::new(
                                    if sel { 1.2 } else { 0.8 },
                                    if sel { brass } else { border_sub },
                                ));
                                if ui.add(b).clicked() {
                                    ui_state.sandbox.tab = tab;
                                }
                            }
                        });
                        ui.add_space(6.0);

                        ScrollArea::vertical()
                            .id_salt("sandbox_dock_scroll")
                            .max_height(max_h - 68.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| match ui_state.sandbox.tab {
                                SandboxTab::Spawner => {
                                    ui.label(
                                        RichText::new("WERKZEUG")
                                            .font(FontId::proportional(9.8))
                                            .strong()
                                            .color(text_dim),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        let bw = (dock_w - 16.0) * 0.25;
                                        for (mode, lbl, col) in [
                                            (SandboxToolMode::Command, "Befehl", green),
                                            (SandboxToolMode::SpawnUnit, "Spawn", brass_bright),
                                            (SandboxToolMode::DeleteUnit, "Lösch.", red),
                                            (SandboxToolMode::SpawnDrone, "Drohne", cyan),
                                        ] {
                                            let sel = ui_state.sandbox.tool == mode;
                                            let b = egui::Button::new(
                                                RichText::new(lbl)
                                                    .font(FontId::proportional(10.0))
                                                    .strong()
                                                    .color(if sel { col } else { text_dim }),
                                            )
                                            .min_size(vec2(bw, 24.0))
                                            .fill(if sel { card_active } else { card_bg })
                                            .stroke(Stroke::new(
                                                if sel { 1.2 } else { 0.8 },
                                                if sel { col } else { border_sub },
                                            ));
                                            if ui.add(b).clicked() {
                                                ui_state.sandbox.tool = mode;
                                            }
                                        }
                                    });
                                    ui.add_space(6.0);

                                    // Nation selector with authentic vector flags (no NATO APP-6 symbols).
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        let all_n = NationId::all();
                                        let nw = (dock_w - 3.0 * (all_n.len() as f32 - 1.0))
                                            / all_n.len() as f32;
                                        for &nat in all_n {
                                            let cfg = nations.get(nat);
                                            let sel = ui_state.sandbox.spawn_nation == nat;
                                            let (rect, resp) = ui.allocate_exact_size(
                                                vec2(nw, 34.0),
                                                Sense::click(),
                                            );
                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(4),
                                                if sel { card_active } else { card_bg },
                                            );
                                            ui.painter().rect_stroke(
                                                rect,
                                                CornerRadius::same(4),
                                                Stroke::new(
                                                    if sel { 1.3 } else { 0.8 },
                                                    if sel { brass_bright } else { border_sub },
                                                ),
                                                StrokeKind::Inside,
                                            );
                                            let flag_r = Rect::from_center_size(
                                                Pos2::new(rect.center().x, rect.top() + 11.0),
                                                vec2(20.0, 12.0),
                                            );
                                            draw_country_flag_styled(
                                                ui.painter(),
                                                flag_r,
                                                &cfg.badge,
                                            );
                                            ui.painter().text(
                                                Pos2::new(rect.center().x, rect.bottom() - 8.0),
                                                Align2::CENTER_CENTER,
                                                nat.short_code(),
                                                FontId::monospace(9.2),
                                                if sel { brass_bright } else { Color32::WHITE },
                                            );
                                            if resp.on_hover_text(&cfg.display_name).clicked() {
                                                ui_state.sandbox.spawn_nation = nat;
                                                if let Some(first) = cfg.units.first() {
                                                    ui_state.sandbox.spawn_archetype_id =
                                                        first.id.clone();
                                                }
                                            }
                                        }
                                    });
                                    ui.add_space(5.0);

                                    // Formation count.
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Anzahl:")
                                                .font(FontId::proportional(10.5))
                                                .color(text_dim),
                                        );
                                        for c in [1usize, 2, 4] {
                                            let sel = ui_state.sandbox.spawn_count == c;
                                            let b = egui::Button::new(
                                                RichText::new(format!("{c}×"))
                                                    .font(FontId::monospace(10.5))
                                                    .strong()
                                                    .color(if sel { brass_bright } else { text_dim }),
                                            )
                                            .fill(if sel { card_active } else { card_bg })
                                            .stroke(Stroke::new(
                                                if sel { 1.2 } else { 0.8 },
                                                if sel { brass } else { border_sub },
                                            ));
                                            if ui.add(b).clicked() {
                                                ui_state.sandbox.spawn_count = c;
                                            }
                                        }
                                    });
                                    ui.add_space(5.0);

                                    // 2-column archetype grid with German role tags.
                                    let col_w = (dock_w - 14.0) * 0.5;
                                    let units = &active_cfg.units;
                                    let mut idx = 0;
                                    while idx < units.len() {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            for k in 0..2 {
                                                let Some(arch) = units.get(idx + k) else {
                                                    continue;
                                                };
                                                let sel =
                                                    ui_state.sandbox.spawn_archetype_id == arch.id;
                                                let (rect, resp) = ui.allocate_exact_size(
                                                    vec2(col_w, 34.0),
                                                    Sense::click(),
                                                );
                                                ui.painter().rect_filled(
                                                    rect,
                                                    CornerRadius::same(4),
                                                    if sel { card_active } else { card_bg },
                                                );
                                                ui.painter().rect_stroke(
                                                    rect,
                                                    CornerRadius::same(4),
                                                    Stroke::new(
                                                        if sel { 1.3 } else { 0.8 },
                                                        if sel { brass_bright } else { border_sub },
                                                    ),
                                                    StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    Pos2::new(rect.left() + 6.0, rect.top() + 9.0),
                                                    Align2::LEFT_CENTER,
                                                    arch.role.short_tag_de(),
                                                    FontId::monospace(9.5),
                                                    if sel { brass_bright } else { cyan },
                                                );
                                                ui.painter().text(
                                                    Pos2::new(rect.right() - 6.0, rect.top() + 9.0),
                                                    Align2::RIGHT_CENTER,
                                                    format!("{} BP", arch.cost_cp),
                                                    FontId::monospace(8.5),
                                                    text_dim,
                                                );
                                                let short_n: String =
                                                    arch.name.chars().take(19).collect();
                                                ui.painter().text(
                                                    Pos2::new(rect.left() + 6.0, rect.bottom() - 10.0),
                                                    Align2::LEFT_CENTER,
                                                    short_n,
                                                    FontId::proportional(9.8),
                                                    Color32::from_rgb(232, 238, 244),
                                                );
                                                if resp.clicked() {
                                                    ui_state.sandbox.spawn_archetype_id =
                                                        arch.id.clone();
                                                    ui_state.sandbox.tool =
                                                        SandboxToolMode::SpawnUnit;
                                                }
                                            }
                                        });
                                        ui.add_space(3.0);
                                        idx += 2;
                                    }

                                    ui.add_space(6.0);
                                    ui.separator();
                                    ui.add_space(4.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("✦ Alle Heilen & Aufmunitionieren")
                                                    .strong()
                                                    .color(green),
                                            )
                                            .min_size(vec2(dock_w - 8.0, 26.0))
                                            .fill(card_bg),
                                        )
                                        .clicked()
                                    {
                                        actions.heal_rearm_all = true;
                                    }
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        let bw = (dock_w - 12.0) * 0.5;
                                        let sp_nat = ui_state.sandbox.spawn_nation;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(format!("{} leer", sp_nat.short_code()))
                                                        .size(10.0)
                                                        .color(red),
                                                )
                                                .min_size(vec2(bw, 24.0)),
                                            )
                                            .clicked()
                                        {
                                            actions.clear_units = Some(Some(sp_nat));
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Alles leer")
                                                        .size(10.0)
                                                        .strong()
                                                        .color(red),
                                                )
                                                .min_size(vec2(bw, 24.0)),
                                            )
                                            .clicked()
                                        {
                                            actions.clear_units = Some(None);
                                        }
                                    });
                                }
                                SandboxTab::AiBalance => {
                                    // Live counts header.
                                    if let Some(sv) = sim_view {
                                        let n0 = sv.side_nations[0];
                                        let n1 = sv.side_nations[1];
                                        let counts_str: Vec<String> = NationId::all()
                                            .iter()
                                            .filter_map(|&nat| {
                                                let cnt = sv
                                                    .units
                                                    .iter()
                                                    .filter(|u| u.alive && u.nation == nat)
                                                    .count();
                                                if cnt > 0 || nat == n0 || nat == n1 {
                                                    Some(format!("{}: {cnt}", nat.short_code()))
                                                } else {
                                                    None
                                                }
                                            })
                                            .collect();
                                        ui.label(
                                            RichText::new(format!(
                                                "{}  |  Proj: {proj_count}  |  Drohnen: {}",
                                                counts_str.join(" · "),
                                                sv.drones.len()
                                            ))
                                            .font(FontId::monospace(9.5))
                                            .color(cyan),
                                        );
                                        ui.separator();

                                        let mut ai_d = sim_ai_deu;
                                        let mut ai_r = sim_ai_rus;
                                        ui.horizontal(|ui| {
                                            if ui
                                                .checkbox(
                                                    &mut ai_d,
                                                    format!("KI {} aktiv", n0.short_code()),
                                                )
                                                .changed()
                                            {
                                                actions.set_ai = Some((n0, ai_d));
                                            }
                                            if ui
                                                .checkbox(
                                                    &mut ai_r,
                                                    format!("KI {} aktiv", n1.short_code()),
                                                )
                                                .changed()
                                            {
                                                actions.set_ai = Some((n1, ai_r));
                                            }
                                        });
                                        let mut fow = sv.fog_of_war_enabled;
                                        if ui
                                            .checkbox(&mut fow, "Nebel des Krieges (Fog of War)")
                                            .changed()
                                        {
                                            actions.set_fog_of_war = Some(fow);
                                        }
                                        ui.add_space(4.0);

                                        ui.label(
                                            RichText::new("KI-Schwierigkeit")
                                                .font(FontId::proportional(10.5))
                                                .strong()
                                                .color(brass_bright),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            for d in AiDifficulty::all() {
                                                let sel = sv.ai_difficulty == *d;
                                                let b = egui::Button::new(
                                                    RichText::new(d.label_de())
                                                        .font(FontId::proportional(9.8))
                                                        .color(if sel {
                                                            brass_bright
                                                        } else {
                                                            text_dim
                                                        }),
                                                )
                                                .fill(if sel { card_active } else { card_bg });
                                                if ui.add(b).clicked() {
                                                    actions.set_ai_difficulty = Some(*d);
                                                }
                                            }
                                        });
                                        ui.add_space(5.0);

                                        ui.label(
                                            RichText::new("Simulationstempo [Space = Pause]")
                                                .font(FontId::proportional(10.5))
                                                .strong()
                                                .color(brass_bright),
                                        );
                                        ui.horizontal(|ui| {
                                            for (spd, lbl) in [
                                                (0.0f32, "Pause"),
                                                (0.5, "0.5×"),
                                                (1.0, "1×"),
                                                (2.0, "2×"),
                                                (4.0, "4×"),
                                            ] {
                                                let sel = (sim_speed - spd).abs() < 0.05;
                                                let b = egui::Button::new(
                                                    RichText::new(lbl)
                                                        .font(FontId::monospace(9.8))
                                                        .color(if sel {
                                                            brass_bright
                                                        } else {
                                                            text_dim
                                                        }),
                                                )
                                                .fill(if sel { card_active } else { card_bg });
                                                if ui.add(b).clicked() {
                                                    actions.set_sim_speed = Some(spd);
                                                }
                                            }
                                        });
                                        ui.add_space(5.0);

                                        ui.label(
                                            RichText::new("Wetter")
                                                .font(FontId::proportional(10.5))
                                                .strong()
                                                .color(brass_bright),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            for &wk in WeatherKind::all() {
                                                let sel = sv.weather == wk;
                                                let b = egui::Button::new(
                                                    RichText::new(wk.label_de(map.biome))
                                                        .font(FontId::proportional(9.8))
                                                        .color(if sel {
                                                            brass_bright
                                                        } else {
                                                            text_dim
                                                        }),
                                                )
                                                .fill(if sel { card_active } else { card_bg });
                                                if ui.add(b).clicked() {
                                                    actions.set_weather = Some(wk);
                                                }
                                            }
                                        });
                                        ui.add_space(5.0);

                                        ui.separator();
                                        ui.label(
                                            RichText::new(format!(
                                                "DOKTRINEN FREI TOGGLEN ({})",
                                                sv.side_nations[0].short_code()
                                            ))
                                            .font(FontId::proportional(9.8))
                                            .strong()
                                            .color(brass_bright),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            for &upg in TechUpgradeId::all() {
                                                if upg.branch_stage().is_none() {
                                                    continue;
                                                }
                                                let has = sv.tech_player.has(upg);
                                                let b = egui::Button::new(
                                                    RichText::new(upg.short_tag_de())
                                                        .font(FontId::monospace(9.2))
                                                        .color(if has { green } else { text_dim }),
                                                )
                                                .fill(if has {
                                                    Color32::from_rgba_unmultiplied(20, 44, 30, 232)
                                                } else {
                                                    card_bg
                                                });
                                                if ui.add(b).clicked() {
                                                    actions.toggle_doctrine =
                                                        Some((sv.player_nation, upg));
                                                }
                                            }
                                        });
                                        if let Some(rus_tech) = sim_tech_rus {
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(format!(
                                                    "DOKTRINEN FREI TOGGLEN ({})",
                                                    sv.side_nations[1].short_code()
                                                ))
                                                .font(FontId::proportional(9.8))
                                                .strong()
                                                .color(brass_bright),
                                            );
                                            ui.horizontal_wrapped(|ui| {
                                                for &upg in TechUpgradeId::all() {
                                                    if upg.branch_stage().is_none() {
                                                        continue;
                                                    }
                                                    let has = rus_tech.has(upg);
                                                    let b = egui::Button::new(
                                                        RichText::new(upg.short_tag_de())
                                                            .font(FontId::monospace(9.2))
                                                            .color(if has { green } else { text_dim }),
                                                    )
                                                    .fill(if has {
                                                        Color32::from_rgba_unmultiplied(20, 44, 30, 232)
                                                    } else {
                                                        card_bg
                                                    });
                                                    if ui.add(b).clicked() {
                                                        actions.toggle_doctrine =
                                                            Some((sv.side_nations[1], upg));
                                                    }
                                                }
                                            });
                                        }
                                        ui.label(
                                            RichText::new(
                                                "Tipp: Im Spawner-Tab 'Drohne' wählen + Feind-Flak spawnen, um Abschuss zu testen!",
                                            )
                                            .small()
                                            .italics()
                                            .color(text_dim),
                                        );
                                    } else {
                                        ui.label("Sandbox wird initialisiert...");
                                    }
                                }
                                SandboxTab::MapLight => {
                                    ui.horizontal(|ui| {
                                        ui.label("Seed:");
                                        let mut seed_str = ui_state.map_cfg.seed.to_string();
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut seed_str)
                                                    .desired_width(110.0),
                                            )
                                            .changed()
                                            && let Ok(v) = seed_str.parse::<u64>()
                                        {
                                            ui_state.map_cfg.seed = v;
                                        }
                                        if ui.small_button("Zufall").clicked() {
                                            ui_state.map_cfg.seed = ui_state
                                                .map_cfg
                                                .seed
                                                .wrapping_mul(6364136223846793005)
                                                .wrapping_add(1442695040888963407)
                                                ^ (std::time::SystemTime::now()
                                                    .duration_since(std::time::UNIX_EPOCH)
                                                    .map(|d| d.subsec_nanos() as u64)
                                                    .unwrap_or(99));
                                            actions.regenerate_map = true;
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        for &bm in Biome::all() {
                                            ui.selectable_value(
                                                &mut ui_state.map_cfg.biome,
                                                bm,
                                                match bm {
                                                    Biome::CentralEuropeSummer => "Sommer",
                                                    Biome::EasternSteppeAutumn => "Herbst",
                                                    Biome::AlpineWinter => "Winter",
                                                },
                                            );
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        for &mt in warsim_core::MapType::all() {
                                            ui.selectable_value(
                                                &mut ui_state.map_cfg.map_type,
                                                mt,
                                                mt.short_de(),
                                            );
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        for &sz in MapSizePreset::all() {
                                            let m = sz.meters();
                                            ui.selectable_value(
                                                &mut ui_state.map_cfg.size_m,
                                                m,
                                                sz.label_de(),
                                            );
                                        }
                                    });
                                    ui.add(
                                        egui::Slider::new(&mut ui_state.map_cfg.hilliness, 0.3..=1.8)
                                            .text("Hügel"),
                                    );
                                    ui.add(
                                        egui::Slider::new(
                                            &mut ui_state.map_cfg.forest_density,
                                            0.1..=0.95,
                                        )
                                        .text("Wald"),
                                    );
                                    ui.add(
                                        egui::Slider::new(&mut ui_state.map_cfg.town_size, 0.5..=1.5)
                                            .text("Stadt"),
                                    );
                                    ui.checkbox(
                                        &mut ui_state.map_cfg.river_enabled,
                                        "Fluss & Brücken",
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new("Karte neu generieren")
                                                .min_size(vec2(dock_w - 8.0, 26.0)),
                                        )
                                        .clicked()
                                    {
                                        actions.regenerate_map = true;
                                    }

                                    ui.separator();
                                    ui.label(RichText::new("Beleuchtung (1-4)").strong());
                                    ui.horizontal_wrapped(|ui| {
                                        for p in [
                                            LightingPreset::Daylight,
                                            LightingPreset::GoldenHour,
                                            LightingPreset::Overcast,
                                            LightingPreset::Dawn,
                                        ] {
                                            ui.selectable_value(
                                                &mut ui_state.preset,
                                                p,
                                                p.display_name(),
                                            );
                                        }
                                    });

                                    ui.separator();
                                    ui.checkbox(&mut ui_state.contours, "Höhenlinien [F1]");
                                    ui.checkbox(&mut ui_state.passability, "Deckung/Mobilität [F2]");
                                    if ui
                                        .checkbox(&mut ui_state.los_enabled, "Live 3D-Sichtlinie [C]")
                                        .changed()
                                    {
                                        actions.los_params_changed = true;
                                    }

                                    ui.separator();
                                    ui.label(RichText::new("Kamera-Punkte").strong());
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.small_button("Übersicht").clicked() {
                                            actions.jump_bookmark = Some(CameraBookmark::Overview);
                                        }
                                        if ui.small_button("Stadt").clicked() {
                                            actions.jump_bookmark =
                                                Some(CameraBookmark::TownCenter);
                                        }
                                        if ui.small_button("Brücke").clicked() {
                                            actions.jump_bookmark =
                                                Some(CameraBookmark::MainBridge);
                                        }
                                        if ui.small_button("Ruine").clicked() {
                                            actions.jump_bookmark =
                                                Some(CameraBookmark::HilltopRuin);
                                        }
                                    });
                                }
                                SandboxTab::Graphics => {
                                    ui.label(
                                        RichText::new("LÜFTER- & LEISTUNGSEINSTELLUNGEN")
                                            .font(FontId::proportional(10.5))
                                            .strong()
                                            .color(brass_bright),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "GPU: {}\nAktuell: {:.0} FPS ({:.1} ms)",
                                            ui_state.adapter_name, ui_state.fps, ui_state.frame_ms
                                        ))
                                        .small()
                                        .color(text_dim),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(RichText::new("FPS-Limit").strong());
                                    ui.horizontal(|ui| {
                                        for (cap, lbl) in [
                                            (60u32, "60 FPS"),
                                            (45, "45 FPS"),
                                            (30, "30 Eco"),
                                        ] {
                                            let sel = ui_state.sandbox.fps_cap == cap;
                                            let b = egui::Button::new(
                                                RichText::new(lbl).color(if sel {
                                                    brass_bright
                                                } else {
                                                    text_dim
                                                }),
                                            )
                                            .fill(if sel { card_active } else { card_bg });
                                            if ui.add(b).clicked() {
                                                ui_state.sandbox.fps_cap = cap;
                                                actions.set_fps_cap = Some(cap);
                                            }
                                        }
                                    });
                                    ui.add_space(6.0);
                                    ui.label(RichText::new("Schattenqualität").strong());
                                    ui.horizontal(|ui| {
                                        for (sq, lbl) in [
                                            (ShadowQuality::High, "Hoch"),
                                            (ShadowQuality::Medium, "Mittel"),
                                            (ShadowQuality::Off, "Aus"),
                                        ] {
                                            let sel = ui_state.sandbox.shadow_quality == sq;
                                            let b = egui::Button::new(
                                                RichText::new(lbl).color(if sel {
                                                    brass_bright
                                                } else {
                                                    text_dim
                                                }),
                                            )
                                            .fill(if sel { card_active } else { card_bg });
                                            if ui.add(b).clicked() {
                                                ui_state.sandbox.shadow_quality = sq;
                                                actions.set_shadow_quality = Some(sq);
                                            }
                                        }
                                    });
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(
                                            "Tipp: '30 Eco' + 'Mittel' senkt GPU-Last & Lüfterlautstärke deutlich bei sehr scharfer Grafik.",
                                        )
                                        .small()
                                        .color(text_dim),
                                    );
                                }
                            });
                    });
            });
    } else {
        egui::Area::new(egui::Id::unique("open_panel_btn"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(10.0, 10.0))
            .show(ctx, |ui| {
                if ui.button("⚙ Sandbox-Panel").clicked() {
                    ui_state.panel_open = true;
                }
            });
    }

    // Bottom-left cursor terrain inspector.
    if let Some(hit) = ui_state.cursor_hit {
        let terrain = map.sample_terrain(hit[0], hit[2]);
        let slope = map.sample_slope_deg(hit[0], hit[2]);
        let cover = (map.cover_score(hit[0], hit[2]) * 100.0).round() as u32;
        let pass = (map.passability_score(hit[0], hit[2]) * 100.0).round() as u32;
        egui::Window::new("terrain_inspector")
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::LEFT_BOTTOM, [10.0, -10.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("X:{:5.0} Z:{:5.0}", hit[0], hit[2]))
                            .monospace()
                            .small(),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{:4.1}m / {:3.0}°", hit[1], slope))
                            .monospace()
                            .small(),
                    );
                    ui.separator();
                    ui.label(RichText::new(terrain.display_name()).strong().small());
                    ui.separator();
                    ui.label(RichText::new(format!("Deck {cover}% · Mob {pass}%")).small());
                    if let Some(los) = ui_state.cursor_los {
                        ui.separator();
                        let (txt, col) = match los {
                            LosResult::Clear => ("LOS FREI", green),
                            LosResult::Obscured(_) => ("TEILW.", brass_bright),
                            LosResult::Blocked => ("BLOCKIERT", red),
                        };
                        ui.label(RichText::new(txt).small().strong().color(col));
                    }
                });
            });
    }

    if ui_state.show_controls {
        egui::Window::new("Steuerung")
            .anchor(Align2::RIGHT_TOP, [-10.0, 48.0])
            .resizable(false)
            .show(ctx, |ui| {
                ui.label("WASD / Pfeile: Kamera (Shift schnell)");
                ui.label("Q/E oder Rechts-Ziehen: Drehen");
                ui.label("Mausrad: Zoom | Space: Pause");
                ui.label("Spawn-Pinsel: LMB platziert | RMB befiehlt");
                ui.label("Befehlsmodus: LMB wählt, RMB bewegt/angreift");
                ui.label("V: Einheit selbst übernehmen (1st-Person)");
                ui.label("F: Angriffsmarsch | R: Rückwärts | B: Artillerie");
                ui.label("F1: Höhenlinien | F2: Deckung | H: HUD");
                ui.label("F12: Screenshot | Esc: Hauptmenü");
            });
    }

    if let Some((msg, _)) = &ui_state.status_toast {
        egui::Window::new("toast")
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, [0.0, 82.0])
            .show(ctx, |ui| {
                ui.label(RichText::new(msg).color(green));
            });
    }

    actions
}
