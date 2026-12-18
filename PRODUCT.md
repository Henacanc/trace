# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users
Primary: a solo developer who runs several coding-agent sessions (Claude Code first) on their own repos, and loses what one session learned when the next one starts. Secondary: small teams on a shared repo; the Team plan (one shared graph, billed per seat) is coming soon and is mentioned once, never sold as available.

## Product Purpose
Trace gives coding agents a memory that survives the session. Every decision, error, finding, refusal and handoff becomes a small node in `.trace/graph.json` inside the repo. At the start of a task, `trace context` hands the agent only the nodes that task needs (hot: the five latest; warm: the five best matches), so it starts with what the last session learned instead of rebuilding it. Success: agents stop repeating work and re-exploring the repo, and the developer can see what each agent did.

## Positioning
Ranked, typed, authored nodes instead of one shared notes file: each session reads ten picked nodes, not everything; every node says who wrote it; two agents can push at once without overwriting; refusals (safeguards) are always visible in red. Fully local: the graph is a JSON file in the repo, and nothing about it touches a server.

## Operating Context
Terminal and editor, Claude Code (via the MCP server and the protocol the installer adds to CLAUDE.md) or any agent that can run shell commands (via the `trace` CLI). A desktop app (egui) draws the graph live as agents write it. Install: `curl -fsSL https://usetrace.dev/install.sh | bash`. Core commands: `trace init`, `trace push`, `trace context`, `trace request`, `trace pull`, `trace list`, `trace export --format markdown`.

## Capabilities and Constraints
- 13 node types: code, decision, research, error, discovery, plan, plan_change, handoff, safeguard, human, benchmark, model_switch, context_limit.
- macOS and Linux, Intel and ARM. No Windows.
- Works offline. An account is only needed to buy Pro; it holds email and plan only.
- Plans: Free ($0, 1 project, up to 500 nodes per graph, no account); Pro ($9/month, unlimited projects and nodes); Enterprise (custom: invoicing, contract, priority email; contact hello@usetrace.dev); Team coming soon.
- At 500 nodes on Free: the agent gets a note past 450, the app marks graphs over 500, nothing is deleted.
- Annual billing: displayed at 20% off, but not purchasable yet. Choosing it shows "Annual billing coming soon" and never reaches Stripe.
- Sign-up: email → 6-digit code → plan → done. Pro is turned on in the app via Settings → About.
- Domain usetrace.dev, API api.usetrace.dev, contact hello@usetrace.dev.

## Brand Commitments
- Name: Trace (wordmark TRACE). Headline: "Your agents forget. Trace remembers."
- Voice: plain, mechanical, specific; says what the tool does, no buzzwords, no hype.
- No emojis, no fake testimonials, no customer logos, no invented metrics.
- Hero and auth graph: white nodes, red safeguards. The node-type palette appears only in the node-type list.

## Evidence on Hand
- Measured example (owner's own real session): `trace context` used about 7,000 tokens; a fresh session re-exploring the repo used about 150,000. Site headline: "7,000 tokens. Better answer." (a fresh session gets a rough picture; Trace gives the exact decisions). Never say "same answer". Always labelled as a measured example from one session, never as a general benchmark.
- App screenshot: site/assets/app-graph.png.
- No testimonials, logos, user counts or press exist; don't fabricate them.

## Product Principles
1. Honest over impressive: show what was measured, label it, never round it up into a claim.
2. Local by default: the user's code and graph stay in their repo; the account is only for billing.
3. Small context, picked by task: the product's value is what agents don't have to read.
4. Refusals are first-class: safeguards are never hidden.

## Accessibility & Inclusion
WCAG 2.1 AA contrast; every animation respects prefers-reduced-motion; works on mobile and keyboard-only.
