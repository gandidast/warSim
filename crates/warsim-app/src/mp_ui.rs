use crate::menu_ui::draw_country_flag_styled;
use egui::{
    Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Id, Layout, Margin, Order,
    RichText, ScrollArea, Sense, Shadow, Stroke, vec2,
};
use std::collections::BTreeSet;
use std::net::UdpSocket;
use warsim_core::{
    AiDifficulty, BattleScale, Biome, MapSizePreset, MapType, MatchRules, MissionMode,
    MAX_PLAYERS, NationCatalog, NationConfig, NationId, PlayerId, PlayerSlotConfig, TeamPreset,
    TeamRoster, WeatherPreference,
    budget_for_team, builtin_presets_for, max_count_for_role, player_color,
};
use warsim_net::{DEFAULT_GAME_PORT, DiscoveredLobby, LAN_DISCOVERY_PORT, LobbyState};

// Matching military-glass palette from menu_ui.rs
const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let af = a as u16;
    Color32::from_rgba_premultiplied(
        ((r as u16 * af + 127) / 255) as u8,
        ((g as u16 * af + 127) / 255) as u8,
        ((b as u16 * af + 127) / 255) as u8,
        a,
    )
}

const GLASS_BG_DEEP: Color32 = rgba(10, 14, 19, 240);
const CARD_BG: Color32 = rgba(20, 27, 35, 228);
const CARD_BG_ACTIVE: Color32 = rgba(33, 41, 48, 244);
const CARD_BG_MUTED: Color32 = rgba(15, 20, 26, 178);
const BORDER_SUBTLE: Color32 = rgba(104, 122, 138, 96);
const BORDER_STRONG: Color32 = rgba(146, 166, 184, 146);
const BRASS: Color32 = Color32::from_rgb(220, 178, 72);
const BRASS_BRIGHT: Color32 = Color32::from_rgb(245, 214, 122);
const BRASS_FILL: Color32 = rgba(204, 158, 52, 52);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 241, 246);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(172, 184, 196);
const TEXT_MUTED: Color32 = Color32::from_rgb(118, 132, 146);
const BADGE_GOOD: Color32 = Color32::from_rgb(74, 222, 128);
const BADGE_WARN: Color32 = Color32::from_rgb(250, 204, 21);
const BADGE_BAD: Color32 = Color32::from_rgb(248, 113, 113);
const SCRIM_COLOR: Color32 = rgba(5, 8, 12, 164);

fn col_rgb01(c: [f32; 3]) -> Color32 {
    Color32::from_rgb(
        (c[0].clamp(0.0, 1.0) * 255.0) as u8,
        (c[1].clamp(0.0, 1.0) * 255.0) as u8,
        (c[2].clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn glass_frame(fill: Color32, stroke: Stroke, radius: u8, margin: Margin) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(margin)
        .shadow(Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: rgba(0, 0, 0, 128),
        })
}

fn draw_scrim(ctx: &Context, id: &str) {
    let rect = ctx.content_rect();
    egui::Area::new(Id::unique(id))
        .order(egui::Order::Background)
        .fixed_pos(rect.min)
        .constrain(false)
        .interactable(false)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::ZERO, SCRIM_COLOR);
        });
}

fn detect_local_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0")
        && sock.connect("8.8.8.8:80").is_ok()
        && let Ok(addr) = sock.local_addr()
    {
        return addr.ip().to_string();
    }
    "127.0.0.1".to_string()
}

fn default_player_name() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .map(|s| s.trim().chars().take(20).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Kommandant".to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickMpSetup {
    Vs1v1,
    Ffa3,
    Team2v1,
    Team3v1,
    Team2v2,
    Team3v3,
    Ffa4,
    Ffa6,
}

#[derive(Clone, Debug)]
pub struct MpUiState {
    pub player_name: String,
    pub lobby_name: String,
    pub host_port_str: String,
    pub direct_ip_str: String,
    pub chat_input: String,
    pub error_banner: Option<String>,
    pub connecting_to: Option<String>,
    pub local_ip_hint: String,
    pub lobby_team_builder_open: bool,
    pub roster_edit_slot: Option<PlayerId>,
}

impl Default for MpUiState {
    fn default() -> Self {
        Self {
            player_name: default_player_name(),
            lobby_name: "WarSim LAN-Gefecht".to_string(),
            host_port_str: DEFAULT_GAME_PORT.to_string(),
            direct_ip_str: format!("127.0.0.1:{DEFAULT_GAME_PORT}"),
            chat_input: String::new(),
            error_banner: None,
            connecting_to: None,
            local_ip_hint: detect_local_lan_ip(),
            lobby_team_builder_open: false,
            roster_edit_slot: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum MpAction {
    BackToMainMenu,
    HostLobby {
        lobby_name: String,
        host_name: String,
        port: u16,
    },
    JoinLobby {
        addr: String,
        player_name: String,
    },
    CancelConnect,
    LeaveLobby,
    UpdateRules(MatchRules),
    UpdateLocalSlot {
        nation: NationId,
        team: u8,
        ready: bool,
        roster: TeamRoster,
        roster_name: String,
    },
    ApplyQuickSetup(QuickMpSetup),
    SetSlotAi {
        slot: PlayerId,
        active: bool,
        nation: NationId,
        team: u8,
        diff: AiDifficulty,
        roster: TeamRoster,
        roster_name: String,
    },
    SetSlotOpen(PlayerId),
    KickSlot(PlayerId),
    SendChat(String),
    StartMatch,
}

fn nation_cfg<'a>(n: NationId, nations: &'a NationCatalog) -> &'a NationConfig {
    nations.get(n)
}

fn lighting_label_de(idx: u8) -> &'static str {
    match idx % 4 {
        0 => "Tag",
        1 => "Gold. Stunde",
        2 => "Bedeckt",
        _ => "Morgengrauen",
    }
}

fn weather_pref_label_de(wp: WeatherPreference) -> &'static str {
    match wp {
        WeatherPreference::Dynamic => "Dynamisch",
        WeatherPreference::Fixed(warsim_core::WeatherKind::Clear) => "Klar",
        WeatherPreference::Fixed(warsim_core::WeatherKind::LightRain) => "Leichtregen",
        WeatherPreference::Fixed(warsim_core::WeatherKind::DenseFog) => "Nebel",
        WeatherPreference::Fixed(warsim_core::WeatherKind::Storm) => "Sturm",
    }
}

fn all_weather_prefs() -> &'static [WeatherPreference] {
    &[
        WeatherPreference::Dynamic,
        WeatherPreference::Fixed(warsim_core::WeatherKind::Clear),
        WeatherPreference::Fixed(warsim_core::WeatherKind::LightRain),
        WeatherPreference::Fixed(warsim_core::WeatherKind::DenseFog),
        WeatherPreference::Fixed(warsim_core::WeatherKind::Storm),
    ]
}

fn diff_color(d: AiDifficulty) -> Color32 {
    match d {
        AiDifficulty::Easy => Color32::from_rgb(92, 214, 138),
        AiDifficulty::Medium => Color32::from_rgb(245, 214, 122),
        AiDifficulty::Hard => Color32::from_rgb(251, 152, 68),
        AiDifficulty::Extreme => Color32::from_rgb(248, 108, 108),
        AiDifficulty::Hardcore => Color32::from_rgb(218, 92, 245),
    }
}

fn pill_btn(ui: &mut egui::Ui, label: &str, active: bool, min_w: f32, h: f32) -> bool {
    let btn = egui::Button::new(
        RichText::new(label)
            .font(FontId::proportional(10.2))
            .strong()
            .color(if active { BRASS_BRIGHT } else { TEXT_PRIMARY }),
    )
    .min_size(vec2(min_w, h))
    .fill(if active { BRASS_FILL } else { CARD_BG })
    .stroke(Stroke::new(
        if active { 1.2 } else { 0.85 },
        if active { BRASS } else { BORDER_SUBTLE },
    ));
    ui.add(btn).clicked()
}

pub fn build_mp_browser(
    ctx: &Context,
    ui_state: &mut MpUiState,
    discovered: &[DiscoveredLobby],
) -> Vec<MpAction> {
    let mut actions = Vec::new();
    draw_scrim(ctx, "warsim_mp_browser_scrim");
    let screen = ctx.content_rect();
    let panel_w = 900.0_f32.min((screen.width() - 36.0).max(560.0));

    egui::Area::new(Id::unique("warsim_mp_browser"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.3, BORDER_STRONG),
                8,
                Margin::symmetric(20, 16),
            )
            .show(ui, |ui| {
                ui.set_width(panel_w);

                // Header row
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("LAN-MULTIPLAYER")
                                .font(FontId::proportional(20.0))
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Bis zu 4 Spieler (1v1, 1v1v1 FFA, 2v1, 2v2, 4er FFA + KI)  •  Eigene LAN-IP: {}",
                                ui_state.local_ip_hint
                            ))
                            .font(FontId::proportional(10.5))
                            .color(TEXT_SECONDARY),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_sized(
                            vec2(160.0, 24.0),
                            egui::TextEdit::singleline(&mut ui_state.player_name)
                                .hint_text("Spielername")
                                .char_limit(20),
                        );
                        ui.label(
                            RichText::new("SPIELERNAME:")
                                .font(FontId::proportional(9.8))
                                .strong()
                                .color(TEXT_SECONDARY),
                        );
                    });
                });

                ui.add_space(6.0);
                if let Some(addr) = ui_state.connecting_to.clone() {
                    Frame::new()
                        .fill(BRASS_FILL)
                        .stroke(Stroke::new(1.0, BRASS))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("Verbinde mit {addr}…"))
                                        .font(FontId::proportional(10.8))
                                        .strong()
                                        .color(BRASS_BRIGHT),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Abbrechen").clicked() {
                                        actions.push(MpAction::CancelConnect);
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }

                if let Some(err) = ui_state.error_banner.clone() {
                    Frame::new()
                        .fill(rgba(140, 32, 32, 120))
                        .stroke(Stroke::new(1.0, BADGE_BAD))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(err)
                                        .font(FontId::proportional(10.8))
                                        .color(Color32::from_rgb(255, 210, 210)),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("×").clicked() {
                                        ui_state.error_banner = None;
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }

                // Active LAN lobbies list
                Frame::new()
                    .fill(CARD_BG_MUTED)
                    .stroke(Stroke::new(0.9, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("AKTIVE LAN-LOBBYS")
                                    .font(FontId::proportional(10.6))
                                    .strong()
                                    .color(BRASS_BRIGHT),
                            );
                            ui.label(
                                RichText::new(format!("({} gefunden)", discovered.len()))
                                    .font(FontId::monospace(9.8))
                                    .color(TEXT_MUTED),
                            );
                        });
                        ui.add_space(6.0);

                        ScrollArea::vertical()
                            .id_salt("mp_browser_scroll")
                            .max_height(215.0)
                            .show(ui, |ui| {
                                if discovered.is_empty() {
                                    ui.add_space(28.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("Suche nach LAN-Lobbys im Netzwerk…")
                                                .font(FontId::proportional(12.2))
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "Auto-Suche nutzt UDP Port {LAN_DISCOVERY_PORT}. Falls eine Firewall blockiert, nutze rechts unten 'Direkt verbinden (IP:Port)'."
                                            ))
                                            .font(FontId::proportional(10.0))
                                            .color(TEXT_MUTED),
                                        );
                                    });
                                    ui.add_space(28.0);
                                } else {
                                    for item in discovered {
                                        let b = &item.beacon;
                                        let is_full = b.player_count >= b.max_players;
                                        let is_connecting = ui_state.connecting_to.is_some();
                                        let joinable = !b.in_game && !is_full && !is_connecting;
                                        Frame::new()
                                            .fill(CARD_BG)
                                            .stroke(Stroke::new(0.9, BORDER_SUBTLE))
                                            .corner_radius(CornerRadius::same(5))
                                            .inner_margin(Margin::symmetric(10, 8))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.vertical(|ui| {
                                                        ui.spacing_mut().item_spacing.y = 2.0;
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(&b.lobby_name)
                                                                    .font(FontId::proportional(12.6))
                                                                    .strong()
                                                                    .color(TEXT_PRIMARY),
                                                            );
                                                            let (st_lbl, st_col) = if b.in_game {
                                                                ("IM GEFECHT", BADGE_WARN)
                                                            } else if is_full {
                                                                ("VOLL", BADGE_BAD)
                                                            } else {
                                                                ("OFFEN", BADGE_GOOD)
                                                            };
                                                            ui.label(
                                                                RichText::new(st_lbl)
                                                                    .font(FontId::monospace(9.0))
                                                                    .color(st_col),
                                                            );
                                                            let bp_lbl = if b.enable_bp_economy {
                                                                "BP AN"
                                                            } else {
                                                                "BP AUS"
                                                            };
                                                            let bp_col = if b.enable_bp_economy {
                                                                BRASS_BRIGHT
                                                            } else {
                                                                TEXT_MUTED
                                                            };
                                                            ui.label(
                                                                RichText::new(bp_lbl)
                                                                    .font(FontId::monospace(9.0))
                                                                    .color(bp_col),
                                                            );
                                                        });
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Host: {} ({}:{})  •  {}  •  {} / {} / {}  •  {}",
                                                                b.host_name,
                                                                item.host_ip,
                                                                b.tcp_port,
                                                                b.mission_mode.label_de(),
                                                                b.biome.label_de(),
                                                                b.map_type.short_de(),
                                                                b.map_size.label_de(),
                                                                b.scale.short_de(),
                                                            ))
                                                            .font(FontId::proportional(9.8))
                                                            .color(TEXT_SECONDARY),
                                                        );
                                                    });

                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            let j_btn = egui::Button::new(
                                                                RichText::new("Beitreten")
                                                                    .size(11.0)
                                                                    .strong()
                                                                    .color(if joinable {
                                                                        Color32::from_rgb(16, 18, 22)
                                                                    } else {
                                                                        TEXT_MUTED
                                                                    }),
                                                            )
                                                            .min_size(vec2(88.0, 28.0))
                                                            .fill(if joinable {
                                                                BRASS
                                                            } else {
                                                                CARD_BG_MUTED
                                                            });
                                                            if ui
                                                                .add_enabled(joinable, j_btn)
                                                                .clicked()
                                                            {
                                                                actions.push(MpAction::JoinLobby {
                                                                    addr: format!(
                                                                        "{}:{}",
                                                                        item.host_ip, b.tcp_port
                                                                    ),
                                                                    player_name: ui_state
                                                                        .player_name
                                                                        .clone(),
                                                                });
                                                            }
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{}/{}",
                                                                    b.player_count, b.max_players
                                                                ))
                                                                .font(FontId::monospace(11.5))
                                                                .strong()
                                                                .color(BRASS_BRIGHT),
                                                            );
                                                        },
                                                    );
                                                });
                                            });
                                        ui.add_space(4.0);
                                    }
                                }
                            });
                    });

                ui.add_space(10.0);

                // Bottom action cards: Host | Direct Connect
                let gap = 12.0;
                let half_w = (panel_w - gap) * 0.5;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    // Host Card
                    Frame::new()
                        .fill(CARD_BG)
                        .stroke(Stroke::new(1.0, with_alpha(BRASS, 130)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_width(half_w - 26.0);
                            ui.label(
                                RichText::new("NEUE LAN-LOBBY HOSTEN")
                                    .font(FontId::proportional(10.4))
                                    .strong()
                                    .color(BRASS_BRIGHT),
                            );
                            ui.add_space(5.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    vec2((half_w - 122.0).max(120.0), 24.0),
                                    egui::TextEdit::singleline(&mut ui_state.lobby_name)
                                        .hint_text("Lobby-Name")
                                        .char_limit(32),
                                );
                                ui.add_sized(
                                    vec2(72.0, 24.0),
                                    egui::TextEdit::singleline(&mut ui_state.host_port_str)
                                        .hint_text("Port"),
                                );
                            });
                            ui.add_space(6.0);
                            let h_btn = egui::Button::new(
                                RichText::new("Lobby erstellen")
                                    .size(12.0)
                                    .strong()
                                    .color(Color32::from_rgb(16, 18, 22)),
                            )
                            .min_size(vec2((half_w - 28.0).max(160.0), 30.0))
                            .fill(Color32::from_rgb(206, 162, 54))
                            .stroke(Stroke::new(1.1, BRASS_BRIGHT));
                            if ui.add(h_btn).clicked() {
                                let port = ui_state
                                    .host_port_str
                                    .trim()
                                    .parse::<u16>()
                                    .ok()
                                    .filter(|&p| p >= 1024)
                                    .unwrap_or(DEFAULT_GAME_PORT);
                                actions.push(MpAction::HostLobby {
                                    lobby_name: ui_state.lobby_name.trim().to_string(),
                                    host_name: ui_state.player_name.trim().to_string(),
                                    port,
                                });
                            }
                        });

                    // Direct IP Card
                    Frame::new()
                        .fill(CARD_BG)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_width(half_w - 26.0);
                            ui.label(
                                RichText::new("DIREKT VERBINDEN (IP:PORT)")
                                    .font(FontId::proportional(10.4))
                                    .strong()
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(5.0);
                            ui.add_sized(
                                vec2((half_w - 28.0).max(160.0), 24.0),
                                egui::TextEdit::singleline(&mut ui_state.direct_ip_str)
                                    .hint_text("192.168.1.42:37911"),
                            );
                            ui.add_space(6.0);
                            let c_btn = egui::Button::new(
                                RichText::new("Verbinden")
                                    .size(12.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            )
                            .min_size(vec2((half_w - 28.0).max(160.0), 30.0))
                            .fill(CARD_BG_ACTIVE)
                            .stroke(Stroke::new(1.0, BORDER_STRONG));
                            if ui
                                .add_enabled(ui_state.connecting_to.is_none(), c_btn)
                                .clicked()
                            {
                                actions.push(MpAction::JoinLobby {
                                    addr: ui_state.direct_ip_str.trim().to_string(),
                                    player_name: ui_state.player_name.trim().to_string(),
                                });
                            }
                        });
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let back = egui::Button::new(
                        RichText::new("Zurück zum Hauptmenü")
                            .size(11.2)
                            .color(TEXT_SECONDARY),
                    )
                    .min_size(vec2(170.0, 28.0))
                    .fill(CARD_BG_MUTED)
                    .stroke(Stroke::new(0.9, BORDER_SUBTLE));
                    if ui.add(back).clicked() {
                        actions.push(MpAction::BackToMainMenu);
                    }
                });
            });
        });

    actions
}

#[allow(clippy::too_many_arguments)]
pub fn build_mp_lobby(
    ctx: &Context,
    ui_state: &mut MpUiState,
    lobby: &LobbyState,
    local_slot: PlayerId,
    is_host: bool,
    host_port: Option<u16>,
    ping_ms: Option<u32>,
    nations: &NationCatalog,
    custom_presets: &[TeamPreset],
) -> Vec<MpAction> {
    let mut actions = Vec::new();
    draw_scrim(ctx, "warsim_mp_lobby_scrim");
    let screen = ctx.content_rect();
    let panel_w = 1040.0_f32.min((screen.width() - 32.0).max(760.0));
    let left_w = ((panel_w - 22.0) * 0.52).clamp(380.0, 540.0);
    let right_w = (panel_w - left_w - 22.0).max(320.0);

    let active_slots: Vec<&PlayerSlotConfig> = lobby.slots.iter().filter(|s| s.active).collect();
    let teams: BTreeSet<u8> = active_slots.iter().map(|s| s.team).collect();
    let can_start = active_slots.len() >= 2 && teams.len() >= 2;
    let start_hint = if active_slots.len() < 2 {
        "Mindestens 2 Spieler/KIs aktivieren"
    } else if teams.len() < 2 {
        "Mindestens 2 verschiedene Teams wählen"
    } else {
        "Bereit zum Start"
    };

    egui::Area::new(Id::unique("warsim_mp_lobby"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.3, BORDER_STRONG),
                8,
                Margin::symmetric(16, 14),
            )
            .show(ui, |ui| {
                ui.set_width(panel_w);

                // Header
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&lobby.lobby_name)
                                    .font(FontId::proportional(18.0))
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            let role_txt = if is_host {
                                format!(
                                    "HOST · {}:{}",
                                    ui_state.local_ip_hint,
                                    host_port.unwrap_or(DEFAULT_GAME_PORT)
                                )
                            } else {
                                format!("CLIENT · {} ms", ping_ms.unwrap_or(0))
                            };
                            ui.label(
                                RichText::new(role_txt)
                                    .font(FontId::monospace(10.0))
                                    .color(BRASS_BRIGHT),
                            );
                        });
                    });

                    if is_host {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (lbl, kind) in [
                                ("6er FFA", QuickMpSetup::Ffa6),
                                ("3v3", QuickMpSetup::Team3v3),
                                ("3v1", QuickMpSetup::Team3v1),
                                ("4er FFA", QuickMpSetup::Ffa4),
                                ("2v2", QuickMpSetup::Team2v2),
                                ("2v1", QuickMpSetup::Team2v1),
                                ("1v1v1", QuickMpSetup::Ffa3),
                                ("1v1", QuickMpSetup::Vs1v1),
                            ] {
                                if pill_btn(ui, lbl, false, 48.0, 22.0) {
                                    actions.push(MpAction::ApplyQuickSetup(kind));
                                }
                            }
                            ui.label(
                                RichText::new("SCHNELLWAHL:")
                                    .font(FontId::proportional(9.4))
                                    .color(TEXT_MUTED),
                            );
                        });
                    }
                });

                if let Some(addr) = ui_state.connecting_to.clone() {
                    Frame::new()
                        .fill(BRASS_FILL)
                        .stroke(Stroke::new(1.0, BRASS))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("Verbinde mit {addr}…"))
                                        .font(FontId::proportional(10.8))
                                        .strong()
                                        .color(BRASS_BRIGHT),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Abbrechen").clicked() {
                                        actions.push(MpAction::CancelConnect);
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }

                if let Some(err) = ui_state.error_banner.clone() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(err)
                            .font(FontId::proportional(10.4))
                            .color(BADGE_BAD),
                    );
                }

                ui.add_space(8.0);
                // Main two-column body
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;

                    // LEFT COLUMN: up to 6 player slots inside scroll area
                    ui.vertical(|ui| {
                        ui.set_width(left_w);
                        ui.label(
                            RichText::new("SPIELER-SLOTS (1–6)")
                                .font(FontId::proportional(10.4))
                                .strong()
                                .color(BRASS_BRIGHT),
                        );
                        ui.add_space(4.0);

                        let slots_max_h = (screen.height() - 180.0).clamp(240.0, 520.0);
                        ScrollArea::vertical()
                            .id_salt("mp_lobby_slots_scroll")
                            .max_height(slots_max_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                        for slot in &lobby.slots {
                            let is_local = slot.id == local_slot;
                            let slot_is_host = slot.id == lobby.host_slot;
                            let pcol = col_rgb01(player_color(slot.id));
                            let border = if is_local {
                                Stroke::new(1.3, pcol)
                            } else {
                                Stroke::new(0.9, BORDER_SUBTLE)
                            };
                            Frame::new()
                                .fill(if slot.active { CARD_BG } else { CARD_BG_MUTED })
                                .stroke(border)
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.set_width(left_w - 18.0);
                                    ui.horizontal(|ui| {
                                        // Color swatch strip
                                        let (sw, _) = ui.allocate_exact_size(
                                            vec2(5.0, if slot.active { 38.0 } else { 22.0 }),
                                            Sense::hover(),
                                        );
                                        ui.painter()
                                            .rect_filled(sw, CornerRadius::same(2), pcol);

                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 3.0;
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("P{}", slot.id.0 + 1))
                                                        .font(FontId::monospace(10.5))
                                                        .strong()
                                                        .color(pcol),
                                                );
                                                if slot.active {
                                                    let cfg = nation_cfg(slot.nation, nations);
                                                    let (fr, _) = ui.allocate_exact_size(
                                                        vec2(18.0, 11.0),
                                                        Sense::hover(),
                                                    );
                                                    draw_country_flag_styled(
                                                        ui.painter(),
                                                        fr,
                                                        &cfg.badge,
                                                    );
                                                    ui.label(
                                                        RichText::new(&slot.name)
                                                            .font(FontId::proportional(11.6))
                                                            .strong()
                                                            .color(TEXT_PRIMARY),
                                                    );
                                                } else {
                                                    ui.label(
                                                        RichText::new("OFFENER SLOT")
                                                            .font(FontId::proportional(10.8))
                                                            .color(TEXT_MUTED),
                                                    );
                                                }
                                                let badge = if slot_is_host {
                                                    ("HOST", BRASS_BRIGHT)
                                                } else if slot.is_ai && slot.active {
                                                    ("KI", diff_color(slot.ai_difficulty))
                                                } else if slot.active {
                                                    ("SPIELER", Color32::from_rgb(125, 211, 252))
                                                } else {
                                                    ("", TEXT_MUTED)
                                                };
                                                if !badge.0.is_empty() {
                                                    ui.label(
                                                        RichText::new(badge.0)
                                                            .font(FontId::monospace(9.0))
                                                            .color(badge.1),
                                                    );
                                                }

                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if slot.active {
                                                            let (rl, rc) = if slot.ready {
                                                                ("Bereit ✓", BADGE_GOOD)
                                                            } else {
                                                                ("Wartet…", TEXT_MUTED)
                                                            };
                                                            ui.label(
                                                                RichText::new(rl)
                                                                    .font(FontId::proportional(9.8))
                                                                    .color(rc),
                                                            );
                                                            if is_host && !slot_is_host {
                                                                if slot.is_ai {
                                                                    if ui
                                                                        .small_button("Öffnen")
                                                                        .clicked()
                                                                    {
                                                                        actions.push(
                                                                            MpAction::SetSlotOpen(
                                                                                slot.id,
                                                                            ),
                                                                        );
                                                                    }
                                                                } else if ui
                                                                    .small_button("Kick")
                                                                    .clicked()
                                                                {
                                                                    actions.push(
                                                                        MpAction::KickSlot(slot.id),
                                                                    );
                                                                }
                                                            }
                                                        } else if is_host
                                                            && ui
                                                                .small_button("+ KI hinzufügen")
                                                                .clicked()
                                                        {
                                                            let nat = NationId::all()[slot.id.0 as usize % NationId::COUNT];
                                                            let cfg = nation_cfg(nat, nations);
                                                            let preset = builtin_presets_for(
                                                                cfg,
                                                                lobby.rules.scale,
                                                                lobby.rules.mission_mode,
                                                            )
                                                            .into_iter()
                                                            .next();
                                                            actions.push(MpAction::SetSlotAi {
                                                                slot: slot.id,
                                                                active: true,
                                                                nation: nat,
                                                                team: slot.id.0,
                                                                diff: AiDifficulty::Medium,
                                                                roster: preset
                                                                    .as_ref()
                                                                    .map(|p| p.roster.clone())
                                                                    .unwrap_or_else(|| {
                                                                        TeamRoster::empty(nat)
                                                                    }),
                                                                roster_name: preset
                                                                    .map(|p| p.name)
                                                                    .unwrap_or_else(|| {
                                                                        "Ausgewogen".to_string()
                                                                    }),
                                                            });
                                                        }
                                                    },
                                                );
                                            });

                                            if slot.active {
                                                let can_edit = is_local || (is_host && slot.is_ai);
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 3.0;
                                                    let cur_cfg = nation_cfg(slot.nation, nations);
                                                    // Nation buttons (all 5 nations)
                                                    for &nat in NationId::all() {
                                                        let lbl = nat.short_code();
                                                        let act = slot.nation == nat;
                                                        let clicked = can_edit
                                                            && pill_btn(ui, lbl, act, 34.0, 20.0);
                                                        if !can_edit && act {
                                                            ui.label(
                                                                RichText::new(lbl)
                                                                    .font(FontId::monospace(9.4))
                                                                    .color(TEXT_SECONDARY),
                                                            );
                                                        }
                                                        if clicked && !act {
                                                            let ncfg = nation_cfg(nat, nations);
                                                            let pr = builtin_presets_for(
                                                                ncfg,
                                                                lobby.rules.scale,
                                                                lobby.rules.mission_mode,
                                                            )
                                                            .into_iter()
                                                            .next();
                                                            let roster = pr
                                                                .as_ref()
                                                                .map(|p| p.roster.clone())
                                                                .unwrap_or_else(|| {
                                                                    TeamRoster::empty(nat)
                                                                });
                                                            let rname = pr
                                                                .map(|p| p.name)
                                                                .unwrap_or_else(|| {
                                                                    "Ausgewogen".to_string()
                                                                });
                                                            if is_local {
                                                                actions.push(
                                                                    MpAction::UpdateLocalSlot {
                                                                        nation: nat,
                                                                        team: slot.team,
                                                                        ready: slot.ready,
                                                                        roster,
                                                                        roster_name: rname,
                                                                    },
                                                                );
                                                            } else {
                                                                actions.push(MpAction::SetSlotAi {
                                                                    slot: slot.id,
                                                                    active: true,
                                                                    nation: nat,
                                                                    team: slot.team,
                                                                    diff: slot.ai_difficulty,
                                                                    roster,
                                                                    roster_name: rname,
                                                                });
                                                            }
                                                        }
                                                    }

                                                    ui.separator();
                                                    // Team buttons (T1..T6)
                                                    for t in 0u8..(MAX_PLAYERS as u8) {
                                                        let act = slot.team == t;
                                                        let lbl = format!("T{}", t + 1);
                                                        if can_edit {
                                                            if pill_btn(ui, &lbl, act, 26.0, 20.0)
                                                                && !act
                                                            {
                                                                if is_local {
                                                                    actions.push(
                                                                        MpAction::UpdateLocalSlot {
                                                                            nation: slot.nation,
                                                                            team: t,
                                                                            ready: slot.ready,
                                                                            roster: slot
                                                                                .roster
                                                                                .clone(),
                                                                            roster_name: slot
                                                                                .roster_name
                                                                                .clone(),
                                                                        },
                                                                    );
                                                                } else {
                                                                    actions.push(
                                                                        MpAction::SetSlotAi {
                                                                            slot: slot.id,
                                                                            active: true,
                                                                            nation: slot.nation,
                                                                            team: t,
                                                                            diff: slot
                                                                                .ai_difficulty,
                                                                            roster: slot
                                                                                .roster
                                                                                .clone(),
                                                                            roster_name: slot
                                                                                .roster_name
                                                                                .clone(),
                                                                        },
                                                                    );
                                                                }
                                                            }
                                                        } else if act {
                                                            ui.label(
                                                                RichText::new(format!("Team {}", t + 1))
                                                                    .font(FontId::monospace(9.4))
                                                                    .color(BRASS_BRIGHT),
                                                            );
                                                        }
                                                    }

                                                    // AI difficulty selector
                                                    if is_host && slot.is_ai {
                                                        ui.separator();
                                                        egui::ComboBox::from_id_salt(format!(
                                                            "mp_ai_diff_{}",
                                                            slot.id.0
                                                        ))
                                                        .selected_text(slot.ai_difficulty.label_de())
                                                        .width(78.0)
                                                        .show_ui(ui, |ui| {
                                                            for d in AiDifficulty::all() {
                                                                if ui
                                                                    .selectable_label(
                                                                        slot.ai_difficulty == *d,
                                                                        d.label_de(),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    actions.push(
                                                                        MpAction::SetSlotAi {
                                                                            slot: slot.id,
                                                                            active: true,
                                                                            nation: slot.nation,
                                                                            team: slot.team,
                                                                            diff: *d,
                                                                            roster: slot
                                                                                .roster
                                                                                .clone(),
                                                                            roster_name: slot
                                                                                .roster_name
                                                                                .clone(),
                                                                        },
                                                                    );
                                                                }
                                                            }
                                                        });
                                                    }

                                                    // Preset selector & Team Builder
                                                    if can_edit && lobby.rules.allow_custom_rosters {
                                                        let mut presets = builtin_presets_for(
                                                            cur_cfg,
                                                            lobby.rules.scale,
                                                            lobby.rules.mission_mode,
                                                        );
                                                        for cp in custom_presets {
                                                            if cp.roster.nation == slot.nation {
                                                                presets.push(cp.clone());
                                                            }
                                                        }
                                                        egui::ComboBox::from_id_salt(format!(
                                                            "mp_preset_{}",
                                                            slot.id.0
                                                        ))
                                                        .selected_text(
                                                            RichText::new(&slot.roster_name)
                                                                .size(9.6),
                                                        )
                                                        .width(105.0)
                                                        .show_ui(ui, |ui| {
                                                            for pr in &presets {
                                                                if ui
                                                                    .selectable_label(
                                                                        slot.roster_name == pr.name,
                                                                        &pr.name,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    if is_local {
                                                                        actions.push(
                                                                            MpAction::UpdateLocalSlot {
                                                                                nation: slot.nation,
                                                                                team: slot.team,
                                                                                ready: slot.ready,
                                                                                roster: pr
                                                                                    .roster
                                                                                    .clone(),
                                                                                roster_name: pr
                                                                                    .name
                                                                                    .clone(),
                                                                            },
                                                                        );
                                                                    } else {
                                                                        actions.push(
                                                                            MpAction::SetSlotAi {
                                                                                slot: slot.id,
                                                                                active: true,
                                                                                nation: slot.nation,
                                                                                team: slot.team,
                                                                                diff: slot
                                                                                    .ai_difficulty,
                                                                                roster: pr
                                                                                    .roster
                                                                                    .clone(),
                                                                                roster_name: pr
                                                                                    .name
                                                                                    .clone(),
                                                                            },
                                                                        );
                                                                    }
                                                                }
                                                            }
                                                        });
                                                        if is_local
                                                            && ui
                                                                .small_button("Team bearbeiten")
                                                                .clicked()
                                                        {
                                                            ui_state.roster_edit_slot =
                                                                Some(local_slot);
                                                            ui_state.lobby_team_builder_open = true;
                                                        }
                                                    } else if !slot.roster_name.is_empty() {
                                                        ui.label(
                                                            RichText::new(&slot.roster_name)
                                                                .font(FontId::proportional(9.4))
                                                                .color(TEXT_MUTED),
                                                        );
                                                    }
                                                });
                                            }
                                        });
                                    });
                                });
                            ui.add_space(4.0);
                        }
                            });
                    });

                    // RIGHT COLUMN: Match rules configurator (Host editable, Client read-only)
                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        ui.label(
                            RichText::new(if is_host {
                                "MATCH-KONFIGURATION (HOST)"
                            } else {
                                "MATCH-KONFIGURATION (VOM HOST)"
                            })
                            .font(FontId::proportional(10.4))
                            .strong()
                            .color(BRASS_BRIGHT),
                        );
                        ui.add_space(4.0);

                        let mut rules = lobby.rules.clone();
                        let mut changed = false;

                        Frame::new()
                            .fill(CARD_BG)
                            .stroke(Stroke::new(0.9, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(right_w - 22.0);
                                ui.add_enabled_ui(is_host, |ui| {
                                    // Mode
                                    ui.label(
                                        RichText::new("SPIELMODUS")
                                            .font(FontId::proportional(9.2))
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        for &m in MissionMode::all() {
                                            if pill_btn(
                                                ui,
                                                m.label_de(),
                                                rules.mission_mode == m,
                                                68.0,
                                                22.0,
                                            ) && rules.mission_mode != m
                                            {
                                                rules.mission_mode = m;
                                                changed = true;
                                            }
                                        }
                                    });

                                    ui.add_space(4.0);
                                    // Scale
                                    ui.label(
                                        RichText::new("GEFECHTSGRÖSSE & BUDGET")
                                            .font(FontId::proportional(9.2))
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        for &sc in BattleScale::all() {
                                            let b = budget_for_team(sc, rules.mission_mode);
                                            let lbl = format!("{} ({b})", sc.short_de());
                                            if pill_btn(ui, &lbl, rules.scale == sc, 60.0, 21.0)
                                                && rules.scale != sc
                                            {
                                                rules.scale = sc;
                                                changed = true;
                                            }
                                        }
                                    });

                                    ui.add_space(4.0);
                                    // Map: Biome, MapType, Size, Seed
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt("mp_biome")
                                            .selected_text(rules.biome.label_de())
                                            .width(125.0)
                                            .show_ui(ui, |ui| {
                                                for &b in Biome::all() {
                                                    if ui
                                                        .selectable_label(
                                                            rules.biome == b,
                                                            b.label_de(),
                                                        )
                                                        .clicked()
                                                    {
                                                        rules.biome = b;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                        egui::ComboBox::from_id_salt("mp_maptype")
                                            .selected_text(rules.map_type.short_de())
                                            .width(115.0)
                                            .show_ui(ui, |ui| {
                                                for &mt in MapType::all() {
                                                    if ui
                                                        .selectable_label(
                                                            rules.map_type == mt,
                                                            mt.label_de(),
                                                        )
                                                        .clicked()
                                                    {
                                                        rules.map_type = mt;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                        egui::ComboBox::from_id_salt("mp_mapsize")
                                            .selected_text(rules.map_size.label_de())
                                            .width(125.0)
                                            .show_ui(ui, |ui| {
                                                for &ms in MapSizePreset::all() {
                                                    if ui
                                                        .selectable_label(
                                                            rules.map_size == ms,
                                                            ms.label_de(),
                                                        )
                                                        .clicked()
                                                    {
                                                        rules.map_size = ms;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                    });

                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Seed:")
                                                .font(FontId::proportional(9.8))
                                                .color(TEXT_SECONDARY),
                                        );
                                        let mut s_val = rules.seed as i64;
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut s_val)
                                                    .range(0..=99_999_999),
                                            )
                                            .changed()
                                        {
                                            rules.seed = s_val.max(0) as u64;
                                            changed = true;
                                        }
                                        if ui.small_button("Zufall").clicked() {
                                            let mut x = rules.seed.wrapping_add(0x9E37_79B9_7F4A);
                                            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4);
                                            rules.seed = (x ^ (x >> 27)) % 99_999_999;
                                            changed = true;
                                        }
                                        egui::ComboBox::from_id_salt("mp_weather")
                                            .selected_text(weather_pref_label_de(rules.weather_pref))
                                            .width(88.0)
                                            .show_ui(ui, |ui| {
                                                for &wp in all_weather_prefs() {
                                                    if ui
                                                        .selectable_label(
                                                            rules.weather_pref == wp,
                                                            weather_pref_label_de(wp),
                                                        )
                                                        .clicked()
                                                    {
                                                        rules.weather_pref = wp;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                        egui::ComboBox::from_id_salt("mp_lighting")
                                            .selected_text(lighting_label_de(
                                                rules.lighting_preset_idx,
                                            ))
                                            .width(86.0)
                                            .show_ui(ui, |ui| {
                                                for idx in 0u8..4 {
                                                    if ui
                                                        .selectable_label(
                                                            rules.lighting_preset_idx == idx,
                                                            lighting_label_de(idx),
                                                        )
                                                        .clicked()
                                                    {
                                                        rules.lighting_preset_idx = idx;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                    });

                                    ui.add_space(6.0);
                                    ui.separator();
                                    ui.add_space(2.0);
                                    // BP Economy toggle & sliders
                                    let bp_on = rules.enable_bp_economy;
                                    if ui
                                        .checkbox(
                                            &mut rules.enable_bp_economy,
                                            RichText::new("BP-Nachschub & Techtree aktiv")
                                                .strong()
                                                .color(if bp_on {
                                                    BRASS_BRIGHT
                                                } else {
                                                    TEXT_SECONDARY
                                                }),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    if rules.enable_bp_economy {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("Start-BP:")
                                                    .font(FontId::proportional(9.4))
                                                    .color(TEXT_SECONDARY),
                                            );
                                            for bp in [0.0f32, 250.0, 500.0, 1000.0] {
                                                if pill_btn(
                                                    ui,
                                                    &format!("{bp:.0}"),
                                                    (rules.starting_cp - bp).abs() < 1.0,
                                                    40.0,
                                                    19.0,
                                                ) {
                                                    rules.starting_cp = bp;
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("Einkommen:")
                                                    .font(FontId::proportional(9.4))
                                                    .color(TEXT_SECONDARY),
                                            );
                                            for mult in [0.5f32, 1.0, 1.5, 2.0] {
                                                if pill_btn(
                                                    ui,
                                                    &format!("{mult:.1}×"),
                                                    (rules.cp_income_mult - mult).abs() < 0.05,
                                                    40.0,
                                                    19.0,
                                                ) {
                                                    rules.cp_income_mult = mult;
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("Start-Tech:")
                                                    .font(FontId::proportional(9.4))
                                                    .color(TEXT_SECONDARY),
                                            );
                                            for tier in 0u8..=2 {
                                                if pill_btn(
                                                    ui,
                                                    &format!("Tier {tier}"),
                                                    rules.tech_unlocked_start == tier,
                                                    48.0,
                                                    19.0,
                                                ) {
                                                    rules.tech_unlocked_start = tier;
                                                    changed = true;
                                                }
                                            }
                                        });
                                    }

                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("SP-Ziel:")
                                                .font(FontId::proportional(9.4))
                                                .color(TEXT_SECONDARY),
                                        );
                                        for vp in [500.0f32, 1000.0, 1500.0, 2000.0] {
                                            if pill_btn(
                                                ui,
                                                &format!("{vp:.0}"),
                                                (rules.vp_limit - vp).abs() < 1.0,
                                                42.0,
                                                19.0,
                                            ) {
                                                rules.vp_limit = vp;
                                                changed = true;
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Dauer:")
                                                .font(FontId::proportional(9.4))
                                                .color(TEXT_SECONDARY),
                                        );
                                        for mins in [10u16, 15, 20, 30] {
                                            if pill_btn(
                                                ui,
                                                &format!("{mins}m"),
                                                rules.match_duration_min == mins,
                                                40.0,
                                                19.0,
                                            ) {
                                                rules.match_duration_min = mins;
                                                changed = true;
                                            }
                                        }
                                    });

                                    ui.horizontal(|ui| {
                                        if ui
                                            .checkbox(&mut rules.fog_of_war, "Kriegsnebel (FoW)")
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        if ui
                                            .checkbox(
                                                &mut rules.allow_custom_rosters,
                                                "Eigene Presets / Team-Builder",
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                    });
                                });
                            });

                        if changed && is_host {
                            actions.push(MpAction::UpdateRules(rules));
                        }
                    });
                });

                ui.add_space(8.0);

                // Chat strip
                Frame::new()
                    .fill(CARD_BG_MUTED)
                    .stroke(Stroke::new(0.85, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(panel_w - 18.0);
                        ScrollArea::vertical()
                            .id_salt("mp_lobby_chat")
                            .max_height(78.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if lobby.chat.is_empty() {
                                    ui.label(
                                        RichText::new("Lobby-Chat — schreibe eine Nachricht…")
                                            .font(FontId::proportional(9.8))
                                            .color(TEXT_MUTED),
                                    );
                                }
                                for msg in &lobby.chat {
                                    let col = msg
                                        .sender_slot
                                        .map(|pid| col_rgb01(player_color(pid)))
                                        .unwrap_or(TEXT_SECONDARY);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.label(
                                            RichText::new(format!("{}:", msg.sender_name))
                                                .font(FontId::proportional(10.0))
                                                .strong()
                                                .color(col),
                                        );
                                        ui.label(
                                            RichText::new(&msg.text)
                                                .font(FontId::proportional(10.0))
                                                .color(TEXT_PRIMARY),
                                        );
                                    });
                                }
                            });
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            let resp = ui.add_sized(
                                vec2((panel_w - 110.0).max(200.0), 22.0),
                                egui::TextEdit::singleline(&mut ui_state.chat_input)
                                    .hint_text("Nachricht eingeben…")
                                    .char_limit(200),
                            );
                            let enter =
                                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (ui.small_button("Senden").clicked() || enter)
                                && !ui_state.chat_input.trim().is_empty()
                            {
                                let txt = std::mem::take(&mut ui_state.chat_input);
                                actions.push(MpAction::SendChat(txt));
                                resp.request_focus();
                            }
                        });
                    });

                ui.add_space(8.0);
                // Footer bar
                ui.horizontal(|ui| {
                    let leave_btn = egui::Button::new(
                        RichText::new("Lobby verlassen")
                            .size(11.4)
                            .color(TEXT_SECONDARY),
                    )
                    .min_size(vec2(140.0, 32.0))
                    .fill(CARD_BG_MUTED)
                    .stroke(Stroke::new(0.9, BORDER_SUBTLE));
                    if ui.add(leave_btn).clicked() {
                        actions.push(MpAction::LeaveLobby);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if is_host {
                            let start_btn = egui::Button::new(
                                RichText::new("GEFECHT STARTEN")
                                    .size(13.0)
                                    .strong()
                                    .color(if can_start {
                                        Color32::from_rgb(16, 18, 22)
                                    } else {
                                        TEXT_MUTED
                                    }),
                            )
                            .min_size(vec2(210.0, 34.0))
                            .fill(if can_start {
                                Color32::from_rgb(206, 162, 54)
                            } else {
                                CARD_BG_MUTED
                            })
                            .stroke(Stroke::new(
                                1.1,
                                if can_start {
                                    BRASS_BRIGHT
                                } else {
                                    BORDER_SUBTLE
                                },
                            ));
                            if ui.add_enabled(can_start, start_btn).clicked() {
                                actions.push(MpAction::StartMatch);
                            }
                            ui.label(
                                RichText::new(start_hint)
                                    .font(FontId::proportional(10.0))
                                    .color(if can_start { BADGE_GOOD } else { BADGE_WARN }),
                            );
                        } else if let Some(me) = lobby.slots.iter().find(|s| s.id == local_slot) {
                            let r_lbl = if me.ready {
                                "Bereit ✓ (abbrechen)"
                            } else {
                                "Bereit melden"
                            };
                            let r_btn = egui::Button::new(
                                RichText::new(r_lbl)
                                    .size(12.2)
                                    .strong()
                                    .color(if me.ready {
                                        BADGE_GOOD
                                    } else {
                                        Color32::from_rgb(16, 18, 22)
                                    }),
                            )
                            .min_size(vec2(190.0, 34.0))
                            .fill(if me.ready {
                                rgba(36, 98, 60, 140)
                            } else {
                                BRASS
                            })
                            .stroke(Stroke::new(
                                1.1,
                                if me.ready { BADGE_GOOD } else { BRASS_BRIGHT },
                            ));
                            if ui.add(r_btn).clicked() {
                                actions.push(MpAction::UpdateLocalSlot {
                                    nation: me.nation,
                                    team: me.team,
                                    ready: !me.ready,
                                    roster: me.roster.clone(),
                                    roster_name: me.roster_name.clone(),
                                });
                            }
                            ui.label(
                                RichText::new("Warte auf Start durch Host…")
                                    .font(FontId::proportional(10.0))
                                    .color(TEXT_SECONDARY),
                            );
                        }
                    });
                });
            });
        });

    if ui_state.lobby_team_builder_open
        && lobby.rules.allow_custom_rosters
        && let Some(me) = lobby.slots.iter().find(|s| s.id == local_slot)
    {
        draw_lobby_team_builder(
            ctx,
            ui_state,
            me,
            &lobby.rules,
            nation_cfg(me.nation, nations),
            &mut actions,
        );
    }

    actions
}

fn draw_lobby_team_builder(
    ctx: &Context,
    ui_state: &mut MpUiState,
    me: &PlayerSlotConfig,
    rules: &MatchRules,
    cfg: &NationConfig,
    actions: &mut Vec<MpAction>,
) {
    let budget = budget_for_team(rules.scale, rules.mission_mode);
    let mut draft = me.roster.clone();
    let mut changed = false;

    egui::Area::new(Id::unique("warsim_mp_team_builder"))
        .order(Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.4, BRASS),
                8,
                Margin::symmetric(18, 14),
            )
            .show(ui, |ui| {
                let w = 640.0;
                ui.set_width(w);
                let cost = draft.total_cost(cfg);
                let over = cost > budget;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("TEAM-BUILDER — {}", cfg.display_name))
                            .font(FontId::proportional(14.5))
                            .strong()
                            .color(BRASS_BRIGHT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Fertig").clicked() {
                            ui_state.lobby_team_builder_open = false;
                        }
                        ui.label(
                            RichText::new(format!("{cost} / {budget} Pkt"))
                                .font(FontId::monospace(12.0))
                                .strong()
                                .color(if over { BADGE_BAD } else { BADGE_GOOD }),
                        );
                    });
                });
                ui.add_space(6.0);
                ScrollArea::vertical()
                    .id_salt("mp_tb_scroll")
                    .max_height(360.0)
                    .show(ui, |ui| {
                        for arch in &cfg.units {
                            let cur = draft.count_of(&arch.id);
                            let max_n = max_count_for_role(arch.role);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(arch.role.short_tag_de())
                                        .font(FontId::monospace(9.4))
                                        .color(BRASS_BRIGHT),
                                );
                                ui.label(
                                    RichText::new(&arch.name)
                                        .font(FontId::proportional(11.0))
                                        .color(TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add_enabled(cur < max_n, egui::Button::new("+").min_size(vec2(24.0, 20.0)))
                                        .clicked()
                                    {
                                        draft.set_count(&arch.id, cur + 1);
                                        changed = true;
                                    }
                                    ui.label(
                                        RichText::new(format!("{cur}/{max_n}"))
                                            .font(FontId::monospace(10.2))
                                            .color(if cur > 0 { TEXT_PRIMARY } else { TEXT_MUTED }),
                                    );
                                    if ui
                                        .add_enabled(cur > 0, egui::Button::new("-").min_size(vec2(24.0, 20.0)))
                                        .clicked()
                                    {
                                        draft.set_count(&arch.id, cur.saturating_sub(1));
                                        changed = true;
                                    }
                                    ui.label(
                                        RichText::new(format!("{} Pkt", arch.cost_cp))
                                            .font(FontId::monospace(9.6))
                                            .color(TEXT_SECONDARY),
                                    );
                                });
                            });
                            ui.add_space(2.0);
                        }
                    });
            });
        });

    if changed {
        actions.push(MpAction::UpdateLocalSlot {
            nation: me.nation,
            team: me.team,
            ready: me.ready,
            roster: draft,
            roster_name: "Eigene Aufstellung".to_string(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_ui::{
        AppMode, CommandMode, apply_tactical_theme, build_after_action, build_battle_hud,
    };
    use egui::Pos2;
    use glam::Mat4;
    use warsim_core::{MapData, SimWorld};
    use warsim_net::{LanBeacon, PROTOCOL_VERSION};

    #[test]
    fn headless_mp_browser_lobby_and_three_player_hud_sane() {
        let nations = NationCatalog::load_from_dir("../../data/nations").unwrap();
        let deu = nations.get(NationId::Germany).clone();
        let rus = nations.get(NationId::Russia).clone();
        let ctx = Context::default();
        apply_tactical_theme(&ctx);
        let viewport = egui::Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let mut input = egui::RawInput {
            screen_rect: Some(viewport),
            time: Some(0.1),
            ..Default::default()
        };
        let mut mp_state = MpUiState::default();
        let mock_lobby = DiscoveredLobby {
            host_ip: "192.168.1.42".parse().unwrap(),
            last_seen_ms: 1000,
            beacon: LanBeacon {
                protocol_version: PROTOCOL_VERSION,
                lobby_id: 7,
                lobby_name: "Donnerkeil LAN".to_string(),
                host_name: "Fabian".to_string(),
                tcp_port: DEFAULT_GAME_PORT,
                mission_mode: MissionMode::Conquest,
                biome: Biome::CentralEuropeSummer,
                map_type: MapType::RiverValley,
                map_size: MapSizePreset::Km4,
                scale: BattleScale::Small,
                enable_bp_economy: true,
                player_count: 2,
                max_players: MAX_PLAYERS as u8,
                in_game: false,
            },
        };

        // 1. Browser
        let mut out1 = ctx.run_ui(input.clone(), |ui| {
            let _ = build_mp_browser(ui.ctx(), &mut mp_state, &[mock_lobby.clone()]);
        });
        out1.textures_delta.clear();
        assert!(!out1.shapes.is_empty());

        // 2. 3-player FFA lobby (Host + Team Builder open)
        let mut s0 = PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0);
        s0.active = true;
        s0.name = "Host".to_string();
        s0.ready = true;
        let mut s1 = PlayerSlotConfig::empty(PlayerId(1), NationId::Russia, 1);
        s1.active = true;
        s1.name = "Spieler1".to_string();
        let mut s2 = PlayerSlotConfig::empty(PlayerId(2), NationId::Germany, 2);
        s2.active = true;
        s2.is_ai = true;
        s2.name = "KI 3".to_string();
        s2.ready = true;
        let s3 = PlayerSlotConfig::empty(PlayerId(3), NationId::Russia, 3);
        let rules = MatchRules {
            scale: BattleScale::Tiny,
            ..MatchRules::default()
        };
        let lobby = LobbyState {
            lobby_id: 7,
            lobby_name: "Donnerkeil LAN".to_string(),
            host_slot: PlayerId(0),
            rules: rules.clone(),
            slots: vec![s0, s1, s2, s3],
            in_game: false,
            chat: Vec::new(),
        };
        mp_state.lobby_team_builder_open = true;
        input.time = Some(0.4);
        let mut out2 = ctx.run_ui(input.clone(), |ui| {
            let _ = build_mp_lobby(
                ui.ctx(),
                &mut mp_state,
                &lobby,
                PlayerId(0),
                true,
                Some(DEFAULT_GAME_PORT),
                None,
                &nations,
                &[],
            );
        });
        out2.textures_delta.clear();
        assert!(!out2.shapes.is_empty());

        // 3. 3-player FFA HUD & After-Action
        let map = MapData::flat(401, 4096.0, 65, 128, 10.0);
        let world = SimWorld::new_multiplayer_battle(
            &map,
            PlayerId(0),
            deu.clone(),
            rus.clone(),
            rules,
            &lobby.slots,
        );
        let hud = world.hud_view();
        let _ = AppMode::MultiplayerLobby;
        input.time = Some(0.8);
        let mut out3 = ctx.run_ui(input.clone(), |ui| {
            let _ = build_battle_hud(
                ui.ctx(),
                &hud,
                &nations,
                &[],
                CommandMode::None,
                1.0,
                60.0,
                Mat4::IDENTITY,
                viewport,
                None,
                None,
                map.size_m,
                [2048.0, 2048.0],
                false,
                false,
                false,
                false,
                Biome::CentralEuropeSummer,
                warsim_core::FormationKind::Line,
            );
        });
        out3.textures_delta.clear();
        assert!(!out3.shapes.is_empty());

        input.time = Some(1.2);
        let mut out4 = ctx.run_ui(input, |ui| {
            let _ = build_after_action(ui.ctx(), &hud, &nations, true);
        });
        out4.textures_delta.clear();
        assert!(!out4.shapes.is_empty());
    }
}
