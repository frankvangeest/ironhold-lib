# Planning folder

Everything about what to build, fix, or investigate lives here. Nothing work-related goes in `docs/`.

## Folder layout

```
planning/
  backlog.md               ← canonical priority queue (features + bugs)
  claude_suggestions.md    ← Claude's observed improvement candidates for Frank to review
  features/                ← design specs for non-trivial features
    _template.md
    {name}.md
    done/                  ← shipped feature specs (moved here when status → Done)
      {name}.md
  investigations/          ← debug journals for bugs that need investigation before fixing
    {name}.md
  introspection.md         ← post-release reflection questions (stable list; humans and agents may add)
  introspections/          ← dated answers per run: YYYY-MM.md (date, commit hash, findings, backlog links)
```

---

## backlog.md — the single source of truth

Items flow: **Icebox → Queued → Active → Done**

- Move to **Active** when work starts; to **Done** when merged.
- Do not duplicate items into GitHub issues or anywhere else.
- Sections: `Active`, `Queued` (milestones + icebox), `Bugs`.

### Adding a bug

One line in the `## Bugs` section is enough for most bugs:

```
- [ ] **short title** _(found at `<hash>` <YYYY-MM-DD>)_ — what goes wrong; Reproduce: exact project + exact steps to trigger it; suspected cause, candidate fix.
```

**Reproduction steps are mandatory.** A bug without repro steps cannot be verified as fixed and may be re-introduced silently. Always include: which project to open, what sequence of actions triggers the bug, and what the wrong vs. expected outcome is.

**The `found at` commit hash is also mandatory** — run `git rev-parse --short HEAD` when you log the bug, same convention as a feature file's `Planned at:`. This lets whoever picks up the fix later run `git log --oneline <hash>..HEAD -- <affected paths>` to see everything that's changed in the affected area since the bug was reported, before assuming the original repro/root-cause still holds (see "Code change workflow" step 1 in the root `CLAUDE.md`).

If the bug needs investigation before it can be fixed, add the backlog entry _and_ create an investigation file:

```
- [ ] **short title** — see `planning/investigations/{name}.md`.
```

---

## features/ — design specs

Create `planning/features/{name}.md` (copy `_template.md`) when a feature needs design discussion before coding: new schema fields, new event/action types, cross-capability changes, or anything where the approach is unclear. Skip the file for simple, self-contained additions.

When a feature is shipped (merged and working), move its file from `planning/features/` into `planning/features/done/`. Leave the backlog entry marked Done — the file move is the long-term archive.

**Multi-phase features (a `## Phases` table with v1/v2/... or Stage 1/2/...) only move to `features/done/` once every phase in the table ships — not after the first one.** While phases remain Queued, the file stays in `planning/features/` and its `_Status:` line reads `In Progress (v1 Done, v2 Queued)` (or the Stage-N equivalent) rather than `Done`. Update the `## Phases` table row for the just-shipped phase (`Status: Done`, `Completed: <hash> (<date>)`) and the matching backlog entry (mark that phase's bullet `[x]` with the hash) without touching the file's location or top-level status until the last phase lands. See `planning/features/done/player_nameplate_visibility.md` (moved only at v2, its final phase) for the precedent.

Always fill in the `Planned at` metadata at the top of a new feature file:

```
Planned at: <short commit hash> (<YYYY-MM-DD>)
```

Run `git rev-parse --short HEAD` to get the hash. This creates a stable reference — use `git log <hash>..HEAD` later to see what changed between design and implementation.

⚠️ **Hash citations are guaranteed accurate only as of the current `integration`/`main` tip.** A
`git filter-repo` history purge on 2026-09-03 (to remove old `pkg/` WASM build blobs bloating
`.git`) rewrote the hash of essentially every commit in the project's history — every citation at
the tip was remapped to match afterward (see commit `8e38d13`), but that remap only touched the
*current* working tree, not the file contents frozen inside every historical commit snapshot. If
you check out any commit before `8e38d13`, the `.md` files there still contain whatever hash
citations were written at that point in the *original*, pre-purge history — these are now orphaned
and will not resolve against the current repo. Always resolve citations from the current tip
(`git log <hash>..HEAD`), never from inside an old checkout.

If you do need to look up a pre-purge hash (e.g. a citation found inside an old checkout, or in an
external reference like a chat log or PR comment written before 2026-09-03), the full pre-purge
history — original hashes intact — is preserved at
`https://github.com/frankvangeest/ironhold-lib-backup-20260903-pre-history-purge.git`.

**Going forward (as of 2026-09-07): this class of problem is prevented at the source, not just
documented after the fact.** The root `CLAUDE.md`'s Code change workflow (step 14) now requires
every `pkg/` commit on `integration` to be its own isolated commit, never combined with any code,
docs, or planning change — and no planning markdown may ever cite a `pkg/` commit's hash, only the
nearest code/docs-only commit. Since a `pkg/`-only commit by construction can no longer contain the
`.md` edit that would cite it, a future cleanup of stale `pkg/` build commits (squash, rebase, or
another `filter-repo` purge) should never again require remapping citations across the whole repo
the way the 2026-09-03 purge above did.

---

## investigations/ — debug journals

Create `planning/investigations/{name}.md` for bugs that require exploration before a fix is clear: reproducing the issue, reading relevant code, forming hypotheses, logging findings.

Use free-form markdown. Useful sections: **Symptoms**, **Files read**, **Hypotheses**, **Findings**, **Root cause**, **Next steps**.

Keep the matching backlog entry as the authoritative status marker — the investigation file is the detail behind it.

---

## claude_suggestions.md — improvement candidates

While implementing features, if you notice something worth revisiting later — a pattern that could be improved, a latent bug, a follow-up optimisation — add a brief entry here. Only add things with a concrete technical basis observed during the current work, not general speculation.

Format:

```
- **Title** _(observed at `<hash>` <YYYY-MM-DD>)_
  What (one sentence) + Why (one sentence, concrete basis).
```

Frank reviews these periodically and promotes good ones to the backlog.
