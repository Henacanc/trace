/* Trace — sign-up and sign-in flows.
 *
 * Views are <section class="view" data-view="name">. The flow moves between them; Back
 * animates the other way. With no authEndpoint configured (assets/config.js) the flow runs
 * as a preview: same screens, no network, clearly labelled.
 */
(function () {
  "use strict";

  const CFG = Object.assign({ authEndpoint: null }, window.TRACE_AUTH || {});
  const PREVIEW = !CFG.authEndpoint;
  const root = document.querySelector("[data-flow]");
  if (!root) return;
  const FLOW = root.getAttribute("data-flow"); // "signup" | "signin"
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const $ = (sel, el = document) => el.querySelector(sel);
  const $$ = (sel, el = document) => Array.from(el.querySelectorAll(sel));

  const state = { email: "", plan: new URLSearchParams(location.search).get("plan") || "pro", seats: 3 };
  if (!["free", "pro", "team"].includes(state.plan)) state.plan = "pro";

  // ── Network ────────────────────────────────────────────────────────────
  async function api(path, body) {
    if (PREVIEW) { await new Promise((r) => setTimeout(r, 650)); return {}; }
    const res = await fetch(CFG.authEndpoint.replace(/\/$/, "") + path, {
      method: "POST", credentials: "include",
      headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
    });
    let data = {};
    try { data = await res.json(); } catch (_) {}
    if (!res.ok) throw new Error(data.error || "Something went wrong. Try again in a moment.");
    return data;
  }

  // ── Views ──────────────────────────────────────────────────────────────
  const order = $$(".view", root).map((v) => v.dataset.view);
  let current = null;
  function show(name, opts = {}) {
    const prev = current;
    current = name;
    $$(".view", root).forEach((v) => {
      const on = v.dataset.view === name;
      v.classList.toggle("active", on);
      v.classList.toggle("back", on && prev && order.indexOf(name) < order.indexOf(prev));
      v.hidden = !on;
    });
    // Progress: bars up to and including this step are filled.
    const step = Number($(`.view[data-view="${name}"]`, root).dataset.step || 0);
    $$(".progress i").forEach((bar, i) => bar.classList.toggle("done", i < step));
    const focus = $(`.view[data-view="${name}"] [autofocus], .view[data-view="${name}"] input:not([type=radio])`, root);
    if (focus && !opts.noFocus) setTimeout(() => focus.focus({ preventScroll: true }), reduced ? 0 : 60);
    window.scrollTo({ top: 0, behavior: reduced ? "auto" : "smooth" });
  }
  $$("[data-go]", root).forEach((b) => b.addEventListener("click", (e) => { e.preventDefault(); show(b.dataset.go); }));

  function busy(btn, on, label) {
    if (on) {
      btn.dataset.label = btn.innerHTML;
      btn.disabled = true;
      btn.innerHTML = `<span class="spinner" aria-hidden="true"></span><span>${label || "Working…"}</span>`;
    } else {
      btn.disabled = false;
      if (btn.dataset.label) btn.innerHTML = btn.dataset.label;
    }
  }
  function fieldError(field, msg) {
    field.classList.toggle("invalid", !!msg);
    const err = $(".err", field);
    if (err) err.textContent = msg || "";
    const input = $("input", field);
    if (input) input.setAttribute("aria-invalid", msg ? "true" : "false");
  }
  function notice(el, msg) {
    if (!el) return;
    el.hidden = !msg;
    const t = $("span", el);
    if (t) t.textContent = msg || "";
  }

  // ── Preview badge ──────────────────────────────────────────────────────
  if (PREVIEW) {
    const b = document.createElement("div");
    b.className = "preview-badge";
    b.innerHTML = "<i></i>Preview · accounts aren't connected yet";
    document.body.appendChild(b);
    $$("[data-preview-only]").forEach((el) => (el.hidden = false));
  }

  // ── OAuth ──────────────────────────────────────────────────────────────
  $$("[data-oauth]", root).forEach((btn) => btn.addEventListener("click", () => {
    const provider = btn.dataset.oauth;
    if (PREVIEW) {
      notice($("#start-notice"), `Signing in with ${provider === "github" ? "GitHub" : "Google"} needs the account server. Use email to try this preview.`);
      return;
    }
    const ret = location.origin + location.pathname + (FLOW === "signup" ? "?step=plan&plan=" + state.plan : "?step=done");
    location.href = CFG.authEndpoint.replace(/\/$/, "") + `/auth/oauth/${provider}?intent=${FLOW}&return_to=${encodeURIComponent(ret)}`;
  }));

  // ── Step: email ────────────────────────────────────────────────────────
  const emailForm = $("#email-form");
  emailForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const field = $(".field", emailForm);
    const email = $("input", emailForm).value.trim();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(email)) { fieldError(field, "Enter an email address like you@company.com."); return; }
    fieldError(field, "");
    notice($("#start-notice"), "");
    const btn = $("button[type=submit]", emailForm);
    busy(btn, true, "Sending code…");
    try {
      await api("/auth/email/start", { email, intent: FLOW });
      state.email = email;
      $$("[data-email]").forEach((el) => (el.textContent = email));
      show("code");
      startResendTimer();
    } catch (err) {
      fieldError(field, err.message);
    } finally { busy(btn, false); }
  });
  $("input", emailForm).addEventListener("input", () => fieldError($(".field", emailForm), ""));

  // ── Step: code ─────────────────────────────────────────────────────────
  const cells = $$(".code-inputs input", root);
  const codeField = $("#code-field");
  function code() { return cells.map((c) => c.value).join(""); }
  cells.forEach((cell, i) => {
    cell.addEventListener("input", () => {
      cell.value = cell.value.replace(/\D/g, "").slice(-1);
      fieldError(codeField, "");
      if (cell.value && cells[i + 1]) cells[i + 1].focus();
      if (code().length === cells.length) verify();
    });
    cell.addEventListener("keydown", (e) => {
      if (e.key === "Backspace" && !cell.value && cells[i - 1]) { cells[i - 1].focus(); cells[i - 1].value = ""; e.preventDefault(); }
      if (e.key === "ArrowLeft" && cells[i - 1]) cells[i - 1].focus();
      if (e.key === "ArrowRight" && cells[i + 1]) cells[i + 1].focus();
    });
    cell.addEventListener("paste", (e) => {
      const digits = (e.clipboardData.getData("text") || "").replace(/\D/g, "").slice(0, cells.length);
      if (!digits) return;
      e.preventDefault();
      digits.split("").forEach((d, j) => { if (cells[j]) cells[j].value = d; });
      (cells[digits.length] || cells[cells.length - 1]).focus();
      if (digits.length === cells.length) verify();
    });
  });
  let verifying = false;
  async function verify() {
    if (verifying) return;
    verifying = true;
    const status = $("#code-status");
    status.hidden = false;
    cells.forEach((c) => (c.disabled = true));
    try {
      await api("/auth/email/verify", { email: state.email, code: code() });
      show(FLOW === "signup" ? "plan" : "done");
    } catch (err) {
      fieldError(codeField, err.message);
      cells.forEach((c) => (c.value = ""));
    } finally {
      verifying = false;
      status.hidden = true;
      cells.forEach((c) => (c.disabled = false));
      if (current === "code") cells[0].focus();
    }
  }
  let timer = null;
  function startResendTimer() {
    const btn = $("#resend");
    let left = 30;
    clearInterval(timer);
    btn.disabled = true;
    const tick = () => {
      btn.textContent = left > 0 ? `Resend code in ${left}s` : "Resend code";
      btn.disabled = left > 0;
      if (left-- <= 0) clearInterval(timer);
    };
    tick(); timer = setInterval(tick, 1000);
  }
  $("#resend").addEventListener("click", async () => {
    try { await api("/auth/email/start", { email: state.email, intent: FLOW }); startResendTimer(); }
    catch (err) { fieldError(codeField, err.message); }
  });

  // ── Step: plan (sign-up only) ──────────────────────────────────────────
  const planForm = $("#plan-form");
  if (planForm) {
    const seatsRow = $("#seats-row");
    const seatsInput = $("#seats");
    const submit = $("button[type=submit]", planForm);
    const PRICE = { free: 0, pro: 9, team: 19 };
    function syncPlan() {
      const plan = $("input[name=plan]:checked", planForm).value;
      state.plan = plan;
      seatsRow.hidden = plan !== "team";
      const seats = Math.max(2, Math.min(500, parseInt(seatsInput.value, 10) || 2));
      state.seats = seats;
      const total = plan === "team" ? PRICE.team * seats : PRICE[plan];
      $("#team-total").textContent = `$${PRICE.team * seats} per month for ${seats} seats`;
      submit.innerHTML = plan === "free" ? "Continue" : `Continue to payment · $${total}/mo <span class="arrow">→</span>`;
    }
    const pre = $(`input[name=plan][value="${state.plan}"]`, planForm);
    if (pre) pre.checked = true;
    $$("input[name=plan]", planForm).forEach((r) => r.addEventListener("change", syncPlan));
    seatsInput.addEventListener("input", syncPlan);
    seatsInput.addEventListener("blur", () => { seatsInput.value = state.seats; });
    syncPlan();

    planForm.addEventListener("submit", async (e) => {
      e.preventDefault();
      notice($("#plan-notice"), "");
      busy(submit, true, state.plan === "free" ? "Saving…" : "Opening checkout…");
      try {
        const res = await api("/billing/checkout", { plan: state.plan, seats: state.plan === "team" ? state.seats : 1 });
        if (res.url) { location.href = res.url; return; }  // the payment provider brings them back to ?step=done
        $("#done-plan").textContent = state.plan === "free" ? "Free" : state.plan === "pro" ? "Pro" : `Team · ${state.seats} seats`;
        if (PREVIEW && state.plan !== "free") $("#done-preview-pay").hidden = false;
        show("done");
      } catch (err) {
        notice($("#plan-notice"), err.message);
      } finally { busy(submit, false); syncPlan(); }
    });
  }

  // ── Start ──────────────────────────────────────────────────────────────
  const step = new URLSearchParams(location.search).get("step");
  show(order.includes(step) ? step : order[0], { noFocus: !!step });

  // ── Side panel: a quiet graph that keeps growing ───────────────────────
  const canvas = document.getElementById("auth-graph");
  if (canvas && window.TraceGraph) {
    const g = new TraceGraph(canvas, { mode: "ambient" });
    const script = window.TRACE_SCRIPT || [];
    if (reduced) {
      script.forEach((it) => g.push(it));
      for (let i = 0; i < 20; i++) g.push(g.nextFill());
      g.settle();
    } else {
      script.slice(0, 6).forEach((it) => g.push(it));
      g.settle(120);
      let i = 6;
      setInterval(() => {
        if (document.hidden) return;
        if (g.nodes.length > 60) { g.reset(); i = 0; }
        g.push(i < script.length ? script[i] : g.nextFill());
        i++;
      }, 1400);
    }
  }
})();
