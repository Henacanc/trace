# Coverage gate — worker-4 (cluster recursion-dos-1)

| Pass prefix | Bug class                             | Outcome |
|-------------|---------------------------------------|---------|
| RECURSEDES  | recursive-deserialize-stack-overflow  | cleared (all deserialize sites are `serde_json::from_str`/`from_value` with default 128-depth cap; no `disable_recursion_limit`, no `unbounded_depth` feature, no bincode/postcard/yaml/toml/ron/ciborium, no custom Deserialize/Visitor impls, no crate-local recursive types; only recursive target is `serde_json::Value` in app/src/graph.rs Node.detail and app/src/main.rs registry, both capped) |
