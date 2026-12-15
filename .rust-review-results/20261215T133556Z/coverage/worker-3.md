# Coverage gate — worker-3 (cluster panic-dos-2)

| Pass prefix  | Bug class            | Outcome                                                                 |
|--------------|----------------------|-------------------------------------------------------------------------|
| OOBIDX       | out-of-bounds-index  | filed: OOBIDX-001, OOBIDX-002                                           |
| STRSLICE     | str-slice-boundary   | filed: STRSLICE-001, STRSLICE-002, STRSLICE-003, STRSLICE-004           |
| REFCELLPANIC | refcell-borrow-panic | cleared (no `RefCell`/`Rc`/`Cell`/`borrow_mut`/`try_borrow` in workspace) |
