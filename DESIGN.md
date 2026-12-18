---
name: Trace
description: Memory for coding agents. A black field, white as the only accent, and the node graph as proof.
colors:
  field-black: "#000000"
  panel: "#0b0b0b"
  panel-raised: "#111111"
  hover-wash: "#181818"
  hairline: "#222222"
  hairline-strong: "#3a3a3a"
  hairline-hover: "#4a4a4a"
  ink: "#f5f5f5"
  ink-soft: "#a3a3a3"
  ink-muted: "#8a8a8a"
  ink-faint: "#808080"
  accent-white: "#ffffff"
  solid-hover: "#e5e5e5"
  danger-red: "#ef4444"
  danger-ink: "#fca5a5"
typography:
  display:
    fontFamily: "Inter Display, Inter, ui-sans-serif, system-ui, sans-serif"
    fontSize: "clamp(2.75rem, 6.4vw, 5.25rem)"
    fontWeight: 500
    lineHeight: 1.02
    letterSpacing: "-0.035em"
  headline:
    fontFamily: "Inter Display, Inter, ui-sans-serif, system-ui, sans-serif"
    fontSize: "clamp(2rem, 4vw, 3rem)"
    fontWeight: 500
    lineHeight: 1.08
    letterSpacing: "-0.03em"
  title:
    fontFamily: "Inter Display, Inter, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.375rem"
    fontWeight: 500
    lineHeight: 1.25
    letterSpacing: "-0.015em"
  body:
    fontFamily: "Inter, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.6
    fontFeature: "\"cv11\", \"ss01\""
  label:
    fontFamily: "Inter, ui-sans-serif, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 500
    lineHeight: 1
    letterSpacing: "-0.005em"
  mono:
    fontFamily: "JetBrains Mono, ui-monospace, SF Mono, Menlo, monospace"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.7
    fontFeature: "\"zero\""
rounded:
  r: "8px"
  r-lg: "12px"
  pill: "999px"
spacing:
  gutter: "clamp(20px, 4vw, 40px)"
  wrap: "1120px"
  section: "clamp(116px, 15.6vw, 202px)"
components:
  button-solid:
    backgroundColor: "{colors.accent-white}"
    textColor: "{colors.field-black}"
    typography: "{typography.label}"
    rounded: "{rounded.pill}"
    padding: "0 16px"
    height: "40px"
  button-solid-hover:
    backgroundColor: "{colors.solid-hover}"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.pill}"
    padding: "0 16px"
    height: "40px"
  button-ghost-hover:
    backgroundColor: "{colors.hover-wash}"
  command-bar:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    typography: "{typography.mono}"
    rounded: "{rounded.r}"
    padding: "0 6px 0 16px"
    height: "48px"
  input:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    rounded: "{rounded.r}"
    padding: "0 14px"
    height: "46px"
  plan-column:
    backgroundColor: "transparent"
    textColor: "{colors.ink-soft}"
    rounded: "{rounded.r-lg}"
    padding: "28px"
  tag:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    padding: "0 9px"
    height: "24px"
---

# Design System: Trace

## Overview

**Creative North Star: "The Lit Graph"**

Trace is shown, not described. A field of typed nodes drifts and links across pure black, and everything else is quiet chrome around it: white type, grey prose, hairline rules. The page earns belief by drawing the mechanism (the graph, the context cost to scale, the real command beside each step) rather than by icon cards, logo strips or invented metrics.

The palette is the app's: black, white and red. The hero and auth graphs draw white nodes (70%, full white near the pointer), white edges (20% at most) and red safeguards, nothing else. The node-type list keeps the app's type hues as its dots; the interface itself is greyscale with one accent, white. Red is reserved for safeguards and danger. Depth comes from tonal panels and 1px hairlines, never from drop shadows or glow.

**Key Characteristics:**
- Pure black field (#000), greyscale UI, white as the single accent.
- Inter Display Medium at tight negative tracking for headlines; Inter for text; JetBrains Mono for commands and CLI output.
- 8px and 12px radii on panels, full pills on buttons and tags, 1px hairlines everywhere.
- Motion is slow and exponential: every transition runs on one ease-out (cubic-bezier(.16, 1, .3, 1)), and the graph drifts at 5 to 14 px per second.

## Colors

A monochrome ladder from black to near-white, with app node colours confined to the graph and red held back for danger.

### Primary
- **Accent White** (#ffffff): the only accent. Solid buttons, focus rings, the checked choice border, the Trace bar in the token comparison, completed progress segments, text selection.

### Neutral
- **Field Black** (#000000): page background and the ground of the canvas.
- **Panel** (#0b0b0b): terminals, token figure, inputs, notices, the graph's hover label.
- **Panel Raised** (#111111): Copy buttons inside command bars. **Hover Wash** (#181818): ghost-button hover.
- **Hairline** (#222222): every divider, card border and table rule. **Hairline Strong** (#3a3a3a): ghost button, input, tag and choice borders. **Hairline Hover** (#4a4a4a): the hover border for those.
- **Ink** (#f5f5f5, 19.3:1): headings, values, code. **Ink Soft** (#a3a3a3, 8.6:1): body text, the default. **Ink Muted** (#8a8a8a, 6.3:1): secondary lines, dimmed half of headlines. **Ink Faint** (#808080, 5:1): prompts, captions, placeholders, scale labels. This is the faintest text allowed.

### Danger
- **Danger Red** (#ef4444): safeguard dots and edges, invalid input borders, error notice borders at 50% alpha.
- **Danger Ink** (#fca5a5): error text, the safeguard row label, safeguard canvas labels.

### Node-type colours (data only)
The canonical table is the desktop app's `type_color` in `app/src/graph.rs`. The site copies it only in the node-type list in `site/index.html`; **these change together**. The canvas graph (`site/assets/graph.js`) uses no type colours: white nodes, white edges, red safeguards.

| type | hex | type | hex |
|---|---|---|---|
| code | #1a6b8a | safeguard | #ff3333 (app) |
| decision | #8a4f1a | plan_change | #ff8800 |
| research | #2d6b3a | context_limit | #ffaa00 |
| error | #8a1a1a | model_switch | #00ccff |
| discovery | #7a7a1a | human | #f5f0e8 |
| plan | #5a2d7a | benchmark | #00bbaa |
| handoff | #4a4a4a | | |

The list uses the app hexes unchanged, except safeguard, which the site draws in Danger Red (#ef4444) rather than the app's #ff3333.

### Named Rules
**The One Accent Rule.** White is the only accent. Each content block has at most one solid white button; the nav's small "Start free" is the one standing exception.

**The Data Owns Colour Rule.** Node-type hues appear only as the type-list dots, never in the canvas graph. They never tint buttons, text, borders or backgrounds.

**The Red Means Danger Rule.** Red appears only on safeguards, errors and invalid fields. It is never used for emphasis or for a "sale" note.

## Typography

**Display Font:** Inter Display (500 only), falling back to Inter. It is tight and large, set with balanced wrapping.
**Body Font:** Inter (400, 500, 600) with `cv11` and `ss01` on. It carries all UI text.
**Mono Font:** JetBrains Mono (400) with slashed zero. It is for commands, CLI output, node-type identifiers and code inputs.

All faces are self-hosted woff2 Latin subsets in `site/assets/fonts/`.

### Hierarchy
- **Display** (500, clamp(2.75rem, 6.4vw, 5.25rem), 1.02, -0.035em): the hero h1 only. Page heads use clamp(2.5rem, 5.5vw, 4.25rem) at 1.04. Plan prices (`.price b`) are 2.75rem at 1, -0.03em.
- **Headline** (500, clamp(2rem, 4vw, 3rem), 1.08, -0.03em): section h2. The closing h2 runs to 3.25rem.
- **Title** (500, 1.375rem, 1.25, -0.015em): step h3. Auth h1 is 2rem at 1.1, -0.025em.
- **Body** (400, 1rem, 1.6): Ink Soft by default. The lede is clamp(1.0625rem, 1.4vw, 1.1875rem) at 1.55, with a 32em measure. Section intros are 1.0625rem with a 36em measure. FAQ answers have a 64ch measure.
- **Label** (500, 14px, 1): buttons, nav, field labels. Small text is 13px and the hint corner is 12px.
- **Mono** (400, 14px in the command bar, 13px at 1.7 in terminals, 22px in code inputs).

**The Dim Half Rule.** A two-part headline sets its second clause in Ink Muted (`.dim`), for example "Your agents forget. Trace remembers." This is the only headline emphasis device.

**The Tabular Figures Rule.** Every price, token count and table value uses `font-variant-numeric: tabular-nums`.

## Layout

- Container `.wrap`: min(100% - 2 × gutter, 1120px), with a gutter of clamp(20px, 4vw, 40px).
- Sections open with `--section` (clamp(116px, 15.6vw, 202px)) of top padding; the closing block uses it top and bottom. The section head is max 760px, with clamp(40px, 5vw, 64px) below it.
- The hero is full-bleed at min-height 100svh, and its text column is max 860px. On mobile, the content anchors to the bottom.
- Steps use a 5fr / 7fr grid (prose left, terminal right) and collapse to one column at 860px.
- Plans use 3 subgrid columns with a 16px gap. Above 900px the grid is pulled out 29px each side so column text aligns with the page edge; at 900px it becomes a single 480px column and the unbordered columns drop their side padding. The billing toggle row sits right-aligned above (left-aligned on mobile). Auth pages split into 2 columns and drop the canvas side at 900px.
- The nav is 64px tall and fixed. Its links hide at 760px.
- Lists are separated by hairlines (steps, node types, FAQ, compare table), not boxed.

## Elevation & Depth

The system is flat, with tonal layering: Field Black, then Panel, then Panel Raised. Separation comes from 1px hairlines. There are no drop shadows and no glow.

**Ring vocabulary** (zero-blur spread rings only):
- `0 0 0 3px rgba(255,255,255,.12)`: input focus halo.
- `0 0 0 3px rgba(239,68,68,.22)`: invalid input focus.
- `0 0 0 1px rgba(255,255,255,.16)`: node-type dot edge. The safeguard dot uses `0 0 0 3px rgba(239,68,68,.25)`.
- `inset 0 0 0 1px rgba(255,255,255,.08)`: the command bar's inner ring, inside its #222 border.

**Translucency** has two uses:
- The scrolled nav (past 8px): rgba(0,0,0,.72) with blur(12px) saturate(140%) and a 1px rgba(255,255,255,.06) bottom border. It becomes solid black under prefers-reduced-transparency.
- The hero command bar: rgba(11,11,11,.86) over the canvas.

**Texture.** The hero carries a white fractal-noise film grain at 3% opacity, masked out over the bottom 30% so it never reaches the section below. It keeps pure black from reading as a flat void; it appears nowhere else.

**The Black Scrim Rule.** The only gradients are black-to-transparent scrims that keep text legible over the canvas (`.hero::before`) and mask fades (overflowing code at mobile widths, the hero grain toward the bottom). There are no colour gradients.

## Shapes

- 8px (`--r`): command bars, terminals, inputs, choices, notices, toast.
- 12px (`--r-lg`): the Pro pricing column and the token figure.
- 6px: Copy buttons.
- 999px pills: buttons, tags, the preview badge.
- 3px: token bars.
- Circles: graph nodes, radio dots, checklist counters, the cursor dot and ring.
- Focus rings are 2px solid white with a 3px offset and a 4px radius.
- Icons are inline SVG with a 1.4 stroke and round caps. The arrow is `M3 8h10M9 4l4 4-4 4` at 14px.

## Components

**Buttons.** Pills, quiet until pressed.
- Ghost: transparent, with a #3a3a3a border and Ink text. On hover the background turns Hover Wash and the border #4a4a4a.
- Solid: white background, black text. On hover it turns #e5e5e5.
- Sizes: sm 32px (13px text), default 40px, lg 46px (15px text), `block` for full width.
- Hover scales to 1.02 over .15s; active scales to .97. Disabled sits at .45 opacity and does not scale.
- A trailing inline SVG arrow nudges 2px on hover.

**Command bar.** A mono row with a faint `$` prompt, the command scrolling horizontally without a scrollbar, and a Copy button.
- Copy is 34px, 6px radius, Panel Raised. It swaps its icon to a check when done.
- In the checklist the bar is 44px tall with 13px text.

**Terminal.** A Panel box with a 40px title bar (12px Ink Faint plus a compact Copy). The 13px mono pre has commands in Ink, output in Ink Muted and prompts in Ink Faint.

**Token comparison figure (signature).** A 12px Panel card.
- It opens with a "Measured example" tag.
- Two 14px bars are drawn to scale: Trace in white at 7000/150000 width (minimum 6px), the re-exploring session in #6b6b6b.
- Below the bars is a 12px mono scale axis, then a hairline-topped footnote.

**Graph field (signature).** The TraceField canvas (`site/assets/graph.js`).
- Nodes drift and link: up to 96 in the hero, 46 in the quiet auth panel at half opacity. Every few seconds the oldest node fades out and a new one is pushed, linking to one or two neighbours.
- Nodes are white at 70%; safeguards are filled Danger Red with a 1.2px red ring at 50%. Edges are white, fading with distance and never above 20%. No node-type hues.
- Near the pointer (fine pointers only, never under the hero text column), nodes ease to full white, grow up to 1.5x, and the nearest shows a 12px mono label "type · agent" in a 6px-radius Panel chip with a 14% white edge (Danger Ink for safeguards).

**Node-type list.** A two-column, hairline-ruled list of 56px rows. Each row is a 10px colour dot and a 15px mono name. The safeguard row is set in Danger Ink.

**Pricing columns.** Three plain columns on the black field, aligned row by row with CSS subgrid. No backgrounds, gradients, badges, icons or check marks.
- Name (15px/500), then the price in 2.75rem Display; Pro adds a small dim "/mo". Enterprise has no price: one 1.5rem Display line, "Built for teams with custom needs.", and the email address as its button.
- Pro carries "Recommended" in white small caps just above its border. Not a badge; text only.
- Unbuilt features read "soon" in small dim caps. Pro's list opens with a dim "Everything in Free, plus" and "2.5x more context" is dim.
- One sentence under the price.
- Features are plain lines. Each plan lists only what it has; Free reads "Everything you need to get started. No card required." and is never shown as crossed-out gaps.
- Only Pro has a border: 1px white at 20%. On desktop the grid is pulled out by the column padding so text aligns with the page edge.
- Buttons: "Get started free" (ghost), "Get Pro — $9/mo" (solid, the only filled button in the section), "hello@usetrace.dev" with an arrow (ghost). Under the columns, one dim line: "Cancel anytime. No questions asked."
- The billing toggle is plain text, right-aligned above the columns: "Monthly / Annual (save 20%)". Annual is display-only; clicking Get Pro then shows "Annual billing is coming soon. Pro is monthly for now."

**Compare table (spec sheet).** One flat table on /pricing, 11 rows, no group headings, plain text only: no checkmarks or icons. Missing is an em dash (with a screen-reader "Not included"). Column ink: Free white at 55%, Pro and Enterprise at 90%, "Soon" at 46% (the lowest that passes 4.5:1). Pro is outlined by a 1px white-15% box down its column.

**Navigation.** Fixed, 64px: the letterspaced TRACE wordmark, Ink Soft links that turn Ink on hover or when current, then Sign in and a small solid "Start free". Transparent at the top of the page; translucent once scrolled (see Elevation). Links and Sign in hide at 760px.

**Inputs.** 46px, 8px radius, Panel background, #3a3a3a border. Focus gives a white border plus the 12% white ring. Invalid gives a red border, with the error in 13px Danger Ink. Code inputs are six 56px cells in 22px mono.

**Choice (radio card).** A 16px-padded card with an 18px ring radio and a white 8px dot that scales in. When checked, the border turns white.

**Tag.** A 24px pill with a #3a3a3a border and 12px/500 Ink text. It is used only for "Measured example".

**Cursor.** A 6px white dot and a 24px ring (1px white at 30%, mix-blend difference) replace the system cursor.
- The dot follows the pointer with a .15 lerp, the ring with .08; the dot flashes to 2x on press.
- Over links, buttons, summaries and labels the dot hides and the ring grows to 40px with a 10% white fill (.25s). Over inputs and textareas both hide and the text cursor returns.
- Only with `(pointer: fine) and (hover: hover)`, mouse input, and motion allowed; otherwise it is never created.

**FAQ.** Native `details` rows separated by hairlines. The 1.0625rem/500 summary carries a CSS plus sign that rotates to a minus.

**Notice, toast, progress.**
- Notice: a Panel row with an SVG icon. The error variant has a red 50% border.
- Toast: bottom-centred #0e0e0e.
- Progress: 2px segments that turn white when done.

**Admin panel (`/admin/`).** A tool, not a page to sell from: same black field, Ink and Danger Ink, Inter, pill buttons and 8px radii, but denser. Body 14px; table headers, notes and controls 12-13px; tabular numbers throughout. The dashboard is a hairline-ruled grid of figures (2.5rem Display), never cards. Tables are hairline rows; row actions open an inline panel on Panel Raised beneath the row with an explicit second step for anything that emails or revokes. Revoke buttons use Danger Ink; the confirm is solid Danger. Charts: white bars (78% ink, hovered bar full white, others drop to 40%) with 4px rounded data-ends on a black field, faint gridlines, a white tooltip, and a table view under each chart. No motion beyond state changes.

### Motion
- Easing: `--ease` cubic-bezier(.16, 1, .3, 1) on every transition and entrance.
- Micro-interactions take .12 to .2s; button hover scale is .15s.
- Scroll reveals: blocks rise 24px and fade in over .6s when 15% visible; children of steps, plans, node types and FAQ follow 80ms apart (capped at 8 steps).
- Hero arrival is one staggered rise: .9s, translateY 10px plus a 4px blur, 80ms steps.
- The canvas fades in over 1.6s.
- The 150,000 bar draws over 1.6s when it enters view. The 7,000 bar takes .8s after a .3s delay.
- Auth steps slide 14px over .45s.

**The Still Frame Rule.** Under prefers-reduced-motion:
- The graph draws one still frame with no pointer tracking.
- The entrance, scroll reveals, bar draw and smooth scroll are off.
- There is no custom cursor, press scale, hover scale or arrow nudge.
- Auth steps cross-fade over .2s.
- The toast only fades.
- The spinner slows to 2s.

Content is visible without JS.

## Do's and Don'ts

### Do:
- **Do** keep the page Field Black (#000) with white (#ffffff) as the only accent.
- **Do** keep text at Ink Faint (#808080, 5:1) or brighter, so every text pairing meets WCAG AA.
- **Do** set UI text in Inter and headlines in Inter Display 500 at -0.03em to -0.035em. Keep JetBrains Mono for commands, CLI output and code.
- **Do** label the 7,000 vs 150,000 token figures "Measured example" wherever they appear.
- **Do** draw arrows as the inline SVG arrow (`M3 8h10M9 4l4 4-4 4`, 1.4 stroke).
- **Do** gate every animation behind prefers-reduced-motion, and make the graph draw one still frame when it is set.
- **Do** change node-type colours in `app/src/graph.rs` and the `site/index.html` type list together. Keep the canvas graph white and red only.
- **Do** keep annual pricing display-only until billing supports it.
- **Do** run every transition on `--ease` (cubic-bezier(.16, 1, .3, 1)).

### Don't:
- **Don't** use emojis anywhere.
- **Don't** use purple gradients, or any colour gradient. Black scrims over the canvas are the only gradients.
- **Don't** add testimonials, customer logos or invented metrics.
- **Don't** use red (#ef4444) for anything but safeguards, errors and danger.
- **Don't** add drop shadows or glow. Depth is panels and 1px hairlines, plus the spread rings listed above.
- **Don't** put eyebrow or kicker labels above headings, and don't use the tag pill as a section label.
- **Don't** use Unicode arrows (→, ←) in UI or copy.
- **Don't** use node-type colours on interface chrome.
- **Don't** add panels, badges, icons or check marks to the pricing columns. Pro's 20% white border is their only decoration.
