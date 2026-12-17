//! Rebindable keyboard shortcuts.
//!
//! Config stores only the user's overrides (`action id -> "Ctrl+Shift+K"`, or `""` for
//! unbound), so defaults can change in later versions without touching saved files.

use std::collections::BTreeMap;

use egui::{Key, Modifiers};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Action {
    OpenSettings,
    FitGraph,
    ResetView,
    FilterCode,
    FilterDecision,
    FilterResearch,
    FilterError,
    FilterDiscovery,
    FilterPlan,
    FilterHandoff,
}

impl Action {
    pub const ALL: [Action; 10] = [
        Action::OpenSettings, Action::FitGraph, Action::ResetView,
        Action::FilterCode, Action::FilterDecision, Action::FilterResearch, Action::FilterError,
        Action::FilterDiscovery, Action::FilterPlan, Action::FilterHandoff,
    ];

    /// Stable id used as the config key. Never rename these.
    pub fn id(self) -> &'static str {
        match self {
            Action::OpenSettings    => "open_settings",
            Action::FitGraph        => "fit_graph",
            Action::ResetView       => "reset_view",
            Action::FilterCode      => "filter_code",
            Action::FilterDecision  => "filter_decision",
            Action::FilterResearch  => "filter_research",
            Action::FilterError     => "filter_error",
            Action::FilterDiscovery => "filter_discovery",
            Action::FilterPlan      => "filter_plan",
            Action::FilterHandoff   => "filter_handoff",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::OpenSettings    => "Open settings",
            Action::FitGraph        => "Fit the whole graph into view",
            Action::ResetView       => "Reset zoom and centre the graph",
            Action::FilterCode      => "Code",
            Action::FilterDecision  => "Decision",
            Action::FilterResearch  => "Research",
            Action::FilterError     => "Error",
            Action::FilterDiscovery => "Discovery",
            Action::FilterPlan      => "Plan",
            Action::FilterHandoff   => "Handoff",
        }
    }

    pub fn is_filter(self) -> bool {
        !matches!(self, Action::OpenSettings | Action::FitGraph | Action::ResetView)
    }

    pub fn default_binding(self) -> Binding {
        let key = match self {
            Action::OpenSettings    => Key::G,
            Action::FitGraph        => Key::F,
            Action::ResetView       => Key::Space,
            Action::FilterCode      => Key::Num1,
            Action::FilterDecision  => Key::Num2,
            Action::FilterResearch  => Key::Num3,
            Action::FilterError     => Key::Num4,
            Action::FilterDiscovery => Key::Num5,
            Action::FilterPlan      => Key::Num6,
            Action::FilterHandoff   => Key::Num7,
        };
        Binding { key, mods: Mods::NONE }
    }
}

/// The modifiers a binding can require. Compared exactly: `F` does not fire on `Ctrl+F`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Mods { pub ctrl: bool, pub alt: bool, pub shift: bool, pub cmd: bool }

impl Mods {
    pub const NONE: Mods = Mods { ctrl: false, alt: false, shift: false, cmd: false };
    pub fn from_egui(m: Modifiers) -> Mods {
        Mods { ctrl: m.ctrl, alt: m.alt, shift: m.shift, cmd: m.mac_cmd }
    }
    pub fn any(self) -> bool { self.ctrl || self.alt || self.shift || self.cmd }
    /// Labels in display order, e.g. `["Ctrl", "Shift"]`.
    pub fn labels(self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.ctrl  { v.push("Ctrl"); }
        if self.alt   { v.push("Alt"); }
        if self.shift { v.push("Shift"); }
        if self.cmd   { v.push("Cmd"); }
        v
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Binding { pub key: Key, pub mods: Mods }

impl Binding {
    /// Keycap labels, e.g. `["Ctrl", "Shift", "K"]`.
    pub fn parts(self) -> Vec<String> {
        let mut v: Vec<String> = self.mods.labels().into_iter().map(String::from).collect();
        v.push(key_label(self.key));
        v
    }

    /// Config form: `"Ctrl+Shift+K"`. Uses egui's key names so it round-trips through `parse`.
    pub fn to_config(self) -> String {
        let mut v: Vec<&str> = self.mods.labels();
        v.push(self.key.name());
        v.join("+")
    }

    pub fn parse(s: &str) -> Option<Binding> {
        let mut mods = Mods::NONE;
        let mut key = None;
        for part in s.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => mods.ctrl = true,
                "alt" | "option"   => mods.alt = true,
                "shift"            => mods.shift = true,
                "cmd" | "command"  => mods.cmd = true,
                "" => return None,
                _ => {
                    if key.is_some() { return None; }
                    key = Some(Key::from_name(part)?);
                }
            }
        }
        Some(Binding { key: key?, mods })
    }
}

fn key_label(key: Key) -> String {
    match key {
        Key::Space => "Space".into(),
        Key::Enter => "Enter".into(),
        Key::Tab => "Tab".into(),
        Key::Backspace => "Backspace".into(),
        Key::Delete => "Delete".into(),
        Key::ArrowUp => "↑".into(),
        Key::ArrowDown => "↓".into(),
        Key::ArrowLeft => "←".into(),
        Key::ArrowRight => "→".into(),
        k => k.symbol_or_name().to_string(),
    }
}

/// Keys that cannot be bound: Esc always cancels / closes.
pub fn is_reserved(key: Key) -> bool { key == Key::Escape }

/// The effective binding for an action, given the saved overrides. `None` means unbound.
pub fn binding(overrides: &BTreeMap<String, String>, action: Action) -> Option<Binding> {
    match overrides.get(action.id()) {
        None => Some(action.default_binding()),
        Some(s) if s.is_empty() => None,
        // A value we can't read falls back to the default rather than silently dropping the shortcut.
        Some(s) => Binding::parse(s).or(Some(action.default_binding())),
    }
}

pub fn is_default(overrides: &BTreeMap<String, String>, action: Action) -> bool {
    binding(overrides, action) == Some(action.default_binding())
}

/// Bind `action` to `new`. Any other action using the same combination loses it (becomes
/// unbound); its label is returned so the UI can say where the shortcut moved from.
pub fn assign(overrides: &mut BTreeMap<String, String>, action: Action, new: Binding) -> Option<Action> {
    let mut taken_from = None;
    for other in Action::ALL {
        if other != action && binding(overrides, other) == Some(new) {
            set(overrides, other, None);
            taken_from = Some(other);
        }
    }
    set(overrides, action, Some(new));
    taken_from
}

/// Store a binding, dropping the override entirely when it equals the default.
pub fn set(overrides: &mut BTreeMap<String, String>, action: Action, b: Option<Binding>) {
    match b {
        Some(b) if b == action.default_binding() => { overrides.remove(action.id()); }
        Some(b) => { overrides.insert(action.id().into(), b.to_config()); }
        None    => { overrides.insert(action.id().into(), String::new()); }
    }
}

pub fn reset(overrides: &mut BTreeMap<String, String>, action: Action) {
    overrides.remove(action.id());
    // Restoring the default may collide with a shortcut the user moved onto it; that one yields.
    let def = action.default_binding();
    for other in Action::ALL {
        if other != action && binding(overrides, other) == Some(def) { set(overrides, other, None); }
    }
}

/// Did this binding fire this frame? Modifiers must match exactly.
pub fn pressed(input: &egui::InputState, b: Binding) -> bool {
    input.events.iter().any(|e| matches!(e,
        egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. }
            if *key == b.key && Mods::from_egui(*modifiers) == b.mods))
}

// ── Capture state shared between the settings page and the app's shortcut handler ──

fn capture_id() -> egui::Id { egui::Id::new("keymap_capturing") }

/// True while the settings page is waiting for a new key; app shortcuts stay quiet meanwhile.
/// The page re-marks this every frame it records, so closing Settings mid-recording can't
/// leave the shortcuts switched off.
pub fn is_capturing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(capture_id()))
        .is_some_and(|f| f + 1 >= ctx.frame_nr())
}

pub fn set_capturing(ctx: &egui::Context, on: bool) {
    let frame = ctx.frame_nr();
    ctx.data_mut(|d| if on { d.insert_temp(capture_id(), frame) } else { d.remove::<u64>(capture_id()) });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: &str) -> Binding { Binding::parse(s).unwrap() }

    #[test]
    fn defaults_apply_when_nothing_saved() {
        let o = BTreeMap::new();
        assert_eq!(binding(&o, Action::FitGraph), Some(Binding { key: Key::F, mods: Mods::NONE }));
        assert_eq!(binding(&o, Action::FilterPlan).unwrap().parts(), vec!["6"]);
        assert!(Action::ALL.iter().all(|a| is_default(&o, *a)));
    }

    #[test]
    fn combos_round_trip_through_config() {
        for s in ["Ctrl+Shift+K", "Alt+F", "Space", "Cmd+1", "Shift+Up"] {
            assert_eq!(b(s).to_config(), s, "{s}");
        }
        assert_eq!(b("ctrl + shift + k"), b("Ctrl+Shift+K"));
        assert_eq!(b("Ctrl+Shift+K").parts(), vec!["Ctrl", "Shift", "K"]);
    }

    #[test]
    fn rejects_garbage() {
        for s in ["", "Ctrl+", "Ctrl", "K+J", "Hyper+K", "NotAKey"] {
            assert!(Binding::parse(s).is_none(), "{s} should not parse");
        }
    }

    #[test]
    fn saving_the_default_stores_nothing() {
        let mut o = BTreeMap::new();
        assign(&mut o, Action::FitGraph, b("Ctrl+F"));
        assert_eq!(o.get("fit_graph").map(String::as_str), Some("Ctrl+F"));
        assign(&mut o, Action::FitGraph, b("F"));
        assert!(o.is_empty());
    }

    #[test]
    fn taking_a_used_shortcut_unbinds_the_old_owner() {
        let mut o = BTreeMap::new();
        let moved = assign(&mut o, Action::OpenSettings, b("F"));
        assert_eq!(moved, Some(Action::FitGraph));
        assert_eq!(binding(&o, Action::OpenSettings), Some(b("F")));
        assert_eq!(binding(&o, Action::FitGraph), None);
    }

    #[test]
    fn reset_restores_default_and_evicts_whoever_holds_it() {
        let mut o = BTreeMap::new();
        assign(&mut o, Action::OpenSettings, b("F")); // FitGraph now unbound
        reset(&mut o, Action::FitGraph);              // FitGraph wants F back
        assert_eq!(binding(&o, Action::FitGraph), Some(b("F")));
        assert_eq!(binding(&o, Action::OpenSettings), None);
    }

    #[test]
    fn unreadable_saved_value_falls_back_to_default() {
        let mut o = BTreeMap::new();
        o.insert("fit_graph".into(), "Banana+Q".into());
        assert_eq!(binding(&o, Action::FitGraph), Some(b("F")));
    }

    #[test]
    fn modifiers_must_match_exactly() {
        let mut input = egui::InputState::default();
        input.events.push(egui::Event::Key {
            key: Key::F, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::CTRL,
        });
        assert!(!pressed(&input, b("F")), "plain F must not fire on Ctrl+F");
        assert!(pressed(&input, b("Ctrl+F")));
    }

    #[test]
    fn action_ids_are_unique() {
        let mut ids: Vec<_> = Action::ALL.iter().map(|a| a.id()).collect();
        ids.sort(); ids.dedup();
        assert_eq!(ids.len(), Action::ALL.len());
    }
}
