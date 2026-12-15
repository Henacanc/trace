# Coverage gate — worker-8 (cluster error-handling-2)

| Pass prefix | Bug class            | Outcome                                                                                                   |
|-------------|----------------------|-----------------------------------------------------------------------------------------------------------|
| BUFFLUSH    | bufwriter-unflushed  | cleared (no `BufWriter`/`LineWriter`/encoder/`into_inner` in src/ or app/src/; all file writes use unbuffered `fs::write`) |
