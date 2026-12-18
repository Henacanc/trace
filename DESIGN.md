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
  section: "clamp(96px, 13vw, 168px)"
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
  plan-card:
    backgroundColor: "{colors.panel}"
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

Colour belongs to the data. The thirteen node-type hues from the desktop app appear only as graph dots; the interface itself is greyscale with one accent, white. Red is reserved for safeguards and danger. Depth comes from tonal panels and 1px hairlines, never from drop shadows or glow.

**Key Characteristics:**
- Pure black field (#000), greyscale UI, white as the single accent.
- Inter Display Medium at tight negative tracking for headlines; Inter for text; JetBrains Mono for commands and CLI output.
- 8px and 12px radii on panels, full pills on buttons and tags, 1px hairlines everywhere.
- Motion is slow and exponential (ease-out cubic-bezier(.16, 1, .3, 1)), and the graph drifts at 5 to 14 px per second.

## Colors

A monochrome ladder from black to near-white, with app node colours confined to the graph and red held back for danger.

### Primary
- **Accent White** (#ffffff): the only accent. Solid buttons, focus rings, the selected plan border, the Trace bar in the token comparison, completed progress segments, text selection.

### Neutral
- **Field Black** (#000000): page background and the ground of the canvas.
- **Panel** (#0b0b0b): terminals, token figure, plan cards, inputs, notices.
- **Panel Raised** (#111111): Copy buttons inside command bars. **Hover Wash** (#181818): ghost-button hover and the pressed billing toggle.
- **Hairline** (#222222): every divider, card border and table rule. **Hairline Strong** (#3a3a3a): ghost button, input, tag and choice borders. **Hairline Hover** (#4a4a4a): the hover border for those.
- **Ink** (#f5f5f5, 19.3:1): headings, values, code. **Ink Soft** (#a3a3a3, 8.6:1): body text, the default. **Ink Muted** (#8a8a8a, 6.3:1): secondary lines, dimmed half of headlines. **Ink Faint** (#808080, 5:1): prompts, captions, placeholders, scale labels. This is the faintest text allowed.

### Danger
- **Danger Red** (#ef4444): safeguard dots and edges, invalid input borders, error notice borders at 50% alpha.
- **Danger Ink** (#fca5a5): error text, the safeguard row label, safeguard canvas labels.

### Node-type colours (data only)
The canonical table is the desktop app's `type_color` in `app/src/graph.rs`. The site copies it in `site/assets/graph.js` (TYPES) and in the node-type list in `site/index.html`. **These change together, in all three places.**

| type | hex | type | hex |
|---|---|---|---|
| code | #1a6b8a | safeguard | #ff3333 (app) |
| decision | #8a4f1a | plan_change | #ff8800 |
| research | #2d6b3a | context_limit | #ffaa00 |
| error | #8a1a1a | model_switch | #00ccff |
| discovery | #7a7a1a | human | #f5f0e8 |
| plan | #5a2d7a | benchmark | #00bbaa |
| handoff | #4a4a4a | | |

On the canvas, every type except human is lifted 28% toward white so it reads on black. The site draws safeguard in Danger Red (#ef4444) rather than the app's #ff3333.

### Named Rules
**The One Accent Rule.** White is the only accent. Each content block has at most one solid white button; the nav's small "Start free" is the one standing exception.

**The Data Owns Colour Rule.** Node-type hues appear only as graph dots and the type-list dots. They never tint buttons, text, borders or backgrounds.

**The Red Means Danger Rule.** Red appears only on safeguards, errors and invalid fields. It is never used for emphasis or for a "sale" note.

## Typography

**Display Font:** Inter Display (500 only), falling back to Inter. It is tight and large, set with balanced wrapping.
**Body Font:** Inter (400, 500, 600) with `cv11` and `ss01` on. It carries all UI text.
**Mono Font:** JetBrains Mono (400) with slashed zero. It is for commands, CLI output, node-type identifiers and code inputs.

All faces are self-hosted woff2 Latin subsets in `site/assets/fonts/`.

### Hierarchy
- **Display** (500, clamp(2.75rem, 6.4vw, 5.25rem), 1.02, -0.035em): the hero h1 only. Page heads use clamp(2.5rem, 5.5vw, 4.25rem) at 1.04.
- **Headline** (500, clamp(2rem, 4vw, 3rem), 1.08, -0.03em): section h2. The closing h2 runs to 3.25rem, and the pricing figure (`.price b`) is 3rem.
- **Title** (500, 1.375rem, 1.25, -0.015em): step h3. Auth h1 is 2rem at 1.1, -0.025em.
- **Body** (400, 1rem, 1.6): Ink Soft by default. The lede is clamp(1.0625rem, 1.4vw, 1.1875rem) at 1.55, with a 32em measure. Section intros are 1.0625rem with a 36em measure. FAQ answers have a 64ch measure.
- **Label** (500, 14px, 1): buttons, nav, field labels. Small text is 13px and the hint corner is 12px.
- **Mono** (400, 14px in the command bar, 13px at 1.7 in terminals, 22px in code inputs).

**The Dim Half Rule.** A two-part headline sets its second clause in Ink Muted (`.dim`), for example "Your agents forget. Trace remembers." This is the only headline emphasis device.

**The Tabular Figures Rule.** Every price, token count and table value uses `font-variant-numeric: tabular-nums`.

## Layout

- Container `.wrap`: min(100% - 2 × gutter, 1120px), with a gutter of clamp(20px, 4vw, 40px).
- Sections open with `--section` (clamp(96px, 13vw, 168px)) of top padding. The section head is max 760px, with clamp(40px, 5vw, 64px) below it.
- The hero is full-bleed at min-height 100svh, and its text column is max 860px. On mobile, the content anchors to the bottom.
- Steps use a 5fr / 7fr grid (prose left, terminal right) and collapse to one column at 860px.
- Plans use 3 columns and become a single 480px column at 900px. Auth pages split into 2 columns and drop the canvas side at 900px.
- The nav is 64px tall and fixed. Its links hide at 760px.
- Lists are separated by hairlines (steps, node types, FAQ, compare table), not boxed.

## Elevation & Depth

The system is flat, with tonal layering: Field Black, then Panel, then Panel Raised. Separation comes from 1px hairlines. There are no drop shadows and no glow.

**Ring vocabulary** (zero-blur spread rings only):
- `0 0 0 3px rgba(255,255,255,.12)`: input focus halo.
- `0 0 0 3px rgba(239,68,68,.22)`: invalid input focus.
- `0 0 0 1px rgba(255,255,255,.16)`: node-type dot edge. The safeguard dot uses `0 0 0 3px rgba(239,68,68,.25)`.
- `inset 0 0 0 1px #3a3a3a`: pressed billing toggle.

**Translucency** has two uses:
- The scrolled nav: rgba(0,0,0,.72) with blur(16px) saturate(140%). It becomes solid black under prefers-reduced-transparency.
- The hero command bar: rgba(11,11,11,.86) over the canvas.

**The Black Scrim Rule.** The only gradients are black-to-transparent scrims that keep text legible over the canvas (`.hero::before`) and mask fades on overflowing code at mobile widths. There are no colour gradients.

## Shapes

- 8px (`--r`): command bars, terminals, inputs, choices, notices, toast.
- 12px (`--r-lg`): plan cards and the token figure.
- 6px: Copy buttons.
- 999px pills: buttons, tags, the billing toggle.
- 3px: token bars.
- Circles: graph nodes, radio dots, checklist counters.
- Focus rings are 2px solid white with a 3px offset and a 4px radius.
- Icons are inline SVG with a 1.4 stroke and round caps. The arrow is `M3 8h10M9 4l4 4-4 4` at 14px.

## Components

**Buttons.** Pills, quiet until pressed.
- Ghost: transparent, with a #3a3a3a border and Ink text. On hover the background turns Hover Wash and the border #4a4a4a.
- Solid: white background, black text. On hover it turns #e5e5e5.
- Sizes: sm 32px (13px text), default 40px, lg 46px (15px text), `block` for full width.
- Active scales to .97. Disabled sits at .45 opacity.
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
- Typed nodes drift and link: up to 96 nodes in the hero, 46 in the quiet auth panel at half opacity.
- Near the pointer (fine pointers only), nodes brighten and show a mono label of the form "type · agent".
- Safeguards get a red ring and red edges.

**Node-type list.** A two-column, hairline-ruled list of 56px rows. Each row is a 10px colour dot and a 15px mono name. The safeguard row is set in Danger Ink.

**Plan card.** A 12px Panel card with 28px padding.
- The name row can carry a tag.
- The price is 3rem Display.
- The feature list is hairline-topped, with CSS-drawn check marks.
- The button is pinned to the bottom.
- Pro uses a white border on #0e0e0e.
- The billing toggle is a pill group. The annual option is display-only and reveals "Annual billing coming soon. Pro is monthly for now."

**Inputs.** 46px, 8px radius, Panel background, #3a3a3a border. Focus gives a white border plus the 12% white ring. Invalid gives a red border, with the error in 13px Danger Ink. Code inputs are six 56px cells in 22px mono.

**Choice (radio card).** A 16px-padded card with an 18px ring radio and a white 8px dot that scales in. When checked, the border turns white.

**Tag.** A 24px pill with a #3a3a3a border and 12px/500 Ink text. It is used only for "Measured example" and "Recommended".

**FAQ.** Native `details` rows separated by hairlines. The 1.0625rem/500 summary carries a CSS plus sign that rotates to a minus.

**Notice, toast, progress.**
- Notice: a Panel row with an SVG icon. The error variant has a red 50% border.
- Toast: bottom-centred #0e0e0e.
- Progress: 2px segments that turn white when done.

### Motion
- Easing: `--ease` cubic-bezier(.16, 1, .3, 1).
- Micro-interactions take .12 to .2s.
- Hero arrival is one staggered rise: .9s, translateY 10px plus a 4px blur, 80ms steps.
- The canvas fades in over 1.6s.
- The 150,000 bar draws over 1.6s when it enters view. The 7,000 bar takes .8s after a .3s delay.
- Auth steps slide 14px over .45s.

**The Still Frame Rule.** Under prefers-reduced-motion:
- The graph draws one still frame with no pointer tracking.
- The entrance, bar draw and smooth scroll are off.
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
- **Do** change node-type colours in `app/src/graph.rs`, `site/assets/graph.js` and the `site/index.html` type list together.
- **Do** keep annual pricing display-only until billing supports it.

### Don't:
- **Don't** use emojis anywhere.
- **Don't** use purple gradients, or any colour gradient. Black scrims over the canvas are the only gradients.
- **Don't** add testimonials, customer logos or invented metrics.
- **Don't** use red (#ef4444) for anything but safeguards, errors and danger.
- **Don't** add drop shadows or glow. Depth is panels and 1px hairlines, plus the spread rings listed above.
- **Don't** put eyebrow or kicker labels above headings, and don't use the tag pill as a section label.
- **Don't** use Unicode arrows (→, ←) in UI or copy.
- **Don't** use node-type colours on interface chrome.
