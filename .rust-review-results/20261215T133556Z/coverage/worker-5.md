# Coverage gate — worker-5 (cluster recursion-dos-2)

| Pass prefix | Bug class                       | Outcome |
|-------------|---------------------------------|---------|
| RECURSEFMT  | recursive-format-stack-overflow | cleared (only recursive type is `serde_json::Value` in `app/src/graph.rs` `Node.detail`; all producers are default-limited `serde_json::from_str` (128-deep cap, no `disable_recursion_limit`/bincode/postcard) or flat `json!` objects in `agent_meta_detail`; `to_string_pretty` sinks at `app/src/graph.rs:141` and `app/src/panel.rs:952` cannot reach overflow depth; CLI `Node.detail` is `String`) |
