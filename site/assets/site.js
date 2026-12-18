/* Trace: shared page behaviour. Nav state, copy buttons, the hero graph, the token bars,
   the billing toggle. Everything here is an enhancement; pages read fine without it. */
(function () {
  "use strict";
  const $ = (s, el = document) => el.querySelector(s);
  const $$ = (s, el = document) => Array.from(el.querySelectorAll(s));

  // Nav: a translucent bar once the page scrolls.
  const nav = $(".nav");
  if (nav) {
    const onScroll = () => nav.classList.toggle("scrolled", window.scrollY > 8);
    onScroll(); window.addEventListener("scroll", onScroll, { passive: true });
  }

  // One toast for the whole page.
  let toastEl = null, toastT = 0;
  function toast(msg) {
    if (!toastEl) {
      toastEl = document.createElement("div");
      toastEl.className = "toast"; toastEl.setAttribute("role", "status"); toastEl.setAttribute("aria-live", "polite");
      document.body.appendChild(toastEl);
    }
    toastEl.textContent = msg;
    toastEl.classList.add("show");
    clearTimeout(toastT); toastT = setTimeout(() => toastEl.classList.remove("show"), 2400);
  }
  window.TraceToast = toast;

  // Copy: <button data-copy="text"> or data-copy-from="#id". Feedback on press, label back after 1.6s.
  $$("[data-copy], [data-copy-from]").forEach((btn) => {
    const label = $(".label", btn);
    btn.addEventListener("click", async () => {
      const from = btn.getAttribute("data-copy-from");
      const text = from ? $(from).textContent.trim() : btn.getAttribute("data-copy");
      let ok = true;
      try { await navigator.clipboard.writeText(text); } catch (_) {
        const ta = document.createElement("textarea"); ta.value = text; ta.setAttribute("readonly", "");
        ta.style.position = "fixed"; ta.style.opacity = "0"; document.body.appendChild(ta); ta.select();
        try { ok = document.execCommand("copy"); } catch (__) { ok = false; }
        ta.remove();
      }
      if (!ok) { toast("Couldn't copy. Select the text and copy it by hand."); return; }
      if (label && btn._orig === undefined) btn._orig = label.textContent;
      btn.classList.add("done");
      if (label) label.textContent = "Copied";
      if (btn.dataset.toast) toast(btn.dataset.toast);
      clearTimeout(btn._t);
      btn._t = setTimeout(() => { btn.classList.remove("done"); if (label) label.textContent = btn._orig; }, 1600);
    });
  });

  // Scroll reveals: each block rises 24px and fades in over 600ms; items in a group
  // follow each other 80ms apart. Motion-sensitive visitors get the page as is.
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (!reduced && "IntersectionObserver" in window) {
    const groups = ".steps, .plans, .types, .faq";
    const targets = [];
    $$(".section .section-head, .section .tokens, .billing-row, .section .plans-note, .closing-box, .page-head .wrap > *").forEach((el) => targets.push(el));
    $$(groups).forEach((g) => Array.from(g.children).forEach((c, i) => { c.style.setProperty("--d", Math.min(i, 8) * 80 + "ms"); targets.push(c); }));
    const io = new IntersectionObserver((es) => es.forEach((e) => {
      if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); }
    }), { threshold: 0.15 });
    targets.forEach((el) => { el.classList.add("reveal"); io.observe(el); });
  }

  // Custom cursor: a dot that trails the pointer and a ring that trails further.
  // Only for a mouse or trackpad, and never when motion is reduced.
  if (!reduced && matchMedia("(pointer: fine) and (hover: hover)").matches) {
    const root = document.documentElement;
    const dot = document.createElement("div"); dot.className = "cursor-dot"; dot.setAttribute("aria-hidden", "true");
    dot.appendChild(document.createElement("i"));
    const ring = document.createElement("div"); ring.className = "cursor-ring"; ring.setAttribute("aria-hidden", "true");
    ring.style.transform = dot.style.transform = "translate3d(-100px, -100px, 0)";
    document.body.append(ring, dot);
    root.classList.add("has-cursor");
    const target = { x: -100, y: -100 }, d = { x: -100, y: -100 }, r = { x: -100, y: -100 };
    let running = false;
    const place = (el, p) => { el.style.transform = `translate3d(${p.x}px, ${p.y}px, 0)`; };
    const step = () => {
      d.x += (target.x - d.x) * 0.15; d.y += (target.y - d.y) * 0.15;
      r.x += (target.x - r.x) * 0.08; r.y += (target.y - r.y) * 0.08;
      place(dot, d); place(ring, r);
      // Stop once both have caught up; the next move starts the loop again.
      if (Math.abs(target.x - r.x) + Math.abs(target.y - r.y) > 0.1) requestAnimationFrame(step);
      else running = false;
    };
    const interactive = "a, button, summary, label, select, [role=button], [data-copy], [data-copy-from]";
    document.addEventListener("pointermove", (e) => {
      if (e.pointerType !== "mouse") return;
      target.x = e.clientX; target.y = e.clientY;
      if (!root.classList.contains("cursor-in")) { d.x = r.x = target.x; d.y = r.y = target.y; root.classList.add("cursor-in"); }
      root.classList.toggle("cursor-hover", !!(e.target.closest && e.target.closest(interactive)));
      root.classList.toggle("cursor-text", !!(e.target.closest && e.target.closest("input, textarea")));
      if (!running) { running = true; requestAnimationFrame(step); }
    }, { passive: true });
    document.addEventListener("pointerdown", () => {
      dot.classList.add("flash"); setTimeout(() => dot.classList.remove("flash"), 100);
    });
    document.documentElement.addEventListener("pointerleave", () => root.classList.remove("cursor-in"));
    window.addEventListener("blur", () => root.classList.remove("cursor-in"));
  }

  // The graph behind the hero.
  const heroCanvas = $("#field");
  if (heroCanvas && window.TraceField) new TraceField(heroCanvas, { pointerHost: $(".hero") });

  // Token bars draw out to scale the first time they're seen.
  const tokens = $(".tokens");
  if (tokens) {
    if (!("IntersectionObserver" in window)) tokens.classList.add("seen");
    else {
      const io = new IntersectionObserver((es) => {
        if (es[0].isIntersecting) { tokens.classList.add("seen"); io.disconnect(); }
      }, { threshold: 0.45 });
      io.observe(tokens);
    }
  }

  // Billing: monthly or annual. Annual is shown at 20% off but can't be bought yet.
  const toggle = $(".billing");
  if (toggle) {
    let annual = false;
    const set = (on) => {
      annual = on;
      $$("button", toggle).forEach((b) => b.setAttribute("aria-pressed", String((b.dataset.billing === "annual") === on)));
      $$("[data-monthly]").forEach((el) => { el.textContent = on ? el.dataset.annual : el.dataset.monthly; });
      $$("[data-annual-note]").forEach((el) => (el.hidden = true));
    };
    $$("button", toggle).forEach((b) => b.addEventListener("click", () => set(b.dataset.billing === "annual")));
    $$("[data-paid]").forEach((a) => a.addEventListener("click", (e) => {
      if (!annual) return;
      e.preventDefault();
      const note = $("[data-annual-note]", a.closest(".plan"));
      if (note) note.hidden = false;
    }));
    set(false);
  }
})();
