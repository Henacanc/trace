# Coverage gate — worker-2 (cluster panic-dos-1)

| Pass prefix | Bug class           | Outcome                                                                 |
|-------------|---------------------|-------------------------------------------------------------------------|
| RESEXHAUST  | resource-exhaustion | filed: RESEXHAUST-001, RESEXHAUST-002, RESEXHAUST-003                   |
| UNWRAP      | unwrap-on-untrusted | filed: UNWRAP-001                                                       |
| ARITHOFL    | arithmetic-overflow | filed: ARITHOFL-001, ARITHOFL-002, ARITHOFL-003, ARITHOFL-004           |
| ASSERTREACH | assertion-reachable | cleared (all `assert!`/`assert_eq!` sites are in `#[cfg(test)]` modules in sim.rs/graph.rs; no `panic!`/`todo!`/`unreachable!`/`unimplemented!` in non-test code; egui `*_multiply` factors are bounded to [0,1]) |
