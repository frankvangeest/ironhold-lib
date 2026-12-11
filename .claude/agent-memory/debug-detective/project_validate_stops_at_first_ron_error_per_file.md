---
name: validate-stops-at-first-ron-error-per-file
description: ironhold validate parses each RON file with the same ron deserializer as the runtime, so it reports only the FIRST parse error per file; it cannot "list every" stale field in prefabs.ron
metadata:
  type: project
---

`validate.rs::parse_file` calls `ron_from_str::<T>` once per file and pushes one error string; a `deny_unknown_fields`
failure aborts the whole `PrefabCatalog` parse at the first offending prefab. There is no raw-text pre-scan. So any hint
or doc that says "run ironhold validate to list every prefab that still has X" is false when X is a parse-level error.

Observed at S1b-2 review (2026-12-11): the `SplitPartyMovedToScene` hint text in `load_failure.rs` and
docs/20_data_formats.md "Removed: split/party on the player prefab" both claim validate lists them all.

**Why:** schema removals now go through `deny_unknown_fields` + a hint; the multi-occurrence migration story depends on it.
**How to apply:** when a migration hint promises a full list, check for a tolerant pre-scan (e.g. parse into
`ron::Value` and walk it) or reword to "fix and re-run until clean".
