# Memory Index

## Player seats / co-op redesign
- [Seat S1 + S1a + S1b-1/1a/1b reviews](project_player_seat_redesign_s1_plan_review.md) — default keys same per seat; pad-1 claims unclaimed bindings
- [S1b-1c open seats review](project_player_seat_s1b1c_plan_review.md) — JoinPlayerBySeat; event :p3; room8 labels/hint
- [S1b-1d prefab rename review](project_player_seat_s1b1d_plan_review.md) — display_name seat leak; tint = seat colour
- [S1b-2 camera layout to scene](project_camera_layout_to_scene_plan_review.md) — screen_layout shipped; dead anchor
- [Third-person camera controls review](project_third_person_camera_controls_plan_review.md) — left/right silently become strafe; LMB click vs drag
- [Hot-join input/prefab coupling](project_hot_join_input_prefab_coupling.md) — pad binds only at join; canonical room8
- [Player-count-change assumptions](project_player_count_change_assumptions.md) — seat vs viewport slot conflated
- [Local co-op system](project_local_coop_system.md) — canonical local_coop_demo; not LAN networking
- [local_coop_demo room conventions](project_local_coop_demo_room_conventions.md) — portal chain; 82-char label ceiling
- [owner_player/player_index wiring](project_player_index_owner_player.md) — HISTORICAL (replaced by seat:)
- [Split-switch prefab duplication](project_split_switch_prefab_duplication.md) — why demo prefabs were cloned
- [Stick filter plan review](project_stick_filter_plan_review.md) — gamepad_deadzone split; look zone also = 3P turn; XInput 0.24/0.265
- [Gamepad input system](project_gamepad_input_system.md) — additive; bind-once seed; unclaimed-pad footgun
- [Per-player targeting gating](project_per_player_targeting_gating.md) — Tab default breaks in WASM
- [ActionBar single-player assumptions](project_action_bar_single_player_assumptions.md) — face-button collision footgun
- [entity.attacked co-op attribution](project_npc_attacked_coop_attribution.md) — nearest-player rule only in docs/30

## Items, panels, inventory
- [Item txn S2a](project_item_txn_s2_plan_review.md) — raw stat key msgs; transfer partial
- [Item use S3](project_item_use_s3_plan_review.md) — do_actions:[] kills built-in in all states
- [Item sell/destroy S4](project_item_sell_destroy_s4_plan_review.md) — stale docs/20 lines, prompt width
- [Item bar slots S5](project_action_bar_item_slots_s5_plan_review.md) — icon rows stale; pad side effects
- [Assignable bar slots S6](project_action_bar_assignable_slots_s6_plan_review.md) — scene.ready clobbers layout
- [Container paging](project_container_panel_paging_plan_review.md) — take must empty clicked slot
- [Panel world-blocking](project_panel_world_blocking.md) — shop/container block world, inventory not
- [Inventory & item system](project_inventory_item_system.md) — canonical 3rd_person_game_demo
- [container.* events & loot](project_container_events_undocumented.md) — initial_items never refill
- [Corpse loot v2 pattern](project_corpse_loot_v2_pattern.md) — missing "add a 4th monster" checklist
- [Action bar click activation](project_action_bar_click_activation.md) — key-only wording hotspots

## Backend / online
- [backend_abstraction](project_backend_abstraction_plan_review.md) — no-key wording; config regen drops games
- [backend v3/v3a lobby](project_backend_v3_lobby_plan_review.md) — lazy retention; same-PC = same account
- [backend_dev_stack](project_backend_dev_stack_plan_review.md) — up.sh excludes fake:// demos
- [device_id_binding](project_device_id_binding_plan_review.md) — secret per web origin
- [public_backend_demo](project_public_backend_demo_plan_review.md) — sign_in_failed overloaded

## Runtime, timing, pause
- [Fixed-tick Phase 1 timers](project_fixed_tick_timers_phase1_review.md) — 0.0156 < 1/64; re-arm drift claim
- [Fixed-tick pipeline](project_fixed_tick_pipeline_review.md) — docs/30 order list stale
- [LoadScene clear timing](project_loadscene_clear_timing.md) — scene.ready LoadScene leaks timers
- [D4 SpawnId tie-break](project_d4_spawnid_tiebreak_plan_review.md) — last id wins within one layer
- [R2 co-op ties](project_co_op_ties_player_index_plan_review.md) — lowest-free join; dev docs stale
- [R1b sim-hidden-marker](project_sim_hidden_marker_plan_review.md) — hidden NPC drops its death
- [R1 interact-nearest-only](project_interact_nearest_only_plan_review.md) — hidden dummy swallow
- [Same-frame event order](project_same_frame_event_order.md) — UI > carry-over > FixedUpdate > Emit > Scene
- [Deterministic replay](project_deterministic_replay_plan_review.md) — impl checks list
- [static_scene_mode](project_static_scene_mode_plan_review.md) — keep ?static=1 out of designer docs
- [real_pause](project_real_pause_plan_review.md) — open doc items; LoadScene way-out
- [Menu focus core plan review](project_menu_focus_core_plan_review.md) — default focus hits "< Back"; room8 South join; shop dead end
- [Pause Main Menu / web Quit review](project_pause_main_menu_web_quit_plan_review.md) — requires_quit shipped; reset lists miss gold/modifiers; diff vs stats.ron
- [Pause is cosmetic](project_pause_is_cosmetic.md) — HISTORICAL; no UI focus/nav concept (still true)
- [max_frame_delta_secs](project_max_fixed_delta_secs.md) — renamed; validate ~0.03..60s
- [web_audio_unlock](project_web_audio_unlock_plan_review.md) — note not a linkable heading
- [web_audio_decoupling](project_web_audio_decoupling_plan_review.md) — cutoff 0-sentinel backwards

## Logic, events, validate, docs
- [FSM designer traps](project_fsm_designer_traps.md) — `on` x3; initial_state entry skip
- [UI trigger wiring](project_ui_trigger_wiring.md) — unreachable_trigger blind spots
- [Substitution token surfaces](project_substitution_token_surfaces.md) — no token table; no typo check
- [{self} substitution](project_self_substitution_pattern.md) — canonical attack_dummy.behavior.ron
- [entity.* event doc surfaces](project_entity_event_doc_surfaces.md) — 6 places a new event must land
- [Docs lag the action schema](project_docs_lag_actions.md) — 5 surfaces for new Action variants
- [validate coverage gaps](project_validate_coverage_gaps.md) — asymmetric key-lookup checks
- [Warn vs silent fallback](project_warn_vs_silent_fallback_principle.md) — warn on contradictory intent
- [RON parse-failure diagnostics](project_ron_parse_failure_diagnostics.md) — ron 0.11 text good
- [RON enum double-paren trap](project_ron_enum_double_paren.md) — Orbit((field: v))
- [RON comments cite dev paths](project_ron_comments_cite_dev_paths.md) — rewrite as docs/20 refs
- [Bool-toggle house style](project_schema_bool_toggle_house_style.md) — on/off fields are bools
- [Quoted-string vs enum style](project_quoted_string_vs_enum_house_style.md) — new easing like velocity_curve
- [Auto-written GameVariables](project_auto_written_gamevariables_undocumented.md) — target_* only in CLAUDE.md
- [Audio GameVariables](project_audio_no_gamevariable.md) — only audio_volume_percent
- [Docs audience split](project_docs_audience_split.md) — dead code-span links; no prebuilt CLI
- [pkg/ must be rebuilt](project_pkg_rebuild_required.md) — changes reach designers only via pkg/
- [UX wishlist status](project_ux_wishlist_status.md) — top-5 list, 3rd ed 2026-10-13
- [ShowFloatingText tracks entity](project_floating_text_tracks_entity.md) — + Despawn = zero frames
- [Despawn fade design](project_despawn_fade_design.md) — fade_secs additive to delay_secs
- [Dialogue doc gaps](project_dialogue_system_doc_gaps.md) — hint_text undocumented

## Camera, UI, rendering
- [CameraConfig party/split nesting](project_camera_config_party_split_nesting.md) — HISTORICAL (moved to screen_layout)
- [Flycam spectator priority](project_flycam_spectator_priority.md) — flycam wins camera
- [camera_mode reachability](project_camera_mode_reachability_matrix.md) — lesson: check which spawn path
- [Camera transition & "default"](project_camera_transition_and_default_sentinel.md) — read from TARGET mode
- [CameraShake re-trigger](project_camera_shake_retrigger_ambiguity.md) — RESOLVED: replaces
- [FPS controls](project_fps_controls_plan_review.md) — fov is vertical; Escape leak risk
- [lock-on](project_lock_on_plan_review.md) — gamepad can't unlock
- [step_height](project_step_height_plan_review.md) — tread rule unmeasured
- [Jump re-arm coupling](project_jump_rearm_coupling.md) — playtest targets per project
- [Default mouse-binding projects](project_mouse_default_binding_test_projects.md) — which use defaults
- [responsive_ui](project_responsive_ui_plan_review.md) — ui_scale open items
- [SetUiVisible](project_ui_set_visible_plan_review.md) — overlay start-hidden open
- [UI nesting flat scans](project_ui_nesting_flat_scan_sites.md) — nested children skipped
- [Label/Button font & clip](project_ui_label_button_font_and_clip.md) — ~11px/char; clip+wrap
- [Em-dash glyph gap](project_em_dash_font_glyph_gap.md) — `—` renders as tofu; use `-`
- [World label legibility](project_world_label_legibility.md) — fixed screen-px, never wrap
- [depth_scale scope](project_depth_scale_field_scope.md) — only on label defs
- [screen_offset stacking](project_screen_offset_stacking.md) — default offsets mismatch
- [world_stat_bar styles](project_world_stat_bar_style_landscape.md) — 4 styles, 5 doc surfaces
- [Nameplate system](project_nameplate_system.md) — {self}.stat needs stat_template
- [Target indicator colors](project_target_indicator_color_tiers.md) — 3-tier ring color
- [decals: two consumers](project_decals_map_two_consumers.md) — ProjectDecal + target_indicator
- [Split-screen doc gap](project_split_screen_doc_gap.md) — fixes land only in CLAUDE.md
- [Primitive-player fields](project_primitive_player_fields.md) — room7/room10 examples
- [Ambient light contract](project_ambient_light_contract.md) — shipped scenes ~5% of default
- [Load-failure screen](project_load_failure_screen_plan_review.md) — ui_scale shrinks panel on phone

## Assets and demos
- [EffectDef layers](project_effectdef_layers.md) — canonical campfire_fire examples
- [Particle warmup recipe](project_particle_warmup_recipe.md) — canonical particles_demo
- [AnimationPolicy doc gaps](project_animation_policy_gaps.md) — no policy field table
- [dynamic_animation_control demo](project_dynamic_animation_control_demo.md) — flycam speed too high
- [NPC collider example](project_npc_collider_canonical_example.md) — 3rd_person snake/spider
- [ocean demo](project_ocean_demo_plan_review.md) — SetParam keys mirror RON paths

## Tooling
- [opencode probe](project_opencode_probe_plan_review.md) — dev doc via dev rows only
- [opencode GLM driver](project_opencode_glm_driver_plan_review.md) — merge breaks m365 option
