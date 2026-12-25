# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Build & Run Commands

### Caching the ironhold_cli binary

`cargo run -p ironhold_cli --`/`cargo check -p ironhold_cli` rebuild the whole dependency tree
from scratch after any `cargo clean` (~10-25 min on this machine) even though `ironhold_cli`
itself changes rarely — on a disk-constrained machine that needs frequent `cargo clean`s (see
`CARGO_TARGET_DIR` notes below), this repeatedly triggered exactly the disk-exhaustion/thrashing
scenario those notes warn about (real incident, 2026-07-19: a `cargo run -p ironhold_cli --
query` took 18+ minutes and drove free space down to 3GB while other builds were also using the
shared target dir). Build a release binary once and cache it **outside** `target/` so it survives
`cargo clean`:

```bash
cargo build -p ironhold_cli --release
cp "$CARGO_TARGET_DIR/release/ironhold.exe" tools/bin/ironhold.exe   # Windows; drop .exe elsewhere
```

`tools/bin/` is gitignored — this is a local, machine-specific cache, never committed. **Only
re-run the two lines above when `ironhold_cli` or `ironhold_core` source actually changes**, not
after every `cargo clean` of the shared target dir (`cargo clean` doesn't touch `tools/bin/`, so
the cached binary is still valid immediately after one). Every command below uses the cached
binary directly — no `cargo` invocation, no rebuild, effectively instant:

```bash
tools/bin/ironhold validate <project_dir>              # parse & cross-check all RON files; exit 0=ok 1=errors 2=tool-error
tools/bin/ironhold validate --strict <project_dir>    # also report defined keys never referenced anywhere (orphan detection)
tools/bin/ironhold --json <command>                    # any command accepts --json for machine-readable output
```

`tools/bin/ironhold --help` lists the rest (`inspect`, `query`, `stats`, `watch`).

Still needed occasionally, and NOT replaced by the cached binary: `cargo check -p ironhold_cli`
(the mandatory schema-change gate, step 6 of the Code change workflow below — it must compile
against the current source, not a stale cached binary) and `cargo test -p ironhold_cli` (its own
test suite). Both rebuild from source deliberately.

```bash
# ⚠️ Before any cargo/wasm-pack command: verify CARGO_TARGET_DIR is actually set in THIS shell.
# `export` does not persist across separate tool invocations/shells, and this machine has no
# .cargo/config.toml or shell profile file to fall back on -- if the variable is empty, cargo
# silently creates a full local target/ (multi-GB) inside whichever directory you're in, instead
# of the shared one. A persistent Windows user env var was set via `setx` (2026-07-12), but
# already-running shells/sessions (including one still open from before that point) do NOT pick
# it up until restarted. Check first:
echo $CARGO_TARGET_DIR   # empty output -> prefix every command below with:
export CARGO_TARGET_DIR="/c/git/rust/ironhold-cargo-target-shared"

# Run all tests -- ⚠️ this machine chronically runs low on disk (single-digit GB free is common,
# see One-time machine setup below); a full parallel `--test '*'` build has already exhausted the
# disk more than once building 16 separate debug test binaries at once. Default to the
# one-file-at-a-time loop below rather than treating it as a last-resort fallback.
cargo test -p ironhold_core --test '*' -- --nocapture

# Preferred on this machine: compile/run one test file at a time, checking cargo's own exit code
# (not tail's -- piping through `tail` masks a real compile failure unless you check
# PIPESTATUS/pipefail, which is how a previous run kept "succeeding" through several disk-full
# compiler crashes before anyone noticed):
for t in fsm_tests entity_logic_tests scene_lifecycle_tests spawn_tests action_tests npc_tests \
         nameplate_tests ui_tests audio_tests stats_tests particle_tests ron_validation ron_lint \
         ui_panel_blocker assets_schema_version_regression local_coop_tests camera_modes_tests \
         gamepad_binding_tests player_slope_jump_tests prop_ground_veto_tests \
         corpse_loot_interact_tests wall_friction_tests same_frame_order_tests fixed_tick_timer_tests fixed_tick_infra_tests fixed_tick_control_tests fixed_tick_interpreter_tests scene_replace_tests two_app_determinism_tests sim_input_tests capture_layer_tests animation_seek_freeze_tests ui_scale_tests menu_focus_tests determinism_lint pause_tests pause_main_menu_tests schedule_order_tests first_person_tests cursor_capture_tests aim_target_tests backend_tests lobby_tests item_transaction_tests entity_order_tests sim_digest_tests; do
  echo "=== $t ==="
  cargo test -p ironhold_core --test "$t" | tail -15
  [ "${PIPESTATUS[0]}" -ne 0 ] && { echo "FAILED: $t"; break; }
  df -h /c/git 2>/dev/null | tail -1   # watch free space; stop and investigate if it's dropping fast
done

# If a single test binary alone still fails with an IO/no-space or compiler-panic error, cap
# build parallelism as a further fallback (single flag, keeps one command):
cargo test -p ironhold_core --test '*' --jobs 1

# ⚠️ The same disk risk applies to `cargo check|test|run -p ironhold_cli` -- not just the
# ironhold_core test loop above. Real incident (2026-07-16): the core test loop finished clean at
# 8GB free; `cargo test -p ironhold_cli` immediately after failed with "no space on device" at
# 3.2GB, and later in the same session `cargo run -p ironhold_cli -- validate ...` failed again at
# 2.4GB after other commands had quietly eaten the headroom a second time. Treat every one of these
# three CLI-crate invocations as its own disk checkpoint: run `df -h /c/git` immediately before
# each, and stop to investigate (don't just retry) if free space is under ~10GB -- a `cargo clean`
# may be needed even mid-feature; see the confirm-with-Frank guidance above.

# Run a single test file
cargo test -p ironhold_core --test fsm_tests
cargo test -p ironhold_core --test ron_validation

# Run a single test by name
cargo test -p ironhold_core --test ui_tests test_ui_button_to_load_scene_action

# Ironhold CLI tests (spawn the binary — no Bevy required)
cargo test -p ironhold_cli                              # run all CLI tests (smoke + cross-file)
cargo test -p ironhold_cli --test validate_projects     # smoke: validate each example project
cargo test -p ironhold_cli --test validate_cross_file   # cross-file: reference errors reported correctly

# Build for WASM — WebGPU backend (default; requires Chrome 113+ / Edge 113+)
wasm-pack build crates/ironhold_web --target web --out-dir ../../pkg --features webgpu

# Build for WASM — WebGL2 fallback (broader browser support, more GPU fallback warnings)
wasm-pack build crates/ironhold_web --target web --out-dir ../../pkg

# Serve WASM locally (no-cache, port 8000)
python serve.py

# Full browser test suite (builds WASM, starts server, runs headless Chromium)
python test_web.py

# Skip wasm-pack build and test against existing pkg/
python test_web.py --skip-build

# Overwrite stored screenshot baselines after intentional visual changes
python test_web.py --update-baselines

# Overwrite baseline for a single project (or 'pause_nav' for navigation steps)
python test_web.py --update-baseline quick_scene
python test_web.py --update-baseline pause_nav
```

## Architecture Overview

`ironhold_core` is the platform-agnostic game library (logic, rendering, physics, scene pipeline) and **must never contain platform-specific code**; `ironhold_native` and `ironhold_web` are thin runners that call `ironhold_core::start_app()`.

### Data-driven game loop

The engine uses a **Message → Interpreter → Action → Executor** pipeline:

1. Capabilities emit `UiEvent`, `GameEvent`, `InputActionMessage`, or `SceneEvent` events.
2. `fsm_interpreter_system` reads those events against the project's `logic/state_machine.ron` (global_on bindings, in-state bindings, transitions), and `entity_fsm_interpreter_system` does the same per-entity against a spawned entity's `.behavior.ron`, to produce `Action` values placed on the `ActionQueue` resource.
3. `action_executor_system` dispatches each `Action` (e.g., `LoadScene`, `Spawn`, `PlayAnimation`) to the appropriate capability systems.

This means game behavior can be authored entirely in RON without recompiling the engine.

### Project layout

Projects live in `assets/projects/{name}/`; create new ones with `/new-project <name>`.

Note: every project uses `logic/state_machine.ron` — there is no separate `rules.ron` format (removed; see `docs/20_data_formats.md`'s "Removed: rules.ron" callout for the migration mapping). A project with only `global_on` bindings and no `states`/`transitions` is exactly as valid as one with a full FSM — start flat, add states when you need modes. See the interpreter notes in `crates/ironhold_core/src/runtime/scene_manager/CLAUDE.md`.

## Tools

Python CLI tools live in `tools/` (run them from the repo root); each has its own `CLAUDE.md` with usage.

### Using OpenCode alongside Claude Code

This repo also runs under [OpenCode](https://opencode.ai), with a cheap paid driver (GLM 5.3 flash) and free subagents (paid `-deep` reviewers only on request), as a second
toolchain alongside Claude Code — see `.opencode/README.md` for setup and model routing, and
`planning/features/opencode_compatibility.md` for the full design. Two things worth knowing from
the Claude Code side:
- Any review OpenCode produces is **advisory only** — the mandatory review before merging a
  feature into `integration` (step 4/step 10 above) stays a Claude Code `/code-review`.
- OpenCode agents write anything they want remembered to `.opencode/memory-inbox/<agent>.md`
  rather than directly into `.claude/agent-memory/` — check that folder periodically (e.g. during
  a review cycle) and promote anything worth keeping by hand.

## Planning

All work items live in `planning/` (`planning/CLAUDE.md` has the full folder reference: backlog, bugs, feature files, `claude_suggestions.md`). Do not duplicate backlog items into GitHub issues or `docs/`. Fill in `Planned at: <hash> (<date>)` (`git rev-parse --short HEAD`) at the top of every feature file.

## Adding a new asset project

**Always use `/new-project <name>`** (`.claude/commands/new-project.md`) — never hand-copy the template or hand-register a project. It does every registration (`test_web.py` `PROJECTS`, `validate_projects.rs`, the README table, the `index.html` card) and the baseline screenshot. Baselines are captured with `python test_web.py --real-gpu` (visible WebGPU Chromium, port 8001) against the dev build; headless modes are the fallback only. Update only the baselines your change affected (`--project`/`--update-baseline <name>`), never a blanket `--update-baselines`. **Commit baseline PNGs (`screenshot_baselines/`) in their own commit, never combined with code, docs, RON or planning changes** — binary diffs are unreviewable and bury the real change, and an isolated commit can be reverted or re-captured without touching anything else. Check `git status` for stray new PNGs the suite auto-created for scenes you did not touch; don't commit those.

---

## Proactive Agent Reviews

Beyond the mandatory post-implementation reviews below, use specialized agents proactively whenever a question is complex enough that a second perspective would change the answer: design decisions before coding, architectural tradeoffs, feasibility investigations, or any time the right approach is genuinely unclear. The system-architect, alignment-reviewer, and ux-gamedesigner-reviewer are all available for pre-implementation consultation, not just post-change audits.

For bugs that are hard to reproduce, have an unclear root cause, or span multiple systems, invoke the **debug-detective** agent rather than investigating inline. Complex bugs benefit from systematic isolation — the agent works methodically through hypotheses without accumulating context debt in the main conversation.

After implementing any feature, capability, or schema change, always invoke these specialized agents — do not wait to be asked:

| Agent | When to invoke |
|---|---|
| **`alignment-reviewer`** | After any code change — verifies RON designer-reachability and no hardcoded behavior |
| **`system-architect`** | After any code change — verifies crate boundaries, WASM compatibility, and long-term maintainability |
| **`debug-detective`** | After any code change — general adversarial review for latent bugs/edge cases in the diff, not only known reproducible bugs |
| **`ux-gamedesigner-reviewer`** | *(conditional)* After any change to `assets/`, `docs/` (excluding `docs/dev/`; run `system-architect` on that folder only for architecture or workflow pages), or RON schema — verifies the designer experience is clear and documented |
| **`wasm-perf-reviewer`** | *(conditional)* For changes to runtime systems, rendering, the render/update hot path, asset-loading, per-frame work, new dependencies, or schema that drives per-frame processing — verifies no WASM frame-time or binary-size regressions |

`alignment-reviewer`, `system-architect`, and `debug-detective` run after every code change — launch all three **in parallel** (single message, multiple tool calls), alongside `ux-gamedesigner-reviewer`/`wasm-perf-reviewer` when their conditional triggers apply, and alongside the test suite (steps 4/11 in the Code change workflow below — reviews and tests are independent of each other). Skip the conditional two for pure RON/asset/doc tweaks. Use `/code-review` to run the full set for a consolidated pre-commit verdict on code changes, or `/plan-review` for the feature plan before any code is written.

**Give every review agent the worktree path and tell it to Read the `CLAUDE.md` in each directory it reviews.** A directory `CLAUDE.md` and a `.claude/rules` stub load only for files under the session's own project root, so an agent launched from the primary checkout that reads a file in `../ironhold-lib-{slug}` gets neither (verified 2026-10-07, core CLAUDE.md split spike).

**Cross-read round (Frank, 2026-12-12), for `/plan-review` and step 4's `/code-review`.** After the first reports are in, list the findings that only one reviewer raised (reviewers that raised or already saw the same finding are skipped). Send each reviewer the other reviewers' reports (reuse the agent with `SendMessage` so it keeps its context) and ask for one short reply, per unseen finding: agree, disagree (with the reason), or "this changes my own recommendation to ...". Tell them to judge on the merits and keep their position when they still hold it; do not hand them a conclusion to confirm. One round only, no second one. Merge the replies into the consolidated verdict: findings both sides now accept are listed once; whatever still diverges goes into the numbered **Decisions for Frank** list with each reviewer's position. The cross-read never replaces Frank's decision. Skip it when there is only one reviewer, when no finding is unseen, and for the step-10 sanity checks.

**Evaluate each finding individually** once the reviews (and the cross-read round) come back: either fix it now (loop back to the Code changes step) or, if it's non-blocking, log it as its own item in `planning/backlog.md` or a `planning/claude_suggestions.md` entry for later triage — don't let a minor observation stall the feature it wasn't blocking.

**Design priorities (0.x, one active user; Frank, 2026-11-25).** Ironhold is a 0.x engine library and Frank is the only active user, so a breaking RON or schema change costs little as long as every project under `assets/projects/` is migrated and tested. When options differ, weigh the **long-term better design and a good designer workflow** above minimising the impact on current users, authors or designers; never recommend a compatibility shim or a weaker design only to avoid a RON change. If the better design would blow up the feature's scope, ship the smaller step and log the redesign as its own `planning/backlog.md` item instead of dropping it. Put this paragraph's content in every review agent's brief, and ask them to list redesign candidates separately.

**Reviewer disagreement and decisions for Frank: present an analysis, not a bare question.** Whenever reviewers disagree, or an open question needs Frank, write one numbered list of decisions. Each decision gives: the options; for each option the **pros, cons and impact** (designers, engineering effort and risk, long-term architecture, and determinism/WASM where relevant); what each reviewer wants and why, when they disagree; and a **recommendation** that follows the design priorities above. Frank answers by number; record each answer, with the date, in the plan's Open questions. Do not fold a contested decision into the plan before Frank has answered.

---

## Shell tool preference

Always prefer the **Bash tool** over the PowerShell tool for shell commands. Most commands in this project (`cargo`, `wasm-pack`, `python`, `git`, `ls`, `grep`, `find`) work correctly in Bash on Windows. Only fall back to the PowerShell tool when a command genuinely requires PowerShell-specific syntax (e.g. `Get-ChildItem -Recurse` pipelines, registry access, or `$env:` variables) and cannot be expressed in Bash.

---

## Branching Model (GitOps, parallel features)

Ironhold uses a three-tier branch model so multiple features can be developed in parallel (e.g. several Claude Code worktrees at once) without relying on GitHub Actions or any other platform automation. Enforcement is via local git hooks in `.githooks/` (portable to Forgejo — plain git, no platform lock-in).

- **`main`** — always deployable. GitHub Pages serves `pkg/` directly from this branch, so `pkg/` on `main` must always match the RON/assets/code on `main`. `main` only ever advances by fast-forwarding to `integration`'s tip — never a direct commit, never a merge from a `feature/*` branch.
  ⚠️ Confirm in GitHub repo Settings → Pages that the source is `main` / `(root)` — this can't be verified from files in the repo. Note also that GitHub's "deploy from branch" Pages hosting runs a hidden, GitHub-managed `pages-build-deployment` Action under the hood — this one piece of the pipeline is *not* plain-git and will need a Forgejo Pages equivalent at migration time.
- **`integration`** — the batching branch. Finished `feature/*` branches merge here. This is the *only* branch where the expensive gates run — full test suite across the whole combined batch, `cargo clean` + WASM **release** build, full regression playtest — once per batch, not once per feature. `pkg/` is committed here, then promoted to `main`.
- **`feature/{slug}`** — one branch per backlog item, developed in its own git worktree so several proceed at once:
  ```bash
  git worktree add ../ironhold-lib-{slug} -b feature/{slug} main
  ```
  A feature branch only runs the cheap part of the workflow (plan → code → tests → docs → WASM **dev** build → dev playtest) and never touches `pkg/`. Once the dev playtest is confirmed, it merges into `integration`.

(Not to be confused with `.claude/worktrees/agent-*` — those are ephemeral worktrees the Agent tool's `isolation: "worktree"` option creates and cleans up on its own; `../ironhold-lib-{slug}` is the separate, long-lived convention for a feature's whole branch lifetime.)

**Primary checkout ownership:** the main repo directory (`C:\git\rust\ironhold-lib`) is permanently the `integration`/`main` home — it stays checked out on `integration` at all times, only switching to `main` briefly to fast-forward and push (see step 15). Git refuses to check out a branch that's already checked out in another worktree, so `feature/*` work always happens in its own separate worktree, never in the primary checkout, and merges into `integration` happen *from* the primary checkout, not by trying to `checkout integration` inside a feature worktree.

### Recovering a poisoned `integration`

If a bad batch lands on `integration` (e.g. a release playtest reveals a regression that's hard to isolate): `git branch -f integration <last-good-sha>` (typically `main`'s current tip, or an earlier `integration` commit), then re-merge whichever finished feature branches were dropped by the reset.

### Fresh-clone / new-machine bootstrap

A fresh clone has no local `integration` branch and no `core.hooksPath` set — `.githooks/pre-push` will block every push to `main` until both exist:
```bash
git branch integration origin/main    # or origin/integration if it's already been pushed
git config core.hooksPath .githooks
```
These hooks are local guardrails only (client-side, advisory) — they don't stop a machine that hasn't run this setup from pushing directly. Real enforcement needs server-side branch protection (Forgejo) once this moves off GitHub.

### One-time machine setup

```bash
git config core.hooksPath .githooks
```

`core.hooksPath` activates `.githooks/pre-commit` (blocks `pkg/` being committed on a `feature/*` branch), `.githooks/pre-push` (blocks pushing `main` unless it exactly matches `integration`'s tip), and `.githooks/post-checkout` (see below).

**`.githooks/post-checkout` auto-fixes the OpenCode config gap and the missing-plan-file gap on
every new worktree.** Every `feature/{slug}` worktree is cut from `main` (per the Branching Model
above), but `main` only advances by fast-forwarding to `integration`'s tip at release time — so
until the next promotion, `main` (and any branch cut from it) doesn't have whatever's currently
only on `integration`. Two independent things can be missing, and the hook checks each on its own
rather than gating both behind one condition:

1. **OpenCode tooling** (`.opencode/`, `.claude/hooks/`, `AGENTS.md`) — before this hook existed, a
   brand-new feature worktree had **zero** OpenCode config: no `CLAUDE.md` access (falls back to a
   possibly-stale `AGENTS.md` only), no model routing, no permission scoping — this happened for
   real twice in one day (2026-09-23, `feature/fix_stale_logic_path_warning` and
   `feature/rules_to_state_machine_consolidation`) before being automated away.
2. **The feature's own plan file** (`planning/features/{slug}.md`) — plan-review (workflow step 1
   below) happens *before* the branch is cut (step 2), so the plan is committed to `integration`
   first and is *always* missing from a brand-new `feature/{slug}` branch, independent of whether
   `.opencode/` happens to already be up to date. Missing this caused a real, worse incident
   (2026-09-23): an OpenCode build agent on `feature/rules_to_state_machine_consolidation` found
   nothing at that path and **fabricated a shorter, wrong replacement plan** instead of reporting
   it missing, then built several files against its own fabrication before the mistake was caught.

The hook fires only on a worktree's very first checkout (detected via git's all-zero "previous
HEAD," which never occurs on an ordinary `checkout`/`switch` inside a worktree that already
exists) and skips whichever of the two is already present — it's a full no-op once `main` is
promoted and the branch's own plan file is already tracked. When it does fire, it auto-commits a
byte-identical copy of whatever's missing from `integration`'s current tip, in its own commit
(`chore(opencode): auto-sync missing tooling/plan files from integration`) — don't be surprised to
see this commit already sitting on a feature branch you didn't create yourself. **This hook only
covers those two specific things** — see workflow step 2 below for what to do if a feature depends
on something else that only exists on `integration`.

**`CARGO_TARGET_DIR` must be a persistent environment variable, not a per-shell `export`.** This
machine has no shell profile file (`.bashrc`/`.bash_profile`/`.profile` don't exist) for an
`export` line to live in, and tool-invoked shells don't share state between separate invocations —
so "add it to your shell profile" silently never took effect here, and any cargo/wasm-pack command
run without the variable explicitly set created a full local `target/` (multi-GB) inside whichever
directory it ran from, duplicating the shared cache and exhausting disk (root-caused 2026-07-12: a
~12 GB stray `target/` inside a feature worktree, found and deleted manually). Set it as a real
persistent Windows user environment variable instead:
```bash
setx CARGO_TARGET_DIR "C:\git\rust\ironhold-cargo-target-shared"
```
This only takes effect for **new** shells/processes started after the `setx` call — verify with
`echo $CARGO_TARGET_DIR` before relying on it in an already-open session, and explicitly
`export CARGO_TARGET_DIR=...` for that session if it's still empty (see the verification step
above the test commands).

Point every worktree of this repo at the **same** `CARGO_TARGET_DIR` — this repo's `target/` is very large (tens of GB observed), and this machine runs low on disk (single-digit GB free is common); a separate `target/` per worktree is not viable here.

⚠️ **Never run `cargo build`/`test`/`check` from two worktrees at the same moment**, even with a shared target dir — concurrent cargo invocations against the same target dir have corrupted builds on this machine before. Editing, planning, and playtesting can happen in parallel across worktrees; compiling cannot — coordinate so only one worktree runs cargo at a time. (A `cargo clean` on `integration`, per step 12, clears this shared cache for every worktree at once — the next build anywhere after that is a full rebuild.)

**Don't add a `cargo clean` to a feature branch's own cleanup (step 10).** It's tempting after a
disk scare, but it throws away the shared incremental cache every other worktree relies on,
turning the *next* feature's build into a full ~20+ minute rebuild — directly undermining the
"several features in parallel" point of this whole model. The mandatory clean stays scoped to step
12 (once per batch, before the release build). If disk is genuinely critical mid-feature, check
`df -h` and confirm with Frank before cleaning outside that step — see the `CARGO_TARGET_DIR`
verification note above for the far more common actual cause (a stray per-worktree `target/`, not
the shared cache itself, per the 2026-07-12 incident).

---

## Critical Rules

### Code change workflow
Every code change follows this order. Steps 1–10 happen **on a `feature/{slug}` branch** (parallelizable — one per worktree); steps 11–17 happen **on `integration`**, once per batch of merged features, not once per feature. See Branching Model above for the branch tiers. `/ship-feature` walks steps 1-10 on a feature branch; `/release` walks steps 11-17 on `integration`.

**On a feature branch:**

 1. **Verify feature plan is complete and up-to-date** — Check if the plan for the feature is:
    - planned out enough - Require more input or decisions from the Frank or not?
    - project goal aligned - Goal alignment review for the feature plan
    - follows proper UX design - UX review for the feature plan
    - **for a bug fix specifically: reproduce it before writing any fix.** Confirm the bug still
      reproduces against current `HEAD` — or, for a bug provable by static code inspection alone
      (e.g. a diagnostic-only fix where the fix can't make anything worse), cite the exact current
      line(s) proving the mechanism still matches the backlog entry's description, and say so in the
      feature/fix plan. If the backlog entry has a `found at: <hash>` citation (see
      `planning/CLAUDE.md`), run `git log --oneline <hash>..HEAD -- <affected paths>` first to see
      what's changed in the affected area since it was reported — the bug may already be fixed, a
      later change may have altered its mechanism, or the repro steps may be stale. If it no longer
      reproduces, stop and update or close the backlog entry instead of proceeding with a fix.
 2. **Create the feature branch + worktree from latest `main`, mark it Active in the backlog, and commit before coding:**
    ```bash
    git worktree add ../ironhold-lib-{slug} -b feature/{slug} main
    ```
    `.githooks/post-checkout` fires automatically here and auto-syncs `.opencode/` tooling and this
    feature's own `planning/features/{slug}.md` from `integration`'s tip if either is missing (see
    the "One-time machine setup" section above for why — `main` lags `integration`). Check its
    stderr output for a `post-checkout: ... auto-syncing:` line to confirm it ran, or its silence to
    confirm nothing was missing. **The hook only covers those two things.** If the plan itself
    depends on something else that exists only on `integration` — e.g. a schema/doc change from a
    sibling feature still mid-batch — that's a real cross-feature dependency the plan file should
    already call out explicitly (per step 1); copy the specific file(s) needed
    (`git checkout integration -- <path>`) right now, before starting Code changes, rather than
    discovering the gap mid-implementation.
    **Exception (Frank-approved 2026-10-05, `feature/ui_flex_group`):** when `main` lags `integration` by a whole
    unreleased batch the plan was written against (`git diff --stat main integration -- crates` shows dozens of files),
    cut the branch from `integration` instead. Note the hook does NOT help here: it only syncs a plan file that is
    *missing*, and `main` may carry a stale older copy of it (the worktree then silently has the pre-review plan).
    Outside that situation, don't broaden this into cutting the branch from
    `integration` instead of `main` to sidestep the check — that reintroduces exactly the coupling
    between parallel features (and exposure to a not-yet-release-tested batch) the three-tier model
    exists to avoid.
 3. **Code changes** 
      - implement the feature or fix
      - update cli 
      - update tests
      - **a new project under `assets/projects/` is created with `/new-project <name>`** — see "Adding a new asset project"
      - **any playtest-aid RON/asset changes (e.g. a demo-project addition so a fix has something
        to visually confirm) belong here too, not bolted on later right before the WASM build.**
        Added late, they silently skip step 4's test gate entirely — this happened for real
        (2026-07-12): a `Some(...)` RON style violation in a late-added `rules.ron` playtest aid
        passed `asset_checker.py`/`cli validate` (schema/reference checks only) and merged, because
        `ron_lint` had already run before the RON file existed and was never re-run afterward.
 4. **Parallel code review + tests** — launch in a single message (multiple tool calls, so they run concurrently):
    - `alignment-reviewer`, `system-architect`, `debug-detective` — always
    - `ux-gamedesigner-reviewer`, `wasm-perf-reviewer` — conditional (see Proactive Agent Reviews above); skip and say so if their trigger doesn't apply
    - the test suite, at the same time as the review agents (independent of them):
      ```
      cargo test -p ironhold_core --test '*'
      cargo check -p ironhold_cli
      ```
      The CLI check is unconditional — new `Action` variants and schema changes silently break `query.rs` without it.

    **Memory pressure:** the test gate is the heavy part. Run the reviews alongside the one-file-at-a-time `cargo test` loop, but never start the WASM build or a browser suite while that loop runs (a combined run was reaped for low memory twice); the order is cargo loop, then wasm build, then each browser suite alone. If a background job is killed, report it and restart it only when asked.

    **Evaluate every review finding individually**: fix it now (go back to step **Code changes**) or, if it's non-blocking, log it as its own item in `planning/backlog.md` or a `planning/claude_suggestions.md` entry — don't let a non-blocking finding stall this feature. All tests must pass before continuing regardless of review outcome.
    **Commit the review agents' memory right away, on `integration`.** Review agents always write
    `.claude/agent-memory/` into the **primary checkout's** working tree, whichever branch/worktree the change is on. Once
    the step-4 review cycle has finished, commit it immediately from the primary checkout (`git add .claude/agent-memory &&
    git commit -m "chore(agent-memory): update from {slug} review cycle"`) instead of leaving it dirty until step 10: it
    keeps `integration`'s tree clean through the rest of the feature (playtest, fixes, the later merge and the step-15
    fast-forward) and avoids losing it. Step 10's check remains as a safety net for anything written after this point.
 5. **Docs updated** — `docs/20_data_formats.md` and any relevant `CLAUDE.md` files
 6. **Schema/CLI verify** — if any `schema/` type was added, renamed, or had a field type changed, also spot-check the query output. Use `cargo run -p ironhold_cli --`, **not** the cached `tools/bin/ironhold` binary (see "Caching the ironhold_cli binary" above) — the schema change was just made, so a stale cached binary would silently show the old output instead of catching a break:
    ```
    cargo run -p ironhold_cli -- query actions assets/projects/3rd_person_game_demo
    ```
    Verify new action kinds appear in the output and nothing crashes. Re-run the two cache-build
    lines above afterward so `tools/bin/ironhold` picks up the schema change for later use.
 7. **WASM dev build** — `wasm-pack build crates/ironhold_web --target web --out-dir ../../pkg --dev --features webgpu --features inspector`
    Fast (~2 min once `inspector`'s deps — `bevy_egui`/`bevy_inspector_egui` — are warm in the shared target dir; the first build after a `cargo clean` pays their compile cost once, same as any other dependency). **Screenshots / browser suite:** this same dev build is what `python test_web.py --real-gpu --skip-build` uses (see "Adding a new asset project" above for why not headless, and for the 8001-vs-8000 port rule). **`pkg/` is tracked, so a dev build leaves it modified: after Frank has confirmed the playtest (step 9, not before — restoring it earlier swaps the dev build for the old committed one and the playtest then fails with confusing "unknown field" errors) and any baseline runs, `git checkout -- pkg` before committing** (`.githooks/pre-commit` blocks it anyway). Playtest from `python serve.py` run inside the feature worktree, and on mobile emulation use a DPR-1 device (see `docs/dev/browser_tests.md`).
    `inspector` is a standing default for every dev build, not a judgment call based on what the playtest checklist covers — this is what makes F9 (physics collider wireframes) and `` ` `` (full egui world inspector) available in-browser without having to predict ahead of time whether a given playtest will need them (real incident, 2026-09-15: a collider-fit check requested mid-playtest needed a second ~13-minute rebuild because the first dev build omitted `inspector`). For local play-testing only — **never commit `pkg/` on a feature branch** (enforced by `.githooks/pre-commit`). Never add `inspector` to the release build (step 12) — production must never ship inspector tooling.
 8. **Provide a play-test checklist** — A checklist on how to check the changes and with what project. **Map before you write (Frank, 2026-11-26):** first list each engine path the change touched (event, action, capability, schema field, system) and grep `assets/projects/` for a project that actually exercises it; never name a project from memory or from the engine tests (the Phase 4a checklist named a coin pickup in `3rd_person_game_demo`, which only exists in `primitive_world`). A path no project exercises gets either a small addition to an existing demo (keep feature demos lite; it belongs in step 3, so the tests cover it) or, when no demo fits, a new feature demo via `/new-project` that a game designer can follow (named for the feature, one clear thing to try, RON comments). Each checklist line names project, room or scene, and the concrete action. Record the mapping in the plan's playtest section.
 9. **User play-tests** — Frank runs `python serve.py` and confirms the feature works in the browser
    - If the user requests changes or changes are required we go back to step **Code changes** to implement them, then re-run step 4 (review + tests) before playtesting again.
10. **Mark the feature Done, commit, and merge into `integration`:**
    - ⚠️ If **any** `assets/projects/` file changed since step 4's test run for any reason (a
      playtest-aid addition, a post-playtest fix, anything) — re-run at minimum
      `cargo test -p ironhold_core --test ron_lint --test ron_validation` before committing. Both
      finish in well under a second combined, so there's no cost excuse for skipping this; they are
      the *only* commands that catch RON authoring-style mistakes (`asset_checker.py`/`cli
      validate` only check references and schema, not style).
    - On the feature branch/worktree: mark the item Done in `planning/backlog.md` by **physically relocating its bullet into the `## Done (reference)` section**, filed under the current `### <Month> <Year>` subheading (add one if the month doesn't have one yet) — for a feature, out of `## Active`; for a bug fix, out of `## Bugs`. Checking `[x]` in place and leaving the bullet where it was is **not** sufficient and does not count as done — a bullet with `[x]` still sitting in `## Bugs`/`## Queued`/`## Icebox` is exactly the drift that let 16 stale entries accumulate there before a 2026-09-16 cleanup caught it. Also move the matching `planning/features/{name}.md` (if one exists) into `planning/features/done/`, then commit (code + tests + docs — never `pkg/`, and never `screenshot_baselines/` in the same commit: baseline PNGs go in their own `test(web): re-capture <name> baselines` commit, see "Adding a new asset project").
    - From the **primary checkout** (already on `integration` — do not run `git checkout integration` from the feature worktree, it will fail since `integration` is checked out there permanently): `git merge feature/{slug}`. Expect an occasional `planning/backlog.md` conflict when several features land close together — resolve it by hand; a `merge=union` driver was tried and rejected here (tested: it silently duplicates section headers and reverts moved lines instead of flagging a real conflict, since backlog.md entries move *between* sections rather than only being appended).
    - **Same root cause, different shape: moving a feature file into `planning/features/done/` on the feature branch can produce a modify/delete conflict** — if `integration` picked up its own edits to that file at the old path in between (e.g. from a plan-review pass done after the feature branch was created), git sees "deleted on their side, modified on ours" and leaves the old-path copy in the tree instead of resolving the rename automatically. Real incident (2026-07-16, `action_bar_custom_hotkeys.md`). Resolution: `git rm` the stale old-path copy — the renamed file under `done/` is usually already staged correctly by the merge — then carry forward any content-level edits `integration`'s copy had (diff it against the feature branch's version first) before committing.
    - **Commit any `.claude/agent-memory/` changes here, directly on `integration`** — review-agent memory writes (from plan-review and step 4's post-implementation reviews) always land in the **primary checkout's** working tree, never inside the feature worktree, regardless of which branch the actual code change was made on. They will NOT be brought in by the `feature/{slug}` merge above (that branch's worktree never had them) — check `git status` here after the merge and commit them separately (e.g. `chore(agent-memory): update from {slug} review cycle`) before pushing.
    - Confirm successful merge, then `git push origin integration` (so a batch in progress isn't only local).
    - Clean up: **stop any dev server started for this feature's playtest first** (`python serve.py`
      running with its cwd inside the worktree holds a lock on Windows — `git worktree remove` will
      fail with "Device or resource busy"/"Permission Denied" until it's killed; this has happened
      more than once). Then `git worktree remove ../ironhold-lib-{slug}` then `git branch -d feature/{slug}`.

**On `integration` (once per batch, after one or more feature branches have merged in):**

11. **Full test suite across the combined batch** — same test commands as step 4 (`cargo test -p ironhold_core --test '*'` + `cargo check -p ironhold_cli`), run again on `integration` to catch cross-feature regressions the individual feature branches couldn't see.
12. **WASM release build** — `cargo clean && wasm-pack build crates/ironhold_web --target web --out-dir ../../pkg --features webgpu`
    Full clean + size-optimised release build (~8 min).
    ⚠️ Check binary size after build: `ls -lh pkg/ironhold_web_bg.wasm`. Warn at **95 MB** — GitHub Pages hard-blocks at **100 MB**.
13. **Release play-test** — Frank confirms the combined batch in the browser, no console errors, basics working.
    - If changes are needed, go back to step **Code changes** on the relevant `feature/{slug}` branch, re-merge into `integration`, and repeat from step 11.
14. **Commit `pkg/` on `integration`, in its own commit — never combined with any other change** (code, docs, `planning/backlog.md`, agent-memory, or anything else, even a one-line unrelated fixup). Use `git add -f pkg/` (not plain `git add`): `pkg/.gitignore` is a blanket `*`, so any *new* filename `wasm-pack` emits (as opposed to ones already tracked) would otherwise be silently skipped. Keeping every `pkg/` commit isolated is what makes it safe to later squash, rebase, or purge a run of stale `pkg/` build commits without touching any other change's history — see `planning/CLAUDE.md`'s hash-citation note for why this matters (a `pkg/`-only history purge on 2026-09-03 required remapping every hash citation in the repo because commits weren't cleanly separable at the time). **Never cite a `pkg/` commit's hash in any planning markdown** (`planning/backlog.md`, a feature file, `claude_suggestions.md`) — always cite the nearest code/docs-only commit instead (typically the feature branch's own Done-marking commit, made well before any `pkg/` build happens). If you ever need "the commit this batch's `pkg/` build corresponds to," describe it in words (e.g. "the `pkg/` commit immediately following `<hash>`"), don't cite its hash directly.
15. **Promote to `main`** — fast-forward only, then push (this is the step that updates the live GitHub Pages demo), then switch back to `integration` since that's the primary checkout's permanent home:
    ```bash
    git checkout main && git merge --ff-only integration && git push origin main && git checkout integration
    ```
    (`.githooks/pre-push` blocks this push unless `main` exactly matches `integration`'s tip.)
16. **Post cleanup**
      - Do a cargo clean
      - Compact session. Prompt the user to do a /compact.
      - Run the reflection in `planning/introspection.md` (see its "How to use"): record answers in `planning/introspections/YYYY-MM.md`, turn findings into backlog items, and update its "Last run" line.
17. **Propose the next feature(s) to add to Active in the backlog** — one per available worktree.

Do not start coding before the feature plan is finalized and reviewed.
On a feature branch, do not commit past step 9 (dev play-test confirmed) — and never commit `pkg/` there at all.
On `integration`, do not fast-forward `main` before steps 12–14 (release build + `pkg/` committed + release play-test confirmed) are complete.
Do not commit a `--dev` WASM build — it bloats the repo and may exceed GitHub Pages limits.

If any code changes are made to the ironhold_core, check that we are using the code workflow properly.

### After changes
When ever you make changes in the code, give the summery of the changes in a nice git commit message format.

### Web Performance
When making new features, performance and compatibility with WASM web builds must be considered. Avoid using features not supported in web builds. Test web builds frequently (`python test_web.py`).

### Updating documentation
When asked to update or audit documentation, check **all** of the following — not just CLAUDE.md files:
- `CLAUDE.md` (root)
- `crates/ironhold_core/src/CLAUDE.md` (crate-wide rules) and the folder files beside it: `capabilities/`, `runtime/`, `runtime/scene_manager/`, `schema/` (each `CLAUDE.md`), plus `assets/CLAUDE.md`
- `crates/ironhold_core/tests/CLAUDE.md`
- `docs/dev/*.md` topic pages (long-form notes moved out of the crate `CLAUDE.md`; `docs/dev/moved-sections-index.md` maps the old sections)
- Editing any `CLAUDE.md`, `.claude/rules` stub or `AGENTS.md`? Read `docs/dev/claude_md_maintenance.md` first (checklist at the top; never add a subfolder `AGENTS.md`)
- Every `.md` file in `docs/` and `docs/dev/`, plus `README.md`. Designer/library-user docs live directly in `docs/` (`00_overview.md`, `05_art_style.md`, `15_authoring_tools.md`, `20_data_formats.md`, `25_custom_shaders.md`, `30_runtime_events_and_logic.md`, `STATUS.md`, and the `docs/README.md` index); developer docs live in `docs/dev/` (`10_architecture.md`, `40_determinism_and_networking.md`, `50_roadmap_and_milestones.md`, `60_contributing.md`, `70_profiling.md`, `browser_tests.md`). A new validate check adds a row to `docs/15_authoring_tools.md`.

> Crate-wide Rust rules (pipeline, determinism, GPU/WGSL alignment, `FixedUpdate`) live in
> `crates/ironhold_core/src/CLAUDE.md`; rules for one folder live in that folder's `CLAUDE.md`
> (`capabilities/`, `runtime/`, `runtime/scene_manager/`, `schema/`), with long-form notes in `docs/dev/`.
> Integration test setup rules live in `crates/ironhold_core/tests/CLAUDE.md`.
> Browser test suite documentation lives in `docs/dev/browser_tests.md`.
