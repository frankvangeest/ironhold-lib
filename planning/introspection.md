# Introspection

Reflection questions for this repo: the code, tools and AI setup in it.
Run them after a big release (e.g. after an `integration` to `main` promotion) to find
optimisations and realign the repo with its goals.

Last run: _never_ (record as `<commit hash>, <YYYY-MM-DD>`)

## How to use

- **Who:** a human, Claude, or agents. Fan questions out to the fitting agent where useful
  (e.g. system-architect, alignment-reviewer, wasm-perf-reviewer, game-world-designer).
- **Where answers go:** never in this file. Write findings to a dated note,
  `planning/introspections/YYYY-MM.md` (date, commit hash, answers, links to backlog items).
  Turn real findings into items in `planning/backlog.md` or `claude_suggestions.md`.
- **Goals to check against:** `docs/00_overview.md` and `docs/dev/50_roadmap_and_milestones.md`.
- **Adding a question:** anyone (human or agent) may add one. One line, under the best-fitting
  heading, ideally with a "how to check" hint and a tag `(added YYYY-MM-DD, human|agent)`.
  Make it answerable with a concrete check, not an opinion.
- **Pruning:** merge duplicates. Retire a question once it is covered by a scripted check
  or has been answered "fine" twice in a row.

## AI setup

- Are there stale memories? (`.claude/agent-memory`, `.opencode/memory-inbox/`: promoted, pruned or empty?)
- Do `CLAUDE.md` files, docs/dev pages and agent definitions (`.claude/agents`, `.opencode`) still agree with each other, the code and the current workflow? Is any `CLAUDE.md` too large?
- Are the `asset_requests.md` and `world_design.md` handoffs current (statuses moved to Requested / In Progress / Done)?

## Tools

- Are the tools up to date and free of gaps? Check `tools/`, the cached `tools/bin/ironhold` versus current source, the `ironhold` CLI and `test_web.py`.
- Does the release workflow record WASM size and other baselines automatically, or only by hand?

## Core

- Is the project still aligned with its goals (see the docs linked above)?
- Are there major architectural issues or instability problems to tackle? What are the greatest, and how big are they? (Check bugs and `STATUS.md`.)
- How cleanly does the design separate intent, execution and result (Message → Interpreter → Action → Executor)?
  - Does any capability push directly to `ActionQueue`, bypassing the interpreters, or emit an action with no `intent.*` trigger hook?
  - Is the `ActionQueue` still strictly FIFO, and are the queue and event buffers bounded in long sessions?
- Is everything still deterministic, for online multiplayer and replay? Check `two_app_determinism_tests`, `determinism_lint` and the FixedUpdate rules, and that every new system is covered.
- Does `ironhold_core` still compile cleanly for wasm32 and native, with no platform-specific code leaked in?
- Is any game behaviour, constant or asset path hardcoded in Rust that belongs in RON or `LoadedAssetCatalog`? Which values only have hardcoded defaults and should be configurable in RON?
- Were there schema-breaking changes this release? Are all projects in `assets/projects/` migrated, and is the migration documented for designers?
- Library updates: are there new versions, and are any blockers lifted (e.g. a new rapier release for the current bevy)? Which dependencies are blocking us?
- Performance:
  - What is the release `.wasm` size against the 50 MB optimum for performance, the 95 MB warning and the 100 MB GitHub Pages limit? Which dependencies or assets grew it most?
  - What is the runtime memory footprint (compiled module, wasm linear memory peak, decoded assets, GPU resources) on a real phone and on desktop, and does it grow over a long session? Compare with `docs/dev/wasm_best_practices.md` section 5. (Brotli only reduces transfer, not RAM.)
  - Did frame time, first-frame time or memory growth regress in the heaviest demo projects (WebGL2 and WebGPU)? Do any systems allocate per frame?
  - Does any code assume threads, blocking I/O or compute shaders that break on WebGL2 or single-threaded WASM?
- Ease of use:
  - Designers: given only `assets/` and the web build URL, can a new designer make a small change and see it within 15 minutes? Where did they get stuck? Do `validate` errors name the file, field and a fix? Do we need more feature examples?
  - AI: can an agent build a small game from the docs alone? Do we need more reference or training data?
  - Which RON fields have confusing names, unclear units or silent footguns?

## Tests

- Which gaps do our tests have? Is every new Action variant, schema field and capability covered by an integration test and an example project?
- Do all example projects pass `validate --strict` with no orphan keys? Is each registered in `test_web.py`, `validate_projects.rs` and `index.html`?
- Do the `ron_lint` and `ron_validation` rules still catch real authoring mistakes?
- Which hot paths have no benchmark or budget? Is there a recorded performance baseline (size, frame time, load time) per release?
- Does `test_web.py` cover more than Chromium?

## Features / Design

- Which missing features would block certain game types? How good is the coverage across 3D game genres, and how flexible is the core for them?
- Can a designer build a new project from scratch with zero Rust changes? (Pick one recent feature and try it.)
- Can a designer set the tone of a zone in RON (lighting, palette, ambient audio, particles, weather, time of day)? What is missing?
- Can NPC behaviour, dialogue and interaction flows be authored without engine changes?
- Does each major feature have one minimal, commented example project matching the docs? Do the examples show varied themes and moods?
- Does every Action variant and schema field appear in `ironhold query actions` and `docs/20_data_formats.md`? Which schema types lack a RON usage doc comment?
- Which new RON fields drive per-frame processing, and are they cheap at scale?
- Are there redesign candidates deferred under the 0.x priority rule that should now be promoted to the backlog?
- Does the web build feel acceptable on low-end and mobile devices?

## Other

- Are done items in the backlog in the done section? (`CLAUDE.md` step 10 enforces this; consider a script.)
- Are dependencies between backlog items clear? Are there gaps in the backlog?
- Is `planning/` hygiene intact: stale Active items, `features/` files that belong in `done/`, `claude_suggestions.md` entries awaiting triage?
