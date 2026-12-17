/* Trace — shared page behaviour: nav state, reveals, copy buttons, the hero demo. */
(function () {
  "use strict";
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // Nav gets a hairline once the page scrolls.
  const nav = document.querySelector(".nav");
  if (nav) {
    const onScroll = () => nav.classList.toggle("scrolled", window.scrollY > 4);
    onScroll(); window.addEventListener("scroll", onScroll, { passive: true });
  }

  // Reveal on scroll.
  const revealables = document.querySelectorAll(".reveal");
  if (reduced || !("IntersectionObserver" in window)) revealables.forEach((el) => el.classList.add("in"));
  else {
    const io = new IntersectionObserver((entries) => {
      entries.forEach((e) => { if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); } });
    }, { rootMargin: "0px 0px -8% 0px", threshold: 0.08 });
    revealables.forEach((el) => io.observe(el));
  }

  // Copy buttons: <button class="copy" data-copy="text"> or data-copy-from="#id".
  document.querySelectorAll("[data-copy], [data-copy-from]").forEach((btn) => {
    const label = btn.querySelector("span");
    btn.addEventListener("click", async () => {
      const from = btn.getAttribute("data-copy-from");
      const text = from ? document.querySelector(from).textContent.trim() : btn.getAttribute("data-copy");
      try { await navigator.clipboard.writeText(text); } catch (_) {
        const ta = document.createElement("textarea"); ta.value = text; document.body.appendChild(ta); ta.select();
        try { document.execCommand("copy"); } catch (__) {} ta.remove();
      }
      if (label && btn._orig === undefined) btn._orig = label.textContent;
      btn.dataset.copied = "true"; if (label) label.textContent = "Copied";
      clearTimeout(btn._t); btn._t = setTimeout(() => { btn.dataset.copied = "false"; if (label) label.textContent = btn._orig; }, 1600);
    });
  });

  // ── Hero demo: a terminal types `trace push`, the graph grows ───────────────
  const canvas = document.getElementById("graph");
  const term = document.getElementById("term");
  if (!canvas || !term || !window.TraceGraph) return;

  const graph = new TraceGraph(canvas, { mode: "demo" });
  const SCRIPT = window.TRACE_SCRIPT;
  const countEl = document.getElementById("node-count");
  const MAX_LINES = 18;

  function span(cls, text) { const s = document.createElement("span"); if (cls) s.className = cls; s.textContent = text; return s; }
  function line(parts) {
    const div = document.createElement("div"); div.className = "term-line";
    parts.forEach((p) => div.appendChild(typeof p === "string" ? document.createTextNode(p) : p));
    term.appendChild(div);
    while (term.children.length > MAX_LINES) term.removeChild(term.firstChild);
    return div;
  }
  function trunc(s, n) { return s.length > n ? s.slice(0, n - 1) + "…" : s; }
  function pushParts(item) {
    return [span("p", "$ "), span("k", "trace push "), span("f", "--type "), span("s", item.type + " "), span("f", "--by "), span("s", item.by + " "),
      span("f", "--summary "), span("s", '"' + trunc(item.summary, 34) + '"')];
  }
  function updateCount() { if (countEl) countEl.textContent = graph.nodes.length + (graph.nodes.length === 1 ? " node" : " nodes"); }

  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  let paused = false;
  new IntersectionObserver((es) => { paused = !es[0].isIntersecting; }).observe(term);
  async function waitVisible() { while (paused || document.hidden) await sleep(300); }

  async function typeLine(parts) {
    const div = line([]);
    const caret = span("caret", "");
    for (const p of parts) {
      const el = span(p.className, ""); div.appendChild(el); div.appendChild(caret);
      const text = p.textContent;
      for (let i = 0; i < text.length; i++) {
        el.textContent += text[i];
        await sleep(text[i] === " " ? 10 : 14 + Math.random() * 18);
      }
    }
    await sleep(240); caret.remove();
  }

  function result(node) {
    const safe = node.type === "safeguard";
    line([span(safe ? "warn" : "ok", (safe ? "  ! " : "  ✓ ") + node.id + "  "), span(safe ? "warn" : "f", safe ? "safeguard · always visible" : node.type + " · " + node.by)]);
  }

  function contextCall(task) {
    const hot = graph.nodes.slice(-3).map((n) => n.id).reverse().join(" ");
    const warm = graph.nodes.slice(-6, -3).map((n) => n.id).reverse().join(" ");
    return { parts: [span("p", "$ "), span("k", "trace context "), span("f", "--task "), span("s", '"' + task + '"')],
             out: [span("f", "  → hot "), span("s", hot), span("f", "   warm "), span("s", warm || "—")] };
  }

  if (reduced) {
    SCRIPT.forEach((item) => graph.push(item));
    graph.settle();
    SCRIPT.slice(-5).forEach((item, i) => { line(pushParts(item)); result(graph.nodes[graph.nodes.length - 5 + i]); });
    updateCount();
    return;
  }

  const TASKS = ["fix the refresh race", "add the device list", "audit token storage"];
  (async function run() {
    await sleep(700);
    line([span("f", "# three agents, one graph  ·  .trace/graph.json")]);
    let i = 0, sinceContext = 0, round = 0;
    for (;;) {
      await waitVisible();
      const item = i < SCRIPT.length ? SCRIPT[i] : graph.nextFill();
      await typeLine(pushParts(item));
      const node = graph.push(item);
      result(node); updateCount();
      i++; sinceContext++;
      await sleep(item.type === "safeguard" ? 1500 : 700);
      if (sinceContext >= 4) {
        sinceContext = 0;
        const c = contextCall(TASKS[round++ % TASKS.length]);
        await waitVisible();
        await typeLine(c.parts); line(c.out);
        await sleep(1200);
      }
      if (graph.nodes.length >= 46) {
        await sleep(1500);
        await typeLine([span("p", "$ "), span("k", "clear")]);
        term.textContent = ""; graph.reset(); updateCount(); i = 0;
        line([span("f", "# new session, same protocol")]);
        await sleep(500);
      }
    }
  })();
})();
