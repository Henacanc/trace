# Coverage gate — worker-9 (cluster logic-correctness-1)

| Pass prefix | Bug class                 | Outcome |
|-------------|---------------------------|---------|
| ORDEQHASH   | ord-eq-hash               | cleared (no hand `impl Ord/PartialOrd/Eq/PartialEq/Hash … for`; only derived impls on fieldless enums `NodeType`/`Status` and `AppView` in app/src) |
| FLOATEDGE   | float-edge                | cleared (all `f32` math is GUI render/sim; `as u8`/`as usize` casts are color alpha/grid columns with constant-bounded `clamp`; no float drives length/index/auth; loaded `view.json` zoom only affects rendering) |
| STRCMP      | string-comparison         | cleared (`starts_with("/api/node/")` is intended route-prefix semantics; `starts_with("root_")`/`contains`/`to_lowercase` are display filters and keyword scoring; `claudes.contains` is exact Vec equality) |
| SERFIELDS   | serialize-struct-mismatch | cleared (no manual `serialize_struct`/`serialize_tuple`/`serialize_seq`/`serialize_map`; all serde impls are derived and format is JSON) |
