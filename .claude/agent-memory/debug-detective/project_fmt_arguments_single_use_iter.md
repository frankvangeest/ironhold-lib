---
name: fmt-arguments-single-use-iter
description: sim_digest DebugIter (take-once iterator Debug) inside fmt::Arguments formatted twice (hash then sink) prints empty the second time
metadata:
  type: project
---

`fmt::Arguments` is `Copy`, so one `format_args!` value can be formatted twice (sim_digest `line()`: `hash(.., value)` then `format!("{name}={value}")` for the sink). Any argument whose `Debug`/`Display` has side effects (sim_digest's `DebugIter`, a `RefCell<Option<I>>` taken on first `fmt`) prints the full list on the first pass and nothing on the second. Found 2026-12-07 reviewing `feature/sim_digest_engine` (P2): hash had `ids=[..]`, verbose rows had `ids=` (registry, delayed, pending_spawns), so the D5 recorder (which compares sink rows) lost those three fields.

**Why:** "the same calls feed hash and text, so they can't drift" only holds if every formatted value is pure.
**How to apply:** when a digest/logging path formats the same Arguments into two writers, check every argument's fmt for interior mutability; prefer re-creatable iterators (`Fn() -> I`) over take-once wrappers. Test with a populated collection and assert the sink text contains it. See [[d5-harness-perturbation-blind-spots]].
