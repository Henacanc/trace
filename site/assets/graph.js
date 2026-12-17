/* Trace — the graph that grows as agents push. Plain canvas, no dependencies.
   Data is a synthetic demo project; it is not anyone's real graph. */
(function () {
  "use strict";

  const AGENTS = ["backend", "frontend", "reviewer"];

  // The demo session: what three agents might push while building auth for a web app.
  const SCRIPT = [
    { by: "backend",  type: "plan",      summary: "Split auth into its own service" },
    { by: "backend",  type: "code",      summary: "JWT refresh with rotating tokens", connects: -1 },
    { by: "frontend", type: "research",  summary: "Session expiry lands in the API client", connects: -1 },
    { by: "reviewer", type: "error",     summary: "Refresh races on parallel requests", connects: 1 },
    { by: "backend",  type: "code",      summary: "Queue refreshes behind a single lock", connects: -1 },
    { by: "frontend", type: "decision",  summary: "Re-login sheet instead of a redirect", connects: 2 },
    { by: "reviewer", type: "safeguard", summary: "Refused: log raw tokens for debugging" },
    { by: "backend",  type: "discovery", summary: "Staging token TTL was 30 seconds", connects: 4 },
    { by: "frontend", type: "code",      summary: "Sheet keeps the unsaved draft", connects: 5 },
    { by: "reviewer", type: "benchmark", summary: "p95 refresh 41ms under 200 rps", connects: 4 },
    { by: "backend",  type: "decision",  summary: "Refresh tokens stored hashed", connects: 1 },
    { by: "frontend", type: "plan",      summary: "Next: device list in settings" },
    { by: "reviewer", type: "handoff",   summary: "Handoff: audit the revoke endpoint", connects: 10 },
  ];

  // Filler so the graph keeps growing after the scripted part.
  const FILL = {
    backend:  ["Rate limit per account", "Migration for sessions table", "Revoke endpoint", "Index on user_id", "Retry with jitter", "Health check for auth"],
    frontend: ["Empty state for devices", "Skeleton for settings", "Keyboard focus in sheet", "Error copy for expiry", "Optimistic revoke", "Toast on sign out"],
    reviewer: ["Checked CSRF on revoke", "Test for double refresh", "Flaky test quarantined", "Audit log reviewed", "Load test rerun", "Lint rule for secrets"],
  };
  const FILL_TYPES = ["code", "code", "research", "decision", "discovery", "code", "plan", "error"];

  const R = { plan: 6.5, decision: 6, code: 5, research: 4.5, discovery: 4.5, error: 5, safeguard: 6.5, handoff: 6, benchmark: 4.5 };

  function lerp(a, b, t) { return a + (b - a) * t; }
  function easeOutBack(t) { const c1 = 1.5, c3 = c1 + 1; return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2); }

  class TraceGraph {
    constructor(canvas, opts = {}) {
      this.canvas = canvas;
      this.ctx = canvas.getContext("2d");
      this.mode = opts.mode || "demo";            // "demo" (labels, bright) or "ambient" (quiet background)
      this.dim = this.mode === "ambient" ? 0.55 : 1;
      this.nodes = [];
      this.hubs = [];
      this.time = 0;
      this.running = false;
      this.visible = true;
      this.fillIdx = 0;
      this.seq = 0;
      this.reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      this.resize = this.resize.bind(this);
      this.frame = this.frame.bind(this);
      this.resize();
      new ResizeObserver(this.resize).observe(canvas);
      document.addEventListener("visibilitychange", () => { if (!document.hidden) this.kick(); });
      if ("IntersectionObserver" in window) {
        new IntersectionObserver((es) => { this.visible = es[0].isIntersecting; if (this.visible) this.kick(); }).observe(canvas);
      }
    }

    resize() {
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const r = this.canvas.getBoundingClientRect();
      this.w = Math.max(1, r.width); this.h = Math.max(1, r.height);
      this.canvas.width = Math.round(this.w * dpr); this.canvas.height = Math.round(this.h * dpr);
      this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      this.placeHubs();
      if (!this.running) this.draw();
    }

    placeHubs() {
      const cx = this.w / 2, cy = this.h / 2 + (this.mode === "demo" ? -6 : 0);
      const rad = Math.min(this.w, this.h) * (this.w < 520 ? 0.3 : 0.27);
      AGENTS.forEach((name, i) => {
        const a = -Math.PI / 2 + (i * 2 * Math.PI) / AGENTS.length + 0.18;
        const x = cx + Math.cos(a) * rad * (this.w > this.h ? 1.35 : 1), y = cy + Math.sin(a) * rad;
        if (!this.hubs[i]) this.hubs[i] = { name, x, y, born: -10 };
        else { this.hubs[i].x = x; this.hubs[i].y = y; }
      });
    }

    hub(name) { return this.hubs[AGENTS.indexOf(name)] || this.hubs[0]; }

    /** Add a node. `item` is { by, type, summary, connects? } — connects is an index into nodes (negative = relative). */
    push(item) {
      const hub = this.hub(item.by);
      const ang = Math.random() * Math.PI * 2;
      const id = "node_" + String(++this.seq).padStart(3, "0");
      const n = {
        id, by: item.by, type: item.type, summary: item.summary,
        x: hub.x + Math.cos(ang) * 4, y: hub.y + Math.sin(ang) * 4, vx: Math.cos(ang) * 1.6, vy: Math.sin(ang) * 1.6,
        r: R[item.type] || 5, born: this.time, links: [],
      };
      if (item.connects !== undefined && this.nodes.length) {
        const j = item.connects < 0 ? this.nodes.length + item.connects : item.connects;
        if (this.nodes[j]) n.links.push(this.nodes[j]);
      }
      this.nodes.push(n);
      this.latest = n;
      this.kick();
      return n;
    }

    /** Next filler item, for endless growth after the script. */
    nextFill() {
      const by = AGENTS[this.fillIdx % AGENTS.length];
      const list = FILL[by];
      const summary = list[Math.floor(this.fillIdx / AGENTS.length) % list.length];
      const type = FILL_TYPES[this.fillIdx % FILL_TYPES.length];
      this.fillIdx++;
      const mine = this.nodes.filter((m) => m.by !== by);
      const connects = mine.length && Math.random() < 0.55 ? this.nodes.indexOf(mine[Math.floor(Math.random() * mine.length)]) : undefined;
      return { by, type, summary, connects };
    }

    reset() { this.nodes = []; this.seq = 0; this.fillIdx = 0; this.latest = null; }

    /** Lay out instantly (reduced motion, or seeding a background). */
    settle(steps = 260) { for (let i = 0; i < steps; i++) this.step(1); this.nodes.forEach((n) => (n.born = -10)); this.draw(); }

    kick() { if (!this.running && this.visible && !document.hidden && !this.reduced) { this.running = true; this.last = performance.now(); requestAnimationFrame(this.frame); } else if (this.reduced) this.draw(); }

    frame(now) {
      if (!this.visible || document.hidden) { this.running = false; return; }
      const dt = Math.min(2, (now - this.last) / 16.67); this.last = now;
      this.time += dt / 60;
      this.step(dt);
      this.draw();
      requestAnimationFrame(this.frame);
    }

    step(dt) {
      const ns = this.nodes, n = ns.length;
      const spread = Math.min(this.w, this.h) * 0.16;
      for (let i = 0; i < n; i++) {
        const a = ns[i], hub = this.hub(a.by);
        // pull toward own agent, resting at a ring that widens as the cluster grows
        const own = ns.filter((m) => m.by === a.by).length;
        const rest = spread * (0.55 + Math.min(1.1, own / 14));
        let dx = a.x - hub.x, dy = a.y - hub.y, d = Math.hypot(dx, dy) || 0.01;
        const f = (d - rest) * 0.0028;
        a.vx -= (dx / d) * f * dt; a.vy -= (dy / d) * f * dt;
        // repel neighbours
        for (let j = i + 1; j < n; j++) {
          const b = ns[j];
          dx = a.x - b.x; dy = a.y - b.y; const d2 = dx * dx + dy * dy + 0.01;
          if (d2 > 9000) continue;
          const rep = 26 / d2;
          a.vx += dx * rep * dt; a.vy += dy * rep * dt; b.vx -= dx * rep * dt; b.vy -= dy * rep * dt;
        }
        // cross-agent links pull gently
        for (const b of a.links) {
          dx = b.x - a.x; dy = b.y - a.y; d = Math.hypot(dx, dy) || 0.01;
          const k = (d - spread * 1.6) * 0.0006;
          a.vx += (dx / d) * k * dt; a.vy += (dy / d) * k * dt; b.vx -= (dx / d) * k * dt; b.vy -= (dy / d) * k * dt;
        }
        // keep inside the canvas
        const m = 18;
        if (a.x < m) a.vx += (m - a.x) * 0.02; if (a.x > this.w - m) a.vx -= (a.x - this.w + m) * 0.02;
        if (a.y < m) a.vy += (m - a.y) * 0.02; if (a.y > this.h - m - 22) a.vy -= (a.y - this.h + m + 22) * 0.02;
      }
      const damp = Math.pow(0.86, dt);
      for (const a of ns) { a.vx *= damp; a.vy *= damp; a.x += a.vx * dt; a.y += a.vy * dt; }
    }

    draw() {
      const c = this.ctx, t = this.time, dim = this.dim;
      c.clearRect(0, 0, this.w, this.h);

      // edges: node → its agent, then cross links
      c.lineWidth = 1;
      for (const n of this.nodes) {
        const age = t - n.born, k = Math.min(1, age / 0.5);
        const hub = this.hub(n.by);
        const fresh = n === this.latest && age < 2.4 ? 1 - age / 2.4 : 0;
        c.strokeStyle = `rgba(255,255,255,${(0.1 + fresh * 0.35) * k * dim})`;
        const mx = (hub.x + n.x) / 2 + (n.y - hub.y) * 0.12, my = (hub.y + n.y) / 2 - (n.x - hub.x) * 0.12;
        c.beginPath(); c.moveTo(hub.x, hub.y); c.quadraticCurveTo(mx, my, lerp(hub.x, n.x, k), lerp(hub.y, n.y, k)); c.stroke();
        for (const b of n.links) {
          c.strokeStyle = `rgba(255,255,255,${(0.16 + fresh * 0.4) * k * dim})`;
          c.setLineDash([2, 4]);
          c.beginPath(); c.moveTo(n.x, n.y); c.lineTo(lerp(n.x, b.x, k), lerp(n.y, b.y, k)); c.stroke();
          c.setLineDash([]);
        }
      }

      // agent hubs
      for (const h of this.hubs) {
        c.fillStyle = "#0a0a0a"; c.strokeStyle = `rgba(255,255,255,${0.85 * dim})`; c.lineWidth = 1.25;
        c.beginPath(); c.arc(h.x, h.y, 11, 0, Math.PI * 2); c.fill(); c.stroke();
        c.fillStyle = `rgba(255,255,255,${0.9 * dim})`;
        c.beginPath(); c.arc(h.x, h.y, 3, 0, Math.PI * 2); c.fill();
        if (this.mode === "demo") {
          c.font = "500 11px ui-monospace, SFMono-Regular, Menlo, monospace"; c.textAlign = "center";
          c.fillStyle = "#8a8a8a"; c.fillText(h.name, h.x, h.y + 27);
        }
      }

      // nodes
      for (const n of this.nodes) {
        const age = t - n.born;
        const s = age >= 0.55 ? 1 : Math.max(0, easeOutBack(Math.min(1, age / 0.55)));
        const r = n.r * s;
        if (r <= 0.1) continue;
        const safe = n.type === "safeguard";
        if (age < 1.2 && age >= 0) {           // arrival ring
          const p = age / 1.2;
          c.strokeStyle = safe ? `rgba(239,68,68,${(1 - p) * 0.7})` : `rgba(255,255,255,${(1 - p) * 0.55 * dim})`;
          c.lineWidth = 1; c.beginPath(); c.arc(n.x, n.y, n.r + 4 + p * 18, 0, Math.PI * 2); c.stroke();
        }
        c.beginPath(); c.arc(n.x, n.y, r, 0, Math.PI * 2);
        if (safe) {
          const pulse = 0.75 + 0.25 * Math.sin(t * 2.4);
          c.fillStyle = `rgba(239,68,68,${0.28 * pulse})`; c.fill();
          c.strokeStyle = "#ef4444"; c.lineWidth = 1.5; c.stroke();
        } else {
          c.fillStyle = "#0a0a0a"; c.fill();
          c.strokeStyle = `rgba(255,255,255,${0.92 * dim})`; c.lineWidth = n.type === "plan" || n.type === "decision" ? 1.6 : 1.2; c.stroke();
          if (n.type === "plan" || n.type === "handoff") { c.fillStyle = `rgba(255,255,255,${0.9 * dim})`; c.beginPath(); c.arc(n.x, n.y, r * 0.38, 0, Math.PI * 2); c.fill(); }
        }
      }

      // label chip on the newest node
      const L = this.latest;
      if (this.mode === "demo" && L) {
        const age = t - L.born;
        const a = age < 0.25 ? age / 0.25 : age > 2.6 ? Math.max(0, 1 - (age - 2.6) / 0.4) : 1;
        if (a > 0) {
          c.save(); c.globalAlpha = a;
          c.font = "500 11px ui-monospace, SFMono-Regular, Menlo, monospace";
          const label = `${L.type}  ${L.summary}`;
          const tw = Math.min(c.measureText(label).width, 260);
          const bw = tw + 18, bh = 22;
          let bx = L.x - bw / 2, by = L.y - L.r - 14 - bh + (1 - a) * 4;
          bx = Math.max(8, Math.min(this.w - bw - 8, bx)); by = Math.max(8, by);
          c.fillStyle = "#141414"; c.strokeStyle = L.type === "safeguard" ? "#ef4444" : "rgba(255,255,255,0.8)"; c.lineWidth = 1;
          roundRect(c, bx, by, bw, bh, 4); c.fill(); c.stroke();
          c.fillStyle = L.type === "safeguard" ? "#fca5a5" : "#f5f5f5"; c.textAlign = "left"; c.textBaseline = "middle";
          c.save(); c.beginPath(); c.rect(bx + 9, by, tw, bh); c.clip();
          c.fillText(label, bx + 9, by + bh / 2 + 0.5); c.restore();
          c.restore();
        }
      }
    }
  }

  function roundRect(c, x, y, w, h, r) {
    c.beginPath(); c.moveTo(x + r, y); c.arcTo(x + w, y, x + w, y + h, r); c.arcTo(x + w, y + h, x, y + h, r);
    c.arcTo(x, y + h, x, y, r); c.arcTo(x, y, x + w, y, r); c.closePath();
  }

  window.TraceGraph = TraceGraph;
  window.TRACE_SCRIPT = SCRIPT;
})();
