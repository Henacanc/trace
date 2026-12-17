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
  | `POST /billing/checkout` | `{ plan: "free" \| "pro" }` | `{ url }` for a hosted checkout, or `{}` for Free |

  Errors: any non-2xx with `{ "error": "message shown to the person" }`.
  Requests use `credentials: "include"`, so allow the site's origin with credentials (CORS).
  After checkout, send people back to `/signup/?step=done&plan=pro`, and email them their license key.
- **Ship the desktop app.** The pages present the app as part of every plan, but
  `.github/workflows/release.yml` builds only `trace` and `trace-mcp`, and the committed
  `install.sh` installs only those two. Build `trace-app` for both platforms and install it.
- **License keys (decided: pasted into Settings).** The pages tell Pro buyers to paste a key
  into the app under Settings → About → Plan. That field and the key check are not built yet;
  the app and `trace-mcp` read `plan` from `~/.trace/config.json`, which the key should set.
- **Team is "Coming soon".** Shown as a row under the plans and disabled in sign-up. Shared
  graphs are not built; graphs are local files.
- **Enterprise is by email** (hello@usetrace.dev, subject "Trace Enterprise"). The card promises
  invoicing, custom terms, help setting up and priority email support.
- **Legal pages.** Terms and a privacy policy are not written yet; link them from the sign-up
  form and footer once they exist.
- **Policies (confirmed):** monthly billing; cancel any time, effective at the end of the paid
  month; seats are people and agents are free; seats can change at any time.

## Content rules

- Every number and limit on these pages comes from the code (`app/src/add_project.rs`,
  `mcp/main.go`). Change them together.
- The hero demo and the app screenshot use a synthetic project (`acme-web`); no real graph.
- No testimonials or customer logos until there are real ones.
