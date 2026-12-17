# usetrace.dev

Static site: landing page, pricing, sign-up and sign-in. No build step, no dependencies.
Same tokens as the desktop app (black, white, red; Inter).

```
index.html            landing page
pricing/index.html    plans, comparison, FAQ
signup/index.html     email → code → plan → install checklist
signin/index.html     email → code → signed in
llms.txt              the same information, for agents
assets/config.js      set authEndpoint here
assets/auth.js        sign-up / sign-in flows
assets/graph.js       the growing graph (hero demo, auth side panel)
assets/site.js        nav, scroll reveals, copy buttons, hero terminal
```

Preview locally: `python3 -m http.server -d site 8080`, then open http://localhost:8080.
Pages use root-relative paths, so serve `site/` as the web root.

## Before launch

- **Publish the installer.** Every page tells people to run
  `curl -fsSL https://usetrace.dev/install.sh | bash`. Copy the repo's `install.sh` to the
  site root at deploy time.
- **Connect accounts.** Until `authEndpoint` is set in `assets/config.js`, sign-up and sign-in run
  as a labelled preview: all screens work, nothing is sent, and a badge says so. The API needs:

  | Route | Body | Returns |
  |---|---|---|
  | `POST /auth/email/start` | `{ email, intent: "signup" \| "signin" }` | 2xx; emails a 6-digit code |
  | `POST /auth/email/verify` | `{ email, code }` | 2xx and a session cookie |
  | `GET  /auth/oauth/{github\|google}?intent=&return_to=` | | redirect to the provider, then back to `return_to` |
  | `POST /billing/checkout` | `{ plan: "free" \| "pro" \| "team", seats }` | `{ url }` for a hosted checkout, or `{}` for Free |

  Errors: any non-2xx with `{ "error": "message shown to the person" }`.
  Requests use `credentials: "include"`, so allow the site's origin with credentials (CORS).
  After checkout, send people back to `/signup/?step=done`.
- **Ship the desktop app.** The pages present the app as part of every plan, but
  `.github/workflows/release.yml` builds only `trace` and `trace-mcp`, and the committed
  `install.sh` installs only those two. Build `trace-app` for both platforms and install it.
- **Turn a purchase into a plan.** The app and `trace-mcp` read `plan` from
  `~/.trace/config.json`; nothing writes it yet. After checkout, a paid plan has to reach that
  file (e.g. a license key pasted into Settings, or a `trace login` command). Until then a buyer
  still sees Free.
- **Shared graphs (Team).** Sold as the Team feature; not built yet. Graphs are local files.
- **Legal pages.** Terms and a privacy policy are not written yet; link them from the sign-up
  form and footer once they exist.
- **Policies the pricing page states** (check they match what you'll actually do): monthly
  billing only; cancel any time, effective at the end of the paid month; a Team seat is a person
  and agents don't need seats; Team includes priority email support.

## Content rules

- Every number and limit on these pages comes from the code (`app/src/add_project.rs`,
  `mcp/main.go`). Change them together.
- The hero demo and the app screenshot use a synthetic project (`acme-web`); no real graph.
- No testimonials or customer logos until there are real ones.
