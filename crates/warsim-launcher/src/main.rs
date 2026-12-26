#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod updater;

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, vec2,
};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use updater::{
    GAME_DIR_NAME, GAME_EXE_NAME, InstalledState, LauncherConfig, ReleaseInfo, WorkerEvent,
    download_and_install, fetch_latest_release, is_newer_version, is_valid_repo, launch_game,
    launcher_base_dir, load_config, load_installed_state, save_config,
};

const BG_DARK: Color32 = Color32::from_rgb(12, 16, 22);
const CARD_BG: Color32 = Color32::from_rgb(20, 27, 35);
const CARD_BG_MUTED: Color32 = Color32::from_rgb(15, 20, 26);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(56, 68, 82);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(232, 238, 244);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(158, 172, 186);
const TEXT_MUTED: Color32 = Color32::from_rgb(112, 126, 140);
const BRASS: Color32 = Color32::from_rgb(206, 162, 54);
const BRASS_BRIGHT: Color32 = Color32::from_rgb(238, 200, 96);
const GREEN: Color32 = Color32::from_rgb(86, 198, 126);
const RED: Color32 = Color32::from_rgb(224, 96, 92);
const CYAN: Color32 = Color32::from_rgb(98, 192, 240);

#[derive(Clone, Debug)]
enum LauncherStatus {
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable,
    Downloading {
        downloaded: u64,
        total: u64,
        speed_bps: f64,
    },
    Installing(String),
    Error(String),
    NeedsRepo,
}

struct LauncherApp {
    launcher_dir: PathBuf,
    config: LauncherConfig,
    repo_input: String,
    installed: Option<InstalledState>,
    latest: Option<ReleaseInfo>,
    status: LauncherStatus,
    settings_open: bool,
    worker_rx: Option<Receiver<WorkerEvent>>,
    inline_error: Option<String>,
}

impl LauncherApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        let launcher_dir = launcher_base_dir();
        let config = load_config(&launcher_dir);
        let installed = load_installed_state(&launcher_dir);
        let repo_input = config.github_repo.clone();
        let valid_repo = is_valid_repo(&config.github_repo);
        let mut app = Self {
            launcher_dir,
            config,
            repo_input,
            installed,
            latest: None,
            status: if valid_repo {
                LauncherStatus::Idle
            } else {
                LauncherStatus::NeedsRepo
            },
            settings_open: !valid_repo,
            worker_rx: None,
            inline_error: None,
        };
        if valid_repo && app.config.auto_check_on_start {
            app.start_check_updates();
        }
        app
    }

    fn is_busy(&self) -> bool {
        matches!(
            self.status,
            LauncherStatus::Checking
                | LauncherStatus::Downloading { .. }
                | LauncherStatus::Installing(_)
        )
    }

    fn has_game_exe(&self) -> bool {
        self.launcher_dir
            .join(GAME_DIR_NAME)
            .join(GAME_EXE_NAME)
            .exists()
    }

    fn start_check_updates(&mut self) {
        if self.is_busy() {
            return;
        }
        let repo = self.config.github_repo.trim().to_string();
        if !is_valid_repo(&repo) {
            self.status = LauncherStatus::NeedsRepo;
            self.settings_open = true;
            return;
        }
        self.inline_error = None;
        self.status = LauncherStatus::Checking;
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);
        thread::spawn(move || match fetch_latest_release(&repo) {
            Ok(info) => {
                let _ = tx.send(WorkerEvent::CheckSucceeded(info));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::CheckFailed(e));
            }
        });
    }

    fn start_download_and_install(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(release) = self.latest.clone() else {
            self.start_check_updates();
            return;
        };
        self.inline_error = None;
        self.status = LauncherStatus::Downloading {
            downloaded: 0,
            total: release.asset_size,
            speed_bps: 0.0,
        };
        let dir = self.launcher_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);
        thread::spawn(move || match download_and_install(&release, &dir, &tx) {
            Ok(state) => {
                let _ = tx.send(WorkerEvent::InstallSucceeded(state));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::InstallFailed(e));
            }
        });
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        let mut finished = false;
        if let Some(ref rx) = self.worker_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    WorkerEvent::CheckSucceeded(info) => {
                        let inst_ver = self.installed.as_ref().map(|s| s.version.as_str());
                        let newer = !self.has_game_exe()
                            || is_newer_version(inst_ver, &info.tag_name);
                        self.latest = Some(info);
                        self.status = if newer {
                            LauncherStatus::UpdateAvailable
                        } else {
                            LauncherStatus::UpToDate
                        };
                        finished = true;
                    }
                    WorkerEvent::CheckFailed(err) => {
                        self.status = LauncherStatus::Error(err);
                        finished = true;
                    }
                    WorkerEvent::DownloadProgress {
                        downloaded,
                        total,
                        speed_bps,
                    } => {
                        self.status = LauncherStatus::Downloading {
                            downloaded,
                            total,
                            speed_bps,
                        };
                    }
                    WorkerEvent::StatusText(msg) => {
                        self.status = LauncherStatus::Installing(msg);
                    }
                    WorkerEvent::InstallSucceeded(state) => {
                        self.installed = Some(state);
                        self.status = LauncherStatus::UpToDate;
                        finished = true;
                    }
                    WorkerEvent::InstallFailed(err) => {
                        self.status = LauncherStatus::Error(err);
                        finished = true;
                    }
                }
            }
        }
        if finished {
            self.worker_rx = None;
        }
        if self.is_busy() {
            ctx.request_repaint();
        }
    }

    fn try_launch(&mut self, ctx: &egui::Context) {
        match launch_game(&self.launcher_dir) {
            Ok(()) => {
                self.inline_error = None;
                if self.config.auto_close_on_launch {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => {
                self.inline_error = Some(e);
            }
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_worker(&ctx);

        Frame::new()
            .fill(BG_DARK)
            .inner_margin(Margin::symmetric(20, 16))
            .show(ui, |ui| {
                // Header
                ui.horizontal(|ui| {
                    let (bar, _) = ui.allocate_exact_size(vec2(4.0, 38.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), BRASS);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("WARSIM")
                                .font(FontId::proportional(24.0))
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("Launcher & Auto-Updater")
                                .font(FontId::proportional(11.0))
                                .color(TEXT_SECONDARY),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let gear_btn = egui::Button::new(
                            RichText::new(if self.settings_open {
                                "Zurück"
                            } else {
                                "Einstellungen"
                            })
                            .size(11.0)
                            .color(if self.settings_open {
                                BRASS_BRIGHT
                            } else {
                                TEXT_PRIMARY
                            }),
                        )
                        .min_size(vec2(96.0, 26.0))
                        .fill(CARD_BG)
                        .stroke(Stroke::new(
                            1.0,
                            if self.settings_open {
                                BRASS
                            } else {
                                BORDER_SUBTLE
                            },
                        ));
                        if ui.add(gear_btn).clicked() {
                            self.settings_open = !self.settings_open;
                        }

                        let ver_txt = match &self.installed {
                            Some(st) => format!("Installiert: {}", st.version),
                            None if self.has_game_exe() => "Installiert (lokal)".to_string(),
                            None => "Nicht installiert".to_string(),
                        };
                        let ver_col = if self.has_game_exe() {
                            GREEN
                        } else {
                            TEXT_MUTED
                        };
                        let vg = ui.painter().layout_no_wrap(
                            ver_txt,
                            FontId::monospace(10.0),
                            ver_col,
                        );
                        let (vr, _) =
                            ui.allocate_exact_size(vg.size() + vec2(12.0, 8.0), Sense::hover());
                        ui.painter().rect(
                            vr,
                            CornerRadius::same(4),
                            CARD_BG,
                            Stroke::new(0.8, Color32::from_rgba_unmultiplied(ver_col.r(), ver_col.g(), ver_col.b(), 120)),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            egui::pos2(vr.left() + 6.0, vr.center().y - vg.size().y * 0.5),
                            vg,
                            ver_col,
                        );
                    });
                });

                ui.add_space(10.0);
                let (line_r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(
                    line_r,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(206, 162, 54, 95),
                );
                ui.add_space(12.0);

                if self.settings_open {
                    self.draw_settings(ui);
                } else {
                    self.draw_main(ui, &ctx);
                }
            });
    }
}

impl LauncherApp {
    fn draw_settings(&mut self, ui: &mut egui::Ui) {
        Frame::new()
            .fill(CARD_BG)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("UPDATE-QUELLE (GITHUB RELEASES)")
                        .font(FontId::proportional(11.0))
                        .strong()
                        .color(BRASS_BRIGHT),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Repository (Format: owner/repo)")
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(3.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.repo_input)
                        .font(FontId::monospace(12.0))
                        .hint_text("z. B. deinname/warSim")
                        .desired_width(ui.available_width())
                        .margin(Margin::symmetric(8, 6)),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Öffentliches GitHub-Repo mit Releases (.zip). Wird in launcher_config.ron gespeichert.",
                    )
                    .size(10.0)
                    .color(TEXT_MUTED),
                );

                ui.add_space(12.0);
                ui.checkbox(
                    &mut self.config.auto_check_on_start,
                    RichText::new("Beim Start automatisch nach Updates suchen")
                        .size(11.5)
                        .color(TEXT_PRIMARY),
                );
                ui.checkbox(
                    &mut self.config.auto_close_on_launch,
                    RichText::new("Launcher nach Spielstart schließen")
                        .size(11.5)
                        .color(TEXT_PRIMARY),
                );

                if let Some(ref err) = self.inline_error {
                    ui.add_space(8.0);
                    ui.label(RichText::new(err).size(11.0).color(RED));
                }

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let save_btn = egui::Button::new(
                        RichText::new("Speichern & Prüfen")
                            .size(12.0)
                            .strong()
                            .color(Color32::from_rgb(16, 18, 22)),
                    )
                    .min_size(vec2(160.0, 32.0))
                    .fill(BRASS)
                    .stroke(Stroke::new(1.0, BRASS_BRIGHT));
                    if ui.add(save_btn).clicked() {
                        let trimmed = self.repo_input.trim().to_string();
                        if !is_valid_repo(&trimmed) {
                            self.inline_error = Some(
                                "Bitte im Format 'owner/repo' eingeben (z. B. fabian/warSim)."
                                    .to_string(),
                            );
                        } else {
                            self.config.github_repo = trimmed;
                            if let Err(e) = save_config(&self.launcher_dir, &self.config) {
                                self.inline_error = Some(e);
                            } else {
                                self.inline_error = None;
                                self.settings_open = false;
                                self.start_check_updates();
                            }
                        }
                    }

                    if is_valid_repo(&self.config.github_repo) {
                        let cancel_btn = egui::Button::new(
                            RichText::new("Abbrechen")
                                .size(11.5)
                                .color(TEXT_SECONDARY),
                        )
                        .min_size(vec2(96.0, 32.0))
                        .fill(CARD_BG_MUTED)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                        if ui.add(cancel_btn).clicked() {
                            self.repo_input = self.config.github_repo.clone();
                            self.inline_error = None;
                            self.settings_open = false;
                        }
                    }
                });
            });
    }

    fn draw_main(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let (status_title, status_sub, status_col) = match &self.status {
            LauncherStatus::Idle => (
                "Bereit".to_string(),
                format!("Repository: {}", self.config.github_repo),
                TEXT_SECONDARY,
            ),
            LauncherStatus::NeedsRepo => (
                "Kein Update-Repository konfiguriert".to_string(),
                "Bitte unter Einstellungen dein GitHub-Repo eintragen.".to_string(),
                BRASS_BRIGHT,
            ),
            LauncherStatus::Checking => (
                "Suche nach Updates…".to_string(),
                format!("Frage GitHub ({}) ab…", self.config.github_repo),
                CYAN,
            ),
            LauncherStatus::UpToDate => (
                "Spiel ist aktuell".to_string(),
                self.latest
                    .as_ref()
                    .map(|r| format!("Neueste Version: {}", r.tag_name))
                    .unwrap_or_else(|| "Bereit zum Starten.".to_string()),
                GREEN,
            ),
            LauncherStatus::UpdateAvailable => {
                let tag = self
                    .latest
                    .as_ref()
                    .map(|r| r.tag_name.as_str())
                    .unwrap_or("?");
                let title = if self.has_game_exe() {
                    format!("Update verfügbar: {tag}")
                } else {
                    format!("Bereit zur Installation: {tag}")
                };
                let size_mb = self
                    .latest
                    .as_ref()
                    .map(|r| r.asset_size as f64 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);
                let sub = if size_mb > 0.01 {
                    format!("Downloadgröße: {size_mb:.1} MB · SHA-256 geschützt")
                } else {
                    "Klicke auf Aktualisieren / Installieren.".to_string()
                };
                (title, sub, BRASS_BRIGHT)
            }
            LauncherStatus::Downloading {
                downloaded,
                total,
                speed_bps,
            } => {
                let dl_mb = *downloaded as f64 / (1024.0 * 1024.0);
                let tot_mb = *total as f64 / (1024.0 * 1024.0);
                let spd_mb = *speed_bps / (1024.0 * 1024.0);
                (
                    "Lade Update herunter…".to_string(),
                    if *total > 0 {
                        format!("{dl_mb:.1} / {tot_mb:.1} MB  ·  {spd_mb:.1} MB/s")
                    } else {
                        format!("{dl_mb:.1} MB  ·  {spd_mb:.1} MB/s")
                    },
                    CYAN,
                )
            }
            LauncherStatus::Installing(msg) => (
                "Installiere Update…".to_string(),
                msg.clone(),
                CYAN,
            ),
            LauncherStatus::Error(err) => (
                "Hinweis / Fehler".to_string(),
                err.clone(),
                RED,
            ),
        };

        // Status banner card
        Frame::new()
            .fill(CARD_BG)
            .stroke(Stroke::new(
                1.1,
                Color32::from_rgba_unmultiplied(status_col.r(), status_col.g(), status_col.b(), 150),
            ))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(status_title)
                        .font(FontId::proportional(14.0))
                        .strong()
                        .color(status_col),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(status_sub)
                        .font(FontId::proportional(11.0))
                        .color(TEXT_SECONDARY),
                );

                // Progress bar while downloading/installing
                match &self.status {
                    LauncherStatus::Downloading {
                        downloaded, total, ..
                    } => {
                        ui.add_space(7.0);
                        let frac = if *total > 0 {
                            (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
                        } else {
                            0.3
                        };
                        ui.add(egui::ProgressBar::new(frac).desired_height(8.0));
                    }
                    LauncherStatus::Installing(_) => {
                        ui.add_space(7.0);
                        ui.add(egui::ProgressBar::new(0.95).animate(true).desired_height(8.0));
                    }
                    _ => {}
                }
            });

        ui.add_space(10.0);

        // Changelog / Release Notes card
        let notes_h = (ui.available_height() - 70.0).max(110.0);
        Frame::new()
            .fill(CARD_BG_MUTED)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(notes_h);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("PATCHNOTES")
                            .font(FontId::proportional(10.0))
                            .strong()
                            .color(TEXT_SECONDARY),
                    );
                    if let Some(ref rel) = self.latest {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{}  ·  {}", rel.title, rel.published_at))
                                    .font(FontId::monospace(9.4))
                                    .color(TEXT_MUTED),
                            );
                        });
                    }
                });
                ui.add_space(4.0);
                ScrollArea::vertical()
                    .max_height((notes_h - 32.0).max(70.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let body = match &self.latest {
                            Some(rel) if !rel.body.is_empty() => rel.body.as_str(),
                            Some(_) => "Keine Release-Notizen hinterlegt.",
                            None => "Noch keine Release-Informationen geladen.",
                        };
                        ui.label(
                            RichText::new(body)
                                .font(FontId::proportional(11.2))
                                .color(TEXT_PRIMARY),
                        );
                    });
            });

        if let Some(ref err) = self.inline_error {
            ui.add_space(5.0);
            ui.label(RichText::new(err).size(10.6).color(RED));
        }

        ui.add_space(12.0);

        // Bottom CTA row
        let busy = self.is_busy();
        let installed_ok = self.has_game_exe();
        let update_avail = matches!(self.status, LauncherStatus::UpdateAvailable);
        let offline_err = matches!(self.status, LauncherStatus::Error(_));

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            let (primary_lbl, is_install_action) = if update_avail && !installed_ok {
                ("INSTALLIEREN", true)
            } else if update_avail && installed_ok {
                ("AKTUALISIEREN", true)
            } else if installed_ok {
                ("SPIELEN", false)
            } else {
                ("INSTALLIEREN", true)
            };

            let primary_enabled = !busy && (installed_ok || self.latest.is_some());
            let primary_btn = egui::Button::new(
                RichText::new(primary_lbl)
                    .font(FontId::proportional(13.5))
                    .strong()
                    .color(if primary_enabled {
                        Color32::from_rgb(16, 18, 22)
                    } else {
                        TEXT_MUTED
                    }),
            )
            .min_size(vec2(170.0, 38.0))
            .fill(if primary_enabled {
                BRASS
            } else {
                CARD_BG_MUTED
            })
            .stroke(Stroke::new(
                1.2,
                if primary_enabled {
                    BRASS_BRIGHT
                } else {
                    BORDER_SUBTLE
                },
            ));
            if ui.add_enabled(primary_enabled, primary_btn).clicked() {
                if is_install_action {
                    self.start_download_and_install();
                } else {
                    self.try_launch(ctx);
                }
            }

            if installed_ok && (update_avail || offline_err) {
                let off_btn = egui::Button::new(
                    RichText::new("Offline starten")
                        .size(11.5)
                        .color(TEXT_PRIMARY),
                )
                .min_size(vec2(114.0, 38.0))
                .fill(CARD_BG)
                .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                if ui.add_enabled(!busy, off_btn).clicked() {
                    self.try_launch(ctx);
                }
            }

            let check_btn = egui::Button::new(
                RichText::new("Update prüfen")
                    .size(11.5)
                    .color(TEXT_PRIMARY),
            )
            .min_size(vec2(112.0, 38.0))
            .fill(CARD_BG)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE));
            if ui.add_enabled(!busy, check_btn).clicked() {
                self.start_check_updates();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dir_btn = egui::Button::new(
                    RichText::new("Ordner öffnen")
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                )
                .min_size(vec2(106.0, 38.0))
                .fill(CARD_BG_MUTED)
                .stroke(Stroke::new(1.0, BORDER_SUBTLE));
                if ui.add(dir_btn).clicked() {
                    let _ = Command::new("explorer").arg(&self.launcher_dir).spawn();
                }
            });
        });
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_DARK;
    visuals.panel_fill = BG_DARK;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(206, 162, 54, 96);
    visuals.selection.stroke = Stroke::new(1.0, BRASS_BRIGHT);
    visuals.widgets.inactive.bg_fill = CARD_BG;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(33, 41, 48);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BRASS);
    visuals.widgets.active.bg_fill = Color32::from_rgb(40, 48, 56);
    visuals.widgets.active.bg_stroke = Stroke::new(1.2, BRASS_BRIGHT);
    ctx.set_visuals(visuals);
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("WarSim Launcher")
            .with_inner_size([640.0, 440.0])
            .with_min_inner_size([560.0, 380.0])
            .with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "WarSim Launcher",
        options,
        Box::new(|cc| Ok(Box::new(LauncherApp::new(cc)))),
    )
}
