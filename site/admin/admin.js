/* Trace admin panel. Plain JS, no dependencies. Talks to the server's /admin/* routes with
 * the X-Admin-Secret header. The secret lives in sessionStorage: this tab only, gone when
 * it closes. Every value from the API is written with textContent, never as HTML, because
 * emails are typed by strangers and this page holds the secret. */
(() => {
  "use strict";

  const cfg = window.TRACE_AUTH || {};
  const BASE = typeof cfg.authEndpoint === "string" ? cfg.authEndpoint.trim().replace(/\/+$/, "") : "";
  const STORE = "trace-admin-secret";
  const VIEWS = ["dashboard", "users", "licenses", "stats"];
  const PAGE = 50;
  const PLAN_NAMES = { free: "Free", pro: "Pro", enterprise: "Enterprise" };

  let secret = "";
  try { secret = sessionStorage.getItem(STORE) || ""; } catch { /* storage blocked: sign in each load */ }

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

  /* el("td", { class: "x", title: "y" }, child, "text") builds DOM without HTML parsing. */
  function el(tag, props, ...kids) {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(props || {})) {
      if (v === undefined || v === null || v === false) continue;
      if (k === "class") node.className = v;
      else if (k === "text") node.textContent = v;
      else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
      else node.setAttribute(k, v === true ? "" : String(v));
    }
    for (const kid of kids.flat()) {
      if (kid === null || kid === undefined || kid === false) continue;
      node.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
    }
    return node;
  }

  /* ---------- formatting (all UTC) ---------- */
  const MON = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  const pad2 = (n) => String(n).padStart(2, "0");
  function toDate(v) { const d = new Date(v); return Number.isNaN(d.getTime()) ? null : d; }
  function fmtDate(v) { const d = toDate(v); return d ? `${d.getUTCDate()} ${MON[d.getUTCMonth()]} ${d.getUTCFullYear()}` : "–"; }
  function fmtDateTime(v) { const d = toDate(v); return d ? `${fmtDate(d)}, ${pad2(d.getUTCHours())}:${pad2(d.getUTCMinutes())}` : "–"; }
  function fmtDay(day, withYear) { // "2026-12-16"
    const [y, m, dd] = day.split("-").map(Number);
    return withYear ? `${dd} ${MON[m - 1]} ${y}` : `${dd} ${MON[m - 1]}`;
  }
  const fmtN = (n) => Number(n || 0).toLocaleString("en-US");
  const plural = (n, one, many) => `${fmtN(n)} ${n === 1 ? one : many}`;

  /* ---------- API ---------- */
  class ApiError extends Error { constructor(status, message) { super(message); this.status = status; } }

  async function api(path, { method = "GET", body, key = secret } = {}) {
    const headers = { "X-Admin-Secret": key, Accept: "application/json" };
    if (body !== undefined) headers["Content-Type"] = "application/json";
    let res;
    try {
      res = await fetch(BASE + path, {
        method, headers, body: body === undefined ? undefined : JSON.stringify(body),
        credentials: "omit", cache: "no-store", referrerPolicy: "no-referrer",
      });
    } catch {
      throw new ApiError(0, "Couldn't reach the server. Check the connection and authEndpoint in /assets/config.js.");
    }
    let data = null;
    try { data = await res.json(); } catch { /* empty or not JSON */ }
    if (res.status === 401 && key === secret && secret) {
      signOut("The server no longer accepts this secret. Sign in again.");
      throw new ApiError(401, "Signed out.");
    }
    if (!res.ok) {
      const msg = res.status === 429 ? "Too many requests: the admin API allows 60 a minute. Wait a moment and try again."
        : (data && typeof data.error === "string" && data.error) || `The server answered ${res.status}.`;
      throw new ApiError(res.status, msg);
    }
    return data || {};
  }

  function showError(view, err) {
    const box = $("[data-error]", view);
    if (!box) return;
    if (!err || err.status === 401) { box.hidden = true; return; }
    box.textContent = err.message;
    box.hidden = false;
  }

  let toastTimer;
  function toast(msg) {
    const t = $("#toast");
    t.textContent = msg;
    t.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { t.hidden = true; }, 4200);
  }

  /* ---------- sign in / out ---------- */
  const login = $("#login");
  const loginForm = $("#login-form");
  const loginError = $("#login-error");

  function signOut(message) {
    secret = "";
    try { sessionStorage.removeItem(STORE); } catch { /* ignore */ }
    loaded.clear();
    if (message) { loginError.textContent = message; loginError.hidden = false; }
    route();
  }

  loginForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const input = $("#secret");
    const value = input.value.trim();
    loginError.hidden = true;
    if (!value) { loginError.textContent = "Enter the admin secret."; loginError.hidden = false; input.focus(); return; }
    const btn = $("#login-submit");
    btn.disabled = true;
    btn.textContent = "Checking…";
    try {
      await api("/admin/stats", { key: value });
      secret = value;
      try { sessionStorage.setItem(STORE, value); } catch { /* this load only */ }
      input.value = "";
      if (!VIEWS.includes(location.hash.slice(1))) history.replaceState(null, "", "#dashboard");
      route();
    } catch (err) {
      loginError.textContent = err.status === 401 ? "That secret isn't the one the server has. Check ADMIN_SECRET and try again." : err.message;
      loginError.hidden = false;
      input.select();
    } finally {
      btn.disabled = !BASE;
      btn.textContent = "Sign in";
    }
  });

  $("#signout").addEventListener("click", () => signOut());

  /* ---------- routing ---------- */
  const loaded = new Set();
  const loaders = {};

  function route() {
    const signedIn = Boolean(secret);
    $$("[data-signed-in]").forEach((n) => { n.hidden = !signedIn; });
    login.hidden = signedIn;
    let view = location.hash.slice(1);
    if (!VIEWS.includes(view)) view = "dashboard";
    $$(".view").forEach((v) => { v.hidden = !signedIn || v.dataset.view !== view; });
    $$(".tabs a").forEach((a) => {
      if (a.getAttribute("href") === `#${view}`) a.setAttribute("aria-current", "page");
      else a.removeAttribute("aria-current");
    });
    if (!signedIn) {
      document.title = "Admin sign in: Trace";
      const noApi = !BASE;
      $("#no-api").hidden = !noApi;
      $("#login-submit").disabled = noApi;
      $("#secret").disabled = noApi;
      if (!noApi) $("#secret").focus();
      return;
    }
    document.title = `${view[0].toUpperCase()}${view.slice(1)}: Trace admin`;
    if (!loaded.has(view)) { loaded.add(view); loaders[view](); }
  }
  window.addEventListener("hashchange", () => { route(); $("#main").focus({ preventScroll: true }); });

  /* ---------- shared table helpers ---------- */
  function pager(view, total, offset, onMove) {
    const box = $("[data-pager]", view);
    box.replaceChildren();
    if (total <= PAGE && offset === 0) return;
    const from = total ? offset + 1 : 0;
    const to = Math.min(offset + PAGE, total);
    box.append(
      el("span", { text: `${fmtN(from)}–${fmtN(to)} of ${fmtN(total)}` }),
      el("button", { class: "btn sm", type: "button", disabled: offset === 0, onclick: () => onMove(Math.max(0, offset - PAGE)) }, "Previous"),
      el("button", { class: "btn sm", type: "button", disabled: to >= total, onclick: () => onMove(offset + PAGE) }, "Next"),
    );
  }

  function emptyState(view, show, text) {
    const box = $("[data-empty]", view);
    box.hidden = !show;
    if (show) box.textContent = text;
  }

  /* Opens a panel in a full-width row under `row`. Only one is open per table. */
  function openDetail(row, trigger, build) {
    const tbody = row.parentElement;
    const open = $("tr.detail", tbody);
    const wasMine = open && open.previousElementSibling === row && open.dataset.by === trigger.dataset.act;
    closeDetail(tbody);
    if (wasMine) return null;
    const cols = row.children.length;
    const panel = el("div", { class: "panel" });
    const detail = el("tr", { class: "detail" }, el("td", { colspan: cols }, panel));
    detail.dataset.by = trigger.dataset.act;
    row.after(detail);
    trigger.setAttribute("aria-expanded", "true");
    build(panel, () => { closeDetail(tbody); trigger.focus(); });
    return panel;
  }
  function closeDetail(tbody) {
    $$("tr.detail", tbody).forEach((d) => d.remove());
    $$("[aria-expanded='true']", tbody).forEach((b) => b.setAttribute("aria-expanded", "false"));
  }

  function debounce(fn, ms) {
    let t;
    return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
  }

  /* A revoke control: one button, then an explicit confirm. Calls onDone after a revoke. */
  function revokeControl(lic, email, onDone) {
    const wrap = el("div", { class: "revoke" });
    const start = el("button", { class: "btn sm danger", type: "button" }, "Revoke");
    start.addEventListener("click", () => {
      const go = el("button", { class: "btn sm danger solid", type: "button" }, `Revoke …${lic.key_hint}`);
      const cancel = el("button", { class: "btn sm", type: "button" }, "Cancel");
      const msg = el("p", {}, `The key stops working for good and ${email} gets no replacement.`);
      cancel.addEventListener("click", () => { wrap.replaceChildren(start); start.focus(); });
      go.addEventListener("click", async () => {
        go.disabled = cancel.disabled = true;
        go.textContent = "Revoking…";
        try {
          await api("/admin/license/revoke", { method: "POST", body: { license_id: lic.id } });
          toast(`Key …${lic.key_hint} revoked.`);
          onDone();
        } catch (err) {
          if (err.status === 401) return;
          msg.textContent = err.message;
          msg.className = "error";
          go.disabled = cancel.disabled = false;
          go.textContent = `Revoke …${lic.key_hint}`;
        }
      });
      wrap.replaceChildren(msg, el("div", { class: "row" }, go, cancel));
      go.focus();
    });
    wrap.append(start);
    return wrap;
  }

  /* ---------- Dashboard ---------- */
  const dash = $('[data-view="dashboard"]');
  let lastStats = null;

  function fillDashboard(s) {
    const u = s.users || {};
    const set = (k, v) => { $(`[data-fig="${k}"]`, dash).textContent = v; };
    set("total", fmtN(u.total));
    set("mrr", `$${fmtN(s.mrr_estimate_usd)}`);
    set("today", fmtN(s.signups_today));
    set("free", fmtN(u.free));
    set("pro", fmtN(u.pro));
    set("enterprise", fmtN(u.enterprise));
    set("week", fmtN(s.signups_7d));
    set("live", fmtN((s.licenses || {}).live));
    set("revoked", fmtN((s.licenses || {}).revoked));
    const at = toDate(s.generated_at) || new Date();
    $("#dash-time").textContent = `Updated ${pad2(at.getUTCHours())}:${pad2(at.getUTCMinutes())} UTC`;
    $$(".figures", dash).forEach((f) => f.setAttribute("aria-busy", "false"));
  }

  loaders.dashboard = async () => {
    showError(dash);
    try {
      lastStats = await api("/admin/stats");
      fillDashboard(lastStats);
    } catch (err) { showError(dash, err); }
  };
  $("[data-refresh]", dash).addEventListener("click", () => loaders.dashboard());

  /* ---------- Users ---------- */
  const usersView = $('[data-view="users"]');
  const users = { q: "", offset: 0 };

  function planPanel(panel, u, close) {
    let pick = u.plan;
    panel.append(el("h3", { id: `pp-${u.id}` }, `Change plan for ${u.email}`));
    const seg = el("p", { class: "seg", role: "group", "aria-labelledby": `pp-${u.id}` });
    const note = el("p", {});
    const stripe = u.stripe_subscription_id
      ? el("p", { class: "warn" }, "They have a Stripe subscription. Its next event (a renewal, payment or cancellation) sets the plan again, so change it in Stripe too.")
      : null;
    const go = el("button", { class: "btn sm solid", type: "button" });
    const cancel = el("button", { class: "btn sm", type: "button", onclick: close }, "Cancel");
    const err = el("p", { class: "error", role: "alert", hidden: true });

    function paint() {
      $$("button", seg).forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.plan === pick)));
      go.textContent = `Set plan to ${PLAN_NAMES[pick]}`;
      go.disabled = pick === u.plan;
      if (pick === u.plan) note.textContent = `${PLAN_NAMES[pick]} is their plan now.`;
      else if (pick === "free") note.textContent = "Their license keys stop turning Pro on at the app's next online check. The keys themselves are not revoked.";
      else if (u.live_licenses > 0) note.textContent = `They already have a live key, so nothing is emailed. The key reports ${PLAN_NAMES[pick]} at its next check.`;
      else note.textContent = `They have no live key, so a new one is created now and emailed to ${u.email}.`;
    }
    for (const p of ["free", "pro", "enterprise"]) {
      seg.append(el("button", { type: "button", "data-plan": p, onclick: () => { pick = p; paint(); } }, PLAN_NAMES[p]));
    }
    go.addEventListener("click", async () => {
      go.disabled = cancel.disabled = true;
      err.hidden = true;
      try {
        const out = await api(`/admin/users/${encodeURIComponent(u.id)}/plan`, { method: "POST", body: { plan: pick } });
        toast(out.license_sent ? `${u.email} is on ${PLAN_NAMES[pick]}. A new key was emailed.` : `${u.email} is on ${PLAN_NAMES[pick]}.`);
        loaded.delete("dashboard"); loaded.delete("stats"); loaded.delete("licenses");
        loadUsers();
      } catch (e) {
        if (e.status === 401) return;
        err.textContent = e.message;
        err.hidden = false;
        go.disabled = cancel.disabled = false;
      }
    });
    paint();
    panel.append(seg, note, stripe, el("div", { class: "row" }, go, cancel), err);
    $(`[data-plan="${pick}"]`, seg).focus();
  }

  async function revokePanel(panel, u, close) {
    panel.append(el("h3", {}, `Live license keys for ${u.email}`));
    const body = el("div", {}, el("p", { class: "muted" }, "Loading keys…"));
    panel.append(body, el("div", { class: "row" }, el("button", { class: "btn sm", type: "button", onclick: close }, "Close")));
    try {
      const out = await api(`/admin/licenses?user_id=${encodeURIComponent(u.id)}&status=live&limit=50`);
      const list = out.licenses || [];
      if (!list.length) { body.replaceChildren(el("p", { class: "muted" }, "No live keys. They may have been revoked a moment ago.")); return; }
      const ul = el("ul", { class: "keys" });
      for (const lic of list) {
        ul.append(el("li", {},
          el("code", {}, `…${lic.key_hint}`),
          el("span", {}, `${PLAN_NAMES[lic.plan] || lic.plan}, issued ${fmtDate(lic.created_at)}`),
          revokeControl(lic, u.email, () => { loaded.delete("dashboard"); loaded.delete("licenses"); loadUsers(); })));
      }
      body.replaceChildren(ul);
      const first = $("button", ul);
      if (first) first.focus();
    } catch (e) {
      if (e.status === 401) return;
      body.replaceChildren(el("p", { class: "error", role: "alert" }, e.message));
    }
  }

  async function loadUsers() {
    const tbody = $("#users-table tbody");
    showError(usersView);
    usersView.setAttribute("aria-busy", "true");
    try {
      const out = await api(`/admin/users?q=${encodeURIComponent(users.q)}&limit=${PAGE}&offset=${users.offset}`);
      const rows = (out.users || []).map((u) => {
        const planBtn = el("button", { class: "btn sm", type: "button", "data-act": "plan", "aria-expanded": "false" }, "Change plan");
        const revBtn = el("button", {
          class: "btn sm danger", type: "button", "data-act": "revoke", "aria-expanded": "false",
          disabled: !u.live_licenses, title: u.live_licenses ? null : "No live license key",
        }, u.live_licenses > 1 ? `Revoke license (${u.live_licenses})` : "Revoke license");
        const tr = el("tr", {},
          el("td", { class: "email", title: u.email }, u.email),
          el("td", {}, el("span", { class: `plan-tag ${u.plan}` }, PLAN_NAMES[u.plan] || u.plan)),
          el("td", {}, fmtDate(u.created_at)),
          u.last_sign_in_at ? el("td", {}, fmtDateTime(u.last_sign_in_at)) : el("td", { class: "never" }, "Never"),
          el("td", { class: "acts" }, planBtn, revBtn));
        planBtn.addEventListener("click", () => openDetail(tr, planBtn, (p, close) => planPanel(p, u, close)));
        revBtn.addEventListener("click", () => openDetail(tr, revBtn, (p, close) => revokePanel(p, u, close)));
        return tr;
      });
      tbody.replaceChildren(...rows);
      emptyState(usersView, rows.length === 0, users.q ? `No user's email contains "${users.q}".` : "No users yet.");
      pager(usersView, out.total || 0, users.offset, (o) => { users.offset = o; loadUsers(); });
    } catch (err) {
      showError(usersView, err);
    } finally {
      usersView.setAttribute("aria-busy", "false");
    }
  }
  loaders.users = loadUsers;
  $("#user-q").addEventListener("input", debounce((e) => { users.q = e.target.value.trim(); users.offset = 0; loadUsers(); }, 300));

  /* ---------- Licenses ---------- */
  const licView = $('[data-view="licenses"]');
  const lics = { q: "", status: "", offset: 0 };

  async function loadLicenses() {
    const tbody = $("#lic-table tbody");
    showError(licView);
    try {
      const out = await api(`/admin/licenses?q=${encodeURIComponent(lics.q)}&status=${lics.status}&limit=${PAGE}&offset=${lics.offset}`);
      const rows = (out.licenses || []).map((l) => {
        const live = l.status === "live";
        const tr = el("tr", {},
          el("td", { class: "key" }, `…${l.key_hint}`),
          el("td", {}, el("span", { class: `status ${l.status}` }, live ? "Live" : `Revoked ${fmtDate(l.revoked_at)}`)),
          el("td", { class: "email", title: l.email }, l.email),
          el("td", {}, el("span", { class: "plan-tag" }, PLAN_NAMES[l.plan] || l.plan)),
          el("td", {}, fmtDate(l.created_at)),
          l.activated_at ? el("td", {}, fmtDate(l.activated_at)) : el("td", { class: "never" }, "Never"),
          el("td", { class: "acts" }));
        if (live) {
          $("td.acts", tr).append(revokeControl(l, l.email, () => { loaded.delete("dashboard"); loaded.delete("users"); loadLicenses(); }));
        }
        return tr;
      });
      tbody.replaceChildren(...rows);
      const what = lics.status ? `${lics.status} ` : "";
      emptyState(licView, rows.length === 0, lics.q ? `No ${what}keys belong to an email containing "${lics.q}".` : `No ${what}license keys yet.`);
      pager(licView, out.total || 0, lics.offset, (o) => { lics.offset = o; loadLicenses(); });
    } catch (err) {
      showError(licView, err);
    }
  }
  loaders.licenses = loadLicenses;
  $("#lic-q").addEventListener("input", debounce((e) => { lics.q = e.target.value.trim(); lics.offset = 0; loadLicenses(); }, 300));
  $$("[data-status]", licView).forEach((b) => b.addEventListener("click", () => {
    lics.status = b.dataset.status;
    lics.offset = 0;
    $$("[data-status]", licView).forEach((x) => x.setAttribute("aria-pressed", String(x === b)));
    loadLicenses();
  }));

  /* ---------- Stats ---------- */
  const statsView = $('[data-view="stats"]');
  const chartBox = $("#signups-chart");
  const canvas = $("canvas", chartBox);
  const tip = $(".tip", chartBox);
  let series = [];
  let hover = -1;
  let geo = null;

  function niceStep(max) {
    if (max <= 4) return 1;
    const raw = max / 4;
    const mag = 10 ** Math.floor(Math.log10(raw));
    const f = raw / mag;
    return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * mag;
  }

  function drawChart() {
    const w = chartBox.clientWidth;
    const h = chartBox.clientHeight;
    if (!w || !h) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 3);
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    const c = canvas.getContext("2d");
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.clearRect(0, 0, w, h);
    const left = 40, right = 0, top = 10, bottom = 28;
    const pw = w - left - right, ph = h - top - bottom;
    const max = Math.max(0, ...series.map((d) => d.count));
    const step = niceStep(max);
    const topVal = Math.max(step, Math.ceil(max / step) * step);
    const y = (v) => top + ph - (v / topVal) * ph;
    c.font = '12px Inter, ui-sans-serif, system-ui, sans-serif';
    c.textBaseline = "middle";
    c.textAlign = "right";
    for (let v = 0; v <= topVal + 1e-9; v += step) {
      const yy = Math.round(y(v)) + 0.5;
      c.strokeStyle = v === 0 ? "#3a3a3a" : "#1a1a1a";
      c.lineWidth = 1;
      c.beginPath(); c.moveTo(left, yy); c.lineTo(w - right, yy); c.stroke();
      c.fillStyle = "#808080";
      c.fillText(fmtN(v), left - 10, yy);
    }
    const n = series.length || 1;
    const slot = pw / n;
    const bw = Math.max(1, slot - 2);
    series.forEach((d, i) => {
      if (!d.count) return;
      const x = left + i * slot + (slot - bw) / 2;
      const yTop = y(d.count);
      const bh = top + ph - yTop;
      const r = Math.min(4, bw / 2, bh);
      c.fillStyle = hover === -1 ? "rgba(255,255,255,.78)" : i === hover ? "#fff" : "rgba(255,255,255,.4)";
      c.beginPath();
      c.moveTo(x, top + ph);
      c.lineTo(x, yTop + r);
      c.arcTo(x, yTop, x + r, yTop, r);
      c.lineTo(x + bw - r, yTop);
      c.arcTo(x + bw, yTop, x + bw, yTop + r, r);
      c.lineTo(x + bw, top + ph);
      c.closePath();
      c.fill();
    });
    if (hover >= 0) { // a faint column so an empty day can be pointed at too
      c.fillStyle = "rgba(255,255,255,.05)";
      c.fillRect(left + hover * slot, top, slot, ph);
    }
    c.fillStyle = "#808080";
    c.textBaseline = "alphabetic";
    const ticks = series.length > 1 ? [0, Math.floor((series.length - 1) / 2), series.length - 1] : [0];
    ticks.forEach((i, k) => {
      if (!series[i]) return;
      c.textAlign = k === 0 ? "left" : k === ticks.length - 1 ? "right" : "center";
      const x = k === 0 ? left : k === ticks.length - 1 ? w - right : left + (i + 0.5) * slot;
      c.fillText(fmtDay(series[i].day), x, h - 6);
    });
    geo = { left, slot, y, top, ph };
  }

  function showTip(i) {
    hover = i;
    drawChart();
    if (i < 0 || !geo || !series[i]) { tip.hidden = true; return; }
    const d = series[i];
    tip.textContent = `${fmtDay(d.day, true)}: ${plural(d.count, "sign-up", "sign-ups")}`;
    tip.hidden = false;
    const x = geo.left + (i + 0.5) * geo.slot;
    const half = tip.offsetWidth / 2;
    const clamped = Math.min(Math.max(x, half), chartBox.clientWidth - half);
    tip.style.left = `${clamped}px`;
    tip.style.top = `${Math.max(geo.y(d.count), geo.top + 28)}px`;
  }

  chartBox.addEventListener("pointermove", (e) => {
    if (!geo || !series.length) return;
    const x = e.clientX - chartBox.getBoundingClientRect().left;
    const i = Math.floor((x - geo.left) / geo.slot);
    showTip(i >= 0 && i < series.length ? i : -1);
  });
  chartBox.addEventListener("pointerleave", () => showTip(-1));
  canvas.tabIndex = 0;
  canvas.addEventListener("keydown", (e) => {
    if (!series.length) return;
    if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
      e.preventDefault();
      const i = hover < 0 ? series.length - 1 : hover + (e.key === "ArrowRight" ? 1 : -1);
      showTip(Math.min(Math.max(i, 0), series.length - 1));
    } else if (e.key === "Escape") showTip(-1);
  });
  canvas.addEventListener("blur", () => showTip(-1));
  if ("ResizeObserver" in window) new ResizeObserver(() => { if (!statsView.hidden) drawChart(); }).observe(chartBox);

  let days = 30;
  async function loadSignups() {
    showError(statsView);
    try {
      const out = await api(`/admin/signups?days=${days}`);
      series = (out.days || []).map((d) => ({ day: String(d.day), count: Number(d.count) || 0 }));
      const total = series.reduce((a, d) => a + d.count, 0);
      const peak = series.reduce((a, d) => (d.count > a.count ? d : a), { count: 0 });
      $("#signups-total").textContent = `${fmtN(total)} in ${days} days`;
      canvas.setAttribute("aria-label", total
        ? `Bar chart of sign-ups per day over the last ${days} days: ${fmtN(total)} in total, the most on ${fmtDay(peak.day, true)} with ${fmtN(peak.count)}. The table below has every day.`
        : `Bar chart of sign-ups per day over the last ${days} days: none yet.`);
      $("#signups-table tbody").replaceChildren(...series.slice().reverse().map((d) =>
        el("tr", {}, el("td", {}, fmtDay(d.day, true)), el("td", { class: "num" }, fmtN(d.count)))));
      hover = -1;
      tip.hidden = true;
      drawChart();
    } catch (err) { showError(statsView, err); }
  }
  $$("[data-days]", statsView).forEach((b) => b.addEventListener("click", () => {
    days = Number(b.dataset.days);
    $$("[data-days]", statsView).forEach((x) => x.setAttribute("aria-pressed", String(x === b)));
    loadSignups();
  }));

  async function loadDistribution() {
    try {
      const s = await api("/admin/stats");
      lastStats = s;
      const u = s.users || {};
      const total = u.total || 0;
      $("#dist-total").textContent = `${plural(total, "user", "users")}`;
      const items = ["free", "pro", "enterprise"].map((p) => {
        const n = u[p] || 0;
        const pct = total ? Math.round((n / total) * 100) : 0;
        const fill = el("div", { class: "fill" });
        const li = el("li", {},
          el("span", { class: "name" }, PLAN_NAMES[p]),
          el("div", { class: "track", "aria-hidden": "true" }, fill),
          el("span", { class: "val" }, fmtN(n), el("span", {}, `${pct}%`)));
        requestAnimationFrame(() => { fill.style.width = total ? `${(n / total) * 100}%` : "0"; });
        return li;
      });
      $("#dist").replaceChildren(...items);
    } catch (err) { showError(statsView, err); }
  }

  loaders.stats = () => { loadSignups(); loadDistribution(); };

  route();
})();
