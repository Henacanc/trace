//! Drives the real Settings panel frame by frame, the way a person would: it clicks the
//! text the panel draws and types into the focused field. A fake account server answers
//! like the Go server does. Frames can be rendered to PNG on the CPU (no window, no GPU),
//! so the sign-in screens can be looked at: set TRACE_UI_SHOTS=<dir> to write them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use egui::{epaint, Color32, Event, Pos2, Rect};

use crate::settings::{self, AppConfig};

// ── Harness ──────────────────────────────────────────────────────────────────

pub struct Harness {
    pub ctx: egui::Context,
    pub config: AppConfig,
    size: egui::Vec2,
    ppp: f32,
    time: f64,
    events: Vec<Event>,
    pointer: Pos2,
    last: Option<egui::FullOutput>,
    textures: HashMap<egui::TextureId, Image>,
    shots: Option<std::path::PathBuf>,
    /// Settings is drawn while open; closed frames do only what the app's main loop does.
    pub open: bool,
    /// The open project (name, graph path), as the app passes it; None on Home.
    pub project: Option<(String, std::path::PathBuf)>,
}

impl Harness {
    pub fn new(config: AppConfig, w: f32, h: f32) -> Self {
        let ctx = egui::Context::default();
        crate::design::install_fonts(&ctx);
        let shots = std::env::var_os("TRACE_UI_SHOTS").map(std::path::PathBuf::from);
        Harness {
            ctx, config, size: egui::vec2(w, h), ppp: 2.0, time: 0.0, events: vec![],
            pointer: Pos2::new(-10.0, -10.0), last: None, textures: HashMap::new(), shots,
            open: true, project: None,
        }
    }

    /// One frame of Settings over the app's black background.
    pub fn frame(&mut self) {
        self.time += 1.0 / 60.0;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            predicted_dt: 1.0 / 60.0,
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.ppp);
        let config = &mut self.config;
        let open = &mut self.open;
        let project = self.project.clone();
        let out = self.ctx.run(input, |ctx| {
            let project = project.as_ref().map(|(name, graph)| settings::ProjectRef { name, graph });
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(crate::design::BG))
                .show(ctx, |_| {});
            settings::frame(ctx, config, open, 1, project); // the same call App::update makes
        });
        for (id, delta) in &out.textures_delta.set { apply_texture(&mut self.textures, *id, delta); }
        for id in &out.textures_delta.free { self.textures.remove(id); }
        self.last = Some(out);
    }

    /// Frames until the panel's open animation and any easing have settled.
    pub fn settle(&mut self) { for _ in 0..40 { self.frame(); } }

    /// Frames until `cond` holds (replies arrive on another thread), or panics after 5s.
    pub fn wait_for(&mut self, what: &str, cond: impl Fn(&Harness) -> bool) {
        let start = std::time::Instant::now();
        loop {
            self.frame();
            if cond(self) { self.settle(); return; }
            assert!(start.elapsed().as_secs() < 5, "timed out waiting for: {what}\nscreen: {:?}", self.texts());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Every piece of text on screen, in paint order.
    pub fn texts(&self) -> Vec<String> {
        let mut out = vec![];
        if let Some(o) = &self.last { for s in &o.shapes { collect_text(&s.shape, &mut |t, _| out.push(t.to_string())); } }
        out
    }

    pub fn shows(&self, needle: &str) -> bool { self.texts().iter().any(|t| t.contains(needle)) }

    /// The screen rect of the last text containing `needle` (painted last = on top) whose
    /// middle is inside its clip rect, so a person could see it and click it.
    pub fn find(&self, needle: &str) -> Option<Rect> {
        let mut hit = None;
        if let Some(o) = &self.last {
            for s in &o.shapes {
                let clip = s.clip_rect;
                collect_text(&s.shape, &mut |t, r| if t.contains(needle) && clip.contains(r.center()) { hit = Some(r) });
            }
        }
        hit
    }

    /// Clicks the `label` (a button) on the same row as the text exactly `anchor`.
    pub fn click_in_row(&mut self, anchor: &str, label: &str) {
        self.scroll_to(anchor);
        let at = self.find_in_row(anchor, label).unwrap_or_else(|| panic!("no {label:?} by {anchor:?}: {:?}", self.texts()));
        self.click_at(at.center());
    }

    /// The `label` text nearest the row of the visible text exactly `anchor`.
    pub fn find_in_row(&self, anchor: &str, label: &str) -> Option<Rect> {
        let (mut row, mut labels) = (None, vec![]);
        if let Some(o) = &self.last {
            for s in &o.shapes {
                let clip = s.clip_rect;
                collect_text(&s.shape, &mut |t, r| if clip.contains(r.center()) {
                    if t == anchor { row = Some(r) }
                    if t == label { labels.push(r) }
                });
            }
        }
        let row = row?;
        labels.into_iter().filter(|r| (r.center().y - row.center().y).abs() < 24.0)
            .min_by(|a, b| (a.center().y - row.center().y).abs().total_cmp(&(b.center().y - row.center().y).abs()))
    }

    /// Scrolls down over the middle of the window until `needle` is in view.
    pub fn scroll_to(&mut self, needle: &str) {
        let mid = Pos2::new(self.size.x / 2.0, self.size.y * 0.6);
        for _ in 0..30 {
            if let Some(r) = self.find(needle) {
                if r.max.y < self.size.y - 60.0 { return; }
            }
            self.pointer = mid;
            self.events.push(Event::PointerMoved(mid));
            self.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -60.0), modifiers: Default::default() });
            self.settle();
        }
    }

    /// Moves the pointer onto the text, presses and releases, like a mouse click.
    pub fn click(&mut self, needle: &str) {
        self.scroll_to(needle);
        let r = self.find(needle).unwrap_or_else(|| panic!("no {needle:?} on screen: {:?}", self.texts()));
        self.click_at(r.center());
    }

    pub fn click_at(&mut self, at: Pos2) {
        self.pointer = at;
        self.events.push(Event::PointerMoved(at));
        self.frame();
        self.frame();
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default(),
            });
            self.frame();
        }
        self.settle();
    }

    pub fn type_text(&mut self, text: &str) {
        self.events.push(Event::Text(text.into()));
        self.frame();
    }

    /// Presses and releases a key over two frames, without waiting for anything after.
    pub fn tap(&mut self, key: egui::Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
            self.frame();
        }
    }

    pub fn press(&mut self, key: egui::Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
            self.frame();
        }
        self.settle();
    }

    /// Writes the last frame to `<TRACE_UI_SHOTS>/<name>.png`, when that is set.
    pub fn shot(&mut self, name: &str) {
        let Some(dir) = self.shots.clone() else { return };
        self.settle(); // eased colours (hover, enabled) reach their end state first
        let out = self.last.as_ref().unwrap();
        let prims = self.ctx.tessellate(out.shapes.clone(), out.pixels_per_point);
        let (w, h) = ((self.size.x * self.ppp) as usize, (self.size.y * self.ppp) as usize);
        let img = rasterize(&prims, &self.textures, w, h, self.ppp);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.png")), encode_png(&img)).unwrap();
    }
}

fn collect_text(shape: &epaint::Shape, f: &mut impl FnMut(&str, Rect)) {
    match shape {
        epaint::Shape::Text(t) => f(t.galley.text(), Rect::from_min_size(t.pos, t.galley.size())),
        epaint::Shape::Vec(v) => for s in v { collect_text(s, f) },
        _ => {}
    }
}

// ── CPU rendering of egui's meshes ───────────────────────────────────────────

#[derive(Clone)]
pub struct Image { w: usize, h: usize, px: Vec<[f32; 4]> } // premultiplied, 0..1, sRGB space

fn apply_texture(store: &mut HashMap<egui::TextureId, Image>, id: egui::TextureId, delta: &epaint::ImageDelta) {
    let (size, pixels): ([usize; 2], Vec<Color32>) = match &delta.image {
        epaint::ImageData::Color(c) => (c.size, c.pixels.clone()),
        epaint::ImageData::Font(f) => (f.size, f.srgba_pixels(None).collect()),
    };
    let conv = |c: &Color32| { let [r, g, b, a] = c.to_array(); [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0] };
    match delta.pos {
        None => { store.insert(id, Image { w: size[0], h: size[1], px: pixels.iter().map(conv).collect() }); }
        Some([x0, y0]) => if let Some(img) = store.get_mut(&id) {
            for y in 0..size[1] { for x in 0..size[0] {
                img.px[(y0 + y) * img.w + x0 + x] = conv(&pixels[y * size[0] + x]);
            } }
        },
    }
}

fn sample(img: &Image, u: f32, v: f32) -> [f32; 4] {
    let x = (u * img.w as f32 - 0.5).clamp(0.0, img.w as f32 - 1.0);
    let y = (v * img.h as f32 - 0.5).clamp(0.0, img.h as f32 - 1.0);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(img.w - 1), (y0 + 1).min(img.h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |x: usize, y: usize| img.px[y * img.w + x];
    let mut out = [0.0; 4];
    for (i, o) in out.iter_mut().enumerate() {
        let top = p(x0, y0)[i] * (1.0 - fx) + p(x1, y0)[i] * fx;
        let bot = p(x0, y1)[i] * (1.0 - fx) + p(x1, y1)[i] * fx;
        *o = top * (1.0 - fy) + bot * fy;
    }
    out
}

pub fn rasterize(prims: &[epaint::ClippedPrimitive], tex: &HashMap<egui::TextureId, Image>, w: usize, h: usize, ppp: f32) -> Image {
    let mut img = Image { w, h, px: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    for prim in prims {
        let epaint::Primitive::Mesh(mesh) = &prim.primitive else { continue };
        let Some(t) = tex.get(&mesh.texture_id) else { continue };
        let clip = prim.clip_rect;
        let (cx0, cy0) = (((clip.min.x * ppp).max(0.0)) as usize, ((clip.min.y * ppp).max(0.0)) as usize);
        let (cx1, cy1) = (((clip.max.x * ppp).min(w as f32)).max(0.0) as usize, ((clip.max.y * ppp).min(h as f32)).max(0.0) as usize);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let v = [&mesh.vertices[tri[0] as usize], &mesh.vertices[tri[1] as usize], &mesh.vertices[tri[2] as usize]];
            let p: Vec<(f32, f32)> = v.iter().map(|v| (v.pos.x * ppp, v.pos.y * ppp)).collect();
            let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
            if area.abs() < 1e-6 { continue; }
            let minx = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor().max(cx0 as f32) as usize;
            let maxx = p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil().min(cx1 as f32) as usize;
            let miny = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor().max(cy0 as f32) as usize;
            let maxy = p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil().min(cy1 as f32) as usize;
            for y in miny..maxy {
                for x in minx..maxx {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[2].0 - px) * (p[1].1 - py)) / area;
                    let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[0].0 - px) * (p[2].1 - py)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 { continue; }
                    let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                    let vv = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                    let s = sample(t, u, vv);
                    let mut src = [0.0f32; 4];
                    for (i, c) in src.iter_mut().enumerate() {
                        let vc = w0 * v[0].color[i] as f32 + w1 * v[1].color[i] as f32 + w2 * v[2].color[i] as f32;
                        *c = s[i] * vc / 255.0;
                    }
                    let d = &mut img.px[y * w + x];
                    for i in 0..4 { d[i] = src[i] + d[i] * (1.0 - src[3]); }
                }
            }
        }
    }
    img
}

/// A minimal PNG: RGB, deflate "stored" blocks (no compression), so no image crate.
pub fn encode_png(img: &Image) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; } }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend(&body);
        out.extend(crc32(&body).to_be_bytes());
    }
    let mut raw = Vec::with_capacity(img.h * (img.w * 3 + 1));
    for y in 0..img.h {
        raw.push(0);
        for x in 0..img.w {
            let p = img.px[y * img.w + x];
            for c in &p[..3] { raw.push((c.clamp(0.0, 1.0) * 255.0).round() as u8); }
        }
    }
    let mut z = vec![0x78, 0x01];
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw { a = (a + byte as u32) % 65521; b = (b + a) % 65521; }
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, blk) in blocks.iter().enumerate() {
        z.push(if i + 1 == blocks.len() { 1 } else { 0 });
        z.extend((blk.len() as u16).to_le_bytes());
        z.extend((!(blk.len() as u16)).to_le_bytes());
        z.extend_from_slice(blk);
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = vec![];
    ihdr.extend((img.w as u32).to_be_bytes());
    ihdr.extend((img.h as u32).to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

// ── Fake account server ──────────────────────────────────────────────────────

pub const GOOD_CODE: &str = "424242";

/// What the fake server was asked: (path, JSON body, Authorization header).
pub type Calls = Arc<Mutex<Vec<(String, serde_json::Value, Option<String>)>>>;

/// A session token shaped like the Go server's (HS256 JWT; the app never checks the signature).
pub fn jwt(email: &str, plan: &str) -> String {
    use base64::Engine as _;
    let b64 = |v: serde_json::Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string());
    let now = chrono::Utc::now().timestamp();
    format!("{}.{}.c2ln",
        b64(serde_json::json!({ "alg": "HS256", "typ": "JWT" })),
        b64(serde_json::json!({ "email": email, "plan": plan, "user_id": "6f1c2d3e-0000-4000-8000-000000000001",
            "iss": "trace", "iat": now, "exp": now + 30 * 86400, "jti": "e2e" })))
}

/// Answers /auth/signup, /auth/verify and /auth/logout with the Go server's replies.
/// `plan` is what the account is on.
pub fn fake_server(plan: &'static str) -> (String, Calls) { fake_server_slow(plan, 0) }

/// Like `fake_server`, with /auth/verify answering after `delay_ms`.
pub fn fake_server_slow(plan: &'static str, delay_ms: u64) -> (String, Calls) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr().to_ip().unwrap());
    let calls: Calls = Default::default();
    let log = calls.clone();
    std::thread::spawn(move || {
        for mut req in server.incoming_requests() {
            let mut body = String::new();
            let _ = req.as_reader().read_to_string(&mut body);
            let json: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            let auth = req.headers().iter().find(|h| h.field.equiv("Authorization")).map(|h| h.value.to_string());
            let path = req.url().to_string();
            log.lock().unwrap().push((path.clone(), json.clone(), auth));
            let email = json["email"].as_str().unwrap_or("").to_string();
            if path == "/auth/verify" { std::thread::sleep(std::time::Duration::from_millis(delay_ms)); }
            let (status, out) = match path.as_str() {
                "/auth/signup" if email.contains('@') => (200, serde_json::json!({ "ok": true })),
                "/auth/signup" => (400, serde_json::json!({ "error": "Enter an email address like you@company.com." })),
                "/auth/verify" if json["code"] == GOOD_CODE =>
                    (200, serde_json::json!({ "token": jwt(&email, plan), "user": { "email": email, "plan": plan } })),
                "/auth/verify" => (400, serde_json::json!({ "error": "That code isn't right. Check the email and try again." })),
                "/auth/logout" => (200, serde_json::json!({ "ok": true })),
                _ => (404, serde_json::json!({ "error": "Not found." })),
            };
            let _ = req.respond(tiny_http::Response::from_string(out.to_string()).with_status_code(status));
        }
    });
    (base, calls)
}

// ── The sign-in flow, end to end ─────────────────────────────────────────────

/// Settings → About → email → code → signed in on Pro → sign out → Free, through the UI.
#[test]
fn sign_in_flow_end_to_end() {
    let dir = std::env::temp_dir().join(format!("trace-ui-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("config.json");
    settings::TEST_CONFIG_PATH.with(|c| *c.borrow_mut() = Some(saved.clone()));

    let (api, calls) = fake_server("pro");
    let config = AppConfig { account_api: api, ..Default::default() };
    let mut ui = Harness::new(config, 960.0, 640.0);
    ui.settle();

    // Open About: the plan reads Free and the sign-in form asks for an email.
    ui.click("About");
    assert!(ui.shows("Free —"), "{:?}", ui.texts());
    assert!(ui.shows("Send code"));
    ui.shot("01-about-free");

    // Email step.
    ui.click("you@company.com");
    ui.type_text("ada@example.com");
    ui.shot("02-email-typed");
    ui.click("Send code");
    ui.wait_for("the code screen", |h| h.shows("Enter the 6-digit code we sent to ada@example.com"));
    {
        let c = calls.lock().unwrap();
        let (path, body, _) = c.last().unwrap();
        assert_eq!(path, "/auth/signup");
        assert_eq!(body["email"], "ada@example.com");
        assert_eq!(body["intent"], "signin");
    }
    assert!(ui.shows("123456"), "the code field is shown, empty");
    ui.shot("03-code-screen");

    // A wrong code: the server's message shows, the field clears, still on the code step.
    ui.click("123456");
    ui.type_text("000000");
    ui.click("Sign in");
    ui.wait_for("the wrong-code message", |h| h.shows("That code isn't right"));
    assert!(ui.shows("123456"), "wrong code is cleared");
    assert_eq!(ui.config.extra.get("plan").and_then(|p| p.as_str()), None, "nothing signed in yet");
    ui.shot("04-wrong-code");

    // Asking for a fresh code: the server is asked again and the copy says to use the newest.
    let before = calls.lock().unwrap().len();
    ui.click("Send a new code");
    ui.wait_for("the resend notice", |h| h.shows("We sent a new code to ada@example.com"));
    assert!(!ui.shows("That code isn't right"), "the old error is cleared");
    {
        let c = calls.lock().unwrap();
        assert_eq!(c.len(), before + 1);
        assert_eq!(c.last().unwrap().0, "/auth/signup");
    }

    // The right code, sent with Enter: signed in, and the plan comes from the token.
    ui.click("123456");
    ui.type_text("424 242");
    ui.press(egui::Key::Enter);
    ui.wait_for("signed in", |h| h.shows("Signed in as ada@example.com"));
    assert!(ui.shows("Pro —"), "plan headline reads Pro: {:?}", ui.texts());
    assert!(ui.shows("On the Pro plan."));
    assert_eq!(ui.config.extra["plan"], "pro");
    let on_disk = settings::load_config_from(&saved);
    assert_eq!(on_disk.extra["plan"], "pro", "the plan is saved for the CLI and trace-mcp");
    assert!(!std::fs::read_to_string(&saved).unwrap().contains(&jwt("x", "y")[..20]), "token is not in config.json");
    {
        let c = calls.lock().unwrap();
        let (path, body, _) = c.last().unwrap();
        assert_eq!(path, "/auth/verify");
        assert_eq!(body["code"], GOOD_CODE, "spaces in a pasted code are dropped");
        assert_eq!(body["want_token"], true);
    }
    ui.shot("05-signed-in-pro");

    // Sign out: back to Free at once, the form returns, and the session is ended on the server.
    let token = crate::account::token(&ui.config).unwrap().to_string();
    ui.click("Sign out");
    assert!(ui.shows("Free —"), "{:?}", ui.texts());
    assert!(ui.shows("Send code"));
    assert_eq!(ui.config.extra["plan"], "free");
    assert_eq!(crate::account::token(&ui.config), None);
    assert_eq!(settings::load_config_from(&saved).extra["plan"], "free");
    ui.shot("06-signed-out");

    let now = chrono::Utc::now().timestamp();
    let queued = crate::account::pending_logouts(&ui.config, now);
    assert_eq!(queued.len(), 1, "the logout is queued for the app to send");
    let ended = crate::account::end_logouts(ui.config.session.pending.as_ref(), &queued, now);
    assert_eq!(ended.len(), 1);
    let c = calls.lock().unwrap();
    let (path, _, auth) = c.last().unwrap();
    assert_eq!(path, "/auth/logout");
    assert_eq!(auth.as_deref(), Some(format!("Bearer {token}").as_str()));

    settings::TEST_CONFIG_PATH.with(|c| *c.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Closing Settings while the code is being checked must not lose the sign-in: the
/// server has made a session by then, and the app should be on the plan it says.
#[test]
fn sign_in_finishes_after_settings_is_closed() {
    let dir = std::env::temp_dir().join(format!("trace-ui-e2e-closed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("config.json");
    settings::TEST_CONFIG_PATH.with(|c| *c.borrow_mut() = Some(saved.clone()));

    let (api, _calls) = fake_server_slow("pro", 400);
    let config = AppConfig { account_api: api, ..Default::default() };
    let mut ui = Harness::new(config, 960.0, 640.0);
    ui.settle();
    ui.click("About");
    ui.click("you@company.com");
    ui.type_text("ada@example.com");
    ui.click("Send code");
    ui.wait_for("the code screen", |h| h.shows("Enter the 6-digit code we sent to"));
    ui.click("123456");
    ui.type_text(GOOD_CODE);
    ui.tap(egui::Key::Enter); // sent; the answer takes 400 ms
    ui.open = false;          // and Settings is closed straight away
    ui.wait_for("the plan to change with Settings closed", |h| h.config.extra.get("plan").and_then(|p| p.as_str()) == Some("pro"));
    assert!(crate::account::signed_in(&ui.config).is_some());
    assert_eq!(settings::load_config_from(&saved).extra["plan"], "pro", "and it is saved");

    settings::TEST_CONFIG_PATH.with(|c| *c.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&dir);
}

// ── Settings → Skills ────────────────────────────────────────────────────────

/// A stand-in for the `trace` CLI's `skill` commands. It answers like `trace skill list
/// --json` (the contract the CLI's own tests pin), keeps installed skills as files next to
/// itself, logs every call with its TRACE_GRAPH, and fails installs of "broken".
fn fake_trace(dir: &std::path::Path, can_install: bool) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let script = dir.join("trace");
    let body = format!(r#"#!/bin/sh
D="{d}"
echo "$* GRAPH=$TRACE_GRAPH" >> "$D/calls.log"
item() {{ printf '{{"name":"%s","version":"%s","description":"%s"}}' "$1" "$2" "$3"; }}
case "$1 $2" in
"skill list")
  inst=""; sep=""
  for n in docker git-workflow postgres; do
    if [ -f "$D/inst-$n" ]; then inst="$inst$sep$(item $n $(cat "$D/inst-$n") "x")"; sep=","; fi
  done
  printf '{{"project":"/p","has_project":true,"plan":"x","can_install":{can},"installed":[%s],"available":[%s,%s,%s],"error":null}}\n' \
    "$inst" "$(item docker 1.0.0 'Pinned, non-root images.')" "$(item git-workflow 1.0.0 'Small reviewed commits.')" "$(item postgres 1.1.0 'Safe migrations and queries.')"
  ;;
"skill install")
  if [ "$3" = broken ]; then echo "Error: broken/CLAUDE.md doesn't match the registry's index" >&2; exit 1; fi
  echo 1.1.0 > "$D/inst-$3"; echo '{{"ok":true}}' ;;
"skill remove") rm -f "$D/inst-$3"; echo '{{"ok":true}}' ;;
*) echo "error: unrecognized subcommand '$1'" >&2; exit 2 ;;
esac
"#, d = dir.display(), can = can_install);
    std::fs::write(&script, body).unwrap();
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap(); }
    script
}

fn skills_harness(tag: &str, can_install: bool) -> (Harness, std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("trace-ui-skills-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = fake_trace(&dir.join("bin"), can_install);
    let graph = dir.join("demo/.trace/graph.json");
    std::fs::create_dir_all(graph.parent().unwrap()).unwrap();
    std::fs::write(&graph, "{}").unwrap();
    let config = AppConfig { trace_bin: bin.display().to_string(), ..Default::default() };
    let mut ui = Harness::new(config, 960.0, 640.0);
    ui.project = Some(("demo".into(), graph.clone()));
    ui.settle();
    (ui, dir, graph)
}

fn calls(dir: &std::path::Path) -> String { std::fs::read_to_string(dir.join("bin/calls.log")).unwrap_or_default() }

#[cfg(unix)]
#[test]
fn skills_page_installs_and_removes_for_the_open_project() {
    let (mut ui, dir, graph) = skills_harness("pro", true);
    ui.click("Skills");
    ui.wait_for("the registry list", |h| h.shows("Safe migrations and queries."));
    assert!(ui.shows("demo"), "says which project: {:?}", ui.texts());
    assert!(calls(&dir).contains(&format!("skill list --json GRAPH={}", graph.display())));
    ui.shot("07-skills-pro");

    ui.click_in_row("postgres", "Install");
    ui.wait_for("postgres installed", |h| h.find_in_row("postgres", "Remove").is_some());
    assert!(calls(&dir).contains(&format!("skill install postgres --json GRAPH={}", graph.display())));
    assert!(ui.shows("Installed postgres"), "{:?}", ui.texts());
    assert!(ui.find_in_row("docker", "Install").is_some(), "the others still offer Install");
    ui.shot("08-skills-installed");

    ui.click_in_row("postgres", "Remove");
    ui.wait_for("postgres removed", |h| h.find_in_row("postgres", "Install").is_some());
    assert!(calls(&dir).contains("skill remove postgres --json"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn skills_page_on_free_browses_but_does_not_install() {
    let (mut ui, dir, _) = skills_harness("free", false);
    ui.click("Skills");
    ui.wait_for("the registry list", |h| h.shows("Safe migrations and queries."));
    assert!(ui.shows("Skills are part of Pro"), "{:?}", ui.texts());
    ui.click_in_row("postgres", "Install"); // disabled: nothing happens
    ui.settle();
    assert!(!calls(&dir).contains("skill install"), "{}", calls(&dir));
    ui.shot("09-skills-free");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn skills_page_shows_why_an_install_failed() {
    let (mut ui, dir, _) = skills_harness("broken", true);
    // Make the fake CLI fail postgres installs the way a bad download does.
    let script = dir.join("bin/trace");
    let body = std::fs::read_to_string(&script).unwrap().replace(r#"if [ "$3" = broken ]"#, r#"if [ "$3" = postgres ]"#);
    std::fs::write(&script, body).unwrap();
    ui.click("Skills");
    ui.wait_for("the registry list", |h| h.shows("Safe migrations and queries."));
    ui.click_in_row("postgres", "Install");
    ui.wait_for("the error", |h| h.shows("doesn't match the registry's index"));
    assert!(!ui.shows("Error: "), "the CLI's prefix is dropped: {:?}", ui.texts());
    assert!(ui.find_in_row("postgres", "Install").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn skills_page_without_a_project_says_to_open_one() {
    let (mut ui, dir, _) = skills_harness("home", true);
    ui.project = None;
    ui.click("Skills");
    assert!(ui.shows("Open a project"), "{:?}", ui.texts());
    assert!(!calls(&dir).contains("skill list"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn skills_page_with_an_old_cli_says_to_update() {
    let (mut ui, dir, _) = skills_harness("old", true);
    let script = dir.join("bin/trace");
    let body = std::fs::read_to_string(&script).unwrap().replace(r#"case "$1 $2" in"#, r#"case "old $1" in"#);
    std::fs::write(&script, body).unwrap();
    ui.click("Skills");
    ui.wait_for("the update note", |h| h.shows("Update the trace CLI"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Settings → Skills against a real `trace` CLI. TRACE_UI_REAL_TRACE names it (or a wrapper
/// that sets HOME and TRACE_SKILLS_REGISTRY). Run by hand:
/// `TRACE_UI_REAL_TRACE=… cargo test -- --ignored skills_page_against_a_real_cli`
#[test]
#[ignore]
fn skills_page_against_a_real_cli() {
    let bin = std::env::var("TRACE_UI_REAL_TRACE").expect("set TRACE_UI_REAL_TRACE");
    let dir = std::env::temp_dir().join(format!("trace-ui-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let project = dir.join("demo");
    std::fs::create_dir_all(&project).unwrap();
    assert!(std::process::Command::new(&bin).args(["init", "--project", "demo"]).current_dir(&project).status().unwrap().success());
    std::fs::write(project.join("CLAUDE.md"), "# Demo\n").unwrap();
    let graph = project.join(".trace/graph.json");
    let mut ui = Harness::new(AppConfig { trace_bin: bin, ..Default::default() }, 960.0, 640.0);
    ui.project = Some(("demo".into(), graph));
    ui.settle();
    ui.click("Skills");
    ui.wait_for("the registry", |h| h.shows("git-workflow"));
    if ui.shows("Skills are part of Pro") {
        ui.shot("12-real-free");
    } else {
        ui.shot("10-real-pro");
        ui.click_in_row("postgres", "Install");
        ui.wait_for("installed", |h| h.find_in_row("postgres", "Remove").is_some());
        ui.shot("11-real-installed");
        let md = std::fs::read_to_string(project.join("CLAUDE.md")).unwrap();
        assert!(md.contains("@.trace/skills/postgres/CLAUDE.md"), "{md}");
        assert!(project.join(".trace/skills/postgres/migration-checklist.md").exists());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
