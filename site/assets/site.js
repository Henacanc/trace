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
