/* Trace: the graph field behind the hero and the sign-up page. Plain canvas, no dependencies.
   Decorative: nodes are random. Palette is the app's: white nodes, red safeguards,
   white edges at 20%, on black. No other colours. */
(function () {
  "use strict";

  // Node types and how often agents push them; the type only shows in the hover label.
  const TYPES = [
    ["code", 9], ["decision", 4], ["research", 4], ["error", 2], ["discovery", 2], ["plan", 2],
    ["handoff", 1], ["safeguard", 1], ["plan_change", 1], ["context_limit", 1], ["model_switch", 1],
    ["human", 1], ["benchmark", 1],
  ];
  const AGENTS = ["backend", "frontend", "reviewer", "devops"];
  const BAG = TYPES.flatMap(([t, w]) => Array(w).fill({ type: t }));
  const NODE = 0.7;   // white node alpha
  const EDGE = 0.2;   // white edge alpha
  const RED = "239,68,68"; // #ef4444, safeguards only
  const pick = (a) => a[Math.floor(Math.random() * a.length)];

  class TraceField {
    constructor(canvas, opts = {}) {
      this.canvas = canvas;
      this.ctx = canvas.getContext("2d");
      this.quiet = !!opts.quiet;        // sign-up side panel: fewer, dimmer
      this.reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      this.nodes = [];
      this.edges = [];                  // [a, b]: "connects" links, kept while both live
      this.pointer = null;
      this.visible = true;
      this.last = 0;
      this.nextPush = 0;
      this.resize = this.resize.bind(this);
      this.frame = this.frame.bind(this);
      new ResizeObserver(this.resize).observe(canvas);
      this.resize();
      if ("IntersectionObserver" in window) {
        new IntersectionObserver(([e]) => { this.visible = e.isIntersecting; if (this.visible) this.start(); }).observe(canvas);
      }
      document.addEventListener("visibilitychange", () => { if (!document.hidden) this.start(); });
      if (!this.quiet && !this.reduced && matchMedia("(pointer: fine)").matches) {
        const host = opts.pointerHost || canvas.parentElement;
        host.addEventListener("pointermove", (e) => {
          // No highlight or label under the text column: it would draw behind the copy.
          if (e.target.closest && e.target.closest(".hero-inner")) { this.pointer = null; return; }
          const r = canvas.getBoundingClientRect();
          this.pointer = { x: e.clientX - r.left, y: e.clientY - r.top };
        });
        host.addEventListener("pointerleave", () => { this.pointer = null; });
      }
      this.start();
    }

    resize() {
      const r = this.canvas.getBoundingClientRect();
      if (!r.width || !r.height) return;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      this.w = r.width; this.h = r.height;
      this.canvas.width = Math.round(r.width * dpr);
      this.canvas.height = Math.round(r.height * dpr);
      this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const target = Math.round(Math.min(this.quiet ? 46 : 96, Math.max(26, (r.width * r.height) / (this.quiet ? 15000 : 13000))));
      while (this.nodes.length < target) this.add(true);
      if (this.nodes.length > target) this.nodes.length = target;
      this.edges = this.edges.filter(([a, b]) => this.nodes.includes(a) && this.nodes.includes(b));
      this.link = Math.max(110, Math.min(170, r.width / 9));
      if (this.reduced) this.draw(performance.now());
    }

    add(initial) {
      const t = pick(BAG);
      const speed = 5 + Math.random() * 9;           // px per second: a drift, never a rush
      const dir = Math.random() * Math.PI * 2;
      const n = {
        x: Math.random() * (this.w || 1), y: Math.random() * (this.h || 1),
        vx: Math.cos(dir) * speed, vy: Math.sin(dir) * speed,
        dir, speed, turn: (Math.random() - 0.5) * 0.25, // heading wanders slowly; velocity eases toward it
        h: 0,                                            // pointer highlight, eased
        r: t.type === "plan" ? 4.2 : t.type === "safeguard" ? 3.8 : 2.2 + Math.random() * 1.6,
        type: t.type,
        by: pick(AGENTS),
        born: initial ? -1e9 : performance.now(), dying: 0,
      };
      // A new node links to one or two near neighbours, like a push with --connects.
      const near = this.nodes.filter((m) => !m.dying)
        .map((m) => [m, (m.x - n.x) ** 2 + (m.y - n.y) ** 2]).sort((a, b) => a[1] - b[1]).slice(0, 1 + (Math.random() < 0.4));
      near.forEach(([m, d]) => { if (d < 260 * 260) this.edges.push([n, m]); });
      this.nodes.push(n);
      return n;
    }

    start() {
      if (this.running || this.reduced) return;
      this.running = true;
      this.last = performance.now();
      requestAnimationFrame(this.frame);
    }

    frame(now) {
      if (!this.visible || document.hidden) { this.running = false; return; }
      // A tight clamp keeps a dropped frame from turning into a visible jump.
      const dt = Math.min(1 / 30, (now - this.last) / 1000);
      this.last = now;
      const pad = 40;
      const ease = 1 - Math.pow(1 - 0.04, dt * 60); // per-frame lerp of 0.04, frame-rate independent
      for (const n of this.nodes) {
        n.turn += (Math.random() - 0.5) * 0.3 * dt;
        n.turn = Math.max(-0.3, Math.min(0.3, n.turn));
        n.dir += n.turn * dt;
        n.vx += (Math.cos(n.dir) * n.speed - n.vx) * ease;
        n.vy += (Math.sin(n.dir) * n.speed - n.vy) * ease;
        n.x += n.vx * dt; n.y += n.vy * dt;
        if (n.x < -pad) n.x = this.w + pad; else if (n.x > this.w + pad) n.x = -pad;
        if (n.y < -pad) n.y = this.h + pad; else if (n.y > this.h + pad) n.y = -pad;
      }
      // The graph keeps being written: every few seconds the oldest node leaves and a new one is pushed.
      if (now > this.nextPush) {
        this.nextPush = now + (this.quiet ? 2600 : 1700) + Math.random() * 1200;
        const old = this.nodes.find((m) => !m.dying && m.born < now - 8000);
        if (old) old.dying = now;
        this.add(false);
      }
      this.nodes = this.nodes.filter((m) => !m.dying || now - m.dying < 900);
      this.edges = this.edges.filter(([a, b]) => this.nodes.includes(a) && this.nodes.includes(b));
      this.draw(now);
      requestAnimationFrame(this.frame);
    }

    life(n, now) {
      const inT = Math.min(1, (now - n.born) / 700);
      const outT = n.dying ? 1 - Math.min(1, (now - n.dying) / 900) : 1;
      return (1 - Math.pow(1 - inT, 3)) * outT;
    }

    draw(now) {
      const c = this.ctx, L = this.link, base = this.quiet ? 0.5 : 1;
      c.clearRect(0, 0, this.w, this.h);
      const P = this.pointer;
      // Highlights ease toward the pointer's pull instead of snapping (0.15 per frame).
      for (const n of this.nodes) {
        const want = P ? Math.max(0, 1 - Math.hypot(n.x - P.x, n.y - P.y) / 150) : 0;
        n.h += (want - n.h) * 0.15;
      }
      const near = (n) => n.h;

      // Proximity links: faint, fade with distance.
      c.lineWidth = 1;
      for (let i = 0; i < this.nodes.length; i++) {
        const a = this.nodes[i];
        for (let j = i + 1; j < this.nodes.length; j++) {
          const b = this.nodes[j];
          const dx = a.x - b.x, dy = a.y - b.y;
          if (Math.abs(dx) > L || Math.abs(dy) > L) continue;
          const d = Math.hypot(dx, dy);
          if (d > L) continue;
          const k = (1 - d / L) * Math.min(this.life(a, now), this.life(b, now));
          c.strokeStyle = `rgba(255,255,255,${EDGE * k * base})`; // fades with distance, never above 20%
          c.beginPath(); c.moveTo(a.x, a.y); c.lineTo(b.x, b.y); c.stroke();
        }
      }
      // "connects" links: brighter, survive any distance.
      for (const [a, b] of this.edges) {
        const k = Math.min(this.life(a, now), this.life(b, now));
        c.strokeStyle = `rgba(255,255,255,${EDGE * k * base})`;
        c.beginPath(); c.moveTo(a.x, a.y); c.lineTo(b.x, b.y); c.stroke();
      }
      // Nodes.
      let label = null, best = 0;
      for (const n of this.nodes) {
        const k = this.life(n, now), h = near(n);
        const r = n.r * (0.6 + 0.4 * k) * (1 + 0.5 * h);
        if (n.type === "safeguard") {
          c.strokeStyle = `rgba(${RED},${0.5 * k * base})`; c.lineWidth = 1.2;
          c.beginPath(); c.arc(n.x, n.y, r + 4, 0, Math.PI * 2); c.stroke();
        }
        c.fillStyle = n.type === "safeguard" ? `rgba(${RED},${k * base})` : `rgba(255,255,255,${(NODE + (1 - NODE) * h) * k * base})`;
        c.beginPath(); c.arc(n.x, n.y, r, 0, Math.PI * 2); c.fill();
        if (h > best && h > 0.55) { best = h; label = n; }
      }
      // The label fades in and follows its node; it fades out when the pointer leaves.
      if (label !== this.labelNode && label) { this.labelNode = label; }
      this.labelA = (this.labelA || 0) + ((label ? 1 : 0) - (this.labelA || 0)) * 0.2;
      if (!label && this.labelA > 0.02 && this.labelNode && this.nodes.includes(this.labelNode)) label = this.labelNode;
      // The node under the pointer names itself.
      if (label) {
        const text = `${label.type} · ${label.by}`;
        c.font = '500 12px "JetBrains Mono", ui-monospace, monospace';
        const w = c.measureText(text).width;
        const x = Math.min(this.w - w - 22, label.x + 12), y = label.y - 12;
        c.globalAlpha = Math.min(1, this.labelA);
        c.fillStyle = "rgba(11,11,11,0.92)"; c.strokeStyle = "rgba(255,255,255,0.14)"; c.lineWidth = 1;
        c.beginPath(); c.roundRect(x - 8, y - 13, w + 16, 24, 6); c.fill(); c.stroke();
        c.fillStyle = label.type === "safeguard" ? "#fca5a5" : "#f5f5f5";
        c.textBaseline = "middle"; c.fillText(text, x, y - 1);
        c.globalAlpha = 1;
      }
    }
  }

  window.TraceField = TraceField;
})();
