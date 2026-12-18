---
version: 1
slug: "site-index-html"
primary_target: "site/index.html"
related_targets: ["site/pricing/index.html","site/signup/index.html","site/signin/index.html"]
---

# Surface brief: usetrace.dev landing (site/index.html)

Scope: site/ rebuilt (landing, /pricing, /signup, /signin). Mode: Persuade.
Audience: solo developer running several coding agents (Claude Code first); teams later.
Job: understand that Trace gives agents a memory, believe it costs less context, install it or start free.
Proof: the mechanism shown working (graph forming, the three real commands), one measured example (7,000 vs 150,000 tokens, labelled as one real session). No logos, testimonials or invented metrics.
Constraints: #000, white is the only accent, red only for safeguards and danger, Inter (Display for headlines) and JetBrains Mono for code only, no emojis, no purple gradients, reduced motion, mobile, WCAG AA. Annual pricing is display-only ("Annual billing coming soon").
Craft bar: Linear, Vercel, Resend, Clerk as of 2026-12-18 (Raycast unreachable headless).

## Direction contract

THESIS: The page proves the mechanism instead of describing it: a live graph of typed nodes is the ground of the first viewport, the context cost is drawn to scale, and every step sits beside the command that does it. It refuses the category default of headline, logo strip and a row of three icon cards.

OWN-WORLD: Pure black field. White is the only accent: white headlines, one solid white button per view, white focus rings. Greys from the app (#f5f5f5, #a3a3a3, #8a8a8a, hairlines #222). Node-type colours from the app appear only as graph dots; #ef4444 only on safeguards and errors. Inter Display Medium at tight tracking for headlines, Inter for text, JetBrains Mono only inside commands and CLI output. 8px radii, hairline borders, no shadows, no glow; the only translucency is the sticky nav.

STORY: Agents forget between sessions; Trace keeps what they learned as small nodes in the repo and hands each task only the ones it needs (7,000 tokens against 150,000 re-exploring, one measured session). Install with one command, three commands to run it, thirteen node types, a plan to pick, six honest answers, then sign up: email, six-digit code, plan, done.

FIRST VIEWPORT: Full-bleed canvas: app-coloured nodes drift and link across the whole viewport, quieter under the text column, safeguards in red. Left column: two-line headline "Your agents forget. Trace remembers." at clamp(2.75rem, 6.4vw, 5.25rem); one mechanical sentence; the install command bar with Copy; "Start free" (solid white) and "Copy setup prompt" (ghost) side by side; one line of facts. Top: wordmark, How it works, Pricing, FAQ, Sign in, Start free.

FORM: seed: none (pinned) — "Full-screen dark hero (#000), animated graph in background (canvas API, nodes drifting and connecting, same colors as the app)"; "One accent: white. Red only for danger/safeguards."; "Inter font, JetBrains Mono for code only". Signature interaction: nodes near the pointer brighten and name themselves; the 150,000 bar draws out to scale beside the 7,000 one when it enters view.

FINISH: "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
