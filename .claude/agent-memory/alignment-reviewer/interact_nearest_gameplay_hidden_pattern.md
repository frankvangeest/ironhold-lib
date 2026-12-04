---
name: interact-nearest-gameplay-hidden
description: R1 interact-nearest-only + sim-owned GameplayHidden marker (set only by SetEntityVisible); what to check when a sim loop wants "hidden" or a press picks one of many
metadata:
  type: project
---

R1 (feature/interact_nearest_only, reviewed 2026-12-04, verdict ALIGNED): `interactable_system` picks ONE interactable per pressing player via
`cmp_dist_then_id` min-scan; no schema change. `GameplayHidden` (capabilities/interactable.rs) is inserted/removed ONLY in the
`Action::SetEntityVisible` executor arm; interact queries `Without<GameplayHidden>`.

**Why:** `Visibility` is presentation state (animation guard hides every animation_policy entity at spawn, reveals after asset IO), so reading it
in FixedUpdate is non-deterministic. Designer route to the marker = the existing action, no new RON surface.

**How to apply:**
- Targeting/aim/NPC still read `Visibility` (`is_hidden_target`) -> R1b backlog; until then "hidden" means two things (hidden-at-spawn corpse is
  interactable but not targetable). Flag any new sim loop that reads `Visibility` instead of the marker.
- No designer knob to prefer one overlapping interactable over another (no `priority:` field) and `hint_text` is unrendered, so the player
  cannot see which is "nearest" -> redesign candidate, prompt item logged in backlog line "R1 follow-ups".
- Stale multi-fire comments survived the sweep in action_executor.rs (OpenShop/OpenContainer "two in range of one press") and action_tests.rs;
  grep "one interact press" on similar sweeps. Schema doc on `Action::SetEntityVisible` (schema/actions.rs) omitted the interact effect.
Related: [[item-gated-interactable]], [[spawnid-tiebreak]], [[lootable-corpse]].
