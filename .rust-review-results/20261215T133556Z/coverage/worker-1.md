# Coverage gate — worker-1 (cluster unsafe-boundary)

| Pass prefix | Bug class | Outcome |
|-------------|-----------|---------|
| URAPI | unsafe-reaching-api | cleared (zero `unsafe {`/`unsafe fn`/`unsafe impl` in any .rs file, incl. ignored dirs; empty URAPI set) |
| TRANS | transmute-misuse | cleared (no `transmute`/`transmute_copy` sites) |
| RAWPTR | raw-pointer-arith | cleared (no `*mut`/`*const` types, `as_ptr`/`from_raw`, `ptr::` ops; `.add(`-style hits are egui/Vec2 safe methods, no raw pointers) |
| PTRCAST | pointer-cast | cleared (no `as *const/*mut` casts; 2 `as usize` hits are float/int numeric casts, no pointers) |
| REPRC | repr-c-layout | cleared (no `#[repr(...)]` attributes and no unsafe boundary/FFI) |
| ENUMUB | enum-discriminant | cleared (7 enums, all serde/clap-constructed safely; no transmute/ptr reads; `Option<&CardSnapshot>` only safe references) |
| SAFETYDOC | safety-doc | cleared (no unsafe blocks or unsafe fns requiring `// SAFETY:` docs) |
| DEBUGSAFETY | debug-assert-safety | cleared (no `debug_assert*!` usage and no unsafe blocks) |
