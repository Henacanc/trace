# Coverage gate — worker-6 (cluster recursion-dos-3)

| Pass prefix | Bug class                     | Outcome |
|-------------|-------------------------------|---------|
| RECURSEDROP | recursive-drop-stack-overflow | cleared (no crate-local recursive types — no `Box<Self>`/`Vec<Self>`/self-referential maps in src/ or app/src/; only recursive type is `serde_json::Value` (app `Node.detail`, projects.json), always produced by `serde_json::from_str` with the default 128-depth limit (no `unbounded_depth` feature) or shallow `json!` literals, so drop depth is bounded; no `impl Drop` needed) |
