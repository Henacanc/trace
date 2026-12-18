# usetrace.dev

Static site: landing page, pricing, sign-up and sign-in. No build step, no dependencies.
Same palette as the desktop app: black, white as the one accent, red only for safeguards and errors, and the app's node-type colours in the graph. Inter for text, JetBrains Mono for code only (both self-hosted, Latin subsets, in `assets/fonts/`).

```
index.html            landing page
pricing/index.html    plans, comparison, FAQ
signup/index.html     email → code → plan → install checklist
signin/index.html     email → code → signed in
admin/                admin panel (not linked from the site; see below)
llms.txt              the same information, for agents
assets/config.js      set authEndpoint here
assets/auth.js        sign-up / sign-in flows
assets/graph.js       TraceField: the drifting node graph behind the hero and the auth side panel
assets/site.js        nav, copy buttons, toast, token bars, billing toggle
```

Preview locally: `python3 -m http.server -d site 8080`, then open http://localhost:8080.
Pages use root-relative paths, so serve `site/` as the web root.

## Admin panel

`/admin/` is a separate page for the owner: dashboard, users (search, change plan, revoke a
license), licenses and sign-up stats. Plain HTML, CSS and JS calling the server's `/admin/*`
routes; it loads `assets/config.js` but none of the site's CSS or JS.

- It needs `authEndpoint` set, and it signs in with the server's `ADMIN_SECRET`, sent as the
  `X-Admin-Secret` header. The secret is kept in `sessionStorage`: that tab only, gone when the
  tab closes. Any 401 signs the panel out.
- It is not linked from anywhere and carries `noindex`. Its own CSP allows no inline script;
  every value from the API is written as text, never as HTML, since emails are typed by
  strangers and this page holds the secret.
- Full license keys are never listed; the API returns only the last six characters, and revoking
  goes by license id.
- Setting a plan to Pro or Enterprise for someone with no live key creates one and emails it. If
  they have a Stripe subscription, its next event sets the plan again; the panel says so.
- The admin API allows 60 requests a minute per IP. Search waits for a pause in typing.
- Host it on the site's origin (it must match the server's `SITE_ORIGIN` for CORS), and ideally
  put it behind the host's own access control too.

## Before launch

- **Publish the installer.** Every page tells people to run
  `curl -fsSL https://usetrace.dev/install.sh | bash`. Copy the repo's `install.sh` to the
  site root at deploy time.
- **Connect accounts.** Until `authEndpoint` is set in `assets/config.js`, sign-up and sign-in run
  as a labelled preview: all screens work, nothing is sent, and a badge says so. Point it at the
  Go server in `server/` (see `server/README.md`). The site calls:

  | Route | Body | Returns |
  |---|---|---|
  | `POST /auth/signup` | `{ email, intent: "signup" \| "signin" }` | `{ ok }`; emails a 6-digit code |
  | `POST /auth/verify` | `{ email, code }` | `{ user, new_user }` and an HttpOnly session cookie |
  | `POST /billing/checkout` | `{ plan: "free" \| "pro" }` | `{ url }` for Stripe Checkout, or `{}` for Free |

  Errors: any non-2xx with `{ "error": "message shown to the person" }`.
  Host the API on the same site as the pages (e.g. `api.usetrace.dev` next to `usetrace.dev`):
  the session cookie is `SameSite=Strict`, so a different domain would never receive it.
  Set the server's `SITE_ORIGIN` to the pages' exact origin for CORS.
- **Content-Security-Policy.** Every page carries a CSP `<meta>` tag: scripts and styles only
  from the site (plus the hash of the one-line inline script), API calls only to `'self'` and
  `https://api.usetrace.dev`. If `authEndpoint` points anywhere else, change `connect-src` in
  all four pages to match, or sign-in is blocked. Editing that inline script changes its hash.
  A `<meta>` CSP can't stop framing; have the host send these headers on every page:
  `Content-Security-Policy: frame-ancestors 'none'`, `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: strict-origin-when-cross-origin`,
  `Strict-Transport-Security: max-age=63072000; includeSubDomains`.
  GitHub and Google sign-in are hidden (`hidden` on `.oauth` and `.divider`) until the server
  has OAuth; `assets/auth.js` still has the redirect code for `/auth/oauth/{provider}`.
- **Ship the desktop app.** The pages present the app as part of every plan, but
  `.github/workflows/release.yml` builds only `trace` and `trace-mcp`, and the committed
  `install.sh` installs only those two. Build `trace-app` for both platforms and install it.
- **Pro in the app: sign in.** The app's Settings → About has a sign-in (email → code, the
  same `/auth/signup` and `/auth/verify` as the site). The server's token carries the plan,
  which the app writes to `plan` in `~/.trace/config.json` (read by `trace-mcp` too). The
  purchase email says to sign in; it still includes a license key for later CLI use.
- **Team is "Coming soon".** Shown as a row under the plans and disabled in sign-up. Shared
  graphs are not built; graphs are local files.
- **Enterprise is by email** (hello@usetrace.dev, subject "Trace Enterprise"). The column says
  only "Built for teams with custom needs." and the address: no price and no feature list, since
  team graphs, SSO and the like aren't built. The compare table lists them for Enterprise as "Soon".
- **Plan limits the code enforces.** `trace context` returns 10 nodes on Free and 25 on Pro and
  Enterprise (5 hot + 5 or 20 warm), from `plan` in `~/.trace/config.json`. PNG export and the
  skills marketplace are marked "soon" until they exist; gate PNG export to Pro when it ships.
- **Free is a real plan, not a demo.** Its card lists what it has, with no crossed-out gaps; Pro
  opens with "Everything in Free, plus". "Priority on new features" is the owner's promise, not a
  built mechanism.
- **Legal pages.** Terms and a privacy policy are not written yet; link them from the sign-up
  form and footer once they exist.
- **Annual billing is display-only.** The Monthly/Annual toggle shows $7.20/mo ($86.40/yr, 20% off),
  but with Annual selected, Get Pro shows "Annual billing coming soon" and stays on the page.
  Add the yearly Stripe price, then make `[data-paid]` links carry the period.
- **Policies (confirmed):** monthly billing; cancel any time, effective at the end of the paid
  month; seats are people and agents are free; seats can change at any time.

## Content rules

- Every number and limit on these pages comes from the code (`app/src/add_project.rs`,
  `mcp/main.go`). Change them together.
- The hero graph is decorative: random nodes in the app's type colours, labelled only by type and
  agent role. The terminal examples use a synthetic project (`acme-web`) with real CLI output.
- The 7,000 vs 150,000 token comparison is one measured session on our own repo and stays
  labelled "Measured example". Don't round it up or drop the label.
- Motion: the hero entrance, the token bars and the graph all stop under
  `prefers-reduced-motion` (the graph draws one still frame).
- No testimonials or customer logos until there are real ones.
