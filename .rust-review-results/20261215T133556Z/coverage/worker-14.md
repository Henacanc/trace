# Coverage gate — worker-14 (cluster info-disclosure)

| Pass prefix | Bug class         | Outcome                                                                                                   |
|-------------|-------------------|-----------------------------------------------------------------------------------------------------------|
| PTREXPOSE   | pointer-exposure  | cleared (no `{:p}`/`.addr()`/`expose_provenance`/pointer casts; 2 `as usize` hits are numeric f32/u32 casts) |
