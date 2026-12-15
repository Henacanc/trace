# rust-review run summary

**Run ID:** 20261215T133556Z  
**Codebase:** Synapse workspace (src/ + app/src/)  
**Threat model:** BOTH  
**Severity filter:** all  
**Workers:** 14 total — all completed successfully

## Worker outcomes

| Worker | Cluster | Findings |
|--------|---------|----------|
| worker-1 | unsafe-boundary | 0 |
| worker-2 | panic-dos-1 | 8 |
| worker-3 | panic-dos-2 | 6 |
| worker-4 | recursion-dos-1 | 0 |
| worker-5 | recursion-dos-2 | 0 |
| worker-6 | recursion-dos-3 | 0 |
| worker-7 | error-handling-1 | 10 |
| worker-8 | error-handling-2 | 0 |
| worker-9 | logic-correctness-1 | 0 |
| worker-10 | logic-correctness-2 | 0 |
| worker-11 | static-hygiene | 4 |
| worker-12 | resource-handling | 0 |
| worker-13 | input-os-safety | 1 |
| worker-14 | info-disclosure | 0 |

**Total raw findings:** 29  
**Aborted:** 0  
**Partial:** 0
