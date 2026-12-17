use std::path::PathBuf;
use egui::Color32;
use serde::{Deserialize, Serialize};

use crate::{BG_PANEL, BG_BORDER};

// ── Config ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub agent_name: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub trace_bin: String,
    #[serde(default)]
    pub graph_path: String,
    #[serde(default = "default_api_port")]
    pub api_port: u16,
    #[serde(default)]
    pub start_api_on_launch: bool,
    #[serde(default = "default_true")]
    pub sidebar_auto_hide: bool,
    #[serde(default = "default_true")]
    pub filter_auto_hide: bool,
}

fn default_provider()  -> String { "Anthropic".to_string() }
fn default_api_port()  -> u16   { 7384 }
fn default_true()      -> bool  { true }

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            agent_name:          String::new(),
            model:               String::new(),
            provider:            default_provider(),
            trace_bin:           String::new(),
            graph_path:          String::new(),
            api_port:            default_api_port(),
            start_api_on_launch: false,
            sidebar_auto_hide:   true,
            filter_auto_hide:    true,
        }
    }
}

pub fn config_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".trace").join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(config: &AppConfig) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(config) {
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

// ── UI ────────────────────────────────────────────────────────────────────────

const LABEL_W: f32 = 160.0;
const INPUT_W: f32 = 280.0;
const SECTION_COLOR: Color32 = Color32::from_rgb(0x44, 0x44, 0x58);

/// Paint the full-screen settings overlay.
/// Returns true if the user clicked the close button (caller should hide the overlay).
pub fn paint_settings(ctx: &egui::Context, config: &mut AppConfig) -> bool {
    let mut should_close = false;
    let screen = ctx.screen_rect();

    egui::Area::new(egui::Id::new("settings_overlay"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            // Full-screen backdrop
            ui.painter().rect_filled(screen, 0.0, BG_PANEL);
            ui.set_clip_rect(screen);

            // Top bar
            let bar_rect = egui::Rect::from_min_size(screen.min, egui::vec2(screen.width(), 52.0));
            ui.painter().rect_filled(bar_rect, 0.0, Color32::from_rgb(0x0d, 0x0d, 0x14));
            ui.painter().line_segment(
                [bar_rect.left_bottom(), bar_rect.right_bottom()],
                egui::Stroke::new(1.0, BG_BORDER),
            );

            // Title
            ui.painter().text(
                egui::pos2(bar_rect.min.x + 24.0, bar_rect.center().y),
                egui::Align2::LEFT_CENTER,
                "Settings",
                egui::FontId::proportional(15.0),
                Color32::from_gray(210),
            );

            // Close button (top-right)
            let close_size = 32.0_f32;
            let close_rect = egui::Rect::from_min_size(
                egui::pos2(bar_rect.max.x - close_size - 12.0, bar_rect.center().y - close_size / 2.0),
                egui::vec2(close_size, close_size),
            );
            let close_resp = ui.allocate_rect(close_rect, egui::Sense::click());
            let close_color = if close_resp.hovered() { Color32::from_gray(220) } else { Color32::from_gray(100) };
            ui.painter().text(
                close_rect.center(),
                egui::Align2::CENTER_CENTER,
                "✕",
                egui::FontId::proportional(14.0),
                close_color,
            );
            if close_resp.clicked() {
                should_close = true;
            }

            // Scroll area below bar
            let content_rect = egui::Rect::from_min_max(
                egui::pos2(screen.min.x, screen.min.y + 52.0),
                screen.max,
            );
            let mut child_ui = ui.child_ui(content_rect, egui::Layout::top_down(egui::Align::Min), None);
            egui::ScrollArea::vertical()
                .id_source("settings_scroll")
                .show(&mut child_ui, |ui| {
                    let before = serde_json::to_string(config as &AppConfig).unwrap_or_default();

                    ui.add_space(32.0);
                    let changed = paint_sections(ui, config);
                    ui.add_space(48.0);

                    // Save on any change
                    if changed {
                        let after = serde_json::to_string(config as &AppConfig).unwrap_or_default();
                        if before != after {
                            save_config(config);
                        }
                    }
                });
        });

    should_close
}

fn paint_sections(ui: &mut egui::Ui, config: &mut AppConfig) -> bool {
    let mut changed = false;
    let max_w = ui.available_width().min(680.0);
    let left_pad = ((ui.available_width() - max_w) / 2.0).max(48.0);

    // ── IDENTITY ──────────────────────────────────────────────────────────────
    section_header(ui, left_pad, "IDENTITY");

    changed |= row_text(ui, left_pad, "Agent name", &mut config.agent_name, "e.g. backend");
    changed |= row_text(ui, left_pad, "Model",      &mut config.model,      "e.g. claude-sonnet-4-6");

    // Provider dropdown
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.add_sized([LABEL_W, 20.0], egui::Label::new(
            egui::RichText::new("Provider").color(Color32::from_gray(130)).size(13.0)
        ));
        let prev = config.provider.clone();
        egui::ComboBox::from_id_source("provider_combo")
            .width(INPUT_W)
            .selected_text(&config.provider)
            .show_ui(ui, |ui| {
                for opt in &["Anthropic", "OpenAI", "Ollama", "Other"] {
                    ui.selectable_value(&mut config.provider, opt.to_string(), *opt);
                }
            });
        if config.provider != prev { changed = true; }
    });

    ui.add_space(28.0);
    divider(ui);

    // ── CONNECTIONS ───────────────────────────────────────────────────────────
    section_header(ui, left_pad, "CONNECTIONS");

    changed |= row_text(ui, left_pad, "Trace binary", &mut config.trace_bin,  "auto-detect from PATH");
    changed |= row_text(ui, left_pad, "Graph path",   &mut config.graph_path, "auto-detect from cwd");

    // API port
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.add_sized([LABEL_W, 20.0], egui::Label::new(
            egui::RichText::new("API port").color(Color32::from_gray(130)).size(13.0)
        ));
        let prev = config.api_port;
        ui.add(egui::DragValue::new(&mut config.api_port).range(1u16..=65535u16));
        if config.api_port != prev { changed = true; }
    });

    // Start API on launch toggle
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.add_sized([LABEL_W, 20.0], egui::Label::new(
            egui::RichText::new("Start API on launch").color(Color32::from_gray(130)).size(13.0)
        ));
        let prev = config.start_api_on_launch;
        ui.checkbox(&mut config.start_api_on_launch, "");
        if config.start_api_on_launch != prev { changed = true; }
    });

    ui.add_space(28.0);
    divider(ui);

    // ── APPEARANCE ────────────────────────────────────────────────────────────
    section_header(ui, left_pad, "APPEARANCE");

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.add_sized([LABEL_W, 20.0], egui::Label::new(
            egui::RichText::new("Sidebar auto-hide").color(Color32::from_gray(130)).size(13.0)
        ));
        let prev = config.sidebar_auto_hide;
        ui.checkbox(&mut config.sidebar_auto_hide, "");
        if config.sidebar_auto_hide != prev { changed = true; }
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.add_sized([LABEL_W, 20.0], egui::Label::new(
            egui::RichText::new("Filter bar auto-hide").color(Color32::from_gray(130)).size(13.0)
        ));
        let prev = config.filter_auto_hide;
        ui.checkbox(&mut config.filter_auto_hide, "");
        if config.filter_auto_hide != prev { changed = true; }
    });

    ui.add_space(28.0);
    divider(ui);

    // ── ABOUT ─────────────────────────────────────────────────────────────────
    section_header(ui, left_pad, "ABOUT");

    about_row(ui, left_pad, "Version",  "v0.1.1");
    about_row(ui, left_pad, "GitHub",   "github.com/henacanc/trace");
    about_row(ui, left_pad, "License",  "Elastic License 2.0");

    changed
}

// ── Row helpers ───────────────────────────────────────────────────────────────

fn section_header(ui: &mut egui::Ui, left_pad: f32, label: &str) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.label(egui::RichText::new(label)
            .color(SECTION_COLOR)
            .size(10.5)
            .extra_letter_spacing(1.5));
    });
    ui.add_space(16.0);
}

fn row_text(ui: &mut egui::Ui, left_pad: f32, label: &str, value: &mut String, hint: &str) -> bool {
    ui.add_space(10.0);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.add_sized([LABEL_W, 20.0], egui::Label::new(
            egui::RichText::new(label).color(Color32::from_gray(130)).size(13.0)
        ));
        let edit = egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(INPUT_W)
            .text_color(Color32::from_gray(200))
            .font(egui::FontId::proportional(13.0));
        if ui.add(edit).changed() {
            changed = true;
        }
    });
    changed
}

fn about_row(ui: &mut egui::Ui, left_pad: f32, label: &str, value: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        ui.add_sized([LABEL_W, 20.0], egui::Label::new(
            egui::RichText::new(label).color(Color32::from_gray(130)).size(13.0)
        ));
        ui.label(egui::RichText::new(value).color(Color32::from_gray(170)).size(13.0));
    });
}

fn divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, Color32::from_white_alpha(8));
    ui.add_space(24.0);
}
