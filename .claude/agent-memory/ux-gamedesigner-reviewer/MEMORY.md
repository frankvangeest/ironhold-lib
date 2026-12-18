# Memory Index

- [Player seat S1 plan review r1-r4 + S1a + S1b-1 + 1a impl + 1b plan](project_player_seat_redesign_s1_plan_review.md) — 1b: default run/Tab make the p2 sample fail seats_share_key; p3/p4 lack target_next; pad-1 claims unclaimed bindings
- [S1b-1d prefab rename plan review](project_player_seat_s1b1d_plan_review.md) — display_name "Player N" still a seat leak; tint = seat colour; grep misses unquoted names
- [S1b-1c open seats plan review](project_player_seat_s1b1c_plan_review.md) — KeyH = p3 look_left; JoinPlayer() first X() form; event :3 vs "p3"; starts_empty:false undefined
- [S1b-2 camera layout to scene plan+impl review](project_camera_layout_to_scene_plan_review.md) — screen_layout shipped; "validate lists all stale prefabs" false; dead anchor; "party mode" term
- [S1b-0 load-failure screen plan+impl review](project_load_failure_screen_plan_review.md) — impl: validate footer names subfolder; ui_scale shrinks panel to 8px on phone; still-loading wording
- [Item txn S2a plan+impl review](project_item_txn_s2_plan_review.md) — built-in msgs use raw stat key; no generic shop.no_room; transfer is partial; Fill Bag one-way
- [Item use S3 plan+impl review](project_item_use_s3_plan_review.md) — do_actions:[] in one state kills built-in in ALL states; default not state/pause gated; co-op {self}=P1
- [Item sell/destroy S4 plan+impl review](project_item_sell_destroy_s4_plan_review.md) — plan honoured; stale docs/20 lines, red No button, gold-max msg, prompt width
- [Item bar slots S5 plan+impl review](project_action_bar_item_slots_s5_plan_review.md) — plan traps honoured; open: icon rows stale, validate names UseItem not slot, pad side effects
- [Assignable bar slots S6 plan+impl review](project_action_bar_assignable_slots_s6_plan_review.md) — plan honoured; open: scene.ready example clobbers layout, move fires slot_cleared, no swap
- [Container paging plan review](project_container_panel_paging_plan_review.md) — take must empty clicked slot; page_count basis unstated; footer height; wheel vs zoom
- [Panel world-blocking](project_panel_world_blocking.md) — shop/container block interact/pickup/Tab, inventory not; rule only in docs/30 corpse notes; ui.panel_* unnamed+undocumented

- [web_audio_unlock plan+impl review](project_web_audio_unlock_plan_review.md) — all plan points landed; "heard late" wording unverified; note not a linkable heading
- [web_audio_decoupling plan review](project_web_audio_decoupling_plan_review.md) — r2: cutoff 0-sentinel backwards; validate has no non-strict warn; Unity loop tip wrong here; iOS silent

- [backend_abstraction plan+v1+v2 review](project_backend_abstraction_plan_review.md) — v2 Nakama: no-key says "no adapter", config regen drops games, no key source/troubleshooting
- [backend v3/v3a lobby plan+impl review](project_backend_v3_lobby_plan_review.md) — v3a-2 impl: retention is lazy (list/create only); same-PC = same account; host_left/reload wording
- [backend_dev_stack plan-review](project_backend_dev_stack_plan_review.md) — up.sh default set excludes fake:// demos; hosted web can't reach local; needs Rust
- [device_id_binding plan+impl review](project_device_id_binding_plan_review.md) — secret is per web ORIGIN (move host = new accounts); game_id rename = new accounts; stale-pkg out-of-date cause
- [public_backend_demo plan+P3 review](project_public_backend_demo_plan_review.md) — sign_in_failed overloaded (rejected vs 5xx); gateway-error doc contradiction; snippet drift; visitor privacy copy

- [entity.attacked co-op attribution](project_npc_attacked_coop_attribution.md) — nearest-player rule documented only in docs/30 ~109; docs/20 NPC section silent

- [Beta 0.5 replay plan review r1-r3](project_deterministic_replay_plan_review.md) — r4 Ready; impl checks: rename error text, held keys in hold, docs/35 controls section

- [static_scene_mode plan+impl review](project_static_scene_mode_plan_review.md) — Static never announces; keep ?static=1 out of designer docs; PauseGame contract lives in 5 doc spots

- [Ambient light contract](project_ambient_light_contract.md) — ambient now real; linearised colour; 80 vs 150 defaults; most shipped scenes still ~5% of default

- [Docs audience split](project_docs_audience_split.md) — Phase A shipped; code-span cross-refs dead on GitHub; Getting-started assumes repo clone; no prebuilt CLI

- [opencode probe plan-review](project_opencode_probe_plan_review.md) — dev-only doc must enter docs/README via dev rows only; paid model in default fallback list; nvs recipe
- [opencode GLM driver plan-review](project_opencode_glm_driver_plan_review.md) — global<project merge breaks m365 option (a); build fails "free unless -deep"; "-alt provider" undefined

- [ocean demo plan-review](project_ocean_demo_plan_review.md) — compass vs rotation_euler_deg clash; SetParam keys must mirror RON paths; boat input vs InputMap; readout precision

- [lock-on plan-review](project_lock_on_plan_review.md) — no per-player target-clear input (gamepad can't unlock); player-in-frame unguaranteed; camera_modes prefabs default Tab

- [step_height plan-review](project_step_height_plan_review.md) — tread rule unmeasured (~2x radius); p1_split_ring shared room9/10; seed opt-ins in blank_project

- [Substitution token surfaces](project_substitution_token_surfaces.md) — no single token table in docs; no validate check for unresolvable/typo tokens; tokens never capture in on: patterns
- [Despawn fade design](project_despawn_fade_design.md) — fade_secs is ADDITIVE to delay_secs; Shrink fallback console-only; target-ring must clear at fade start

- [Action bar click activation](project_action_bar_click_activation.md) — slots clickable, owner_player not viewport; 4 key-only wording hotspots to grep on slot-input changes

- [Fixed-tick Phase 1 timers review](project_fixed_tick_timers_phase1_review.md) — 0.0156 advice < 1/64; re-arm "no drift" false; interim callout cites planning/
- [Fixed-tick pipeline review](project_fixed_tick_pipeline_review.md) — 4b/4c impl: docs/30 order list still per-frame model; backend 2.3 vs 2.1; ~12 stale "frame" lines
- [LoadScene clear timing (4c)](project_loadscene_clear_timing.md) — scene.ready LoadScene leaks entry_actions timers/spawns; recommended clear-at-teardown
- [D4 SpawnId tie-break plan+impl review](project_d4_spawnid_tiebreak_plan_review.md) — last id wins panel only within one rule layer; "timers"=despawn only; spacing advice needs > r1+r2
- [R2 co-op ties by player_index plan+impl review](project_co_op_ties_player_index_plan_review.md) — lowest-free join; gap w/o entry blocks all joins; docs/20 NPC tie line missed; dev docs stale
- [R1b sim-hidden-marker plan+impl review](project_sim_hidden_marker_plan_review.md) — hiding NPC in dead entry drops its death; Visible(true) skips load guard; 404 policy = forever invisible
- [R1 interact-nearest-only plan review](project_interact_nearest_only_plan_review.md) — stats_demo overlaps most; hidden dummy swallow; shared KeyF co-op multi-fire; doc list
- [Same-frame event order](project_same_frame_event_order.md) — real order: UI > carry-over > FixedUpdate > Emit chain > Scene; D3 doc listed UI input after carry-over (wrong)
- [FSM designer traps](project_fsm_designer_traps.md) — `on` x3; initial_state entry skip; transitions carry no actions; struct-variant actions miswritten; stale old-syntax grep recipe

- [entity.* event doc surfaces](project_entity_event_doc_surfaces.md) — 6 places a new entity.* event/InteractableDef field must land; STATUS.md event list + docs/60 check list lag most
- [ShowFloatingText tracks its entity](project_floating_text_tracks_entity.md) — pairing it with Despawn of the same entity in one do_actions list = zero visible frames, no warning
- [real_pause plan+impl review](project_real_pause_plan_review.md) — real pause implemented; open: "real time" timer docs, music-in-playing.entry examples, LoadScene way-out false negative
- [Pause is cosmetic](project_pause_is_cosmetic.md) — HISTORICAL once real_pause merges; no UI focus/keyboard-nav concept exists anywhere (still true)

- [My top-5 UX wishlist status](project_ux_wishlist_status.md) — stakeholder list ownership; 3rd ed 2026-10-13: pause, slot validate gap, load-hang, docs/20 size+motion, demos
- [Hot-join input/prefab coupling](project_hot_join_input_prefab_coupling.md) — per-slot join prefabs for keyboard seats; gamepad binds ONLY at join time; canonical room8; several older gaps now closed
- [Player-count-change assumptions](project_player_count_change_assumptions.md) — seat index vs viewport slot conflated at join; "2+ players" gating assumes count is fixed per scene; both break on leave
- [CameraConfig party/split nesting](project_camera_config_party_split_nesting.md) — party:/split: now SIBLING fields of components.camera (nested location is legacy fallback only); flycam is TAG-driven not field-driven; doc surface + local_coop_demo migration constraints
- [Flycam spectator priority](project_flycam_spectator_priority.md) — flycam wins camera; shared-WASD; 4 doc spots to sync; shipped model/children+shape/primitive+dual-tag diagnostics, all documented
- [camera_mode reachability matrix](project_camera_mode_reachability_matrix.md) — HISTORICAL/fixed; keep for the "check WHICH spawn path the example exercises" review lesson
- [Camera transition & "default" sentinel](project_camera_transition_and_default_sentinel.md) — transition: is read from the TARGET mode, so "default" round-trips snap back; fov has 3 different defaults (45/60/90)
- [RON enum double-paren trap](project_ron_enum_double_paren.md) — enum variants wrapping a named struct need Orbit((field: value)); single-paren examples fail to parse; only cli validate catches it
- [Docs lag the action schema](project_docs_lag_actions.md) — 5 doc surfaces to check for new Action variants AND new optional fields; docs/20 table usually fine, the other four lag; general methodology, not a stale instance list
- [validate coverage gaps](project_validate_coverage_gaps.md) — CLI validate checks key-lookup fields asymmetrically (initial_items, ItemDef.currency_stat uncovered; ToggleOverlay now covered); merchant checks silently skip with no items_path
- [pkg/ web build must be rebuilt](project_pkg_rebuild_required.md) — staged schema/action changes do not reach designers until wasm-pack build + commit of pkg/
- [{self} substitution pattern](project_self_substitution_pattern.md) — Entity-targeted actions accept {self} in .behavior.ron; canonical example is primitive_world/behaviors/attack_dummy.behavior.ron
- [EffectDef `layers` field](project_effectdef_layers.md) — multi-layer emitter list; canonical multi-layer example is particles_demo `campfire_fire`; canonical single-layer is primitive_world `campfire_fire`
- [Auto-written GameVariables undocumented](project_auto_written_gamevariables_undocumented.md) — capability-populated bind keys (targeting's target_display/target_name/target_id) live only in core CLAUDE.md, not docs/
- [Audio GameVariables](project_audio_no_gamevariable.md) — only audio_volume_percent is engine-written (preset, not effective); mute still needs SetVariable bridge
- [NPC collider canonical example](project_npc_collider_canonical_example.md) — collider_height/radius worked example lives in 3rd_person_game_demo snake/spider prefabs, not docs' own orc_guard/rat examples
- [decals: map has two consumers](project_decals_map_two_consumers.md) — assets.ron decals: feeds BOTH Action::ProjectDecal and scene target_indicator; doc sections don't cross-link; texture: field resolves against decals not textures
- [AnimationPolicy doc gaps](project_animation_policy_gaps.md) — 4 old gaps CLOSED (incl. un-freezing); still no policy field table, clips-alias looping undocumented
- [dynamic_animation_control demo](project_dynamic_animation_control_demo.md) — canonical seek/freeze demo; flycam default speed 100 is wrong for dioramas; moving scenes must go in test_web NON_DETERMINISTIC_SCENES
- [World label legibility](project_world_label_legibility.md) — captions are fixed screen-px & never wrap; px/m depends only on viewport HEIGHT; camera-back makes overlap WORSE; short-token+legend pattern; field table gap now closed (docs/20 ~380-403)
- [Em-dash font glyph gap](project_em_dash_font_glyph_gap.md) — engine font has no `—` glyph, renders as tofu box in ANY project's in-game text; always flag it, recommend ASCII hyphen `-`
- [Target indicator color tiers](project_target_indicator_color_tiers.md) — 3-tier ring color (indicator_color > category > scene color); silent fallthrough now documented (docs/20 ~506); shipped categories are hostile/neutral/friendly; indicator_color still has no shipped example
- [CameraShake re-trigger ambiguity](project_camera_shake_retrigger_ambiguity.md) — RESOLVED: confirmed REPLACES (insert overwrites, no merge/cap) against shipped action_executor.rs
- [Dialogue system doc gaps](project_dialogue_system_doc_gaps.md) — hint_text undocumented on InteractableDef; dialogue.started payload is spawn id not prefab; condition absent-key semantics unexplained; canonical example 3rd_person_game_demo
- [Inventory & item system](project_inventory_item_system.md) — v1 shops display-only; entity:"player" magic string vs spawn id; currency_stat "gold" now a real stat, merchant uses unquoted kind; canonical 3rd_person_game_demo
- [Nameplate system](project_nameplate_system.md) — {self}.stat needs a matching stat_template; player uses global player_health so its forced nameplate shows NO bars; mana bar shows on nothing
- [Local co-op system](project_local_coop_system.md) — Stage 1 single-machine co-op; first-scene-entity-wins party camera; player_index/gamepad_index/max_view_box; canonical local_coop_demo; distinct from unshipped LAN networking
- [Split-screen doc gap](project_split_screen_doc_gap.md) — split-screen internal fixes update only CLAUDE.md, not designer-facing docs/20_data_formats.md; v2 Ascii-vs-Pixel asymmetry needs a note
- [Per-player targeting gating](project_per_player_targeting_gating.md) — party-mode target_hud dead-end now documented (docs/20 ~591-593); remaining live footgun is target_next default "Tab" breaking in WASM
- [depth_scale field scope](project_depth_scale_field_scope.md) — per-label depth_scale exists ONLY on EntityLabelDef/WorldLabelDef; stat widgets + nameplates only inherit; holds the clamp(ref/dist, min_scale, 1.0) formula and its never-grows limitation
- [ActionBar single-player assumptions](project_action_bar_single_player_assumptions.md) — gamepad_key shipped; missing-gamepad_index is now a hard validate error, still-open face-button collision footgun remains; scene-wide slot_key collisions; doc-location trap for co-op bar features
- [owner_player ↔ player_index wiring](project_player_index_owner_player.md) — owner_player matches prefab player_index; terminology now cross-linked in docs (~1010, ~2514-2515); canonical example local_coop_demo room3/room11
- [world_stat_bar style landscape](project_world_stat_bar_style_landscape.md) — FOUR styles; bars+popups+floating text duplicate in split-screen, ONLY nameplates single; 5 docs/20 surfaces to keep in sync
- [Particle warmup recipe](project_particle_warmup_recipe.md) — 3 pipeline kinds vs designer fields; canonical particles_demo scene.ready; no campfire_body key; Ambient-priority/entry_actions traps
- [Warn vs silent fallback principle](project_warn_vs_silent_fallback_principle.md) — engine warns when authored intent is contradictory (cross-bar dup, dup player_index, missing animation_policy, gamepad_key without gamepad_index now a hard error too), silent when fallback is a legit common choice; prefer load/validate-time over per-frame
- [Primitive-player fields](project_primitive_player_fields.md) — which PrefabDef fields apply to tags:["player"] prefabs; room7 = bare-capsule baseline, room10 = mixed GLB+composed-body example
- [Gamepad input system](project_gamepad_input_system.md) — additive to keyboard; gamepad_index is a bind-once SEED (not a live slot); duplicate_gamepad_index check shipped AND documented; unclaimed-pad footgun
- [Schema bool-toggle house style](project_schema_bool_toggle_house_style.md) — binary opt-in fields are bools (default false), not two-variant enums; ~19 bool precedents vs enums-for-multistate-only; recommend bool for new on/off fields
- [Split-switch prefab duplication](project_split_switch_prefab_duplication.md) — split switches live on the first player's prefab & scene entities can't override components, so each variant demo clones the whole prefab pair (and drifts)
- [local_coop_demo room conventions](project_local_coop_demo_room_conventions.md) — 10-room portal chain, no ?scene= deep-link, exits must be listed, 22px font wraps-into-neighbour past a verified 82-char ceiling
- [screen_offset stacking pattern](project_screen_offset_stacking.md) — shared world `offset` + pixel `screen_offset`; defaults 2.4/2.5/2.8 mismatch; 72px/m is a migration artifact, not a rule
- [RON comments cite dev-only paths](project_ron_comments_cite_dev_paths.md) — asset RON comments point at planning/*.md and Rust doc comments designers can't open; rewrite as docs/20 references
- [Jump re-arm coupling](project_jump_rearm_coupling.md) — jump/ground-cast invariant; playtest targets: 3rd_person is FLAT, quick_scene=slopes, primitive_world=only jump-sound canary
- [Quoted-string vs enum house style](project_quoted_string_vs_enum_house_style.md) — orbit_button:"Right" (string) vs velocity_curve:EaseOut (unquoted enum) both ship; new easing must match velocity_curve; CLI must validate string keys
- [Corpse loot v2 pattern](project_corpse_loot_v2_pattern.md) — docs/30 section now REWRITTEN to v2 (not stale); gap is the missing 7-artifact "add a 4th monster" checklist
- [container.* events & loot gotchas](project_container_events_undocumented.md) — events now in docs/30; trigger_zone needs explicit entity.exited handler; initial_items never refill after loot
- [ui: Label/Button font & clip](project_ui_label_button_font_and_clip.md) — font_size house style is f32+default fn (13 precedents); 22/26px, ~11px/char; clip+wrap+center = half-cut lines; camera_modes hints overflow today
- [RON parse-failure diagnostics](project_ron_parse_failure_diagnostics.md) — ron 0.11 error text is GOOD (names the Action variant); logic/catalog/.behavior/.dialogue loaders now error! w/ path; .project.ron hangs loading; blast radius = whole file
- [UI trigger wiring](project_ui_trigger_wiring.md) — 4 surfaces emit ui.button_pressed:{trigger}; exact-match only; `unreachable_trigger` check's blind spots (gamepad, state gating, nested behaviors, parse cascade)
- [max_frame_delta_secs](project_max_fixed_delta_secs.md) — renamed from max_fixed_; validate now enforces ~0.03..60s; doc surfaces list
- [Default mouse-binding test projects](project_mouse_default_binding_test_projects.md) — 3rd_person/local_coop override orbit_button; primitive_world/stats_demo use defaults + have ActionBars
- [responsive_ui plan-review](project_responsive_ui_plan_review.md) — r3 open items; phase 2 ui_scale: invalid config used anyway (clamp panic), snap-before-clamp false warn
- [SetUiVisible plan+impl review](project_ui_set_visible_plan_review.md) — shipped; open: overlay start-hidden, same-list-as-LoadScene no-op, room8 join_prompt, validate msg spaces
- [FPS controls plan+impl review](project_fps_controls_plan_review.md) — fov is VERTICAL (comment wrong); strafe-only override kills A/D; gamepad_run "toggle" stale; Escape leak risk
- [UI nesting breaks 11 flat scene.ui scans](project_ui_nesting_flat_scan_sites.md) — StatRadar pre-pass + 4 warns + 6 CLI checks skip nested children; Container/ContainerPanel name clash; auto-size+SpaceBetween is a no-op; Group shipped 2026-10-06 (open doc nits listed)
