# Coverage gate — worker-10 (cluster logic-correctness-2)

| Pass prefix | Bug class               | Outcome |
|-------------|-------------------------|---------|
| NONDET      | nondeterminism          | cleared (`HashMap`/`HashSet` seed: all ranked outputs in src/main.rs sort with id tie-break; remaining hash-order sites — graph.json serialization order, status by_type JSON, GUI layout/ensure_root_nodes connects order — are local/cosmetic with no hash/signature/consensus consumer) |
| KEYMUT      | collection-key-mutation | cleared (no `peek_mut`/`BinaryHeap`/`Cell`/`RefCell` in workspace; map/set keys are `String`/`&str`/fieldless enums with no interior mutability) |
