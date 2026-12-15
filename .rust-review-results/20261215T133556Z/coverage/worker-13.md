# Coverage gate — worker-13 (cluster input-os-safety)

| Pass prefix | Bug class            | Outcome                                      |
|-------------|----------------------|----------------------------------------------|
| PATHJOIN    | path-traversal-join  | cleared (no join/push with non-literal component; tainted paths enter via PathBuf::from only; HTTP node id never reaches a path) |
| TOCTOU      | toctou               | filed: TOCTOU-001                            |
