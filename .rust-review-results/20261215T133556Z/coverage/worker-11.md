# Coverage gate — worker-11 (cluster static-hygiene)

| Pass prefix | Bug class         | Outcome                                                                                  |
|-------------|-------------------|------------------------------------------------------------------------------------------|
| CARGOLINT   | cargo-lint-config | filed: CARGOLINT-001, CARGOLINT-002                                                      |
| MSRV        | msrv-mismatch     | filed: MSRV-001, MSRV-002                                                                |
| DEPRECAPI   | deprecated-api    | cleared (no `mem::uninitialized`, `std/core::intrinsics::`, or `feature(core_intrinsics)` in src/ or app/src/) |
