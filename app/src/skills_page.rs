//! Settings → Skills: the registry's skills for the open project, with Install and Remove.
//!
//! The work is the `trace` CLI's (`trace skill list | install | remove --json`, run with
//! TRACE_GRAPH set to the project), so the checks on what gets written live in one place.
//! Calls run on a thread; their reply lands in a slot the page reads on the next frame.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::{FontId, Layout, Align, RichText, Ui};
use serde::Deserialize;

use crate::design::{RED, TX1, TX3, TX4};
use crate::settings::{help, section_label, small_button, AppConfig, ProjectRef};

#[derive(Clone, Debug, Deserialize)]
struct Item {
    name: String,
    version: String,
    #[serde(default)]
    description: String,
}

#[derive(Clone, Debug, Deserialize)]
struct Listing {
    can_install: bool,
    installed: Vec<Item>,
    available: Option<Vec<Item>>,
    error: Option<String>,
}

enum Reply {
    Listed(Result<Listing, String>),
    Changed { name: String, installed: bool, result: Result<(), String> },
}

type Slot = Arc<Mutex<Option<Reply>>>;

#[derive(Clone, Default)]
struct State {
    /// The graph the listing is for; another project means a fresh listing.
    graph: PathBuf,
    listing: Option<Result<Listing, String>>,
    pending: Option<Slot>,
    /// What the call in flight is: ("", listing) or (skill name, installing?).
    busy: Option<(String, bool)>,
    /// The last install or remove: (text, failed).
    message: Option<(String, bool)>,
}

const STATE_ID: &str = "settings_skills";

pub fn page(ui: &mut Ui, config: &AppConfig, project: Option<&ProjectRef>) {
    section_label(ui, "Skills");
    ui.add_space(12.0);
    let Some(project) = project else {
        help(ui, "Skills are instructions for your agents, like Postgres or Docker habits, installed per project. Open a project to see and install its skills.");
        return;
    };
    help(ui, &format!("Instructions for your agents from the Trace registry. Installing one adds it to {}'s CLAUDE.md, so new Claude Code sessions there follow it.", project.name));
    ui.add_space(20.0);

    let id = egui::Id::new(STATE_ID);
    let mut st: State = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    let bin = crate::add_project::find_trace_bin(&config.trace_bin);

    if st.graph != project.graph {
        st = State { graph: project.graph.to_path_buf(), ..Default::default() };
    }
    if let Some(reply) = st.pending.as_ref().and_then(|s| s.lock().ok().and_then(|mut g| g.take())) {
        st.pending = None;
        st.busy = None;
        match reply {
            Reply::Listed(l) => st.listing = Some(l),
            Reply::Changed { name, installed, result } => {
                st.message = Some(match result {
                    Ok(()) if installed => (format!("Installed {name}. New Claude Code sessions in {} follow it.", project.name), false),
                    Ok(()) => (format!("Removed {name}."), false),
                    Err(e) => (e, true),
                });
                st.listing = None; // refresh what is installed
            }
        }
    }
    if st.listing.is_none() && st.pending.is_none() {
        let (b, g) = (bin.clone(), project.graph.to_path_buf());
        st.pending = Some(spawn(ui.ctx(), move || Reply::Listed(
            run(&b, &g, &["skill", "list", "--json"]).and_then(|out|
                serde_json::from_str(&out).map_err(|e| format!("trace skill list gave an answer this app can't read ({e}).")))
        )));
        st.busy = Some((String::new(), false));
    }
    if st.pending.is_some() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); }

    let mut action: Option<(String, bool)> = None;
    let mut retry = false;
    match &st.listing {
        None => help(ui, "Loading the registry…"),
        Some(Err(e)) => {
            ui.add(egui::Label::new(RichText::new(e).font(FontId::proportional(13.0)).color(RED)).wrap_mode(egui::TextWrapMode::Wrap));
            ui.add_space(10.0);
            if small_button(ui, "Try again", true).clicked() { retry = true; }
        }
        Some(Ok(l)) => {
            if !l.can_install {
                if crate::settings::action_row(ui, "Skills are part of Pro",
                    "Browse them on any plan. Installing needs Pro: sign in on the About page with the email you paid with.",
                    "See plans", None) {
                    ui.ctx().open_url(egui::OpenUrl::new_tab("https://usetrace.dev/pricing"));
                }
                ui.add_space(20.0);
            }
            if let Some(err) = &l.error {
                help(ui, &format!("{err} Installed skills are below."));
                ui.add_space(12.0);
                if small_button(ui, "Try again", true).clicked() { retry = true; }
                ui.add_space(16.0);
            }
            // The registry's skills, plus installed ones it no longer lists (or can't reach).
            let mut rows: Vec<Item> = l.available.clone().unwrap_or_default();
            for i in &l.installed {
                if !rows.iter().any(|r| r.name == i.name) { rows.push(i.clone()); }
            }
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            if rows.is_empty() { help(ui, "The registry has no skills yet."); }
            for (n, item) in rows.iter().enumerate() {
                if n > 0 { ui.add_space(18.0); }
                let have = l.installed.iter().find(|i| i.name == item.name);
                let busy_here = st.busy.as_ref().filter(|(b, _)| b == &item.name);
                let (label, install, enabled) = match (have, busy_here) {
                    (_, Some((_, true))) => ("Installing…", true, false),
                    (_, Some((_, false))) => ("Removing…", false, false),
                    (Some(h), None) if l.available.as_ref().is_some_and(|a| a.iter().any(|x| x.name == h.name && x.version != h.version)) =>
                        ("Update", true, l.can_install && st.pending.is_none()),
                    (Some(_), None) => ("Remove", false, st.pending.is_none()),
                    (None, None) => ("Install", true, l.can_install && st.pending.is_none()),
                };
                let version = match have {
                    Some(h) if h.version != item.version => format!("{} installed · {} available", h.version, item.version),
                    Some(h) => format!("{} · installed", h.version),
                    None => item.version.clone(),
                };
                if skill_row(ui, &item.name, &version, &item.description, label, enabled) {
                    action = Some((item.name.clone(), install));
                }
            }
        }
    }
    if retry { st.listing = None; }
    if let Some((text, failed)) = &st.message {
        ui.add_space(20.0);
        ui.add(egui::Label::new(RichText::new(text).font(FontId::proportional(13.0)).color(if *failed { RED } else { TX3 }))
            .wrap_mode(egui::TextWrapMode::Wrap));
    }

    if let Some((name, install)) = action {
        let (b, g, n) = (bin, project.graph.to_path_buf(), name.clone());
        st.message = None;
        st.busy = Some((name, install));
        st.pending = Some(spawn(ui.ctx(), move || {
            let verb = if install { "install" } else { "remove" };
            let result = run(&b, &g, &["skill", verb, &n, "--json"]).map(|_| ());
            Reply::Changed { name: n, installed: install, result }
        }));
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}

/// Name and version over the description, one button on the right. True when clicked.
fn skill_row(ui: &mut Ui, name: &str, version: &str, description: &str, button: &str, enabled: bool) -> bool {
    let w = ui.available_width();
    let mut clicked = false;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w - 140.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new(name).font(FontId::proportional(15.0)).color(TX1));
                ui.label(RichText::new(version).font(FontId::monospace(12.0)).color(TX4));
            });
            ui.add_space(4.0);
            if !description.is_empty() { help(ui, description); }
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            clicked = small_button(ui, button, enabled).clicked();
        });
    });
    clicked
}

fn spawn(ctx: &egui::Context, call: impl FnOnce() -> Reply + Send + 'static) -> Slot {
    let slot: Slot = Default::default();
    let (out, ctx) = (slot.clone(), ctx.clone());
    std::thread::spawn(move || {
        let reply = call();
        if let Ok(mut s) = out.lock() { *s = Some(reply); }
        ctx.request_repaint();
    });
    slot
}

/// Runs `trace <args>` for the project of `graph`; stdout, or the CLI's message.
fn run(bin: &Path, graph: &Path, args: &[&str]) -> Result<String, String> {
    let root = graph.parent().and_then(|d| if d.ends_with(".trace") { d.parent() } else { Some(d) }).unwrap_or(Path::new("."));
    let out = std::process::Command::new(bin).args(args)
        .env("TRACE_GRAPH", graph).current_dir(root)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Couldn't run {}: {e}. Is the trace CLI installed?", bin.display()))?;
    if out.status.success() { return Ok(String::from_utf8_lossy(&out.stdout).into_owned()); }
    let err = String::from_utf8_lossy(&out.stderr);
    if err.contains("unrecognized subcommand") {
        return Err("Update the trace CLI to use skills: this one has no trace skill command yet.".into());
    }
    let msg = err.trim().trim_start_matches("Error: ").trim();
    Err(if msg.is_empty() { format!("trace {} failed.", args.join(" ")) } else { msg.to_string() })
}
