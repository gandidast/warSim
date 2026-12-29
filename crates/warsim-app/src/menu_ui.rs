use egui::{
    Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Id, LayerId, Layout, Margin,
    Order, Painter, Pos2, Rect, RichText, ScrollArea, Sense, Shadow, Stroke, StrokeKind, vec2,
};
use glam::{Mat4, Vec4};
use warsim_core::{
    AiDifficulty, BattleOutcome, BattleScale, Biome, CaptureZone, CaptureZoneId, CommanderStance,
    CommanderTaskforce, CountryBadgeStyle, Era, FireRule, FlagPattern, FormationKind, JetMission,
    MAX_PLAYERS, MapSizePreset, MapType, MissionMode, MoraleState, NationCatalog, NationConfig,
    NationId, PlayerId, PlayerSlotConfig, SimHudView, SimUnit, TaskforceId, TeamPreset, TeamRoster,
    TechUpgradeId, UnitArchetype, UnitId, UnitOrder, UnitRole, WeatherKind, WeatherPreference,
    budget_for_team, builtin_presets_for, max_count_for_role, player_color,
};
use warsim_render::{LightingPreset, ShadowQuality};

// ---------------------------------------------------------------------------
// Public API Types
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppMode {
    MainMenu,
    MultiplayerBrowser,
    MultiplayerLobby,
    InBattle,
    MapSandbox,
    Paused,
    AfterAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandMode {
    None,
    AttackMove,
    Reverse,
    FirePosition { smoke: bool },
    AirStrike { archetype_id: String },
    CommanderTarget(TaskforceId),
    ReconDrone,
    LayMinefield,
    DeployBridge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickSpSetup {
    Vs1v1,
    Team2v1,
    Team3v1,
    Team1v3,
    Team2v2,
    Team3v3,
    Ffa3,
    Ffa4,
    Team2v2v2,
    Ffa6,
}

impl QuickSpSetup {
    pub fn label_de(self) -> &'static str {
        match self {
            Self::Vs1v1 => "1v1",
            Self::Team2v1 => "2v1",
            Self::Team3v1 => "3v1",
            Self::Team1v3 => "1v3",
            Self::Team2v2 => "2v2",
            Self::Team3v3 => "3v3",
            Self::Ffa3 => "1v1v1",
            Self::Ffa4 => "1v1v1v1",
            Self::Team2v2v2 => "2v2v2",
            Self::Ffa6 => "6er FFA",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Vs1v1,
            Self::Team2v1,
            Self::Team3v1,
            Self::Team1v3,
            Self::Team2v2,
            Self::Team3v3,
            Self::Ffa3,
            Self::Ffa4,
            Self::Team2v2v2,
            Self::Ffa6,
        ]
    }
}

pub const AI_TACTIC_OPTIONS: &[&str] = &[
    "Zufällig",
    "Ausgewogen",
    "Panzerkeil",
    "Jäger & Hinterhalt",
    "Luftsturm & Feuer",
];

#[derive(Clone, Debug)]
pub struct SkirmishSetup {
    pub player_nation: NationId,
    pub enemy_nation: NationId,
    pub era: Era,
    pub scale: BattleScale,
    pub seed: u64,
    pub preset: LightingPreset,
    pub mission_mode: MissionMode,
    pub biome: Biome,
    pub map_type: MapType,
    pub map_size: MapSizePreset,
    pub weather_pref: WeatherPreference,
    pub ai_difficulty: AiDifficulty,
    pub roster: TeamRoster,
    pub roster_name: String,
    pub roster_customized: bool,
    pub sp_slots: Vec<PlayerSlotConfig>,
    pub sp_rules_customized: bool,
    pub enable_bp_economy: bool,
    pub starting_cp: f32,
    pub cp_income_mult: f32,
    pub ai_start_cp_bonus: f32,
    pub fog_of_war: bool,
    pub vp_limit: f32,
    pub match_duration_min: u16,
    pub tech_unlocked_start: u8,
}

impl SkirmishSetup {
    pub fn default_sp_slots(
        player_nation: NationId,
        enemy_nation: NationId,
        ai_difficulty: AiDifficulty,
    ) -> Vec<PlayerSlotConfig> {
        let all_n = NationId::all();
        let mut slots = Vec::with_capacity(MAX_PLAYERS);
        for i in 0..MAX_PLAYERS {
            let nat = match i {
                0 => player_nation,
                1 => enemy_nation,
                _ => all_n[i % NationId::COUNT],
            };
            let team = if i == 0 { 0 } else { 1 };
            let mut s = PlayerSlotConfig::empty(PlayerId(i as u8), nat, team);
            s.color = player_color(PlayerId(i as u8));
            if i == 0 {
                s.active = true;
                s.is_ai = false;
                s.name = "Spieler".to_string();
                s.ready = true;
                s.roster_name = "Ausgewogen".to_string();
            } else {
                s.active = i == 1;
                s.is_ai = true;
                s.ai_difficulty = ai_difficulty;
                s.name = format!("KI {}", i + 1);
                s.ready = true;
                s.roster_name = "Zufällig".to_string();
            }
            slots.push(s);
        }
        slots
    }

    pub fn ensure_sp_slots(&mut self) {
        if self.sp_slots.len() != MAX_PLAYERS {
            self.sp_slots =
                Self::default_sp_slots(self.player_nation, self.enemy_nation, self.ai_difficulty);
        }
    }

    pub fn apply_quick_sp_setup(&mut self, kind: QuickSpSetup) {
        self.ensure_sp_slots();
        let (active_n, teams): (usize, [u8; MAX_PLAYERS]) = match kind {
            QuickSpSetup::Vs1v1 => (2, [0, 1, 1, 1, 1, 1]),
            QuickSpSetup::Team2v1 => (3, [0, 0, 1, 1, 1, 1]),
            QuickSpSetup::Team3v1 => (4, [0, 0, 0, 1, 1, 1]),
            QuickSpSetup::Team1v3 => (4, [0, 1, 1, 1, 1, 1]),
            QuickSpSetup::Team2v2 => (4, [0, 0, 1, 1, 1, 1]),
            QuickSpSetup::Team3v3 => (6, [0, 0, 0, 1, 1, 1]),
            QuickSpSetup::Ffa3 => (3, [0, 1, 2, 3, 4, 5]),
            QuickSpSetup::Ffa4 => (4, [0, 1, 2, 3, 4, 5]),
            QuickSpSetup::Team2v2v2 => (6, [0, 0, 1, 1, 2, 2]),
            QuickSpSetup::Ffa6 => (6, [0, 1, 2, 3, 4, 5]),
        };
        let rivals: Vec<NationId> = NationId::all()
            .iter()
            .copied()
            .filter(|&n| n != self.player_nation)
            .collect();
        let mut ally_i = 0usize;
        let mut foe_i = 0usize;
        for i in 0..MAX_PLAYERS {
            let slot = &mut self.sp_slots[i];
            slot.active = i < active_n;
            slot.team = teams[i];
            slot.is_ai = i > 0;
            slot.ready = true;
            if i == 0 {
                slot.nation = self.player_nation;
                slot.name = "Spieler".to_string();
            } else {
                slot.name = format!("KI {}", i + 1);
                slot.ai_difficulty = self.ai_difficulty;
                slot.roster_name = "Zufällig".to_string();
                if matches!(kind, QuickSpSetup::Vs1v1) && i == 1 {
                    slot.nation = self.enemy_nation;
                } else if slot.team == teams[0] {
                    slot.nation = rivals[ally_i % rivals.len()];
                    ally_i += 1;
                } else {
                    slot.nation = rivals[foe_i % rivals.len()];
                    foe_i += 1;
                }
            }
        }
        if matches!(kind, QuickSpSetup::Vs1v1) {
            self.enemy_nation = self.sp_slots[1].nation;
        }
    }

    pub fn active_slot_count(&self) -> usize {
        self.sp_slots.iter().filter(|s| s.active).count()
    }

    pub fn distinct_team_count(&self) -> usize {
        let mut teams: Vec<u8> = self
            .sp_slots
            .iter()
            .filter(|s| s.active)
            .map(|s| s.team)
            .collect();
        teams.sort_unstable();
        teams.dedup();
        teams.len()
    }

    pub fn format_summary_de(&self) -> String {
        let mut counts: std::collections::BTreeMap<u8, usize> = std::collections::BTreeMap::new();
        for s in self.sp_slots.iter().filter(|s| s.active) {
            *counts.entry(s.team).or_insert(0) += 1;
        }
        if counts.is_empty() {
            return "0 Spieler".to_string();
        }
        let parts: Vec<String> = counts.values().map(|c| c.to_string()).collect();
        let ffa = counts.len() >= 3 && counts.values().all(|&c| c == 1);
        if ffa {
            format!("{} FFA", parts.join("v"))
        } else {
            parts.join("v")
        }
    }

    pub fn team_composition_de(&self) -> String {
        let mut by_team: std::collections::BTreeMap<u8, Vec<&'static str>> =
            std::collections::BTreeMap::new();
        for s in self.sp_slots.iter().filter(|s| s.active) {
            by_team.entry(s.team).or_default().push(s.nation.short_code());
        }
        by_team
            .values()
            .map(|nats| nats.join("+"))
            .collect::<Vec<_>>()
            .join("  vs  ")
    }

    pub fn uses_multi_slot_engine(&self) -> bool {
        self.active_slot_count() > 2
            || self.sp_rules_customized
            || self.sp_slots.first().is_some_and(|s| s.team != 0)
            || self
                .sp_slots
                .iter()
                .skip(1)
                .any(|s| s.active && (s.team != 1 || s.roster_name != "Zufällig"))
    }

    /// Returns `Some(diff)` if all active AI slots share the same difficulty,
    /// or `None` when individual slots have mixed difficulties.
    pub fn uniform_active_ai_difficulty(&self) -> Option<AiDifficulty> {
        let mut iter = self.sp_slots.iter().filter(|s| s.active && s.is_ai);
        let Some(first) = iter.next() else {
            return Some(self.ai_difficulty);
        };
        let d = first.ai_difficulty;
        if iter.all(|s| s.ai_difficulty == d) {
            Some(d)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScreenBadgeHit {
    pub unit_id: UnitId,
    pub rect: egui::Rect,
    pub nation: NationId,
    pub owner: PlayerId,
}

#[derive(Clone, Debug)]
pub enum UiAction {
    StartBattle(SkirmishSetup),
    OpenMultiplayer,
    ReturnToMpLobby,
    OpenSandbox,
    OpenTeamBuilder,
    CloseTeamBuilder,
    OpenSpBattleConfig,
    CloseSpBattleConfig,
    SaveTeamPreset(String),
    DeleteTeamPreset(String),
    SaveBattleLog,
    OpenBattleLogsFolder,
    ReturnToMainMenu,
    ResumeBattle,
    RestartBattle,
    QuitApp,
    SetSimSpeed(f32),
    SelectUnits(Vec<UnitId>, bool),
    FocusWorldPos([f32; 2]),
    SetCommandMode(CommandMode),
    TriggerPopSmoke,
    TriggerUnloadOrDismount,
    TriggerStop,
    TriggerUnitLos,
    ToggleContours,
    TogglePassability,
    SetLighting(LightingPreset),
    RandomizeSeed,
    EnterDirectControl(UnitId),
    ExitDirectControl,
    SkipPrepTime,
    ToggleHqPanel,
    BuyUpgrade(TechUpgradeId),
    RequisitionUnit(String),
    StartAirStrikeMode(String),
    AssignTaskforce { slot: usize, stance: CommanderStance },
    SetTaskforceStance(TaskforceId, CommanderStance),
    SetTaskforceZone(TaskforceId, CaptureZoneId),
    RemoveUnitFromTaskforce(UnitId),
    AutoOrganizeTaskforces,
    AssignUnassignedToTaskforces,
    DisbandAllTaskforces,
    DisbandTaskforce(TaskforceId),
    SelectTaskforce(TaskforceId),
    CycleFireRule,
    SetFormation(FormationKind),
    SetJetMission(JetMission),
    StartReconDroneMode,
    SetFpsCap(u32),
    SetShadowQuality(ShadowQuality),
}

// ---------------------------------------------------------------------------
// Military-Glass Color Palette
// ---------------------------------------------------------------------------

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let af = a as u16;
    Color32::from_rgba_premultiplied(
        ((r as u16 * af + 127) / 255) as u8,
        ((g as u16 * af + 127) / 255) as u8,
        ((b as u16 * af + 127) / 255) as u8,
        a,
    )
}

const GLASS_BG: Color32 = rgba(13, 18, 24, 218);
const GLASS_BG_DEEP: Color32 = rgba(10, 14, 19, 236);
const CARD_BG: Color32 = rgba(20, 27, 35, 224);
const CARD_BG_ACTIVE: Color32 = rgba(33, 41, 48, 242);
const CARD_BG_MUTED: Color32 = rgba(15, 20, 26, 170);
const BORDER_SUBTLE: Color32 = rgba(104, 122, 138, 92);
const BORDER_STRONG: Color32 = rgba(146, 166, 184, 138);
const BRASS: Color32 = Color32::from_rgb(220, 178, 72);
const BRASS_BRIGHT: Color32 = Color32::from_rgb(245, 214, 122);
const BRASS_FILL: Color32 = rgba(204, 158, 52, 48);
const BRASS_FILL_STRONG: Color32 = rgba(204, 158, 52, 86);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 241, 246);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(172, 184, 196);
const TEXT_MUTED: Color32 = Color32::from_rgb(118, 132, 146);

const ORDER_MOVE: Color32 = Color32::from_rgb(52, 211, 153); // #34d399
const ORDER_ATTACK_MOVE: Color32 = Color32::from_rgb(245, 158, 11); // #f59e0b
const ORDER_REVERSE: Color32 = Color32::from_rgb(56, 189, 248); // #38bdf8
const ORDER_ATTACK_TARGET: Color32 = Color32::from_rgb(248, 113, 113); // #f87171
const ORDER_FIRE_POS: Color32 = Color32::from_rgb(251, 146, 60); // #fb923c
const ORDER_SMOKE: Color32 = Color32::from_rgb(148, 200, 224);
const ORDER_AIRSTRIKE: Color32 = Color32::from_rgb(255, 118, 92);
const ORDER_COMMANDER: Color32 = Color32::from_rgb(64, 214, 198);

const BADGE_GOOD: Color32 = Color32::from_rgb(74, 222, 128);
const BADGE_WARN: Color32 = Color32::from_rgb(250, 204, 21);
const BADGE_ORANGE: Color32 = Color32::from_rgb(251, 146, 60);
const BADGE_BAD: Color32 = Color32::from_rgb(248, 113, 113);

const SCRIM_COLOR: Color32 = rgba(5, 8, 12, 156);

// ---------------------------------------------------------------------------
// Public Styling & Flag Helpers
// ---------------------------------------------------------------------------

/// Draws a crisp 3-stripe horizontal national flag with subtle hairline frame.
pub fn draw_country_flag(painter: &egui::Painter, rect: egui::Rect, colors: [[f32; 3]; 3]) {
    let sh = rect.height() / 3.0;
    for (i, fc) in colors.iter().enumerate() {
        let top = rect.top() + i as f32 * sh;
        let bottom = if i == 2 {
            rect.bottom()
        } else {
            rect.top() + (i + 1) as f32 * sh
        };
        let stripe = Rect::from_min_max(Pos2::new(rect.left(), top), Pos2::new(rect.right(), bottom));
        painter.rect_filled(stripe, CornerRadius::ZERO, color_from_rgb01(*fc));
    }
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 255, 255, 68)),
        StrokeKind::Inside,
    );
}

/// Draws an authentic national vector flag supporting horizontal/vertical tricolors,
/// the Chinese five-star banner, and the Union Jack. Strictly no NATO APP-6 symbols.
pub fn draw_country_flag_styled(
    painter: &egui::Painter,
    rect: egui::Rect,
    badge: &CountryBadgeStyle,
) {
    match badge.flag_pattern {
        FlagPattern::HorizontalTricolor => {
            draw_country_flag(painter, rect, badge.flag_colors);
            return;
        }
        FlagPattern::VerticalTricolor => {
            let sw = rect.width() / 3.0;
            for (i, fc) in badge.flag_colors.iter().enumerate() {
                let left = rect.left() + i as f32 * sw;
                let right = if i == 2 {
                    rect.right()
                } else {
                    rect.left() + (i + 1) as f32 * sw
                };
                let stripe =
                    Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(right, rect.bottom()));
                painter.rect_filled(stripe, CornerRadius::ZERO, color_from_rgb01(*fc));
            }
        }
        FlagPattern::ChinaFiveStars => {
            let red = color_from_rgb01(badge.flag_colors[0]);
            let gold = color_from_rgb01(badge.flag_colors[1]);
            painter.rect_filled(rect, CornerRadius::ZERO, red);
            let w = rect.width();
            let h = rect.height();
            let cx = rect.left() + w * 0.22;
            let cy = rect.top() + h * 0.34;
            painter.circle_filled(Pos2::new(cx, cy), (h * 0.16).max(1.4), gold);
            for (ox, oy) in [(0.36, 0.18), (0.41, 0.29), (0.41, 0.43), (0.36, 0.54)] {
                painter.circle_filled(
                    Pos2::new(rect.left() + w * ox, rect.top() + h * oy),
                    (h * 0.065).max(0.8),
                    gold,
                );
            }
        }
        FlagPattern::UnionJack => {
            let navy = color_from_rgb01(badge.flag_colors[0]);
            let white = color_from_rgb01(badge.flag_colors[1]);
            let red = color_from_rgb01(badge.flag_colors[2]);
            painter.rect_filled(rect, CornerRadius::ZERO, navy);
            let cp = painter.with_clip_rect(rect);
            let tl = rect.left_top();
            let tr = rect.right_top();
            let bl = rect.left_bottom();
            let br = rect.right_bottom();
            let h = rect.height();
            let w = rect.width();
            cp.line_segment([tl, br], Stroke::new((h * 0.24).max(1.8), white));
            cp.line_segment([tr, bl], Stroke::new((h * 0.24).max(1.8), white));
            cp.line_segment([tl, br], Stroke::new((h * 0.11).max(0.9), red));
            cp.line_segment([tr, bl], Stroke::new((h * 0.11).max(0.9), red));
            let mid_x = rect.center().x;
            let mid_y = rect.center().y;
            let wh_v = (w * 0.24).max(2.6);
            let wh_h = (h * 0.30).max(2.6);
            cp.rect_filled(
                Rect::from_center_size(Pos2::new(mid_x, mid_y), vec2(wh_v, h)),
                CornerRadius::ZERO,
                white,
            );
            cp.rect_filled(
                Rect::from_center_size(Pos2::new(mid_x, mid_y), vec2(w, wh_h)),
                CornerRadius::ZERO,
                white,
            );
            let rd_v = (w * 0.13).max(1.4);
            let rd_h = (h * 0.17).max(1.4);
            cp.rect_filled(
                Rect::from_center_size(Pos2::new(mid_x, mid_y), vec2(rd_v, h)),
                CornerRadius::ZERO,
                red,
            );
            cp.rect_filled(
                Rect::from_center_size(Pos2::new(mid_x, mid_y), vec2(w, rd_h)),
                CornerRadius::ZERO,
                red,
            );
        }
    }
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 255, 255, 68)),
        StrokeKind::Inside,
    );
}

/// Applies the cohesive dark gunmetal-slate military-glass theme across egui.
pub fn apply_tactical_theme(ctx: &Context) {
    ctx.global_style_mut(|style| {
        let mut v = egui::Visuals::dark();
        v.dark_mode = true;
        v.override_text_color = None;
        v.weak_text_alpha = 0.68;
        v.panel_fill = GLASS_BG;
        v.window_fill = GLASS_BG;
        v.faint_bg_color = Color32::from_rgba_unmultiplied(255, 255, 255, 10);
        v.extreme_bg_color = Color32::from_rgba_unmultiplied(8, 11, 15, 238);
        v.text_edit_bg_color = Some(Color32::from_rgba_unmultiplied(10, 14, 19, 240));
        v.window_corner_radius = CornerRadius::same(6);
        v.menu_corner_radius = CornerRadius::same(5);
        v.window_stroke = Stroke::new(1.0, BORDER_SUBTLE);
        v.window_shadow = Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 130),
        };
        v.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
        };
        v.warn_fg_color = ORDER_ATTACK_MOVE;
        v.error_fg_color = ORDER_ATTACK_TARGET;
        v.hyperlink_color = BRASS_BRIGHT;

        v.selection.bg_fill = Color32::from_rgba_unmultiplied(204, 158, 52, 92);
        v.selection.stroke = Stroke::new(1.0, BRASS);

        v.widgets.noninteractive.bg_fill = GLASS_BG;
        v.widgets.noninteractive.weak_bg_fill = Color32::from_rgba_unmultiplied(20, 26, 33, 210);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
        v.widgets.noninteractive.corner_radius = CornerRadius::same(4);

        v.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(26, 34, 44, 220);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(26, 34, 44, 212);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
        v.widgets.inactive.corner_radius = CornerRadius::same(4);

        v.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(40, 50, 62, 240);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgba_unmultiplied(40, 50, 62, 232);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, BRASS);
        v.widgets.hovered.fg_stroke = Stroke::new(1.2, Color32::WHITE);
        v.widgets.hovered.corner_radius = CornerRadius::same(4);

        v.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(54, 46, 26, 245);
        v.widgets.active.weak_bg_fill = Color32::from_rgba_unmultiplied(68, 56, 28, 240);
        v.widgets.active.bg_stroke = Stroke::new(1.2, BRASS_BRIGHT);
        v.widgets.active.fg_stroke = Stroke::new(1.4, Color32::WHITE);
        v.widgets.active.corner_radius = CornerRadius::same(4);

        v.widgets.open.bg_fill = CARD_BG_ACTIVE;
        v.widgets.open.weak_bg_fill = CARD_BG_ACTIVE;
        v.widgets.open.bg_stroke = Stroke::new(1.0, BRASS);
        v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
        v.widgets.open.corner_radius = CornerRadius::same(4);

        style.visuals = v;
        style.spacing.item_spacing = vec2(6.0, 5.0);
        style.spacing.button_padding = vec2(9.0, 5.0);
        style.spacing.interact_size = vec2(32.0, 22.0);
    });
}

// ---------------------------------------------------------------------------
// Internal Small Helpers
// ---------------------------------------------------------------------------

#[inline]
fn color_from_rgb01(c: [f32; 3]) -> Color32 {
    Color32::from_rgb(
        (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

#[inline]
fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

#[inline]
fn get_nation_cfg<'a>(nation: NationId, nations: &'a NationCatalog) -> &'a NationConfig {
    nations.get(nation)
}

#[inline]
fn side_nation_pair(sim: &SimHudView<'_>) -> (NationId, NationId) {
    (sim.side_nations[0], sim.side_nations[1])
}

fn glass_frame(fill: Color32, stroke: Stroke, radius: u8, margin: Margin) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(margin)
        .shadow(Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 118),
        })
}

fn format_clock(secs: f32) -> String {
    let total = secs.max(0.0).floor() as u32;
    let m = total / 60;
    let s = total % 60;
    format!("{m:02}:{s:02}")
}

fn lighting_label_de(preset: LightingPreset) -> &'static str {
    match preset {
        LightingPreset::Daylight => "Tag",
        LightingPreset::GoldenHour => "Abendgold",
        LightingPreset::Overcast => "Bedeckt",
        LightingPreset::Dawn => "Morgengrauen",
    }
}

fn taskforce_color(slot_or_idx: usize) -> Color32 {
    match slot_or_idx {
        0 => Color32::from_rgb(56, 214, 196),  // Cyan (KG Alpha)
        1 => Color32::from_rgb(245, 166, 35),  // Amber (KG Bravo)
        2 => Color32::from_rgb(74, 222, 128),  // Emerald (KG Charlie)
        _ => Color32::from_rgb(167, 139, 250), // Violet (KG Delta)
    }
}

fn taskforce_slot_idx(tf: &CommanderTaskforce) -> usize {
    let lower = tf.name.to_ascii_lowercase();
    if lower.contains("alpha") {
        0
    } else if lower.contains("bravo") {
        1
    } else if lower.contains("charlie") {
        2
    } else if lower.contains("delta") {
        3
    } else {
        (tf.id.0.saturating_sub(1) as usize) % 4
    }
}

fn taskforce_short_letter(tf_id: TaskforceId) -> &'static str {
    match tf_id.0 {
        1 => "A",
        2 => "B",
        3 => "C",
        _ => "D",
    }
}

fn ai_difficulty_color(diff: AiDifficulty) -> Color32 {
    match diff {
        AiDifficulty::Easy => Color32::from_rgb(74, 222, 128),
        AiDifficulty::Medium => BRASS,
        AiDifficulty::Hard => Color32::from_rgb(245, 158, 11),
        AiDifficulty::Extreme => Color32::from_rgb(251, 113, 60),
        AiDifficulty::Hardcore => Color32::from_rgb(248, 113, 113),
    }
}

fn hud_ai_difficulty_summary(sim: &SimHudView<'_>) -> Option<(String, Color32, String)> {
    if sim.is_multiplayer && !sim.players.is_empty() {
        let ais: Vec<_> = sim.players.iter().filter(|p| p.is_ai).collect();
        if ais.is_empty() {
            return None;
        }
        let first = ais[0].ai_difficulty;
        if ais.iter().all(|p| p.ai_difficulty == first) {
            Some((
                format!("KI: {}", first.label_de()),
                ai_difficulty_color(first),
                first.desc_de().to_string(),
            ))
        } else {
            let tip = ais
                .iter()
                .map(|p| {
                    format!(
                        "{} ({}): {}",
                        p.name,
                        p.nation.short_code(),
                        p.ai_difficulty.label_de()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Some(("KI: Gemischt".to_string(), BRASS_BRIGHT, tip))
        }
    } else {
        Some((
            format!("KI: {}", sim.ai_difficulty.label_de()),
            ai_difficulty_color(sim.ai_difficulty),
            sim.ai_difficulty.desc_de().to_string(),
        ))
    }
}

fn zone_short_label(name: &str) -> &str {
    if name.contains("Markt") {
        "Markt"
    } else if name.contains("Brücke") {
        "Brücke"
    } else if name.contains("Höhe") {
        "Höhe"
    } else {
        name
    }
}

fn taskforce_centroid(tf: &CommanderTaskforce, units: &[SimUnit]) -> Option<[f32; 2]> {
    let mut sx = 0.0f32;
    let mut sz = 0.0f32;
    let mut n = 0usize;
    for id in &tf.unit_ids {
        if let Some(u) = find_unit(units, *id)
            && u.alive
            && !u.is_embarked()
        {
            sx += u.pos[0];
            sz += u.pos[2];
            n += 1;
        }
    }
    if n > 0 {
        Some([sx / n as f32, sz / n as f32])
    } else {
        None
    }
}

fn role_color(role: UnitRole) -> Color32 {
    match role {
        UnitRole::MainBattleTank => Color32::from_rgb(228, 178, 72),
        UnitRole::InfantryFightingVehicle => Color32::from_rgb(98, 174, 228),
        UnitRole::LineInfantry => Color32::from_rgb(112, 198, 128),
        UnitRole::AtgmTeam => Color32::from_rgb(240, 126, 98),
        UnitRole::Recon => Color32::from_rgb(68, 212, 196),
        UnitRole::SelfPropelledArtillery => Color32::from_rgb(246, 148, 66),
        UnitRole::AirDefense => Color32::from_rgb(186, 148, 240),
        UnitRole::Logistics => Color32::from_rgb(172, 184, 196),
        UnitRole::BridgeLayer => Color32::from_rgb(198, 176, 86),
        UnitRole::CommandVehicle => Color32::from_rgb(248, 214, 108),
        UnitRole::AttackHelicopter => Color32::from_rgb(56, 204, 180),
        UnitRole::TransportHelicopter => Color32::from_rgb(76, 198, 214),
        UnitRole::StrikeAircraft => Color32::from_rgb(132, 168, 252),
        UnitRole::InterceptorAircraft => Color32::from_rgb(96, 186, 255),
    }
}

fn biome_short_de(biome: Biome) -> &'static str {
    match biome {
        Biome::CentralEuropeSummer => "Mitteleuropa\n(Sommer)",
        Biome::EasternSteppeAutumn => "Osteuropa\n(Herbst-Steppe)",
        Biome::AlpineWinter => "Alpenvorland\n(Winter)",
    }
}

fn compact_unit_name(name: &str) -> String {
    let trimmed = name
        .replace("Spähwagen ", "")
        .replace("Flakpanzer ", "")
        .replace("Eurocopter ", "")
        .replace(" Nachschub", "")
        .replace("1A2", "")
        .replace(" UHT", "")
        .replace("IDS", "")
        .replace("Frogfoot", "")
        .replace("Alligator", "")
        .replace(" 6×6", "");
    trimmed.trim().to_string()
}

fn tech_tier_label_de(tier: u8) -> &'static str {
    match tier {
        0 => "Stufe I",
        1 => "Stufe II",
        _ => "Stufe III",
    }
}

fn can_afford_any_upgrade(sim: &SimHudView<'_>) -> bool {
    TechUpgradeId::all().iter().copied().any(|id| {
        !sim.tech_player.has(id)
            && !sim.tech_player.is_blocked_by_sibling(id)
            && id.prereq().is_none_or(|p| sim.tech_player.has(p))
            && sim.cp_player >= id.cost_cp() as f32
    })
}

fn draw_diamond(painter: &Painter, center: Pos2, radius: f32, fill: Color32, stroke: Stroke) {
    let pts = vec![
        Pos2::new(center.x, center.y - radius),
        Pos2::new(center.x + radius * 0.9, center.y),
        Pos2::new(center.x, center.y + radius),
        Pos2::new(center.x - radius * 0.9, center.y),
    ];
    painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
}

fn draw_dir_triangle(
    painter: &Painter,
    center: Pos2,
    yaw: f32,
    radius: f32,
    fill: Color32,
    stroke: Stroke,
) {
    // Local +Z faces (sin(yaw), cos(yaw)) on minimap where +X is east (right) and +Z is south (down).
    let fx = yaw.sin();
    let fz = yaw.cos();
    let rx = fz;
    let rz = -fx;
    let tip = Pos2::new(center.x + fx * radius * 1.25, center.y + fz * radius * 1.25);
    let left = Pos2::new(
        center.x - fx * radius * 0.85 - rx * radius * 0.9,
        center.y - fz * radius * 0.85 - rz * radius * 0.9,
    );
    let right = Pos2::new(
        center.x - fx * radius * 0.85 + rx * radius * 0.9,
        center.y - fz * radius * 0.85 + rz * radius * 0.9,
    );
    painter.add(egui::Shape::convex_polygon(vec![tip, right, left], fill, stroke));
}

fn hp_color(frac: f32) -> Color32 {
    if frac >= 0.60 {
        BADGE_GOOD
    } else if frac >= 0.30 {
        BADGE_WARN
    } else {
        BADGE_BAD
    }
}

fn morale_color(state: MoraleState) -> Color32 {
    match state {
        MoraleState::Steady => BADGE_GOOD,
        MoraleState::Shaken => BADGE_WARN,
        MoraleState::Pinned => BADGE_ORANGE,
        MoraleState::Panicked => BADGE_BAD,
    }
}

fn draw_bar(painter: &Painter, rect: Rect, frac: f32, fg: Color32, bg: Color32) {
    painter.rect_filled(rect, CornerRadius::same(1), bg);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.005 {
        let fill = Rect::from_min_max(
            rect.min,
            Pos2::new(rect.left() + rect.width() * f, rect.bottom()),
        );
        painter.rect_filled(fill, CornerRadius::same(1), fg);
    }
}

fn draw_play_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.42;
    let hh = size * 0.50;
    let pts = vec![
        Pos2::new(center.x - hw * 0.7, center.y - hh),
        Pos2::new(center.x + hw * 1.15, center.y),
        Pos2::new(center.x - hw * 0.7, center.y + hh),
    ];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn draw_pause_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let bar_w = (size * 0.24).max(2.0);
    let gap = (size * 0.20).max(1.8);
    let hh = size * 0.46;
    let left_bar = Rect::from_min_max(
        Pos2::new(center.x - gap * 0.5 - bar_w, center.y - hh),
        Pos2::new(center.x - gap * 0.5, center.y + hh),
    );
    let right_bar = Rect::from_min_max(
        Pos2::new(center.x + gap * 0.5, center.y - hh),
        Pos2::new(center.x + gap * 0.5 + bar_w, center.y + hh),
    );
    painter.rect_filled(left_bar, CornerRadius::same(1), color);
    painter.rect_filled(right_bar, CornerRadius::same(1), color);
}

fn draw_dashed_segment(
    painter: &Painter,
    a: Pos2,
    b: Pos2,
    dash: f32,
    gap: f32,
    stroke: Stroke,
) {
    let delta = b - a;
    let len = delta.length();
    if len < 1.0 {
        return;
    }
    let dir = delta / len;
    let step = dash + gap;
    let mut t = 0.0;
    while t < len {
        let end = (t + dash).min(len);
        painter.line_segment([a + dir * t, a + dir * end], stroke);
        t += step;
    }
}

fn draw_scrim(ctx: &Context, id_name: &'static str) {
    let screen = ctx.content_rect();
    egui::Area::new(Id::unique(id_name))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(rect, CornerRadius::ZERO, SCRIM_COLOR);
        });
}

// ---------------------------------------------------------------------------
// World-Space Projection Helpers
// ---------------------------------------------------------------------------

fn project_world(pos: [f32; 3], view_proj: Mat4, viewport: Rect) -> Option<Pos2> {
    let clip = view_proj * Vec4::new(pos[0], pos[1], pos[2], 1.0);
    if clip.w <= 0.1 {
        return None;
    }
    let inv_w = 1.0 / clip.w;
    let nx = clip.x * inv_w;
    let ny = clip.y * inv_w;
    let nz = clip.z * inv_w;
    if !nx.is_finite()
        || !ny.is_finite()
        || !nz.is_finite()
        || nx < -1.15
        || nx > 1.15
        || ny < -1.15
        || ny > 1.15
        || nz < -0.05
        || nz > 1.05
    {
        return None;
    }
    let sx = viewport.left() + (nx * 0.5 + 0.5) * viewport.width();
    let sy = viewport.top() + (0.5 - ny * 0.5) * viewport.height();
    Some(Pos2::new(sx, sy))
}

fn clip_to_screen(clip: Vec4, viewport: Rect) -> Pos2 {
    let inv_w = 1.0 / clip.w;
    let nx = clip.x * inv_w;
    let ny = clip.y * inv_w;
    Pos2::new(
        viewport.left() + (nx * 0.5 + 0.5) * viewport.width(),
        viewport.top() + (0.5 - ny * 0.5) * viewport.height(),
    )
}

fn project_segment(a: [f32; 3], b: [f32; 3], view_proj: Mat4, viewport: Rect) -> Option<(Pos2, Pos2)> {
    const NEAR_W: f32 = 0.15;
    let mut ca = view_proj * Vec4::new(a[0], a[1], a[2], 1.0);
    let mut cb = view_proj * Vec4::new(b[0], b[1], b[2], 1.0);
    if ca.w < NEAR_W && cb.w < NEAR_W {
        return None;
    }
    if ca.w < NEAR_W {
        let t = (NEAR_W - ca.w) / (cb.w - ca.w);
        ca = ca + (cb - ca) * t;
    } else if cb.w < NEAR_W {
        let t = (NEAR_W - cb.w) / (ca.w - cb.w);
        cb = cb + (ca - cb) * t;
    }
    let pa = clip_to_screen(ca, viewport);
    let pb = clip_to_screen(cb, viewport);
    if !pa.is_finite() || !pb.is_finite() {
        return None;
    }
    Some((pa, pb))
}

fn draw_world_circle(
    painter: &Painter,
    center_xz: [f32; 2],
    y: f32,
    radius_m: f32,
    segments: usize,
    view_proj: Mat4,
    viewport: Rect,
    stroke: Stroke,
) {
    let r = radius_m.max(2.0);
    let tau = std::f32::consts::TAU;
    for i in 0..segments {
        let a0 = (i as f32 / segments as f32) * tau;
        let a1 = ((i + 1) as f32 / segments as f32) * tau;
        let p0 = [center_xz[0] + a0.cos() * r, y, center_xz[1] + a0.sin() * r];
        let p1 = [center_xz[0] + a1.cos() * r, y, center_xz[1] + a1.sin() * r];
        if let Some((sa, sb)) = project_segment(p0, p1, view_proj, viewport) {
            painter.line_segment([sa, sb], stroke);
        }
    }
}

fn estimate_zone_y(zone: &CaptureZone, units: &[SimUnit]) -> f32 {
    let near_r2 = (zone.radius_m * 1.9).powi(2);
    let mut sum = 0.0f32;
    let mut count = 0u32;
    let mut nearest_d2 = f32::INFINITY;
    let mut nearest_y = 14.0f32;

    for u in units {
        if !u.alive {
            continue;
        }
        let dx = u.pos[0] - zone.center[0];
        let dz = u.pos[2] - zone.center[1];
        let d2 = dx * dx + dz * dz;
        if d2 < nearest_d2 {
            nearest_d2 = d2;
            nearest_y = u.pos[1];
        }
        if d2 <= near_r2 {
            sum += u.pos[1];
            count += 1;
        }
    }
    if count > 0 {
        sum / count as f32
    } else if nearest_d2.is_finite() {
        nearest_y
    } else {
        14.0
    }
}

fn find_unit(units: &[SimUnit], id: UnitId) -> Option<&SimUnit> {
    units.iter().find(|u| u.id == id)
}

// ---------------------------------------------------------------------------
// 1. Live 3D Main Menu
// ---------------------------------------------------------------------------

pub fn build_main_menu(
    ctx: &Context,
    setup: &mut SkirmishSetup,
    nations: &NationCatalog,
    custom_presets: &[TeamPreset],
    team_builder_open: bool,
    sp_config_open: bool,
) -> Vec<UiAction> {
    let mut actions = Vec::new();
    let screen = ctx.content_rect();
    let panel_w = 880.0_f32.min((screen.width() - 48.0).max(380.0));
    let max_menu_h = (screen.height() - 40.0).max(360.0);

    // Calm full-screen atmospheric vignette letting the live 3D map breathe behind the centered card.
    let bg_painter = ctx.layer_painter(LayerId::background());
    bg_painter.rect_filled(
        screen,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(6, 10, 14, 112),
    );

    egui::Area::new(Id::unique("warsim_main_menu"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                Color32::from_rgba_unmultiplied(12, 16, 22, 238),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(164, 178, 192, 64)),
                10,
                Margin::symmetric(24, 18),
            )
            .show(ui, |ui| {
                ui.set_width(panel_w);

                ScrollArea::vertical()
                    .id_salt("warsim_main_menu_scroll")
                    .max_height(max_menu_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // Centered, calm editorial header.
                        ui.vertical_centered(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(
                                RichText::new("WARSIM")
                                    .font(FontId::proportional(28.0))
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Taktisches Gefechtsfeld  ·  v{}",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .font(FontId::proportional(11.5))
                                .color(TEXT_SECONDARY),
                            );
                        });

                        ui.add_space(6.0);
                        let rule_w = ui.available_width();
                        let (rule_rect, _) = ui.allocate_exact_size(vec2(rule_w, 1.0), Sense::hover());
                        ui.painter().rect_filled(
                            rule_rect,
                            CornerRadius::ZERO,
                            Color32::from_rgba_unmultiplied(208, 172, 82, 92),
                        );
                        ui.add_space(10.0);

                        let col_gap = 20.0;
                        let col_w = (panel_w - col_gap - 6.0) * 0.5;
                        let inner_w = col_w;

                        let cur_cfg = get_nation_cfg(setup.player_nation, nations);
                        let budget = budget_for_team(setup.scale, setup.mission_mode);
                        let cost = setup.roster.total_cost(cur_cfg);
                        let combat_n = setup.roster.combat_unit_count(cur_cfg);
                        let over_budget = cost > budget;
                        let slots_valid =
                            setup.active_slot_count() >= 2 && setup.distinct_team_count() >= 2;
                        let team_valid = !over_budget && combat_n > 0 && slots_valid;

                        // Balanced 2-column configuration layout.
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = col_gap;

                            // LEFT COLUMN: Forces, Mission Mode, AI Difficulty, Era.
                            ui.vertical(|ui| {
                                ui.set_width(col_w);

                                ui.label(
                                    RichText::new("EIGENE NATION")
                                        .font(FontId::proportional(10.0))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                let tile_gap = 4.0;
                                let all_nats = NationId::all();
                                let tile_w = (col_w - tile_gap * (all_nats.len() as f32 - 1.0))
                                    / all_nats.len() as f32;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = tile_gap;
                                    for &nat in all_nats {
                                        let cfg = nations.get(nat);
                                        let is_selected = setup.player_nation == nat;
                                        let accent = color_from_rgb01(cfg.badge.accent_color);
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(tile_w, 42.0),
                                            Sense::click(),
                                        );
                                        let p = ui.painter();
                                        p.rect(
                                            rect,
                                            CornerRadius::same(5),
                                            if is_selected {
                                                Color32::from_rgba_unmultiplied(30, 39, 50, 246)
                                            } else if resp.hovered() {
                                                CARD_BG_ACTIVE
                                            } else {
                                                CARD_BG
                                            },
                                            Stroke::new(
                                                if is_selected { 1.5 } else { 0.9 },
                                                if is_selected {
                                                    accent
                                                } else if resp.hovered() {
                                                    BORDER_STRONG
                                                } else {
                                                    BORDER_SUBTLE
                                                },
                                            ),
                                            StrokeKind::Inside,
                                        );
                                        let fr = Rect::from_center_size(
                                            Pos2::new(rect.center().x, rect.top() + 14.0),
                                            vec2(26.0, 16.0),
                                        );
                                        draw_country_flag_styled(p, fr, &cfg.badge);
                                        p.text(
                                            Pos2::new(rect.center().x, rect.bottom() - 9.0),
                                            Align2::CENTER_CENTER,
                                            nat.short_code(),
                                            FontId::monospace(10.0),
                                            if is_selected { accent } else { TEXT_PRIMARY },
                                        );
                                        if resp
                                            .on_hover_text(&cfg.display_name)
                                            .clicked()
                                        {
                                            setup.player_nation = nat;
                                            if let Some(s0) = setup.sp_slots.first_mut() {
                                                s0.nation = nat;
                                            }
                                            if setup.enemy_nation == nat {
                                                let rival = nat.default_rival();
                                                setup.enemy_nation = rival;
                                                if setup.active_slot_count() == 2
                                                    && let Some(s1) = setup.sp_slots.get_mut(1)
                                                {
                                                    s1.nation = rival;
                                                }
                                            }
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                let _ = draw_nation_card(ui, cur_cfg, col_w, true);

                                ui.add_space(5.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(
                                        RichText::new("GEGNER:")
                                            .font(FontId::proportional(9.8))
                                            .strong()
                                            .color(TEXT_SECONDARY),
                                    );
                                    let rem_w = (col_w - 58.0).max(160.0);
                                    let ew = (rem_w - 4.0 * 4.0) / 5.0;
                                    for &nat in NationId::all() {
                                        let cfg = nations.get(nat);
                                        let is_enemy = setup.enemy_nation == nat;
                                        let is_same_as_player = setup.player_nation == nat;
                                        let accent = color_from_rgb01(cfg.badge.accent_color);
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(ew, 22.0),
                                            Sense::click(),
                                        );
                                        let p = ui.painter();
                                        p.rect(
                                            rect,
                                            CornerRadius::same(4),
                                            if is_enemy {
                                                with_alpha(accent, 52)
                                            } else if is_same_as_player {
                                                CARD_BG_MUTED
                                            } else {
                                                CARD_BG
                                            },
                                            Stroke::new(
                                                if is_enemy { 1.3 } else { 0.8 },
                                                if is_enemy { accent } else { BORDER_SUBTLE },
                                            ),
                                            StrokeKind::Inside,
                                        );
                                        let fr = Rect::from_min_size(
                                            Pos2::new(rect.left() + 5.0, rect.center().y - 5.0),
                                            vec2(15.0, 10.0),
                                        );
                                        draw_country_flag_styled(p, fr, &cfg.badge);
                                        p.text(
                                            Pos2::new(fr.right() + 4.0, rect.center().y),
                                            Align2::LEFT_CENTER,
                                            nat.short_code(),
                                            FontId::monospace(9.4),
                                            if is_enemy {
                                                accent
                                            } else if is_same_as_player {
                                                TEXT_MUTED
                                            } else {
                                                TEXT_PRIMARY
                                            },
                                        );
                                        if !is_same_as_player && resp.clicked() {
                                            setup.enemy_nation = nat;
                                            if let Some(s1) = setup.sp_slots.get_mut(1) {
                                                s1.nation = nat;
                                            }
                                        }
                                    }
                                });

                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new("SPIELMODUS")
                                        .font(FontId::proportional(10.0))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                ui.horizontal(|ui| {
                                    let modes = MissionMode::all();
                                    let gap = 4.0;
                                    let btn_w = (col_w - gap * (modes.len() as f32 - 1.0)) / modes.len() as f32;
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for mode in modes.iter().copied() {
                                        let active = setup.mission_mode == mode;
                                        let btn = egui::Button::new(
                                            RichText::new(mode.label_de())
                                                .size(11.0)
                                                .strong()
                                                .color(if active { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .min_size(vec2(btn_w, 26.0))
                                        .fill(if active { BRASS_FILL } else { CARD_BG })
                                        .stroke(Stroke::new(
                                            if active { 1.25 } else { 0.9 },
                                            if active { BRASS } else { BORDER_SUBTLE },
                                        ));
                                        if ui.add(btn).clicked() {
                                            setup.mission_mode = mode;
                                            if !setup.sp_rules_customized {
                                                setup.enable_bp_economy = mode.uses_live_economy();
                                            }
                                        }
                                    }
                                });
                                ui.label(
                                    RichText::new(setup.mission_mode.desc_de())
                                        .font(FontId::proportional(9.8))
                                        .color(TEXT_MUTED),
                                );

                                ui.add_space(8.0);
                                let uniform_diff = setup.uniform_active_ai_difficulty();
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("KI-SCHWIERIGKEIT")
                                            .font(FontId::proportional(10.0))
                                            .strong()
                                            .color(TEXT_SECONDARY),
                                    );
                                    if uniform_diff.is_none() {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(
                                                RichText::new("Gemischt (pro Slot)")
                                                    .font(FontId::proportional(9.4))
                                                    .strong()
                                                    .color(BRASS_BRIGHT),
                                            );
                                        });
                                    }
                                });
                                ui.add_space(3.0);
                                ui.horizontal(|ui| {
                                    let diffs = AiDifficulty::all();
                                    let gap = 4.0;
                                    let btn_w = (col_w - gap * (diffs.len() as f32 - 1.0)) / diffs.len() as f32;
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for diff in diffs.iter().copied() {
                                        let active = uniform_diff == Some(diff);
                                        let dcol = ai_difficulty_color(diff);
                                        let btn = egui::Button::new(
                                            RichText::new(diff.label_de())
                                                .size(10.0)
                                                .strong()
                                                .color(if active { dcol } else { TEXT_PRIMARY }),
                                        )
                                        .min_size(vec2(btn_w, 25.0))
                                        .fill(if active { with_alpha(dcol, 42) } else { CARD_BG })
                                        .stroke(Stroke::new(
                                            if active { 1.25 } else { 0.9 },
                                            if active { dcol } else { BORDER_SUBTLE },
                                        ));
                                        if ui.add(btn).on_hover_text(diff.desc_de()).clicked() {
                                            setup.ai_difficulty = diff;
                                            for slot in setup.sp_slots.iter_mut().filter(|s| s.is_ai) {
                                                slot.ai_difficulty = diff;
                                            }
                                        }
                                    }
                                });
                                if let Some(d) = uniform_diff {
                                    ui.label(
                                        RichText::new(d.desc_de())
                                            .font(FontId::proportional(9.4))
                                            .color(ai_difficulty_color(d)),
                                    );
                                } else {
                                    let breakdown = setup
                                        .sp_slots
                                        .iter()
                                        .filter(|s| s.active && s.is_ai)
                                        .map(|s| format!("P{} {}", s.id.0 + 1, s.ai_difficulty.label_de()))
                                        .collect::<Vec<_>>()
                                        .join(" · ");
                                    ui.label(
                                        RichText::new(format!(
                                            "Pro Slot: {breakdown} — Klick oben setzt alle KIs"
                                        ))
                                        .font(FontId::proportional(9.2))
                                        .color(BRASS_BRIGHT),
                                    );
                                }

                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("EPOCHE")
                                        .font(FontId::proportional(10.0))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                ui.horizontal_wrapped(|ui| {
                                    let active_btn = egui::Button::new(
                                        RichText::new("Klassisch Modern 2008–2018")
                                            .size(10.6)
                                            .strong()
                                            .color(if setup.era == Era::ClassicModern {
                                                BRASS_BRIGHT
                                            } else {
                                                TEXT_PRIMARY
                                            }),
                                    )
                                    .fill(if setup.era == Era::ClassicModern {
                                        BRASS_FILL
                                    } else {
                                        CARD_BG
                                    })
                                    .stroke(Stroke::new(
                                        if setup.era == Era::ClassicModern { 1.2 } else { 0.9 },
                                        if setup.era == Era::ClassicModern {
                                            BRASS
                                        } else {
                                            BORDER_SUBTLE
                                        },
                                    ));
                                    if ui.add(active_btn).clicked() {
                                        setup.era = Era::ClassicModern;
                                    }
                                    for label in ["Kalter Krieg", "Hypermodern"] {
                                        draw_coming_soon_pill(ui, label);
                                    }
                                });
                            });

                            // RIGHT COLUMN: Biome, Map Type, Size/Scale, Seed, Lighting, Weather.
                            ui.vertical(|ui| {
                                ui.set_width(col_w);

                                ui.label(
                                    RichText::new("BIOM")
                                        .font(FontId::proportional(10.0))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                ui.horizontal(|ui| {
                                    let biomes = Biome::all();
                                    let gap = 5.0;
                                    let btn_w = (inner_w - gap * (biomes.len() as f32 - 1.0)) / biomes.len() as f32;
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for biome in biomes.iter().copied() {
                                        let active = setup.biome == biome;
                                        let (br, bresp) = ui.allocate_exact_size(vec2(btn_w, 32.0), Sense::click());
                                        let bp = ui.painter();
                                        bp.rect(
                                            br,
                                            CornerRadius::same(4),
                                            if active {
                                                BRASS_FILL
                                            } else if bresp.hovered() {
                                                CARD_BG_ACTIVE
                                            } else {
                                                CARD_BG
                                            },
                                            Stroke::new(
                                                if active { 1.25 } else { 0.9 },
                                                if active {
                                                    BRASS
                                                } else if bresp.hovered() {
                                                    BORDER_STRONG
                                                } else {
                                                    BORDER_SUBTLE
                                                },
                                            ),
                                            StrokeKind::Inside,
                                        );
                                        let swatch = match biome {
                                            Biome::CentralEuropeSummer => Color32::from_rgb(76, 128, 66),
                                            Biome::EasternSteppeAutumn => Color32::from_rgb(176, 124, 58),
                                            Biome::AlpineWinter => Color32::from_rgb(196, 214, 232),
                                        };
                                        bp.rect_filled(
                                            Rect::from_min_max(
                                                Pos2::new(br.left() + 1.0, br.top() + 1.0),
                                                Pos2::new(br.left() + 5.0, br.bottom() - 1.0),
                                            ),
                                            CornerRadius { nw: 3, ne: 0, sw: 3, se: 0 },
                                            swatch,
                                        );
                                        bp.text(
                                            Pos2::new(br.center().x + 2.0, br.center().y),
                                            Align2::CENTER_CENTER,
                                            biome_short_de(biome),
                                            FontId::proportional(10.0),
                                            if active { BRASS_BRIGHT } else { TEXT_PRIMARY },
                                        );
                                        if bresp.clicked() {
                                            setup.biome = biome;
                                        }
                                    }
                                });

                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("KARTENTYP")
                                        .font(FontId::proportional(10.0))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                ui.horizontal(|ui| {
                                    let mtypes = MapType::all();
                                    let gap = 4.0;
                                    let btn_w = (inner_w - gap * (mtypes.len() as f32 - 1.0)) / mtypes.len() as f32;
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for mt in mtypes.iter().copied() {
                                        let active = setup.map_type == mt;
                                        let (mr, mresp) = ui.allocate_exact_size(vec2(btn_w, 28.0), Sense::click());
                                        let mp = ui.painter();
                                        mp.rect(
                                            mr,
                                            CornerRadius::same(4),
                                            if active {
                                                BRASS_FILL
                                            } else if mresp.hovered() {
                                                CARD_BG_ACTIVE
                                            } else {
                                                CARD_BG
                                            },
                                            Stroke::new(
                                                if active { 1.25 } else { 0.9 },
                                                if active {
                                                    BRASS
                                                } else if mresp.hovered() {
                                                    BORDER_STRONG
                                                } else {
                                                    BORDER_SUBTLE
                                                },
                                            ),
                                            StrokeKind::Inside,
                                        );
                                        mp.text(
                                            mr.center(),
                                            Align2::CENTER_CENTER,
                                            mt.short_de(),
                                            FontId::proportional(9.6),
                                            if active { BRASS_BRIGHT } else { TEXT_PRIMARY },
                                        );
                                        if mresp.clicked() {
                                            setup.map_type = mt;
                                        }
                                    }
                                });

                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let gap = 10.0;
                                    let half_w = (inner_w - gap) * 0.5;
                                    ui.spacing_mut().item_spacing.x = gap;

                                    ui.vertical(|ui| {
                                        ui.set_width(half_w);
                                        ui.label(
                                            RichText::new("KARTENGRÖSSE")
                                                .font(FontId::proportional(10.0))
                                                .strong()
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_space(2.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let bw = (half_w - 4.0) * 0.5;
                                            for (preset, short_lbl) in [
                                                (MapSizePreset::Km4, "4×4 km"),
                                                (MapSizePreset::Km6, "6×6 km\n+ Basis"),
                                            ] {
                                                let active = setup.map_size == preset;
                                                let btn = egui::Button::new(
                                                    RichText::new(short_lbl)
                                                        .size(9.8)
                                                        .strong()
                                                        .color(if active { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                                )
                                                .min_size(vec2(bw, 32.0))
                                                .fill(if active { BRASS_FILL } else { CARD_BG })
                                                .stroke(Stroke::new(
                                                    if active { 1.25 } else { 0.9 },
                                                    if active { BRASS } else { BORDER_SUBTLE },
                                                ));
                                                if ui.add(btn).on_hover_text(preset.label_de()).clicked() {
                                                    setup.map_size = preset;
                                                }
                                            }
                                        });
                                    });

                                    ui.vertical(|ui| {
                                        ui.set_width(half_w);
                                        ui.label(
                                            RichText::new("SEED")
                                                .font(FontId::proportional(10.0))
                                                .strong()
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_space(2.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let buf_id = Id::unique("warsim_menu_seed_buf");
                                            let last_id = Id::unique("warsim_menu_seed_last");
                                            let mut seed_buf = ctx
                                                .data_mut(|d| d.get_temp::<String>(buf_id))
                                                .unwrap_or_else(|| setup.seed.to_string());
                                            let last_seed = ctx
                                                .data_mut(|d| d.get_temp::<u64>(last_id))
                                                .unwrap_or(setup.seed);
                                            if last_seed != setup.seed {
                                                seed_buf = setup.seed.to_string();
                                            }

                                            let resp = ui.add(
                                                egui::TextEdit::singleline(&mut seed_buf)
                                                    .font(FontId::monospace(11.0))
                                                    .desired_width((half_w - 62.0).max(80.0))
                                                    .margin(Margin::symmetric(6, 7)),
                                            );
                                            if resp.changed() {
                                                seed_buf.retain(|ch| ch.is_ascii_digit());
                                                if let Ok(v) = seed_buf.parse::<u64>() {
                                                    setup.seed = v;
                                                }
                                            }
                                            ctx.data_mut(|d| {
                                                d.insert_temp(buf_id, seed_buf);
                                                d.insert_temp(last_id, setup.seed);
                                            });

                                            let rnd_btn = egui::Button::new(
                                                RichText::new("Zufall").size(10.2).color(TEXT_PRIMARY),
                                            )
                                            .min_size(vec2(52.0, 32.0))
                                            .fill(CARD_BG)
                                            .stroke(Stroke::new(0.9, BORDER_SUBTLE));
                                            if ui.add(rnd_btn).clicked() {
                                                actions.push(UiAction::RandomizeSeed);
                                            }
                                        });
                                    });
                                });

                                ui.add_space(7.0);
                                ui.label(
                                    RichText::new("GEFECHTSGRÖSSE & BUDGET")
                                        .font(FontId::proportional(10.0))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let scales = BattleScale::all();
                                    let bw = (inner_w - 4.0 * (scales.len() as f32 - 1.0)) / scales.len() as f32;
                                    for &sc in scales {
                                        let active = setup.scale == sc;
                                        let sc_budget = budget_for_team(sc, setup.mission_mode);
                                        let (sr, sresp) = ui.allocate_exact_size(vec2(bw, 34.0), Sense::click());
                                        let sp = ui.painter();
                                        sp.rect(
                                            sr,
                                            CornerRadius::same(4),
                                            if active {
                                                BRASS_FILL
                                            } else if sresp.hovered() {
                                                CARD_BG_ACTIVE
                                            } else {
                                                CARD_BG
                                            },
                                            Stroke::new(
                                                if active { 1.25 } else { 0.9 },
                                                if active {
                                                    BRASS
                                                } else if sresp.hovered() {
                                                    BORDER_STRONG
                                                } else {
                                                    BORDER_SUBTLE
                                                },
                                            ),
                                            StrokeKind::Inside,
                                        );
                                        sp.text(
                                            Pos2::new(sr.center().x, sr.top() + 5.5),
                                            Align2::CENTER_TOP,
                                            sc.short_de(),
                                            FontId::proportional(9.4),
                                            if active { BRASS_BRIGHT } else { TEXT_PRIMARY },
                                        );
                                        sp.text(
                                            Pos2::new(sr.center().x, sr.bottom() - 4.5),
                                            Align2::CENTER_BOTTOM,
                                            format!("{sc_budget} Pkt"),
                                            FontId::monospace(8.2),
                                            if active { BRASS_BRIGHT } else { TEXT_MUTED },
                                        );
                                        if sresp
                                            .on_hover_text(format!("{} — {} Pkt Budget", sc.label_de(), sc_budget))
                                            .clicked()
                                        {
                                            setup.scale = sc;
                                        }
                                    }
                                });

                                ui.add_space(7.0);
                                ui.label(
                                    RichText::new("BELEUCHTUNG")
                                        .font(FontId::proportional(10.0))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let presets = [
                                        LightingPreset::Daylight,
                                        LightingPreset::GoldenHour,
                                        LightingPreset::Overcast,
                                        LightingPreset::Dawn,
                                    ];
                                    let btn_w = (inner_w - 12.0) / 4.0;
                                    for p in presets {
                                        let active = setup.preset == p;
                                        let btn = egui::Button::new(
                                            RichText::new(lighting_label_de(p))
                                                .size(10.2)
                                                .strong()
                                                .color(if active { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .min_size(vec2(btn_w, 25.0))
                                        .fill(if active { BRASS_FILL } else { CARD_BG })
                                        .stroke(Stroke::new(
                                            if active { 1.2 } else { 0.9 },
                                            if active { BRASS } else { BORDER_SUBTLE },
                                        ));
                                        if ui.add(btn).clicked() && setup.preset != p {
                                            setup.preset = p;
                                            actions.push(UiAction::SetLighting(p));
                                        }
                                    }
                                });

                                ui.add_space(7.0);
                                ui.label(
                                    RichText::new("WETTER")
                                        .font(FontId::proportional(10.0))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let weathers = [
                                        (WeatherPreference::Dynamic, "Dynamisch"),
                                        (WeatherPreference::Fixed(WeatherKind::Clear), "Klar"),
                                        (WeatherPreference::Fixed(WeatherKind::DenseFog), "Nebel"),
                                        (
                                            WeatherPreference::Fixed(WeatherKind::Storm),
                                            if setup.biome == Biome::AlpineWinter { "Schnee" } else { "Sturm" },
                                        ),
                                    ];
                                    let btn_w = (inner_w - 12.0) / 4.0;
                                    for (wp, lbl) in weathers {
                                        let active = setup.weather_pref == wp;
                                        let btn = egui::Button::new(
                                            RichText::new(lbl)
                                                .size(10.2)
                                                .strong()
                                                .color(if active { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .min_size(vec2(btn_w, 24.0))
                                        .fill(if active { BRASS_FILL } else { CARD_BG })
                                        .stroke(Stroke::new(
                                            if active { 1.2 } else { 0.9 },
                                            if active { BRASS } else { BORDER_SUBTLE },
                                        ));
                                        if ui.add(btn).clicked() {
                                            setup.weather_pref = wp;
                                        }
                                    }
                                });
                            });
                        });

                        ui.add_space(10.0);

                        // Full-width Singleplayer Battle Format & AI Teams bar (1v1 .. 3v3 .. 6er FFA).
                        Frame::new()
                            .fill(CARD_BG)
                            .stroke(Stroke::new(
                                1.0,
                                if !slots_valid { BADGE_BAD } else { BORDER_SUBTLE },
                            ))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(12, 7))
                            .show(ui, |ui| {
                                let box_w = (panel_w - 30.0).max(300.0);
                                ui.set_width(box_w);
                                ui.horizontal(|ui| {
                                    ui.allocate_ui_with_layout(
                                        vec2((box_w - 156.0).max(160.0), 30.0),
                                        Layout::top_down(Align::LEFT),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                ui.label(
                                                    RichText::new(format!(
                                                        "GEFECHTSFORMAT · {}",
                                                        setup.format_summary_de()
                                                    ))
                                                    .font(FontId::proportional(10.4))
                                                    .strong()
                                                    .color(BRASS_BRIGHT),
                                                );
                                                ui.label(
                                                    RichText::new(setup.team_composition_de())
                                                        .font(FontId::monospace(9.0))
                                                        .color(TEXT_SECONDARY),
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                let cur_sum = setup.format_summary_de();
                                                for q in [
                                                    QuickSpSetup::Vs1v1,
                                                    QuickSpSetup::Team2v2,
                                                    QuickSpSetup::Team3v3,
                                                    QuickSpSetup::Team3v1,
                                                    QuickSpSetup::Team1v3,
                                                    QuickSpSetup::Ffa3,
                                                    QuickSpSetup::Ffa4,
                                                ] {
                                                    let active = cur_sum == q.label_de()
                                                        || (matches!(q, QuickSpSetup::Ffa3) && cur_sum == "1v1v1 FFA")
                                                        || (matches!(q, QuickSpSetup::Ffa4) && cur_sum == "1v1v1v1 FFA");
                                                    let qb = egui::Button::new(
                                                        RichText::new(q.label_de())
                                                            .font(FontId::monospace(8.6))
                                                            .color(if active { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                                    )
                                                    .min_size(vec2(38.0, 17.0))
                                                    .fill(if active { BRASS_FILL } else { GLASS_BG })
                                                    .stroke(Stroke::new(
                                                        0.8,
                                                        if active { BRASS } else { BORDER_SUBTLE },
                                                    ));
                                                    if ui.add(qb).clicked() {
                                                        setup.apply_quick_sp_setup(q);
                                                    }
                                                }
                                            });
                                        },
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let cfg_btn = egui::Button::new(
                                            RichText::new("Slots & Regeln…")
                                                .font(FontId::proportional(10.6))
                                                .strong()
                                                .color(BRASS_BRIGHT),
                                        )
                                        .min_size(vec2(138.0, 26.0))
                                        .fill(BRASS_FILL)
                                        .stroke(Stroke::new(1.0, BRASS));
                                        if ui.add(cfg_btn).clicked() {
                                            actions.push(UiAction::OpenSpBattleConfig);
                                        }
                                    });
                                });
                            });

                        ui.add_space(6.0);

                        // Full-width Gefechtsverband summary bar.
                        let mode_tag = if setup.mission_mode.uses_live_economy() {
                            "Start-Team + Nachschub"
                        } else {
                            "Feste Streitmacht"
                        };
                        Frame::new()
                            .fill(CARD_BG)
                            .stroke(Stroke::new(
                                1.0,
                                if !team_valid { BADGE_BAD } else { BORDER_SUBTLE },
                            ))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                let box_w = (panel_w - 30.0).max(300.0);
                                ui.set_width(box_w);
                                ui.horizontal(|ui| {
                                    ui.allocate_ui_with_layout(
                                        vec2((box_w - 156.0).max(160.0), 32.0),
                                        Layout::top_down(Align::LEFT),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(format!(
                                                    "GEFECHTSVERBAND · {} ({mode_tag})",
                                                    setup.roster_name
                                                ))
                                                .font(FontId::proportional(10.6))
                                                .strong()
                                                .color(BRASS_BRIGHT),
                                            );
                                            let cost_col = if over_budget || combat_n == 0 {
                                                BADGE_BAD
                                            } else {
                                                BADGE_GOOD
                                            };
                                            ui.label(
                                                RichText::new(format!(
                                                    "{cost} / {budget} Pkt  ·  {}",
                                                    setup.roster.role_summary_de(cur_cfg)
                                                ))
                                                .font(FontId::monospace(9.0))
                                                .color(cost_col),
                                            );
                                        },
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let tb_btn = egui::Button::new(
                                            RichText::new("Team & Presets")
                                                .font(FontId::proportional(10.8))
                                                .strong()
                                                .color(BRASS_BRIGHT),
                                        )
                                        .min_size(vec2(138.0, 28.0))
                                        .fill(BRASS_FILL_STRONG)
                                        .stroke(Stroke::new(1.0, BRASS));
                                        if ui.add(tb_btn).clicked() {
                                            actions.push(UiAction::OpenTeamBuilder);
                                        }
                                    });
                                });
                                if !team_valid {
                                    let warn = if !slots_valid {
                                        "Mindestens 2 aktive Spieler in 2 verschiedenen Teams erforderlich!"
                                    } else if combat_n == 0 {
                                        "Mindestens 1 Kampfeinheit im Team erforderlich!"
                                    } else {
                                        "Budget überschritten — bitte Team anpassen!"
                                    };
                                    ui.label(
                                        RichText::new(warn)
                                            .font(FontId::proportional(9.4))
                                            .color(BADGE_BAD),
                                    );
                                }
                            });

                        ui.add_space(12.0);

                        // Balanced CTA footer bar: Sandbox | LAN-MP | Primary Launch | Beenden.
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let side_w = 138.0;
                            let mp_w = 154.0;
                            let start_w = (panel_w - side_w * 2.0 - mp_w - 28.0).max(200.0);

                            let sb_btn = egui::Button::new(
                                RichText::new("Sandbox / Debug")
                                    .size(11.6)
                                    .color(TEXT_PRIMARY),
                            )
                            .min_size(vec2(side_w, 40.0))
                            .fill(CARD_BG)
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                            if ui.add(sb_btn).clicked() {
                                actions.push(UiAction::OpenSandbox);
                            }

                            let mp_btn = egui::Button::new(
                                RichText::new("LAN-Multiplayer")
                                    .size(11.6)
                                    .strong()
                                    .color(BRASS_BRIGHT),
                            )
                            .min_size(vec2(mp_w, 40.0))
                            .fill(BRASS_FILL)
                            .stroke(Stroke::new(1.1, BRASS));
                            if ui.add(mp_btn).clicked() {
                                actions.push(UiAction::OpenMultiplayer);
                            }

                            let (start_rect, start_resp) =
                                ui.allocate_exact_size(vec2(start_w, 40.0), Sense::click());
                            let hovered = start_resp.hovered() && team_valid;
                            let pressed = start_resp.is_pointer_button_down_on() && team_valid;
                            let fill = if !team_valid {
                                CARD_BG_MUTED
                            } else if pressed {
                                Color32::from_rgb(176, 134, 38)
                            } else if hovered {
                                Color32::from_rgb(228, 186, 76)
                            } else {
                                Color32::from_rgb(206, 162, 54)
                            };
                            let border = if !team_valid {
                                BORDER_SUBTLE
                            } else if hovered {
                                BRASS_BRIGHT
                            } else {
                                BRASS
                            };
                            let p = ui.painter();
                            p.rect(
                                start_rect,
                                CornerRadius::same(6),
                                fill,
                                Stroke::new(1.2, border),
                                StrokeKind::Inside,
                            );
                            let text_col = if team_valid {
                                Color32::from_rgb(16, 18, 22)
                            } else {
                                TEXT_MUTED
                            };
                            let galley = p.layout_no_wrap(
                                "GEFECHT STARTEN".to_string(),
                                FontId::proportional(14.5),
                                text_col,
                            );
                            let total_w = 18.0 + galley.size().x;
                            let start_x = start_rect.center().x - total_w * 0.5;
                            draw_play_icon(
                                p,
                                Pos2::new(start_x + 6.0, start_rect.center().y),
                                12.0,
                                text_col,
                            );
                            p.galley(
                                Pos2::new(start_x + 18.0, start_rect.center().y - galley.size().y * 0.5),
                                galley,
                                text_col,
                            );
                            if start_resp.clicked() && team_valid {
                                actions.push(UiAction::StartBattle(setup.clone()));
                            }

                            let q_btn = egui::Button::new(
                                RichText::new("Beenden").size(12.0).color(TEXT_SECONDARY),
                            )
                            .min_size(vec2(side_w, 40.0))
                            .fill(CARD_BG_MUTED)
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                            if ui.add(q_btn).clicked() {
                                actions.push(UiAction::QuitApp);
                            }
                        });
                    });
            });
        });

    if team_builder_open {
        draw_team_builder_modal(ctx, setup, nations, custom_presets, &mut actions);
    } else if sp_config_open {
        draw_sp_battle_config_modal(ctx, setup, nations, &mut actions);
    }

    actions
}

fn draw_sp_battle_config_modal(
    ctx: &Context,
    setup: &mut SkirmishSetup,
    nations: &NationCatalog,
    actions: &mut Vec<UiAction>,
) {
    setup.ensure_sp_slots();
    draw_scrim(ctx, "warsim_sp_cfg_scrim");
    let screen = ctx.content_rect();
    let modal_w = 960.0_f32.min((screen.width() - 32.0).max(640.0));
    let body_h = (screen.height() - 180.0).clamp(240.0, 500.0);
    let left_w = ((modal_w - 22.0) * 0.62).max(400.0);
    let right_w = (modal_w - left_w - 22.0).max(220.0);
    let slots_valid = setup.active_slot_count() >= 2 && setup.distinct_team_count() >= 2;

    egui::Area::new(Id::unique("warsim_sp_battle_cfg_modal"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.4, with_alpha(BRASS, 195)),
                8,
                Margin::symmetric(16, 12),
            )
            .show(ui, |ui| {
                ui.set_width(modal_w);

                // Header.
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("EINZELSPIELER — KI-GEFECHT KONFIGURIEREN")
                                .font(FontId::proportional(15.5))
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{}  ·  {}  ·  bis zu {} Fraktionen",
                                setup.format_summary_de(),
                                setup.team_composition_de(),
                                MAX_PLAYERS
                            ))
                            .font(FontId::monospace(9.8))
                            .color(if slots_valid { BRASS_BRIGHT } else { BADGE_BAD }),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let close_b = egui::Button::new(
                            RichText::new("Übernehmen")
                                .size(11.0)
                                .strong()
                                .color(Color32::from_rgb(16, 18, 22)),
                        )
                        .min_size(vec2(104.0, 26.0))
                        .fill(Color32::from_rgb(206, 162, 54))
                        .stroke(Stroke::new(1.0, BRASS_BRIGHT));
                        if ui.add(close_b).clicked() {
                            actions.push(UiAction::CloseSpBattleConfig);
                        }
                        let reset_b = egui::Button::new(
                            RichText::new("Standard (1v1)").size(10.2).color(TEXT_SECONDARY),
                        )
                        .min_size(vec2(100.0, 26.0))
                        .fill(CARD_BG)
                        .stroke(Stroke::new(0.9, BORDER_SUBTLE));
                        if ui.add(reset_b).clicked() {
                            setup.sp_rules_customized = false;
                            setup.enable_bp_economy = setup.mission_mode.uses_live_economy();
                            setup.starting_cp = 250.0;
                            setup.cp_income_mult = 1.0;
                            setup.ai_start_cp_bonus = 0.0;
                            setup.fog_of_war = true;
                            setup.vp_limit = 1000.0;
                            setup.match_duration_min = 20;
                            setup.tech_unlocked_start = 0;
                            setup.apply_quick_sp_setup(QuickSpSetup::Vs1v1);
                        }
                    });
                });

                ui.add_space(6.0);

                // Quick setup preset pills.
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new("SCHNELLWAHL:")
                            .font(FontId::proportional(9.4))
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    for &q in QuickSpSetup::all() {
                        let qb = egui::Button::new(
                            RichText::new(q.label_de())
                                .font(FontId::monospace(9.4))
                                .color(TEXT_PRIMARY),
                        )
                        .min_size(vec2(52.0, 21.0))
                        .fill(CARD_BG)
                        .stroke(Stroke::new(0.9, BORDER_SUBTLE));
                        if ui.add(qb).clicked() {
                            setup.apply_quick_sp_setup(q);
                        }
                    }
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;

                    // LEFT: 6 configurable slots inside ScrollArea.
                    ui.vertical(|ui| {
                        ui.set_width(left_w);
                        ui.label(
                            RichText::new("SLOTS (P1–P6 · DU + BIS ZU 5 KIs)")
                                .font(FontId::proportional(10.0))
                                .strong()
                                .color(BRASS_BRIGHT),
                        );
                        ui.add_space(3.0);
                        ScrollArea::vertical()
                            .id_salt("sp_cfg_slots_scroll")
                            .max_height(body_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                let mut new_player_nat = None;
                                for i in 0..MAX_PLAYERS {
                                    let is_player = i == 0;
                                    let slot = &mut setup.sp_slots[i];
                                    let pcol = color_from_rgb01(player_color(slot.id));
                                    Frame::new()
                                        .fill(if slot.active { CARD_BG } else { CARD_BG_MUTED })
                                        .stroke(Stroke::new(
                                            if is_player { 1.3 } else { 0.9 },
                                            if is_player {
                                                pcol
                                            } else if slot.active {
                                                with_alpha(pcol, 150)
                                            } else {
                                                BORDER_SUBTLE
                                            },
                                        ))
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(Margin::symmetric(8, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(left_w - 18.0);
                                            // Row 1: swatch + label + flag + active toggle
                                            ui.horizontal(|ui| {
                                                let (sw, _) =
                                                    ui.allocate_exact_size(vec2(4.5, 16.0), Sense::hover());
                                                ui.painter().rect_filled(sw, CornerRadius::same(1), pcol);
                                                ui.label(
                                                    RichText::new(format!("P{}", i + 1))
                                                        .font(FontId::monospace(10.2))
                                                        .strong()
                                                        .color(pcol),
                                                );
                                                let cfg = nations.get(slot.nation);
                                                let (fr, _) =
                                                    ui.allocate_exact_size(vec2(18.0, 11.0), Sense::hover());
                                                draw_country_flag_styled(ui.painter(), fr, &cfg.badge);
                                                ui.label(
                                                    RichText::new(if is_player {
                                                        "DU (Spieler)"
                                                    } else {
                                                        &slot.name
                                                    })
                                                    .font(FontId::proportional(11.0))
                                                    .strong()
                                                    .color(if slot.active { TEXT_PRIMARY } else { TEXT_MUTED }),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if is_player {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "Deck: {}",
                                                                    setup.roster_name
                                                                ))
                                                                .font(FontId::monospace(9.0))
                                                                .color(BRASS_BRIGHT),
                                                            );
                                                        } else {
                                                            let t_lbl = if slot.active { "Aktiv" } else { "Aus" };
                                                            let tb = egui::Button::new(
                                                                RichText::new(t_lbl)
                                                                    .size(9.6)
                                                                    .strong()
                                                                    .color(if slot.active {
                                                                        BADGE_GOOD
                                                                    } else {
                                                                        TEXT_MUTED
                                                                    }),
                                                            )
                                                            .min_size(vec2(48.0, 19.0))
                                                            .fill(if slot.active {
                                                                Color32::from_rgba_unmultiplied(24, 52, 34, 225)
                                                            } else {
                                                                GLASS_BG
                                                            })
                                                            .stroke(Stroke::new(
                                                                0.8,
                                                                if slot.active {
                                                                    BADGE_GOOD
                                                                } else {
                                                                    BORDER_SUBTLE
                                                                },
                                                            ));
                                                            if ui.add(tb).clicked() {
                                                                slot.active = !slot.active;
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                            if slot.active {
                                                // Row 2: Nation & Team selectors
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 3.0;
                                                    for &nat in NationId::all() {
                                                        let act = slot.nation == nat;
                                                        let nb = egui::Button::new(
                                                            RichText::new(nat.short_code())
                                                                .font(FontId::monospace(9.0))
                                                                .color(if act {
                                                                    BRASS_BRIGHT
                                                                } else {
                                                                    TEXT_SECONDARY
                                                                }),
                                                        )
                                                        .min_size(vec2(34.0, 19.0))
                                                        .fill(if act { BRASS_FILL } else { GLASS_BG })
                                                        .stroke(Stroke::new(
                                                            if act { 1.1 } else { 0.7 },
                                                            if act { BRASS } else { BORDER_SUBTLE },
                                                        ));
                                                        if ui.add(nb).clicked() {
                                                            slot.nation = nat;
                                                            if is_player {
                                                                new_player_nat = Some(nat);
                                                            }
                                                        }
                                                    }
                                                    ui.separator();
                                                    for t in 0u8..(MAX_PLAYERS as u8) {
                                                        let act = slot.team == t;
                                                        let tcol = color_from_rgb01(player_color(PlayerId(t)));
                                                        let tb = egui::Button::new(
                                                            RichText::new(format!("T{}", t + 1))
                                                                .font(FontId::monospace(8.8))
                                                                .strong()
                                                                .color(if act { tcol } else { TEXT_MUTED }),
                                                        )
                                                        .min_size(vec2(25.0, 19.0))
                                                        .fill(if act { with_alpha(tcol, 42) } else { GLASS_BG })
                                                        .stroke(Stroke::new(
                                                            if act { 1.1 } else { 0.7 },
                                                            if act { tcol } else { BORDER_SUBTLE },
                                                        ));
                                                        if ui.add(tb).clicked() {
                                                            slot.team = t;
                                                        }
                                                    }
                                                });
                                                // Row 3 (AI only): Difficulty & Tactic
                                                if !is_player {
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 3.0;
                                                        for &d in AiDifficulty::all() {
                                                            let act = slot.ai_difficulty == d;
                                                            let dcol = ai_difficulty_color(d);
                                                            let db = egui::Button::new(
                                                                RichText::new(d.label_de())
                                                                    .font(FontId::proportional(8.6))
                                                                    .color(if act { dcol } else { TEXT_MUTED }),
                                                            )
                                                            .min_size(vec2(46.0, 18.0))
                                                            .fill(if act { with_alpha(dcol, 38) } else { GLASS_BG })
                                                            .stroke(Stroke::new(
                                                                0.8,
                                                                if act { dcol } else { BORDER_SUBTLE },
                                                            ));
                                                            if ui.add(db).clicked() {
                                                                slot.ai_difficulty = d;
                                                            }
                                                        }
                                                        ui.separator();
                                                        egui::ComboBox::from_id_salt(format!(
                                                            "sp_ai_tactic_{i}"
                                                        ))
                                                        .selected_text(
                                                            RichText::new(&slot.roster_name)
                                                                .font(FontId::proportional(9.2)),
                                                        )
                                                        .width(128.0)
                                                        .show_ui(ui, |ui| {
                                                            for &tname in AI_TACTIC_OPTIONS {
                                                                ui.selectable_value(
                                                                    &mut slot.roster_name,
                                                                    tname.to_string(),
                                                                    tname,
                                                                );
                                                            }
                                                        });
                                                    });
                                                }
                                            }
                                        });
                                    ui.add_space(4.0);
                                }
                                if let Some(nat) = new_player_nat {
                                    setup.player_nation = nat;
                                }
                                if setup.active_slot_count() == 2 && setup.sp_slots[1].active {
                                    setup.enemy_nation = setup.sp_slots[1].nation;
                                }
                                if let Some(d) = setup.uniform_active_ai_difficulty() {
                                    setup.ai_difficulty = d;
                                }
                            });
                    });

                    // RIGHT: Match Rules
                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        ui.label(
                            RichText::new("GEFECHTSREGELN")
                                .font(FontId::proportional(10.0))
                                .strong()
                                .color(BRASS_BRIGHT),
                        );
                        ui.add_space(4.0);
                        Frame::new()
                            .fill(CARD_BG)
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(right_w - 20.0);
                                if ui
                                    .checkbox(&mut setup.enable_bp_economy, "BP-Ökonomie & Nachschub")
                                    .changed()
                                {
                                    setup.sp_rules_customized = true;
                                }
                                ui.add_space(4.0);
                                ui.label(RichText::new("Start-BP").size(9.6).color(TEXT_SECONDARY));
                                ui.horizontal_wrapped(|ui| {
                                    for v in [100.0f32, 250.0, 500.0, 1000.0] {
                                        let act = (setup.starting_cp - v).abs() < 1.0;
                                        let b = egui::Button::new(
                                            RichText::new(format!("{v:.0}"))
                                                .font(FontId::monospace(9.4))
                                                .color(if act { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .fill(if act { BRASS_FILL } else { GLASS_BG });
                                        if ui.add(b).clicked() {
                                            setup.starting_cp = v;
                                            setup.sp_rules_customized = true;
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(RichText::new("BP-Einkommen").size(9.6).color(TEXT_SECONDARY));
                                ui.horizontal_wrapped(|ui| {
                                    for v in [0.5f32, 1.0, 1.5, 2.0] {
                                        let act = (setup.cp_income_mult - v).abs() < 0.05;
                                        let b = egui::Button::new(
                                            RichText::new(format!("{v:.1}×"))
                                                .font(FontId::monospace(9.4))
                                                .color(if act { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .fill(if act { BRASS_FILL } else { GLASS_BG });
                                        if ui.add(b).clicked() {
                                            setup.cp_income_mult = v;
                                            setup.sp_rules_customized = true;
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("KI-Start-Bonus (optional)")
                                        .size(9.6)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    for (v, lbl) in [
                                        (0.0f32, "+0 (Fair)"),
                                        (50.0, "+50"),
                                        (100.0, "+100"),
                                        (150.0, "+150"),
                                    ] {
                                        let act = (setup.ai_start_cp_bonus - v).abs() < 1.0;
                                        let b = egui::Button::new(
                                            RichText::new(lbl)
                                                .font(FontId::monospace(9.0))
                                                .color(if act { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .fill(if act { BRASS_FILL } else { GLASS_BG });
                                        if ui.add(b).clicked() {
                                            setup.ai_start_cp_bonus = v;
                                            if v > 0.0 {
                                                setup.sp_rules_customized = true;
                                            }
                                        }
                                    }
                                });
                                ui.label(
                                    RichText::new(
                                        "Kein KI-Geldcheat: Mittel–Hardcore spielen immer mit 1,0× BP-Einkommen.",
                                    )
                                    .size(8.6)
                                    .color(TEXT_MUTED),
                                );
                                ui.add_space(6.0);
                                if ui
                                    .checkbox(&mut setup.fog_of_war, "Nebel des Krieges (Fog of War)")
                                    .changed()
                                {
                                    setup.sp_rules_customized = true;
                                }
                                ui.add_space(6.0);
                                ui.label(RichText::new("Siegpunkte-Ziel").size(9.6).color(TEXT_SECONDARY));
                                ui.horizontal_wrapped(|ui| {
                                    for v in [500.0f32, 1000.0, 1500.0, 2500.0] {
                                        let act = (setup.vp_limit - v).abs() < 1.0;
                                        let b = egui::Button::new(
                                            RichText::new(format!("{v:.0}"))
                                                .font(FontId::monospace(9.4))
                                                .color(if act { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .fill(if act { BRASS_FILL } else { GLASS_BG });
                                        if ui.add(b).clicked() {
                                            setup.vp_limit = v;
                                            setup.sp_rules_customized = true;
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(RichText::new("Matchdauer (Minuten)").size(9.6).color(TEXT_SECONDARY));
                                ui.horizontal_wrapped(|ui| {
                                    for v in [10u16, 15, 20, 30, 45] {
                                        let act = setup.match_duration_min == v;
                                        let b = egui::Button::new(
                                            RichText::new(format!("{v}m"))
                                                .font(FontId::monospace(9.4))
                                                .color(if act { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .fill(if act { BRASS_FILL } else { GLASS_BG });
                                        if ui.add(b).clicked() {
                                            setup.match_duration_min = v;
                                            setup.sp_rules_customized = true;
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(RichText::new("Start-Techstufe").size(9.6).color(TEXT_SECONDARY));
                                ui.horizontal_wrapped(|ui| {
                                    for (lvl, lbl) in [(0u8, "Stufe 1"), (1, "Stufe 2"), (2, "Stufe 3")] {
                                        let act = setup.tech_unlocked_start == lvl;
                                        let b = egui::Button::new(
                                            RichText::new(lbl)
                                                .font(FontId::proportional(9.4))
                                                .color(if act { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .fill(if act { BRASS_FILL } else { GLASS_BG });
                                        if ui.add(b).clicked() {
                                            setup.tech_unlocked_start = lvl;
                                            setup.sp_rules_customized = true;
                                        }
                                    }
                                });
                            });
                    });
                });
            });
        });
}

fn draw_team_builder_modal(
    ctx: &Context,
    setup: &mut SkirmishSetup,
    nations: &NationCatalog,
    custom_presets: &[TeamPreset],
    actions: &mut Vec<UiAction>,
) {
    draw_scrim(ctx, "warsim_team_builder_scrim");
    let cfg = get_nation_cfg(setup.player_nation, nations);
    let accent = color_from_rgb01(cfg.badge.accent_color);
    let screen = ctx.content_rect();
    let modal_w = 960.0_f32.min((screen.width() - 36.0).max(600.0));
    let body_h = (screen.height() - 196.0).max(260.0);
    let budget = budget_for_team(setup.scale, setup.mission_mode);
    let cost = setup.roster.total_cost(cfg);
    let combat_n = setup.roster.combat_unit_count(cfg);
    let over_budget = cost > budget;
    let valid = !over_budget && combat_n > 0;
    let is_fixed_mode = !setup.mission_mode.uses_live_economy();

    egui::Area::new(Id::unique("warsim_team_builder_modal"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.5, with_alpha(BRASS, 195)),
                8,
                Margin::symmetric(16, 12),
            )
            .show(ui, |ui| {
                ui.set_width(modal_w);
                ui.set_max_width(modal_w);

                // Header.
                ui.allocate_ui_with_layout(
                    vec2(modal_w, 38.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let (fr, _) = ui.allocate_exact_size(vec2(30.0, 18.0), Sense::hover());
                        draw_country_flag_styled(ui.painter(), fr, &cfg.badge);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(
                                RichText::new("GEFECHTSVERBAND ZUSAMMENSTELLEN")
                                    .font(FontId::proportional(15.5))
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            let sub = format!(
                                "{}  •  {} ({})  •  {}",
                                cfg.display_name,
                                setup.mission_mode.label_de(),
                                if is_fixed_mode { "Feste Streitmacht" } else { "Start-Team + Nachschub" },
                                setup.scale.short_de()
                            );
                            ui.label(
                                RichText::new(sub)
                                    .font(FontId::proportional(10.0))
                                    .color(accent),
                            );
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let close_btn = egui::Button::new(
                                RichText::new("Schließen [Esc]")
                                    .font(FontId::proportional(10.8))
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            )
                            .min_size(vec2(106.0, 26.0))
                            .fill(CARD_BG)
                            .stroke(Stroke::new(1.0, BORDER_STRONG));
                            if ui.add(close_btn).clicked() {
                                actions.push(UiAction::CloseTeamBuilder);
                            }

                            ui.add_space(8.0);
                            Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(30, 28, 20, 232))
                                .stroke(Stroke::new(1.0, if over_budget { BADGE_BAD } else { BRASS }))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(10, 4))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(
                                            RichText::new(format!("{cost} / {budget} Pkt"))
                                                .font(FontId::monospace(11.4))
                                                .strong()
                                                .color(if over_budget { BADGE_BAD } else { BRASS_BRIGHT }),
                                        );
                                        let (br, _) = ui.allocate_exact_size(vec2(138.0, 5.0), Sense::hover());
                                        let frac = (cost as f32 / budget.max(1) as f32).clamp(0.0, 1.0);
                                        draw_bar(
                                            ui.painter(),
                                            br,
                                            frac,
                                            if over_budget { BADGE_BAD } else { BADGE_GOOD },
                                            Color32::from_rgba_unmultiplied(38, 46, 56, 220),
                                        );
                                    });
                                });
                        });
                    },
                );

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                // Two-column body: Left (Presets, Save, Doctrines) | Right (Unit Roster).
                let left_w = 266.0;
                let col_gap = 12.0;
                let right_w = (modal_w - left_w - col_gap).max(320.0);

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = col_gap;

                    // LEFT COLUMN: Presets, Save & Doctrines.
                    ui.allocate_ui_with_layout(
                        vec2(left_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ScrollArea::vertical()
                                .id_salt("warsim_tb_left_scroll")
                                .max_height(body_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(left_w - 8.0);
                                    let lw = left_w - 10.0;

                                    ui.label(
                                        RichText::new("STANDARD-VORLAGEN")
                                            .font(FontId::proportional(9.8))
                                            .strong()
                                            .color(BRASS_BRIGHT),
                                    );
                                    ui.add_space(2.0);
                                    for pr in builtin_presets_for(cfg, setup.scale, setup.mission_mode) {
                                        let active = setup.roster_name == pr.name && !setup.roster_customized;
                                        let pcost = pr.roster.total_cost(cfg);
                                        let btn = egui::Button::new(
                                            RichText::new(format!("{}  ({} Pkt)", pr.name, pcost))
                                                .font(FontId::proportional(10.0))
                                                .strong()
                                                .color(if active { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                        )
                                        .min_size(vec2(lw, 22.0))
                                        .fill(if active { BRASS_FILL_STRONG } else { CARD_BG })
                                        .stroke(Stroke::new(
                                            if active { 1.2 } else { 0.8 },
                                            if active { BRASS } else { BORDER_SUBTLE },
                                        ));
                                        if ui.add(btn).on_hover_text(&pr.description).clicked() {
                                            setup.roster = pr.roster;
                                            setup.roster_name = pr.name;
                                            setup.roster_customized = false;
                                        }
                                    }

                                    ui.add_space(7.0);
                                    ui.label(
                                        RichText::new("GESPEICHERTE TEAMS")
                                            .font(FontId::proportional(9.8))
                                            .strong()
                                            .color(BRASS_BRIGHT),
                                    );
                                    ui.add_space(2.0);
                                    let nat_presets: Vec<&TeamPreset> = custom_presets
                                        .iter()
                                        .filter(|p| p.roster.nation == setup.player_nation)
                                        .collect();
                                    if nat_presets.is_empty() {
                                        ui.label(
                                            RichText::new("Noch keine eigenen Vorlagen gespeichert.")
                                                .font(FontId::proportional(9.2))
                                                .italics()
                                                .color(TEXT_MUTED),
                                        );
                                    } else {
                                        for pr in nat_presets {
                                            let pcost = pr.roster.total_cost(cfg);
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                let lb = egui::Button::new(
                                                    RichText::new(format!("{} ({})", pr.name, pcost))
                                                        .font(FontId::proportional(9.6))
                                                        .color(if setup.roster_name == pr.name {
                                                            ORDER_COMMANDER
                                                        } else {
                                                            TEXT_PRIMARY
                                                        }),
                                                )
                                                .min_size(vec2(lw - 26.0, 21.0))
                                                .fill(CARD_BG)
                                                .stroke(Stroke::new(0.8, BORDER_SUBTLE));
                                                if ui.add(lb).clicked() {
                                                    setup.roster = pr.roster.clone();
                                                    setup.roster_name = pr.name.clone();
                                                    setup.roster_customized = true;
                                                }
                                                let db = egui::Button::new(
                                                    RichText::new("×")
                                                        .font(FontId::monospace(10.0))
                                                        .color(BADGE_BAD),
                                                )
                                                .min_size(vec2(22.0, 21.0))
                                                .fill(CARD_BG_MUTED)
                                                .stroke(Stroke::new(0.8, with_alpha(BADGE_BAD, 110)));
                                                if ui.add(db).on_hover_text("Vorlage löschen").clicked() {
                                                    actions.push(UiAction::DeleteTeamPreset(pr.name.clone()));
                                                }
                                            });
                                        }
                                    }

                                    // Save bar.
                                    ui.add_space(4.0);
                                    let name_id = Id::unique("warsim_tb_preset_name");
                                    let mut name_buf = ctx
                                        .data_mut(|d| d.get_temp::<String>(name_id))
                                        .unwrap_or_else(|| "Mein Team".to_string());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.add(
                                            egui::TextEdit::singleline(&mut name_buf)
                                                .font(FontId::proportional(10.2))
                                                .desired_width(lw - 84.0)
                                                .margin(Margin::symmetric(6, 3)),
                                        );
                                        let trimmed = name_buf.trim().to_string();
                                        let sb = egui::Button::new(
                                            RichText::new("Speichern")
                                                .font(FontId::proportional(9.8))
                                                .strong()
                                                .color(if !trimmed.is_empty() {
                                                    Color32::from_rgb(16, 18, 22)
                                                } else {
                                                    TEXT_MUTED
                                                }),
                                        )
                                        .min_size(vec2(76.0, 22.0))
                                        .fill(if !trimmed.is_empty() {
                                            Color32::from_rgb(206, 162, 54)
                                        } else {
                                            CARD_BG_MUTED
                                        });
                                        if ui.add_enabled(!trimmed.is_empty(), sb).clicked() {
                                            actions.push(UiAction::SaveTeamPreset(trimmed));
                                        }
                                    });
                                    ctx.data_mut(|d| d.insert_temp(name_id, name_buf));

                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        let half = (lw - 4.0) * 0.5;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Auf Budget kürzen").size(9.0),
                                                )
                                                .min_size(vec2(half, 20.0)),
                                            )
                                            .clicked()
                                        {
                                            setup.roster.trim_to_budget(cfg, budget);
                                            setup.roster_customized = true;
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Leeren").size(9.0).color(BADGE_BAD),
                                                )
                                                .min_size(vec2(half, 20.0)),
                                            )
                                            .clicked()
                                        {
                                            setup.roster = TeamRoster::empty(setup.player_nation);
                                            setup.roster_name = "Eigenes Team".to_string();
                                            setup.roster_customized = true;
                                        }
                                    });

                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("START-DOKTRINEN (1 pro Stufe)")
                                            .font(FontId::proportional(9.8))
                                            .strong()
                                            .color(BRASS_BRIGHT),
                                    );
                                    if !is_fixed_mode {
                                        ui.label(
                                            RichText::new("In Eroberung/Schlacht live im HQ [Tab] erforschbar.")
                                                .font(FontId::proportional(8.8))
                                                .italics()
                                                .color(TEXT_MUTED),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("Sofort ab Gefechtsbeginn aktiv (kostenlos wählbar).")
                                                .font(FontId::proportional(8.8))
                                                .color(ORDER_COMMANDER),
                                        );
                                    }
                                    ui.add_space(3.0);
                                    let pairs = [
                                        (TechUpgradeId::DoctrineArmorAps, TechUpgradeId::DoctrineAmbushCamo),
                                        (TechUpgradeId::DoctrinePrecisionArty, TechUpgradeId::DoctrineAirDefenseNet),
                                        (TechUpgradeId::DoctrineReconDrone, TechUpgradeId::DoctrineFieldEngineers),
                                    ];
                                    for (a, b) in pairs {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let half = (lw - 4.0) * 0.5;
                                            for d_id in [a, b] {
                                                let has = setup.roster.has_doctrine(d_id);
                                                let btn = egui::Button::new(
                                                    RichText::new(d_id.short_tag_de())
                                                        .font(FontId::monospace(8.6))
                                                        .strong()
                                                        .color(if has { BADGE_GOOD } else { TEXT_SECONDARY }),
                                                )
                                                .min_size(vec2(half, 21.0))
                                                .fill(if has {
                                                    Color32::from_rgba_unmultiplied(24, 58, 36, 224)
                                                } else {
                                                    CARD_BG_MUTED
                                                })
                                                .stroke(Stroke::new(
                                                    if has { 1.1 } else { 0.8 },
                                                    if has { BADGE_GOOD } else { BORDER_SUBTLE },
                                                ));
                                                if ui
                                                    .add_enabled(is_fixed_mode, btn)
                                                    .on_hover_text(d_id.desc_de())
                                                    .clicked()
                                                {
                                                    setup.roster.toggle_doctrine(d_id);
                                                    setup.roster_customized = true;
                                                }
                                            }
                                        });
                                    }
                                });
                        },
                    );

                    // RIGHT COLUMN: Scrollable Unit Roster Builder.
                    ui.allocate_ui_with_layout(
                        vec2(right_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ScrollArea::vertical()
                                .id_salt("warsim_tb_right_scroll")
                                .max_height(body_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let rw = (right_w - 14.0).max(260.0);
                                    ui.set_width(rw);

                                    let groups: [(&str, fn(UnitRole) -> bool); 3] = [
                                        ("BODENSTREITKRÄFTE", |r| {
                                            matches!(
                                                r,
                                                UnitRole::MainBattleTank
                                                    | UnitRole::InfantryFightingVehicle
                                                    | UnitRole::LineInfantry
                                                    | UnitRole::AtgmTeam
                                                    | UnitRole::Recon
                                            )
                                        }),
                                        ("UNTERSTÜTZUNG & FLUGABWEHR", |r| {
                                            matches!(
                                                r,
                                                UnitRole::SelfPropelledArtillery
                                                    | UnitRole::AirDefense
                                                    | UnitRole::Logistics
                                                    | UnitRole::CommandVehicle
                                            )
                                        }),
                                        ("LUFTWAFFE & LUFTSCHLÄGE", |r| r.is_air()),
                                    ];

                                    for (heading, pred) in groups {
                                        let list: Vec<&UnitArchetype> =
                                            cfg.units.iter().filter(|a| pred(a.role)).collect();
                                        if list.is_empty() {
                                            continue;
                                        }
                                        ui.label(
                                            RichText::new(heading)
                                                .font(FontId::proportional(10.2))
                                                .strong()
                                                .color(BRASS_BRIGHT),
                                        );
                                        ui.add_space(2.0);
                                        for arch in list {
                                            draw_team_unit_row(
                                                ui,
                                                arch,
                                                rw,
                                                budget,
                                                cost,
                                                is_fixed_mode,
                                                &mut setup.roster,
                                                &mut setup.roster_customized,
                                            );
                                            ui.add_space(3.0);
                                        }
                                        ui.add_space(5.0);
                                    }
                                });
                        },
                    );
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // Footer.
                ui.allocate_ui_with_layout(
                    vec2(modal_w, 30.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(setup.roster.role_summary_de(cfg))
                                .font(FontId::monospace(9.8))
                                .color(TEXT_SECONDARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let launch_btn = egui::Button::new(
                                RichText::new("GEFECHT STARTEN")
                                    .font(FontId::proportional(12.2))
                                    .strong()
                                    .color(if valid {
                                        Color32::from_rgb(16, 18, 22)
                                    } else {
                                        TEXT_MUTED
                                    }),
                            )
                            .min_size(vec2(160.0, 28.0))
                            .fill(if valid {
                                Color32::from_rgb(206, 162, 54)
                            } else {
                                CARD_BG_MUTED
                            })
                            .stroke(Stroke::new(1.2, if valid { BRASS_BRIGHT } else { BORDER_SUBTLE }));
                            if ui.add_enabled(valid, launch_btn).clicked() {
                                actions.push(UiAction::CloseTeamBuilder);
                                actions.push(UiAction::StartBattle(setup.clone()));
                            }
                        });
                    },
                );
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn draw_team_unit_row(
    ui: &mut egui::Ui,
    arch: &UnitArchetype,
    row_w: f32,
    budget: u32,
    cur_total_cost: u32,
    is_fixed_mode: bool,
    roster: &mut TeamRoster,
    customized: &mut bool,
) {
    let rc = role_color(arch.role);
    let is_strike = arch.role.is_strike_aircraft();
    let max_cnt = max_count_for_role(arch.role);
    let cur_cnt = if is_strike {
        roster.airstrike_sorties
    } else {
        roster.count_of(&arch.id)
    };
    let can_add_more = (!is_strike || is_fixed_mode)
        && cur_cnt < max_cnt
        && cur_total_cost.saturating_add(arch.cost_cp) <= budget;

    Frame::new()
        .fill(if cur_cnt > 0 { CARD_BG_ACTIVE } else { CARD_BG })
        .stroke(Stroke::new(
            0.9,
            if cur_cnt > 0 { with_alpha(rc, 140) } else { BORDER_SUBTLE },
        ))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            let iw = (row_w - 16.0).max(200.0);
            ui.set_width(iw);
            ui.set_max_width(iw);
            ui.allocate_ui_with_layout(
                vec2(iw, 30.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let rg = ui.painter().layout_no_wrap(
                        arch.role.short_tag_de().to_string(),
                        FontId::monospace(8.4),
                        rc,
                    );
                    let tag_w = (rg.size().x + 8.0).max(38.0);
                    let (tr, _) = ui.allocate_exact_size(vec2(tag_w, 18.0), Sense::hover());
                    ui.painter().rect(
                        tr,
                        CornerRadius::same(2),
                        with_alpha(rc, 36),
                        Stroke::new(0.8, with_alpha(rc, 145)),
                        StrokeKind::Inside,
                    );
                    ui.painter().galley(
                        Pos2::new(tr.center().x - rg.size().x * 0.5, tr.center().y - rg.size().y * 0.5),
                        rg,
                        rc,
                    );

                    if arch.is_amphibious {
                        let ag = ui.painter().layout_no_wrap(
                            "AMPH".to_string(),
                            FontId::monospace(9.0),
                            Color32::from_rgb(96, 214, 240),
                        );
                        let (ar, _) = ui.allocate_exact_size(ag.size() + vec2(8.0, 4.0), Sense::hover());
                        ui.painter().rect(
                            ar,
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(24, 92, 118, 56),
                            Stroke::new(0.8, Color32::from_rgb(80, 198, 224)),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            Pos2::new(ar.center().x - ag.size().x * 0.5, ar.center().y - ag.size().y * 0.5),
                            ag,
                            Color32::from_rgb(122, 228, 248),
                        );
                    }

                    let info_w = (iw - tag_w - 168.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        vec2(info_w, 28.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let name_lbl = if is_strike {
                                format!("{} (CAS-Einsatz)", arch.name)
                            } else {
                                arch.name.clone()
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(name_lbl)
                                        .font(FontId::proportional(11.0))
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                )
                                .truncate(),
                            );
                            let sub = if is_strike && !is_fixed_mode {
                                "Im Gefecht über Stufe III im HQ abrufbar".to_string()
                            } else {
                                format!(
                                    "HP {:.0} · RW {:.0}m · {:.0} km/h · {}",
                                    arch.hp, arch.weapon_range_m, arch.max_speed_kmh, arch.weapon_name
                                )
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(sub)
                                        .font(FontId::monospace(8.2))
                                        .color(TEXT_MUTED),
                                )
                                .truncate(),
                            );
                        },
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let plus_btn = egui::Button::new(
                            RichText::new("+").font(FontId::monospace(12.0)).strong(),
                        )
                        .min_size(vec2(24.0, 22.0));
                        if ui.add_enabled(can_add_more, plus_btn).clicked() {
                            if is_strike {
                                roster.airstrike_sorties = cur_cnt + 1;
                            } else {
                                roster.set_count(&arch.id, cur_cnt + 1);
                            }
                            *customized = true;
                        }

                        ui.label(
                            RichText::new(format!("{cur_cnt:2}"))
                                .font(FontId::monospace(11.5))
                                .strong()
                                .color(if cur_cnt > 0 { BRASS_BRIGHT } else { TEXT_MUTED }),
                        );

                        let minus_btn = egui::Button::new(
                            RichText::new("-").font(FontId::monospace(12.0)).strong(),
                        )
                        .min_size(vec2(24.0, 22.0));
                        if ui.add_enabled(cur_cnt > 0 && (!is_strike || is_fixed_mode), minus_btn).clicked() {
                            if is_strike {
                                roster.airstrike_sorties = cur_cnt.saturating_sub(1);
                            } else {
                                roster.set_count(&arch.id, cur_cnt.saturating_sub(1));
                            }
                            *customized = true;
                        }

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("{} Pkt", arch.cost_cp))
                                .font(FontId::monospace(9.8))
                                .color(if can_add_more { TEXT_SECONDARY } else { TEXT_MUTED }),
                        );
                    });
                },
            );
        });
}

fn draw_nation_card(ui: &mut egui::Ui, cfg: &NationConfig, width: f32, selected: bool) -> bool {
    let accent = color_from_rgb01(cfg.badge.accent_color);
    let rows = cfg.units.len().div_ceil(2).max(1);
    let row_h = 16.5;
    let header_h = 46.0;
    let card_h = header_h + 6.0 + rows as f32 * row_h + 8.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, card_h), Sense::click());
    let hovered = resp.hovered();

    let bg = if selected {
        Color32::from_rgba_unmultiplied(28, 36, 46, 244)
    } else if hovered {
        Color32::from_rgba_unmultiplied(24, 31, 40, 232)
    } else {
        CARD_BG
    };
    let border = if selected {
        Stroke::new(1.6, accent)
    } else if hovered {
        Stroke::new(1.2, BORDER_STRONG)
    } else {
        Stroke::new(1.0, BORDER_SUBTLE)
    };

    let p = ui.painter();
    p.rect(rect, CornerRadius::same(6), bg, border, StrokeKind::Inside);

    // Top accent trim bar.
    let trim_h = if selected { 4.0 } else { 2.0 };
    p.rect_filled(
        Rect::from_min_max(
            Pos2::new(rect.left() + 1.0, rect.top() + 1.0),
            Pos2::new(rect.right() - 1.0, rect.top() + 1.0 + trim_h),
        ),
        CornerRadius {
            nw: 5,
            ne: 5,
            sw: 0,
            se: 0,
        },
        if selected { accent } else { with_alpha(accent, 115) },
    );

    // Flag + Nation title.
    let pad = 9.0;
    let flag_rect =
        Rect::from_min_size(Pos2::new(rect.left() + pad, rect.top() + 11.0), vec2(40.0, 25.0));
    draw_country_flag_styled(p, flag_rect, &cfg.badge);

    let (short_name, sub_name) = if let Some((head, tail)) = cfg.display_name.split_once('(') {
        (head.trim(), tail.trim_end_matches(')').trim())
    } else {
        (cfg.display_name.as_str(), cfg.short_code.as_str())
    };
    p.text(
        Pos2::new(flag_rect.right() + 8.0, flag_rect.top()),
        Align2::LEFT_TOP,
        short_name,
        FontId::proportional(14.0),
        TEXT_PRIMARY,
    );
    p.text(
        Pos2::new(flag_rect.right() + 8.0, flag_rect.top() + 15.5),
        Align2::LEFT_TOP,
        sub_name,
        FontId::proportional(10.0),
        if selected { accent } else { TEXT_SECONDARY },
    );

    if selected {
        let pill_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 51.0, rect.top() + 9.0),
            vec2(42.0, 14.0),
        );
        p.rect_filled(pill_rect, CornerRadius::same(3), with_alpha(accent, 42));
        p.rect_stroke(
            pill_rect,
            CornerRadius::same(3),
            Stroke::new(0.8, with_alpha(accent, 175)),
            StrokeKind::Inside,
        );
        p.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            "AKTIV",
            FontId::proportional(8.4),
            accent,
        );
    }

    // Subtle divider.
    let div_y = flag_rect.bottom() + 8.0;
    p.line_segment(
        [
            Pos2::new(rect.left() + pad, div_y),
            Pos2::new(rect.right() - pad, div_y),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 138, 154, 48)),
    );

    // Compact 2-column 10-unit arsenal grid.
    let col_gap = 6.0;
    let col_w = (width - pad * 2.0 - col_gap) * 0.5;
    let start_y = div_y + 5.5;
    for (idx, unit) in cfg.units.iter().enumerate() {
        let col = idx % 2;
        let row = idx / 2;
        let x = rect.left() + pad + col as f32 * (col_w + col_gap);
        let y = start_y + row as f32 * row_h;

        let tag = unit.role.short_tag_de();
        let rc = role_color(unit.role);
        let tag_rect = Rect::from_min_size(Pos2::new(x, y), vec2(29.0, 13.0));
        p.rect_filled(tag_rect, CornerRadius::same(2), with_alpha(rc, 36));
        p.rect_stroke(
            tag_rect,
            CornerRadius::same(2),
            Stroke::new(0.7, with_alpha(rc, 135)),
            StrokeKind::Inside,
        );
        p.text(
            tag_rect.center(),
            Align2::CENTER_CENTER,
            tag,
            FontId::monospace(7.8),
            rc,
        );

        let name_clip = Rect::from_min_max(
            Pos2::new(tag_rect.right() + 3.5, y - 1.0),
            Pos2::new(x + col_w, y + row_h - 1.0),
        );
        let cp = p.with_clip_rect(name_clip);
        cp.text(
            Pos2::new(tag_rect.right() + 3.5, tag_rect.center().y),
            Align2::LEFT_CENTER,
            compact_unit_name(&unit.name),
            FontId::proportional(9.4),
            TEXT_PRIMARY,
        );
    }

    resp.clicked()
}

fn draw_coming_soon_pill(ui: &mut egui::Ui, label: &str) {
    let text = format!("{label}  •  Demnächst");
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text, font, TEXT_MUTED);
    let size = galley.size() + vec2(14.0, 8.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(4),
        CARD_BG_MUTED,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(90, 104, 118, 58)),
        StrokeKind::Inside,
    );
    p.galley(rect.min + vec2(7.0, 4.0), galley, TEXT_MUTED);
}

fn hud_local_team(sim: &SimHudView<'_>) -> u8 {
    sim.players
        .iter()
        .find(|p| p.id == sim.local_player_id)
        .map_or(0, |p| p.team)
}

fn hud_player_team(sim: &SimHudView<'_>, pid: PlayerId) -> u8 {
    sim.players
        .iter()
        .find(|p| p.id == pid)
        .map_or(pid.0, |p| p.team)
}

fn hud_is_own_unit(sim: &SimHudView<'_>, u: &SimUnit) -> bool {
    if sim.is_multiplayer {
        u.owner == sim.local_player_id
    } else {
        u.nation == sim.player_nation
    }
}

fn hud_is_ally(sim: &SimHudView<'_>, owner: PlayerId) -> bool {
    if sim.is_multiplayer {
        hud_player_team(sim, owner) == hud_local_team(sim)
    } else {
        owner == sim.local_player_id
    }
}

fn hud_is_unit_visible(sim: &SimHudView<'_>, u: &SimUnit) -> bool {
    if !sim.fog_of_war_enabled {
        return true;
    }
    if sim.is_multiplayer {
        let local_team = hud_local_team(sim);
        let owner_team = hud_player_team(sim, u.owner);
        hud_is_ally(sim, u.owner) || u.is_spotted_for_team(local_team, owner_team)
    } else {
        u.nation == sim.player_nation || u.is_spotted_for(sim.player_nation, sim.player_nation)
    }
}

fn hud_owner_accent(
    sim: &SimHudView<'_>,
    owner: PlayerId,
    nation: NationId,
    nations: &NationCatalog,
) -> Color32 {
    if sim.is_multiplayer {
        let c = sim
            .players
            .iter()
            .find(|p| p.id == owner)
            .map_or_else(|| player_color(owner), |p| p.color);
        color_from_rgb01(c)
    } else {
        color_from_rgb01(get_nation_cfg(nation, nations).badge.accent_color)
    }
}

fn hud_zone_accent(
    sim: &SimHudView<'_>,
    zone: &CaptureZone,
    nations: &NationCatalog,
) -> Color32 {
    if sim.is_multiplayer {
        if let Some(op) = zone.owner_player {
            let c = sim
                .players
                .iter()
                .find(|p| p.id == op)
                .map_or_else(|| player_color(op), |p| p.color);
            return color_from_rgb01(c);
        }
        return Color32::from_rgb(156, 170, 184);
    }
    match zone.owner {
        Some(n) => color_from_rgb01(get_nation_cfg(n, nations).badge.accent_color),
        None => Color32::from_rgb(156, 170, 184),
    }
}

// ---------------------------------------------------------------------------
// 2. In-Battle Tactical HUD + World-Space Layer
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn build_battle_hud(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    selected: &[UnitId],
    command_mode: CommandMode,
    sim_speed: f32,
    fps: f32,
    view_proj: Mat4,
    viewport: Rect,
    marquee: Option<(Pos2, Pos2)>,
    minimap_tex: Option<egui::TextureId>,
    map_size_m: f32,
    camera_target_xz: [f32; 2],
    contours: bool,
    passability: bool,
    los_active: bool,
    hq_open: bool,
    biome: Biome,
    active_formation: FormationKind,
) -> (Vec<UiAction>, Vec<ScreenBadgeHit>) {
    let mut actions = Vec::new();
    let mut badge_hits = Vec::new();

    // 1. World-Space Overlay Layer (non-blocking background painter).
    draw_world_overlay(
        ctx,
        sim,
        nations,
        selected,
        view_proj,
        viewport,
        marquee,
        &mut badge_hits,
    );

    // 2. Top Tactical Battle Bar.
    let top_bar_bottom = draw_top_battle_bar(
        ctx,
        sim,
        nations,
        sim_speed,
        fps,
        hq_open,
        biome,
        &mut actions,
    );

    // 2a. Secondary Team Progress Bar (Conquest tickets OR 3+-team Strength bar).
    let mut secondary_bottom = top_bar_bottom;
    if !hq_open {
        if sim.mission_mode == MissionMode::Conquest {
            secondary_bottom =
                draw_conquest_ticket_bar(ctx, sim, nations, top_bar_bottom + 6.0);
        } else if sim.is_multiplayer && !sim.players.is_empty() {
            if let Some(b) = draw_multi_team_strength_bar(ctx, sim, nations, top_bar_bottom + 6.0) {
                secondary_bottom = b;
            }
        }
    }

    // 2b. Defense Prep-Time Countdown Banner.
    let prep_visible = sim.prep_time_remaining > 0.0;
    if prep_visible {
        secondary_bottom = draw_prep_time_banner(
            ctx,
            sim.prep_time_remaining,
            secondary_bottom + 6.0,
            &mut actions,
        );
    }

    // 3. Active Command Mode Banner.
    if command_mode != CommandMode::None {
        draw_command_banner(ctx, &command_mode, secondary_bottom + 6.0);
    }

    // 4. Left Tabbed Panel (Züge | Kommandeur).
    draw_left_tactical_panel(
        ctx,
        sim,
        nations,
        selected,
        &command_mode,
        top_bar_bottom + 8.0,
        &mut actions,
    );

    // 5. Top-Right Combat Log & Overlay Toggles.
    draw_combat_log_panel(
        ctx,
        sim,
        nations,
        contours,
        passability,
        top_bar_bottom + 8.0,
        &mut actions,
    );

    // 6. Bottom-Center Unit Inspection & Command Card.
    if !selected.is_empty() && !hq_open {
        draw_command_card(
            ctx,
            sim,
            nations,
            selected,
            &command_mode,
            los_active,
            active_formation,
            &mut actions,
        );
    }

    // 7. Bottom-Right Interactive Tactical Minimap (210x210).
    draw_minimap(
        ctx,
        sim,
        nations,
        selected,
        minimap_tex,
        map_size_m,
        camera_target_xz,
        &mut actions,
    );

    // 8. HQ & Techtree Overlay Drawer (works cleanly even when paused).
    if hq_open {
        draw_hq_drawer(ctx, sim, nations, &mut actions);
    }

    (actions, badge_hits)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sandbox_overlays(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    selected: &[UnitId],
    command_mode: CommandMode,
    view_proj: Mat4,
    viewport: Rect,
    marquee: Option<(Pos2, Pos2)>,
    minimap_tex: Option<egui::TextureId>,
    map_size_m: f32,
    camera_target_xz: [f32; 2],
    los_active: bool,
    active_formation: FormationKind,
) -> (Vec<UiAction>, Vec<ScreenBadgeHit>) {
    let mut actions = Vec::new();
    let mut badge_hits = Vec::new();
    draw_world_overlay(
        ctx,
        sim,
        nations,
        selected,
        view_proj,
        viewport,
        marquee,
        &mut badge_hits,
    );
    if command_mode != CommandMode::None {
        draw_command_banner(ctx, &command_mode, 58.0);
    }
    if !selected.is_empty() {
        draw_command_card(
            ctx,
            sim,
            nations,
            selected,
            &command_mode,
            los_active,
            active_formation,
            &mut actions,
        );
    }
    draw_minimap(
        ctx,
        sim,
        nations,
        selected,
        minimap_tex,
        map_size_m,
        camera_target_xz,
        &mut actions,
    );
    (actions, badge_hits)
}

#[allow(clippy::too_many_arguments)]
fn draw_world_overlay(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    selected: &[UnitId],
    view_proj: Mat4,
    viewport: Rect,
    marquee: Option<(Pos2, Pos2)>,
    badge_hits: &mut Vec<ScreenBadgeHit>,
) {
    let painter = ctx
        .layer_painter(LayerId::background())
        .with_clip_rect(viewport);

    // A) Order lines & ground target rings for selected alive units.
    for unit in sim.units {
        if !unit.alive || unit.is_embarked() || !selected.contains(&unit.id) {
            continue;
        }
        draw_unit_order_lines(&painter, unit, sim.units, view_proj, viewport);
    }

    // A2) Friendly Kampfgruppen tether lines & objective diamonds.
    for tf in sim.taskforces.iter().filter(|t| {
        if sim.is_multiplayer {
            t.owner == sim.local_player_id
        } else {
            t.nation == sim.player_nation
        }
    }) {
        let tf_col = taskforce_color(taskforce_slot_idx(tf));
        let obj_y = sim
            .zones
            .iter()
            .find(|z| tf.target_zone == Some(z.id))
            .map(|z| estimate_zone_y(z, sim.units))
            .unwrap_or(14.0);
        let obj_w = [tf.objective_xz[0], obj_y + 2.5, tf.objective_xz[1]];
        if let Some(cent) = taskforce_centroid(tf, sim.units) {
            let cent_w = [cent[0], obj_y + 2.0, cent[1]];
            if let Some((sa, sb)) = project_segment(cent_w, obj_w, view_proj, viewport) {
                draw_dashed_segment(
                    &painter,
                    sa,
                    sb,
                    8.0,
                    6.0,
                    Stroke::new(1.5, with_alpha(tf_col, 170)),
                );
            }
        }
        if let Some(sp) = project_world([tf.objective_xz[0], obj_y + 6.5, tf.objective_xz[1]], view_proj, viewport) {
            draw_diamond(
                &painter,
                sp,
                6.5,
                with_alpha(tf_col, 72),
                Stroke::new(1.5, tf_col),
            );
            let lbl = format!("{} · {}", tf.name, tf.stance.label_de());
            let g = painter.layout_no_wrap(lbl, FontId::monospace(8.6), tf_col);
            let pill = Rect::from_center_size(Pos2::new(sp.x, sp.y - 14.0), g.size() + vec2(8.0, 4.0));
            painter.rect(
                pill,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(10, 15, 21, 215),
                Stroke::new(0.9, with_alpha(tf_col, 175)),
                StrokeKind::Inside,
            );
            painter.galley(pill.min + vec2(4.0, 2.0), g, tf_col);
        }
    }

    // B) Capture zone floating badges.
    for zone in sim.zones {
        draw_capture_zone_badge(&painter, sim, zone, sim.units, nations, view_proj, viewport);
    }

    // B2) Deployed temporary bridge markers & HP bars (permanent bridges are indestructible).
    for tb in sim.temp_bridges {
        let mid = [
            (tb.start[0] + tb.end[0]) * 0.5,
            tb.deck_y + 2.5,
            (tb.start[1] + tb.end[1]) * 0.5,
        ];
        if let Some(sp) = project_world(mid, view_proj, viewport) {
            let hp_frac = (tb.hp / tb.max_hp.max(1.0)).clamp(0.0, 1.0);
            let col = if hp_frac > 0.6 {
                Color32::from_rgb(186, 214, 112)
            } else if hp_frac > 0.3 {
                Color32::from_rgb(242, 186, 72)
            } else {
                Color32::from_rgb(244, 92, 74)
            };
            let lbl = format!("BRÜ {:.0}%", hp_frac * 100.0);
            let g = painter.layout_no_wrap(lbl, FontId::monospace(8.2), col);
            let pill = Rect::from_center_size(Pos2::new(sp.x, sp.y - 6.0), g.size() + vec2(8.0, 4.0));
            painter.rect(
                pill,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(12, 18, 16, 212),
                Stroke::new(0.9, with_alpha(col, 185)),
                StrokeKind::Inside,
            );
            painter.galley(pill.min + vec2(4.0, 2.0), g, col);
            if hp_frac < 0.99 {
                let bw = pill.width();
                let bar_bg = Rect::from_min_size(Pos2::new(pill.left(), pill.bottom() + 2.0), vec2(bw, 3.0));
                painter.rect_filled(bar_bg, CornerRadius::same(1), Color32::from_rgba_unmultiplied(10, 12, 14, 210));
                let bar_fg = Rect::from_min_size(bar_bg.min, vec2(bw * hp_frac, 3.0));
                painter.rect_filled(bar_fg, CornerRadius::same(1), col);
            }
        }
    }

    // C) Last-known enemy contact markers ('?').
    for unit in sim.units {
        if !unit.alive
            || unit.is_embarked()
            || (sim.is_multiplayer && hud_is_ally(sim, unit.owner))
            || (!sim.is_multiplayer && unit.nation == sim.player_nation)
        {
            continue;
        }
        if !sim.fog_of_war_enabled || hud_is_unit_visible(sim, unit) {
            continue;
        }
        if unit.last_known_timer > 0.0
            && let Some(lkp) = unit.last_known_pos
        {
            let ac = hud_owner_accent(sim, unit.owner, unit.nation, nations);
            draw_last_known_marker(
                &painter,
                [lkp[0], lkp[1] + 4.4, lkp[2]],
                unit.last_known_timer,
                ac,
                view_proj,
                viewport,
            );
        }
    }

    // C2) COBRA Counter-Battery Radar pings (enemy artillery muzzle positions).
    for ping in sim.counter_battery_pings {
        let is_friendly = if sim.is_multiplayer {
            hud_is_ally(sim, ping.owner)
        } else {
            ping.nation == sim.player_nation
        };
        if is_friendly {
            continue;
        }
        if let Some(sp) = project_world([ping.pos[0], ping.pos[1] + 8.0, ping.pos[2]], view_proj, viewport) {
            let pulse = 1.0 + 0.16 * (ping.timer * 5.0).sin();
            let r = 13.0 * pulse;
            let col = Color32::from_rgb(255, 118, 42);
            painter.circle_stroke(sp, r, Stroke::new(1.8, col));
            painter.line_segment([sp + vec2(-r - 4.0, 0.0), sp + vec2(r + 4.0, 0.0)], Stroke::new(1.2, col));
            painter.line_segment([sp + vec2(0.0, -r - 4.0), sp + vec2(0.0, r + 4.0)], Stroke::new(1.2, col));
            painter.text(
                Pos2::new(sp.x, sp.y - r - 3.0),
                Align2::CENTER_BOTTOM,
                "ARTILLERIE!",
                FontId::monospace(9.5),
                col,
            );
        }
    }

    // D) Live world-space unit badges (skip dead, embarked, unspotted enemy when FoW active).
    for unit in sim.units {
        if !unit.alive || unit.is_embarked() {
            continue;
        }
        if !hud_is_unit_visible(sim, unit) {
            continue;
        }
        let cfg = get_nation_cfg(unit.nation, nations);
        let accent_override = if sim.is_multiplayer {
            Some(hud_owner_accent(sim, unit.owner, unit.nation, nations))
        } else {
            None
        };
        let is_selected = selected.contains(&unit.id);
        let anchor_world = [unit.pos[0], unit.pos[1] + 5.2, unit.pos[2]];
        if let Some(screen_pos) = project_world(anchor_world, view_proj, viewport) {
            let rect = draw_unit_world_badge(
                &painter,
                screen_pos,
                unit,
                cfg,
                is_selected,
                sim,
                accent_override,
            );
            if rect.intersects(viewport) {
                badge_hits.push(ScreenBadgeHit {
                    unit_id: unit.id,
                    rect,
                    nation: unit.nation,
                    owner: unit.owner,
                });
            }
        }
    }

    // E) Translucent Marquee Selection Box.
    if let Some((a, b)) = marquee {
        let mr = Rect::from_two_pos(a, b);
        if mr.width() > 2.0 || mr.height() > 2.0 {
            painter.rect(
                mr,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(220, 178, 72, 34),
                Stroke::new(1.25, with_alpha(BRASS_BRIGHT, 215)),
                StrokeKind::Inside,
            );
            // Subtle crisp corner ticks.
            let t = 7.0_f32.min(mr.width() * 0.4).min(mr.height() * 0.4);
            let tick_stroke = Stroke::new(2.0, Color32::WHITE);
            for (c, dx, dy) in [
                (mr.left_top(), 1.0, 1.0),
                (mr.right_top(), -1.0, 1.0),
                (mr.left_bottom(), 1.0, -1.0),
                (mr.right_bottom(), -1.0, -1.0),
            ] {
                painter.line_segment([c, Pos2::new(c.x + dx * t, c.y)], tick_stroke);
                painter.line_segment([c, Pos2::new(c.x, c.y + dy * t)], tick_stroke);
            }
        }
    }
}

fn draw_unit_order_lines(
    painter: &Painter,
    unit: &SimUnit,
    units: &[SimUnit],
    view_proj: Mat4,
    viewport: Rect,
) {
    let base_y = unit.pos[1] + 0.9;
    let origin = [unit.pos[0], base_y, unit.pos[2]];

    let draw_waypoint_chain = |color: Color32, target_xz: [f32; 2], dashed: bool| {
        let stroke = Stroke::new(2.0, with_alpha(color, 215));
        let mut prev = origin;
        if !unit.waypoints.is_empty() {
            for wp in &unit.waypoints {
                let next = [wp[0], base_y, wp[1]];
                if let Some((sa, sb)) = project_segment(prev, next, view_proj, viewport) {
                    if dashed {
                        draw_dashed_segment(painter, sa, sb, 7.0, 5.0, stroke);
                    } else {
                        painter.line_segment([sa, sb], stroke);
                    }
                    painter.circle_filled(sb, 2.4, with_alpha(color, 180));
                }
                prev = next;
            }
        }
        let end = [target_xz[0], base_y, target_xz[1]];
        if prev != end
            && let Some((sa, sb)) = project_segment(prev, end, view_proj, viewport)
        {
            if dashed {
                draw_dashed_segment(painter, sa, sb, 7.0, 5.0, stroke);
            } else {
                painter.line_segment([sa, sb], stroke);
            }
        }
        if let Some(ep) = project_world(end, view_proj, viewport) {
            painter.circle_filled(ep, 3.6, color);
            painter.circle_stroke(ep, 6.2, Stroke::new(1.3, with_alpha(color, 175)));
        }
    };

    match unit.order {
        UnitOrder::Idle => {}
        UnitOrder::MoveTo { target } => {
            draw_waypoint_chain(ORDER_MOVE, target, false);
        }
        UnitOrder::AttackMove { target } => {
            draw_waypoint_chain(ORDER_ATTACK_MOVE, target, false);
        }
        UnitOrder::ReverseTo { target } => {
            draw_waypoint_chain(ORDER_REVERSE, target, true);
        }
        UnitOrder::AttackTarget { target } => {
            if let Some(tu) = find_unit(units, target)
                && tu.alive
            {
                let end = [tu.pos[0], tu.pos[1] + 1.8, tu.pos[2]];
                if let Some((sa, sb)) = project_segment(origin, end, view_proj, viewport) {
                    let stroke = Stroke::new(1.8, with_alpha(ORDER_ATTACK_TARGET, 215));
                    draw_dashed_segment(painter, sa, sb, 8.0, 4.0, stroke);
                }
                if let Some(tp) = project_world(end, view_proj, viewport) {
                    let r = 8.5;
                    let pts = vec![
                        Pos2::new(tp.x, tp.y - r),
                        Pos2::new(tp.x + r, tp.y),
                        Pos2::new(tp.x, tp.y + r),
                        Pos2::new(tp.x - r, tp.y),
                    ];
                    painter.add(egui::Shape::closed_line(
                        pts,
                        Stroke::new(1.6, ORDER_ATTACK_TARGET),
                    ));
                }
            }
        }
        UnitOrder::FirePosition { target, smoke } => {
            let col = if smoke { ORDER_SMOKE } else { ORDER_FIRE_POS };
            let end = [target[0], base_y, target[1]];
            if let Some((sa, sb)) = project_segment(origin, end, view_proj, viewport) {
                draw_dashed_segment(
                    painter,
                    sa,
                    sb,
                    9.0,
                    5.0,
                    Stroke::new(2.0, with_alpha(col, 215)),
                );
            }
            let blast_r = unit
                .archetype
                .he_radius_m
                .max(if smoke { 34.0 } else { 18.0 });
            draw_world_circle(
                painter,
                target,
                base_y,
                blast_r,
                28,
                view_proj,
                viewport,
                Stroke::new(1.6, with_alpha(col, 200)),
            );
            if let Some(tp) = project_world(end, view_proj, viewport) {
                painter.circle_filled(tp, 3.2, col);
                painter.line_segment(
                    [Pos2::new(tp.x - 7.0, tp.y), Pos2::new(tp.x + 7.0, tp.y)],
                    Stroke::new(1.4, col),
                );
                painter.line_segment(
                    [Pos2::new(tp.x, tp.y - 7.0), Pos2::new(tp.x, tp.y + 7.0)],
                    Stroke::new(1.4, col),
                );
            }
        }
        UnitOrder::GarrisonBuilding { .. } => {
            if let Some(wp) = unit.waypoints.last() {
                draw_waypoint_chain(ORDER_MOVE, *wp, true);
            }
        }
        UnitOrder::MountTransport { transport_id } => {
            if let Some(tr) = find_unit(units, transport_id)
                && tr.alive
            {
                let end = [tr.pos[0], tr.pos[1] + 1.5, tr.pos[2]];
                if let Some((sa, sb)) = project_segment(origin, end, view_proj, viewport) {
                    draw_dashed_segment(
                        painter,
                        sa,
                        sb,
                        6.0,
                        4.0,
                        Stroke::new(1.7, with_alpha(ORDER_REVERSE, 210)),
                    );
                }
            }
        }
        UnitOrder::LayMinefield { target } => {
            draw_waypoint_chain(ORDER_ATTACK_MOVE, target, true);
        }
        UnitOrder::DeployBridge { target } => {
            draw_waypoint_chain(Color32::from_rgb(198, 176, 86), target, true);
        }
        UnitOrder::AirPatrol { center } => {
            draw_waypoint_chain(Color32::from_rgb(96, 186, 255), center, true);
        }
    }

    // Active combat engagement line even when moving / idle.
    if let Some(tid) = unit.current_target
        && !matches!(unit.order, UnitOrder::AttackTarget { target } if target == tid)
        && let Some(tu) = find_unit(units, tid)
        && tu.alive
    {
        let end = [tu.pos[0], tu.pos[1] + 1.8, tu.pos[2]];
        if let Some((sa, sb)) = project_segment(origin, end, view_proj, viewport) {
            draw_dashed_segment(
                painter,
                sa,
                sb,
                6.0,
                6.0,
                Stroke::new(1.2, with_alpha(ORDER_ATTACK_TARGET, 140)),
            );
        }
    }
}

fn draw_capture_zone_badge(
    painter: &Painter,
    sim: &SimHudView<'_>,
    zone: &CaptureZone,
    units: &[SimUnit],
    nations: &NationCatalog,
    view_proj: Mat4,
    viewport: Rect,
) {
    let ground_y = estimate_zone_y(zone, units);
    let Some(sp) = project_world(
        [zone.center[0], ground_y + 11.5, zone.center[1]],
        view_proj,
        viewport,
    ) else {
        return;
    };

    let (n0, n1) = side_nation_pair(sim);
    let owner_col = hud_zone_accent(sim, zone, nations);
    let border_col = if zone.contested {
        ORDER_ATTACK_MOVE
    } else {
        with_alpha(owner_col, 195)
    };

    let label_font = FontId::proportional(10.5);
    let galley = painter.layout_no_wrap(zone.name.clone(), label_font, TEXT_PRIMARY);
    let flag_w = 14.0;
    let w = (galley.size().x + flag_w + 18.0).max(96.0);
    let h = 23.0;
    let rect = Rect::from_center_size(sp, vec2(w, h));

    painter.rect(
        rect,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(11, 16, 22, 208),
        Stroke::new(if zone.contested { 1.5 } else { 1.0 }, border_col),
        StrokeKind::Inside,
    );

    // Owner flag or neutral diamond stripe.
    let flag_rect = Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.top() + 4.0), vec2(flag_w, 9.5));
    match zone.owner {
        Some(n) => draw_country_flag_styled(painter, flag_rect, &get_nation_cfg(n, nations).badge),
        None => {
            painter.rect_filled(flag_rect, CornerRadius::same(1), Color32::from_rgb(68, 78, 90));
            painter.rect_stroke(
                flag_rect,
                CornerRadius::same(1),
                Stroke::new(0.7, BORDER_STRONG),
                StrokeKind::Inside,
            );
        }
    }

    painter.galley(
        Pos2::new(flag_rect.right() + 5.0, rect.top() + 2.5),
        galley,
        TEXT_PRIMARY,
    );

    // Capture progress bar (-1 RUS .. 0 .. +1 DEU).
    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 4.0, rect.bottom() - 5.5),
        Pos2::new(rect.right() - 4.0, rect.bottom() - 2.5),
    );
    painter.rect_filled(
        bar_rect,
        CornerRadius::same(1),
        Color32::from_rgba_unmultiplied(38, 46, 56, 220),
    );
    let mid_x = bar_rect.center().x;
    let prog = zone.capture_progress.clamp(-1.0, 1.0);
    if prog > 0.01 {
        let r = Rect::from_min_max(
            Pos2::new(mid_x, bar_rect.top()),
            Pos2::new(mid_x + prog * bar_rect.width() * 0.5, bar_rect.bottom()),
        );
        painter.rect_filled(r, CornerRadius::same(1), color_from_rgb01(nations.get(n0).badge.accent_color));
    } else if prog < -0.01 {
        let r = Rect::from_min_max(
            Pos2::new(mid_x + prog * bar_rect.width() * 0.5, bar_rect.top()),
            Pos2::new(mid_x, bar_rect.bottom()),
        );
        painter.rect_filled(r, CornerRadius::same(1), color_from_rgb01(nations.get(n1).badge.accent_color));
    }
    painter.line_segment(
        [
            Pos2::new(mid_x, bar_rect.top() - 0.5),
            Pos2::new(mid_x, bar_rect.bottom() + 0.5),
        ],
        Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 255, 255, 110)),
    );
}

fn draw_last_known_marker(
    painter: &Painter,
    world_pos: [f32; 3],
    timer: f32,
    enemy_accent: Color32,
    view_proj: Mat4,
    viewport: Rect,
) {
    let Some(sp) = project_world(world_pos, view_proj, viewport) else {
        return;
    };
    let fade = (timer / 8.0).clamp(0.32, 0.90);
    let alpha = (fade * 255.0) as u8;
    let bg_alpha = (fade * 195.0) as u8;
    let pill = Rect::from_center_size(sp, vec2(24.0, 20.0));
    painter.rect(
        pill,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(28, 16, 18, bg_alpha),
        Stroke::new(1.0, with_alpha(enemy_accent, alpha)),
        StrokeKind::Inside,
    );
    painter.text(
        pill.center(),
        Align2::CENTER_CENTER,
        "?",
        FontId::monospace(12.0),
        with_alpha(enemy_accent, alpha),
    );
}

fn draw_unit_world_badge(
    painter: &Painter,
    anchor: Pos2,
    unit: &SimUnit,
    cfg: &NationConfig,
    selected: bool,
    sim: &SimHudView<'_>,
    accent_override: Option<Color32>,
) -> Rect {
    let accent = accent_override.unwrap_or_else(|| color_from_rgb01(cfg.badge.accent_color));
    let role_tag = unit.archetype.role.short_tag_de();
    let rc = role_color(unit.archetype.role);

    let tag_font = FontId::monospace(8.5);
    let name_font = FontId::proportional(10.0);
    let tag_galley = painter.layout_no_wrap(role_tag.to_string(), tag_font, rc);
    let name_galley = painter.layout_no_wrap(unit.callsign.clone(), name_font, TEXT_PRIMARY);

    let flag_w = 15.0;
    let tag_w = tag_galley.size().x + 6.0;
    let card_w = (4.0 + flag_w + 4.0 + tag_w + 4.0 + name_galley.size().x + 6.0).max(76.0);
    let card_h = 22.0;
    let rect = Rect::from_center_size(Pos2::new(anchor.x, anchor.y - card_h * 0.5), vec2(card_w, card_h));

    // Selection glow halo.
    if selected {
        let glow_rect = rect.expand(2.5);
        painter.rect_stroke(
            glow_rect,
            CornerRadius::same(5),
            Stroke::new(2.2, with_alpha(BRASS, 155)),
            StrokeKind::Outside,
        );
    }

    // Card background & crisp border.
    let bg = if selected {
        Color32::from_rgba_unmultiplied(24, 30, 38, 240)
    } else {
        Color32::from_rgba_unmultiplied(12, 17, 23, 214)
    };
    let border = if selected {
        Stroke::new(1.5, Color32::from_rgb(255, 246, 214))
    } else {
        Stroke::new(1.0, with_alpha(accent, 175))
    };
    painter.rect(rect, CornerRadius::same(3), bg, border, StrokeKind::Inside);

    // 3-stripe flag.
    let flag_rect = Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.top() + 3.5), vec2(flag_w, 9.5));
    draw_country_flag_styled(painter, flag_rect, &cfg.badge);

    // Role tag chip.
    let tag_rect = Rect::from_min_size(
        Pos2::new(flag_rect.right() + 3.5, rect.top() + 3.0),
        vec2(tag_w, 10.5),
    );
    painter.rect_filled(tag_rect, CornerRadius::same(2), with_alpha(rc, 42));
    painter.galley(
        Pos2::new(
            tag_rect.center().x - tag_galley.size().x * 0.5,
            tag_rect.center().y - tag_galley.size().y * 0.5,
        ),
        tag_galley,
        rc,
    );

    // Callsign.
    painter.galley(
        Pos2::new(
            tag_rect.right() + 4.0,
            rect.top() + 8.2 - name_galley.size().y * 0.5,
        ),
        name_galley,
        TEXT_PRIMARY,
    );

    // HP bar & Morale micro-bar.
    let bar_l = rect.left() + 3.0;
    let bar_r = rect.right() - 3.0;
    let hp_frac = unit.hp_frac();
    draw_bar(
        painter,
        Rect::from_min_max(Pos2::new(bar_l, rect.bottom() - 6.0), Pos2::new(bar_r, rect.bottom() - 3.2)),
        hp_frac,
        hp_color(hp_frac),
        Color32::from_rgba_unmultiplied(32, 38, 46, 230),
    );
    let morale_frac = (unit.morale / 100.0).clamp(0.0, 1.0);
    draw_bar(
        painter,
        Rect::from_min_max(Pos2::new(bar_l, rect.bottom() - 2.6), Pos2::new(bar_r, rect.bottom() - 1.2)),
        morale_frac,
        morale_color(unit.morale_state()),
        Color32::from_rgba_unmultiplied(24, 30, 36, 220),
    );

    // Tiny status chips below card.
    let mut chips: Vec<(&str, Color32)> = Vec::new();
    let own_flag_ok = if sim.is_multiplayer {
        true
    } else {
        true
    };
    let _ = own_flag_ok;
    let is_owner = hud_is_own_unit(sim, unit);
    if is_owner {
        if let Some(tf_id) = unit.taskforce_id {
            let tf_col = taskforce_color((tf_id.0.saturating_sub(1) as usize) % 4);
            chips.push((taskforce_short_letter(tf_id), tf_col));
        }
        if unit.spotted_by_enemy > 0.0 {
            chips.push(("AUFGEDECKT!", BADGE_BAD));
        } else if unit.concealed_level >= 2 {
            chips.push(("GETARNT", BADGE_GOOD));
        } else if unit.concealed_level == 1 {
            chips.push(("GEDECKT", ORDER_COMMANDER));
        }
        match unit.fire_rule {
            FireRule::Ambush => chips.push(("HINT", ORDER_ATTACK_MOVE)),
            FireRule::HoldFire => chips.push(("FEUER HALT", ORDER_REVERSE)),
            FireRule::FireAtWill => {}
        }
    }
    if unit.aps_charges > 0 {
        chips.push(("APS", Color32::from_rgb(96, 224, 255)));
    }
    if unit.garrisoned_building.is_some() {
        chips.push(("HAUS", Color32::from_rgb(125, 211, 252)));
    }
    if !unit.passengers.is_empty() {
        chips.push(("+INF", Color32::from_rgb(134, 239, 172)));
    }
    if unit.archetype.role.is_air() {
        chips.push(("LUFT", Color32::from_rgb(132, 188, 252)));
    } else if unit.archetype.role.is_logistics() {
        chips.push(("VERS", Color32::from_rgb(192, 206, 218)));
    }
    match unit.morale_state() {
        MoraleState::Pinned => chips.push(("NIED", BADGE_ORANGE)),
        MoraleState::Panicked => chips.push(("PANIK", BADGE_BAD)),
        _ => {}
    }

    if !chips.is_empty() {
        let chip_font = FontId::monospace(7.8);
        let mut cx = rect.left();
        let cy = rect.bottom() + 2.0;
        for (txt, col) in chips {
            let g = painter.layout_no_wrap(txt.to_string(), chip_font.clone(), col);
            let cw = g.size().x + 6.0;
            let cr = Rect::from_min_size(Pos2::new(cx, cy), vec2(cw, 11.0));
            painter.rect(
                cr,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(12, 16, 22, 220),
                Stroke::new(0.7, with_alpha(col, 165)),
                StrokeKind::Inside,
            );
            painter.galley(Pos2::new(cr.left() + 3.0, cr.top() + 1.0), g, col);
            cx += cw + 2.5;
        }
    }

    // Tiny stem tick pointing to the unit center.
    painter.line_segment(
        [Pos2::new(anchor.x, rect.bottom()), Pos2::new(anchor.x, anchor.y + 3.0)],
        Stroke::new(1.0, with_alpha(if selected { BRASS_BRIGHT } else { accent }, 175)),
    );

    rect
}

// ---------------------------------------------------------------------------
// Top Tactical Battle Bar
// ---------------------------------------------------------------------------

struct TeamHudSummary {
    team: u8,
    nations: Vec<NationId>,
    names: Vec<String>,
    color: Color32,
    alive: usize,
    vp: f32,
    avg_strength_pct: f32,
}

fn collect_team_hud_summaries(sim: &SimHudView<'_>) -> Vec<TeamHudSummary> {
    let mut map: std::collections::BTreeMap<u8, (Vec<NationId>, Vec<String>, Color32, usize, f32, f32, usize)> =
        std::collections::BTreeMap::new();
    for p in sim.players {
        let alive_p = sim
            .units
            .iter()
            .filter(|u| u.alive && u.owner == p.id)
            .count();
        let entry = map.entry(p.team).or_insert_with(|| {
            (
                Vec::new(),
                Vec::new(),
                color_from_rgb01(p.color),
                0,
                sim.team_vp.get(p.team as usize).copied().unwrap_or(0.0),
                0.0,
                0,
            )
        });
        entry.0.push(p.nation);
        entry.1.push(p.name.clone());
        entry.3 += alive_p;
        entry.5 += p.strength_pct;
        entry.6 += 1;
    }
    map.into_iter()
        .map(|(team, (nations, names, color, alive, vp, sum_s, cnt))| TeamHudSummary {
            team,
            nations,
            names,
            color,
            alive,
            vp,
            avg_strength_pct: (sum_s / cnt.max(1) as f32).clamp(0.0, 100.0),
        })
        .collect()
}

fn team_short_label(nations: &[NationId], team: u8) -> String {
    let mut uniq: Vec<&str> = Vec::new();
    for n in nations {
        let code = n.short_code();
        if !uniq.contains(&code) {
            uniq.push(code);
        }
    }
    let joined = uniq.join("+");
    if joined.is_empty() || joined.len() > 18 {
        format!("T{}", team + 1)
    } else {
        joined
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_top_battle_bar(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    sim_speed: f32,
    fps: f32,
    hq_open: bool,
    biome: Biome,
    actions: &mut Vec<UiAction>,
) -> f32 {
    let (n0, n1) = side_nation_pair(sim);
    let deu_cfg = nations.get(n0);
    let rus_cfg = nations.get(n1);
    let alive_deu = sim
        .units
        .iter()
        .filter(|u| u.alive && u.nation == n0)
        .count();
    let alive_rus = sim
        .units
        .iter()
        .filter(|u| u.alive && u.nation == n1)
        .count();
    let vp_limit = sim.vp_limit.max(1.0);
    let deu_accent = color_from_rgb01(deu_cfg.badge.accent_color);
    let rus_accent = color_from_rgb01(rus_cfg.badge.accent_color);
    let is_annihilation = sim.mission_mode == MissionMode::Annihilation;
    let use_strength_bar = is_annihilation || !sim.uses_live_economy;
    let upgrade_ready = sim.uses_live_economy && can_afford_any_upgrade(sim);
    let paused = sim_speed <= 0.01;
    let is_multi_slot = sim.is_multiplayer && !sim.players.is_empty();
    let teams = if is_multi_slot {
        collect_team_hud_summaries(sim)
    } else {
        Vec::new()
    };
    let local_team_id = hud_local_team(sim);
    let (left_team_opt, right_team_opt) = if teams.len() == 2 {
        (Some(&teams[0]), Some(&teams[1]))
    } else if teams.len() >= 3 {
        let lt = teams
            .iter()
            .find(|t| t.team == local_team_id)
            .or_else(|| teams.first());
        let lt_id = lt.map(|t| t.team);
        let rt = teams
            .iter()
            .filter(|t| Some(t.team) != lt_id)
            .max_by(|a, b| {
                if use_strength_bar {
                    a.avg_strength_pct.total_cmp(&b.avg_strength_pct)
                } else {
                    a.vp.total_cmp(&b.vp)
                }
            });
        (lt, rt)
    } else {
        (None, None)
    };

    let area_resp = egui::Area::new(Id::unique("warsim_top_battle_bar"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, [0.0, 8.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG,
                Stroke::new(1.0, BORDER_STRONG),
                6,
                Margin::symmetric(10, 6),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;

                    if let Some(t0) = left_team_opt {
                        for &nat in t0.nations.iter().take(if teams.len() == 2 { 3 } else { 1 }) {
                            let (fr, _) = ui.allocate_exact_size(vec2(15.0, 10.0), Sense::hover());
                            draw_country_flag_styled(ui.painter(), fr, &nations.get(nat).badge);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                let val_txt = if use_strength_bar {
                                    format!("{:.0}%", t0.avg_strength_pct)
                                } else {
                                    format!("{:.0}", t0.vp)
                                };
                                ui.label(RichText::new(val_txt).font(FontId::monospace(12.0)).strong().color(t0.color));
                                ui.label(RichText::new(format!("({})", t0.alive)).font(FontId::monospace(9.8)).color(TEXT_SECONDARY));
                            });
                            let (br, _) = ui.allocate_exact_size(vec2(56.0, 4.0), Sense::hover());
                            let frac = if use_strength_bar {
                                t0.avg_strength_pct / 100.0
                            } else {
                                t0.vp / vp_limit
                            };
                            draw_bar(ui.painter(), br, frac, t0.color, Color32::from_rgba_unmultiplied(40, 48, 58, 220));
                        });
                    } else {
                    // DEU summary.
                    let (fr, _) = ui.allocate_exact_size(vec2(22.0, 14.0), Sense::hover());
                    draw_country_flag_styled(ui.painter(), fr, &deu_cfg.badge);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            let val_txt = if use_strength_bar {
                                format!("{:.0}%", sim.strength_deu_pct.clamp(0.0, 100.0))
                            } else {
                                format!("{:.0}", sim.vp_deu)
                            };
                            ui.label(
                                RichText::new(val_txt)
                                    .font(FontId::monospace(12.2))
                                    .strong()
                                    .color(deu_accent),
                            );
                            ui.label(
                                RichText::new(format!("({alive_deu})"))
                                    .font(FontId::monospace(10.0))
                                    .color(TEXT_SECONDARY),
                            );
                        });
                        let (br, _) = ui.allocate_exact_size(vec2(60.0, 4.0), Sense::hover());
                        let frac = if use_strength_bar {
                            sim.strength_deu_pct / 100.0
                        } else {
                            sim.vp_deu / vp_limit
                        };
                        draw_bar(
                            ui.painter(),
                            br,
                            frac,
                            deu_accent,
                            Color32::from_rgba_unmultiplied(40, 48, 58, 220),
                        );
                    });
                    }

                    ui.separator();

                    // Center: Annihilation Strength Duel Bar OR Clickable Capture Zone Pills.
                    if is_annihilation {
                        let (rect, _) = ui.allocate_exact_size(vec2(218.0, 30.0), Sense::hover());
                        let zp = ui.painter();
                        zp.rect(
                            rect,
                            CornerRadius::same(4),
                            CARD_BG,
                            Stroke::new(1.0, BORDER_STRONG),
                            StrokeKind::Inside,
                        );
                        let bar = Rect::from_min_max(
                            Pos2::new(rect.left() + 8.0, rect.bottom() - 11.5),
                            Pos2::new(rect.right() - 8.0, rect.bottom() - 4.5),
                        );
                        zp.rect_filled(
                            bar,
                            CornerRadius::same(2),
                            Color32::from_rgba_unmultiplied(36, 44, 52, 230),
                        );
                        if teams.len() >= 3 {
                            zp.text(
                                Pos2::new(rect.center().x, rect.top() + 3.5),
                                Align2::CENTER_TOP,
                                format!("GEFECHTSSTÄRKE ({} TEAMS)", teams.len()),
                                FontId::proportional(9.4),
                                BRASS_BRIGHT,
                            );
                            let total: f32 = teams.iter().map(|t| t.avg_strength_pct).sum::<f32>().max(0.001);
                            let mut cur_x = bar.left();
                            for (ti, t) in teams.iter().enumerate() {
                                let w = bar.width() * (t.avg_strength_pct / total).clamp(0.0, 1.0);
                                if w > 0.5 {
                                    let end_x = if ti + 1 == teams.len() {
                                        bar.right()
                                    } else {
                                        (cur_x + w).min(bar.right())
                                    };
                                    let cr = CornerRadius {
                                        nw: if ti == 0 { 2 } else { 0 },
                                        sw: if ti == 0 { 2 } else { 0 },
                                        ne: if ti + 1 == teams.len() { 2 } else { 0 },
                                        se: if ti + 1 == teams.len() { 2 } else { 0 },
                                    };
                                    zp.rect_filled(
                                        Rect::from_min_max(Pos2::new(cur_x, bar.top()), Pos2::new(end_x, bar.bottom())),
                                        cr,
                                        t.color,
                                    );
                                    if ti > 0 {
                                        zp.line_segment(
                                            [Pos2::new(cur_x, bar.top()), Pos2::new(cur_x, bar.bottom())],
                                            Stroke::new(1.0, Color32::from_rgb(12, 16, 22)),
                                        );
                                    }
                                    cur_x = end_x;
                                }
                            }
                        } else if teams.len() == 2 {
                            let t0 = &teams[0];
                            let t1 = &teams[1];
                            let lbl0 = team_short_label(&t0.nations, t0.team);
                            let lbl1 = team_short_label(&t1.nations, t1.team);
                            let total = (t0.avg_strength_pct + t1.avg_strength_pct).max(0.001);
                            let t0_share = (t0.avg_strength_pct / total).clamp(0.0, 1.0);
                            zp.text(
                                Pos2::new(rect.center().x, rect.top() + 3.5),
                                Align2::CENTER_TOP,
                                format!("GEFECHTSSTÄRKE {lbl0} vs. {lbl1}"),
                                FontId::proportional(9.4),
                                BRASS_BRIGHT,
                            );
                            let split_x = bar.left() + bar.width() * t0_share;
                            if t0_share > 0.005 {
                                zp.rect_filled(
                                    Rect::from_min_max(bar.min, Pos2::new(split_x, bar.bottom())),
                                    CornerRadius { nw: 2, ne: 0, sw: 2, se: 0 },
                                    t0.color,
                                );
                            }
                            if t0_share < 0.995 {
                                zp.rect_filled(
                                    Rect::from_min_max(Pos2::new(split_x, bar.top()), bar.max),
                                    CornerRadius { nw: 0, ne: 2, sw: 0, se: 2 },
                                    t1.color,
                                );
                            }
                            zp.line_segment(
                                [
                                    Pos2::new(split_x, bar.top() - 1.0),
                                    Pos2::new(split_x, bar.bottom() + 1.0),
                                ],
                                Stroke::new(1.5, Color32::WHITE),
                            );
                        } else {
                            let d_pct = sim.strength_deu_pct.clamp(0.0, 100.0);
                            let r_pct = sim.strength_rus_pct.clamp(0.0, 100.0);
                            let total = (d_pct + r_pct).max(0.001);
                            let deu_share = (d_pct / total).clamp(0.0, 1.0);
                            zp.text(
                                Pos2::new(rect.center().x, rect.top() + 3.5),
                                Align2::CENTER_TOP,
                                format!("GEFECHTSSTÄRKE {} vs. {}", n0.short_code(), n1.short_code()),
                                FontId::proportional(9.4),
                                BRASS_BRIGHT,
                            );
                            let split_x = bar.left() + bar.width() * deu_share;
                            if deu_share > 0.005 {
                                zp.rect_filled(
                                    Rect::from_min_max(bar.min, Pos2::new(split_x, bar.bottom())),
                                    CornerRadius { nw: 2, ne: 0, sw: 2, se: 0 },
                                    deu_accent,
                                );
                            }
                            if deu_share < 0.995 {
                                zp.rect_filled(
                                    Rect::from_min_max(Pos2::new(split_x, bar.top()), bar.max),
                                    CornerRadius { nw: 0, ne: 2, sw: 0, se: 2 },
                                    rus_accent,
                                );
                            }
                            zp.line_segment(
                                [
                                    Pos2::new(split_x, bar.top() - 1.0),
                                    Pos2::new(split_x, bar.bottom() + 1.0),
                                ],
                                Stroke::new(1.5, Color32::WHITE),
                            );
                        }
                    } else {
                        for zone in sim.zones {
                            let owner_col = hud_zone_accent(sim, zone, nations);
                            let border_col = if zone.contested {
                                ORDER_ATTACK_MOVE
                            } else {
                                with_alpha(owner_col, 150)
                            };
                            let pill_w = 76.0;
                            let (zr, zresp) = ui.allocate_exact_size(vec2(pill_w, 30.0), Sense::click());
                            let zp = ui.painter();
                            let bg = if zresp.hovered() {
                                CARD_BG_ACTIVE
                            } else {
                                CARD_BG
                            };
                            zp.rect(
                                zr,
                                CornerRadius::same(4),
                                bg,
                                Stroke::new(if zone.contested { 1.4 } else { 1.0 }, border_col),
                                StrokeKind::Inside,
                            );
                            zp.rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(zr.left() + 1.0, zr.top() + 1.0),
                                    Pos2::new(zr.left() + 4.0, zr.bottom() - 1.0),
                                ),
                                CornerRadius {
                                    nw: 3,
                                    ne: 0,
                                    sw: 3,
                                    se: 0,
                                },
                                owner_col,
                            );
                            let name_clip = Rect::from_min_max(
                                Pos2::new(zr.left() + 7.0, zr.top() + 2.0),
                                Pos2::new(zr.right() - 4.0, zr.bottom() - 8.0),
                            );
                            zp.with_clip_rect(name_clip).text(
                                Pos2::new(zr.left() + 7.0, zr.top() + 4.0),
                                Align2::LEFT_TOP,
                                &zone.name,
                                FontId::proportional(9.4),
                                TEXT_PRIMARY,
                            );
                            let pbar = Rect::from_min_max(
                                Pos2::new(zr.left() + 7.0, zr.bottom() - 7.0),
                                Pos2::new(zr.right() - 5.0, zr.bottom() - 3.8),
                            );
                            zp.rect_filled(pbar, CornerRadius::same(1), Color32::from_rgba_unmultiplied(36, 44, 52, 220));
                            if sim.is_multiplayer {
                                let cs = zone.capture_strength.clamp(0.0, 1.0);
                                if cs > 0.01 {
                                    zp.rect_filled(
                                        Rect::from_min_max(
                                            pbar.min,
                                            Pos2::new(pbar.left() + cs * pbar.width(), pbar.bottom()),
                                        ),
                                        CornerRadius::same(1),
                                        owner_col,
                                    );
                                }
                            } else {
                                let mid_x = pbar.center().x;
                                let pr = zone.capture_progress.clamp(-1.0, 1.0);
                                if pr > 0.01 {
                                    zp.rect_filled(
                                        Rect::from_min_max(
                                            Pos2::new(mid_x, pbar.top()),
                                            Pos2::new(mid_x + pr * pbar.width() * 0.5, pbar.bottom()),
                                        ),
                                        CornerRadius::same(1),
                                        deu_accent,
                                    );
                                } else if pr < -0.01 {
                                    zp.rect_filled(
                                        Rect::from_min_max(
                                            Pos2::new(mid_x + pr * pbar.width() * 0.5, pbar.top()),
                                            Pos2::new(mid_x, pbar.bottom()),
                                        ),
                                        CornerRadius::same(1),
                                        rus_accent,
                                    );
                                }
                            }
                            if zresp.clicked() {
                                actions.push(UiAction::FocusWorldPos(zone.center));
                            }
                        }
                    }

                    ui.separator();

                    // Match clock, prominent PAUSE [Leertaste] toggle & compact speed buttons.
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.spacing_mut().button_padding = vec2(4.0, 1.0);
                        ui.spacing_mut().interact_size = vec2(26.0, 15.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let (clock_txt, clock_col) = if !sim.uses_live_economy {
                                if sim.mission_mode == MissionMode::Defense && sim.prep_time_remaining > 0.0 {
                                    (format!("AUFBAU {}", format_clock(sim.prep_time_remaining)), ORDER_ATTACK_MOVE)
                                } else {
                                    let rem = sim.time_remaining_sec;
                                    let lbl = if sim.mission_mode == MissionMode::Defense { "HALTEN" } else { "RESTZEIT" };
                                    let col = if rem <= 45.0 {
                                        BADGE_BAD
                                    } else if rem <= 120.0 {
                                        ORDER_ATTACK_MOVE
                                    } else {
                                        TEXT_PRIMARY
                                    };
                                    (format!("{lbl} {}", format_clock(rem)), col)
                                }
                            } else {
                                (
                                    format!(
                                        "{} / {}",
                                        format_clock(sim.sim_time_sec),
                                        format_clock(sim.match_duration_sec)
                                    ),
                                    TEXT_PRIMARY,
                                )
                            };
                            ui.label(
                                RichText::new(clock_txt)
                                    .font(FontId::monospace(10.0))
                                    .strong()
                                    .color(clock_col),
                            );

                            let pause_lbl = if paused {
                                "WEITER"
                            } else {
                                "PAUSE"
                            };
                            let (pr, presp) = ui.allocate_exact_size(vec2(68.0, 15.5), Sense::click());
                            let pp = ui.painter();
                            pp.rect(
                                pr,
                                CornerRadius::same(3),
                                if paused {
                                    BRASS_FILL_STRONG
                                } else if presp.hovered() {
                                    CARD_BG_ACTIVE
                                } else {
                                    CARD_BG
                                },
                                Stroke::new(1.1, if paused { BRASS_BRIGHT } else { BORDER_STRONG }),
                                StrokeKind::Inside,
                            );
                            if paused {
                                draw_play_icon(pp, Pos2::new(pr.left() + 9.0, pr.center().y), 7.8, BRASS_BRIGHT);
                            } else {
                                draw_pause_icon(pp, Pos2::new(pr.left() + 9.0, pr.center().y), 8.0, TEXT_PRIMARY);
                            }
                            pp.text(
                                Pos2::new(pr.left() + 17.5, pr.center().y),
                                Align2::LEFT_CENTER,
                                pause_lbl,
                                FontId::monospace(8.4),
                                if paused { BRASS_BRIGHT } else { TEXT_PRIMARY },
                            );
                            if presp.on_hover_text("Pause umschalten [Leertaste]").clicked() {
                                actions.push(UiAction::SetSimSpeed(if paused { 1.0 } else { 0.0 }));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for (lbl, spd) in [("0.5×", 0.5_f32), ("1×", 1.0), ("2×", 2.0), ("4×", 4.0)] {
                                let active = (sim_speed - spd).abs() < 0.05;
                                let btn = egui::Button::new(
                                    RichText::new(lbl)
                                        .font(FontId::monospace(9.0))
                                        .color(if active { BRASS_BRIGHT } else { TEXT_SECONDARY }),
                                )
                                .min_size(vec2(29.0, 15.5))
                                .fill(if active { BRASS_FILL_STRONG } else { CARD_BG })
                                .stroke(Stroke::new(1.0, if active { BRASS } else { BORDER_SUBTLE }));
                                if ui.add(btn).clicked() {
                                    actions.push(UiAction::SetSimSpeed(spd));
                                }
                            }
                        });
                    });

                    ui.separator();

                    // Live Weather Pill (clear / rain / fog / storm + visibility %).
                    let w_col = match sim.weather {
                        WeatherKind::Clear => Color32::from_rgb(134, 212, 248),
                        WeatherKind::LightRain => Color32::from_rgb(148, 184, 218),
                        WeatherKind::DenseFog => Color32::from_rgb(186, 198, 210),
                        WeatherKind::Storm => ORDER_ATTACK_MOVE,
                    };
                    let (wr, _) = ui.allocate_exact_size(vec2(66.0, 30.0), Sense::hover());
                    let wp = ui.painter();
                    wp.rect(
                        wr,
                        CornerRadius::same(4),
                        CARD_BG,
                        Stroke::new(0.9, with_alpha(w_col, 130)),
                        StrokeKind::Inside,
                    );
                    wp.text(
                        Pos2::new(wr.center().x, wr.top() + 3.5),
                        Align2::CENTER_TOP,
                        sim.weather.label_de(biome),
                        FontId::proportional(8.6),
                        w_col,
                    );
                    wp.text(
                        Pos2::new(wr.center().x, wr.bottom() - 3.0),
                        Align2::CENTER_BOTTOM,
                        format!("Sicht {:.0}%", sim.weather_vis_mult * 100.0),
                        FontId::monospace(8.4),
                        TEXT_SECONDARY,
                    );

                    // Command Points (BP) balance & income readout (only in live-economy modes).
                    if sim.uses_live_economy {
                        let (bpr, _) = ui.allocate_exact_size(vec2(66.0, 30.0), Sense::hover());
                        let bpp = ui.painter();
                        bpp.rect(
                            bpr,
                            CornerRadius::same(4),
                            Color32::from_rgba_unmultiplied(36, 30, 18, 224),
                            Stroke::new(1.0, with_alpha(BRASS, 155)),
                            StrokeKind::Inside,
                        );
                        bpp.text(
                            Pos2::new(bpr.center().x, bpr.top() + 3.0),
                            Align2::CENTER_TOP,
                            format!("{:.0} BP", sim.cp_player),
                            FontId::monospace(11.2),
                            BRASS_BRIGHT,
                        );
                        bpp.text(
                            Pos2::new(bpr.center().x, bpr.bottom() - 3.0),
                            Align2::CENTER_BOTTOM,
                            format!("+{:.1}/s", sim.cp_income_per_sec),
                            FontId::monospace(8.8),
                            ORDER_MOVE,
                        );
                    }

                    // Prominent HQ & TECH / SUPPORT [Tab] button.
                    let support_ready = !sim.uses_live_economy
                        && (sim.airstrike_charges_player > 0
                            || (sim.tech_player.has_recon_drone() && sim.drone_cooldown_player <= 0.0));
                    let hq_highlight = hq_open || upgrade_ready || support_ready;
                    let (hqr, hqresp) = ui.allocate_exact_size(vec2(88.0, 30.0), Sense::click());
                    let hqp = ui.painter();
                    hqp.rect(
                        hqr,
                        CornerRadius::same(4),
                        if hq_open {
                            Color32::from_rgb(206, 162, 54)
                        } else if upgrade_ready || support_ready {
                            if hqresp.hovered() {
                                Color32::from_rgba_unmultiplied(204, 158, 52, 118)
                            } else {
                                BRASS_FILL_STRONG
                            }
                        } else if hqresp.hovered() {
                            CARD_BG_ACTIVE
                        } else {
                            CARD_BG
                        },
                        Stroke::new(
                            if hq_highlight { 1.4 } else { 1.0 },
                            if hq_highlight { BRASS_BRIGHT } else { BORDER_STRONG },
                        ),
                        StrokeKind::Inside,
                    );
                    let hq_fg = if hq_open {
                        Color32::from_rgb(16, 18, 22)
                    } else if upgrade_ready || support_ready {
                        BRASS_BRIGHT
                    } else {
                        TEXT_PRIMARY
                    };
                    let top_lbl = if !sim.uses_live_economy {
                        "SUPPORT"
                    } else if upgrade_ready && !hq_open {
                        "HQ & TECH •"
                    } else {
                        "HQ & TECH"
                    };
                    let bot_lbl = if !sim.uses_live_economy {
                        format!("{}× CAS", sim.airstrike_charges_player)
                    } else {
                        "[Tab]".to_string()
                    };
                    hqp.text(
                        Pos2::new(hqr.center().x, hqr.top() + 3.5),
                        Align2::CENTER_TOP,
                        top_lbl,
                        FontId::proportional(10.0),
                        hq_fg,
                    );
                    hqp.text(
                        Pos2::new(hqr.center().x, hqr.bottom() - 3.0),
                        Align2::CENTER_BOTTOM,
                        bot_lbl,
                        FontId::monospace(8.5),
                        if hq_open {
                            Color32::from_rgb(28, 24, 14)
                        } else {
                            TEXT_SECONDARY
                        },
                    );
                    if hqresp.clicked() {
                        actions.push(UiAction::ToggleHqPanel);
                    }

                    ui.separator();

                    if let Some(t1) = right_team_opt {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                let sub_txt = if teams.len() >= 3 {
                                    format!("({}) {}T", t1.alive, teams.len())
                                } else {
                                    format!("({})", t1.alive)
                                };
                                ui.label(RichText::new(sub_txt).font(FontId::monospace(9.6)).color(TEXT_SECONDARY));
                                let val_txt = if use_strength_bar {
                                    format!("{:.0}%", t1.avg_strength_pct)
                                } else {
                                    format!("{:.0}", t1.vp)
                                };
                                ui.label(RichText::new(val_txt).font(FontId::monospace(12.0)).strong().color(t1.color));
                            });
                            let (br, _) = ui.allocate_exact_size(vec2(56.0, 4.0), Sense::hover());
                            let f = if use_strength_bar {
                                (t1.avg_strength_pct / 100.0).clamp(0.0, 1.0)
                            } else {
                                (t1.vp / vp_limit).clamp(0.0, 1.0)
                            };
                            ui.painter().rect_filled(br, CornerRadius::same(1), Color32::from_rgba_unmultiplied(40, 48, 58, 220));
                            if f > 0.005 {
                                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(br.right() - br.width() * f, br.top()), br.max), CornerRadius::same(1), t1.color);
                            }
                        });
                        for &nat in t1.nations.iter().take(if teams.len() == 2 { 3 } else { 1 }) {
                            let (rfr, _) = ui.allocate_exact_size(vec2(15.0, 10.0), Sense::hover());
                            draw_country_flag_styled(ui.painter(), rfr, &nations.get(nat).badge);
                        }
                    } else if !is_multi_slot {
                    // RUS summary.
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("({alive_rus})"))
                                    .font(FontId::monospace(10.0))
                                    .color(TEXT_SECONDARY),
                            );
                            let val_txt = if use_strength_bar {
                                format!("{:.0}%", sim.strength_rus_pct.clamp(0.0, 100.0))
                            } else {
                                format!("{:.0}", sim.vp_rus)
                            };
                            ui.label(
                                RichText::new(val_txt)
                                    .font(FontId::monospace(12.2))
                                    .strong()
                                    .color(rus_accent),
                            );
                        });
                        let (br, _) = ui.allocate_exact_size(vec2(60.0, 4.0), Sense::hover());
                        let f = if use_strength_bar {
                            (sim.strength_rus_pct / 100.0).clamp(0.0, 1.0)
                        } else {
                            (sim.vp_rus / vp_limit).clamp(0.0, 1.0)
                        };
                        ui.painter().rect_filled(
                            br,
                            CornerRadius::same(1),
                            Color32::from_rgba_unmultiplied(40, 48, 58, 220),
                        );
                        if f > 0.005 {
                            ui.painter().rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(br.right() - br.width() * f, br.top()),
                                    br.max,
                                ),
                                CornerRadius::same(1),
                                rus_accent,
                            );
                        }
                    });
                    let (rfr, _) = ui.allocate_exact_size(vec2(22.0, 14.0), Sense::hover());
                    draw_country_flag_styled(ui.painter(), rfr, &rus_cfg.badge);
                    }

                    ui.separator();

                    // FPS & Menu button.
                    ui.label(
                        RichText::new(format!("{fps:.0} FPS"))
                            .font(FontId::monospace(10.0))
                            .color(Color32::from_rgb(156, 224, 146)),
                    );
                    let menu_btn = egui::Button::new(
                        RichText::new("Menü").size(11.0).strong().color(TEXT_PRIMARY),
                    )
                    .min_size(vec2(44.0, 24.0))
                    .fill(CARD_BG)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                    if ui.add(menu_btn).clicked() {
                        actions.push(UiAction::ReturnToMainMenu);
                    }
                });
            });
        });
    area_resp.response.rect.bottom().max(56.0)
}

fn draw_prep_time_banner(
    ctx: &Context,
    remaining_sec: f32,
    top_y: f32,
    actions: &mut Vec<UiAction>,
) -> f32 {
    let clock = format_clock(remaining_sec);
    let area_resp = egui::Area::new(Id::unique("warsim_prep_banner"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, [0.0, top_y])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                Color32::from_rgba_unmultiplied(40, 28, 12, 236),
                Stroke::new(1.4, ORDER_ATTACK_MOVE),
                5,
                Margin::symmetric(14, 5),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.label(
                        RichText::new(format!("VORBEREITUNG: {clock}"))
                            .font(FontId::monospace(12.0))
                            .strong()
                            .color(ORDER_ATTACK_MOVE),
                    );
                    let skip_btn = egui::Button::new(
                        RichText::new("Angriff jetzt starten")
                            .font(FontId::proportional(11.0))
                            .strong()
                            .color(Color32::from_rgb(18, 16, 12)),
                    )
                    .min_size(vec2(132.0, 22.0))
                    .fill(ORDER_ATTACK_MOVE)
                    .stroke(Stroke::new(1.0, BRASS_BRIGHT));
                    if ui.add(skip_btn).clicked() {
                        actions.push(UiAction::SkipPrepTime);
                    }
                });
            });
        });
    area_resp.response.rect.bottom().max(top_y)
}

fn draw_command_banner(ctx: &Context, command_mode: &CommandMode, y: f32) {
    let (label, color) = match command_mode {
        CommandMode::None => return,
        CommandMode::AttackMove => {
            ("ANGRIFFSMARSCH [F]: Rechtsklick Ziel | Esc Abbrechen", ORDER_ATTACK_MOVE)
        }
        CommandMode::Reverse => {
            ("RÜCKWÄRTS [R]: Rechtsklick Ziel | Esc Abbrechen", ORDER_REVERSE)
        }
        CommandMode::FirePosition { smoke: false } => {
            ("FEUERBEFEHL [B]: Rechtsklick Ziel | Esc Abbrechen", ORDER_FIRE_POS)
        }
        CommandMode::FirePosition { smoke: true } => {
            ("NEBEL-ARTILLERIE: Rechtsklick Ziel | Esc Abbrechen", ORDER_SMOKE)
        }
        CommandMode::AirStrike { .. } => {
            ("LUFTSCHLAG: Links- oder Rechtsklick Zielgebiet | Esc Abbrechen", ORDER_AIRSTRIKE)
        }
        CommandMode::CommanderTarget(_) => {
            ("KOMMANDEUR-ZIEL: Links- oder Rechtsklick Zielpunkt | Esc Abbrechen", ORDER_COMMANDER)
        }
        CommandMode::ReconDrone => {
            ("AUFKLÄRUNGSDROHNE [N]: Links- oder Rechtsklick Zielgebiet | Esc Abbrechen", ORDER_COMMANDER)
        }
        CommandMode::LayMinefield => {
            ("MINENFELD LEGEN [M]: Links- oder Rechtsklick Zielpunkt | Esc Abbrechen", ORDER_ATTACK_MOVE)
        }
        CommandMode::DeployBridge => {
            ("BRÜCKE LEGEN [P]: Klicke auf Flussufer / schmale Wasserstelle (Rechtsklick = Abbruch)", Color32::from_rgb(198, 176, 86))
        }
    };

    egui::Area::new(Id::unique("warsim_command_banner"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, [0.0, y])
        .interactable(false)
        .show(ctx, |ui| {
            glass_frame(
                Color32::from_rgba_unmultiplied(15, 20, 26, 232),
                Stroke::new(1.4, color),
                5,
                Margin::symmetric(14, 5),
            )
            .show(ui, |ui| {
                ui.label(
                    RichText::new(label)
                        .font(FontId::proportional(11.5))
                        .strong()
                        .color(color),
                );
            });
        });
}

// ---------------------------------------------------------------------------
// Left Tabbed Panel (Züge | Kommandeur)
// ---------------------------------------------------------------------------

fn find_taskforce_for_slot<'a>(
    sim: &'a SimHudView<'_>,
    slot: usize,
) -> Option<&'a CommanderTaskforce> {
    let slot_keys = ["alpha", "bravo", "charlie", "delta"];
    let player_tfs: Vec<&CommanderTaskforce> = sim
        .taskforces
        .iter()
        .filter(|tf| tf.nation == sim.player_nation)
        .collect();
    if let Some(tf) = player_tfs
        .iter()
        .copied()
        .find(|tf| tf.name.to_ascii_lowercase().contains(slot_keys[slot]))
    {
        return Some(tf);
    }
    // Fallback: match remaining unnamed taskforces by index without duplicating named matches.
    let mut unmatched = player_tfs.into_iter().filter(|tf| {
        let lower = tf.name.to_ascii_lowercase();
        !slot_keys.iter().any(|k| lower.contains(k))
    });
    let named_mask: [bool; 4] = [0, 1, 2, 3].map(|i| {
        sim.taskforces.iter().any(|tf| {
            let own = if sim.is_multiplayer {
                tf.owner == sim.local_player_id
            } else {
                tf.nation == sim.player_nation
            };
            own && tf.name.to_ascii_lowercase().contains(slot_keys[i])
        })
    });
    for i in 0..=slot {
        if named_mask[i] {
            continue;
        }
        let next = unmatched.next();
        if i == slot {
            return next;
        }
    }
    None
}

fn draw_left_tactical_panel(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    selected: &[UnitId],
    command_mode: &CommandMode,
    top_y: f32,
    actions: &mut Vec<UiAction>,
) {
    let screen = ctx.content_rect();
    let panel_w = 268.0;
    let max_h = (screen.height() - top_y - 64.0).clamp(180.0, 560.0);
    let cfg = get_nation_cfg(sim.player_nation, nations);
    let accent = color_from_rgb01(cfg.badge.accent_color);

    let tab_id = Id::unique("warsim_left_panel_tab");
    let mut active_tab = ctx.data_mut(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);

    egui::Area::new(Id::unique("warsim_platoon_roster"))
        .order(Order::Foreground)
        .anchor(Align2::LEFT_TOP, [10.0, top_y])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG,
                Stroke::new(1.0, BORDER_SUBTLE),
                6,
                Margin::symmetric(8, 8),
            )
            .show(ui, |ui| {
                ui.set_width(panel_w);

                // Tab bar: Züge | Kommandeur.
                ui.horizontal(|ui| {
                    let (fr, _) = ui.allocate_exact_size(vec2(16.0, 10.5), Sense::hover());
                    draw_country_flag_styled(ui.painter(), fr, &cfg.badge);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let tw = (panel_w - 28.0) * 0.5;
                    for (idx, lbl) in [(0usize, "Züge"), (1usize, "Kommandeur")] {
                        let is_act = active_tab == idx;
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .font(FontId::proportional(10.8))
                                .strong()
                                .color(if is_act { BRASS_BRIGHT } else { TEXT_SECONDARY }),
                        )
                        .min_size(vec2(tw, 22.0))
                        .fill(if is_act { BRASS_FILL_STRONG } else { CARD_BG })
                        .stroke(Stroke::new(
                            if is_act { 1.2 } else { 0.8 },
                            if is_act { BRASS } else { BORDER_SUBTLE },
                        ));
                        if ui.add(btn).clicked() {
                            active_tab = idx;
                        }
                    }
                });
                ctx.data_mut(|d| d.insert_temp(tab_id, active_tab));
                ui.add_space(4.0);

                // Always-visible HQ & Techtree / Support button.
                let hq_lbl = if sim.uses_live_economy {
                    format!("HQ & TECHTREE [Tab] · {:.0} BP", sim.cp_player)
                } else {
                    format!("LUFTSCHLAG & DOKTRIN [Tab] · {}× CAS", sim.airstrike_charges_player)
                };
                let hq_btn = egui::Button::new(
                    RichText::new(hq_lbl)
                    .font(FontId::proportional(10.2))
                    .strong()
                    .color(Color32::from_rgb(16, 18, 22)),
                )
                .min_size(vec2(panel_w, 24.0))
                .fill(Color32::from_rgb(206, 162, 54))
                .stroke(Stroke::new(1.0, BRASS_BRIGHT));
                if ui.add(hq_btn).clicked() {
                    actions.push(UiAction::ToggleHqPanel);
                }
                ui.add_space(4.0);

                ScrollArea::vertical()
                    .id_salt("warsim_roster_scroll")
                    .max_height(max_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if active_tab == 0 {
                            draw_platoon_roster_tab(
                                ctx,
                                ui,
                                sim,
                                cfg,
                                accent,
                                panel_w,
                                selected,
                                actions,
                            );
                        } else {
                            draw_commander_tab(
                                ui,
                                sim,
                                accent,
                                panel_w,
                                selected,
                                command_mode,
                                actions,
                            );
                        }
                    });
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn draw_platoon_roster_tab(
    ctx: &Context,
    ui: &mut egui::Ui,
    sim: &SimHudView<'_>,
    cfg: &NationConfig,
    accent: Color32,
    panel_w: f32,
    selected: &[UnitId],
    actions: &mut Vec<UiAction>,
) {
    let shift = ctx.input(|i| i.modifiers.shift);
    let row_w = panel_w - 6.0;
    for platoon in sim.platoons.iter().filter(|p| {
        if sim.is_multiplayer {
            p.owner == sim.local_player_id
        } else {
            p.nation == sim.player_nation
        }
    }) {
        let alive_ids: Vec<UnitId> = platoon
            .unit_ids
            .iter()
            .copied()
            .filter(|id| find_unit(sim.units, *id).is_some_and(|u| u.alive))
            .collect();
        let all_selected =
            !alive_ids.is_empty() && alive_ids.iter().all(|id| selected.contains(id));

        // Clickable platoon header.
        let (hr, hresp) = ui.allocate_exact_size(vec2(row_w, 30.0), Sense::click());
        let hp = ui.painter();
        hp.rect(
            hr,
            CornerRadius::same(4),
            if all_selected {
                BRASS_FILL
            } else if hresp.hovered() {
                CARD_BG_ACTIVE
            } else {
                Color32::from_rgba_unmultiplied(24, 32, 42, 224)
            },
            Stroke::new(1.0, if all_selected { BRASS } else { with_alpha(accent, 110) }),
            StrokeKind::Inside,
        );
        let pf = Rect::from_min_size(Pos2::new(hr.left() + 6.0, hr.top() + 5.5), vec2(14.0, 9.0));
        draw_country_flag_styled(hp, pf, &cfg.badge);
        hp.text(
            Pos2::new(pf.right() + 5.0, hr.top() + 3.5),
            Align2::LEFT_TOP,
            &platoon.name,
            FontId::proportional(11.0),
            TEXT_PRIMARY,
        );
        hp.text(
            Pos2::new(hr.right() - 6.0, hr.top() + 3.5),
            Align2::RIGHT_TOP,
            format!("{}/{}", alive_ids.len(), platoon.unit_ids.len()),
            FontId::monospace(9.5),
            if alive_ids.is_empty() { BADGE_BAD } else { TEXT_SECONDARY },
        );
        hp.text(
            Pos2::new(hr.left() + 6.0, hr.bottom() - 3.0),
            Align2::LEFT_BOTTOM,
            &platoon.role_summary,
            FontId::proportional(9.2),
            TEXT_MUTED,
        );
        if hresp.clicked() && !alive_ids.is_empty() {
            actions.push(UiAction::SelectUnits(alive_ids.clone(), shift));
        }

        // Unit rows.
        for uid in &platoon.unit_ids {
            let Some(u) = find_unit(sim.units, *uid) else {
                continue;
            };
            let is_sel = selected.contains(&u.id);
            let (rr, rresp) = ui.allocate_exact_size(
                vec2(row_w, 21.0),
                if u.alive { Sense::click() } else { Sense::hover() },
            );
            let rp = ui.painter();
            let row_bg = if !u.alive {
                Color32::from_rgba_unmultiplied(16, 18, 22, 130)
            } else if is_sel {
                Color32::from_rgba_unmultiplied(196, 152, 52, 62)
            } else if rresp.hovered() {
                Color32::from_rgba_unmultiplied(36, 46, 58, 210)
            } else {
                Color32::from_rgba_unmultiplied(16, 22, 29, 175)
            };
            rp.rect(
                rr,
                CornerRadius::same(3),
                row_bg,
                if is_sel {
                    Stroke::new(1.0, BRASS)
                } else {
                    Stroke::new(0.6, Color32::from_rgba_unmultiplied(90, 108, 124, 48))
                },
                StrokeKind::Inside,
            );

            // Role badge.
            let rc = if u.alive {
                role_color(u.archetype.role)
            } else {
                TEXT_MUTED
            };
            let tag_r = Rect::from_min_size(Pos2::new(rr.left() + 4.0, rr.center().y - 6.5), vec2(32.0, 13.0));
            rp.rect_filled(tag_r, CornerRadius::same(2), with_alpha(rc, 34));
            rp.text(
                tag_r.center(),
                Align2::CENTER_CENTER,
                u.archetype.role.short_tag_de(),
                FontId::monospace(8.2),
                rc,
            );

            // Callsign.
            rp.text(
                Pos2::new(tag_r.right() + 5.0, rr.center().y),
                Align2::LEFT_CENTER,
                &u.callsign,
                FontId::proportional(10.5),
                if u.alive { TEXT_PRIMARY } else { TEXT_MUTED },
            );

            if !u.alive {
                rp.text(
                    Pos2::new(rr.right() - 6.0, rr.center().y),
                    Align2::RIGHT_CENTER,
                    "AUSG",
                    FontId::monospace(8.5),
                    Color32::from_rgb(160, 82, 82),
                );
                continue;
            }

            // Tiny embarked/garrison/air tag.
            let extra_tag = if u.is_embarked() {
                Some(("AUFG", Color32::from_rgb(125, 211, 252)))
            } else if u.garrisoned_building.is_some() {
                Some(("HAUS", Color32::from_rgb(134, 239, 172)))
            } else if u.archetype.role.is_air() {
                Some(("LUFT", Color32::from_rgb(132, 188, 252)))
            } else {
                None
            };
            if let Some((txt, tc)) = extra_tag {
                rp.text(
                    Pos2::new(rr.right() - 56.0, rr.center().y),
                    Align2::RIGHT_CENTER,
                    txt,
                    FontId::monospace(7.8),
                    tc,
                );
            }

            // HP bar.
            let hpf = u.hp_frac();
            let hbr = Rect::from_min_size(Pos2::new(rr.right() - 50.0, rr.center().y - 2.5), vec2(36.0, 5.0));
            draw_bar(
                rp,
                hbr,
                hpf,
                hp_color(hpf),
                Color32::from_rgba_unmultiplied(36, 44, 52, 220),
            );

            // Morale dot.
            rp.circle_filled(
                Pos2::new(rr.right() - 7.5, rr.center().y),
                3.2,
                morale_color(u.morale_state()),
            );

            if rresp.double_clicked() {
                actions.push(UiAction::SelectUnits(vec![u.id], false));
                actions.push(UiAction::FocusWorldPos([u.pos[0], u.pos[2]]));
            } else if rresp.clicked() {
                actions.push(UiAction::SelectUnits(vec![u.id], shift));
            }
        }
        ui.add_space(4.0);
    }
}

fn draw_commander_tab(
    ui: &mut egui::Ui,
    sim: &SimHudView<'_>,
    _accent: Color32,
    panel_w: f32,
    selected: &[UnitId],
    command_mode: &CommandMode,
    actions: &mut Vec<UiAction>,
) {
    let card_w = panel_w - 6.0;
    let has_friendly_sel = selected.iter().any(|id| {
        find_unit(sim.units, *id).is_some_and(|u| u.alive && u.nation == sim.player_nation)
    });
    let unassigned_cnt = sim
        .units
        .iter()
        .filter(|u| {
            u.nation == sim.player_nation
                && u.alive
                && !u.is_embarked()
                && !u.archetype.role.is_strike_aircraft()
                && u.taskforce_id.is_none()
        })
        .count();
    let any_player_tf = sim.taskforces.iter().any(|t| {
        if sim.is_multiplayer {
            t.owner == sim.local_player_id
        } else {
            t.nation == sim.player_nation
        }
    });

    ui.label(
        RichText::new("KAMPFGRUPPEN-KOMMANDEUR")
            .font(FontId::proportional(9.8))
            .strong()
            .color(BRASS_BRIGHT),
    );
    ui.label(
        RichText::new("Verbundwaffen-Zugführer mit Aufklärung, Flanken & Deckung.")
            .font(FontId::proportional(9.0))
            .color(TEXT_MUTED),
    );
    ui.add_space(4.0);

    // Quick organization buttons.
    let auto_btn = egui::Button::new(
        RichText::new("Auto-Einteilung (Alle)")
            .font(FontId::proportional(10.6))
            .strong()
            .color(Color32::from_rgb(16, 18, 22)),
    )
    .min_size(vec2(card_w, 24.0))
    .fill(Color32::from_rgb(206, 162, 54))
    .stroke(Stroke::new(1.0, BRASS_BRIGHT));
    if ui
        .add(auto_btn)
        .on_hover_text("Teilt alle freien & aktiven Einheiten ausgewogen in Panzerstoß, Flanke/Aufklärung & Feuerunterstützung ein.")
        .clicked()
    {
        actions.push(UiAction::AutoOrganizeTaskforces);
    }
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let half_w = (card_w - 4.0) * 0.5;
        let res_btn = egui::Button::new(
            RichText::new(format!("+ Reserve ({unassigned_cnt})"))
                .font(FontId::proportional(9.6))
                .strong()
                .color(if unassigned_cnt > 0 { ORDER_COMMANDER } else { TEXT_MUTED }),
        )
        .min_size(vec2(half_w, 21.0))
        .fill(if unassigned_cnt > 0 {
            with_alpha(ORDER_COMMANDER, 38)
        } else {
            CARD_BG_MUTED
        })
        .stroke(Stroke::new(
            0.9,
            if unassigned_cnt > 0 { ORDER_COMMANDER } else { BORDER_SUBTLE },
        ));
        if ui.add_enabled(unassigned_cnt > 0, res_btn).clicked() {
            actions.push(UiAction::AssignUnassignedToTaskforces);
        }

        let clear_btn = egui::Button::new(
            RichText::new("Alle frei")
                .font(FontId::proportional(9.6))
                .color(if any_player_tf { BADGE_BAD } else { TEXT_MUTED }),
        )
        .min_size(vec2(half_w, 21.0))
        .fill(CARD_BG_MUTED)
        .stroke(Stroke::new(
            0.8,
            if any_player_tf {
                with_alpha(BADGE_BAD, 110)
            } else {
                BORDER_SUBTLE
            },
        ));
        if ui.add_enabled(any_player_tf, clear_btn).clicked() {
            actions.push(UiAction::DisbandAllTaskforces);
        }
    });
    ui.add_space(6.0);

    let slot_defs = [
        ("KG Alpha", CommanderStance::Assault),
        ("KG Bravo", CommanderStance::Flank),
        ("KG Charlie", CommanderStance::FireSupport),
        ("KG Delta", CommanderStance::Defend),
    ];

    for (slot, (slot_name, default_stance)) in slot_defs.iter().copied().enumerate() {
        let tf_opt = find_taskforce_for_slot(sim, slot);
        let tf_col = taskforce_color(slot);
        let border_col = match tf_opt {
            Some(tf) if matches!(command_mode, CommandMode::CommanderTarget(id) if *id == tf.id) => {
                ORDER_COMMANDER
            }
            Some(_) => with_alpha(tf_col, 155),
            None => BORDER_SUBTLE,
        };

        Frame::new()
            .fill(CARD_BG)
            .stroke(Stroke::new(1.0, border_col))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(7, 6))
            .show(ui, |ui| {
                let inner_w = card_w - 14.0;
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);

                let cur_stance = tf_opt.map(|tf| tf.stance).unwrap_or(default_stance);

                // Header with color swatch, slot name + role label, count, and "+ Auswahl".
                ui.allocate_ui_with_layout(
                    vec2(inner_w, 28.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let (sr, _) = ui.allocate_exact_size(vec2(3.5, 22.0), Sense::hover());
                        ui.painter().rect_filled(sr, CornerRadius::same(2), tf_col);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let title = match tf_opt {
                                Some(tf) if !tf.role_label.is_empty() => {
                                    format!("{slot_name} · {}", tf.role_label)
                                }
                                _ => slot_name.to_string(),
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title)
                                        .font(FontId::proportional(10.6))
                                        .strong()
                                        .color(if tf_opt.is_some() { tf_col } else { TEXT_PRIMARY }),
                                )
                                .truncate(),
                            );
                            let sub = match tf_opt {
                                Some(tf) => {
                                    let alive_cnt = tf
                                        .unit_ids
                                        .iter()
                                        .filter(|id| {
                                            find_unit(sim.units, **id).is_some_and(|u| u.alive)
                                        })
                                        .count();
                                    format!("{alive_cnt}/16 Einh.")
                                }
                                None => "Nicht zugeteilt".to_string(),
                            };
                            ui.label(
                                RichText::new(sub)
                                    .font(FontId::monospace(8.4))
                                    .color(TEXT_MUTED),
                            );
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let assign_btn = egui::Button::new(
                                RichText::new("+ Auswahl")
                                    .font(FontId::proportional(9.4))
                                    .strong()
                                    .color(if has_friendly_sel { BRASS_BRIGHT } else { TEXT_MUTED }),
                            )
                            .min_size(vec2(62.0, 20.0))
                            .fill(if has_friendly_sel { BRASS_FILL } else { CARD_BG_MUTED })
                            .stroke(Stroke::new(
                                1.0,
                                if has_friendly_sel { BRASS } else { BORDER_SUBTLE },
                            ));
                            if ui.add_enabled(has_friendly_sel, assign_btn).clicked() {
                                actions.push(UiAction::AssignTaskforce {
                                    slot,
                                    stance: cur_stance,
                                });
                            }
                        });
                    },
                );

                if let Some(tf) = tf_opt {
                    ui.add_space(3.0);

                    // Role composition summary pills.
                    let mut role_counts: Vec<(UnitRole, usize)> = Vec::new();
                    for uid in &tf.unit_ids {
                        if let Some(u) = find_unit(sim.units, *uid)
                            && u.alive
                        {
                            if let Some((_, cnt)) =
                                role_counts.iter_mut().find(|(r, _)| *r == u.archetype.role)
                            {
                                *cnt += 1;
                            } else {
                                role_counts.push((u.archetype.role, 1));
                            }
                        }
                    }
                    if !role_counts.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
                            for (role, cnt) in role_counts {
                                let rc = role_color(role);
                                let txt = format!("{cnt} {}", role.short_tag_de());
                                let g = ui.painter().layout_no_wrap(
                                    txt,
                                    FontId::monospace(8.0),
                                    rc,
                                );
                                let (pr, _) =
                                    ui.allocate_exact_size(g.size() + vec2(6.0, 3.0), Sense::hover());
                                ui.painter().rect(
                                    pr,
                                    CornerRadius::same(2),
                                    with_alpha(rc, 30),
                                    Stroke::new(0.7, with_alpha(rc, 130)),
                                    StrokeKind::Inside,
                                );
                                ui.painter().galley(pr.min + vec2(3.0, 1.5), g, rc);
                            }
                        });
                        ui.add_space(2.0);
                    }

                    // Individual unit chips with 1-click remove '×'.
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
                        for uid in tf.unit_ids.iter().copied() {
                            let Some(u) = find_unit(sim.units, uid) else {
                                continue;
                            };
                            if !u.alive {
                                continue;
                            }
                            let chip_sel = selected.contains(&uid);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 1.0;
                                let ub = egui::Button::new(
                                    RichText::new(&u.callsign)
                                        .font(FontId::monospace(7.9))
                                        .color(if chip_sel { BRASS_BRIGHT } else { TEXT_SECONDARY }),
                                )
                                .min_size(vec2(10.0, 15.0))
                                .fill(if chip_sel { BRASS_FILL_STRONG } else { CARD_BG_MUTED })
                                .stroke(Stroke::new(0.6, if chip_sel { BRASS } else { BORDER_SUBTLE }));
                                if ui.add(ub).clicked() {
                                    actions.push(UiAction::SelectUnits(vec![uid], false));
                                    actions.push(UiAction::FocusWorldPos([u.pos[0], u.pos[2]]));
                                }
                                let xb = egui::Button::new(
                                    RichText::new("×")
                                        .font(FontId::monospace(8.2))
                                        .color(BADGE_BAD),
                                )
                                .min_size(vec2(12.0, 15.0))
                                .fill(CARD_BG_MUTED)
                                .stroke(Stroke::new(0.6, with_alpha(BADGE_BAD, 90)));
                                if ui.add(xb).on_hover_text("Aus KG entfernen").clicked() {
                                    actions.push(UiAction::RemoveUnitFromTaskforce(uid));
                                }
                            });
                        }
                    });
                    ui.add_space(3.0);

                    // 5 stance buttons (Angriff | Halten | Flanke | Aufkl. | Feuer).
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let st_w = (inner_w - 8.0) / 5.0;
                        for st in CommanderStance::all().iter().copied() {
                            let active = tf.stance == st;
                            let btn = egui::Button::new(
                                RichText::new(st.label_de())
                                    .font(FontId::proportional(8.4))
                                    .strong()
                                    .color(if active { BRASS_BRIGHT } else { TEXT_SECONDARY }),
                            )
                            .min_size(vec2(st_w, 19.0))
                            .fill(if active { BRASS_FILL_STRONG } else { CARD_BG_MUTED })
                            .stroke(Stroke::new(
                                if active { 1.1 } else { 0.8 },
                                if active { BRASS } else { BORDER_SUBTLE },
                            ));
                            if ui.add(btn).on_hover_text(st.desc_de()).clicked() && tf.stance != st {
                                actions.push(UiAction::SetTaskforceStance(tf.id, st));
                            }
                        }
                    });

                    ui.add_space(3.0);

                    // 1-Click Zone Objective pills + custom map point button.
                    let targeting = matches!(command_mode, CommandMode::CommanderTarget(id) if *id == tf.id);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.5;
                        let z_count = sim.zones.len();
                        let total_btns = z_count + 1;
                        let bw = (inner_w - (total_btns.saturating_sub(1) as f32 * 2.5))
                            / total_btns.max(1) as f32;
                        for z in sim.zones {
                            let active = tf.target_zone == Some(z.id);
                            let zb = egui::Button::new(
                                RichText::new(zone_short_label(&z.name))
                                    .font(FontId::proportional(8.6))
                                    .strong()
                                    .color(if active { tf_col } else { TEXT_SECONDARY }),
                            )
                            .min_size(vec2(bw, 19.0))
                            .fill(if active {
                                with_alpha(tf_col, 44)
                            } else {
                                CARD_BG_MUTED
                            })
                            .stroke(Stroke::new(
                                if active { 1.1 } else { 0.8 },
                                if active { tf_col } else { BORDER_SUBTLE },
                            ));
                            if ui.add(zb).on_hover_text(format!("Ziel: {}", z.name)).clicked() {
                                actions.push(UiAction::SetTaskforceZone(tf.id, z.id));
                            }
                        }
                        let pt_btn = egui::Button::new(
                            RichText::new("Punkt")
                                .font(FontId::proportional(8.6))
                                .strong()
                                .color(if targeting { ORDER_COMMANDER } else { TEXT_PRIMARY }),
                        )
                        .min_size(vec2(bw, 19.0))
                        .fill(if targeting {
                            with_alpha(ORDER_COMMANDER, 58)
                        } else {
                            CARD_BG_ACTIVE
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if targeting { ORDER_COMMANDER } else { BORDER_SUBTLE },
                        ));
                        if ui
                            .add(pt_btn)
                            .on_hover_text("Freien Zielpunkt auf der Karte anklicken")
                            .clicked()
                        {
                            let next = if targeting {
                                CommandMode::None
                            } else {
                                CommandMode::CommanderTarget(tf.id)
                            };
                            actions.push(UiAction::SetCommandMode(next));
                        }
                    });

                    ui.add_space(3.0);

                    // Action row: Wählen | Fokus | Auflösen.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let aw = (inner_w - 6.0) / 3.0;
                        let sel_btn = egui::Button::new(
                            RichText::new("Wählen")
                                .font(FontId::proportional(9.0))
                                .color(TEXT_PRIMARY),
                        )
                        .min_size(vec2(aw, 19.0))
                        .fill(CARD_BG_MUTED)
                        .stroke(Stroke::new(0.8, BORDER_SUBTLE));
                        if ui.add(sel_btn).clicked() {
                            actions.push(UiAction::SelectTaskforce(tf.id));
                        }

                        let foc_btn = egui::Button::new(
                            RichText::new("Fokus")
                                .font(FontId::proportional(9.0))
                                .color(tf_col),
                        )
                        .min_size(vec2(aw, 19.0))
                        .fill(CARD_BG_MUTED)
                        .stroke(Stroke::new(0.8, with_alpha(tf_col, 110)));
                        if ui.add(foc_btn).clicked() {
                            let target = taskforce_centroid(tf, sim.units).unwrap_or(tf.objective_xz);
                            actions.push(UiAction::FocusWorldPos(target));
                        }

                        let dis_btn = egui::Button::new(
                            RichText::new("Auflösen")
                                .font(FontId::proportional(9.0))
                                .color(BADGE_BAD),
                        )
                        .min_size(vec2(aw, 19.0))
                        .fill(CARD_BG_MUTED)
                        .stroke(Stroke::new(0.8, with_alpha(BADGE_BAD, 110)));
                        if ui.add(dis_btn).clicked() {
                            actions.push(UiAction::DisbandTaskforce(tf.id));
                        }
                    });

                    ui.add_space(2.0);
                    let status = if tf.status_text.is_empty() {
                        "Bereit — warte auf Befehl"
                    } else {
                        tf.status_text.as_str()
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(status)
                                .font(FontId::proportional(8.8))
                                .color(TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                }
            });
        ui.add_space(4.0);
    }
}

// ---------------------------------------------------------------------------
// HQ & Techtree Overlay Drawer
// ---------------------------------------------------------------------------

fn draw_hq_drawer(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    actions: &mut Vec<UiAction>,
) {
    draw_scrim(ctx, "warsim_hq_scrim");

    let cfg = get_nation_cfg(sim.player_nation, nations);
    let accent = color_from_rgb01(cfg.badge.accent_color);
    let screen = ctx.content_rect();
    let drawer_w = 820.0_f32.min((screen.width() - 40.0).max(520.0));
    let body_max_h = (screen.height() - 186.0).max(260.0);

    let tab_id = Id::unique("warsim_hq_tab");
    let mut active_tab = ctx.data_mut(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);
    let upgrade_ready = can_afford_any_upgrade(sim);
    let max_tier = sim.tech_player.max_unlocked_tier();

    egui::Area::new(Id::unique("warsim_hq_drawer"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 6.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.4, with_alpha(BRASS, 185)),
                8,
                Margin::symmetric(18, 14),
            )
            .show(ui, |ui| {
                ui.set_width(drawer_w);

                // Header bar.
                ui.horizontal(|ui| {
                    let (fr, _) = ui.allocate_exact_size(vec2(32.0, 20.0), Sense::hover());
                    draw_country_flag_styled(ui.painter(), fr, &cfg.badge);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new(if sim.uses_live_economy {
                                "HAUPTQUARTIER & TECHNOLOGIE"
                            } else {
                                "EINSATZ-UNTERSTÜTZUNG & DOKTRINEN"
                            })
                                .font(FontId::proportional(16.0))
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(if sim.uses_live_economy {
                                format!(
                                    "{}  •  Freigeschaltet: {}",
                                    cfg.display_name,
                                    tech_tier_label_de(max_tier)
                                )
                            } else {
                                format!(
                                    "{}  •  {} (Feste Streitmacht)",
                                    cfg.display_name,
                                    sim.mission_mode.label_de()
                                )
                            })
                            .font(FontId::proportional(10.5))
                            .color(accent),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let close_btn = egui::Button::new(
                            RichText::new("Schließen [Tab]")
                                .font(FontId::proportional(11.2))
                                .strong()
                                .color(TEXT_PRIMARY),
                        )
                        .min_size(vec2(108.0, 28.0))
                        .fill(CARD_BG)
                        .stroke(Stroke::new(1.0, BORDER_STRONG));
                        if ui.add(close_btn).clicked() {
                            actions.push(UiAction::ToggleHqPanel);
                        }

                        if sim.uses_live_economy {
                            ui.add_space(6.0);
                            Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(36, 30, 18, 232))
                                .stroke(Stroke::new(1.0, BRASS))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(10, 4))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{:.0} BP", sim.cp_player))
                                                .font(FontId::monospace(13.0))
                                                .strong()
                                                .color(BRASS_BRIGHT),
                                        );
                                        ui.label(
                                            RichText::new(format!("+{:.1}/s", sim.cp_income_per_sec))
                                                .font(FontId::monospace(10.5))
                                                .color(ORDER_MOVE),
                                        );
                                    });
                                });
                        }
                    });
                });

                ui.add_space(8.0);

                if !sim.uses_live_economy {
                    let inner_w = drawer_w - 18.0;
                    // Drone strip (free in fixed-force mode when doctrine chosen!).
                    let drone_unlocked = sim.tech_player.has_recon_drone();
                    let drone_ready = drone_unlocked && sim.drone_cooldown_player <= 0.0;
                    let strip_w = (inner_w - 20.0).max(320.0);
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(18, 30, 38, 224))
                        .stroke(Stroke::new(1.0, if drone_ready { ORDER_COMMANDER } else { BORDER_SUBTLE }))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(strip_w);
                            ui.horizontal_top(|ui| {
                                ui.allocate_ui_with_layout(
                                    vec2((strip_w - 144.0).max(200.0), 38.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.label(
                                            RichText::new("AUFKLÄRUNGSDROHNE [N]")
                                                .font(FontId::proportional(11.2))
                                                .strong()
                                                .color(if drone_unlocked { ORDER_COMMANDER } else { TEXT_MUTED }),
                                        );
                                        let sub = if !drone_unlocked {
                                            "Nicht im Start-Team gewählt (Doktrin III: Drohne).".to_string()
                                        } else if sim.drones.iter().any(|d| d.nation == sim.player_nation) {
                                            "Drohne bereits im Einsatz (max. 1 aktiv, Flak-anfällig).".to_string()
                                        } else if sim.drone_cooldown_player > 0.0 {
                                            format!("Bereit in {:.0} s · 380 m Sektor, spottet Minen (160 m)", sim.drone_cooldown_player)
                                        } else {
                                            "Einsatzbereit · Kreist 35 s (380 m Sektor, durch Flak abschießbar)".to_string()
                                        };
                                        ui.label(RichText::new(sub).font(FontId::proportional(9.4)).color(TEXT_SECONDARY));
                                    },
                                );
                                ui.allocate_ui_with_layout(
                                    vec2(136.0, 38.0),
                                    Layout::right_to_left(Align::Center),
                                    |ui| {
                                        let active_drone = sim.drones.iter().any(|d| d.nation == sim.player_nation);
                                        let lbl = if !drone_unlocked {
                                            "Nicht gewählt"
                                        } else if active_drone {
                                            "Aktiv"
                                        } else if sim.drone_cooldown_player > 0.0 {
                                            "Lädt..."
                                        } else {
                                            "Drohne starten [N]"
                                        };
                                        let can_launch = drone_ready && !active_drone;
                                        let btn = egui::Button::new(
                                            RichText::new(lbl)
                                                .font(FontId::proportional(10.2))
                                                .strong()
                                                .color(if can_launch { Color32::from_rgb(12, 20, 24) } else { TEXT_MUTED }),
                                        )
                                        .min_size(vec2(128.0, 26.0))
                                        .fill(if can_launch { ORDER_COMMANDER } else { CARD_BG_MUTED });
                                        if ui.add_enabled(can_launch, btn).clicked() {
                                            actions.push(UiAction::StartReconDroneMode);
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);

                    // CAS Airstrike quota card.
                    let strike_arch = cfg.units.iter().find(|a| a.role.is_strike_aircraft());
                    let cas_ready = sim.airstrike_charges_player > 0 && strike_arch.is_some();
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(36, 22, 18, 224))
                        .stroke(Stroke::new(1.0, if cas_ready { ORDER_AIRSTRIKE } else { BORDER_SUBTLE }))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(strip_w);
                            ui.horizontal_top(|ui| {
                                ui.allocate_ui_with_layout(
                                    vec2((strip_w - 144.0).max(200.0), 38.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        let name = strike_arch.map_or("CAS-Luftschlag", |a| a.name.as_str());
                                        ui.label(
                                            RichText::new(format!("LUFTSCHLAG-KONTINGENT: {name}"))
                                                .font(FontId::proportional(11.2))
                                                .strong()
                                                .color(if cas_ready { ORDER_AIRSTRIKE } else { TEXT_MUTED }),
                                        );
                                        ui.label(
                                            RichText::new(format!("Verfügbare Einsätze: {}×", sim.airstrike_charges_player))
                                                .font(FontId::monospace(9.8))
                                                .color(if cas_ready { BRASS_BRIGHT } else { TEXT_MUTED }),
                                        );
                                    },
                                );
                                ui.allocate_ui_with_layout(
                                    vec2(136.0, 38.0),
                                    Layout::right_to_left(Align::Center),
                                    |ui| {
                                        let btn = egui::Button::new(
                                            RichText::new(if cas_ready { "Luftschlag wählen" } else { "Aufgebraucht" })
                                                .font(FontId::proportional(10.2))
                                                .strong()
                                                .color(if cas_ready { Color32::from_rgb(16, 18, 22) } else { TEXT_MUTED }),
                                        )
                                        .min_size(vec2(128.0, 26.0))
                                        .fill(if cas_ready { ORDER_AIRSTRIKE } else { CARD_BG_MUTED });
                                        if ui.add_enabled(cas_ready, btn).clicked() {
                                            if let Some(a) = strike_arch {
                                                actions.push(UiAction::StartAirStrikeMode(a.id.clone()));
                                            }
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(10.0);

                    ui.label(
                        RichText::new("AKTIVE EINSATZ-DOKTRINEN")
                            .font(FontId::proportional(11.0))
                            .strong()
                            .color(BRASS_BRIGHT),
                    );
                    ui.add_space(4.0);
                    if sim.tech_player.unlocked.is_empty() {
                        ui.label(
                            RichText::new("Keine Start-Doktrinen ausgewählt.")
                                .font(FontId::proportional(10.0))
                                .italics()
                                .color(TEXT_MUTED),
                        );
                    } else {
                        for &upg in &sim.tech_player.unlocked {
                            Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(18, 36, 26, 232))
                                .stroke(Stroke::new(1.0, with_alpha(BADGE_GOOD, 175)))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width(strip_w);
                                    ui.label(
                                        RichText::new(format!("✓ {}  [{}]", upg.label_de(), upg.short_tag_de()))
                                            .font(FontId::proportional(11.0))
                                            .strong()
                                            .color(BADGE_GOOD),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(upg.desc_de())
                                                .font(FontId::proportional(9.4))
                                                .color(TEXT_SECONDARY),
                                        )
                                        .wrap(),
                                    );
                                });
                            ui.add_space(4.0);
                        }
                    }
                    return;
                }

                // Drawer tabs (live-economy modes only).
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let tw = (drawer_w - 6.0) * 0.5;
                    let t1_lbl = "Homebase & Verstärkung";
                    let t2_lbl = if upgrade_ready {
                        "Doktrin-Baum •"
                    } else {
                        "Doktrin-Baum"
                    };
                    for (idx, lbl) in [(0usize, t1_lbl), (1usize, t2_lbl)] {
                        let is_act = active_tab == idx;
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .font(FontId::proportional(12.2))
                                .strong()
                                .color(if is_act {
                                    BRASS_BRIGHT
                                } else if idx == 1 && upgrade_ready {
                                    BRASS
                                } else {
                                    TEXT_SECONDARY
                                }),
                        )
                        .min_size(vec2(tw, 30.0))
                        .fill(if is_act { BRASS_FILL_STRONG } else { CARD_BG })
                        .stroke(Stroke::new(
                            if is_act { 1.4 } else { 1.0 },
                            if is_act {
                                BRASS_BRIGHT
                            } else if idx == 1 && upgrade_ready {
                                BRASS
                            } else {
                                BORDER_SUBTLE
                            },
                        ));
                        if ui.add(btn).clicked() {
                            active_tab = idx;
                        }
                    }
                });
                ctx.data_mut(|d| d.insert_temp(tab_id, active_tab));

                ui.add_space(8.0);
                let inner_w = drawer_w - 18.0;

                ScrollArea::vertical()
                    .id_salt("warsim_hq_scroll")
                    .max_height(body_max_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if active_tab == 0 {
                            // Special Support Strip: Recon Drone [N] (fixed left/right columns — zero overlap!).
                            let drone_unlocked = sim.tech_player.has_recon_drone();
                            let active_drone = sim.drones.iter().any(|d| d.nation == sim.player_nation);
                            let drone_ready = drone_unlocked
                                && !active_drone
                                && sim.drone_cooldown_player <= 0.0
                                && sim.cp_player >= 110.0;
                            let strip_inner_w = (inner_w - 20.0).max(320.0);
                            Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(18, 30, 38, 224))
                                .stroke(Stroke::new(
                                    1.0,
                                    if drone_ready { ORDER_COMMANDER } else { BORDER_SUBTLE },
                                ))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(strip_inner_w);
                                    ui.set_max_width(strip_inner_w);
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        let left_w = (strip_inner_w - 144.0).max(200.0);
                                        ui.allocate_ui_with_layout(
                                            vec2(left_w, 38.0),
                                            Layout::top_down(Align::LEFT),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                ui.label(
                                                    RichText::new("SPEZIAL-UNTERSTÜTZUNG: AUFKLÄRUNGSDROHNE [N]")
                                                        .font(FontId::proportional(11.0))
                                                        .strong()
                                                        .color(if drone_unlocked { ORDER_COMMANDER } else { TEXT_MUTED }),
                                                );
                                                let sub = if !drone_unlocked {
                                                    "Erfordert Doktrin III: Aufklärungsdrohne (im Tab Doktrin-Baum)".to_string()
                                                } else if active_drone {
                                                    "Drohne bereits im Einsatz (max. 1 aktiv, durch Flak abschießbar).".to_string()
                                                } else if sim.drone_cooldown_player > 0.0 {
                                                    format!("Bereit in {:.0} s · 35 s Flug, 380 m Sektor, Flak-anfällig", sim.drone_cooldown_player)
                                                } else {
                                                    "110 BP · 95 s CD · Kreist 35 s über 380 m Sektor (Flak-anfällig)".to_string()
                                                };
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(sub)
                                                            .font(FontId::proportional(9.4))
                                                            .color(TEXT_SECONDARY),
                                                    )
                                                    .wrap(),
                                                );
                                            },
                                        );
                                        ui.allocate_ui_with_layout(
                                            vec2(136.0, 38.0),
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let lbl = if !drone_unlocked {
                                                    "GESPERRT"
                                                } else if active_drone {
                                                    "Aktiv"
                                                } else if sim.drone_cooldown_player > 0.0 {
                                                    "Lädt..."
                                                } else {
                                                    "Drohne starten [N]"
                                                };
                                                let btn = egui::Button::new(
                                                    RichText::new(lbl)
                                                        .font(FontId::proportional(10.2))
                                                        .strong()
                                                        .color(if drone_ready {
                                                            Color32::from_rgb(12, 20, 24)
                                                        } else {
                                                            TEXT_MUTED
                                                        }),
                                                )
                                                .min_size(vec2(128.0, 26.0))
                                                .fill(if drone_ready { ORDER_COMMANDER } else { CARD_BG_MUTED });
                                                if ui.add_enabled(drone_ready, btn).clicked() {
                                                    actions.push(UiAction::StartReconDroneMode);
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(8.0);

                            let tiers: [(&str, u8, fn(u8) -> bool); 3] = [
                                ("BASIS (STUFE I)", 0, |t| t == 0),
                                ("SCHWER & FLAK (STUFE II)", 1, |t| t == 1),
                                ("LUFTWAFFE (STUFE III)", 2, |t| t >= 2),
                            ];
                            let col_gap = 8.0;
                            let card_w = (inner_w - col_gap) * 0.5;

                            for (heading, req_tier, predicate) in tiers {
                                let group: Vec<&UnitArchetype> =
                                    cfg.units.iter().filter(|u| predicate(u.tech_tier)).collect();
                                if group.is_empty() {
                                    continue;
                                }
                                let unlocked = req_tier <= max_tier;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(heading)
                                            .font(FontId::proportional(11.0))
                                            .strong()
                                            .color(if unlocked { BRASS_BRIGHT } else { TEXT_MUTED }),
                                    );
                                    if !unlocked {
                                        ui.label(
                                            RichText::new("• GESPERRT (Techtree)")
                                                .font(FontId::monospace(9.5))
                                                .color(ORDER_ATTACK_MOVE),
                                        );
                                    }
                                });
                                ui.add_space(3.0);

                                for pair in group.chunks(2) {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = col_gap;
                                        for arch in pair {
                                            draw_hq_unit_card(
                                                ui,
                                                arch,
                                                card_w,
                                                unlocked,
                                                sim.cp_player,
                                                actions,
                                            );
                                        }
                                    });
                                    ui.add_space(5.0);
                                }
                                ui.add_space(4.0);
                            }
                        } else {
                            let col_gap = 8.0;
                            let card_w = (inner_w - col_gap) * 0.5;

                            ui.label(
                                RichText::new("TECHNOLOGIE-STUFEN")
                                    .font(FontId::proportional(11.0))
                                    .strong()
                                    .color(BRASS_BRIGHT),
                            );
                            ui.add_space(3.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = col_gap;
                                for id in [TechUpgradeId::UnlockTier2, TechUpgradeId::UnlockTier3] {
                                    draw_hq_upgrade_card(ui, id, card_w, sim, actions);
                                }
                            });

                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("DOKTRIN-BAUM — WÄHLE 1 VON 2 SPEZIALISIERUNGEN PRO STUFE")
                                    .font(FontId::proportional(11.0))
                                    .strong()
                                    .color(BRASS_BRIGHT),
                            );
                            ui.add_space(4.0);

                            let or_w = 42.0;
                            let pair_card_w = (inner_w - or_w - 10.0) * 0.5;
                            let branch_rows: [(&str, TechUpgradeId, TechUpgradeId); 3] = [
                                (
                                    "DOKTRIN I · GEFECHTSFÜHRUNG",
                                    TechUpgradeId::DoctrineArmorAps,
                                    TechUpgradeId::DoctrineAmbushCamo,
                                ),
                                (
                                    "DOKTRIN II · FEUERUNTERSTÜTZUNG (Stufe II)",
                                    TechUpgradeId::DoctrinePrecisionArty,
                                    TechUpgradeId::DoctrineAirDefenseNet,
                                ),
                                (
                                    "DOKTRIN III · SPEZIAL-UNTERSTÜTZUNG (Stufe II)",
                                    TechUpgradeId::DoctrineReconDrone,
                                    TechUpgradeId::DoctrineFieldEngineers,
                                ),
                            ];
                            for (heading, left_id, right_id) in branch_rows {
                                ui.label(
                                    RichText::new(heading)
                                        .font(FontId::monospace(9.6))
                                        .strong()
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(2.0);
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    draw_hq_upgrade_card(ui, left_id, pair_card_w, sim, actions);
                                    let (or_r, _) = ui.allocate_exact_size(vec2(or_w, 72.0), Sense::hover());
                                    let op = ui.painter();
                                    op.rect(
                                        Rect::from_center_size(or_r.center(), vec2(38.0, 20.0)),
                                        CornerRadius::same(10),
                                        CARD_BG_MUTED,
                                        Stroke::new(0.9, with_alpha(BRASS, 120)),
                                        StrokeKind::Inside,
                                    );
                                    op.text(
                                        or_r.center(),
                                        Align2::CENTER_CENTER,
                                        "ODER",
                                        FontId::monospace(8.5),
                                        BRASS_BRIGHT,
                                    );
                                    draw_hq_upgrade_card(ui, right_id, pair_card_w, sim, actions);
                                });
                                ui.add_space(8.0);
                            }
                        }
                    });
            });
        });
}

fn draw_hq_unit_card(
    ui: &mut egui::Ui,
    arch: &UnitArchetype,
    width: f32,
    unlocked: bool,
    cp_player: f32,
    actions: &mut Vec<UiAction>,
) {
    let rc = role_color(arch.role);
    let can_afford = unlocked && cp_player >= arch.cost_cp as f32;
    let is_strike = arch.role == UnitRole::StrikeAircraft;

    let inner_w = (width - 18.0).max(180.0);
    Frame::new()
        .fill(if unlocked { CARD_BG } else { CARD_BG_MUTED })
        .stroke(Stroke::new(
            1.0,
            if can_afford {
                with_alpha(rc, 140)
            } else {
                BORDER_SUBTLE
            },
        ))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 3.0;

                // Row 1: fixed-height role chip + truncated name + right-aligned BP cost.
                ui.allocate_ui_with_layout(
                    vec2(inner_w, 20.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let tag_col = if unlocked { rc } else { TEXT_MUTED };
                        let rg = ui.painter().layout_no_wrap(
                            arch.role.short_tag_de().to_string(),
                            FontId::monospace(8.8),
                            tag_col,
                        );
                        let tag_w = rg.size().x + 8.0;
                        let (tr, _) =
                            ui.allocate_exact_size(vec2(tag_w, rg.size().y + 4.0), Sense::hover());
                        ui.painter().rect(
                            tr,
                            CornerRadius::same(2),
                            with_alpha(tag_col, 36),
                            Stroke::new(0.8, with_alpha(tag_col, 145)),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            Pos2::new(tr.left() + 4.0, tr.center().y - rg.size().y * 0.5),
                            rg,
                            tag_col,
                        );

                        let name_w = (inner_w - tag_w - 66.0).max(80.0);
                        ui.allocate_ui_with_layout(
                            vec2(name_w, 18.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&arch.name)
                                            .font(FontId::proportional(11.4))
                                            .strong()
                                            .color(if unlocked { TEXT_PRIMARY } else { TEXT_MUTED }),
                                    )
                                    .truncate(),
                                );
                            },
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{} BP", arch.cost_cp))
                                    .font(FontId::monospace(10.6))
                                    .strong()
                                    .color(if !unlocked {
                                        TEXT_MUTED
                                    } else if can_afford {
                                        BRASS_BRIGHT
                                    } else {
                                        BADGE_BAD
                                    }),
                            );
                        });
                    },
                );

                // Row 2: stats summary (wrapped cleanly).
                let stats_line = if arch.role.is_logistics() {
                    format!(
                        "HP {:.0}  •  {:.0} km/h  •  Versorgung {:.0}",
                        arch.hp, arch.max_speed_kmh, arch.supply_capacity
                    )
                } else if arch.role.is_air() {
                    format!(
                        "HP {:.0}  •  RW {:.0} m  •  {:.0} km/h  •  Höhe {:.0} m",
                        arch.hp, arch.weapon_range_m, arch.max_speed_kmh, arch.cruise_altitude_m
                    )
                } else {
                    format!(
                        "HP {:.0}  •  RW {:.0} m  •  {:.0} km/h",
                        arch.hp, arch.weapon_range_m, arch.max_speed_kmh
                    )
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(stats_line)
                            .font(FontId::monospace(9.1))
                            .color(if unlocked { TEXT_SECONDARY } else { TEXT_MUTED }),
                    )
                    .wrap(),
                );

                // Row 3: weapon line on its own wrapped row so it can NEVER touch a button!
                ui.add(
                    egui::Label::new(
                        RichText::new(&arch.weapon_name)
                            .font(FontId::proportional(9.6))
                            .color(TEXT_MUTED),
                    )
                    .wrap(),
                );

                ui.add_space(2.0);

                // Row 4: FIXED-HEIGHT action button / lock badge row (fixes bare right_to_left stretch bug!).
                ui.allocate_ui_with_layout(
                    vec2(inner_w, 26.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        if !unlocked {
                            let lock_lbl = format!("GESPERRT ({})", tech_tier_label_de(arch.tech_tier));
                            let lg = ui.painter().layout_no_wrap(
                                lock_lbl,
                                FontId::monospace(8.8),
                                ORDER_ATTACK_MOVE,
                            );
                            let (lr, _) =
                                ui.allocate_exact_size(lg.size() + vec2(10.0, 6.0), Sense::hover());
                            ui.painter().rect(
                                lr,
                                CornerRadius::same(3),
                                Color32::from_rgba_unmultiplied(48, 34, 14, 190),
                                Stroke::new(0.8, with_alpha(ORDER_ATTACK_MOVE, 130)),
                                StrokeKind::Inside,
                            );
                            ui.painter().galley(
                                Pos2::new(lr.left() + 5.0, lr.center().y - lg.size().y * 0.5),
                                lg,
                                ORDER_ATTACK_MOVE,
                            );
                        } else if is_strike {
                            let req_btn = egui::Button::new(
                                RichText::new("CAS-Jet")
                                    .font(FontId::proportional(9.8))
                                    .strong()
                                    .color(if can_afford {
                                        Color32::from_rgb(16, 18, 22)
                                    } else {
                                        TEXT_MUTED
                                    }),
                            )
                            .min_size(vec2(64.0, 23.0))
                            .fill(if can_afford {
                                Color32::from_rgb(206, 162, 54)
                            } else {
                                CARD_BG_MUTED
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if can_afford { BRASS_BRIGHT } else { BORDER_SUBTLE },
                            ));
                            if ui.add_enabled(can_afford, req_btn).clicked() {
                                actions.push(UiAction::RequisitionUnit(arch.id.clone()));
                            }
                            let strike_btn = egui::Button::new(
                                RichText::new("Luftschlag")
                                    .font(FontId::proportional(9.6))
                                    .strong()
                                    .color(if can_afford {
                                        Color32::from_rgb(16, 18, 22)
                                    } else {
                                        TEXT_MUTED
                                    }),
                            )
                            .min_size(vec2(70.0, 23.0))
                            .fill(if can_afford { ORDER_AIRSTRIKE } else { CARD_BG_MUTED })
                            .stroke(Stroke::new(
                                1.0,
                                if can_afford { Color32::WHITE } else { BORDER_SUBTLE },
                            ));
                            if ui.add_enabled(can_afford, strike_btn).clicked() {
                                actions.push(UiAction::StartAirStrikeMode(arch.id.clone()));
                            }
                        } else {
                            let btn = egui::Button::new(
                                RichText::new("Anfordern")
                                    .font(FontId::proportional(10.2))
                                    .strong()
                                    .color(if can_afford {
                                        Color32::from_rgb(16, 18, 22)
                                    } else {
                                        TEXT_MUTED
                                    }),
                            )
                            .min_size(vec2(96.0, 23.0))
                            .fill(if can_afford {
                                Color32::from_rgb(206, 162, 54)
                            } else {
                                CARD_BG_MUTED
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if can_afford { BRASS_BRIGHT } else { BORDER_SUBTLE },
                            ));
                            if ui.add_enabled(can_afford, btn).clicked() {
                                actions.push(UiAction::RequisitionUnit(arch.id.clone()));
                            }
                        }
                    },
                );
            });
        });
}

fn draw_hq_upgrade_card(
    ui: &mut egui::Ui,
    id: TechUpgradeId,
    width: f32,
    sim: &SimHudView<'_>,
    actions: &mut Vec<UiAction>,
) {
    let owned = sim.tech_player.has(id);
    let blocked_by_sibling = sim.tech_player.is_blocked_by_sibling(id);
    let prereq = id.prereq();
    let prereq_met = prereq.is_none_or(|p| sim.tech_player.has(p));
    let cost = id.cost_cp();
    let can_buy = !owned && !blocked_by_sibling && prereq_met && sim.cp_player >= cost as f32;

    let border_col = if owned {
        with_alpha(BADGE_GOOD, 185)
    } else if blocked_by_sibling {
        Color32::from_rgba_unmultiplied(120, 74, 74, 110)
    } else if can_buy {
        BRASS
    } else {
        BORDER_SUBTLE
    };

    Frame::new()
        .fill(if owned {
            Color32::from_rgba_unmultiplied(18, 36, 26, 232)
        } else if blocked_by_sibling || !prereq_met {
            CARD_BG_MUTED
        } else {
            CARD_BG
        })
        .stroke(Stroke::new(if can_buy || owned { 1.3 } else { 1.0 }, border_col))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            let inner_w = (width - 20.0).max(180.0);
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 3.0;

                // Row 1: Tag + BP cost.
                ui.allocate_ui_with_layout(
                    vec2(inner_w, 18.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                    ui.label(
                        RichText::new(id.short_tag_de())
                            .font(FontId::monospace(8.6))
                            .strong()
                            .color(if owned {
                                BADGE_GOOD
                            } else if blocked_by_sibling {
                                TEXT_MUTED
                            } else {
                                BRASS_BRIGHT
                            }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{cost} BP"))
                                .font(FontId::monospace(10.0))
                                .strong()
                                .color(if owned {
                                    BADGE_GOOD
                                } else if blocked_by_sibling {
                                    TEXT_MUTED
                                } else if can_buy {
                                    BRASS_BRIGHT
                                } else {
                                    TEXT_SECONDARY
                                }),
                        );
                    });
                });

                // Row 2: Full title wrapped cleanly.
                ui.add(
                    egui::Label::new(
                        RichText::new(id.label_de())
                            .font(FontId::proportional(11.4))
                            .strong()
                            .color(if owned {
                                BADGE_GOOD
                            } else if blocked_by_sibling || !prereq_met {
                                TEXT_MUTED
                            } else {
                                TEXT_PRIMARY
                            }),
                    )
                    .wrap(),
                );

                // Row 3: Full description wrapped cleanly ABOVE button row!
                ui.add(
                    egui::Label::new(
                        RichText::new(id.desc_de())
                            .font(FontId::proportional(9.5))
                            .color(if owned || (prereq_met && !blocked_by_sibling) {
                                TEXT_SECONDARY
                            } else {
                                TEXT_MUTED
                            }),
                    )
                    .wrap(),
                );

                ui.add_space(2.0);

                // Row 4: Fixed-height dedicated bottom action / status row.
                ui.allocate_ui_with_layout(
                    vec2(inner_w, 26.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                    if let Some(req) = prereq
                        && !prereq_met
                        && !owned
                        && !blocked_by_sibling
                    {
                        let req_short = match req {
                            TechUpgradeId::UnlockTier2 => "Benötigt: Stufe II",
                            _ => "Voraussetzung fehlt",
                        };
                        ui.label(
                            RichText::new(req_short)
                                .font(FontId::monospace(8.6))
                                .color(ORDER_ATTACK_MOVE),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if owned {
                            let eg = ui.painter().layout_no_wrap(
                                "AKTIV".to_string(),
                                FontId::monospace(9.2),
                                BADGE_GOOD,
                            );
                            let (er, _) = ui.allocate_exact_size(eg.size() + vec2(12.0, 6.0), Sense::hover());
                            ui.painter().rect(
                                er,
                                CornerRadius::same(3),
                                Color32::from_rgba_unmultiplied(32, 82, 48, 175),
                                Stroke::new(0.9, BADGE_GOOD),
                                StrokeKind::Inside,
                            );
                            ui.painter().galley(
                                Pos2::new(er.left() + 6.0, er.center().y - eg.size().y * 0.5),
                                eg,
                                BADGE_GOOD,
                            );
                        } else if blocked_by_sibling {
                            let lg = ui.painter().layout_no_wrap(
                                "GESPERRT (Gegendoktrin)".to_string(),
                                FontId::monospace(8.2),
                                Color32::from_rgb(186, 112, 112),
                            );
                            let (lr, _) = ui.allocate_exact_size(lg.size() + vec2(10.0, 6.0), Sense::hover());
                            ui.painter().rect(
                                lr,
                                CornerRadius::same(3),
                                Color32::from_rgba_unmultiplied(38, 20, 22, 180),
                                Stroke::new(0.8, Color32::from_rgba_unmultiplied(160, 86, 86, 120)),
                                StrokeKind::Inside,
                            );
                            ui.painter().galley(
                                Pos2::new(lr.left() + 5.0, lr.center().y - lg.size().y * 0.5),
                                lg,
                                Color32::from_rgb(186, 112, 112),
                            );
                        } else if !prereq_met {
                            let lg = ui.painter().layout_no_wrap(
                                "GESPERRT".to_string(),
                                FontId::monospace(8.8),
                                TEXT_MUTED,
                            );
                            let (lr, _) = ui.allocate_exact_size(lg.size() + vec2(10.0, 6.0), Sense::hover());
                            ui.painter().rect(
                                lr,
                                CornerRadius::same(3),
                                CARD_BG_MUTED,
                                Stroke::new(0.8, BORDER_SUBTLE),
                                StrokeKind::Inside,
                            );
                            ui.painter().galley(
                                Pos2::new(lr.left() + 5.0, lr.center().y - lg.size().y * 0.5),
                                lg,
                                TEXT_MUTED,
                            );
                        } else {
                            let btn = egui::Button::new(
                                RichText::new("Erforschen")
                                    .font(FontId::proportional(10.2))
                                    .strong()
                                    .color(if can_buy {
                                        Color32::from_rgb(16, 18, 22)
                                    } else {
                                        TEXT_MUTED
                                    }),
                            )
                            .min_size(vec2(96.0, 23.0))
                            .fill(if can_buy {
                                Color32::from_rgb(206, 162, 54)
                            } else {
                                CARD_BG_MUTED
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if can_buy { BRASS_BRIGHT } else { BORDER_SUBTLE },
                            ));
                            if ui.add_enabled(can_buy, btn).clicked() {
                                actions.push(UiAction::BuyUpgrade(id));
                            }
                        }
                    });
                });
            });
        });
}

// ---------------------------------------------------------------------------
// Top-Right Combat Event Log & Overlay Toggles
// ---------------------------------------------------------------------------

fn draw_combat_log_panel(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    contours: bool,
    passability: bool,
    top_y: f32,
    actions: &mut Vec<UiAction>,
) {
    let panel_w = 256.0;
    egui::Area::new(Id::unique("warsim_combat_log"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_TOP, [-10.0, top_y])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG,
                Stroke::new(1.0, BORDER_SUBTLE),
                6,
                Margin::symmetric(9, 7),
            )
            .show(ui, |ui| {
                ui.set_width(panel_w);

                // Quick overlay toggles row.
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("GEFECHTSLOG")
                            .font(FontId::proportional(10.5))
                            .strong()
                            .color(BRASS_BRIGHT),
                    );
                    if let Some((lbl, dcol, tip)) = hud_ai_difficulty_summary(sim) {
                        ui.label(
                            RichText::new(lbl)
                                .font(FontId::monospace(8.8))
                                .strong()
                                .color(dcol),
                        )
                        .on_hover_text(tip);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let pass_btn = egui::Button::new(
                            RichText::new("Pass")
                                .size(10.5)
                                .color(if passability { BRASS_BRIGHT } else { TEXT_SECONDARY }),
                        )
                        .min_size(vec2(40.0, 19.0))
                        .fill(if passability { BRASS_FILL_STRONG } else { CARD_BG })
                        .stroke(Stroke::new(
                            1.0,
                            if passability { BRASS } else { BORDER_SUBTLE },
                        ));
                        if ui.add(pass_btn).clicked() {
                            actions.push(UiAction::TogglePassability);
                        }

                        let cont_btn = egui::Button::new(
                            RichText::new("Höhen")
                                .size(10.5)
                                .color(if contours { BRASS_BRIGHT } else { TEXT_SECONDARY }),
                        )
                        .min_size(vec2(44.0, 19.0))
                        .fill(if contours { BRASS_FILL_STRONG } else { CARD_BG })
                        .stroke(Stroke::new(
                            1.0,
                            if contours { BRASS } else { BORDER_SUBTLE },
                        ));
                        if ui.add(cont_btn).clicked() {
                            actions.push(UiAction::ToggleContours);
                        }
                    });
                });

                ui.add_space(3.0);
                let total = sim.combat_log.len();
                if total == 0 {
                    ui.label(
                        RichText::new("Keine Meldungen.")
                            .size(10.5)
                            .italics()
                            .color(TEXT_MUTED),
                    );
                } else {
                    let start = total.saturating_sub(5);
                    let visible = &sim.combat_log[start..];
                    for (idx, entry) in visible.iter().enumerate() {
                        let age_fade = if idx + 1 == visible.len() {
                            255
                        } else {
                            (165 + idx * 18).min(235) as u8
                        };
                        let bar_col = match entry.nation {
                            Some(n) => color_from_rgb01(get_nation_cfg(n, nations).badge.accent_color),
                            None => BORDER_STRONG,
                        };
                        ui.horizontal(|ui| {
                            let (sr, _) = ui.allocate_exact_size(vec2(2.5, 13.0), Sense::hover());
                            ui.painter().rect_filled(sr, CornerRadius::same(1), bar_col);
                            ui.label(
                                RichText::new(format_clock(entry.time_sec))
                                    .font(FontId::monospace(9.5))
                                    .color(with_alpha(TEXT_MUTED, age_fade)),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.text)
                                        .font(FontId::proportional(10.2))
                                        .color(with_alpha(TEXT_PRIMARY, age_fade)),
                                )
                                .wrap(),
                            );
                        });
                    }
                }
            });
        });
}

// ---------------------------------------------------------------------------
// Bottom-Center Unit Inspection & Tactical Command Card
// ---------------------------------------------------------------------------

fn draw_multi_team_strength_bar(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    top_y: f32,
) -> Option<f32> {
    let teams = collect_team_hud_summaries(sim);
    if teams.len() < 3 {
        return None;
    }
    let compact_teams = teams.len() >= 5;
    let area_resp = egui::Area::new(Id::unique("warsim_multi_team_strength_bar"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, [0.0, top_y])
        .constrain(true)
        .interactable(false)
        .show(ctx, |ui| {
            glass_frame(
                Color32::from_rgba_unmultiplied(10, 14, 20, 224),
                Stroke::new(1.0, BORDER_STRONG),
                5,
                Margin::symmetric(10, 5),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = if compact_teams { 8.0 } else { 12.0 };
                    for t in &teams {
                        let frac = (t.avg_strength_pct / 100.0).clamp(0.0, 1.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.5;
                                if let Some(&nat) = t.nations.first() {
                                    let (fr, _) = ui.allocate_exact_size(vec2(13.0, 8.5), Sense::hover());
                                    draw_country_flag_styled(ui.painter(), fr, &nations.get(nat).badge);
                                }
                                let lbl = if compact_teams {
                                    format!("T{}", t.team + 1)
                                } else {
                                    format!("T{}: {}", t.team + 1, t.names.join("+"))
                                };
                                ui.label(
                                    RichText::new(lbl)
                                        .font(FontId::proportional(if compact_teams { 8.8 } else { 9.2 }))
                                        .strong()
                                        .color(t.color),
                                );
                                ui.label(
                                    RichText::new(format!("{:.0}% ({})", t.avg_strength_pct, t.alive))
                                        .font(FontId::monospace(if compact_teams { 8.0 } else { 8.5 }))
                                        .color(TEXT_SECONDARY),
                                );
                            });
                            let bar_w = if compact_teams { 84.0 } else { 124.0 };
                            let (br, _) = ui.allocate_exact_size(vec2(bar_w, 4.5), Sense::hover());
                            draw_bar(
                                ui.painter(),
                                br,
                                frac,
                                t.color,
                                Color32::from_rgba_unmultiplied(32, 40, 48, 225),
                            );
                        });
                    }
                });
            });
        });
    Some(area_resp.response.rect.bottom().max(top_y))
}

fn draw_conquest_ticket_bar(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    top_y: f32,
) -> f32 {
    if sim.is_multiplayer && !sim.players.is_empty() {
        let vp_limit = sim.vp_limit.max(1.0);
        let teams = collect_team_hud_summaries(sim);
        let mut zone_counts: std::collections::BTreeMap<u8, usize> = std::collections::BTreeMap::new();
        for z in sim.zones {
            if let Some(t) = z.owner_team {
                *zone_counts.entry(t).or_insert(0) += 1;
            }
        }
        let area_resp = egui::Area::new(Id::unique("warsim_conquest_ticket_bar"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, [0.0, top_y])
            .constrain(true)
            .interactable(false)
            .show(ctx, |ui| {
                glass_frame(
                    Color32::from_rgba_unmultiplied(10, 14, 20, 224),
                    Stroke::new(1.0, BORDER_STRONG),
                    5,
                    Margin::symmetric(10, 5),
                )
                .show(ui, |ui| {
                    let compact_teams = teams.len() >= 5;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = if compact_teams { 8.0 } else { 12.0 };
                        for t in &teams {
                            let zcnt = zone_counts.get(&t.team).copied().unwrap_or(0);
                            let frac = (t.vp / vp_limit).clamp(0.0, 1.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let lbl = if compact_teams {
                                        format!("T{}", t.team + 1)
                                    } else {
                                        format!("T{}: {}", t.team + 1, t.names.join("+"))
                                    };
                                    ui.label(
                                        RichText::new(lbl)
                                            .font(FontId::proportional(if compact_teams { 8.8 } else { 9.4 }))
                                            .strong()
                                            .color(t.color),
                                    );
                                    ui.label(
                                        RichText::new(if compact_teams {
                                            format!("{:.0} ({zcnt}Z)", t.vp)
                                        } else {
                                            format!("{:.0}/{vp_limit:.0} ({zcnt}Z)", t.vp)
                                        })
                                        .font(FontId::monospace(if compact_teams { 8.0 } else { 8.6 }))
                                        .color(TEXT_SECONDARY),
                                    );
                                });
                                let bar_w = if compact_teams { 84.0 } else { 124.0 };
                                let (br, _) = ui.allocate_exact_size(vec2(bar_w, 5.0), Sense::hover());
                                draw_bar(
                                    ui.painter(),
                                    br,
                                    frac,
                                    t.color,
                                    Color32::from_rgba_unmultiplied(32, 40, 48, 225),
                                );
                            });
                        }
                    });
                });
            });
        return area_resp.response.rect.bottom().max(top_y);
    }

    let (n0, n1) = side_nation_pair(sim);
    let deu_cfg = nations.get(n0);
    let rus_cfg = nations.get(n1);
    let vp_limit = sim.vp_limit.max(1.0);
    let deu_frac = (sim.vp_deu / vp_limit).clamp(0.0, 1.0);
    let rus_frac = (sim.vp_rus / vp_limit).clamp(0.0, 1.0);
    let deu_accent = color_from_rgb01(deu_cfg.badge.accent_color);
    let rus_accent = color_from_rgb01(rus_cfg.badge.accent_color);
    let deu_zones = sim
        .zones
        .iter()
        .filter(|z| z.owner == Some(n0))
        .count();
    let rus_zones = sim
        .zones
        .iter()
        .filter(|z| z.owner == Some(n1))
        .count();
    let warn_high = deu_frac >= 0.75 || rus_frac >= 0.75;
    let pulse = if warn_high {
        (0.55 + 0.45 * (ctx.input(|i| i.time) * 4.5).sin() as f32).clamp(0.2, 1.0)
    } else {
        0.0
    };
    let border_col = if warn_high {
        let wc = if deu_frac >= rus_frac {
            deu_accent
        } else {
            rus_accent
        };
        with_alpha(wc, (120.0 + pulse * 130.0) as u8)
    } else {
        Color32::from_rgba_unmultiplied(150, 164, 178, 72)
    };

    let area_resp = egui::Area::new(Id::unique("warsim_conquest_ticket_bar"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, [0.0, top_y])
        .constrain(true)
        .interactable(false)
        .show(ctx, |ui| {
            let bar_w = 480.0_f32.min((ctx.content_rect().width() - 80.0).max(320.0));
            let (rect, _) = ui.allocate_exact_size(vec2(bar_w, 34.0), Sense::hover());
            let p = ui.painter();
            p.rect(
                rect,
                CornerRadius::same(5),
                Color32::from_rgba_unmultiplied(10, 14, 20, 218),
                Stroke::new(if warn_high { 1.4 } else { 1.0 }, border_col),
                StrokeKind::Inside,
            );

            let pad = 10.0;
            let track_y = rect.bottom() - 12.0;
            let half_w = (rect.width() - pad * 2.0 - 20.0) * 0.5;
            let mid_x = rect.center().x;

            // Header row: side 0 tickets | dominance arrows + zone dots | side 1 tickets.
            p.text(
                Pos2::new(rect.left() + pad, rect.top() + 3.5),
                Align2::LEFT_TOP,
                format!("{}  {:.0}/{:.0}", n0.short_code(), sim.vp_deu, vp_limit),
                FontId::monospace(9.4),
                deu_accent,
            );
            p.text(
                Pos2::new(rect.right() - pad, rect.top() + 3.5),
                Align2::RIGHT_TOP,
                format!("{:.0}/{:.0}  {}", sim.vp_rus, vp_limit, n1.short_code()),
                FontId::monospace(9.4),
                rus_accent,
            );

            let center_lbl = if deu_zones > rus_zones {
                format!("◀ {} DOMINIERT", n0.short_code())
            } else if rus_zones > deu_zones {
                format!("{} DOMINIERT ▶", n1.short_code())
            } else {
                "EROBERUNG".to_string()
            };
            let center_col = if deu_zones > rus_zones {
                deu_accent
            } else if rus_zones > deu_zones {
                rus_accent
            } else {
                TEXT_SECONDARY
            };
            p.text(
                Pos2::new(mid_x, rect.top() + 3.5),
                Align2::CENTER_TOP,
                center_lbl,
                FontId::proportional(9.2),
                center_col,
            );

            // Split opposing War-Thunder-style progress bars.
            let left_track = Rect::from_min_max(
                Pos2::new(rect.left() + pad, track_y),
                Pos2::new(mid_x - 10.0, track_y + 6.5),
            );
            let right_track = Rect::from_min_max(
                Pos2::new(mid_x + 10.0, track_y),
                Pos2::new(rect.right() - pad, track_y + 6.5),
            );
            let track_bg = Color32::from_rgba_unmultiplied(32, 40, 48, 225);
            p.rect_filled(left_track, CornerRadius::same(2), track_bg);
            p.rect_filled(right_track, CornerRadius::same(2), track_bg);

            let dw = half_w * deu_frac;
            if dw > 0.5 {
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(left_track.left(), left_track.top()),
                        Pos2::new(left_track.left() + dw, left_track.bottom()),
                    ),
                    CornerRadius::same(2),
                    deu_accent,
                );
            }
            let rw = half_w * rus_frac;
            if rw > 0.5 {
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(right_track.right() - rw, right_track.top()),
                        Pos2::new(right_track.right(), right_track.bottom()),
                    ),
                    CornerRadius::same(2),
                    rus_accent,
                );
            }

            // Center 3 zone indicator dots.
            for (zi, z) in sim.zones.iter().take(3).enumerate() {
                let dx = mid_x + (zi as f32 - 1.0) * 7.0;
                let col = match z.owner {
                    Some(n) if n == n0 => deu_accent,
                    Some(n) if n == n1 => rus_accent,
                    _ => Color32::from_rgb(122, 134, 146),
                };
                p.circle_filled(Pos2::new(dx, track_y + 3.2), 2.5, col);
            }
        });
    area_resp.response.rect.bottom().max(top_y)
}

#[allow(clippy::too_many_arguments)]
fn draw_command_card(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    selected: &[UnitId],
    command_mode: &CommandMode,
    los_active: bool,
    active_formation: FormationKind,
    actions: &mut Vec<UiAction>,
) {
    // Prefer alive friendly unit as primary card subject.
    let primary = selected
        .iter()
        .filter_map(|id| find_unit(sim.units, *id))
        .find(|u| u.alive && u.nation == sim.player_nation)
        .or_else(|| {
            selected
                .iter()
                .filter_map(|id| find_unit(sim.units, *id))
                .find(|u| u.alive)
        })
        .or_else(|| selected.iter().filter_map(|id| find_unit(sim.units, *id)).next());

    let Some(unit) = primary else {
        return;
    };

    let is_friendly = unit.nation == sim.player_nation;
    let cfg = get_nation_cfg(unit.nation, nations);
    let accent = color_from_rgb01(cfg.badge.accent_color);
    let screen = ctx.content_rect();
    let card_w = 676.0_f32.min((screen.width() - 520.0).max(460.0));

    let any_smoke = selected.iter().any(|id| {
        find_unit(sim.units, *id).is_some_and(|u| {
            u.alive
                && u.nation == sim.player_nation
                && u.archetype.has_smoke_launchers
                && u.smoke_charges > 0
        })
    });
    let has_free_transport = sim.units.iter().any(|t| {
        t.alive
            && t.nation == sim.player_nation
            && (t.archetype.can_transport_squads as usize) > t.passengers.len()
    });
    let any_dismount = selected.iter().any(|id| {
        find_unit(sim.units, *id).is_some_and(|u| {
            u.alive
                && u.nation == sim.player_nation
                && (!u.passengers.is_empty()
                    || u.garrisoned_building.is_some()
                    || u.loaded_in.is_some()
                    || (u.archetype.role.is_infantry() && has_free_transport))
        })
    });

    egui::Area::new(Id::unique("warsim_command_card"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, [0.0, -10.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.1, with_alpha(if is_friendly { BRASS } else { accent }, 148)),
                7,
                Margin::symmetric(12, 10),
            )
            .show(ui, |ui| {
                ui.set_width(card_w);

                // Top header row: flag + role + name + callsign + kills + morale.
                ui.horizontal(|ui| {
                    let (fr, _) = ui.allocate_exact_size(vec2(26.0, 16.0), Sense::hover());
                    draw_country_flag_styled(ui.painter(), fr, &cfg.badge);

                    let rc = role_color(unit.archetype.role);
                    let role_txt = unit.archetype.role.short_tag_de();
                    let rg = ui.painter().layout_no_wrap(
                        role_txt.to_string(),
                        FontId::monospace(10.0),
                        rc,
                    );
                    let (tr, _) = ui.allocate_exact_size(rg.size() + vec2(10.0, 5.0), Sense::hover());
                    ui.painter().rect(
                        tr,
                        CornerRadius::same(3),
                        with_alpha(rc, 38),
                        Stroke::new(0.9, with_alpha(rc, 165)),
                        StrokeKind::Inside,
                    );
                    ui.painter().galley(
                        Pos2::new(tr.center().x - rg.size().x * 0.5, tr.center().y - rg.size().y * 0.5),
                        rg,
                        rc,
                    );

                    if unit.archetype.is_amphibious {
                        let ag = ui.painter().layout_no_wrap(
                            "AMPH".to_string(),
                            FontId::monospace(9.0),
                            Color32::from_rgb(96, 214, 240),
                        );
                        let (ar, _) = ui.allocate_exact_size(ag.size() + vec2(8.0, 4.0), Sense::hover());
                        ui.painter().rect(
                            ar,
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(24, 92, 118, 56),
                            Stroke::new(0.8, Color32::from_rgb(80, 198, 224)),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            Pos2::new(ar.center().x - ag.size().x * 0.5, ar.center().y - ag.size().y * 0.5),
                            ag,
                            Color32::from_rgb(122, 228, 248),
                        );
                    }

                    ui.label(
                        RichText::new(&unit.archetype.name)
                            .font(FontId::proportional(14.5))
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(&unit.callsign)
                            .font(FontId::monospace(11.5))
                            .color(BRASS_BRIGHT),
                    );
                    if is_friendly && unit.alive && !unit.is_embarked() {
                        let take_btn = egui::Button::new(
                            RichText::new("Übernehmen [V]")
                                .font(FontId::proportional(10.5))
                                .strong()
                                .color(Color32::from_rgb(16, 18, 22)),
                        )
                        .fill(Color32::from_rgb(206, 162, 54))
                        .stroke(Stroke::new(1.0, BRASS_BRIGHT));
                        if ui.add(take_btn).clicked() {
                            actions.push(UiAction::EnterDirectControl(unit.id));
                        }
                    }

                    if selected.len() > 1 {
                        let mg = ui.painter().layout_no_wrap(
                            format!("×{} Einheiten", selected.len()),
                            FontId::proportional(10.0),
                            BRASS_BRIGHT,
                        );
                        let (mr, _) = ui.allocate_exact_size(mg.size() + vec2(10.0, 4.0), Sense::hover());
                        ui.painter().rect(
                            mr,
                            CornerRadius::same(3),
                            BRASS_FILL,
                            Stroke::new(0.8, BRASS),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            Pos2::new(mr.left() + 5.0, mr.center().y - mg.size().y * 0.5),
                            mg,
                            BRASS_BRIGHT,
                        );
                    }
                    if is_friendly && unit.player_override {
                        let og = ui.painter().layout_no_wrap(
                            "MANUELL (X = Kommandeur)".to_string(),
                            FontId::monospace(8.5),
                            ORDER_ATTACK_MOVE,
                        );
                        let (or, _) = ui.allocate_exact_size(og.size() + vec2(8.0, 4.0), Sense::hover());
                        ui.painter().rect(
                            or,
                            CornerRadius::same(3),
                            with_alpha(ORDER_ATTACK_MOVE, 34),
                            Stroke::new(0.8, with_alpha(ORDER_ATTACK_MOVE, 175)),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            Pos2::new(or.left() + 4.0, or.center().y - og.size().y * 0.5),
                            og,
                            ORDER_ATTACK_MOVE,
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mstate = unit.morale_state();
                        let mc = morale_color(mstate);
                        let msg = ui.painter().layout_no_wrap(
                            mstate.label_de().to_string(),
                            FontId::proportional(10.0),
                            mc,
                        );
                        let (mr, _) = ui.allocate_exact_size(msg.size() + vec2(10.0, 4.0), Sense::hover());
                        ui.painter().rect(
                            mr,
                            CornerRadius::same(3),
                            with_alpha(mc, 32),
                            Stroke::new(0.8, with_alpha(mc, 150)),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            Pos2::new(mr.left() + 5.0, mr.center().y - msg.size().y * 0.5),
                            msg,
                            mc,
                        );

                        ui.label(
                            RichText::new(format!("Absch.: {}", unit.kills))
                                .font(FontId::monospace(10.5))
                                .color(TEXT_SECONDARY),
                        );
                    });
                });

                ui.add_space(5.0);

                // Middle stats grid: Left (HP + Armor + Fuel), Right (Weapon + Pen + Ammo + Optics).
                ui.horizontal(|ui| {
                    let left_w = card_w * 0.48;
                    ui.vertical(|ui| {
                        ui.set_width(left_w);
                        // HP bar.
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("STRUKTUR")
                                    .font(FontId::monospace(9.2))
                                    .color(TEXT_MUTED),
                            );
                            let (hbr, _) = ui.allocate_exact_size(vec2(124.0, 8.0), Sense::hover());
                            let hpf = unit.hp_frac();
                            draw_bar(
                                ui.painter(),
                                hbr,
                                hpf,
                                hp_color(hpf),
                                Color32::from_rgba_unmultiplied(34, 42, 50, 230),
                            );
                            ui.label(
                                RichText::new(format!("{:.0}/{:.0}", unit.hp.max(0.0), unit.max_hp))
                                    .font(FontId::monospace(10.0))
                                    .color(TEXT_PRIMARY),
                            );
                        });

                        // Armor Profile (Front / Seite / Heck / Dach in mm).
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let a = &unit.archetype.armor;
                            for (lbl, val) in [
                                ("Front", a.front_mm),
                                ("Seite", a.side_mm),
                                ("Heck", a.rear_mm),
                                ("Dach", a.top_mm),
                            ] {
                                let (ar, _) = ui.allocate_exact_size(vec2(66.0, 26.0), Sense::hover());
                                let ap = ui.painter();
                                ap.rect(
                                    ar,
                                    CornerRadius::same(3),
                                    CARD_BG,
                                    Stroke::new(0.8, BORDER_SUBTLE),
                                    StrokeKind::Inside,
                                );
                                ap.text(
                                    Pos2::new(ar.center().x, ar.top() + 3.0),
                                    Align2::CENTER_TOP,
                                    lbl,
                                    FontId::proportional(8.8),
                                    TEXT_MUTED,
                                );
                                ap.text(
                                    Pos2::new(ar.center().x, ar.bottom() - 2.5),
                                    Align2::CENTER_BOTTOM,
                                    format!("{val:.0} mm"),
                                    FontId::monospace(9.8),
                                    TEXT_PRIMARY,
                                );
                            }
                        });

                        // Fuel bar (if vehicle).
                        if unit.archetype.fuel_capacity > 0.0 {
                            let ff = (unit.fuel / unit.archetype.fuel_capacity).clamp(0.0, 1.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("TREIBST.")
                                        .font(FontId::monospace(9.2))
                                        .color(TEXT_MUTED),
                                );
                                let (fbr, _) = ui.allocate_exact_size(vec2(124.0, 6.0), Sense::hover());
                                draw_bar(
                                    ui.painter(),
                                    fbr,
                                    ff,
                                    if ff > 0.25 {
                                        Color32::from_rgb(186, 152, 78)
                                    } else {
                                        BADGE_BAD
                                    },
                                    Color32::from_rgba_unmultiplied(34, 42, 50, 230),
                                );
                                ui.label(
                                    RichText::new(format!("{:.0} L", unit.fuel.max(0.0)))
                                        .font(FontId::monospace(9.5))
                                        .color(TEXT_SECONDARY),
                                );
                            });
                        } else {
                            ui.label(
                                RichText::new("Auftrag: ".to_string() + unit.order.label_de())
                                    .font(FontId::proportional(10.0))
                                    .color(TEXT_SECONDARY),
                            );
                        }
                    });

                    ui.separator();

                    // Right column: Weapon, Penetration, Ammo, Supply/Air stats, Optics + WBG badge.
                    ui.vertical(|ui| {
                        let arch = &unit.archetype;
                        ui.label(
                            RichText::new(&arch.weapon_name)
                                .font(FontId::proportional(12.0))
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        if arch.role.is_logistics() || arch.supply_capacity > 0.0 {
                            let cap = arch.supply_capacity.max(1.0);
                            let sf = (unit.supply_remaining / cap).clamp(0.0, 1.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Versorgung")
                                        .font(FontId::proportional(10.0))
                                        .color(TEXT_SECONDARY),
                                );
                                let (sbr, _) = ui.allocate_exact_size(vec2(128.0, 8.0), Sense::hover());
                                draw_bar(
                                    ui.painter(),
                                    sbr,
                                    sf,
                                    if sf > 0.25 { ORDER_MOVE } else { BADGE_WARN },
                                    Color32::from_rgba_unmultiplied(34, 42, 50, 230),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{:.0}/{:.0}",
                                        unit.supply_remaining.max(0.0),
                                        arch.supply_capacity
                                    ))
                                    .font(FontId::monospace(9.8))
                                    .color(TEXT_PRIMARY),
                                );
                            });
                        } else {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "DSK: {:.0} mm  •  RW: {:.0} m  •  Mun: {}/{}",
                                        arch.penetration_mm,
                                        arch.weapon_range_m,
                                        unit.ammo,
                                        arch.ammo_capacity
                                    ))
                                    .font(FontId::monospace(9.8))
                                    .color(TEXT_SECONDARY),
                                );
                            });
                        }
                        if arch.role.is_air() || unit.altitude_m > 0.5 {
                            ui.label(
                                RichText::new(format!(
                                    "Höhe: {:.0} m  •  Täuschkörper: {}",
                                    unit.altitude_m.max(0.0),
                                    unit.flares
                                ))
                                .font(FontId::monospace(9.5))
                                .color(Color32::from_rgb(132, 188, 252)),
                            );
                        }
                        if arch.secondary_atgm_ammo > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "LFK: {}/{}  •  {:.0} mm  •  {:.0} m",
                                    unit.atgm_ammo,
                                    arch.secondary_atgm_ammo,
                                    arch.secondary_atgm_pen_mm,
                                    arch.secondary_atgm_range_m
                                ))
                                .font(FontId::monospace(9.6))
                                .color(ORDER_ATTACK_MOVE),
                            );
                        }
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Optik: {:.0} m", arch.optics_range_m))
                                    .font(FontId::monospace(9.8))
                                    .color(TEXT_SECONDARY),
                            );
                            if arch.has_thermal {
                                let wg = ui.painter().layout_no_wrap(
                                    "WBG".to_string(),
                                    FontId::monospace(9.0),
                                    Color32::from_rgb(104, 232, 214),
                                );
                                let (wr, _) =
                                    ui.allocate_exact_size(wg.size() + vec2(8.0, 3.0), Sense::hover());
                                ui.painter().rect(
                                    wr,
                                    CornerRadius::same(2),
                                    Color32::from_rgba_unmultiplied(32, 130, 128, 52),
                                    Stroke::new(0.8, Color32::from_rgb(80, 214, 198)),
                                    StrokeKind::Inside,
                                );
                                ui.painter().galley(
                                    Pos2::new(wr.left() + 4.0, wr.center().y - wg.size().y * 0.5),
                                    wg,
                                    Color32::from_rgb(104, 232, 214),
                                );
                            }
                            if unit.aps_charges > 0 {
                                ui.label(
                                    RichText::new(format!("APS {}", unit.aps_charges))
                                        .font(FontId::monospace(9.4))
                                        .color(Color32::from_rgb(96, 224, 255)),
                                );
                            }
                            if unit.mine_kits > 0 {
                                ui.label(
                                    RichText::new(format!("MINEN {}", unit.mine_kits))
                                        .font(FontId::monospace(9.4))
                                        .color(ORDER_ATTACK_MOVE),
                                );
                            }
                            if unit.archetype.role.is_bridge_layer() {
                                ui.label(
                                    RichText::new(format!("Brücke: {}/1", unit.bridge_kits))
                                        .font(FontId::monospace(9.4))
                                        .color(Color32::from_rgb(198, 176, 86)),
                                );
                            }
                            if unit.archetype.role.is_transport_helicopter() {
                                ui.label(
                                    RichText::new(format!(
                                        "Trupp: {}/{}",
                                        unit.passengers.len(),
                                        unit.archetype.can_transport_squads
                                    ))
                                    .font(FontId::monospace(9.4))
                                    .color(Color32::from_rgb(76, 198, 214)),
                                );
                            }
                            if unit.archetype.role.is_aircraft() && unit.airstrike_stage == 0 {
                                let kmh = unit.cur_speed_mps * 3.6;
                                ui.label(
                                    RichText::new(format!(
                                        "{:.0} km/h · {} · MSL {}/{}",
                                        kmh,
                                        unit.jet_mission.short_de(),
                                        unit.atgm_ammo,
                                        unit.archetype.secondary_atgm_ammo
                                    ))
                                    .font(FontId::monospace(9.2))
                                    .color(Color32::from_rgb(96, 186, 255)),
                                );
                            }
                            if is_friendly {
                                let roe_col = match unit.fire_rule {
                                    FireRule::FireAtWill => ORDER_MOVE,
                                    FireRule::Ambush => ORDER_ATTACK_MOVE,
                                    FireRule::HoldFire => ORDER_REVERSE,
                                };
                                let roe_btn = egui::Button::new(
                                    RichText::new(format!("{} [T]", unit.fire_rule.label_de()))
                                        .font(FontId::monospace(8.8))
                                        .strong()
                                        .color(roe_col),
                                )
                                .fill(with_alpha(roe_col, 28))
                                .stroke(Stroke::new(0.9, with_alpha(roe_col, 165)));
                                if ui.add(roe_btn).clicked() {
                                    actions.push(UiAction::CycleFireRule);
                                }
                            }
                        });
                    });
                });

                ui.add_space(6.0);

                // Tactical Order Buttons Bar + Jet Mission & Formation strips.
                if is_friendly {
                    let any_owned_jet = selected.iter().any(|id| {
                        find_unit(sim.units, *id).is_some_and(|u| {
                            u.alive
                                && u.nation == sim.player_nation
                                && u.archetype.role.is_aircraft()
                                && u.airstrike_stage == 0
                        })
                    });
                    let any_non_air_sel = selected.iter().any(|id| {
                        find_unit(sim.units, *id).is_some_and(|u| {
                            u.alive
                                && u.nation == sim.player_nation
                                && !u.archetype.role.is_air()
                        })
                    });

                    if any_owned_jet {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(
                                RichText::new("JET:")
                                    .font(FontId::monospace(8.8))
                                    .strong()
                                    .color(Color32::from_rgb(96, 186, 255)),
                            );
                            for &m in JetMission::all() {
                                let active = unit.jet_mission == m;
                                let col = match m {
                                    JetMission::AirSuperiority => Color32::from_rgb(96, 186, 255),
                                    JetMission::CloseAirSupport => ORDER_AIRSTRIKE,
                                    JetMission::ReconSweep => Color32::from_rgb(134, 224, 152),
                                    JetMission::ReturnToBase => ORDER_ATTACK_MOVE,
                                };
                                let btn = egui::Button::new(
                                    RichText::new(m.short_de())
                                        .font(FontId::proportional(9.8))
                                        .strong()
                                        .color(if active { col } else { TEXT_PRIMARY }),
                                )
                                .min_size(vec2(72.0, 20.0))
                                .fill(if active { with_alpha(col, 48) } else { CARD_BG })
                                .stroke(Stroke::new(
                                    if active { 1.25 } else { 0.9 },
                                    if active { col } else { BORDER_SUBTLE },
                                ));
                                if ui.add(btn).on_hover_text(m.label_de()).clicked() {
                                    actions.push(UiAction::SetJetMission(m));
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }

                    if selected.len() >= 2 && any_non_air_sel {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(
                                RichText::new("FORM [H]:")
                                    .font(FontId::monospace(8.8))
                                    .strong()
                                    .color(TEXT_SECONDARY),
                            );
                            for &f in FormationKind::all() {
                                let active = active_formation == f;
                                let btn = egui::Button::new(
                                    RichText::new(f.label_de())
                                        .font(FontId::proportional(9.8))
                                        .strong()
                                        .color(if active { BRASS_BRIGHT } else { TEXT_PRIMARY }),
                                )
                                .min_size(vec2(58.0, 20.0))
                                .fill(if active { BRASS_FILL_STRONG } else { CARD_BG })
                                .stroke(Stroke::new(
                                    if active { 1.2 } else { 0.9 },
                                    if active { BRASS } else { BORDER_SUBTLE },
                                ));
                                if ui.add(btn).clicked() {
                                    actions.push(UiAction::SetFormation(f));
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("Strg+RK = Punkt")
                                        .font(FontId::monospace(8.6))
                                        .color(TEXT_MUTED),
                                );
                            });
                        });
                        ui.add_space(4.0);
                    }

                    let btn_gap = 4.0;
                    let btn_w = (card_w - btn_gap * 7.0) / 8.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = btn_gap;
                        let cmd_btn = |ui: &mut egui::Ui,
                                       label: &str,
                                       hotkey: &str,
                                       active: bool,
                                       enabled: bool,
                                       accent_col: Color32|
                         -> bool {
                            let sense = if enabled { Sense::click() } else { Sense::hover() };
                            let (rect, resp) = ui.allocate_exact_size(vec2(btn_w, 30.0), sense);
                            let hovered = enabled && resp.hovered();
                            let fill = if active {
                                with_alpha(accent_col, 78)
                            } else if hovered {
                                CARD_BG_ACTIVE
                            } else if enabled {
                                CARD_BG
                            } else {
                                CARD_BG_MUTED
                            };
                            let stroke = Stroke::new(
                                if active { 1.4 } else { 1.0 },
                                if !enabled {
                                    Color32::from_rgba_unmultiplied(80, 92, 104, 52)
                                } else if active || hovered {
                                    accent_col
                                } else {
                                    BORDER_SUBTLE
                                },
                            );
                            let p = ui.painter();
                            p.rect(rect, CornerRadius::same(4), fill, stroke, StrokeKind::Inside);
                            if active {
                                p.rect_filled(
                                    Rect::from_min_max(
                                        Pos2::new(rect.left() + 2.0, rect.top() + 1.0),
                                        Pos2::new(rect.right() - 2.0, rect.top() + 3.0),
                                    ),
                                    CornerRadius::same(1),
                                    accent_col,
                                );
                            }
                            let fg = if !enabled {
                                TEXT_MUTED
                            } else if active {
                                Color32::WHITE
                            } else {
                                TEXT_PRIMARY
                            };
                            if hotkey.is_empty() {
                                p.text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    label,
                                    FontId::proportional(10.0),
                                    fg,
                                );
                            } else {
                                p.text(
                                    Pos2::new(rect.center().x, rect.top() + 9.5),
                                    Align2::CENTER_CENTER,
                                    label,
                                    FontId::proportional(9.8),
                                    fg,
                                );
                                p.text(
                                    Pos2::new(rect.center().x, rect.bottom() - 7.5),
                                    Align2::CENTER_CENTER,
                                    hotkey,
                                    FontId::monospace(8.5),
                                    if !enabled {
                                        TEXT_MUTED
                                    } else if active {
                                        accent_col
                                    } else {
                                        TEXT_SECONDARY
                                    },
                                );
                            }
                            enabled && resp.clicked()
                        };

                        if cmd_btn(
                            ui,
                            "Angriff",
                            "[F]",
                            *command_mode == CommandMode::AttackMove,
                            true,
                            ORDER_ATTACK_MOVE,
                        ) {
                            let next = if *command_mode == CommandMode::AttackMove {
                                CommandMode::None
                            } else {
                                CommandMode::AttackMove
                            };
                            actions.push(UiAction::SetCommandMode(next));
                        }
                        if cmd_btn(
                            ui,
                            "Rückwärts",
                            "[R]",
                            *command_mode == CommandMode::Reverse,
                            true,
                            ORDER_REVERSE,
                        ) {
                            let next = if *command_mode == CommandMode::Reverse {
                                CommandMode::None
                            } else {
                                CommandMode::Reverse
                            };
                            actions.push(UiAction::SetCommandMode(next));
                        }
                        if cmd_btn(
                            ui,
                            "Feuer",
                            "[B]",
                            *command_mode == (CommandMode::FirePosition { smoke: false }),
                            true,
                            ORDER_FIRE_POS,
                        ) {
                            let next = if *command_mode == (CommandMode::FirePosition { smoke: false }) {
                                CommandMode::None
                            } else {
                                CommandMode::FirePosition { smoke: false }
                            };
                            actions.push(UiAction::SetCommandMode(next));
                        }
                        if cmd_btn(
                            ui,
                            "Nebel-Art",
                            "",
                            *command_mode == (CommandMode::FirePosition { smoke: true }),
                            true,
                            ORDER_SMOKE,
                        ) {
                            let next = if *command_mode == (CommandMode::FirePosition { smoke: true }) {
                                CommandMode::None
                            } else {
                                CommandMode::FirePosition { smoke: true }
                            };
                            actions.push(UiAction::SetCommandMode(next));
                        }
                        let smoke_key = if unit.archetype.has_smoke_launchers {
                            format!("[G] · {}", unit.smoke_charges)
                        } else {
                            "[G]".to_string()
                        };
                        if cmd_btn(ui, "Nebel", &smoke_key, false, any_smoke, ORDER_SMOKE) {
                            actions.push(UiAction::TriggerPopSmoke);
                        }
                        let mount_label = if unit.archetype.role.is_transport_helicopter()
                            && !unit.passengers.is_empty()
                        {
                            "Absetzen"
                        } else if !unit.passengers.is_empty()
                            || unit.garrisoned_building.is_some()
                            || unit.loaded_in.is_some()
                        {
                            "Aussteigen"
                        } else {
                            "Einsteigen"
                        };
                        if cmd_btn(ui, mount_label, "[U]", false, any_dismount, ORDER_MOVE) {
                            actions.push(UiAction::TriggerUnloadOrDismount);
                        }
                        if cmd_btn(ui, "Stopp", "[X]", false, true, ORDER_ATTACK_TARGET) {
                            actions.push(UiAction::TriggerStop);
                        }
                        if cmd_btn(ui, "LOS", "[C]", los_active, true, BRASS) {
                            actions.push(UiAction::TriggerUnitLos);
                        }
                    });
                    // Compact utility row for V4 features: Minen [M] & Drohne [N].
                    let any_mines = selected.iter().any(|id| {
                        find_unit(sim.units, *id).is_some_and(|u| {
                            u.alive && u.nation == sim.player_nation && u.mine_kits > 0
                        })
                    });
                    let any_bridge = selected.iter().any(|id| {
                        find_unit(sim.units, *id).is_some_and(|u| {
                            u.alive
                                && u.nation == sim.player_nation
                                && u.archetype.role.is_bridge_layer()
                        })
                    });
                    let any_bridge_ready = selected.iter().any(|id| {
                        find_unit(sim.units, *id).is_some_and(|u| {
                            u.alive
                                && u.nation == sim.player_nation
                                && u.archetype.role.is_bridge_layer()
                                && u.bridge_kits > 0
                        })
                    });
                    let active_drone = sim.drones.iter().any(|d| d.nation == sim.player_nation);
                    let drone_ok = sim.tech_player.has_recon_drone()
                        && !active_drone
                        && sim.drone_cooldown_player <= 0.0
                        && (!sim.uses_live_economy || sim.cp_player >= 110.0);
                    if any_mines || any_bridge || sim.tech_player.has_recon_drone() {
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            if any_bridge {
                                let bcol = Color32::from_rgb(198, 176, 86);
                                let b_btn = egui::Button::new(
                                    RichText::new("Brücke legen [P]")
                                        .font(FontId::proportional(9.6))
                                        .strong()
                                        .color(if any_bridge_ready { bcol } else { TEXT_MUTED }),
                                )
                                .fill(if *command_mode == CommandMode::DeployBridge {
                                    with_alpha(bcol, 65)
                                } else {
                                    CARD_BG
                                })
                                .stroke(Stroke::new(0.9, if any_bridge_ready { bcol } else { BORDER_SUBTLE }));
                                if ui.add_enabled(any_bridge_ready, b_btn).clicked() {
                                    actions.push(UiAction::SetCommandMode(CommandMode::DeployBridge));
                                }
                            }
                            let m_btn = egui::Button::new(
                                RichText::new("Minenfeld legen [M]")
                                    .font(FontId::proportional(9.6))
                                    .strong()
                                    .color(if any_mines { ORDER_ATTACK_MOVE } else { TEXT_MUTED }),
                            )
                            .fill(if *command_mode == CommandMode::LayMinefield {
                                with_alpha(ORDER_ATTACK_MOVE, 65)
                            } else {
                                CARD_BG
                            })
                            .stroke(Stroke::new(0.9, if any_mines { ORDER_ATTACK_MOVE } else { BORDER_SUBTLE }));
                            if ui.add_enabled(any_mines, m_btn).clicked() {
                                actions.push(UiAction::SetCommandMode(CommandMode::LayMinefield));
                            }
                            if sim.tech_player.has_recon_drone() {
                                let dlbl = if active_drone {
                                    "Drohne aktiv".to_string()
                                } else if sim.drone_cooldown_player > 0.0 {
                                    format!("Drohne ({:.0}s)", sim.drone_cooldown_player)
                                } else {
                                    "Aufklärungsdrohne [N] · 110 BP".to_string()
                                };
                                let d_btn = egui::Button::new(
                                    RichText::new(dlbl)
                                        .font(FontId::proportional(9.6))
                                        .strong()
                                        .color(if drone_ok { ORDER_COMMANDER } else { TEXT_MUTED }),
                                )
                                .fill(if *command_mode == CommandMode::ReconDrone {
                                    with_alpha(ORDER_COMMANDER, 65)
                                } else {
                                    CARD_BG
                                })
                                .stroke(Stroke::new(0.9, if drone_ok { ORDER_COMMANDER } else { BORDER_SUBTLE }));
                                if ui.add_enabled(drone_ok, d_btn).clicked() {
                                    actions.push(UiAction::StartReconDroneMode);
                                }
                            }
                        });
                    }
                } else {
                    ui.label(
                        RichText::new("FEINDKONTAKT — Nur Aufklärungsdaten verfügbar")
                            .font(FontId::proportional(10.5))
                            .strong()
                            .color(accent),
                    );
                }
            });
        });
}

// ---------------------------------------------------------------------------
// Bottom-Right Interactive Tactical Minimap (210x210)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn draw_minimap(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    selected: &[UnitId],
    minimap_tex: Option<egui::TextureId>,
    map_size_m: f32,
    camera_target_xz: [f32; 2],
    actions: &mut Vec<UiAction>,
) {
    let size = 210.0_f32;
    let map_span = map_size_m.max(1.0);

    egui::Area::new(Id::unique("warsim_minimap"))
        .order(Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, [-10.0, -10.0])
        .constrain(true)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.0, BORDER_STRONG),
                6,
                Margin::same(6),
            )
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("TAKTIKKARTE")
                                .font(FontId::proportional(10.0))
                                .strong()
                                .color(BRASS_BRIGHT),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{:.1} km", map_span / 1000.0))
                                    .font(FontId::monospace(9.5))
                                    .color(TEXT_MUTED),
                            );
                        });
                    });

                    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
                    let p = ui.painter().with_clip_rect(rect);

                    // Minimap backdrop texture or dark terrain grid fallback.
                    if let Some(tex) = minimap_tex {
                        p.image(
                            tex,
                            rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        p.rect_filled(
                            rect,
                            CornerRadius::same(2),
                            Color32::from_rgb(18, 26, 24),
                        );
                        let grid_stroke = Stroke::new(0.7, Color32::from_rgba_unmultiplied(88, 114, 108, 72));
                        for i in 1..4 {
                            let f = i as f32 / 4.0;
                            let x = rect.left() + rect.width() * f;
                            let y = rect.top() + rect.height() * f;
                            p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], grid_stroke);
                            p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], grid_stroke);
                        }
                    }

                    let to_mini = |xz: [f32; 2]| -> Pos2 {
                        let u = (xz[0] / map_span).clamp(0.0, 1.0);
                        let v = (xz[1] / map_span).clamp(0.0, 1.0);
                        Pos2::new(rect.left() + u * rect.width(), rect.top() + v * rect.height())
                    };

                    // Subtle Homebase HQ markers & runways.
                    if sim.is_multiplayer && !sim.players.is_empty() {
                        for pl in sim.players {
                            let hb = &pl.homebase;
                            let hcol = color_from_rgb01(pl.color);
                            let rs = to_mini(hb.runway_start);
                            let re = to_mini(hb.runway_end);
                            if (re - rs).length_sq() > 1.0 {
                                p.line_segment([rs, re], Stroke::new(2.0, with_alpha(hcol, 115)));
                            }
                            let hc = to_mini(hb.center);
                            let hr = Rect::from_center_size(hc, vec2(15.0, 10.0));
                            p.rect(
                                hr,
                                CornerRadius::same(2),
                                Color32::from_rgba_unmultiplied(12, 16, 22, 198),
                                Stroke::new(0.9, with_alpha(hcol, 185)),
                                StrokeKind::Inside,
                            );
                            p.text(
                                hc,
                                Align2::CENTER_CENTER,
                                format!("P{}", pl.id.0 + 1),
                                FontId::monospace(7.0),
                                with_alpha(hcol, 235),
                            );
                        }
                    } else {
                    let (n0, n1) = side_nation_pair(sim);
                    for hb in sim.homebases {
                        let nation = if hb.side == 0 { n0 } else { n1 };
                        let hcol = color_from_rgb01(get_nation_cfg(nation, nations).badge.accent_color);
                        let rs = to_mini(hb.runway_start);
                        let re = to_mini(hb.runway_end);
                        if (re - rs).length_sq() > 1.0 {
                            p.line_segment([rs, re], Stroke::new(2.2, with_alpha(hcol, 115)));
                        }
                        let hc = to_mini(hb.center);
                        let hr = Rect::from_center_size(hc, vec2(14.0, 10.0));
                        p.rect(
                            hr,
                            CornerRadius::same(2),
                            Color32::from_rgba_unmultiplied(12, 16, 22, 198),
                            Stroke::new(0.9, with_alpha(hcol, 185)),
                            StrokeKind::Inside,
                        );
                        p.text(
                            hc,
                            Align2::CENTER_CENTER,
                            "HQ",
                            FontId::monospace(7.2),
                            with_alpha(hcol, 235),
                        );
                    }
                    }

                    // Subtle player taskforce objective markers.
                    for tf in sim.taskforces.iter().filter(|t| {
                        if sim.is_multiplayer {
                            t.owner == sim.local_player_id
                        } else {
                            t.nation == sim.player_nation
                        }
                    }) {
                        let tf_col = taskforce_color(taskforce_slot_idx(tf));
                        let oc = to_mini(tf.objective_xz);
                        if let Some(cent) = taskforce_centroid(tf, sim.units) {
                            let cc = to_mini(cent);
                            draw_dashed_segment(
                                &p,
                                cc,
                                oc,
                                3.5,
                                3.0,
                                Stroke::new(1.1, with_alpha(tf_col, 165)),
                            );
                        }
                        draw_diamond(
                            &p,
                            oc,
                            4.5,
                            with_alpha(tf_col, 70),
                            Stroke::new(1.2, tf_col),
                        );
                    }

                    // Active Temporary Bridges (destructible pioneer spans).
                    for tb in sim.temp_bridges {
                        let a = to_mini(tb.start);
                        let b = to_mini(tb.end);
                        let hp_frac = (tb.hp / tb.max_hp.max(1.0)).clamp(0.0, 1.0);
                        let bcol = if hp_frac > 0.5 {
                            Color32::from_rgb(186, 214, 112)
                        } else {
                            Color32::from_rgb(242, 162, 68)
                        };
                        p.line_segment([a, b], Stroke::new(2.8, bcol));
                    }

                    // Active Minefields (visible own or spotted enemy).
                    for mf in sim.minefields {
                        let is_enemy = if sim.is_multiplayer {
                            !hud_is_ally(sim, mf.owner)
                        } else {
                            mf.nation != sim.player_nation
                        };
                        let spotted = if sim.is_multiplayer {
                            let bit = 1u8 << (hud_local_team(sim) & 7);
                            (mf.spotted_mask & bit) != 0
                        } else {
                            mf.spotted_by_enemy
                        };
                        if is_enemy && !spotted {
                            continue;
                        }
                        let mc = to_mini(mf.center);
                        let mcol = if !is_enemy {
                            ORDER_ATTACK_MOVE
                        } else {
                            BADGE_BAD
                        };
                        p.circle_stroke(mc, 4.0, Stroke::new(1.1, with_alpha(mcol, 210)));
                    }

                    // Active Recon Drones (cyan scan circle).
                    for drone in sim.drones {
                        let dc = to_mini(drone.center);
                        let dr = ((130.0 / map_span) * size).max(6.0);
                        p.circle_stroke(dc, dr, Stroke::new(1.0, with_alpha(ORDER_COMMANDER, 165)));
                        p.circle_filled(dc, 2.2, ORDER_COMMANDER);
                    }

                    // COBRA Counter-Battery Radar pings.
                    for ping in sim.counter_battery_pings {
                        let friendly = if sim.is_multiplayer {
                            hud_is_ally(sim, ping.owner)
                        } else {
                            ping.nation == sim.player_nation
                        };
                        if friendly {
                            continue;
                        }
                        let pc = to_mini([ping.pos[0], ping.pos[2]]);
                        p.circle_stroke(pc, 6.0, Stroke::new(1.5, Color32::from_rgb(255, 118, 42)));
                    }

                    // Capture zones.
                    for zone in sim.zones {
                        let c = to_mini(zone.center);
                        let r = ((zone.radius_m / map_span) * size).max(6.0);
                        let zcol = hud_zone_accent(sim, zone, nations);
                        p.circle_filled(c, r, with_alpha(zcol, 48));
                        p.circle_stroke(
                            c,
                            r,
                            Stroke::new(
                                if zone.contested { 1.6 } else { 1.1 },
                                if zone.contested { ORDER_ATTACK_MOVE } else { with_alpha(zcol, 215) },
                            ),
                        );
                    }

                    // Last-known enemy blips.
                    for u in sim.units {
                        if !u.alive
                            || u.is_embarked()
                            || (sim.is_multiplayer && hud_is_ally(sim, u.owner))
                            || (!sim.is_multiplayer && u.nation == sim.player_nation)
                        {
                            continue;
                        }
                        if !sim.fog_of_war_enabled || hud_is_unit_visible(sim, u) {
                            continue;
                        }
                        if u.last_known_timer > 0.0
                            && let Some(lkp) = u.last_known_pos
                        {
                            let ec = hud_owner_accent(sim, u.owner, u.nation, nations);
                            p.circle_filled(to_mini([lkp[0], lkp[2]]), 2.2, with_alpha(ec, 125));
                        }
                    }

                    // Live friendly & spotted enemy blips (diamonds for helicopters, triangles for jets).
                    for u in sim.units {
                        if !u.alive || u.is_embarked() {
                            continue;
                        }
                        if !hud_is_unit_visible(sim, u) {
                            continue;
                        }
                        let pt = to_mini([u.pos[0], u.pos[2]]);
                        let col = hud_owner_accent(sim, u.owner, u.nation, nations);
                        let is_sel = selected.contains(&u.id);
                        match u.archetype.role {
                            UnitRole::AttackHelicopter => {
                                let r = 4.5;
                                let st = if is_sel {
                                    Stroke::new(1.3, Color32::WHITE)
                                } else {
                                    Stroke::new(0.8, Color32::from_rgba_unmultiplied(10, 14, 18, 220))
                                };
                                draw_diamond(&p, pt, r, col, st);
                            }
                            UnitRole::StrikeAircraft => {
                                let r = 5.4;
                                let st = if is_sel {
                                    Stroke::new(1.3, Color32::WHITE)
                                } else {
                                    Stroke::new(0.8, Color32::from_rgba_unmultiplied(10, 14, 18, 220))
                                };
                                draw_dir_triangle(&p, pt, u.hull_yaw, r, col, st);
                            }
                            role => {
                                let r = match role {
                                    UnitRole::MainBattleTank | UnitRole::SelfPropelledArtillery => 3.5,
                                    UnitRole::InfantryFightingVehicle | UnitRole::AirDefense => 3.0,
                                    _ => 2.5,
                                };
                                if is_sel {
                                    p.circle_stroke(pt, r + 2.2, Stroke::new(1.2, Color32::WHITE));
                                }
                                p.circle_filled(pt, r, col);
                            }
                        }
                    }

                    // White camera target crosshair.
                    let cam = to_mini(camera_target_xz);
                    let cs = Stroke::new(1.25, Color32::from_rgba_unmultiplied(255, 255, 255, 235));
                    p.line_segment([Pos2::new(cam.x - 7.0, cam.y), Pos2::new(cam.x - 2.5, cam.y)], cs);
                    p.line_segment([Pos2::new(cam.x + 2.5, cam.y), Pos2::new(cam.x + 7.0, cam.y)], cs);
                    p.line_segment([Pos2::new(cam.x, cam.y - 7.0), Pos2::new(cam.x, cam.y - 2.5)], cs);
                    p.line_segment([Pos2::new(cam.x, cam.y + 2.5), Pos2::new(cam.x, cam.y + 7.0)], cs);
                    p.circle_stroke(cam, 9.5, Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 255, 255, 110)));

                    // Outer crisp minimap frame.
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(2),
                        Stroke::new(1.0, BORDER_STRONG),
                        StrokeKind::Inside,
                    );

                    // Click or drag jumps camera.
                    if (resp.clicked() || resp.dragged())
                        && let Some(pos) = resp.interact_pointer_pos()
                    {
                        let u = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                        let v = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
                        actions.push(UiAction::FocusWorldPos([u * map_span, v * map_span]));
                    }
                });
            });
        });
}

// ---------------------------------------------------------------------------
// 3. Pause Menu Overlay
// ---------------------------------------------------------------------------

pub fn draw_mp_status_badge(ctx: &Context, label: &str, color: Color32) {
    egui::Area::new(Id::unique("warsim_mp_status_badge"))
        .order(Order::Foreground)
        .anchor(Align2::LEFT_BOTTOM, [10.0, -10.0])
        .interactable(false)
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.0, with_alpha(color, 180)),
                4,
                Margin::symmetric(8, 4),
            )
            .show(ui, |ui| {
                ui.label(
                    RichText::new(label)
                        .font(FontId::monospace(9.8))
                        .strong()
                        .color(color),
                );
            });
        });
}

fn draw_battle_log_buttons(ui: &mut egui::Ui, width: f32, log_saved: bool, actions: &mut Vec<UiAction>) {
    let bw = (width - 6.0) * 0.5;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let save_lbl = if log_saved {
            "✓ Log gesichert"
        } else {
            "Log sichern"
        };
        let save_btn = egui::Button::new(
            RichText::new(save_lbl)
                .size(11.0)
                .strong()
                .color(if log_saved { BADGE_GOOD } else { BRASS_BRIGHT }),
        )
        .min_size(vec2(bw, 26.0))
        .fill(if log_saved {
            Color32::from_rgba_unmultiplied(30, 62, 42, 220)
        } else {
            CARD_BG
        })
        .stroke(Stroke::new(
            1.0,
            if log_saved { BADGE_GOOD } else { with_alpha(BRASS, 150) },
        ));
        if ui
            .add(save_btn)
            .on_hover_text("Speichert dieses Gefechts-Log dauerhaft im Unterordner saved/ (Auto-Logs rotieren nach 5 Matches)")
            .clicked()
        {
            actions.push(UiAction::SaveBattleLog);
        }
        let open_btn = egui::Button::new(
            RichText::new("Log-Ordner")
                .size(11.0)
                .color(TEXT_PRIMARY),
        )
        .min_size(vec2(bw, 26.0))
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE));
        if ui
            .add(open_btn)
            .on_hover_text("Öffnet %LOCALAPPDATA%\\WarSim\\logs im Explorer")
            .clicked()
        {
            actions.push(UiAction::OpenBattleLogsFolder);
        }
    });
}

pub fn build_pause_menu_ex(
    ctx: &Context,
    fps_cap: u32,
    shadow_quality: ShadowQuality,
    is_mp: bool,
    is_mp_host: bool,
    log_saved: bool,
) -> Vec<UiAction> {
    if !is_mp {
        return build_pause_menu(ctx, fps_cap, shadow_quality, log_saved);
    }
    let mut actions = Vec::new();
    draw_scrim(ctx, "warsim_pause_scrim");
    egui::Area::new(Id::unique("warsim_pause_modal"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.2, BORDER_STRONG),
                8,
                Margin::symmetric(24, 20),
            )
            .show(ui, |ui| {
                let w = 290.0;
                ui.set_width(w);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("MENÜ")
                            .font(FontId::proportional(24.0))
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("LAN-Gefecht läuft live weiter")
                            .font(FontId::proportional(11.0))
                            .color(BRASS_BRIGHT),
                    );
                });
                ui.add_space(12.0);
                let resume_btn = egui::Button::new(
                    RichText::new("Weiter [Esc]")
                        .size(13.5)
                        .strong()
                        .color(Color32::from_rgb(16, 18, 22)),
                )
                .min_size(vec2(w, 34.0))
                .fill(Color32::from_rgb(206, 162, 54))
                .stroke(Stroke::new(1.2, BRASS_BRIGHT));
                if ui.add(resume_btn).clicked() {
                    actions.push(UiAction::ResumeBattle);
                }
                ui.add_space(6.0);
                if is_mp_host {
                    let b = egui::Button::new(
                        RichText::new("Zurück zur Lobby").size(12.5).color(TEXT_PRIMARY),
                    )
                    .min_size(vec2(w, 30.0))
                    .fill(CARD_BG)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                    if ui.add(b).clicked() {
                        actions.push(UiAction::ReturnToMpLobby);
                    }
                    ui.add_space(4.0);
                }
                let leave = egui::Button::new(
                    RichText::new("Gefecht verlassen (Hauptmenü)")
                        .size(12.5)
                        .color(TEXT_PRIMARY),
                )
                .min_size(vec2(w, 30.0))
                .fill(CARD_BG)
                .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                if ui.add(leave).clicked() {
                    actions.push(UiAction::ReturnToMainMenu);
                }
                if is_mp_host {
                    ui.add_space(6.0);
                    draw_battle_log_buttons(ui, w, log_saved, &mut actions);
                }
                ui.add_space(4.0);
                let q = egui::Button::new(RichText::new("Beenden").size(12.5).color(TEXT_SECONDARY))
                    .min_size(vec2(w, 30.0))
                    .fill(CARD_BG_MUTED)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                if ui.add(q).clicked() {
                    actions.push(UiAction::QuitApp);
                }
            });
        });
    actions
}

pub fn build_pause_menu(
    ctx: &Context,
    fps_cap: u32,
    shadow_quality: ShadowQuality,
    log_saved: bool,
) -> Vec<UiAction> {
    let mut actions = Vec::new();
    draw_scrim(ctx, "warsim_pause_scrim");

    egui::Area::new(Id::unique("warsim_pause_modal"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.2, BORDER_STRONG),
                8,
                Margin::symmetric(24, 20),
            )
            .show(ui, |ui| {
                let w = 276.0;
                ui.set_width(w);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("PAUSE")
                            .font(FontId::proportional(24.0))
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("Gefecht unterbrochen")
                            .font(FontId::proportional(11.5))
                            .color(BRASS_BRIGHT),
                    );
                });

                ui.add_space(10.0);
                let (rr, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
                ui.painter().rect_filled(rr, CornerRadius::ZERO, with_alpha(BRASS, 110));
                ui.add_space(12.0);

                let resume_btn = egui::Button::new(
                    RichText::new("Weiter [Esc]")
                        .size(13.5)
                        .strong()
                        .color(Color32::from_rgb(16, 18, 22)),
                )
                .min_size(vec2(w, 34.0))
                .fill(Color32::from_rgb(206, 162, 54))
                .stroke(Stroke::new(1.2, BRASS_BRIGHT));
                if ui.add(resume_btn).clicked() {
                    actions.push(UiAction::ResumeBattle);
                }

                ui.add_space(6.0);
                for (label, act) in [
                    ("Neu starten", UiAction::RestartBattle),
                    ("Sandbox / Debug-Modus", UiAction::OpenSandbox),
                    ("Hauptmenü", UiAction::ReturnToMainMenu),
                    ("Beenden", UiAction::QuitApp),
                ] {
                    let b = egui::Button::new(
                        RichText::new(label).size(12.5).color(TEXT_PRIMARY),
                    )
                    .min_size(vec2(w, 30.0))
                    .fill(CARD_BG)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                    if ui.add(b).clicked() {
                        actions.push(act);
                    }
                    ui.add_space(4.0);
                }

                ui.add_space(6.0);
                draw_battle_log_buttons(ui, w, log_saved, &mut actions);

                ui.add_space(8.0);
                let (rr2, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
                ui.painter().rect_filled(rr2, CornerRadius::ZERO, BORDER_SUBTLE);
                ui.add_space(8.0);
                ui.label(
                    RichText::new("GRAFIK & LÜFTER (ECO)")
                        .font(FontId::proportional(10.0))
                        .strong()
                        .color(BRASS_BRIGHT),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("FPS-Limit:")
                            .font(FontId::proportional(10.5))
                            .color(TEXT_SECONDARY),
                    );
                    for (cap, lbl) in [(60u32, "60"), (45, "45"), (30, "30 Eco")] {
                        let sel = fps_cap == cap;
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .font(FontId::proportional(10.5))
                                .strong()
                                .color(if sel { BRASS_BRIGHT } else { TEXT_SECONDARY }),
                        )
                        .fill(if sel { BRASS_FILL_STRONG } else { CARD_BG })
                        .stroke(Stroke::new(if sel { 1.2 } else { 0.8 }, if sel { BRASS } else { BORDER_SUBTLE }));
                        if ui.add(btn).clicked() {
                            actions.push(UiAction::SetFpsCap(cap));
                        }
                    }
                });
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Schatten:")
                            .font(FontId::proportional(10.5))
                            .color(TEXT_SECONDARY),
                    );
                    for (sq, lbl) in [
                        (ShadowQuality::High, "Hoch"),
                        (ShadowQuality::Medium, "Mittel"),
                        (ShadowQuality::Off, "Aus"),
                    ] {
                        let sel = shadow_quality == sq;
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .font(FontId::proportional(10.5))
                                .strong()
                                .color(if sel { BRASS_BRIGHT } else { TEXT_SECONDARY }),
                        )
                        .fill(if sel { BRASS_FILL_STRONG } else { CARD_BG })
                        .stroke(Stroke::new(if sel { 1.2 } else { 0.8 }, if sel { BRASS } else { BORDER_SUBTLE }));
                        if ui.add(btn).clicked() {
                            actions.push(UiAction::SetShadowQuality(sq));
                        }
                    }
                });
            });
        });

    actions
}

// ---------------------------------------------------------------------------
// 4. After-Action Report Overlay
// ---------------------------------------------------------------------------

#[cfg(test)]
pub fn build_after_action(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    is_lan: bool,
) -> Vec<UiAction> {
    build_after_action_ex(ctx, sim, nations, is_lan, false)
}

pub fn build_after_action_ex(
    ctx: &Context,
    sim: &SimHudView<'_>,
    nations: &NationCatalog,
    is_lan: bool,
    log_saved: bool,
) -> Vec<UiAction> {
    let mut actions = Vec::new();
    draw_scrim(ctx, "warsim_aar_scrim");

    let (headline, accent, win_nation) = match &sim.outcome {
        BattleOutcome::Victory(n) if *n == sim.player_nation => ("SIEG", BADGE_GOOD, Some(*n)),
        BattleOutcome::Victory(n) => ("NIEDERLAGE", BADGE_BAD, Some(*n)),
        BattleOutcome::TeamVictory { team, label } => {
            let local_team = sim
                .players
                .iter()
                .find(|p| p.id == sim.local_player_id)
                .map_or(0, |p| p.team);
            if *team == local_team {
                ("SIEG", BADGE_GOOD, Some(sim.player_nation))
            } else {
                let _ = label;
                ("NIEDERLAGE", BADGE_BAD, None)
            }
        }
        BattleOutcome::Draw => ("UNENTSCHIEDEN", BRASS_BRIGHT, None),
        BattleOutcome::Ongoing => ("GEFECHTSBERICHT", BRASS_BRIGHT, None),
    };

    if sim.is_multiplayer && !sim.players.is_empty() {
        let base_sub = match &sim.outcome {
            BattleOutcome::TeamVictory { label, .. } => format!(
                "Sieger: {label}  •  Dauer: {}",
                format_clock(sim.sim_time_sec)
            ),
            BattleOutcome::Draw => format!(
                "Unentschieden  •  Dauer: {}",
                format_clock(sim.sim_time_sec)
            ),
            _ => format!("Gefechtsdauer: {}", format_clock(sim.sim_time_sec)),
        };
        let win_sub = if let Some((ki_lbl, _, _)) = hud_ai_difficulty_summary(sim) {
            format!("{base_sub}  •  {ki_lbl}")
        } else {
            base_sub
        };
        egui::Area::new(Id::unique("warsim_after_action"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                glass_frame(
                    GLASS_BG_DEEP,
                    Stroke::new(1.5, with_alpha(accent, 195)),
                    8,
                    Margin::symmetric(24, 20),
                )
                .show(ui, |ui| {
                    let w = 620.0;
                    ui.set_width(w);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(headline)
                                .font(FontId::proportional(28.0))
                                .strong()
                                .color(accent),
                        );
                        ui.label(
                            RichText::new(win_sub)
                                .font(FontId::proportional(12.0))
                                .color(TEXT_SECONDARY),
                        );
                    });
                    ui.add_space(12.0);
                    Frame::new()
                        .fill(CARD_BG)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_sized(vec2(170.0, 18.0), egui::Label::new(RichText::new("SPIELER").size(10.0).strong().color(TEXT_SECONDARY)));
                                ui.add_sized(vec2(52.0, 18.0), egui::Label::new(RichText::new("TEAM").size(10.0).strong().color(TEXT_SECONDARY)));
                                ui.add_sized(vec2(64.0, 18.0), egui::Label::new(RichText::new("KILLS").size(10.0).strong().color(TEXT_SECONDARY)));
                                ui.add_sized(vec2(72.0, 18.0), egui::Label::new(RichText::new("VERLUSTE").size(10.0).strong().color(TEXT_SECONDARY)));
                                ui.add_sized(vec2(64.0, 18.0), egui::Label::new(RichText::new("ÜBERL.").size(10.0).strong().color(TEXT_SECONDARY)));
                                ui.add_sized(vec2(78.0, 18.0), egui::Label::new(RichText::new("STÄRKE").size(10.0).strong().color(TEXT_SECONDARY)));
                                ui.add_sized(vec2(70.0, 18.0), egui::Label::new(RichText::new("SP").size(10.0).strong().color(TEXT_SECONDARY)));
                            });
                            ui.separator();
                            for p in sim.players {
                                let pcol = color_from_rgb01(p.color);
                                let surv = sim.units.iter().filter(|u| u.alive && u.owner == p.id).count();
                                let tvp = sim.team_vp.get(p.team as usize).copied().unwrap_or(0.0);
                                let cfg = get_nation_cfg(p.nation, nations);
                                ui.horizontal(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.set_width(170.0);
                                        let (sw, _) = ui.allocate_exact_size(vec2(4.0, 14.0), Sense::hover());
                                        ui.painter().rect_filled(sw, CornerRadius::same(1), pcol);
                                        let (fr, _) = ui.allocate_exact_size(vec2(16.0, 10.0), Sense::hover());
                                        draw_country_flag_styled(ui.painter(), fr, &cfg.badge);
                                        ui.label(RichText::new(&p.name).size(11.2).strong().color(if p.id == sim.local_player_id { BRASS_BRIGHT } else { TEXT_PRIMARY }));
                                    });
                                    ui.add_sized(vec2(52.0, 18.0), egui::Label::new(RichText::new(format!("T{}", p.team + 1)).font(FontId::monospace(10.5)).color(pcol)));
                                    ui.add_sized(vec2(64.0, 18.0), egui::Label::new(RichText::new(p.kills.to_string()).font(FontId::monospace(10.5)).color(TEXT_PRIMARY)));
                                    ui.add_sized(vec2(72.0, 18.0), egui::Label::new(RichText::new(p.losses.to_string()).font(FontId::monospace(10.5)).color(TEXT_PRIMARY)));
                                    ui.add_sized(vec2(64.0, 18.0), egui::Label::new(RichText::new(surv.to_string()).font(FontId::monospace(10.5)).color(TEXT_PRIMARY)));
                                    ui.add_sized(vec2(78.0, 18.0), egui::Label::new(RichText::new(format!("{:.0}%", p.strength_pct)).font(FontId::monospace(10.5)).color(TEXT_PRIMARY)));
                                    ui.add_sized(vec2(70.0, 18.0), egui::Label::new(RichText::new(format!("{tvp:.0}")).font(FontId::monospace(10.5)).color(BRASS_BRIGHT)));
                                });
                            }
                        });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        draw_battle_log_buttons(ui, 300.0, log_saved, &mut actions);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new("Auto-Logs: max. 5")
                                    .font(FontId::monospace(9.5))
                                    .color(TEXT_MUTED),
                            );
                        });
                    });
                    ui.add_space(10.0);
                    let bw = (w - 10.0) * 0.5;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let primary_lbl = if is_lan {
                            "Zurück zur Lobby"
                        } else {
                            "Erneut spielen"
                        };
                        let primary_btn = egui::Button::new(
                            RichText::new(primary_lbl)
                                .size(13.0)
                                .strong()
                                .color(Color32::from_rgb(16, 18, 22)),
                        )
                        .min_size(vec2(bw, 36.0))
                        .fill(Color32::from_rgb(206, 162, 54))
                        .stroke(Stroke::new(1.2, BRASS_BRIGHT));
                        if ui.add(primary_btn).clicked() {
                            actions.push(if is_lan {
                                UiAction::ReturnToMpLobby
                            } else {
                                UiAction::RestartBattle
                            });
                        }
                        let menu_btn = egui::Button::new(
                            RichText::new("Hauptmenü").size(13.0).color(TEXT_PRIMARY),
                        )
                        .min_size(vec2(bw, 36.0))
                        .fill(CARD_BG)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                        if ui.add(menu_btn).clicked() {
                            actions.push(UiAction::ReturnToMainMenu);
                        }
                    });
                });
            });
        return actions;
    }

    let (n0, n1) = side_nation_pair(sim);
    let deu_cfg = nations.get(n0);
    let rus_cfg = nations.get(n1);
    let surviving_deu = sim
        .units
        .iter()
        .filter(|u| u.alive && u.nation == n0)
        .count();
    let surviving_rus = sim
        .units
        .iter()
        .filter(|u| u.alive && u.nation == n1)
        .count();
    let zones_deu = sim
        .zones
        .iter()
        .filter(|z| z.owner == Some(n0))
        .count();
    let zones_rus = sim
        .zones
        .iter()
        .filter(|z| z.owner == Some(n1))
        .count();
    let top_unit = sim
        .units
        .iter()
        .filter(|u| u.kills > 0)
        .max_by_key(|u| u.kills);

    let deu_accent = color_from_rgb01(deu_cfg.badge.accent_color);
    let rus_accent = color_from_rgb01(rus_cfg.badge.accent_color);

    egui::Area::new(Id::unique("warsim_after_action"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            glass_frame(
                GLASS_BG_DEEP,
                Stroke::new(1.5, with_alpha(accent, 195)),
                8,
                Margin::symmetric(26, 22),
            )
            .show(ui, |ui| {
                let w = 470.0;
                ui.set_width(w);

                // Outcome banner with winning flag (or both flags for draw).
                ui.vertical_centered(|ui| {
                    ui.horizontal(|ui| {
                        let flag_sz = vec2(44.0, 26.0);
                        match win_nation {
                            Some(n) => {
                                let (fr, _) = ui.allocate_exact_size(flag_sz, Sense::hover());
                                draw_country_flag_styled(
                                    ui.painter(),
                                    fr,
                                    &get_nation_cfg(n, nations).badge,
                                );
                            }
                            None => {
                                let (fl, _) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::hover());
                                draw_country_flag_styled(ui.painter(), fl, &deu_cfg.badge);
                                let (fr, _) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::hover());
                                draw_country_flag_styled(ui.painter(), fr, &rus_cfg.badge);
                            }
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(headline)
                                .font(FontId::proportional(28.0))
                                .strong()
                                .color(accent),
                        );
                    });
                    let aar_sub = if !sim.uses_live_economy {
                        format!(
                            "Modus: {}  •  Restzeit: {}  •  KI: {}",
                            sim.mission_mode.label_de(),
                            format_clock(sim.time_remaining_sec),
                            sim.ai_difficulty.label_de()
                        )
                    } else {
                        format!(
                            "Einsatzdauer: {}  •  KI: {}  •  Siegpunkte-Ziel: {:.0}",
                            format_clock(sim.sim_time_sec),
                            sim.ai_difficulty.label_de(),
                            sim.vp_limit
                        )
                    };
                    ui.label(
                        RichText::new(aar_sub)
                        .font(FontId::monospace(11.0))
                        .color(TEXT_SECONDARY),
                    );
                });

                ui.add_space(12.0);

                // VP or Strength comparison strip.
                let vp_limit = sim.vp_limit.max(1.0);
                ui.horizontal(|ui| {
                    let (df, _) = ui.allocate_exact_size(vec2(26.0, 16.0), Sense::hover());
                    draw_country_flag_styled(ui.painter(), df, &deu_cfg.badge);
                    let (left_lbl, right_lbl, df_frac, rf_frac) = if !sim.uses_live_economy {
                        (
                            format!("{:.0}%", sim.strength_deu_pct.clamp(0.0, 100.0)),
                            format!("{:.0}%", sim.strength_rus_pct.clamp(0.0, 100.0)),
                            (sim.strength_deu_pct / 100.0).clamp(0.0, 1.0),
                            (sim.strength_rus_pct / 100.0).clamp(0.0, 1.0),
                        )
                    } else {
                        (
                            format!("{:.0} SP", sim.vp_deu),
                            format!("{:.0} SP", sim.vp_rus),
                            (sim.vp_deu / vp_limit).clamp(0.0, 1.0),
                            (sim.vp_rus / vp_limit).clamp(0.0, 1.0),
                        )
                    };
                    ui.label(
                        RichText::new(left_lbl)
                            .font(FontId::monospace(14.0))
                            .strong()
                            .color(deu_accent),
                    );
                    let bar_w = (w - 220.0).max(140.0);
                    let (br, _) = ui.allocate_exact_size(vec2(bar_w, 8.0), Sense::hover());
                    ui.painter().rect_filled(
                        br,
                        CornerRadius::same(2),
                        Color32::from_rgba_unmultiplied(36, 44, 52, 230),
                    );
                    let half = br.width() * 0.5;
                    ui.painter().rect_filled(
                        Rect::from_min_max(
                            Pos2::new(br.left(), br.top()),
                            Pos2::new(br.left() + half * df_frac, br.bottom()),
                        ),
                        CornerRadius::same(2),
                        deu_accent,
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_max(
                            Pos2::new(br.right() - half * rf_frac, br.top()),
                            Pos2::new(br.right(), br.bottom()),
                        ),
                        CornerRadius::same(2),
                        rus_accent,
                    );
                    ui.label(
                        RichText::new(right_lbl)
                            .font(FontId::monospace(14.0))
                            .strong()
                            .color(rus_accent),
                    );
                    let (rf, _) = ui.allocate_exact_size(vec2(26.0, 16.0), Sense::hover());
                    draw_country_flag_styled(ui.painter(), rf, &rus_cfg.badge);
                });

                ui.add_space(12.0);

                // Stats table.
                Frame::new()
                    .fill(CARD_BG)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        let col_w = (w - 32.0) / 3.0;
                        let draw_row = |ui: &mut egui::Ui, label: &str, d: String, r: String, header: bool| {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    vec2(col_w, 20.0),
                                    egui::Label::new(
                                        RichText::new(d)
                                            .font(if header {
                                                FontId::proportional(11.5)
                                            } else {
                                                FontId::monospace(12.5)
                                            })
                                            .strong()
                                            .color(if header { deu_accent } else { TEXT_PRIMARY }),
                                    ),
                                );
                                ui.add_sized(
                                    vec2(col_w, 20.0),
                                    egui::Label::new(
                                        RichText::new(label)
                                            .font(FontId::proportional(11.0))
                                            .color(TEXT_SECONDARY),
                                    ),
                                );
                                ui.add_sized(
                                    vec2(col_w, 20.0),
                                    egui::Label::new(
                                        RichText::new(r)
                                            .font(if header {
                                                FontId::proportional(11.5)
                                            } else {
                                                FontId::monospace(12.5)
                                            })
                                            .strong()
                                            .color(if header { rus_accent } else { TEXT_PRIMARY }),
                                    ),
                                );
                            });
                        };

                        draw_row(
                            ui,
                            "KENNZAHL",
                            deu_cfg.short_code.clone(),
                            rus_cfg.short_code.clone(),
                            true,
                        );
                        ui.separator();
                        draw_row(
                            ui,
                            "Abschüsse",
                            sim.stats.kills_deu.to_string(),
                            sim.stats.kills_rus.to_string(),
                            false,
                        );
                        draw_row(
                            ui,
                            "Verluste",
                            sim.stats.losses_deu.to_string(),
                            sim.stats.losses_rus.to_string(),
                            false,
                        );
                        draw_row(
                            ui,
                            "Überlebend",
                            surviving_deu.to_string(),
                            surviving_rus.to_string(),
                            false,
                        );
                        draw_row(
                            ui,
                            "Gehaltene Zonen",
                            zones_deu.to_string(),
                            zones_rus.to_string(),
                            false,
                        );
                    });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Abgefeuerte Schüsse: {}", sim.stats.shots_fired))
                            .font(FontId::monospace(10.5))
                            .color(TEXT_SECONDARY),
                    );
                    if let Some(best) = top_unit {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Bester Trupp: {} ({}) — {} Absch.",
                                    best.callsign, best.archetype.name, best.kills
                                ))
                                .font(FontId::proportional(10.5))
                                .color(BRASS_BRIGHT),
                            );
                        });
                    }
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    draw_battle_log_buttons(ui, 290.0, log_saved, &mut actions);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Auto-Logs: max. 5")
                                .font(FontId::monospace(9.5))
                                .color(TEXT_MUTED),
                        );
                    });
                });

                ui.add_space(10.0);
                let btn_w = (w - 10.0) * 0.5;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let retry_btn = egui::Button::new(
                        RichText::new("Erneut spielen")
                            .size(13.5)
                            .strong()
                            .color(Color32::from_rgb(16, 18, 22)),
                    )
                    .min_size(vec2(btn_w, 36.0))
                    .fill(Color32::from_rgb(206, 162, 54))
                    .stroke(Stroke::new(1.2, BRASS_BRIGHT));
                    if ui.add(retry_btn).clicked() {
                        actions.push(UiAction::RestartBattle);
                    }

                    let menu_btn = egui::Button::new(
                        RichText::new("Hauptmenü").size(13.5).color(TEXT_PRIMARY),
                    )
                    .min_size(vec2(btn_w, 36.0))
                    .fill(CARD_BG)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                    if ui.add(menu_btn).clicked() {
                        actions.push(UiAction::ReturnToMainMenu);
                    }
                });
            });
        });

    actions
}

// ---------------------------------------------------------------------------
// 5. First-Person Direct-Control Gunner HUD
// ---------------------------------------------------------------------------

pub fn build_direct_control_hud(
    ctx: &Context,
    unit: &SimUnit,
    cfg: &NationConfig,
    zoomed: bool,
    fps: f32,
) -> Vec<UiAction> {
    let mut actions = Vec::new();
    let screen = ctx.content_rect();
    let center = screen.center();
    let painter = ctx.layer_painter(LayerId::new(Order::Background, Id::unique("dc_reticle")));

    // Subtle green-tinted optics ring when zoomed in.
    let reticle_col = if zoomed {
        Color32::from_rgba_unmultiplied(120, 255, 160, 210)
    } else {
        Color32::from_rgba_unmultiplied(245, 214, 122, 220)
    };
    if zoomed {
        let vig = Color32::from_rgba_unmultiplied(8, 28, 16, 110);
        let ring_r = screen.height().min(screen.width()) * 0.42;
        painter.circle_stroke(center, ring_r, Stroke::new(2.0, with_alpha(reticle_col, 140)));
        painter.circle_stroke(center, ring_r + 120.0, Stroke::new(240.0, vig));
    }

    // Crisp hairline crosshair + rangefinder ticks.
    let st = Stroke::new(1.4, reticle_col);
    painter.line_segment([center + vec2(-38.0, 0.0), center + vec2(-8.0, 0.0)], st);
    painter.line_segment([center + vec2(8.0, 0.0), center + vec2(38.0, 0.0)], st);
    painter.line_segment([center + vec2(0.0, -30.0), center + vec2(0.0, -8.0)], st);
    painter.line_segment([center + vec2(0.0, 8.0), center + vec2(0.0, 34.0)], st);
    painter.circle_filled(center, 2.0, reticle_col);
    for dy in [16.0, 28.0] {
        let hw = if dy > 20.0 { 10.0 } else { 6.0 };
        painter.line_segment([center + vec2(-hw, dy), center + vec2(hw, dy)], Stroke::new(1.0, reticle_col));
    }

    // Top heading & exit strip.
    let hdg = ((-unit.turret_yaw.to_degrees()) % 360.0 + 360.0) % 360.0;
    egui::Area::new(Id::unique("warsim_dc_top"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, [0.0, 12.0])
        .show(ctx, |ui| {
            glass_frame(GLASS_BG_DEEP, Stroke::new(1.0, BORDER_STRONG), 5, Margin::symmetric(12, 6)).show(
                ui,
                |ui| {
                    ui.horizontal(|ui| {
                        let (fr, _) = ui.allocate_exact_size(vec2(22.0, 14.0), Sense::hover());
                        draw_country_flag_styled(ui.painter(), fr, &cfg.badge);
                        ui.label(
                            RichText::new(format!("DIREKTSTEUERUNG  |  {hdg:03.0}°  |  {:.0} FPS", fps))
                                .font(FontId::monospace(11.5))
                                .strong()
                                .color(if zoomed { BADGE_GOOD } else { BRASS_BRIGHT }),
                        );
                        if zoomed {
                            ui.label(
                                RichText::new("OPTIK 3×")
                                    .font(FontId::monospace(10.5))
                                    .color(BADGE_GOOD),
                            );
                        }
                        if ui.small_button("Zurück [V / Esc]").clicked() {
                            actions.push(UiAction::ExitDirectControl);
                        }
                    });
                },
            );
        });

    // Bottom vehicle status & controls bar.
    egui::Area::new(Id::unique("warsim_dc_bottom"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, [0.0, -14.0])
        .show(ctx, |ui| {
            glass_frame(GLASS_BG_DEEP, Stroke::new(1.1, with_alpha(BRASS, 150)), 6, Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} ({})", unit.archetype.name, unit.callsign))
                                .font(FontId::proportional(13.5))
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.separator();
                        let hp_pct = (unit.hp_frac() * 100.0).round();
                        ui.label(
                            RichText::new(format!("HP {hp_pct:.0}%"))
                                .font(FontId::monospace(11.5))
                                .color(if unit.hp_frac() > 0.5 { BADGE_GOOD } else { BADGE_WARN }),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(format!("MUN {}", unit.ammo))
                                .font(FontId::monospace(11.5))
                                .color(TEXT_PRIMARY),
                        );
                        if unit.archetype.secondary_atgm_ammo > 0 {
                            ui.label(
                                RichText::new(format!("ATGM {}", unit.atgm_ammo))
                                    .font(FontId::monospace(11.5))
                                    .color(ORDER_ATTACK_MOVE),
                            );
                        }
                        if unit.reload_timer > 0.05 {
                            ui.label(
                                RichText::new(format!("LÄDT {:.1}s", unit.reload_timer))
                                    .font(FontId::monospace(11.0))
                                    .color(BADGE_ORANGE),
                            );
                        } else {
                            ui.label(
                                RichText::new("BEREIT")
                                    .font(FontId::monospace(11.0))
                                    .color(BADGE_GOOD),
                            );
                        }
                        if unit.archetype.has_smoke_launchers {
                            ui.separator();
                            ui.label(
                                RichText::new(format!("NEBEL {}", unit.smoke_charges))
                                    .font(FontId::monospace(11.0))
                                    .color(ORDER_SMOKE),
                            );
                        }
                        if unit.archetype.role.is_helicopter() {
                            ui.separator();
                            ui.label(
                                RichText::new(format!("HÖHE {:.0} m", unit.altitude_m))
                                    .font(FontId::monospace(11.0))
                                    .color(ORDER_COMMANDER),
                            );
                        }
                    });
                    let ctrl_hint = if unit.archetype.role.is_helicopter() {
                        "R/F Höhe · WASD Fliegen · Maus Zielen · LMB Raketen · RMB Zoom · Q ATGM · V/Esc Zurück"
                    } else {
                        "WASD Fahren · Maus Zielen · LMB Feuern · RMB Zoom · Q ATGM · G Nebel · V/Esc Zurück"
                    };
                    ui.label(
                        RichText::new(ctrl_hint)
                            .font(FontId::proportional(10.0))
                            .color(TEXT_SECONDARY),
                    );
                });
        });

    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use warsim_core::{MapData, SimWorld};

    fn test_nations() -> NationCatalog {
        NationCatalog::load_from_dir("../../data/nations").expect("load 5 nations")
    }

    #[test]
    fn headless_ui_hq_and_commander_layout_sane() {
        let nations = test_nations();
        let deu = nations.get(NationId::Germany).clone();
        let rus = nations.get(NationId::Russia).clone();
        let map = MapData::flat(77, 4096.0, 65, 128, 10.0);
        let mut sim = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Medium,
            MissionMode::Conquest,
            77,
        );
        sim.set_ai_difficulty(AiDifficulty::Hardcore);
        sim.auto_organize_taskforces(&map, NationId::Germany);
        sim.cp_deu = 1000.0;

        let ctx = Context::default();
        apply_tactical_theme(&ctx);
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let init_preset = builtin_presets_for(&deu, BattleScale::Medium, MissionMode::Conquest)
            .into_iter()
            .next()
            .expect("preset");
        let mut setup = SkirmishSetup {
            player_nation: NationId::Germany,
            enemy_nation: NationId::Russia,
            era: Era::ClassicModern,
            scale: BattleScale::Medium,
            seed: 77,
            preset: LightingPreset::Daylight,
            mission_mode: MissionMode::Conquest,
            biome: Biome::CentralEuropeSummer,
            map_type: MapType::RiverValley,
            map_size: MapSizePreset::Km4,
            weather_pref: WeatherPreference::Dynamic,
            ai_difficulty: AiDifficulty::Hard,
            roster: init_preset.roster,
            roster_name: init_preset.name,
            roster_customized: false,
            sp_slots: SkirmishSetup::default_sp_slots(
                NationId::Germany,
                NationId::Russia,
                AiDifficulty::Hard,
            ),
            sp_rules_customized: false,
            enable_bp_economy: true,
            starting_cp: 250.0,
            cp_income_mult: 1.0,
            ai_start_cp_bonus: 0.0,
            fog_of_war: true,
            vp_limit: 1000.0,
            match_duration_min: 20,
            tech_unlocked_start: 0,
        };

        // 1. Main menu + Team-Builder modal pass (2 frames so Area settles).
        let mut input = egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        };
        let mut out_menu = ctx.run_ui(input.clone(), |ui| {
            let _ = build_main_menu(ui.ctx(), &mut setup, &nations, &[], true, false);
        });
        out_menu.textures_delta.clear();
        input.time = Some(0.2);
        let mut out_menu = ctx.run_ui(input.clone(), |ui| {
            let _ = build_main_menu(ui.ctx(), &mut setup, &nations, &[], true, false);
        });
        out_menu.textures_delta.clear();
        let mut saw_team_modal = false;
        for cs in &out_menu.shapes {
            if let egui::Shape::Rect(r) = &cs.shape {
                let vis = r.rect.intersect(cs.clip_rect);
                if vis.is_positive() {
                    assert!(
                        vis.right() <= viewport.right() + 4.0 && vis.bottom() <= viewport.bottom() + 4.0,
                        "visible main menu / team builder rect overflowed viewport: vis={vis:?}, raw={:?}, clip={:?}",
                        r.rect,
                        cs.clip_rect
                    );
                }
                if r.rect.width() > 800.0 && r.rect.width() <= viewport.width() {
                    saw_team_modal = true;
                }
            }
        }
        assert!(saw_team_modal, "Team-Builder modal must render within viewport");

        // 2. Battle HUD with Commander tab & HQ Tab 0 (Nachschub) open (2 frames so Area settles).
        ctx.data_mut(|d| {
            d.insert_temp(Id::unique("warsim_left_panel_tab"), 1usize);
            d.insert_temp(Id::unique("warsim_hq_tab"), 0usize);
        });
        let hud = sim.hud_view();
        let mut out_tab0 = ctx.run_ui(input.clone(), |ui| {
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
                true,
                Biome::CentralEuropeSummer,
                FormationKind::Line,
            );
        });
        out_tab0.textures_delta.clear();
        input.time = Some(0.5);
        let mut out_tab0 = ctx.run_ui(input.clone(), |ui| {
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
                true,
                Biome::CentralEuropeSummer,
                FormationKind::Line,
            );
        });
        out_tab0.textures_delta.clear();
        assert!(!out_tab0.shapes.is_empty(), "HQ Tab 0 must produce shapes");

        // Verify HQ unit cards are NOT stretched abnormally tall (bug regression check!).
        let card_heights: Vec<f32> = out_tab0
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.rect.width() > 300.0 && r.rect.width() < 430.0 => {
                    Some(r.rect.height())
                }
                _ => None,
            })
            .collect();
        let max_card_h = card_heights.iter().copied().fold(0.0f32, f32::max);
        assert!(
            max_card_h > 60.0 && max_card_h < 165.0,
            "HQ unit card height must be compact (60..165 px), got {max_card_h:.1} px ({} matches); all wide rects: {:?}",
            card_heights.len(),
            out_tab0
                .shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Rect(r) if r.rect.width() > 200.0 && r.rect.height() > 25.0 => {
                        Some((r.rect.width().round(), r.rect.height().round()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        );

        // Verify no HQ drawer rect wildly overflows viewport width.
        for cs in &out_tab0.shapes {
            if let egui::Shape::Rect(r) = &cs.shape {
                assert!(
                    r.rect.right() <= viewport.right() + 4.0,
                    "shape rect overflowed right edge: {:?}",
                    r.rect
                );
            }
        }

        // 3. HQ Tab 1 (Doktrin-Baum) pass.
        ctx.data_mut(|d| {
            d.insert_temp(Id::unique("warsim_hq_tab"), 1usize);
        });
        input.time = Some(1.0);
        let mut out_tab1 = ctx.run_ui(input.clone(), |ui| {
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
                true,
                Biome::CentralEuropeSummer,
                FormationKind::Line,
            );
        });
        out_tab1.textures_delta.clear();
        assert!(!out_tab1.shapes.is_empty(), "HQ Tab 1 must produce shapes");

        // 4. Fixed-force Assault mode Support & Doctrines drawer pass.
        let assault_preset = builtin_presets_for(&deu, BattleScale::Small, MissionMode::Assault)
            .into_iter()
            .next()
            .expect("assault preset");
        let sim_assault = SimWorld::new_battle_with_roster(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Small,
            MissionMode::Assault,
            88,
            Some(&assault_preset.roster),
        );
        let hud_a = sim_assault.hud_view();
        assert!(!hud_a.uses_live_economy);
        input.time = Some(1.5);
        let mut out_assault = ctx.run_ui(input, |ui| {
            let _ = build_battle_hud(
                ui.ctx(),
                &hud_a,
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
                true,
                Biome::CentralEuropeSummer,
                FormationKind::Line,
            );
        });
        out_assault.textures_delta.clear();
        assert!(!out_assault.shapes.is_empty(), "Assault Support drawer must produce shapes");

        // 5. SP Battle Configurator modal pass (3v3 quick setup inside 1280x720).
        setup.apply_quick_sp_setup(QuickSpSetup::Team3v3);
        assert_eq!(setup.active_slot_count(), 6);
        assert_eq!(setup.format_summary_de(), "3v3");
        assert_eq!(setup.uniform_active_ai_difficulty(), Some(AiDifficulty::Hard));
        setup.sp_slots[2].ai_difficulty = AiDifficulty::Easy;
        assert_eq!(setup.uniform_active_ai_difficulty(), None);
        setup.sp_slots[2].ai_difficulty = AiDifficulty::Hard;
        assert_eq!(setup.uniform_active_ai_difficulty(), Some(AiDifficulty::Hard));
        let mut sp_in = egui::RawInput {
            screen_rect: Some(viewport),
            time: Some(2.0),
            ..Default::default()
        };
        let mut out_sp = ctx.run_ui(sp_in.clone(), |ui| {
            let _ = build_main_menu(ui.ctx(), &mut setup, &nations, &[], false, true);
        });
        out_sp.textures_delta.clear();
        sp_in.time = Some(2.2);
        let mut out_sp = ctx.run_ui(sp_in.clone(), |ui| {
            let _ = build_main_menu(ui.ctx(), &mut setup, &nations, &[], false, true);
        });
        out_sp.textures_delta.clear();
        for cs in &out_sp.shapes {
            if let egui::Shape::Rect(r) = &cs.shape {
                let vis = r.rect.intersect(cs.clip_rect);
                if vis.is_positive() {
                    assert!(
                        vis.right() <= viewport.right() + 4.0 && vis.bottom() <= viewport.bottom() + 4.0,
                        "SP battle config modal overflowed viewport: vis={vis:?}"
                    );
                }
            }
        }

        // 6. 6-slot 3v3 Battle HUD & SP multi-faction After-Action pass.
        let rules_3v3 = warsim_core::MatchRules {
            scale: BattleScale::Tiny,
            mission_mode: MissionMode::Conquest,
            ..warsim_core::MatchRules::default()
        };
        let sim_3v3 = SimWorld::new_multiplayer_battle_full(
            &map,
            PlayerId(0),
            nations.clone(),
            rules_3v3,
            &setup.sp_slots,
        );
        let hud_3v3 = sim_3v3.hud_view();
        sp_in.time = Some(2.5);
        let mut out_3v3 = ctx.run_ui(sp_in.clone(), |ui| {
            let _ = build_battle_hud(
                ui.ctx(),
                &hud_3v3,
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
                FormationKind::Line,
            );
        });
        out_3v3.textures_delta.clear();
        assert!(!out_3v3.shapes.is_empty());

        sp_in.time = Some(2.8);
        let mut out_aar = ctx.run_ui(sp_in.clone(), |ui| {
            let _ = build_after_action(ui.ctx(), &hud_3v3, &nations, false);
        });
        out_aar.textures_delta.clear();
        assert!(!out_aar.shapes.is_empty());

        // 7. Regression: multi-slot Annihilation & Conquest HUD must NEVER show "DEU vs. RUS"
        //    and must keep all speed buttons ("0.5×", "1×", "2×", "4×") visible and non-overlapping.
        fn collect_shape_texts(shapes: &[egui::epaint::ClippedShape], out: &mut Vec<(String, Rect)>) {
            fn walk(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
                match shape {
                    egui::Shape::Text(t) => {
                        let r = Rect::from_min_size(t.pos, t.galley.size()).intersect(clip);
                        if r.is_positive() {
                            out.push((t.galley.text().to_string(), r));
                        }
                    }
                    egui::Shape::Vec(vs) => {
                        for s in vs {
                            walk(s, clip, out);
                        }
                    }
                    _ => {}
                }
            }
            for cs in shapes {
                walk(&cs.shape, cs.clip_rect, out);
            }
        }

        let mk_slot = |id: u8, nat: NationId, team: u8, is_ai: bool| {
            let mut s = warsim_core::PlayerSlotConfig::empty(PlayerId(id), nat, team);
            s.active = true;
            s.is_ai = is_ai;
            s.ai_difficulty = AiDifficulty::Hardcore;
            s
        };

        // 7a. 4-player FFA Annihilation (CHN, FRA, GBR, DEU).
        let ffa_slots = [
            mk_slot(0, NationId::China, 0, false),
            mk_slot(1, NationId::France, 1, true),
            mk_slot(2, NationId::Britain, 2, true),
            mk_slot(3, NationId::Germany, 3, true),
        ];
        let rules_ffa_ann = warsim_core::MatchRules {
            scale: BattleScale::Tiny,
            mission_mode: MissionMode::Annihilation,
            ..warsim_core::MatchRules::default()
        };
        let sim_ffa_ann = SimWorld::new_multiplayer_battle_full(
            &map,
            PlayerId(0),
            nations.clone(),
            rules_ffa_ann.clone(),
            &ffa_slots,
        );
        let hud_ffa_ann = sim_ffa_ann.hud_view();
        let mut out_ffa_ann = egui::FullOutput::default();
        for k in 0..2 {
            sp_in.time = Some(3.0 + k as f64 * 0.1);
            out_ffa_ann = ctx.run_ui(sp_in.clone(), |ui| {
                let _ = build_battle_hud(
                    ui.ctx(),
                    &hud_ffa_ann,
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
                    FormationKind::Line,
                );
            });
            out_ffa_ann.textures_delta.clear();
        }
        let mut texts_ffa_ann = Vec::new();
        collect_shape_texts(&out_ffa_ann.shapes, &mut texts_ffa_ann);
        assert!(
            texts_ffa_ann.iter().any(|(t, _)| t.contains("GEFECHTSSTÄRKE (4 TEAMS)")),
            "4-player Annihilation must show 'GEFECHTSSTÄRKE (4 TEAMS)'"
        );
        assert!(
            !texts_ffa_ann.iter().any(|(t, _)| t.contains("DEU vs. RUS")),
            "4-player Annihilation must NEVER show legacy 'DEU vs. RUS'"
        );
        let mut max_speed_bottom = 0.0f32;
        for lbl in ["0.5×", "1×", "2×", "4×"] {
            let (_, sr) = texts_ffa_ann
                .iter()
                .find(|(t, _)| t == lbl)
                .unwrap_or_else(|| panic!("Speed button '{lbl}' missing in 4P FFA Annihilation"));
            assert!(
                sr.right() <= viewport.right() + 1.0 && sr.bottom() <= viewport.bottom() + 1.0,
                "Speed button '{lbl}' clipped outside viewport: {sr:?}"
            );
            max_speed_bottom = max_speed_bottom.max(sr.bottom());
        }
        if let Some((_, t1r)) = texts_ffa_ann.iter().find(|(t, _)| t.starts_with("T1:")) {
            assert!(
                t1r.top() >= max_speed_bottom,
                "Multi-team strength bar ({t1r:?}) overlaps speed controls (bottom={max_speed_bottom})"
            );
        } else {
            panic!("Expected 4-player multi-team strength bar below top bar");
        }

        // 7b. 4-player FFA Conquest speed controls vs ticket bar.
        let rules_ffa_conq = warsim_core::MatchRules {
            scale: BattleScale::Tiny,
            mission_mode: MissionMode::Conquest,
            ..warsim_core::MatchRules::default()
        };
        let sim_ffa_conq = SimWorld::new_multiplayer_battle_full(
            &map,
            PlayerId(0),
            nations.clone(),
            rules_ffa_conq,
            &ffa_slots,
        );
        let hud_ffa_conq = sim_ffa_conq.hud_view();
        let mut out_ffa_conq = egui::FullOutput::default();
        for k in 0..2 {
            sp_in.time = Some(3.4 + k as f64 * 0.1);
            out_ffa_conq = ctx.run_ui(sp_in.clone(), |ui| {
                let _ = build_battle_hud(
                    ui.ctx(),
                    &hud_ffa_conq,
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
                    FormationKind::Line,
                );
            });
            out_ffa_conq.textures_delta.clear();
        }
        let mut texts_ffa_conq = Vec::new();
        collect_shape_texts(&out_ffa_conq.shapes, &mut texts_ffa_conq);
        let mut max_speed_bottom_c = 0.0f32;
        for lbl in ["0.5×", "1×", "2×", "4×"] {
            let (_, sr) = texts_ffa_conq
                .iter()
                .find(|(t, _)| t == lbl)
                .unwrap_or_else(|| panic!("Speed button '{lbl}' missing in 4P FFA Conquest"));
            assert!(
                sr.right() <= viewport.right() + 1.0 && sr.bottom() <= viewport.bottom() + 1.0,
                "Speed button '{lbl}' clipped outside viewport in Conquest: {sr:?}"
            );
            max_speed_bottom_c = max_speed_bottom_c.max(sr.bottom());
        }
        if let Some((_, t1r)) = texts_ffa_conq.iter().find(|(t, _)| t.starts_with("T1:")) {
            assert!(
                t1r.top() >= max_speed_bottom_c,
                "Conquest ticket bar ({t1r:?}) overlaps speed controls (bottom={max_speed_bottom_c})"
            );
        }

        // 7c. 2-team multi-slot Annihilation (CHN+FRA vs. GBR+DEU).
        let t2_slots = [
            mk_slot(0, NationId::China, 0, false),
            mk_slot(1, NationId::France, 0, true),
            mk_slot(2, NationId::Britain, 1, true),
            mk_slot(3, NationId::Germany, 1, true),
        ];
        let sim_t2_ann = SimWorld::new_multiplayer_battle_full(
            &map,
            PlayerId(0),
            nations.clone(),
            rules_ffa_ann,
            &t2_slots,
        );
        let hud_t2_ann = sim_t2_ann.hud_view();
        // Restore reused `ctx` check with diagnostic to confirm whether egui clips reused Area!
        let mut out_t2_ann = egui::FullOutput::default();
        for k in 0..2 {
            sp_in.time = Some(3.8 + k as f64 * 0.1);
            out_t2_ann = ctx.run_ui(sp_in.clone(), |ui| {
                let _ = build_battle_hud(
                    ui.ctx(),
                    &hud_t2_ann,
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
                    FormationKind::Line,
                );
            });
            out_t2_ann.textures_delta.clear();
        }
        let mut texts_t2 = Vec::new();
        collect_shape_texts(&out_t2_ann.shapes, &mut texts_t2);
        let mut raw_t2 = Vec::new();
        for cs in &out_t2_ann.shapes {
            if let egui::Shape::Text(t) = &cs.shape {
                if t.galley.text().contains("0.5") || t.galley.text().contains("GEFECHTSST") || t.galley.text().contains("00:00 /") {
                    raw_t2.push((t.galley.text().to_string(), t.pos, cs.clip_rect));
                }
            }
        }
        assert!(
            texts_t2
                .iter()
                .any(|(t, _)| t.contains("GEFECHTSSTÄRKE CHN+FRA vs. GBR+DEU")),
            "2-team Annihilation must show 'GEFECHTSSTÄRKE CHN+FRA vs. GBR+DEU', raw_t2={raw_t2:?}"
        );
        for lbl in ["0.5×", "1×", "2×", "4×"] {
            let (_, sr) = texts_t2
                .iter()
                .find(|(t, _)| t == lbl)
                .unwrap_or_else(|| panic!("Speed button '{lbl}' missing in 2-team Annihilation"));
            assert!(
                sr.left() >= 0.0 && sr.right() <= viewport.right() + 1.0 && sr.bottom() <= viewport.bottom() + 1.0,
                "Speed button '{lbl}' out of viewport in 2-team Annihilation: {sr:?}"
            );
        }
        assert!(
            !texts_t2.iter().any(|(t, _)| t.contains("DEU vs. RUS")),
            "2-team Annihilation must NEVER show legacy 'DEU vs. RUS'"
        );
    }
}
