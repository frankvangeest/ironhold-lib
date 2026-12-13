use ironhold_core::schema::{ProjectConfig, StateMachineAsset, MaterialDef};
use ironhold_core::schema::SeatRef;
use ironhold_core::schema::scene_v2::{ui_layout_diagnostics, UiDiagnosticSeverity, walk_ui_nodes, walk_ui_nodes_pathed, GameSceneV2, UiNodeDef, UiPath, BarOrientation, StatSpreadLayout, MAX_UI_DEPTH};
use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, MovementConfig, JumpConfig, NpcFaction, NpcOnPlayerNear, FlyCamDef, ColliderShapeKind};
use ironhold_core::schema::stats::StatCatalog;
use ironhold_core::schema::player::InputMap;
use ron::extensions::Extensions;

/// Deserialize a RON string with `implicit_some` enabled — matches runtime loader behaviour.
fn from_str<'de, T: serde::Deserialize<'de>>(s: &'de str) -> Result<T, ron::error::SpannedError> {
    ron::Options::default()
        .with_default_extension(Extensions::IMPLICIT_SOME)
        .from_str(s)
}

// ProjectConfig tests
#[test]
fn test_project_config_deserialization() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_scene: "scenes/main.ron",
        )
    "#;
    let config: ProjectConfig = from_str(ron_str).expect("Failed to deserialize ProjectConfig");
    assert_eq!(config.schema_version, 1);
    assert_eq!(config.initial_scene, "scenes/main.ron");
}

#[test]
fn test_project_config_v2_deserialization() {
    let ron_str = r#"
        (
            schema_version: 2,
            initial_scene: "scenes/main.ron",
            project_id: Some("my_project"),
            display_name: Some("My Project"),
            asset_catalog: Some("assets.ron"),
            prefab_catalog: Some("prefabs/prefabs.ron"),
            state_machine_path: Some("logic/state_machine.ron"),
            model_fixes_path: Some("overrides/model_fixes.ron"),
        )
    "#;
    let config: ProjectConfig = from_str(ron_str).expect("Failed to deserialize v2 ProjectConfig");
    assert_eq!(config.schema_version, 2);
    assert_eq!(config.project_id.as_deref(), Some("my_project"));
    assert!(config.validate().is_ok());
}

#[test]
fn test_project_config_missing_schema_version_is_error() {
    let ron_str = r#"
        (
            initial_scene: "scenes/main.ron",
        )
    "#;
    let result: Result<ProjectConfig, _> = ron::de::from_str(ron_str);
    assert!(result.is_err(), "schema_version must be present");
}

#[test]
fn test_invalid_project_config() {
    let ron_str = r#"
        (
            missing_field: "oops"
        )
    "#;
    let result: Result<ProjectConfig, _> = from_str(ron_str);
    assert!(result.is_err(), "Should have failed due to missing initial_scene");
}

#[test]
fn test_project_config_v3_deserialization() {
    let ron_str = r#"
        (
            schema_version: 3,
            initial_scene: "scenes/main.ron",
            project_id: Some("fsm_project"),
            state_machine_path: Some("logic/state_machine.ron"),
        )
    "#;
    let config: ProjectConfig = from_str(ron_str).expect("Failed to deserialize v3 ProjectConfig");
    assert_eq!(config.schema_version, 3);
    assert_eq!(config.state_machine_path.as_deref(), Some("logic/state_machine.ron"));
    assert!(config.validate().is_ok());
}

#[test]
fn test_project_config_wrong_schema_version_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 999,
            initial_scene: "scenes/main.ron",
        )
    "#;
    let config: ProjectConfig = ron::de::from_str(ron_str).unwrap();
    assert!(config.validate().is_err());
}

#[test]
fn test_project_config_unknown_field_is_error() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_scene: "scenes/main.ron",
            rules: [],
            typo_field: 123
        )
    "#;
    let result: Result<ProjectConfig, _> = ron::de::from_str(ron_str);
    assert!(result.is_err(), "unknown fields should be rejected");
}

// StateMachineAsset tests

#[test]
fn test_state_machine_asset_deserialization() {
    // Covers: explicit from: Some(...), omitted from (any-state), global_on, in-state on.
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "menu",
            global_on: [
                ( event: "ui.button_pressed:debug", do_actions: [ Log("debug") ] ),
            ],
            states: [
                (
                    name: "menu",
                    entry_actions: [],
                    exit_actions: [],
                    on: [
                        ( event: "ui.button_pressed:start", do_actions: [ LoadScene("scenes/main.scene.ron") ] ),
                    ],
                ),
                (
                    name: "playing",
                    entry_actions: [ PlayMusicLoop(key: "bg") ],
                    exit_actions:  [ StopMusic ],
                    on: [],
                ),
            ],
            transitions: [
                // Omitted `from` = any state.
                ( on: "scene.ready:main", to: "playing" ),
                // Explicit from: Some(...).
                ( from: Some("playing"), on: "ui.button_pressed:quit", to: "menu" ),
            ],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).expect("StateMachineAsset failed to parse");
    assert_eq!(fsm.schema_version, 1);
    assert_eq!(fsm.initial_state, "menu");
    assert_eq!(fsm.states.len(), 2);
    assert_eq!(fsm.transitions.len(), 2);
    assert_eq!(fsm.global_on.len(), 1);
    assert!(fsm.transitions[0].from.is_none(), "omitted from must deserialise as None");
    assert_eq!(fsm.transitions[1].from.as_deref(), Some("playing"));
}

#[test]
fn test_state_machine_asset_bare_string_from_is_valid() {
    // With implicit_some enabled, `from: "playing"` is equivalent to `from: Some("playing")`.
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "a",
            states: [],
            transitions: [
                ( from: "playing", on: "ui.button_pressed:x", to: "b" ),
            ],
        )
    "#;
    let result: Result<StateMachineAsset, _> = from_str(ron_str);
    let sm = result.expect("implicit_some: bare string for Option<String> must be accepted");
    assert_eq!(sm.transitions[0].from, Some("playing".to_string()));
}

// ── StateMachineAsset validation ─────────────────────────────────────────────

#[test]
fn test_state_machine_validates_ok() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "menu",
            states: [
                ( name: "menu", entry_actions: [], exit_actions: [], on: [] ),
                ( name: "playing", entry_actions: [], exit_actions: [], on: [] ),
            ],
            transitions: [
                ( on: "scene.ready:main", to: "playing" ),
                ( from: Some("playing"), on: "ui.button_pressed:quit", to: "menu" ),
            ],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).unwrap();
    assert!(fsm.validate().is_ok());
}

#[test]
fn test_state_machine_wrong_version_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 99,
            initial_state: "menu",
            states: [],
            transitions: [],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).unwrap();
    assert!(fsm.validate().is_err());
}

#[test]
fn test_state_machine_unknown_initial_state_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "nonexistent",
            states: [
                ( name: "menu", entry_actions: [], exit_actions: [], on: [] ),
            ],
            transitions: [],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).unwrap();
    assert!(fsm.validate().is_err());
}

#[test]
fn test_state_machine_transition_to_unknown_state_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "menu",
            states: [
                ( name: "menu", entry_actions: [], exit_actions: [], on: [] ),
            ],
            transitions: [
                ( on: "some_event", to: "ghost_state" ),
            ],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).unwrap();
    assert!(fsm.validate().is_err());
}

#[test]
fn test_state_machine_duplicate_state_names_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "menu",
            states: [
                ( name: "menu", entry_actions: [], exit_actions: [], on: [] ),
                ( name: "menu", entry_actions: [], exit_actions: [], on: [] ),
            ],
            transitions: [],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).unwrap();
    assert!(fsm.validate().is_err());
}

// ── Schema loosening tests (rules_to_state_machine_consolidation) ──────────────

#[test]
fn test_minimal_fsm_global_only_parses_and_validates() {
    // Minimal FSM with only schema_version and global_on — no states, no transitions,
    // no initial_state. This is the new flat form that replaces rules.ron.
    let ron_str = r#"
        (
            schema_version: 1,
            global_on: [
                ( event: "scene.ready:main", do_actions: [ Log("Scene ready") ] ),
            ],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).expect("Minimal global_on FSM must parse");
    assert_eq!(fsm.schema_version, 1);
    assert_eq!(fsm.initial_state, ""); // defaults to empty
    assert!(fsm.states.is_empty());
    assert!(fsm.transitions.is_empty());
    assert_eq!(fsm.global_on.len(), 1);
    assert!(fsm.validate().is_ok(), "Minimal global_on FSM must validate");
}

#[test]
fn test_fsm_with_states_but_no_initial_state_fails_validation() {
    // When states are declared but initial_state is missing (empty), validate() must fail.
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "",
            states: [
                ( name: "menu", entry_actions: [], exit_actions: [], on: [] ),
            ],
            transitions: [],
            global_on: [],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).unwrap();
    assert!(fsm.validate().is_err(), "FSM with states but empty initial_state must fail validate()");
}

#[test]
fn test_full_fsm_with_all_fields_still_parses() {
    // Regression test: a fully-specified FSM with all fields must still parse and validate.
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "menu",
            states: [
                ( name: "menu", entry_actions: [], exit_actions: [], on: [] ),
                ( name: "playing", entry_actions: [], exit_actions: [], on: [] ),
            ],
            transitions: [
                ( on: "scene.ready:main", to: "playing" ),
                ( from: Some("playing"), on: "ui.button_pressed:quit", to: "menu" ),
            ],
            global_on: [
                ( event: "ui.button_pressed:debug", do_actions: [ Log("debug") ] ),
            ],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str).expect("Full FSM must parse");
    assert!(fsm.validate().is_ok(), "Full FSM must validate");
}

// ── GameSceneV2 validation ────────────────────────────────────────────────────

#[test]
fn test_game_scene_v2_validates_ok() {
    let ron_str = r#"
        (
            schema_version: 2,
            entities: [
                ( id: "player", prefab: "player_warrior", transform: () ),
            ],
            ui: [
                Button(( id: "quit_btn", text: "Quit", action: "quit", size: (120.0, 40.0) )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).unwrap();
    assert!(scene.validate().is_ok());
}

#[test]
fn test_game_scene_v2_wrong_version_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).unwrap();
    assert!(scene.validate().is_err());
}

#[test]
fn test_game_scene_v2_duplicate_entity_ids_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [
                ( id: "player", prefab: "hero", transform: () ),
                ( id: "player", prefab: "hero", transform: () ),
            ],
            ui: [],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).unwrap();
    assert!(scene.validate().is_err());
}

#[test]
fn test_game_scene_v2_duplicate_ui_ids_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                Button(( id: "btn", text: "A", size: (100.0, 40.0) )),
                Button(( id: "btn", text: "B", size: (100.0, 40.0) )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).unwrap();
    assert!(scene.validate().is_err());
}

#[test]
fn test_game_scene_v2_unknown_ui_variant_is_parse_error() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                Checkbox(( id: "opt", text: "Enable", size: (100.0, 40.0) )),
            ],
        )
    "#;
    let result: Result<GameSceneV2, _> = from_str(ron_str);
    assert!(result.is_err(), "unknown UI variant should be rejected at parse time");
}

#[test]
fn test_game_scene_v2_unknown_field_is_error() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            typo_field: 123,
        )
    "#;
    let result: Result<GameSceneV2, _> = from_str(ron_str);
    assert!(result.is_err(), "unknown fields should be rejected");
}

#[test]
fn test_game_scene_v2_tonemapping_defaults_to_aces_fitted() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [])"#;
    let scene: GameSceneV2 = from_str(ron_str).unwrap();
    assert_eq!(
        scene.tonemapping,
        ironhold_core::schema::scene_v2::TonemappingOption::AcesFitted,
        "omitting tonemapping should default to AcesFitted",
    );
}

#[test]
fn test_game_scene_v2_excluded_tonemapping_variants_are_rejected() {
    // TonyMcMapface and BlenderFilmic require a LUT and are intentionally excluded.
    for variant in &["TonyMcMapface", "BlenderFilmic"] {
        let ron_str = format!(r#"(schema_version: 1, entities: [], ui: [], tonemapping: {})"#, variant);
        let result: Result<GameSceneV2, _> = from_str(&ron_str);
        assert!(result.is_err(), "{} should be rejected as an unsupported tonemapping option", variant);
    }
}

#[test]
fn test_game_scene_v2_label_depth_scale_full() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            label_depth_scale: Some((
                reference_distance: 80.0,
                min_scale: Some(0.25),
            )),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("label_depth_scale should parse");
    let cfg = scene.label_depth_scale.expect("label_depth_scale should be Some");
    assert_eq!(cfg.reference_distance, 80.0);
    assert_eq!(cfg.min_scale, Some(0.25));
}

// ── Terrain uv_scale ──────────────────────────────────────────────────────────

#[test]
fn test_terrain_config_v2_uv_scale_defaults_to_ten() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            terrain: Some((
                heightmap: "projects/terrain_demo/terrain/heightmap.png",
                splatmap: "shared/terrain/splatmap.png",
                scale: (0.5, 30.0, 0.5),
                material_paths: ["shared/terrain/grass.png"],
            )),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("terrain block should parse");
    let terrain = scene.terrain.expect("terrain should be Some");
    assert_eq!(terrain.uv_scale, 10.0, "uv_scale should default to 10.0");
}

#[test]
fn test_terrain_config_v2_uv_scale_explicit() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            terrain: Some((
                heightmap: "projects/terrain_demo/terrain/heightmap.png",
                splatmap: "shared/terrain/splatmap.png",
                scale: (0.5, 30.0, 0.5),
                material_paths: ["shared/terrain/grass.png"],
                uv_scale: 25.0,
            )),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("terrain block with uv_scale should parse");
    let terrain = scene.terrain.expect("terrain should be Some");
    assert_eq!(terrain.uv_scale, 25.0, "uv_scale should be 25.0 as authored");
}

#[test]
fn test_terrain_material_def_uv_scale_defaults_to_ten() {
    let ron_str = r#"
        (
            kind: Terrain((
                splatmap: "shared/terrain/splatmap.png",
                layers: ["shared/terrain/grass.png"],
            )),
        )
    "#;
    let mat: MaterialDef = from_str(ron_str).expect("terrain MaterialDef should parse");
    if let ironhold_core::schema::MaterialKind::Terrain(terrain_def) = mat.kind {
        assert_eq!(terrain_def.uv_scale, 10.0, "uv_scale should default to 10.0");
    } else {
        panic!("expected MaterialKind::Terrain");
    }
}

#[test]
fn test_terrain_material_def_uv_scale_explicit() {
    let ron_str = r#"
        (
            kind: Terrain((
                splatmap: "shared/terrain/splatmap.png",
                layers: ["shared/terrain/grass.png"],
                uv_scale: 30.0,
            )),
        )
    "#;
    let mat: MaterialDef = from_str(ron_str).expect("terrain MaterialDef with uv_scale should parse");
    if let ironhold_core::schema::MaterialKind::Terrain(terrain_def) = mat.kind {
        assert_eq!(terrain_def.uv_scale, 30.0, "uv_scale should be 30.0 as authored");
    } else {
        panic!("expected MaterialKind::Terrain");
    }
}

#[test]
fn test_terrain_material_def_layers_empty_parses_ok() {
    // Designers may omit layers entirely — schema accepts it; runtime warns at load time.
    let ron_str = r#"
        (
            kind: Terrain((
                splatmap: "shared/terrain/splatmap.png",
            )),
        )
    "#;
    let mat: MaterialDef = from_str(ron_str).expect("terrain MaterialDef with no layers should parse");
    if let ironhold_core::schema::MaterialKind::Terrain(terrain_def) = mat.kind {
        assert!(terrain_def.layers.is_empty(), "layers should default to empty");
    } else {
        panic!("expected MaterialKind::Terrain");
    }
}

#[test]
fn test_game_scene_v2_label_depth_scale_defaults() {
    // Only reference_distance is required; min_scale defaults to None.
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            label_depth_scale: Some(()),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("label_depth_scale with defaults should parse");
    let cfg = scene.label_depth_scale.expect("label_depth_scale should be Some");
    // 20.0 matches `entity_spawner::default_camera_config()`'s max_radius — see
    // `planning/features/label_depth_scale_validation.md`.
    assert_eq!(cfg.reference_distance, 20.0, "reference_distance should default to 20.0");
    assert_eq!(cfg.min_scale, None, "min_scale should default to None");
}

#[test]
fn test_game_scene_v2_label_depth_scale_omitted() {
    // Existing scenes without the field must still deserialize cleanly.
    let ron_str = r#"(schema_version: 1, entities: [], ui: [])"#;
    let scene: GameSceneV2 = from_str(ron_str).expect("scene without label_depth_scale should parse");
    assert!(scene.label_depth_scale.is_none());
}

#[test]
fn test_game_scene_v2_entity_label_depth_scale_override() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [
                (
                    id: "obj",
                    prefab: "some_prefab",
                    transform: (),
                    label: Some((
                        text: "Header",
                        depth_scale: Some(false),
                    )),
                ),
            ],
            ui: [],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("entity label with depth_scale override should parse");
    let label = scene.entities[0].label.as_ref().expect("label should be Some");
    assert_eq!(label.depth_scale, Some(false));
}

#[test]
fn test_game_scene_v2_directional_light_cascade_options() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            lighting: Some((
                directional: Some((
                    color: (1.0, 1.0, 1.0),
                    intensity: 10000.0,
                    rotation_euler_deg: (-45.0, 0.0, 0.0),
                    shadow_distance: Some(400.0),
                    cascade_overlap: Some(0.5),
                )),
            )),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("directional light with cascade options should parse");
    let dl = scene.lighting.unwrap().directional.unwrap();
    assert_eq!(dl.shadow_distance, Some(400.0));
    assert_eq!(dl.cascade_overlap, Some(0.5));
}

#[test]
fn test_game_scene_v2_shadow_map_sizes_explicit() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            lighting: Some((
                shadow_map_size: Some(1024),
                point_shadow_map_size: Some(512),
            )),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("shadow_map_size and point_shadow_map_size should parse");
    let lighting = scene.lighting.unwrap();
    assert_eq!(lighting.shadow_map_size, Some(1024));
    assert_eq!(lighting.point_shadow_map_size, Some(512));
}

#[test]
fn test_game_scene_v2_shadow_map_sizes_default_to_none() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [], lighting: Some(()))"#;
    let scene: GameSceneV2 = from_str(ron_str).expect("lighting with all defaults should parse");
    let lighting = scene.lighting.unwrap();
    assert_eq!(lighting.shadow_map_size, None, "shadow_map_size should default to None");
    assert_eq!(lighting.point_shadow_map_size, None, "point_shadow_map_size should default to None");
}

#[test]
fn test_game_scene_v2_directional_light_num_cascades_explicit() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            lighting: Some((
                directional: Some((
                    color: (1.0, 1.0, 1.0),
                    intensity: 5000.0,
                    rotation_euler_deg: (-45.0, 0.0, 0.0),
                    num_cascades: Some(2),
                )),
            )),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("num_cascades should parse");
    let dl = scene.lighting.unwrap().directional.unwrap();
    assert_eq!(dl.num_cascades, Some(2));
}

#[test]
fn test_game_scene_v2_directional_light_num_cascades_defaults_to_none() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [],
            lighting: Some((
                directional: Some((
                    color: (1.0, 1.0, 1.0),
                    intensity: 5000.0,
                    rotation_euler_deg: (-45.0, 0.0, 0.0),
                )),
            )),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("directional light without num_cascades should parse");
    let dl = scene.lighting.unwrap().directional.unwrap();
    assert_eq!(dl.num_cascades, None, "num_cascades should default to None");
}

// ── UiTextAlign ──────────────────────────────────────────────────────────────

#[test]
fn test_ui_label_align_defaults_to_center() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [
        Label(( id: "lbl", text: "hi", size: (100.0, 30.0) ))
    ])"#;
    let scene: GameSceneV2 = from_str(ron_str).expect("label without align should parse");
    let UiNodeDef::Label(lbl) = &scene.ui[0] else { panic!("expected Label variant") };
    assert_eq!(
        lbl.align,
        ironhold_core::schema::scene_v2::UiTextAlign::Center,
        "omitting align should default to Center",
    );
}

#[test]
fn test_ui_label_align_explicit_variants() {
    for (variant, expected) in &[
        ("Left",   ironhold_core::schema::scene_v2::UiTextAlign::Left),
        ("Center", ironhold_core::schema::scene_v2::UiTextAlign::Center),
        ("Right",  ironhold_core::schema::scene_v2::UiTextAlign::Right),
    ] {
        let ron_str = format!(
            r#"(schema_version: 1, entities: [], ui: [
                Label(( id: "lbl", text: "hi", size: (100.0, 30.0), align: {variant} ))
            ])"#,
        );
        let scene: GameSceneV2 = from_str(&ron_str)
            .unwrap_or_else(|e| panic!("align: {variant} failed to parse: {e}"));
        let UiNodeDef::Label(lbl) = &scene.ui[0] else { panic!("expected Label") };
        assert_eq!(&lbl.align, expected, "align: {variant} should deserialize correctly");
    }
}

// ── UiNodeDef.size default ───────────────────────────────────────────────────

#[test]
fn test_ui_element_size_defaults_to_120_32() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [
        Button(( id: "btn", text: "Go", action: "start" ))
    ])"#;
    let scene: GameSceneV2 = from_str(ron_str).expect("button without size should parse");
    let UiNodeDef::Button(btn) = &scene.ui[0] else { panic!("expected Button") };
    assert_eq!(btn.size, (120.0, 32.0), "size should default to (120, 32)");
}

#[test]
fn test_ui_element_size_explicit() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [
        Label(( id: "lbl", text: "Score", size: (200.0, 50.0) ))
    ])"#;
    let scene: GameSceneV2 = from_str(ron_str).expect("label with explicit size should parse");
    let UiNodeDef::Label(lbl) = &scene.ui[0] else { panic!("expected Label") };
    assert_eq!(lbl.size, (200.0, 50.0));
}

// ── UiPanelDef.background_color default ──────────────────────────────────────

#[test]
fn test_ui_panel_background_color_defaults() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [], ui_panel: Some(()))"#;
    let scene: GameSceneV2 = from_str(ron_str).expect("ui_panel with all defaults should parse");
    let panel = scene.ui_panel.as_ref().unwrap();
    assert_eq!(panel.background_color, (0.1, 0.1, 0.1, 0.95));
    assert_eq!(panel.padding, 20.0);
    assert_eq!(panel.gap, 12.0);
}

#[test]
fn test_ui_panel_background_color_explicit() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [], ui_panel: Some((
        background_color: (0.2, 0.2, 0.2, 1.0),
    )))"#;
    let scene: GameSceneV2 = from_str(ron_str).expect("ui_panel with explicit color should parse");
    assert_eq!(scene.ui_panel.unwrap().background_color, (0.2, 0.2, 0.2, 1.0));
}

// ── NameplateOptionsDef.show_player_nameplate ─────────────────────────────────

#[test]
fn test_nameplate_options_show_player_nameplate_default_false() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [], nameplate_options: Some(()))"#;
    let scene: GameSceneV2 = from_str(ron_str).expect("nameplate_options with all defaults should parse");
    let opts = scene.nameplate_options.as_ref().unwrap();
    assert_eq!(opts.show_player_nameplate, false,
        "show_player_nameplate must default to false, independent of show_nameplates");
}

#[test]
fn test_nameplate_options_show_player_nameplate_explicit_true() {
    let ron_str = r#"(schema_version: 1, entities: [], ui: [], nameplate_options: Some((
        show_player_nameplate: true,
    )))"#;
    let scene: GameSceneV2 = from_str(ron_str)
        .expect("nameplate_options with explicit show_player_nameplate should parse");
    assert!(scene.nameplate_options.unwrap().show_player_nameplate);
}

// ── AssetCatalog validation ───────────────────────────────────────────────────

#[test]
fn test_asset_catalog_validates_ok() {
    let ron_str = r#"
        (
            schema_version: 1,
            models: {
                "hero": ( path: "models/hero.glb#Scene0" ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).unwrap();
    assert!(catalog.validate().is_ok());
}

#[test]
fn test_asset_catalog_wrong_version_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 99,
            models: {},
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).unwrap();
    assert!(catalog.validate().is_err());
}

#[test]
fn test_asset_catalog_empty_model_path_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            models: {
                "hero": ( path: "" ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).unwrap();
    assert!(catalog.validate().is_err());
}

#[test]
fn test_asset_catalog_missing_schema_version_is_error() {
    let ron_str = r#"
        (
            models: {},
        )
    "#;
    let result: Result<AssetCatalog, _> = from_str(ron_str);
    assert!(result.is_err(), "schema_version must be present");
}

// ── PrefabCatalog validation ──────────────────────────────────────────────────

#[test]
fn test_prefab_catalog_validates_ok() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "hero": ( kind: Actor, model: "hero", components: () ),
                "crate": ( kind: Prop, model: "crate", components: () ),
                "cube": ( kind: Primitive, model: "", shape: Cuboid, components: () ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).unwrap();
    assert!(catalog.validate().is_ok());
}

#[test]
fn test_prefab_catalog_wrong_version_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 99,
            prefabs: {},
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).unwrap();
    assert!(catalog.validate().is_err());
}

#[test]
fn test_prefab_catalog_unknown_kind_is_invalid() {
    // After the PrefabKind enum migration, unknown variants fail at RON parse time.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "hero": ( kind: Npc, model: "hero", components: () ),
            },
        )
    "#;
    let result: Result<PrefabCatalog, _> = from_str(ron_str);
    assert!(result.is_err(), "unknown PrefabKind variant must fail at parse time");
}

#[test]
fn test_prefab_catalog_missing_schema_version_is_error() {
    let ron_str = r#"
        (
            prefabs: {},
        )
    "#;
    let result: Result<PrefabCatalog, _> = from_str(ron_str);
    assert!(result.is_err(), "schema_version must be present");
}

// ── MovementConfig / JumpConfig deserialization ───────────────────────────────

#[test]
fn test_movement_config_all_defaults() {
    let config: MovementConfig = from_str("()").unwrap();
    assert_eq!(config.walk_speed, MovementConfig::default().walk_speed);
    assert_eq!(config.run_speed, MovementConfig::default().run_speed);
    assert!(config.jump.is_none());
    assert!(!config.double_jump);
    assert!(config.rot_speed.is_none());
    assert!(config.collider_radius.is_none());
    assert!(config.collider_height.is_none());
}

#[test]
fn test_movement_config_physics_fields_defaults() {
    let config: MovementConfig = from_str("()").unwrap();
    assert_eq!(config.idle_drag, 0.8);
    assert_eq!(config.linear_damping, 0.5);
    assert_eq!(config.angular_damping, 0.5);
    assert_eq!(config.ground_cast_length, 0.3);
}

#[test]
fn test_movement_config_physics_fields_explicit() {
    let config: MovementConfig = from_str(
        "(idle_drag: 0.6, linear_damping: 0.4, angular_damping: 0.6, ground_cast_length: 0.5)"
    ).unwrap();
    assert_eq!(config.idle_drag, 0.6);
    assert_eq!(config.linear_damping, 0.4);
    assert_eq!(config.angular_damping, 0.6);
    assert_eq!(config.ground_cast_length, 0.5);
}

#[test]
fn test_movement_config_speeds() {
    let config: MovementConfig = from_str("(walk_speed: 5.5, run_speed: 10.0)").unwrap();
    assert_eq!(config.walk_speed, 5.5);
    assert_eq!(config.run_speed, 10.0);
}

#[test]
fn test_movement_config_glb_player_fields() {
    let config: MovementConfig =
        from_str("(rot_speed: 2.5, collider_radius: 0.35, collider_height: 1.75)").unwrap();
    assert!((config.rot_speed.unwrap() - 2.5).abs() < 0.001);
    assert!((config.collider_radius.unwrap() - 0.35).abs() < 0.001);
    assert!((config.collider_height.unwrap() - 1.75).abs() < 0.001);
}

#[test]
fn test_jump_config_fixed() {
    // explicit Some(...) always accepted; implicit_some also allows bare enum variant
    let config: MovementConfig = from_str("(jump: Some(Fixed(height: 2.5)))").unwrap();
    assert!(matches!(config.jump, Some(JumpConfig::Fixed { height }) if (height - 2.5).abs() < 0.001));
}

#[test]
fn test_jump_config_relative_to_height() {
    let config: MovementConfig = from_str("(jump: Some(RelativeToHeight(percent: 120.0)))").unwrap();
    assert!(matches!(config.jump, Some(JumpConfig::RelativeToHeight { percent }) if (percent - 120.0).abs() < 0.001));
}

#[test]
fn test_jump_config_bare_variant_implicit_some() {
    // implicit_some: bare enum variant accepted for Option<JumpConfig>
    let config: MovementConfig = from_str("(jump: RelativeToHeight(percent: 80.0))").unwrap();
    assert!(matches!(config.jump, Some(JumpConfig::RelativeToHeight { percent }) if (percent - 80.0).abs() < 0.001));
}

#[test]
fn test_movement_config_double_jump() {
    let config: MovementConfig =
        from_str("(double_jump: true, double_jump_height: Some(Fixed(height: 3.0)))").unwrap();
    assert!(config.double_jump);
    assert!(matches!(config.double_jump_height, Some(JumpConfig::Fixed { height }) if (height - 3.0).abs() < 0.001));
}

#[test]
fn test_movement_config_unknown_field_is_error() {
    let result: Result<MovementConfig, _> = from_str("(wlak_speed: 3.5)");
    assert!(result.is_err(), "typos in MovementConfig should be rejected (deny_unknown_fields)");
}

#[test]
fn test_prefab_catalog_with_player_movement_parses() {
    // Primitive player — collider dims come from primitive.radius/height, not movement
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    components: (
                        tags: ["player"],
                        movement: (
                            walk_speed: 5.5,
                            run_speed: 10.0,
                            jump: Some(Fixed(height: 2.5)),
                            double_jump: true,
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("PrefabCatalog with movement should parse");
    let player = &catalog.prefabs["player"];
    assert_eq!(player.components.movement.walk_speed, 5.5);
    assert!(player.components.movement.double_jump);
    assert!(matches!(player.components.movement.jump, Some(JumpConfig::Fixed { .. })));
}

#[test]
fn test_glb_player_prefab_with_movement_parses() {
    // GLB player (kind: Actor) — collider_radius/collider_height override capsule shape.
    // sounds map is still valid on PrefabComponents; designers use it in state_machine.ron
    // to wire player.jumped → PlaySound rather than hardcoding it in Rust.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player_warrior": (
                    kind: Actor,
                    model: "hero",
                    animation_policy: "prefabs/animation/player_policy.ron",
                    components: (
                        tags: ["player"],
                        movement: (
                            walk_speed: 4.0,
                            run_speed: 8.0,
                            rot_speed: 2.5,
                            double_jump: true,
                            collider_radius: 0.35,
                            collider_height: 1.75,
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("GLB player with movement should parse");
    let mv = &catalog.prefabs["player_warrior"].components.movement;
    assert_eq!(mv.walk_speed, 4.0);
    assert_eq!(mv.run_speed, 8.0);
    assert!((mv.rot_speed.unwrap() - 2.5).abs() < 0.001);
    assert!(mv.double_jump);
    assert!((mv.collider_radius.unwrap() - 0.35).abs() < 0.001);
    assert!((mv.collider_height.unwrap() - 1.75).abs() < 0.001);
}

// ── Nested-prefab children ────────────────────────────────────────────────────

#[test]
fn test_nested_prefab_child_validates_ok() {
    // Two-level nesting: "village" → "well". Both keys exist; no cycle.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "well": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        ( shape: Cylinder, primitive: (radius: Some(0.7), height: Some(0.8)) ),
                    ],
                ),
                "village": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        ( prefab: Some("well"), offset: (5.0, 0.0, 0.0) ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("nested prefab catalog should parse");
    assert!(catalog.validate().is_ok(), "two-level nesting with known keys must validate OK");
}

#[test]
fn test_nested_prefab_both_shape_and_prefab_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "well": ( kind: Primitive, model: "", components: () ),
                "village": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        ( shape: Cuboid, prefab: Some("well") ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse but must fail validation");
    assert!(
        catalog.validate().is_err(),
        "setting both shape and prefab on the same child must be rejected"
    );
}

#[test]
fn test_nested_prefab_neither_shape_nor_prefab_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "village": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        ( offset: (0.0, 0.0, 0.0) ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse but must fail validation");
    assert!(
        catalog.validate().is_err(),
        "a child with neither shape nor prefab must be rejected"
    );
}

#[test]
fn test_nested_prefab_unknown_key_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "village": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        ( prefab: Some("ghost_prefab") ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse but must fail validation");
    assert!(
        catalog.validate().is_err(),
        "referencing a non-existent prefab key must be rejected"
    );
}

#[test]
fn test_nested_prefab_cycle_is_invalid() {
    // a → b → a: circular reference must be caught at validation time.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "a": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [ ( prefab: Some("b") ) ],
                ),
                "b": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [ ( prefab: Some("a") ) ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("cyclic catalog should parse (RON is just data)");
    assert!(
        catalog.validate().is_err(),
        "a → b → a cycle must be detected by validate()"
    );
}

#[test]
fn test_nested_prop_in_composite_validates_ok() {
    // A kind:"prop" (GLB) prefab referenced as a nested child of a kind:"primitive" composite
    // must pass validation — the schema allows all kinds as nested children.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "oak_tree": (
                    kind: Prop,
                    model: "some_glb_key",
                    components: (),
                ),
                "clearing": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        (
                            shape: Cuboid,
                            primitive: (size: Some((10.0, 0.1, 10.0))),
                        ),
                        ( prefab: Some("oak_tree"), offset: (3.0, 0.0, 0.0) ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(
        catalog.validate().is_ok(),
        "kind:\"prop\" nested inside kind:\"primitive\" must validate OK"
    );
}

#[test]
fn test_colliders_field_parses_on_prefab() {
    // A prefab with colliders: [...] must deserialise cleanly, including multiple entries.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "chest": (
                    kind: Prop,
                    model: "chest_key",
                    components: (),
                    colliders: [
                        (shape: Cuboid, size: Some((0.70, 0.55, 1.00)), offset: (0.0, -0.125, 0.0), rotation_euler_deg: (0.0, 45.0, 0.0)),
                        (shape: Cuboid, size: Some((0.68, 0.28, 0.98)), offset: (0.0,  0.275, 0.0)),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_ok());
    let chest = &catalog.prefabs["chest"];
    assert_eq!(chest.colliders.len(), 2, "two collider shapes");
    assert_eq!(chest.colliders[0].shape, ColliderShapeKind::Cuboid);
    assert_eq!(chest.colliders[0].size, Some((0.70, 0.55, 1.00)));
    assert_eq!(chest.colliders[0].rotation_euler_deg, (0.0, 45.0, 0.0));
    assert_eq!(chest.colliders[1].offset, (0.0, 0.275, 0.0));
    assert_eq!(chest.colliders[1].rotation_euler_deg, (0.0, 0.0, 0.0), "default rotation is zero");
}

#[test]
fn test_nested_actor_in_composite_validates_ok() {
    // kind:"actor" (e.g. an NPC) nested inside a composite primitive must pass validation.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "npc_guard": (
                    kind: Actor,
                    model: "guard_glb_key",
                    components: (),
                ),
                "guard_post": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        ( shape: Cuboid, primitive: (size: Some((2.0, 0.1, 2.0))) ),
                        ( prefab: Some("npc_guard"), offset: (0.0, 0.1, 0.0) ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(
        catalog.validate().is_ok(),
        "kind:\"actor\" nested inside kind:\"primitive\" must validate OK"
    );
}

#[test]
fn test_nested_single_shape_primitive_validates_ok() {
    // A kind:"primitive" with a top-level model (no children) referenced as a nested child
    // must pass validation — the spawner will build a single mesh for it.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "beacon": (
                    kind: Primitive,
                    model: "",
                    shape: Sphere,
                    components: (),
                    primitive: Some((radius: Some(0.3))),
                ),
                "outpost": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        ( shape: Cuboid, primitive: (size: Some((4.0, 0.1, 4.0))) ),
                        ( prefab: Some("beacon"), offset: (0.0, 1.5, 0.0) ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(
        catalog.validate().is_ok(),
        "single-shape primitive nested inside composite must validate OK"
    );
}

#[test]
fn test_colliders_empty_list_is_valid() {
    // colliders: [] (empty) must parse and validate — it means "no physics collider".
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "ghost_prop": (
                    kind: Prop,
                    model: "some_key",
                    components: (),
                    colliders: [],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_ok());
    assert_eq!(catalog.prefabs["ghost_prop"].colliders.len(), 0);
}

#[test]
fn test_composite_child_physics_true_validates_ok() {
    // An inline primitive child with physics: true inside a composite must validate.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "platform": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        (
                            shape: Cuboid,
                            primitive: (
                                size: Some((4.0, 0.2, 4.0)),
                                physics: true,
                            ),
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_ok());
    assert!(catalog.prefabs["platform"].children[0].primitive.physics);
}

#[test]
fn test_nested_glb_with_colliders_inside_composite_validates_ok() {
    // A kind:"prop" with colliders: [...] referenced as a nested child must validate.
    // This is the intersection of GLB nesting (Feature 1) and colliders (Feature 2).
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "crate": (
                    kind: Prop,
                    model: "crate_glb",
                    components: (),
                    colliders: [
                        (shape: Cuboid, size: Some((0.8, 0.8, 0.8))),
                    ],
                ),
                "storage_room": (
                    kind: Primitive,
                    model: "",
                    components: (),
                    children: [
                        ( shape: Cuboid, primitive: (size: Some((5.0, 0.1, 5.0))), ),
                        ( prefab: Some("crate"), offset: (1.0, 0.0, 0.0) ),
                        ( prefab: Some("crate"), offset: (-1.0, 0.0, 0.0) ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(
        catalog.validate().is_ok(),
        "GLB prop with colliders nested inside composite must validate OK"
    );
    assert_eq!(catalog.prefabs["crate"].colliders.len(), 1);
}

// ── PrefabComponents ──────────────────────────────────────────────────────────

#[test]
fn test_sounds_map_parses() {
    // sounds: { "event": "catalog_key" } must round-trip cleanly.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "hero": (
                    kind: Actor,
                    model: "hero_glb",
                    components: (
                        sounds: {
                            "jump":    "jump_sfx",
                            "collect": "coin_sfx",
                            "death":   "death_sfx",
                        },
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_ok());
    let sounds = &catalog.prefabs["hero"].components.sounds;
    assert_eq!(sounds.len(), 3);
    assert_eq!(sounds["jump"], "jump_sfx");
    assert_eq!(sounds["collect"], "coin_sfx");
    assert_eq!(sounds["death"], "death_sfx");
}

#[test]
fn test_jump_relative_to_height_parses() {
    // RelativeToHeight is the variant used by most prefabs; only Fixed was previously covered.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    components: (
                        tags: ["player"],
                        movement: (
                            walk_speed: 5.5,
                            run_speed: 10.0,
                            jump: Some(RelativeToHeight(percent: 100.0)),
                            double_jump: true,
                            double_jump_height: Some(RelativeToHeight(percent: 60.0)),
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_ok());
    let mv = &catalog.prefabs["player"].components.movement;
    assert!(matches!(mv.jump, Some(JumpConfig::RelativeToHeight { percent }) if percent == 100.0));
    assert!(matches!(mv.double_jump_height, Some(JumpConfig::RelativeToHeight { percent }) if percent == 60.0));
}

#[test]
fn test_npc_def_full_parses() {
    // Full NpcDef with all fields — round-trip every required and optional field.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "orc_patrol": (
                    kind: Actor,
                    model: "orc_glb",
                    components: (
                        npc: Some((
                            faction: Hostile,
                            on_player_near: Chase,
                            detection_radius: 8.0,
                            chase_radius: 20.0,
                            fov_degrees: Some(110.0),
                            requires_los: true,
                            approach_distance: 1.5,
                            patrol_speed: 2.5,
                            chase_speed: 5.0,
                            patrol_waypoints: [
                                (5.0, 0.0, 0.0),
                                (5.0, 0.0, 10.0),
                            ],
                            eye_height: 1.2,
                            alerted_duration: 0.5,
                            drag: 0.6,
                            waypoint_reach_radius: 1.0,
                        )),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_ok());
    let npc = catalog.prefabs["orc_patrol"].components.npc.as_ref().expect("npc should be Some");
    assert_eq!(npc.faction, NpcFaction::Hostile);
    assert_eq!(npc.on_player_near, NpcOnPlayerNear::Chase);
    assert_eq!(npc.detection_radius, 8.0);
    assert_eq!(npc.chase_radius, 20.0);
    assert_eq!(npc.fov_degrees, Some(110.0));
    assert!(npc.requires_los);
    assert_eq!(npc.approach_distance, 1.5);
    assert_eq!(npc.patrol_speed, 2.5);
    assert_eq!(npc.chase_speed, 5.0);
    assert_eq!(npc.patrol_waypoints.len(), 2);
    assert_eq!(npc.patrol_waypoints[0], (5.0, 0.0, 0.0));
    assert_eq!(npc.eye_height, 1.2);
    assert_eq!(npc.alerted_duration, 0.5);
    assert_eq!(npc.drag, 0.6);
    assert_eq!(npc.waypoint_reach_radius, 1.0);
}

#[test]
fn test_npc_def_minimal_uses_defaults() {
    // Only required fields set — defaulted fields must resolve to their documented values.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "friendly_npc": (
                    kind: Actor,
                    model: "villager_glb",
                    components: (
                        npc: Some((
                            faction: Friendly,
                            on_player_near: Interact,
                            detection_radius: 5.0,
                            chase_radius: 10.0,
                        )),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_ok());
    let npc = catalog.prefabs["friendly_npc"].components.npc.as_ref().unwrap();
    assert_eq!(npc.faction, NpcFaction::Friendly);
    assert_eq!(npc.on_player_near, NpcOnPlayerNear::Interact);
    assert_eq!(npc.fov_degrees, None);       // default: 360° awareness
    assert!(!npc.requires_los);              // default: no LOS check
    assert_eq!(npc.approach_distance, 2.0); // default_approach_distance()
    assert_eq!(npc.patrol_speed, 2.0);      // default_patrol_speed()
    assert_eq!(npc.chase_speed, 4.5);       // default_chase_speed()
    assert!(npc.patrol_waypoints.is_empty()); // default: idle
    assert_eq!(npc.eye_height, 0.9);           // default_npc_eye_height()
    assert_eq!(npc.alerted_duration, 0.3);     // default_npc_alerted_duration()
    assert_eq!(npc.drag, 0.8);                 // default_npc_drag()
    assert_eq!(npc.waypoint_reach_radius, 0.5); // default_npc_waypoint_reach_radius()
    assert_eq!(npc.interact_leave_factor, 1.5); // default_npc_interact_leave_factor()
    assert_eq!(npc.home_arrival_radius, 0.5);   // default_npc_home_arrival_radius()
    assert_eq!(npc.linear_damping, 0.5);        // default_linear_damping()
    assert_eq!(npc.angular_damping, 0.5);       // default_angular_damping()
}

#[test]
fn test_npc_def_physics_fields_explicit() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "hostile_npc": (
                    kind: Actor,
                    model: "orc",
                    components: (
                        npc: Some((
                            faction: Hostile,
                            on_player_near: Chase,
                            detection_radius: 8.0,
                            chase_radius: 20.0,
                            interact_leave_factor: 2.0,
                            home_arrival_radius: 1.0,
                            linear_damping: 0.6,
                            angular_damping: 0.7,
                        )),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    let npc = catalog.prefabs["hostile_npc"].components.npc.as_ref().unwrap();
    assert_eq!(npc.interact_leave_factor, 2.0);
    assert_eq!(npc.home_arrival_radius, 1.0);
    assert_eq!(npc.linear_damping, 0.6);
    assert_eq!(npc.angular_damping, 0.7);
}

#[test]
fn test_world_stat_bar_color_bands_parse() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    components: (),
                    world_stat_bar: (
                        stat_key: "dummy_01.health",
                        style: Ascii(cells: 10),
                        color_bands: [
                            (0.5, (0.85, 0.15, 0.15, 1.0)),
                            (0.25, (1.0, 0.55, 0.0, 1.0)),
                        ],
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("should parse");
    let bar = catalog.prefabs["dummy"].world_stat_bar.as_ref().expect("world_stat_bar should be Some");
    if let WorldStatBarStyle::Ascii { cells, .. } = bar.style {
        assert_eq!(cells, 10);
    } else {
        panic!("Expected Ascii style");
    }
    assert_eq!(bar.color_bands.len(), 2);
    assert_eq!(bar.color_bands[0].0, 0.5);
    assert_eq!(bar.color_bands[1].0, 0.25);
}

#[test]
fn test_damage_popup_style_parses() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_scene: "scenes/main.scene.ron",
            damage_popup_style: (
                font_size: 28.0,
                duration_secs: 2.0,
                rise_speed: 2.5,
                spawn_offset: (0.0, 2.0, 0.0),
                damage_color: (1.0, 0.0, 0.0, 1.0),
                heal_color: (0.0, 1.0, 0.0, 0.8),
            ),
        )
    "#;
    let config: ProjectConfig = from_str(ron_str).expect("should parse");
    let style = config.damage_popup_style.as_ref().expect("damage_popup_style should be Some");
    assert_eq!(style.font_size, 28.0);
    assert_eq!(style.duration_secs, 2.0);
    assert_eq!(style.rise_speed, 2.5);
    assert_eq!(style.spawn_offset, (0.0, 2.0, 0.0));
    assert_eq!(style.damage_color, (1.0, 0.0, 0.0, 1.0));
    assert_eq!(style.heal_color, (0.0, 1.0, 0.0, 0.8));
}

#[test]
fn test_damage_popup_style_defaults() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_scene: "scenes/main.scene.ron",
            damage_popup_style: (),
        )
    "#;
    let config: ProjectConfig = from_str(ron_str).expect("should parse");
    let style = config.damage_popup_style.as_ref().expect("damage_popup_style should be Some");
    assert_eq!(style.font_size, 22.0);
    assert_eq!(style.duration_secs, 1.2);
    assert_eq!(style.rise_speed, 1.5);
    assert_eq!(style.spawn_offset, (0.0, 1.2, 0.0));
    assert_eq!(style.damage_color, (0.95, 0.25, 0.20, 1.0));
    assert_eq!(style.heal_color, (0.20, 0.90, 0.20, 1.0));
}

#[test]
fn test_npc_all_faction_and_behavior_variants_parse() {
    // Verify every NpcFaction and NpcOnPlayerNear variant deserialises without error.
    let cases = [
        ("Friendly", "Interact"),
        ("Hostile",  "Chase"),
        ("Neutral",  "Flee"),
        ("Neutral",  "Alert"),
    ];
    for (faction, behavior) in cases {
        let ron_str = format!(r#"
            (
                schema_version: 2,
                prefabs: {{
                    "npc": (
                        kind: Actor,
                        model: "m",
                        components: (
                            npc: Some((
                                faction: {faction},
                                on_player_near: {behavior},
                                detection_radius: 5.0,
                                chase_radius: 10.0,
                            )),
                        ),
                    ),
                }},
            )
        "#);
        let catalog: PrefabCatalog = from_str(&ron_str)
            .unwrap_or_else(|e| panic!("faction={faction} behavior={behavior} failed to parse: {e}"));
        assert!(catalog.validate().is_ok(),
            "faction={faction} behavior={behavior} failed validate()");
    }
}

#[test]
fn test_prefab_components_unknown_field_is_error() {
    // Unknown fields (typos like `movements`, design-time fields like `health`) must
    // be rejected so designers see the error immediately rather than losing the field silently.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "hero": ( kind: Actor, model: "m", components: ( health: 100 ) ),
            },
        )
    "#;
    let result: Result<PrefabCatalog, _> = from_str(ron_str);
    assert!(result.is_err(), "unknown fields in PrefabComponents must be rejected");
}

#[test]
fn test_prefab_components_typo_is_error() {
    // `movements` (typo for `movement`) must not silently vanish.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "hero": ( kind: Actor, model: "m", components: ( movements: () ) ),
            },
        )
    "#;
    let result: Result<PrefabCatalog, _> = from_str(ron_str);
    assert!(result.is_err(), "typo `movements` must be rejected, not silently ignored");
}

// ── PrefabComponents.inputs (M-2) ─────────────────────────────────────────────

#[test]
fn test_player_prefab_inputs_all_keys_parses() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Actor,
                    model: "hero",
                    components: (
                        tags: ["player"],
                        inputs: (
                            forward:      "KeyW",
                            backward:     "KeyS",
                            left:         "KeyA",
                            right:        "KeyD",
                            strafe_left:  "KeyQ",
                            strafe_right: "KeyE",
                            jump:         "Space",
                            run:          "ShiftLeft",
                            interact:     "KeyF",
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("player with full inputs block should parse");
    assert!(catalog.validate().is_ok());
    let inputs = catalog.prefabs["player"].components.inputs.as_ref()
        .expect("inputs should be Some after explicit RON block");
    assert_eq!(inputs.forward.as_deref(),      Some("KeyW"));
    assert_eq!(inputs.backward.as_deref(),     Some("KeyS"));
    assert_eq!(inputs.left.as_deref(),         Some("KeyA"));
    assert_eq!(inputs.right.as_deref(),        Some("KeyD"));
    assert_eq!(inputs.strafe_left.as_deref(),  Some("KeyQ"));
    assert_eq!(inputs.strafe_right.as_deref(), Some("KeyE"));
    assert_eq!(inputs.jump.as_deref(),         Some("Space"));
    assert_eq!(inputs.run.as_deref(),          Some("ShiftLeft"));
    assert_eq!(inputs.interact.as_deref(),     Some("KeyF"));
}

#[test]
fn test_player_prefab_inputs_optional_keys_default() {
    // `run` and `interact` have serde defaults; omitting them must not fail.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Actor,
                    model: "hero",
                    components: (
                        tags: ["player"],
                        inputs: (
                            forward:      "ArrowUp",
                            backward:     "ArrowDown",
                            left:         "ArrowLeft",
                            right:        "ArrowRight",
                            strafe_left:  "KeyQ",
                            strafe_right: "KeyE",
                            jump:         "Space",
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("inputs missing run/interact should parse");
    let inputs = catalog.prefabs["player"].components.inputs.as_ref().unwrap();
    assert_eq!(inputs.run.as_deref(),      Some("ShiftLeft"), "run should default to ShiftLeft");
    assert_eq!(inputs.interact.as_deref(), Some("KeyF"),      "interact should default to KeyF");
    assert_eq!(inputs.forward.as_deref(),  Some("ArrowUp"));
    assert_eq!(inputs.strafe_mouse_button, Some("Left".to_string()),
        "strafe_mouse_button should default to Left");
}

#[test]
fn test_player_prefab_inputs_strafe_mouse_button_explicit() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Actor,
                    model: "hero",
                    components: (
                        tags: ["player"],
                        inputs: (
                            forward:      "KeyW",
                            backward:     "KeyS",
                            left:         "KeyA",
                            right:        "KeyD",
                            strafe_left:  "KeyQ",
                            strafe_right: "KeyE",
                            jump:         "Space",
                            strafe_mouse_button: Some("Right"),
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("inputs with strafe_mouse_button should parse");
    let inputs = catalog.prefabs["player"].components.inputs.as_ref().unwrap();
    assert_eq!(inputs.strafe_mouse_button, Some("Right".to_string()));
}

#[test]
fn test_player_prefab_inputs_strafe_mouse_button_none() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Actor,
                    model: "hero",
                    components: (
                        tags: ["player"],
                        inputs: (
                            forward:      "KeyW",
                            backward:     "KeyS",
                            left:         "KeyA",
                            right:        "KeyD",
                            strafe_left:  "KeyQ",
                            strafe_right: "KeyE",
                            jump:         "Space",
                            strafe_mouse_button: None,
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("strafe_mouse_button: None should parse");
    let inputs = catalog.prefabs["player"].components.inputs.as_ref().unwrap();
    assert_eq!(inputs.strafe_mouse_button, None);
}

#[test]
fn test_player_prefab_inputs_omitted_backward_compat() {
    // Existing prefabs without an inputs block must still parse cleanly.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Actor,
                    model: "hero",
                    components: ( tags: ["player"] ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("player without inputs block should parse");
    assert!(catalog.prefabs["player"].components.inputs.is_none(),
        "inputs should be None when the field is absent");
}

// ── PrefabComponents.camera (M-8) ─────────────────────────────────────────────

#[test]
fn test_player_prefab_camera_full_config_parses() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Actor,
                    model: "hero",
                    components: (
                        tags: ["player"],
                        camera: (
                            offset:          (0.0, 3.0, 8.0),
                            look_at_offset:  (0.0, 1.5, 0.0),
                            zoom_speed:      5.0,
                            orbit_speed:     0.3,
                            min_radius:      3.0,
                            max_radius:      15.0,
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("player with full camera block should parse");
    assert!(catalog.validate().is_ok());
    let cam = catalog.prefabs["player"].components.camera.as_ref()
        .expect("camera should be Some after explicit RON block");
    assert_eq!(cam.offset,         (0.0, 3.0, 8.0));
    assert_eq!(cam.look_at_offset, (0.0, 1.5, 0.0));
    assert_eq!(cam.zoom_speed,     5.0);
    assert_eq!(cam.orbit_speed,    0.3);
    assert_eq!(cam.min_radius,     3.0);
    assert_eq!(cam.max_radius,     15.0);
    // New fields default correctly when not specified
    assert_eq!(cam.min_pitch, 0.1);
    assert_eq!(cam.max_pitch, 0.9);
    assert_eq!(cam.orbit_button, "Either");
    assert_eq!(cam.character_rotate_button, Some("Right".to_string()));
    assert_eq!(cam.initial_pitch, 0.5);
    assert_eq!(cam.initial_yaw, 0.0);
}

#[test]
fn test_player_prefab_camera_pitch_and_orbit_explicit() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Actor,
                    model: "hero",
                    components: (
                        tags: ["player"],
                        camera: (
                            offset:                    (0.0, 3.0, 8.0),
                            look_at_offset:            (0.0, 1.5, 0.0),
                            zoom_speed:                5.0,
                            orbit_speed:               0.3,
                            min_radius:                3.0,
                            max_radius:                15.0,
                            min_pitch:                 0.2,
                            max_pitch:                 1.8,
                            orbit_button:              "Right",
                            character_rotate_button:   Some("Left"),
                            initial_pitch:             0.75,
                            initial_yaw:               1.0,
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("camera with explicit pitch/orbit should parse");
    let cam = catalog.prefabs["player"].components.camera.as_ref().unwrap();
    assert_eq!(cam.min_pitch, 0.2);
    assert_eq!(cam.max_pitch, 1.8);
    assert_eq!(cam.orbit_button, "Right");
    assert_eq!(cam.character_rotate_button, Some("Left".to_string()));
    assert_eq!(cam.initial_pitch, 0.75);
    assert_eq!(cam.initial_yaw, 1.0);
}

#[test]
fn test_player_prefab_camera_omitted_backward_compat() {
    // Existing player prefabs without a camera block must still parse and default to None.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Actor,
                    model: "hero",
                    components: ( tags: ["player"] ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("player without camera block should parse");
    assert!(catalog.prefabs["player"].components.camera.is_none(),
        "camera should be None when the field is absent");
}

// ── PrefabComponents.flycam (M-3) ─────────────────────────────────────────────

#[test]
fn test_flycam_prefab_full_config_parses() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "cam": (
                    kind: Prop,
                    model: "",
                    components: (
                        tags: ["flycam"],
                        flycam: (
                            speed:       50.0,
                            fast_speed:  150.0,
                            sensitivity: 0.001,
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("flycam with full config should parse");
    assert!(catalog.validate().is_ok());
    let fc = catalog.prefabs["cam"].components.flycam.as_ref()
        .expect("flycam should be Some after explicit RON block");
    assert_eq!(fc.speed,       50.0);
    assert_eq!(fc.fast_speed,  150.0);
    assert_eq!(fc.sensitivity, 0.001);
}

#[test]
fn test_flycam_prefab_partial_config_uses_defaults() {
    // Any subset of fields may be provided; omitted fields fall back to compiled defaults.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "cam": (
                    kind: Prop,
                    model: "",
                    components: (
                        tags: ["flycam"],
                        flycam: ( speed: 40.0 ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("flycam with partial config should parse");
    let fc = catalog.prefabs["cam"].components.flycam.as_ref().unwrap();
    assert_eq!(fc.speed,       40.0,  "overridden speed should be 40.0");
    assert_eq!(fc.fast_speed,  200.0, "fast_speed should default to 200.0");
    assert_eq!(fc.sensitivity, 0.002, "sensitivity should default to 0.002");
}

#[test]
fn test_flycam_prefab_config_omitted_backward_compat() {
    // Existing flycam prefabs without a flycam block must still parse cleanly.
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "cam": (
                    kind: Prop,
                    model: "",
                    components: ( tags: ["flycam"] ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("flycam without config block should parse");
    assert!(catalog.prefabs["cam"].components.flycam.is_none(),
        "flycam field should be None when omitted");
}

#[test]
fn test_flycam_def_unknown_field_is_error() {
    // FlyCamDef uses deny_unknown_fields — typos must not silently vanish.
    let fc: Result<FlyCamDef, _> = from_str("(speeed: 50.0)");
    assert!(fc.is_err(), "typos in FlyCamDef must be rejected");
}

#[test]
fn test_flycam_def_all_defaults() {
    let fc: FlyCamDef = from_str("()").expect("empty FlyCamDef should use all defaults");
    assert_eq!(fc.speed,       100.0);
    assert_eq!(fc.fast_speed,  200.0);
    assert_eq!(fc.sensitivity, 0.002);
    assert_eq!(fc.forward,  "KeyW");
    assert_eq!(fc.backward, "KeyS");
    assert_eq!(fc.left,     "KeyA");
    assert_eq!(fc.right,    "KeyD");
    assert_eq!(fc.up,       "Space");
    assert_eq!(fc.down,     "KeyQ");
    assert_eq!(fc.look_button, "Either");
}

#[test]
fn test_flycam_def_movement_keys_explicit() {
    let ron_str = r#"(
        forward:     "ArrowUp",
        backward:    "ArrowDown",
        left:        "ArrowLeft",
        right:       "ArrowRight",
        up:          "KeyE",
        down:        "KeyC",
        look_button: "Right"
    )"#;
    let fc: FlyCamDef = from_str(ron_str).expect("flycam with custom movement keys should parse");
    assert_eq!(fc.forward,  "ArrowUp");
    assert_eq!(fc.backward, "ArrowDown");
    assert_eq!(fc.left,     "ArrowLeft");
    assert_eq!(fc.right,    "ArrowRight");
    assert_eq!(fc.up,       "KeyE");
    assert_eq!(fc.down,     "KeyC");
    assert_eq!(fc.look_button, "Right");
}

// ─── StatCatalog tests ────────────────────────────────────────────────────────

#[test]
fn test_stat_catalog_minimal_parses() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: {
                "health": (
                    base: 100.0,
                    max: 100.0,
                ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("minimal stats.ron should parse");
    assert_eq!(catalog.schema_version, 1);
    assert!(catalog.stats.contains_key("health"));
    let hp = &catalog.stats["health"];
    assert_eq!(hp.base, 100.0);
    assert_eq!(hp.max, 100.0);
    assert_eq!(hp.min, 0.0);         // default
    assert_eq!(hp.regen_rate, 0.0);  // default
    assert_eq!(hp.regen_delay, 0.0); // default
    assert!(hp.thresholds.is_empty());
    assert!(catalog.validate().is_ok());
}

#[test]
fn test_stat_catalog_full_parses() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: {
                "health": (
                    base: 100.0,
                    min: 0.0,
                    max: 100.0,
                    regen_rate: 0.0,
                    regen_delay: 0.0,
                    thresholds: [
                        ( when: BelowOrEqual(0.0),    emit: "stat.health.depleted" ),
                        ( when: BelowPercent(0.25),   emit: "stat.health.low" ),
                        ( when: AtOrAbovePercent(1.0),emit: "stat.health.full" ),
                    ],
                ),
                "mana": (
                    base: 50.0,
                    min: 0.0,
                    max: 50.0,
                    regen_rate: 2.0,
                    regen_delay: 3.0,
                    thresholds: [
                        ( when: AtOrAbovePercent(1.0), emit: "stat.mana.full" ),
                    ],
                ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("full stats.ron should parse");
    assert_eq!(catalog.stats.len(), 2);
    let hp = &catalog.stats["health"];
    assert_eq!(hp.thresholds.len(), 3);
    assert_eq!(hp.thresholds[0].emit, "stat.health.depleted");
    let mana = &catalog.stats["mana"];
    assert_eq!(mana.regen_rate, 2.0);
    assert_eq!(mana.regen_delay, 3.0);
    assert!(catalog.validate().is_ok());
}

#[test]
fn test_stat_catalog_above_or_equal_threshold_parses() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: {
                "rage": (
                    base: 0.0,
                    min: 0.0,
                    max: 100.0,
                    thresholds: [
                        ( when: AboveOrEqual(80.0), emit: "stat.rage.peaked" ),
                    ],
                ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("AboveOrEqual threshold should parse");
    assert!(catalog.validate().is_ok());
}

#[test]
fn test_stat_catalog_wrong_version_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 99,
            stats: {},
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("should parse even with bad version");
    assert!(catalog.validate().is_err());
}

#[test]
fn test_stat_catalog_bad_bounds_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: {
                "hp": (
                    base: 50.0,
                    min: 80.0,
                    max: 50.0,
                ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_err(), "min > max should fail validation");
}

#[test]
fn test_action_modify_stat_parses() {
    use ironhold_core::schema::actions::Action;
    let ron_str = r#"ModifyStat(key: "health", delta: -25.0)"#;
    let action: Action = from_str(ron_str).expect("ModifyStat should parse");
    assert!(matches!(action, Action::ModifyStat { key, delta } if key == "health" && delta == -25.0));
}

#[test]
fn test_action_set_stat_parses() {
    use ironhold_core::schema::actions::Action;
    let ron_str = r#"SetStat(key: "health", value: 100.0)"#;
    let action: Action = from_str(ron_str).expect("SetStat should parse");
    assert!(matches!(action, Action::SetStat { key, value } if key == "health" && value == 100.0));
}

#[test]
fn test_action_unknown_field_is_error() {
    use ironhold_core::schema::actions::Action;
    // Typo: "start_at_fracton" instead of "start_at_fraction" — must be a hard parse error,
    // not a silent no-op (deny_unknown_fields).
    let ron_str = r#"PlayAnimationOn(target: "{self}", clip: "death", start_at_fracton: 1.0)"#;
    let result: Result<Action, _> = from_str(ron_str);
    let err = result.expect_err("typo'd Action field must be rejected (deny_unknown_fields)");
    let msg = err.to_string();
    assert!(
        msg.contains("Unexpected field") && msg.contains("start_at_fracton"),
        "error should name the unexpected field, got: {msg}"
    );
}

#[test]
fn test_action_play_animation_on_with_valid_fields_still_parses() {
    use ironhold_core::schema::actions::Action;
    let ron_str = r#"PlayAnimationOn(target: "{self}", clip: "death", start_at_fraction: 1.0, freeze: true)"#;
    let action: Action = from_str(ron_str).expect("correctly-spelled fields should still parse");
    assert!(matches!(
        action,
        Action::PlayAnimationOn { start_at_fraction: Some(f), freeze: true, .. } if f == 1.0
    ));
}

#[test]
fn test_fsm_state_unknown_field_is_error() {
    use ironhold_core::schema::project::StateMachineAsset;
    // Typo: "entry_action" (missing the 's') — same silent-drop failure class Action itself was
    // just hardened against, one container level up (debug-detective finding, 2026-09-04).
    let ron_str = r#"
        (
            schema_version: 1,
            initial_state: "idle",
            states: [
                (name: "idle", entry_action: [Log("hi")]),
            ],
            transitions: [],
        )
    "#;
    let result: Result<StateMachineAsset, _> = from_str(ron_str);
    assert!(result.is_err(), "typo'd FsmState field must be rejected (deny_unknown_fields)");
}

#[test]
fn test_fsm_event_binding_unknown_field_is_error() {
    // Typo: "evnt" instead of "event" — silently made a binding never fire.
    let ron_str = r#"
        (
            schema_version: 1,
            global_on: [
                (evnt: "e", do_actions: [Log("hi")]),
            ],
        )
    "#;
    let result: Result<StateMachineAsset, _> = from_str(ron_str);
    assert!(result.is_err(), "typo'd FsmEventBinding field must be rejected (deny_unknown_fields)");
}

#[test]
fn test_project_config_stats_path_parses() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_scene: "scenes/main.ron",
            stats_path: "stats/stats.ron",
        )
    "#;
    let config: ProjectConfig = from_str(ron_str).expect("project config with stats_path should parse");
    assert_eq!(config.stats_path.as_deref(), Some("stats/stats.ron"));
}

#[test]
fn test_project_config_without_stats_path_is_ok() {
    let ron_str = r#"
        (
            schema_version: 1,
            initial_scene: "scenes/main.ron",
        )
    "#;
    let config: ProjectConfig = from_str(ron_str).expect("project config without stats_path should parse");
    assert!(config.stats_path.is_none());
    assert!(config.validate().is_ok());
}

// ── stat_templates on PrefabDef ───────────────────────────────────────────────

#[test]
fn test_prefab_stat_templates_parses() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "goblin": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    stat_templates: [
                        (
                            key: "health",
                            base: 60.0,
                            max: 60.0,
                            thresholds: [
                                ( when: BelowOrEqual(0.0), emit: "stat.{self}.health.depleted" ),
                            ],
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("PrefabCatalog with stat_templates should parse");
    assert!(catalog.validate().is_ok());
    let goblin = &catalog.prefabs["goblin"];
    assert_eq!(goblin.stat_templates.len(), 1);
    let tpl = &goblin.stat_templates[0];
    assert_eq!(tpl.key, "health");
    assert_eq!(tpl.base, 60.0);
    assert_eq!(tpl.max, 60.0);
    assert_eq!(tpl.thresholds.len(), 1);
    assert_eq!(tpl.thresholds[0].emit, "stat.{self}.health.depleted");
}

#[test]
fn test_prefab_stat_templates_self_in_emit_parses() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "enemy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    stat_templates: [
                        ( key: "health",  base: 100.0, max: 100.0, thresholds: [ ( when: BelowOrEqual(0.0),    emit: "stat.{self}.health.depleted" ) ] ),
                        ( key: "stamina", base: 50.0,  max: 50.0,  thresholds: [ ( when: BelowPercent(0.25),   emit: "stat.{self}.stamina.low" ),
                                                                                  ( when: AtOrAbovePercent(1.0), emit: "stat.{self}.stamina.full" ) ] ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("multiple stat_templates with {self} should parse");
    assert!(catalog.validate().is_ok());
    let enemy = &catalog.prefabs["enemy"];
    assert_eq!(enemy.stat_templates.len(), 2);
    assert_eq!(enemy.stat_templates[0].key, "health");
    assert_eq!(enemy.stat_templates[1].key, "stamina");
    assert_eq!(enemy.stat_templates[1].thresholds.len(), 2);
}

#[test]
fn test_prefab_without_stat_templates_defaults_to_empty() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "coin": ( kind: Primitive, model: "", shape: Cylinder ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("prefab without stat_templates should parse");
    assert!(catalog.validate().is_ok());
    assert!(catalog.prefabs["coin"].stat_templates.is_empty());
}

// ─── stat_label on PrefabDef ─────────────────────────────────────────────────

#[test]
fn test_prefab_stat_label_full_fields_parses() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    stat_label: (
                        stat_key: "{self}.health",
                        offset: (0.0, 2.2, 0.0),
                        font_size: 16.0,
                        color: (0.2, 0.9, 0.2, 1.0),
                        show_max: true,
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("PrefabDef with stat_label should parse");
    assert!(catalog.validate().is_ok());
    let sl = catalog.prefabs["dummy"].stat_label.as_ref().expect("stat_label should be Some");
    assert_eq!(sl.stat_key, "{self}.health");
    assert_eq!(sl.offset, (0.0, 2.2, 0.0));
    assert_eq!(sl.font_size, 16.0);
    assert!(sl.show_max);
}

#[test]
fn test_prefab_stat_label_defaults_applied() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    stat_label: (
                        stat_key: "player_health",
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("stat_label with defaults should parse");
    let sl = catalog.prefabs["dummy"].stat_label.as_ref().unwrap();
    assert_eq!(sl.stat_key, "player_health");
    assert_eq!(sl.offset, (0.0, 2.5, 0.0));
    assert_eq!(sl.font_size, 16.0);
    assert_eq!(sl.color, (0.2, 0.9, 0.2, 1.0));
    assert!(sl.show_max);
}

#[test]
fn test_prefab_without_stat_label_is_none() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "plain": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("PrefabDef without stat_label should parse");
    assert!(catalog.prefabs["plain"].stat_label.is_none());
}

// ─── WorldStatBarDef tests ────────────────────────────────────────────────────

#[test]
fn test_prefab_world_stat_bar_ascii_full_fields_parses() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        offset: (0.0, 2.4, 0.0),
                        fill_color: (0.15, 0.85, 0.15, 0.95),
                        bg_color: (0.25, 0.08, 0.08, 0.75),
                        style: Ascii(cells: 10, font_size: 14.0),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("PrefabDef with world_stat_bar should parse");
    assert!(catalog.validate().is_ok());
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().expect("world_stat_bar should be Some");
    assert_eq!(wb.stat_key, "{self}.health");
    assert_eq!(wb.offset, (0.0, 2.4, 0.0));
    if let WorldStatBarStyle::Ascii { cells, font_size } = wb.style {
        assert_eq!(cells, 10);
        assert_eq!(font_size, 14.0);
    } else {
        panic!("Expected Ascii style");
    }
}

#[test]
fn test_prefab_world_stat_bar_ascii_defaults_applied() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "player_health",
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("world_stat_bar with only stat_key should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    assert_eq!(wb.stat_key, "player_health");
    assert_eq!(wb.offset, (0.0, 2.8, 0.0));
    // Default style is Ascii with default cells/font_size.
    if let WorldStatBarStyle::Ascii { cells, font_size } = wb.style {
        assert_eq!(cells, 10);
        assert_eq!(font_size, 14.0);
    } else {
        panic!("Expected default Ascii style");
    }
}

#[test]
fn test_prefab_without_world_stat_bar_is_none() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "plain": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("PrefabDef without world_stat_bar should parse");
    assert!(catalog.prefabs["plain"].world_stat_bar.is_none());
}

#[test]
fn test_world_stat_bar_pixel_style_parses() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        fill_color: (0.15, 0.85, 0.15, 1.0),
                        bg_color: (0.20, 0.05, 0.05, 0.85),
                        color_bands: [
                            (0.0, (0.85, 0.12, 0.12, 1.0)),
                            (0.6, (0.15, 0.85, 0.15, 1.0)),
                        ],
                        style: Pixel(
                            size: (64.0, 8.0),
                            border: 1.5,
                            border_color: (0.05, 0.05, 0.05, 1.0),
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("Pixel style world_stat_bar should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    assert_eq!(wb.stat_key, "{self}.health");
    assert_eq!(wb.color_bands.len(), 2);
    if let WorldStatBarStyle::Pixel { size, border, border_color } = wb.style {
        assert_eq!(size, (64.0, 8.0));
        assert_eq!(border, 1.5);
        assert_eq!(border_color, (0.05, 0.05, 0.05, 1.0));
    } else {
        panic!("Expected Pixel style");
    }
}

#[test]
fn test_world_stat_bar_ascii_empty_variant_uses_defaults() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        style: Ascii(),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("Ascii() with no fields should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    if let WorldStatBarStyle::Ascii { cells, font_size } = wb.style {
        assert_eq!(cells, 10);
        assert_eq!(font_size, 14.0);
    } else {
        panic!("Expected Ascii style");
    }
}

#[test]
fn test_world_stat_bar_pixel_style_defaults() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        style: Pixel(),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("Pixel style with defaults should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    if let WorldStatBarStyle::Pixel { size, border, border_color } = wb.style {
        assert_eq!(size, (64.0, 8.0));
        assert_eq!(border, 1.5);
        assert_eq!(border_color, (0.05, 0.05, 0.05, 1.0));
    } else {
        panic!("Expected Pixel style");
    }
}

#[test]
fn test_world_stat_bar_pixel_minimal_parses() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: ( stat_key: "{self}.health", style: Pixel() ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("minimal Pixel style should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    assert!(matches!(wb.style, WorldStatBarStyle::Pixel { .. }));
}

#[test]
fn test_world_stat_bar_icon_style_parses() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        style: Icon(
                            icon_sheet: "ui_icons",
                            icon_cols: 8,
                            icon_rows: 8,
                            icon_cell_size: 64,
                            filled_index: 12,
                            empty_index: 13,
                            cells: 5,
                            spacing: 4.0,
                            size: (24.0, 24.0),
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("Icon style world_stat_bar should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    if let WorldStatBarStyle::Icon {
        ref icon_sheet, icon_cols, icon_rows, icon_cell_size,
        filled_index, empty_index, cells, spacing, size,
    } = wb.style {
        assert_eq!(icon_sheet, "ui_icons");
        assert_eq!(icon_cols, 8);
        assert_eq!(icon_rows, 8);
        assert_eq!(icon_cell_size, 64);
        assert_eq!(filled_index, 12);
        assert_eq!(empty_index, 13);
        assert_eq!(cells, 5);
        assert_eq!(spacing, 4.0);
        assert_eq!(size, (24.0, 24.0));
    } else {
        panic!("Expected Icon style");
    }
}

#[test]
fn test_world_stat_bar_icon_style_defaults() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        style: Icon(
                            icon_sheet: "ui_icons",
                            filled_index: 12,
                            empty_index: 13,
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("Icon style with defaults should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    if let WorldStatBarStyle::Icon {
        icon_cols, icon_rows, icon_cell_size, cells, spacing, size, ..
    } = wb.style {
        assert_eq!(icon_cols, 8);
        assert_eq!(icon_rows, 8);
        assert_eq!(icon_cell_size, 64);
        assert_eq!(cells, 5);
        assert_eq!(spacing, 4.0);
        assert_eq!(size, (24.0, 24.0));
    } else {
        panic!("Expected Icon style");
    }
}

#[test]
fn test_world_stat_bar_textured_style_parses() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        style: Textured(
                            texture_sheet: "healthbar_sheet",
                            fill_rect: (0.0, 0.0, 48.0, 17.0),
                            empty_rect: (0.0, 17.0, 48.0, 17.0),
                            size: (72.0, 14.0),
                            slice_border: (8.0, 8.0, 8.0, 8.0),
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("Textured style world_stat_bar should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    if let WorldStatBarStyle::Textured {
        ref texture_sheet, fill_rect, empty_rect, size, slice_border,
    } = wb.style {
        assert_eq!(texture_sheet, "healthbar_sheet");
        assert_eq!(fill_rect, (0.0, 0.0, 48.0, 17.0));
        assert_eq!(empty_rect, (0.0, 17.0, 48.0, 17.0));
        assert_eq!(size, (72.0, 14.0));
        assert_eq!(slice_border, (8.0, 8.0, 8.0, 8.0));
    } else {
        panic!("Expected Textured style");
    }
}

#[test]
fn test_world_stat_bar_textured_style_defaults() {
    use ironhold_core::schema::catalog::WorldStatBarStyle;
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        style: Textured(
                            texture_sheet: "healthbar_sheet",
                            fill_rect: (0.0, 0.0, 48.0, 17.0),
                            empty_rect: (0.0, 17.0, 48.0, 17.0),
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str).expect("Textured style with defaults should parse");
    let wb = catalog.prefabs["dummy"].world_stat_bar.as_ref().unwrap();
    if let WorldStatBarStyle::Textured { size, slice_border, .. } = wb.style {
        assert_eq!(size, (64.0, 12.0));
        assert_eq!(slice_border, (6.0, 6.0, 6.0, 6.0));
    } else {
        panic!("Expected Textured style");
    }
}

#[test]
fn test_world_stat_bar_rejects_unknown_top_level_field() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "dummy": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    world_stat_bar: (
                        stat_key: "{self}.health",
                        typo_field: 99,
                    ),
                ),
            },
        )
    "#;
    let result: Result<PrefabCatalog, _> = from_str(ron_str);
    assert!(result.is_err(), "Unknown field in world_stat_bar should be rejected");
}

#[test]
fn test_action_show_damage_popup_parses() {
    use ironhold_core::schema::Action;
    let action: Action = ron::de::from_str(
        r#"ShowDamagePopup(entity: "dummy_01", amount: -25.0)"#
    ).expect("ShowDamagePopup action must parse");
    match action {
        Action::ShowDamagePopup { entity, amount } => {
            assert_eq!(entity, "dummy_01");
            assert_eq!(amount, -25.0);
        }
        other => panic!("unexpected action: {:?}", other),
    }
}

#[test]
fn test_action_set_entity_visible_parses() {
    use ironhold_core::schema::Action;
    let hide: Action = ron::de::from_str(
        r#"SetEntityVisible(entity: "dummy_01", visible: false)"#
    ).expect("SetEntityVisible(false) must parse");
    match hide {
        Action::SetEntityVisible { entity, visible } => {
            assert_eq!(entity, "dummy_01");
            assert!(!visible);
        }
        other => panic!("unexpected: {:?}", other),
    }
    let show: Action = ron::de::from_str(
        r#"SetEntityVisible(entity: "dummy_01", visible: true)"#
    ).expect("SetEntityVisible(true) must parse");
    assert!(matches!(show, Action::SetEntityVisible { visible: true, .. }));
}

#[test]
fn test_action_emit_event_after_delay_parses() {
    use ironhold_core::schema::Action;
    let action: Action = ron::de::from_str(
        r#"EmitEventAfterDelay(event: "entity.respawning:dummy_01", delay_secs: 15.0)"#
    ).expect("EmitEventAfterDelay must parse");
    match action {
        Action::EmitEventAfterDelay { event, delay_secs } => {
            assert_eq!(event, "entity.respawning:dummy_01");
            assert_eq!(delay_secs, 15.0);
        }
        other => panic!("unexpected: {:?}", other),
    }
}

// ─── StatBar and StatSpread UI node tests ─────────────────────────────────────

#[test]
fn test_stat_bar_minimal_round_trip() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatBar((
                    id: "health_bar",
                    stat_key: "health",
                )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("StatBar minimal should parse");
    assert_eq!(scene.ui.len(), 1);
    let UiNodeDef::StatBar(bar) = &scene.ui[0] else { panic!("expected StatBar variant") };
    assert_eq!(bar.id, "health_bar");
    assert_eq!(bar.stat_key, "health");
    assert_eq!(bar.orientation, BarOrientation::Horizontal);
    assert_eq!(bar.size, (200.0, 20.0), "size should default to (200.0, 20.0)");
    assert!(!bar.show_value, "show_value should default to false");
    assert!(bar.color_bands.is_empty(), "color_bands should default to empty");
    assert!(!bar.absolute, "absolute should default to false");
}

#[test]
fn test_stat_bar_full_fields() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatBar((
                    id: "mana_bar",
                    stat_key: "mana",
                    orientation: Vertical,
                    position: (20.0, 50.0),
                    size: (16.0, 100.0),
                    fill_color: (0.2, 0.4, 1.0, 1.0),
                    background_color: (0.05, 0.05, 0.2, 1.0),
                    show_value: true,
                    color_bands: [
                        ( above_percent: 0.5, color: (0.2, 0.4, 1.0, 1.0) ),
                        ( above_percent: 0.0, color: (0.1, 0.1, 0.6, 1.0) ),
                    ],
                    absolute: true,
                )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("StatBar with all fields should parse");
    let UiNodeDef::StatBar(bar) = &scene.ui[0] else { panic!("expected StatBar variant") };
    assert_eq!(bar.orientation, BarOrientation::Vertical);
    assert_eq!(bar.position, (20.0, 50.0));
    assert_eq!(bar.size, (16.0, 100.0));
    assert!(bar.show_value);
    assert_eq!(bar.color_bands.len(), 2);
    assert!((bar.color_bands[0].above_percent - 0.5).abs() < 1e-5);
    assert!(bar.absolute);
}

#[test]
fn test_stat_bar_unknown_field_is_error() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatBar((
                    id: "hp",
                    stat_key: "health",
                    typo_field: true,
                )),
            ],
        )
    "#;
    let result: Result<GameSceneV2, _> = from_str(ron_str);
    assert!(result.is_err(), "unknown field on StatBarDef should be a parse error");
}

#[test]
fn test_stat_spread_minimal_round_trip() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatSpread((
                    id: "stat_panel",
                    stats: ["health", "mana", "stamina"],
                )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("StatSpread minimal should parse");
    assert_eq!(scene.ui.len(), 1);
    let UiNodeDef::StatSpread(spread) = &scene.ui[0] else { panic!("expected StatSpread variant") };
    assert_eq!(spread.id, "stat_panel");
    assert_eq!(spread.stats, vec!["health", "mana", "stamina"]);
    assert_eq!(spread.layout, StatSpreadLayout::Rows);
    assert_eq!(spread.label_width, 80.0, "label_width should default to 80.0");
    assert_eq!(spread.bar_width, 120.0, "bar_width should default to 120.0");
    assert_eq!(spread.row_height, 22.0, "row_height should default to 22.0");
    assert_eq!(spread.row_gap, 4.0, "row_gap should default to 4.0");
    assert!(spread.show_values, "show_values should default to true");
}

#[test]
fn test_stat_spread_full_fields() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatSpread((
                    id: "hud_stats",
                    stats: ["health", "mana"],
                    layout: Rows,
                    position: (16.0, 60.0),
                    label_width: 90.0,
                    bar_width: 140.0,
                    row_height: 28.0,
                    row_gap: 6.0,
                    label_color: (1.0, 1.0, 1.0, 0.9),
                    bar_fill_color: (0.2, 0.8, 0.2, 1.0),
                    bar_background_color: (0.05, 0.2, 0.05, 1.0),
                    show_values: false,
                    absolute: true,
                )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("StatSpread with all fields should parse");
    let UiNodeDef::StatSpread(spread) = &scene.ui[0] else { panic!("expected StatSpread variant") };
    assert_eq!(spread.stats.len(), 2);
    assert_eq!(spread.label_width, 90.0);
    assert_eq!(spread.bar_width, 140.0);
    assert_eq!(spread.row_height, 28.0);
    assert!(!spread.show_values);
    assert!(spread.absolute);
}

#[test]
fn test_stat_spread_unknown_field_is_error() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatSpread((
                    id: "panel",
                    stats: ["health"],
                    typo_field: "oops",
                )),
            ],
        )
    "#;
    let result: Result<GameSceneV2, _> = from_str(ron_str);
    assert!(result.is_err(), "unknown field on StatSpreadDef should be a parse error");
}

#[test]
fn test_stat_bar_id_uniqueness_enforced() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatBar(( id: "hp", stat_key: "health" )),
                StatBar(( id: "hp", stat_key: "health" )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("duplicate ids should parse but fail validate");
    assert!(scene.validate().is_err(), "duplicate StatBar ids should fail validation");
}

#[test]
fn test_ui_node_def_size_helper_stat_bar() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatBar(( id: "hp", stat_key: "health", size: (150.0, 18.0) )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("should parse");
    assert_eq!(scene.ui[0].size(), (150.0, 18.0));
}

#[test]
fn test_ui_node_def_size_helper_stat_spread() {
    // 3 stats, row_height=20, row_gap=5 → height = 3*20 + 2*5 = 70
    // label_width=80, bar_width=120 → width = 200
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatSpread((
                    id: "sp",
                    stats: ["a", "b", "c"],
                    label_width: 80.0,
                    bar_width: 120.0,
                    row_height: 20.0,
                    row_gap: 5.0,
                )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("should parse");
    let (w, h) = scene.ui[0].size();
    assert!((w - 200.0).abs() < 1e-4, "width should be 200.0, got {w}");
    assert!((h - 70.0).abs() < 1e-4, "height should be 70.0, got {h}");
}

// ─── StatRadar UI node tests ───────────────────────────────────────────────────

#[test]
fn test_stat_radar_minimal_round_trip() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatRadar(( id: "radar", stats: ["hp", "mp"] )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("StatRadar minimal should parse");
    let UiNodeDef::StatRadar(radar) = &scene.ui[0] else { panic!("expected StatRadar variant") };
    assert_eq!(radar.id, "radar");
    assert_eq!(radar.stats, vec!["hp", "mp"]);
    assert_eq!(radar.grid_steps, 3);
    assert!((radar.outline_width - 2.0).abs() < 1e-4);
}

#[test]
fn test_stat_radar_full_fields() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatRadar((
                    id: "r1",
                    stats: ["a", "b", "c", "d", "e"],
                    size: (200.0, 200.0),
                    position: (10.0, 20.0),
                    absolute: true,
                    grid_steps: 4,
                    outline_width: 0.01,
                    fill_color: (0.1, 0.2, 0.3, 0.5),
                    outline_color: (1.0, 1.0, 1.0, 1.0),
                    grid_color: (0.5, 0.5, 0.5, 0.3),
                    background_color: (0.0, 0.0, 0.1, 0.9),
                )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("StatRadar full fields should parse");
    let UiNodeDef::StatRadar(radar) = &scene.ui[0] else { panic!("expected StatRadar variant") };
    assert_eq!(radar.stats.len(), 5);
    assert_eq!(radar.grid_steps, 4);
    assert!((radar.outline_width - 0.01).abs() < 1e-4);
    assert_eq!(radar.size, (200.0, 200.0));
    assert_eq!(radar.position, (10.0, 20.0));
    assert!(radar.absolute);
}

#[test]
fn test_stat_radar_unknown_field_is_error() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatRadar(( id: "r", stats: ["hp"], unknown_xyz: true )),
            ],
        )
    "#;
    let result: Result<GameSceneV2, _> = from_str(ron_str);
    assert!(result.is_err(), "unknown field on StatRadarDef should be a parse error");
}

#[test]
fn test_stat_radar_size_helper() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatRadar(( id: "r", stats: ["a"], size: (180.0, 180.0) )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("should parse");
    assert_eq!(scene.ui[0].size(), (180.0, 180.0));
}

#[test]
fn test_stat_radar_twelve_stats_round_trip() {
    let ron_str = r#"
        (
            schema_version: 1,
            entities: [],
            ui: [
                StatRadar((
                    id: "dodecagon",
                    stats: ["s0","s1","s2","s3","s4","s5","s6","s7","s8","s9","s10","s11"],
                )),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("12-stat StatRadar should parse");
    let UiNodeDef::StatRadar(radar) = &scene.ui[0] else { panic!("expected StatRadar") };
    assert_eq!(radar.stats.len(), 12);
    assert_eq!(radar.stats[11], "s11");
}

// ── Modifier schema tests ──────────────────────────────────────────────────────

#[test]
fn test_stat_catalog_with_modifiers_round_trip() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: {
                "speed": ( base: 10.0, min: 0.0, max: 10.0 ),
                "health": ( base: 100.0, min: 0.0, max: 100.0, soft_max: 125.0 ),
            },
            modifiers: {
                "speed_boost": (
                    stat: "speed",
                    kind: Multiplicative(1.5),
                    duration_secs: 10.0,
                    stack_rule: Add,
                ),
                "poison": (
                    stat: "health",
                    kind: Additive(-2.0),
                    duration_secs: 8.0,
                    stack_rule: Max,
                ),
                "overheal": (
                    stat: "health",
                    kind: Additive(25.0),
                    duration_secs: 15.0,
                    stack_rule: Add,
                ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("catalog with modifiers should parse");
    assert_eq!(catalog.modifiers.len(), 3);
    let boost = &catalog.modifiers["speed_boost"];
    assert_eq!(boost.stat, "speed");
    assert!(matches!(boost.kind, ironhold_core::schema::ModifierKind::Multiplicative(v) if v == 1.5));
    assert_eq!(boost.duration_secs, Some(10.0));
    assert!(matches!(boost.stack_rule, ironhold_core::schema::StackRule::Add));
    let poison = &catalog.modifiers["poison"];
    assert!(matches!(poison.stack_rule, ironhold_core::schema::StackRule::Max));
    assert_eq!(catalog.stats["health"].soft_max, Some(125.0));
    assert!(catalog.validate().is_ok());
}

#[test]
fn test_stat_catalog_permanent_modifier_round_trip() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: { "armor": ( base: 0.0, min: 0.0, max: 100.0 ) },
            modifiers: {
                "iron_skin": (
                    stat: "armor",
                    kind: Additive(20.0),
                ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("permanent modifier should parse");
    let m = &catalog.modifiers["iron_skin"];
    assert!(m.duration_secs.is_none(), "omitted duration_secs should default to None (permanent)");
    assert!(matches!(m.stack_rule, ironhold_core::schema::StackRule::Add), "omitted stack_rule should default to Add");
    assert!(catalog.validate().is_ok());
}

#[test]
fn test_stat_catalog_soft_max_validation() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: {
                "health": ( base: 100.0, min: 0.0, max: 100.0, soft_max: 80.0 ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_err(), "soft_max < max must fail validation");
}

#[test]
fn test_stat_catalog_modifier_references_undefined_stat_is_invalid() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: { "health": ( base: 100.0, max: 100.0 ) },
            modifiers: {
                "orphan": (
                    stat: "nonexistent",
                    kind: Additive(5.0),
                ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_err(), "modifier referencing unknown stat must fail validation");
}

#[test]
fn test_action_apply_modifier_parses() {
    use ironhold_core::schema::actions::Action;
    let ron_str = r#"ApplyModifier(modifier_key: "speed_boost")"#;
    let action: Action = from_str(ron_str).expect("ApplyModifier should parse");
    assert!(matches!(action, Action::ApplyModifier { modifier_key } if modifier_key == "speed_boost"));
}

#[test]
fn test_action_remove_modifier_parses() {
    use ironhold_core::schema::actions::Action;
    let ron_str = r#"RemoveModifier(modifier_key: "poison")"#;
    let action: Action = from_str(ron_str).expect("RemoveModifier should parse");
    assert!(matches!(action, Action::RemoveModifier { modifier_key } if modifier_key == "poison"));
}

#[test]
fn test_action_set_target_parses() {
    use ironhold_core::schema::actions::Action;
    let action: Action = from_str(r#"SetTarget("orc_01")"#).expect("SetTarget should parse");
    assert!(matches!(action, Action::SetTarget(ref id) if id == "orc_01"));
}

#[test]
fn test_action_clear_target_parses() {
    use ironhold_core::schema::actions::Action;
    let action: Action = from_str("ClearTarget").expect("ClearTarget should parse");
    assert!(matches!(action, Action::ClearTarget));
}

#[test]
fn test_action_toggle_own_nameplate_parses() {
    use ironhold_core::schema::actions::Action;
    let action: Action = from_str("ToggleOwnNameplate").expect("ToggleOwnNameplate should parse");
    assert!(matches!(action, Action::ToggleOwnNameplate));
}

#[test]
fn test_action_reset_to_spawn_parses() {
    use ironhold_core::schema::actions::Action;
    let action: Action = from_str(r#"ResetToSpawn("npc_01")"#).expect("ResetToSpawn should parse");
    assert!(matches!(action, Action::ResetToSpawn(ref id) if id == "npc_01"));
}

#[test]
fn test_action_camera_shake_parses() {
    use ironhold_core::schema::actions::Action;
    let action: Action = from_str("CameraShake(duration_secs: 0.4, intensity: 0.15)")
        .expect("CameraShake should parse");
    assert!(matches!(
        action,
        Action::CameraShake { duration_secs, intensity, seat: None }
            if (duration_secs - 0.4).abs() < 0.001 && (intensity - 0.15).abs() < 0.001
    ));
}

#[test]
fn test_action_camera_shake_with_seat_parses() {
    use ironhold_core::schema::actions::Action;
    let action: Action = from_str(r#"CameraShake(duration_secs: 0.4, intensity: 0.15, seat: "p2")"#)
        .expect("CameraShake with seat should parse");
    assert!(matches!(action, Action::CameraShake { seat, .. } if seat == SeatRef::from_index(1)));
    assert!(from_str::<Action>(r#"CameraShake(duration_secs: 0.4, intensity: 0.15, seat: "P2")"#).is_err(), "seat names are lowercase");
    assert!(from_str::<Action>("CameraShake(duration_secs: 0.4, intensity: 0.15, owner_player: 1)").is_err(), "owner_player was removed");
}

#[test]
fn test_action_set_camera_mode_parses() {
    use ironhold_core::schema::actions::Action;
    let action: Action = from_str(r#"SetCameraMode(mode: "cutscene_fixed")"#)
        .expect("SetCameraMode should parse");
    assert!(matches!(
        action,
        Action::SetCameraMode { ref mode, seat: None } if mode == "cutscene_fixed"
    ));

    let action: Action = from_str(r#"SetCameraMode(mode: "topdown", seat: "p2")"#)
        .expect("SetCameraMode with seat should parse");
    assert!(matches!(
        action,
        Action::SetCameraMode { ref mode, seat } if mode == "topdown" && seat == SeatRef::from_index(1)
    ));
    assert!(from_str::<Action>(r#"SetCameraMode(mode: "topdown", owner_player: 1)"#).is_err(), "owner_player was removed");
}

#[test]
fn test_modifier_kind_override_parses() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: { "strength": ( base: 10.0, max: 100.0 ) },
            modifiers: {
                "petrify": (
                    stat: "strength",
                    kind: Override(0.0),
                    stack_rule: Replace,
                ),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("Override modifier should parse");
    let m = &catalog.modifiers["petrify"];
    assert!(matches!(m.kind, ironhold_core::schema::ModifierKind::Override(v) if v == 0.0));
    assert!(matches!(m.stack_rule, ironhold_core::schema::StackRule::Replace));
    assert!(catalog.validate().is_ok());
}

// ── EffectDef / Action::SpawnEffect ──────────────────────────────────────────

#[test]
fn test_effect_def_full_fields_parse() {
    use ironhold_core::schema::catalog::{AssetCatalog, EffectDef};
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "hit_spark": (
                    particle_count: 12,
                    lifetime_secs: 0.4,
                    speed: 3.0,
                    speed_jitter: 0.8,
                    spread_deg: 180.0,
                    offset: (0.0, 1.0, 0.0),
                    size: 0.06,
                    size_end: 0.0,
                    color_start: (1.0, 0.8, 0.2, 1.0),
                    color_end:   (1.0, 0.1, 0.0, 0.0),
                    gravity: -4.0,
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("AssetCatalog with effects should parse");
    assert!(catalog.validate().is_ok());
    let def: &EffectDef = catalog.effects.get("hit_spark").expect("hit_spark should exist");
    assert_eq!(def.particle_count, 12);
    assert_eq!(def.lifetime_secs, 0.4);
    assert_eq!(def.speed, 3.0);
    assert_eq!(def.speed_jitter, 0.8);
    assert_eq!(def.spread_deg, 180.0);
    assert_eq!(def.offset, (0.0, 1.0, 0.0));
    assert_eq!(def.size, 0.06);
    assert_eq!(def.size_end, Some(0.0));
    assert_eq!(def.color_start, (1.0, 0.8, 0.2, 1.0));
    assert_eq!(def.color_end, (1.0, 0.1, 0.0, 0.0));
    assert_eq!(def.gravity, -4.0);
}

#[test]
fn test_effect_def_minimal_uses_defaults() {
    use ironhold_core::schema::catalog::AssetCatalog;
    // Only the required fields are present; all optional fields take their defaults.
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "minimal": (
                    lifetime_secs: 0.5,
                    color_start: (1.0, 0.5, 0.0, 1.0),
                    color_end:   (0.0, 0.0, 0.0, 0.0),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("minimal EffectDef should parse");
    assert!(catalog.validate().is_ok());
    let def = catalog.effects.get("minimal").unwrap();
    assert_eq!(def.particle_count, 12,  "default particle_count");
    assert_eq!(def.speed, 0.0,          "default speed");
    assert_eq!(def.speed_jitter, 0.0,   "default speed_jitter");
    assert_eq!(def.spread_deg, 180.0,   "default spread_deg");
    assert_eq!(def.offset, (0.0, 1.0, 0.0), "default offset");
    assert_eq!(def.emit_radius, 0.0,    "default emit_radius");
    assert_eq!(def.size, 0.06,          "default size");
    assert!(def.size_end.is_none(),     "default size_end is None");
    assert_eq!(def.size_jitter, 0.0,    "default size_jitter");
    assert!(def.color_mid.is_none(),    "default color_mid is None");
    assert_eq!(def.gravity, 0.0,        "default gravity");
    assert_eq!(def.turbulence, 0.0,     "default turbulence");
    assert!(def.sprite.is_none(),       "default sprite is None");
    assert!(!def.additive,              "default additive is false");
    assert_eq!(def.uv_distort,      0.0, "default uv_distort is 0.0");
    assert_eq!(def.uv_scroll_speed, 0.0, "default uv_scroll_speed is 0.0");
}

#[test]
fn test_effect_def_realism_fields_parse() {
    use ironhold_core::schema::catalog::AssetCatalog;
    // Verifies all four realism-enhancing fields (emit_radius, size_jitter, color_mid,
    // turbulence) parse correctly and are returned with the authored values.
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "campfire_fire": (
                    particle_count: 18,
                    lifetime_secs: 0.6,
                    speed: 1.7,
                    speed_jitter: 0.45,
                    spread_deg: 18.0,
                    emit_radius: 0.12,
                    offset: (0.0, 0.15, 0.0),
                    size: 0.11,
                    size_jitter: 0.04,
                    size_end: 0.0,
                    color_start: (1.0, 0.92, 0.55, 1.0),
                    color_mid:   (1.0, 0.45, 0.05, 1.0),
                    color_end:   (0.5, 0.04, 0.0,  0.0),
                    gravity: -0.6,
                    turbulence: 0.35,
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("campfire_fire effect should parse");
    assert!(catalog.validate().is_ok());
    let def = catalog.effects.get("campfire_fire").unwrap();
    assert_eq!(def.emit_radius, 0.12,   "emit_radius round-trip");
    assert_eq!(def.size_jitter, 0.04,   "size_jitter round-trip");
    assert_eq!(def.turbulence,  0.35,   "turbulence round-trip");
    let mid = def.color_mid.expect("color_mid should be Some");
    assert_eq!(mid.0, 1.0,  "color_mid red");
    assert_eq!(mid.1, 0.45, "color_mid green");
    assert_eq!(mid.2, 0.05, "color_mid blue");
    assert_eq!(mid.3, 1.0,  "color_mid alpha");
}

#[test]
fn test_effect_def_sprite_fields_parse() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "campfire_fire": (
                    lifetime_secs: 0.6,
                    color_start: (1.0, 0.9, 0.5, 1.0),
                    color_end:   (0.5, 0.04, 0.0, 0.0),
                    sprite: "particle/flame_03",
                    additive: true,
                    uv_distort: 0.55,
                    uv_scroll_speed: 0.35,
                ),
                "campfire_smoke": (
                    lifetime_secs: 2.2,
                    color_start: (0.35, 0.30, 0.28, 0.65),
                    color_end:   (0.55, 0.52, 0.50, 0.0),
                    sprite: "particle/smoke_04",
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("sprite fields should parse");
    assert!(catalog.validate().is_ok());
    let fire = catalog.effects.get("campfire_fire").unwrap();
    assert_eq!(fire.sprite.as_deref(), Some("particle/flame_03"), "sprite key round-trip");
    assert!(fire.additive,  "additive: true round-trip");
    assert_eq!(fire.uv_distort,      0.55, "uv_distort round-trip");
    assert_eq!(fire.uv_scroll_speed, 0.35, "uv_scroll_speed round-trip");
    let smoke = catalog.effects.get("campfire_smoke").unwrap();
    assert_eq!(smoke.sprite.as_deref(), Some("particle/smoke_04"), "smoke sprite key round-trip");
    assert!(!smoke.additive, "additive defaults to false");
    assert_eq!(smoke.uv_distort, 0.0,      "smoke uv_distort defaults to 0.0");
    assert_eq!(smoke.uv_scroll_speed, 0.0, "smoke uv_scroll_speed defaults to 0.0");
}

#[test]
fn test_effect_def_sprites_array_parses() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "campfire_body": (
                    lifetime_secs: 1.0,
                    color_start: (1.0, 0.52, 0.08, 0.0),
                    color_mid:   (1.0, 0.38, 0.04, 0.90),
                    color_end:   (0.55, 0.06, 0.0, 0.0),
                    sprites: ["particle/flame_01", "particle/flame_02", "particle/flame_03", "particle/flame_04"],
                    additive: true,
                    uv_distort: 0.50,
                    uv_scroll_speed: 0.55,
                ),
                "campfire_core": (
                    lifetime_secs: 0.8,
                    color_start: (1.0, 1.0, 0.88, 0.0),
                    color_mid:   (1.0, 0.80, 0.18, 1.0),
                    color_end:   (1.0, 0.28, 0.0,  0.0),
                    sprites: ["particle/flame_05", "particle/flame_06"],
                    additive: true,
                    uv_distort: 0.35,
                    uv_scroll_speed: 1.0,
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("sprites array should parse");
    assert!(catalog.validate().is_ok());

    let body = catalog.effects.get("campfire_body").unwrap();
    assert_eq!(body.sprites.len(), 4, "campfire_body sprites count");
    assert_eq!(body.sprites[0], "particle/flame_01");
    assert_eq!(body.sprites[3], "particle/flame_04");
    assert!(body.sprite.is_none(), "sprite field is None when sprites is used");

    let core = catalog.effects.get("campfire_core").unwrap();
    assert_eq!(core.sprites.len(), 2, "campfire_core sprites count");
    assert_eq!(core.sprites[0], "particle/flame_05");
    assert_eq!(core.sprites[1], "particle/flame_06");
}

#[test]
fn test_effect_def_particle_count_over_limit_fails_validation() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "too_many": (
                    particle_count: 300,
                    lifetime_secs: 0.5,
                    color_start: (1.0, 0.0, 0.0, 1.0),
                    color_end:   (0.0, 0.0, 0.0, 0.0),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("should parse (validation is post-parse)");
    let err = catalog.validate().expect_err("particle_count 300 must fail validation");
    assert!(err.contains("too_many"), "error must name the offending effect key");
    assert!(err.contains("300"),      "error must include the bad count");
    assert!(err.contains("256"),      "error must state the limit");
}

#[test]
fn test_effect_def_particle_count_at_limit_is_valid() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "at_limit": (
                    particle_count: 256,
                    lifetime_secs: 0.5,
                    color_start: (1.0, 0.0, 0.0, 1.0),
                    color_end:   (0.0, 0.0, 0.0, 0.0),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("should parse");
    assert!(catalog.validate().is_ok(), "particle_count == 256 must be valid");
}

#[test]
fn test_effect_def_unknown_field_is_error() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "typo": (
                    lifetime_secs: 0.5,
                    color_start: (1.0, 0.0, 0.0, 1.0),
                    color_end:   (0.0, 0.0, 0.0, 0.0),
                    particel_count: 10,
                ),
            },
        )
    "#;
    let result: Result<AssetCatalog, _> = from_str(ron_str);
    assert!(result.is_err(), "typo in EffectDef field must be rejected (deny_unknown_fields)");
}

#[test]
fn test_effect_def_multi_layer_parses() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "campfire_fire": (
                    layers: [
                        (
                            particle_count: 4,
                            lifetime_secs: 1.0,
                            spread_deg: 0.0,
                            emit_radius: 0.16,
                            offset: (0.0, 0.22, 0.0),
                            size: 0.65,
                            color_start: (1.0, 0.52, 0.08, 0.0),
                            color_mid:   (1.0, 0.42, 0.05, 1.0),
                            color_end:   (0.55, 0.06, 0.0, 0.0),
                            sprites: ["particle/flame_01", "particle/flame_02"],
                            additive: true,
                            uv_distort: 0.50,
                            uv_scroll_speed: 0.55,
                        ),
                        (
                            particle_count: 2,
                            lifetime_secs: 0.80,
                            spread_deg: 0.0,
                            emit_radius: 0.06,
                            offset: (0.0, 0.26, 0.0),
                            size: 0.28,
                            color_start: (1.0, 1.0, 0.88, 0.0),
                            color_end:   (1.0, 0.28, 0.0,  0.0),
                            sprites: ["particle/flame_05", "particle/flame_06"],
                            additive: true,
                            uv_distort: 0.35,
                            uv_scroll_speed: 1.00,
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("multi-layer EffectDef should parse");
    assert!(catalog.validate().is_ok(), "multi-layer effect should validate");
    let def = catalog.effects.get("campfire_fire").expect("campfire_fire key should exist");
    assert_eq!(def.layers.len(), 2, "two layers");
    assert_eq!(def.layers[0].particle_count, 4,  "layer[0] particle_count");
    assert_eq!(def.layers[0].lifetime_secs,  1.0, "layer[0] lifetime_secs");
    assert_eq!(def.layers[1].particle_count, 2,   "layer[1] particle_count");
    assert_eq!(def.layers[1].lifetime_secs,  0.80, "layer[1] lifetime_secs");
    assert_eq!(def.layers[1].uv_scroll_speed, 1.0, "layer[1] uv_scroll_speed");
}

#[test]
fn test_effect_def_multi_layer_validate_rejects_over_limit() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "overloaded": (
                    layers: [
                        (
                            particle_count: 300,
                            lifetime_secs: 1.0,
                            color_start: (1.0, 1.0, 1.0, 1.0),
                            color_end:   (1.0, 1.0, 1.0, 0.0),
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("should parse");
    let err = catalog.validate().expect_err("layer over 256 should fail validation");
    assert!(err.contains("layer[0]"), "error must identify layer index: {}", err);
}

#[test]
fn test_asset_catalog_with_no_effects_is_valid() {
    // Existing catalogs without an effects section must still parse and validate.
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            audio: {
                "bg_music": (path: "shared/audio/bg.mp3", volume: 0.3),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("catalog without effects should parse");
    assert!(catalog.validate().is_ok());
    assert!(catalog.effects.is_empty(), "effects should be empty when not specified");
}

#[test]
fn test_action_spawn_effect_with_entity_parses() {
    use ironhold_core::schema::actions::Action;
    let ron_str = r#"SpawnEffect(key: "hit_spark", entity: "{self}")"#;
    let action: Action = from_str(ron_str).expect("SpawnEffect with entity should parse");
    if let Action::SpawnEffect { key, entity, position } = action {
        assert_eq!(key, "hit_spark");
        assert_eq!(entity.as_deref(), Some("{self}"));
        assert!(position.is_none());
    } else {
        panic!("Expected SpawnEffect variant");
    }
}

#[test]
fn test_action_spawn_effect_with_position_parses() {
    use ironhold_core::schema::actions::Action;
    let ron_str = r#"SpawnEffect(key: "heal_burst", position: (1.0, 2.5, -3.0))"#;
    let action: Action = from_str(ron_str).expect("SpawnEffect with position should parse");
    if let Action::SpawnEffect { key, entity, position } = action {
        assert_eq!(key, "heal_burst");
        assert!(entity.is_none());
        assert_eq!(position, Some((1.0, 2.5, -3.0)));
    } else {
        panic!("Expected SpawnEffect variant");
    }
}

#[test]
fn test_action_spawn_effect_key_only_parses() {
    // Neither entity nor position given — valid RON (no-op with warning at runtime).
    use ironhold_core::schema::actions::Action;
    let ron_str = r#"SpawnEffect(key: "pickup_sparkle")"#;
    let action: Action = from_str(ron_str).expect("SpawnEffect with key only should parse");
    if let Action::SpawnEffect { key, entity, position } = action {
        assert_eq!(key, "pickup_sparkle");
        assert!(entity.is_none());
        assert!(position.is_none());
    } else {
        panic!("Expected SpawnEffect variant");
    }
}

#[test]
fn test_action_spawn_effect_in_state_machine_asset_parses() {
    // SpawnEffect must round-trip inside a full StateMachineAsset, as it would appear in state_machine.ron.
    let ron_str = r#"
        (
            schema_version: 1,
            global_on: [
                (
                    event: "entity.interacted:dummy_01",
                    do_actions: [
                        SpawnEffect(key: "hit_spark", entity: "dummy_01"),
                        ShowDamagePopup(entity: "dummy_01", amount: -25.0),
                    ],
                ),
            ],
        )
    "#;
    let fsm: StateMachineAsset = from_str(ron_str)
        .expect("StateMachineAsset with SpawnEffect should parse");
    assert!(fsm.validate().is_ok());
    let actions = &fsm.global_on[0].do_actions;
    assert_eq!(actions.len(), 2);
    assert!(matches!(&actions[0],
        ironhold_core::schema::actions::Action::SpawnEffect { key, .. } if key == "hit_spark"
    ));
}

// ── particles_demo project RON coverage ──────────────────────────────────────

#[test]
fn test_particles_demo_project_config_parses() {
    // particles_demo uses schema_version 3 with global_environment and
    // primitive_default_color — both added after the initial v2 schema.
    let ron_str = std::fs::read_to_string(
        "../../assets/projects/particles_demo/particles_demo.project.ron"
    ).expect("particles_demo.project.ron must be readable");
    let config: ProjectConfig = from_str(&ron_str)
        .expect("particles_demo.project.ron must parse without errors");
    assert_eq!(config.project_id.as_deref(), Some("particles_demo"));
    assert!(config.validate().is_ok(), "particles_demo project config must validate");
}

#[test]
fn test_particles_demo_prefab_catalog_parses_and_validates() {
    // Exercises the trigger_zone field on PrefabDef — the explosion_pad prefab
    // is a composite primitive (model: "", non-empty children) with trigger_zone set.
    let ron_str = std::fs::read_to_string(
        "../../assets/projects/particles_demo/prefabs/prefabs.ron"
    ).expect("particles_demo prefabs.ron must be readable");
    let catalog: PrefabCatalog = from_str(&ron_str)
        .expect("particles_demo prefabs.ron must parse without errors");
    assert!(catalog.validate().is_ok(), "particles_demo prefab catalog must validate");

    let pad = catalog.prefabs.get("explosion_pad")
        .expect("explosion_pad prefab must be present");
    assert!(pad.trigger_zone.is_some(),
        "explosion_pad must have trigger_zone set");
    assert_eq!(pad.trigger_zone.as_ref().unwrap().radius, 3.0,
        "explosion_pad trigger_zone radius must be 3.0");
    assert!(!pad.children.is_empty(),
        "explosion_pad must be a composite prefab (non-empty children)");
}

#[test]
fn test_effect_light_def_parses() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "campfire_fire": (
                    particle_count: 6,
                    lifetime_secs: 1.0,
                    color_start: (1.0, 0.5, 0.0, 1.0),
                    color_end:   (0.0, 0.0, 0.0, 0.0),
                    light: (
                        color: (1.0, 0.55, 0.15),
                        intensity: 8000.0,
                        range: 6.0,
                        fade_in_secs: 0.05,
                        fade_out_secs: 0.40,
                    ),
                ),
                "explosion_burst": (
                    particle_count: 20,
                    lifetime_secs: 1.1,
                    color_start: (1.0, 0.9, 0.4, 1.0),
                    color_end:   (0.0, 0.0, 0.0, 0.0),
                    light: (
                        color: (1.0, 0.85, 0.40),
                        intensity: 30000.0,
                        range: 12.0,
                        fade_in_secs: 0.0,
                        fade_out_secs: 0.60,
                        duration_secs: 0.8,
                    ),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("EffectDef with light block should parse");
    assert!(catalog.validate().is_ok());

    let campfire = catalog.effects.get("campfire_fire").unwrap();
    let light = campfire.light.as_ref().expect("campfire_fire should have a light block");
    assert_eq!(light.intensity, 8000.0);
    assert_eq!(light.range, 6.0);
    assert_eq!(light.fade_in_secs, 0.05);
    assert!(light.duration_secs.is_none(), "omitted duration_secs should be None");

    let explosion = catalog.effects.get("explosion_burst").unwrap();
    let elight = explosion.light.as_ref().expect("explosion_burst should have a light block");
    assert_eq!(elight.duration_secs, Some(0.8));
}

#[test]
fn test_effect_without_light_parses() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "hit_spark": (
                    particle_count: 8,
                    lifetime_secs: 0.5,
                    color_start: (1.0, 1.0, 0.0, 1.0),
                    color_end:   (0.0, 0.0, 0.0, 0.0),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("EffectDef without light block should parse");
    let def = catalog.effects.get("hit_spark").unwrap();
    assert!(def.light.is_none(), "light should default to None when omitted");
}

// ── Extended particle behaviour RON validation ────────────────────────────────

#[test]
fn test_layer_def_rotation_fields_parse() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "spin_test": (
                    layers: [
                        (
                            particle_count: 4,
                            lifetime_secs: 2.0,
                            rotation_start_deg: 45.0,
                            rotation_end_deg: 180.0,
                            color_start: (1.0, 1.0, 1.0, 1.0),
                            color_end:   (1.0, 1.0, 1.0, 0.0),
                        ),
                    ],
                ),
                "spin_speed": (
                    layers: [
                        (
                            particle_count: 8,
                            lifetime_secs: 1.5,
                            rotation_speed_deg: 90.0,
                            color_start: (1.0, 0.5, 0.0, 1.0),
                            color_end:   (1.0, 0.0, 0.0, 0.0),
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("rotation fields must parse");
    let spin = catalog.effects.get("spin_test").unwrap();
    assert_eq!(spin.layers[0].rotation_start_deg, 45.0);
    assert_eq!(spin.layers[0].rotation_end_deg, 180.0);
    assert_eq!(spin.layers[0].rotation_speed_deg, 0.0, "unset rotation_speed_deg must default to 0");

    let speed = catalog.effects.get("spin_speed").unwrap();
    assert_eq!(speed.layers[0].rotation_speed_deg, 90.0);
    assert_eq!(speed.layers[0].rotation_start_deg, 0.0, "unset rotation_start_deg must default to 0");
}

#[test]
fn test_layer_def_non_uniform_scale_fields_parse() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "tall_shard": (
                    layers: [
                        (
                            particle_count: 6,
                            lifetime_secs: 1.2,
                            size_x: 0.07,
                            size_y: 0.35,
                            size_x_end: 0.02,
                            color_start: (0.8, 0.95, 1.0, 1.0),
                            color_end:   (0.3, 0.6,  1.0, 0.0),
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("size_x/size_y fields must parse");
    let def = &catalog.effects.get("tall_shard").unwrap().layers[0];
    assert_eq!(def.size_x, Some(0.07));
    assert_eq!(def.size_y, Some(0.35));
    assert_eq!(def.size_x_end, Some(0.02));
    assert_eq!(def.size_y_end, None, "omitted size_y_end must be None");
}

#[test]
fn test_all_emitter_shapes_parse() {
    use ironhold_core::schema::catalog::{AssetCatalog, EmitterShape, LineAxis};
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "point_emitter": (
                    layers: [(particle_count: 1, lifetime_secs: 1.0,
                        color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                        emitter: Point,
                    )],
                ),
                "disc_emitter": (
                    layers: [(particle_count: 1, lifetime_secs: 1.0,
                        color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                        emitter: Disc(radius: 1.5),
                    )],
                ),
                "ring_emitter": (
                    layers: [(particle_count: 8, lifetime_secs: 1.0,
                        color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                        emitter: Ring(radius: 2.0),
                    )],
                ),
                "sphere_emitter": (
                    layers: [(particle_count: 4, lifetime_secs: 1.0,
                        color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                        emitter: Sphere(radius: 0.5),
                    )],
                ),
                "line_emitter": (
                    layers: [(particle_count: 6, lifetime_secs: 1.0,
                        color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                        emitter: Line(length: 3.0, axis: Y),
                    )],
                ),
                "arc_emitter": (
                    layers: [(particle_count: 5, lifetime_secs: 1.0,
                        color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                        emitter: Arc(radius: 1.0, angle_deg: 120.0),
                    )],
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("all EmitterShape variants must parse");

    let disc = &catalog.effects.get("disc_emitter").unwrap().layers[0];
    assert!(matches!(disc.emitter, EmitterShape::Disc { radius } if (radius - 1.5).abs() < 0.001));

    let ring = &catalog.effects.get("ring_emitter").unwrap().layers[0];
    assert!(matches!(ring.emitter, EmitterShape::Ring { radius } if (radius - 2.0).abs() < 0.001));

    let sphere = &catalog.effects.get("sphere_emitter").unwrap().layers[0];
    assert!(matches!(sphere.emitter, EmitterShape::Sphere { radius } if (radius - 0.5).abs() < 0.001));

    let line = &catalog.effects.get("line_emitter").unwrap().layers[0];
    assert!(matches!(&line.emitter, EmitterShape::Line { length, axis: LineAxis::Y } if (length - 3.0).abs() < 0.001));

    let arc = &catalog.effects.get("arc_emitter").unwrap().layers[0];
    assert!(matches!(&arc.emitter, EmitterShape::Arc { radius, angle_deg }
        if (radius - 1.0).abs() < 0.001 && (angle_deg - 120.0).abs() < 0.001));
}

#[test]
fn test_all_velocity_curves_parse() {
    use ironhold_core::schema::catalog::{AssetCatalog, VelocityCurve};
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "linear_vc": (layers: [(particle_count: 1, lifetime_secs: 1.0,
                    color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                    velocity_curve: Linear,
                )]),
                "ease_out_vc": (layers: [(particle_count: 1, lifetime_secs: 1.0,
                    color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                    velocity_curve: EaseOut,
                )]),
                "ease_in_vc": (layers: [(particle_count: 1, lifetime_secs: 1.0,
                    color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                    velocity_curve: EaseIn,
                )]),
                "pulse_vc": (layers: [(particle_count: 1, lifetime_secs: 1.0,
                    color_start: (1.0,1.0,1.0,1.0), color_end: (1.0,1.0,1.0,0.0),
                    velocity_curve: Pulse,
                )]),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("all VelocityCurve variants must parse");
    assert!(matches!(catalog.effects.get("linear_vc").unwrap().layers[0].velocity_curve, VelocityCurve::Linear));
    assert!(matches!(catalog.effects.get("ease_out_vc").unwrap().layers[0].velocity_curve, VelocityCurve::EaseOut));
    assert!(matches!(catalog.effects.get("ease_in_vc").unwrap().layers[0].velocity_curve, VelocityCurve::EaseIn));
    assert!(matches!(catalog.effects.get("pulse_vc").unwrap().layers[0].velocity_curve, VelocityCurve::Pulse));
}

#[test]
fn test_new_particle_fields_default_when_omitted() {
    // Existing RON without any new fields must still parse and produce correct defaults.
    use ironhold_core::schema::catalog::{AssetCatalog, EmitterShape, VelocityCurve};
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "legacy_spark": (
                    particle_count: 8,
                    lifetime_secs: 0.5,
                    speed: 3.0,
                    spread_deg: 90.0,
                    color_start: (1.0, 1.0, 0.5, 1.0),
                    color_end:   (1.0, 0.3, 0.0, 0.0),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("legacy effect without new fields must parse");
    // Validate via From<&EffectDef> (single-layer path).
    use ironhold_core::schema::catalog::LayerDef;
    let layer: LayerDef = catalog.effects.get("legacy_spark").unwrap().into();
    assert_eq!(layer.rotation_start_deg, 0.0);
    assert_eq!(layer.rotation_speed_deg, 0.0);
    assert!(layer.size_x.is_none());
    assert!(layer.size_y.is_none());
    assert!(matches!(layer.emitter, EmitterShape::Point));
    assert!(matches!(layer.velocity_curve, VelocityCurve::Linear));
    assert!(layer.flipbook.is_none());
}

#[test]
fn test_flipbook_def_parses_on_effect_def() {
    use ironhold_core::schema::catalog::{AssetCatalog, LayerDef};
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "sheet_burst": (
                    particle_count: 8,
                    lifetime_secs: 1.4,
                    speed: 0.4,
                    color_start: (1.0, 0.8, 0.3, 1.0),
                    color_end:   (0.4, 0.1, 0.0, 0.0),
                    sprite: "particle/explosion_4x4",
                    additive: true,
                    flipbook: (
                        cols: 4,
                        rows: 4,
                        fps: 12.0,
                        loop: false,
                    ),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("flipbook EffectDef must parse");
    let effect = catalog.effects.get("sheet_burst").unwrap();
    let fb = effect.flipbook.as_ref().expect("flipbook field must be Some");
    assert_eq!(fb.cols, 4);
    assert_eq!(fb.rows, 4);
    assert!((fb.fps - 12.0).abs() < 0.001);
    assert!(!fb.r#loop);

    // From<&EffectDef> must copy flipbook into LayerDef
    let layer: LayerDef = effect.into();
    let layer_fb = layer.flipbook.as_ref().expect("LayerDef must inherit flipbook");
    assert_eq!(layer_fb.cols, 4);
    assert_eq!(layer_fb.rows, 4);
}

#[test]
fn test_flipbook_def_loop_true() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "loop_burst": (
                    particle_count: 4,
                    lifetime_secs: 2.0,
                    color_start: (1.0, 0.7, 0.2, 0.9),
                    color_end:   (0.3, 0.1, 0.0, 0.0),
                    sprite: "particle/explosion_4x4",
                    additive: true,
                    flipbook: (
                        cols: 4,
                        rows: 4,
                        fps: 8.0,
                        loop: true,
                    ),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("looping flipbook must parse");
    let fb = catalog.effects.get("loop_burst").unwrap()
        .flipbook.as_ref().unwrap();
    assert!(fb.r#loop);
}

#[test]
fn test_flipbook_on_layer_def() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "multi_flipbook": (
                    layers: [
                        (
                            particle_count: 6,
                            lifetime_secs: 1.0,
                            color_start: (1.0, 0.5, 0.1, 1.0),
                            color_end:   (0.2, 0.0, 0.0, 0.0),
                            sprite: "particle/explosion_4x4",
                            additive: true,
                            flipbook: (cols: 4, rows: 4, fps: 16.0),
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("flipbook in LayerDef must parse");
    let layer = &catalog.effects.get("multi_flipbook").unwrap().layers[0];
    let fb = layer.flipbook.as_ref().expect("layer flipbook must be Some");
    assert_eq!(fb.cols, 4);
    assert_eq!(fb.rows, 4);
    assert!(!fb.r#loop, "default loop must be false");
}

#[test]
fn test_flipbook_and_uv_distort_is_validation_error_single_layer() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "bad_combo": (
                    particle_count: 4,
                    lifetime_secs: 1.0,
                    color_start: (1.0, 0.5, 0.1, 1.0),
                    color_end:   (0.2, 0.0, 0.0, 0.0),
                    sprite: "particle/explosion_4x4",
                    additive: true,
                    uv_distort: 0.4,
                    flipbook: (cols: 4, rows: 4, fps: 12.0),
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("parse should succeed; validation catches the error");
    let err = catalog.validate().expect_err("flipbook + uv_distort must fail validation");
    assert!(err.contains("flipbook") && err.contains("uv_distort"), "error message: {err}");
}

#[test]
fn test_flipbook_and_uv_distort_is_validation_error_in_layer() {
    use ironhold_core::schema::catalog::AssetCatalog;
    let ron_str = r#"
        (
            schema_version: 1,
            effects: {
                "bad_layer": (
                    layers: [
                        (
                            particle_count: 4,
                            lifetime_secs: 1.0,
                            color_start: (1.0, 0.5, 0.1, 1.0),
                            color_end:   (0.2, 0.0, 0.0, 0.0),
                            sprite: "particle/explosion_4x4",
                            additive: true,
                            uv_distort: 0.3,
                            flipbook: (cols: 2, rows: 2, fps: 8.0),
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: AssetCatalog = from_str(ron_str).expect("parse should succeed");
    let err = catalog.validate().expect_err("flipbook + uv_distort in layer must fail");
    assert!(err.contains("flipbook") && err.contains("uv_distort"), "error: {err}");
}

// ── SceneEntityDef stat_overrides ─────────────────────────────────────────────

#[test]
fn test_scene_entity_def_stat_overrides_parse() {
    let ron_str = r#"
        (
            schema_version: 2,
            entities: [
                (
                    id: "orc_wounded",
                    prefab: "enemy_orc_melee",
                    transform: (),
                    stat_overrides: { "health": 30 },
                ),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).unwrap();
    let entity = &scene.entities[0];
    assert_eq!(entity.id, "orc_wounded");
    assert_eq!(entity.stat_overrides.get("health"), Some(&30.0f32));
}

#[test]
fn test_scene_entity_def_stat_overrides_empty_by_default() {
    let ron_str = r#"
        (
            schema_version: 2,
            entities: [
                ( id: "orc_01", prefab: "enemy_orc_melee", transform: () ),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).unwrap();
    assert!(scene.entities[0].stat_overrides.is_empty(), "stat_overrides must default to empty");
}

#[test]
fn test_scene_entity_def_multiple_stat_overrides_parse() {
    let ron_str = r#"
        (
            schema_version: 2,
            entities: [
                (
                    id: "boss",
                    prefab: "enemy_orc_melee",
                    transform: (),
                    stat_overrides: { "health": 200, "mana": 50 },
                ),
            ],
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).unwrap();
    let overrides = &scene.entities[0].stat_overrides;
    assert_eq!(overrides.get("health"), Some(&200.0f32));
    assert_eq!(overrides.get("mana"), Some(&50.0f32));
}
#[test]
fn test_scene_target_indicator_parses() {
    let ron_str = r#"
        (
            schema_version: 2,
            target_indicator: (
                texture: "target_ring",
                radius: 1.2,
                color: (0.3, 0.8, 1.0, 0.75),
                offset_y: 0.05,
            ),
        )
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("target_indicator must parse");
    let ind = scene.target_indicator.as_ref().expect("target_indicator must be Some");
    assert_eq!(ind.texture, "target_ring");
    assert!((ind.radius - 1.2).abs() < 0.001);
    assert_eq!((ind.color.0 * 10.0).round() as i32, 3); // 0.3
    assert!((ind.offset_y - 0.05).abs() < 0.001);
}

#[test]
fn test_scene_no_target_indicator_defaults_to_none() {
    let ron_str = r#"
        (schema_version: 2)
    "#;
    let scene: GameSceneV2 = from_str(ron_str).expect("bare scene must parse");
    assert!(scene.target_indicator.is_none(), "omitting target_indicator must default to None");
}

// InputMap tests — `forward`/`backward`/`left`/`right`/`strafe_left`/`strafe_right`/`jump` used
// to be the only 7 fields on `InputMap` with no `#[serde(default)]`, unlike every other field on
// the struct — so a partial `inputs:` block authored only to set e.g. `gamepad_index` hard-failed
// RON parsing with a confusing "missing field `forward`" error instead of falling back to
// WASD/Space like every other omitted field does. `InputMap::default()` (`schema/player.rs`) is
// built from these same per-field default fns, so there is no separate hand-maintained copy for
// these defaults to drift against.

#[test]
fn test_input_map_empty_defaults_to_wasd_space() {
    let ron_str = "()";
    let inputs: InputMap = from_str(ron_str).expect("a fully-empty inputs: block must parse");
    assert_eq!(inputs.forward.as_deref(), Some("KeyW"));
    assert_eq!(inputs.backward.as_deref(), Some("KeyS"));
    assert_eq!(inputs.left.as_deref(), Some("KeyA"));
    assert_eq!(inputs.right.as_deref(), Some("KeyD"));
    assert_eq!(inputs.strafe_left, None);
    assert_eq!(inputs.strafe_right, None);
    assert_eq!(inputs.jump.as_deref(), Some("Space"));
}

/// The bug's own real-world repro: a designer authoring `inputs: (gamepad_index: 0)` purely to
/// set a controller seed, without repeating every keyboard binding just to satisfy the parser.
#[test]
fn test_input_map_partial_gamepad_only_still_parses() {
    let ron_str = "(gamepad_index: 0)";
    let inputs: InputMap = from_str(ron_str)
        .expect("a partial inputs: block authoring only gamepad_index must parse, not hard-fail");
    assert_eq!(inputs.gamepad_index, Some(0));
    // Every omitted keyboard field must fall back to the same WASD/Space scheme
    // `InputMap::default()` uses for a fully-omitted `inputs:` block.
    assert_eq!(inputs.forward.as_deref(), Some("KeyW"));
    assert_eq!(inputs.backward.as_deref(), Some("KeyS"));
    assert_eq!(inputs.left.as_deref(), Some("KeyA"));
    assert_eq!(inputs.right.as_deref(), Some("KeyD"));
    assert_eq!(inputs.strafe_left, None);
    assert_eq!(inputs.strafe_right, None);
    assert_eq!(inputs.jump.as_deref(), Some("Space"));
}

/// `impl Default for InputMap`'s fn-backed fields structurally can't drift from their
/// `#[serde(default = ...)]` counterparts (both call the same fn) -- but its hand-written
/// `None` literals (`strafe_left`/`strafe_right`, `gamepad_index`, `look_left`/`right`/`up`/`down`) are matched against bare
/// `#[serde(default)]` only by convention, not by construction. If a future field ever gained a
/// `Some(...)`-returning default fn without `impl Default` being updated to match, this is the
/// one test that would catch it (debug-detective finding, `input_map_defaults` review).
/// `InputMap` derives no `PartialEq`, so this is field-by-field rather than one `assert_eq!`.
#[test]
fn test_input_map_default_impl_matches_fully_empty_ron() {
    let from_ron: InputMap = from_str("()").expect("a fully-empty inputs: block must parse");
    let from_default = InputMap::default();
    assert_eq!(from_ron.forward, from_default.forward);
    assert_eq!(from_ron.backward, from_default.backward);
    assert_eq!(from_ron.left, from_default.left);
    assert_eq!(from_ron.right, from_default.right);
    assert_eq!(from_ron.strafe_left, from_default.strafe_left);
    assert_eq!(from_ron.strafe_right, from_default.strafe_right);
    assert_eq!(from_ron.jump, from_default.jump);
    assert_eq!(from_ron.run, from_default.run);
    assert_eq!(from_ron.interact, from_default.interact);
    assert_eq!(from_ron.strafe_mouse_button, from_default.strafe_mouse_button);
    assert_eq!(from_ron.target_next, from_default.target_next);
    assert_eq!(from_ron.target_range, from_default.target_range);
    assert_eq!(from_ron.gamepad_index, from_default.gamepad_index);
    assert_eq!(from_ron.gamepad_jump, from_default.gamepad_jump);
    assert_eq!(from_ron.gamepad_run, from_default.gamepad_run);
    assert_eq!(from_ron.gamepad_interact, from_default.gamepad_interact);
    assert_eq!(from_ron.gamepad_target_next, from_default.gamepad_target_next);
    assert_eq!(from_ron.gamepad_deadzone, from_default.gamepad_deadzone);
    assert_eq!(from_ron.look_left, from_default.look_left);
    assert_eq!(from_ron.look_right, from_default.look_right);
    assert_eq!(from_ron.look_up, from_default.look_up);
    assert_eq!(from_ron.look_down, from_default.look_down);
}

/// Explicitly-authored keyboard fields must still override the default, proving this is a real
/// default (only applied when the field is absent), not a hardcoded post-parse overwrite.
#[test]
fn test_input_map_explicit_keys_override_defaults() {
    let ron_str = r#"(forward: "ArrowUp", jump: "Enter")"#;
    let inputs: InputMap = from_str(ron_str).expect("must parse");
    assert_eq!(inputs.forward.as_deref(), Some("ArrowUp"));
    assert_eq!(inputs.jump.as_deref(), Some("Enter"));
    // Untouched fields still default.
    assert_eq!(inputs.backward.as_deref(), Some("KeyS"));
    assert_eq!(inputs.left.as_deref(), Some("KeyA"));
}

/// `input_strafe_bindings.md`: a bare `None` unbinds a key field (and `implicit_some` keeps the
/// plain `"KeyW"` form working in the same block), while an authored strafe key parses as bound.
#[test]
fn test_input_map_none_unbinds_and_authored_strafe_binds() {
    let inputs: InputMap = from_str(r#"(forward: None, left: "ArrowLeft", strafe_left: "KeyQ")"#)
        .expect("None and bare key strings must both parse for Option<String> key fields");
    assert_eq!(inputs.forward, None, "`forward: None` must unbind, not fall back to the default");
    assert_eq!(inputs.left.as_deref(), Some("ArrowLeft"));
    assert_eq!(inputs.strafe_left.as_deref(), Some("KeyQ"));
    assert_eq!(inputs.strafe_right, None, "an omitted strafe key stays unbound");
    assert_eq!(inputs.backward.as_deref(), Some("KeyS"), "an omitted key still takes its default");
}

// ── `controls:` schemes: authored > scheme default > engine default (first_person_starter.md) ──

/// Source of a layered binding by field name, for the `sources` map `inspect` prints.
fn binding_source(inputs: &InputMap, field: &str) -> ironhold_core::schema::player::BindingSource {
    *inputs.sources.get(field).unwrap_or_else(|| panic!("no source recorded for {field}"))
}

#[test]
fn test_controls_first_person_supplies_its_defaults() {
    use ironhold_core::schema::player::{BindingSource, ControlScheme, RunMode};
    let inputs: InputMap = from_str("(controls: FirstPerson)").expect("must parse");
    assert_eq!(inputs.controls, ControlScheme::FirstPerson);
    assert_eq!(inputs.left, None, "FirstPerson leaves the turn keys unbound");
    assert_eq!(inputs.right, None);
    assert_eq!(inputs.strafe_left.as_deref(), Some("KeyA"));
    assert_eq!(inputs.strafe_right.as_deref(), Some("KeyD"));
    assert_eq!(inputs.strafe_mouse_button, None, "left mouse is the fire button");
    assert_eq!(inputs.run_mode, RunMode::Hold);
    // Fields the scheme has no opinion on keep the engine defaults.
    assert_eq!(inputs.forward.as_deref(), Some("KeyW"));
    assert_eq!(inputs.jump.as_deref(), Some("Space"));
    assert_eq!(binding_source(&inputs, "strafe_left"), BindingSource::Scheme(ControlScheme::FirstPerson));
    assert_eq!(binding_source(&inputs, "run_mode"), BindingSource::Scheme(ControlScheme::FirstPerson));
    assert_eq!(binding_source(&inputs, "forward"), BindingSource::Default);
}

#[test]
fn test_controls_third_person_is_exactly_the_engine_default() {
    use ironhold_core::schema::player::{ControlScheme, RunMode};
    let explicit: InputMap = from_str("(controls: ThirdPerson)").expect("must parse");
    let omitted: InputMap = from_str("()").expect("must parse");
    let default = InputMap::default();
    for inputs in [&explicit, &omitted, &default] {
        assert_eq!(inputs.controls, ControlScheme::ThirdPerson);
        assert_eq!(inputs.left.as_deref(), Some("KeyA"));
        assert_eq!(inputs.right.as_deref(), Some("KeyD"));
        assert_eq!(inputs.strafe_left, None);
        assert_eq!(inputs.strafe_right, None);
        assert_eq!(inputs.strafe_mouse_button.as_deref(), Some("Left"));
        assert_eq!(inputs.run_mode, RunMode::Toggle);
    }
}

/// The reason `InputMapDef` exists: under `implicit_some` a plain `Option<String>` cannot tell an
/// omitted field from a written `None`, so `strafe_left: None` would silently get the scheme's key
/// back. A written `None` must stay unbound, and a written key must replace the scheme's.
#[test]
fn test_controls_authored_fields_beat_the_scheme() {
    use ironhold_core::schema::player::{BindingSource, RunMode};
    let inputs: InputMap = from_str(
        r#"(controls: FirstPerson, strafe_left: None, strafe_right: "KeyE", left: "KeyZ", run_mode: Toggle)"#,
    )
    .expect("must parse");
    assert_eq!(inputs.strafe_left, None, "a written `None` must stay unbound under a scheme");
    assert_eq!(inputs.strafe_right.as_deref(), Some("KeyE"), "a written key replaces the scheme's");
    assert_eq!(inputs.left.as_deref(), Some("KeyZ"));
    assert_eq!(inputs.run_mode, RunMode::Toggle);
    assert_eq!(binding_source(&inputs, "strafe_left"), BindingSource::Authored);
    assert_eq!(binding_source(&inputs, "strafe_right"), BindingSource::Authored);
    assert_eq!(binding_source(&inputs, "run_mode"), BindingSource::Authored);
    assert_eq!(inputs.right, None, "an unwritten field still takes the scheme's default");
}

#[test]
fn test_controls_unknown_scheme_name_is_a_parse_error() {
    let result: Result<InputMap, _> = from_str("(controls: SideScroll)");
    assert!(result.is_err(), "SideScroll is deliberately not a scheme yet");
}

/// `InputMap` now carries `#[serde(deny_unknown_fields)]` -- added alongside the 7 new per-field
/// defaults, since defaulting a field also silently drops a typo'd version of it (e.g.
/// `frward: "KeyT"` used to hard-fail as "missing field `forward`"; post-fix it would otherwise
/// have silently parsed with `forward` at its WASD default and the typo'd key going nowhere).
/// This is the same `deny_unknown_fields` convention `InputMap`'s own container,
/// `PrefabComponents`, already uses (`schema/catalog.rs`) -- it does not propagate into a nested
/// struct on its own, so `InputMap` needs its own attribute (debug-detective finding).
#[test]
fn test_input_map_rejects_unknown_field() {
    let ron_str = r#"(frward: "ArrowUp")"#;
    let result: Result<InputMap, _> = from_str(ron_str);
    assert!(result.is_err(), "a typo'd field name must be a parse error, not silently dropped");
}

/// The bug's real designer-facing path, not just `InputMap` standalone: a partial `inputs:`
/// block authored on a real player prefab, behind `PrefabComponents`'s own
/// `#[serde(deny_unknown_fields)]`. Models `entity_logic_demo/prefabs/prefabs.ron`'s own
/// gamepad-controller-input playtest aid, which authors exactly this shape.
#[test]
fn test_prefab_catalog_partial_inputs_block_parses() {
    let ron_str = r#"
        (
            schema_version: 2,
            prefabs: {
                "player": (
                    kind: Primitive,
                    model: "",
                    shape: Capsule3d,
                    components: (
                        tags: ["player"],
                        inputs: (
                            gamepad_index: 0,
                        ),
                    ),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = from_str(ron_str)
        .expect("a player prefab with a partial inputs: block must parse");
    let inputs = catalog.prefabs["player"].components.inputs.as_ref()
        .expect("inputs must be Some");
    assert_eq!(inputs.gamepad_index, Some(0));
    assert_eq!(inputs.forward.as_deref(), Some("KeyW"));
    assert_eq!(inputs.jump.as_deref(), Some("Space"));
}

/// D1: `StatCatalog.stats` is an `IndexMap`, so the order stats are written in `stats.ron` is the
/// order they load in (`LoadedStats` keeps it) and therefore the order same-frame stat threshold /
/// modifier-expiry events fire in. This is the contract designers rely on ("put `health` above
/// `mana`") — a plain `HashMap` here would silently turn declaration order into hash order.
#[test]
fn test_stat_catalog_preserves_declaration_order() {
    let ron_str = r#"
        (
            schema_version: 1,
            stats: {
                "zeta":  (base: 1.0, max: 1.0),
                "alpha": (base: 1.0, max: 1.0),
                "mid":   (base: 1.0, max: 1.0),
            },
        )
    "#;
    let catalog: StatCatalog = from_str(ron_str).expect("stats.ron with three stats should parse");
    let keys: Vec<&str> = catalog.stats.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec!["zeta", "alpha", "mid"],
        "stats must load in the order they are declared in stats.ron, not hash or alphabetical order"
    );
}

/// `walk_ui_nodes` is the only sanctioned way to visit `scene.ui` (nested `Group`s must not blind
/// a consumer). With no nesting variant yet it must behave exactly like a flat top-level scan.
#[test]
fn test_walk_ui_nodes_matches_flat_order_without_nesting() {
    let ron_str = r#"[ Label((id: "a")), Rect((id: "b")), Label((id: "c")) ]"#;
    let ui: Vec<UiNodeDef> = from_str(ron_str).expect("flat ui list should parse");
    let ids: Vec<&str> = walk_ui_nodes(&ui).map(UiNodeDef::id).collect();
    assert_eq!(ids, vec!["a", "b", "c"]);
    assert_eq!(walk_ui_nodes(&ui).count(), ui.len());
    assert_eq!(walk_ui_nodes(&[]).count(), 0);
}

/// Diagnostics name a node by path, never by an empty id or a bare index (plan R9/R18).
#[test]
fn test_walk_ui_nodes_pathed_reports_ui_paths() {
    let ron_str = r#"[ Label((id: "a")), Label((id: "b")) ]"#;
    let ui: Vec<UiNodeDef> = from_str(ron_str).expect("flat ui list should parse");
    let paths: Vec<String> = walk_ui_nodes_pathed(&ui).map(|(p, _)| p.to_string()).collect();
    assert_eq!(paths, vec!["ui[0]", "ui[1]"]);
    assert_eq!(UiPath(vec![2, 0, 1]).to_string(), "ui[2].children[0].children[1]");
    assert_eq!(MAX_UI_DEPTH, 16);
}

// ── Group (nestable flexbox layout node) ───────────────────────────────────────────────────

fn nested_ui() -> Vec<UiNodeDef> {
    from_str(r#"[
        Label((id: "a")),
        Group((children: [
            Label((id: "b")),
            Group((children: [ Label((id: "c")) ])),
            Label((id: "d")),
        ])),
        Label((id: "e")),
    ]"#).expect("nested ui list should parse")
}

#[test]
fn test_group_defaults_and_unknown_field_rejected() {
    let ui: Vec<UiNodeDef> = from_str(r#"[ Group((children: [])) ]"#).expect("minimal Group should parse");
    let UiNodeDef::Group(g) = &ui[0] else { panic!("expected Group") };
    assert_eq!(g.id, "");
    assert_eq!(g.gap, 0.0);
    assert_eq!(g.padding, 0.0);
    assert!(!g.clip && !g.absolute);
    assert!(g.background_color.is_none());
    assert!(from_str::<Vec<UiNodeDef>>(r#"[ Group((children: [], size: (10.0, 10.0))) ]"#).is_err(),
        "Groups use width/height, not size: - deny_unknown_fields must reject `size`");
}

#[test]
fn test_walk_ui_nodes_is_preorder_over_nested_groups() {
    let ui = nested_ui();
    let ids: Vec<&str> = walk_ui_nodes(&ui).map(UiNodeDef::id).collect();
    assert_eq!(ids, vec!["a", "", "b", "", "c", "d", "e"]);
    let paths: Vec<String> = walk_ui_nodes_pathed(&ui).map(|(p, _)| p.to_string()).collect();
    assert_eq!(paths, vec![
        "ui[0]", "ui[1]", "ui[1].children[0]", "ui[1].children[1]",
        "ui[1].children[1].children[0]", "ui[1].children[2]", "ui[2]",
    ]);
}

/// A top-level node is depth 1 and nodes at depth 17+ are neither walked nor spawned.
#[test]
fn test_walk_ui_nodes_stops_at_max_depth() {
    fn chain(depth: usize) -> UiNodeDef {
        let mut node: UiNodeDef = from_str(r#"Label((id: "leaf"))"#).unwrap();
        for _ in 1..depth {
            let ron_str = r#"Group((children: []))"#;
            let UiNodeDef::Group(mut g) = from_str::<UiNodeDef>(ron_str).unwrap() else { unreachable!() };
            g.children.push(node);
            node = UiNodeDef::Group(g);
        }
        node
    }
    // A leaf nested inside 15 groups sits at depth 16: still walked.
    assert_eq!(walk_ui_nodes(&[chain(16)]).count(), 16);
    assert_eq!(walk_ui_nodes(&[chain(16)]).last().map(UiNodeDef::id), Some("leaf"));
    // One level deeper (leaf at depth 17) is dropped; the 16 groups remain.
    assert_eq!(walk_ui_nodes(&[chain(17)]).count(), 16);
    assert!(walk_ui_nodes(&[chain(17)]).all(|n| n.id() != "leaf"));
}

fn scene_with_ui(ui_ron: &str) -> GameSceneV2 {
    from_str(&format!("(schema_version: 2, entities: [], ui: [{ui_ron}])")).expect("scene should parse")
}

#[test]
fn test_scene_validate_allows_idless_groups_but_not_idless_leaves() {
    let ok = scene_with_ui(r#"Group((children: [ Label((id: "a")) ])), Group((children: [])),"#);
    ok.validate().expect("id-less Groups are pure layout wrappers and must pass; multiple \"\" ids are not duplicates");

    let err = scene_with_ui(r#"Group((children: [ Label((id: "")) ])),"#).validate().unwrap_err();
    assert!(err.contains("ui[0].children[0]") && err.contains("empty id"), "got: {err}");
}

#[test]
fn test_scene_validate_detects_duplicate_ids_across_nesting() {
    let err = scene_with_ui(r#"Label((id: "x")), Group((children: [ Label((id: "x")) ])),"#).validate().unwrap_err();
    assert!(err.contains("Duplicate UI element id") && err.contains("\"x\"") && err.contains("ui[1].children[0]"), "got: {err}");
}

// ── Group layout diagnostics (shared by the engine's load-time warn! and `ironhold validate`) ──

fn diag_kinds(ui_ron: &str) -> Vec<(&'static str, UiDiagnosticSeverity, String)> {
    ui_layout_diagnostics(&scene_with_ui(ui_ron))
        .into_iter()
        .map(|d| (d.kind, d.severity, d.message))
        .collect()
}

#[test]
fn test_group_diagnostics_clean_layout_reports_nothing() {
    assert!(diag_kinds(r#"Group((width: Percent(100.0), height: Px(50.0), justify_content: SpaceBetween, gap: 4.0,
        children: [ Label((id: "a")), Group((children: [ Label((id: "b")) ])) ])),"#).is_empty());
    assert!(diag_kinds(r#"Label((id: "a")),"#).is_empty(), "scenes without Groups must stay silent");
}

#[test]
fn test_group_diagnostics_inert_justify_content_on_auto_main_axis() {
    let d = diag_kinds(r#"Group((justify_content: SpaceBetween, children: [ Label((id: "a")) ])),"#);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].0, "inert_justify_content");
    assert_eq!(d[0].1, UiDiagnosticSeverity::Warning);
    assert!(d[0].2.contains("ui[0]"), "message must name the node by path: {}", d[0].2);
    // Column groups distribute along the height, so a Percent width alone does not help.
    let d = diag_kinds(r#"Group((flex_direction: Column, justify_content: SpaceEvenly, width: Px(100.0), children: [])),"#);
    assert_eq!(d.iter().filter(|x| x.0 == "inert_justify_content").count(), 1, "{d:?}");
}

#[test]
fn test_group_diagnostics_inert_clip_and_collapsed_group() {
    let d = diag_kinds(r#"Group((clip: true, children: [ Label((id: "a")) ])),"#);
    assert_eq!(d.iter().map(|x| x.0).collect::<Vec<_>>(), vec!["inert_clip"]);
    let d = diag_kinds(r#"Group((children: [ Label((id: "a", absolute: true)), Label((id: "b", absolute: true)) ])),"#);
    assert_eq!(d.iter().map(|x| x.0).collect::<Vec<_>>(), vec!["collapsed_group"]);
    // One flowing child is enough to give the group a size.
    assert!(diag_kinds(r#"Group((children: [ Label((id: "a", absolute: true)), Label((id: "b")) ])),"#).is_empty());
}

#[test]
fn test_group_diagnostics_percent_under_auto_parent() {
    let nested = diag_kinds(r#"Group((children: [ Group((width: Percent(50.0), children: [])) ])),"#);
    assert!(nested.iter().any(|x| x.0 == "percent_under_auto" && x.2.contains("ui[0].children[0]")), "{nested:?}");
    // Definite parent: fine.
    assert!(diag_kinds(r#"Group((width: Px(200.0), children: [ Group((width: Percent(50.0), children: [])) ])),"#).is_empty());
    // Top level (the window) is always definite.
    assert!(diag_kinds(r#"Group((width: Percent(100.0), height: Percent(100.0), children: [])),"#).is_empty());
    // Directly inside ui_panel: with no width/height.
    let scene: GameSceneV2 = from_str(r#"(schema_version: 2, entities: [], ui_panel: (),
        ui: [ Group((width: Percent(100.0), children: [])) ])"#).expect("scene with ui_panel should parse");
    assert!(ui_layout_diagnostics(&scene).iter().any(|d| d.kind == "percent_under_auto"));
}

#[test]
fn test_group_diagnostics_invalid_values_are_errors() {
    let d = diag_kinds(r#"Group((gap: -1.0, padding: -2.0, width: Px(-5.0), height: Percent(-1.0), children: [])),"#);
    assert_eq!(d.iter().filter(|x| x.0 == "invalid_group_value").count(), 4, "{d:?}");
    assert!(d.iter().filter(|x| x.0 == "invalid_group_value").all(|x| x.1 == UiDiagnosticSeverity::Error));
}

#[test]
fn test_group_diagnostics_nested_panels_and_depth_cap() {
    let d = diag_kinds(r#"Group((width: Px(100.0), children: [ ActionBar((id: "bar", slots: [])) ])),"#);
    let nested = d.iter().find(|x| x.0 == "panel_nested_in_group").expect("nested ActionBar must warn");
    assert!(nested.2.contains("top-level ui:") && nested.2.contains("ui[0].children[0]"), "{}", nested.2);

    // 16 groups deep with a child below the cap: the deepest group's children never spawn.
    let mut ron_str = String::from(r#"Label((id: "leaf"))"#);
    for _ in 0..16 {
        ron_str = format!("Group((width: Px(10.0), height: Px(10.0), children: [ {ron_str} ]))");
    }
    let d = diag_kinds(&format!("{ron_str},"));
    let exceeded: Vec<_> = d.iter().filter(|x| x.0 == "ui_depth_exceeded").collect();
    assert_eq!(exceeded.len(), 1, "{d:?}");
    assert_eq!(exceeded[0].1, UiDiagnosticSeverity::Error);
}

/// Nests `leaf_ron` inside `groups` Groups (a Group with explicit sizes, so no unrelated
/// diagnostics fire).
fn nested_group_ron(groups: usize, leaf_ron: &str) -> String {
    let mut ron_str = leaf_ron.to_string();
    for _ in 0..groups {
        ron_str = format!("Group((width: Px(10.0), height: Px(10.0), children: [ {ron_str} ]))");
    }
    format!("{ron_str},")
}

/// Boundary pairs for the depth cap, so an off-by-one in the diagnostics (which must agree with
/// the walker and the spawner) fails in BOTH directions: 15 groups + a leaf puts the leaf at
/// depth 16 (kept, no error); 16 groups + a leaf puts it at depth 17 (dropped, one error on the
/// 16th group).
#[test]
fn test_group_diagnostics_depth_boundary_both_sides() {
    let kinds = |groups| diag_kinds(&nested_group_ron(groups, r#"Label((id: "leaf"))"#));
    assert!(kinds(15).iter().all(|d| d.0 != "ui_depth_exceeded"), "leaf at depth 16 must be fine");
    let over = kinds(16);
    assert_eq!(over.iter().filter(|d| d.0 == "ui_depth_exceeded").count(), 1, "{over:?}");
    // And the walker agrees: leaf walked at depth 16, not at 17.
    let leaf_walked = |groups| {
        let ui = scene_with_ui(&nested_group_ron(groups, r#"Label((id: "leaf"))"#)).ui;
        walk_ui_nodes(&ui).any(|n| n.id() == "leaf")
    };
    assert!(leaf_walked(15));
    assert!(!leaf_walked(16));
}

#[test]
fn test_group_diagnostics_exemptions_and_walker_guard() {
    // An Auto group whose children are all absolute but which has padding is not collapsed.
    assert!(diag_kinds(r#"Group((padding: 8.0, children: [ Label((id: "a", absolute: true)) ])),"#)
        .iter().all(|d| d.0 != "collapsed_group"));
    // An absolute Percent group under an Auto parent resolves against the laid-out parent: no warning.
    assert!(diag_kinds(r#"Group((children: [ Group((width: Percent(50.0), absolute: true, children: [])) ])),"#)
        .iter().all(|d| d.0 != "percent_under_auto"));
    // A ui_panel: parent gets the bare-number hint, not the Px(..) one.
    let scene: GameSceneV2 = from_str(r#"(schema_version: 2, entities: [], ui_panel: (),
        ui: [ Group((width: Percent(100.0), children: [])) ])"#).unwrap();
    let d = ui_layout_diagnostics(&scene).into_iter().find(|d| d.kind == "percent_under_auto").unwrap();
    assert!(d.message.contains("bare number"), "{}", d.message);
    // current_path before the first next() must not panic.
    let ui = nested_ui();
    assert_eq!(walk_ui_nodes(&ui).current_path().to_string(), "");
}

#[test]
fn pause_actions_parse_as_unit_variants() {
    use ironhold_core::schema::Action;
    for (src, want) in [
        ("PauseGame", Action::PauseGame),
        ("ResumeGame", Action::ResumeGame),
        ("TogglePause", Action::TogglePause),
    ] {
        let got: Action = ron::de::from_str(src).unwrap_or_else(|e| panic!("{src} must parse: {e}"));
        assert_eq!(got, want);
    }
    // Unit variants: a payload is rejected rather than silently ignored.
    assert!(ron::de::from_str::<Action>("PauseGame(1)").is_err());
    assert!(ron::de::from_str::<Action>("TogglePause(true)").is_err());
}


// ── screen_layout (camera_layout_to_scene.md, S1b-2) ──────────────────────────

fn scene_with_layout(layout: &str) -> Result<GameSceneV2, ron::error::SpannedError> {
    from_str(&format!("(schema_version: 2, name: \"t\", {layout} entities: [], ui: [])"))
}

#[test]
fn screen_layout_parses_every_variant_with_the_defaults_of_the_old_prefab_fields() {
    use ironhold_core::schema::player::{ScreenLayoutDef, SplitOrientation};
    // Omitted: no layout.
    assert!(scene_with_layout("").unwrap().screen_layout.is_none());
    assert_eq!(scene_with_layout("screen_layout: Single,").unwrap().screen_layout, Some(ScreenLayoutDef::Single));
    // `Split` defaults: Vertical, no dynamic, rings in every viewport (the old `SplitScreenDef` defaults).
    let split = scene_with_layout("screen_layout: Split(),").unwrap().screen_layout.unwrap();
    assert_eq!(split, ScreenLayoutDef::Split { orientation: SplitOrientation::Vertical, dynamic: None, own_viewport_only: false });
    let grid = scene_with_layout("screen_layout: Split(orientation: Grid, own_viewport_only: true),").unwrap().screen_layout.unwrap();
    let def = grid.split().expect("Split converts to the runtime SplitScreenDef");
    assert_eq!(def.orientation, SplitOrientation::Grid);
    assert!(def.own_viewport_only && def.dynamic.is_none());
    assert!(grid.party().is_none());
    // `Shared`: `zoom_margin` is required, `allow_manual_zoom` defaults to false.
    let shared = scene_with_layout("screen_layout: Shared(zoom_margin: 6.0),").unwrap().screen_layout.unwrap();
    let party = shared.party().expect("Shared converts to the runtime PartyZoomDef");
    assert_eq!((party.zoom_margin, party.allow_manual_zoom), (6.0, false));
    assert!(shared.split().is_none());
    assert!(scene_with_layout("screen_layout: Shared(allow_manual_zoom: true),").is_err(), "zoom_margin stays required");
    // The dynamic block keeps its field names.
    let dynamic = scene_with_layout(
        "screen_layout: Split(dynamic: (split_distance: 12.0, merge_distance: 5.0, merged_zoom_margin: 3.0)),",
    ).unwrap().screen_layout.unwrap().split().unwrap().dynamic.expect("dynamic is set");
    assert_eq!((dynamic.split_distance, dynamic.merge_distance, dynamic.merged_zoom_margin, dynamic.merged_allow_manual_zoom), (12.0, 5.0, 3.0, false));
}

#[test]
fn screen_layout_typos_fail_the_scene_parse_instead_of_using_a_default() {
    // A typo'd field name is an error, not a silent Vertical.
    let err = scene_with_layout("screen_layout: Split(orientaton: Horizontal),").unwrap_err().to_string();
    assert!(err.contains("orientaton"), "{err}");
    // An unknown field on Shared is an error, not a silently dropped field.
    let err = scene_with_layout("screen_layout: Shared(zoom_margin: 6.0, min_radius: 4.0),").unwrap_err().to_string();
    assert!(err.contains("min_radius"), "{err}");
    // An unknown field inside `dynamic:` too.
    assert!(scene_with_layout(
        "screen_layout: Split(dynamic: (split_distance: 12.0, merge_distance: 5.0, merged_zoom_margin: 3.0, merge_margin: 1.0)),"
    ).is_err());
    // An unknown variant lists the valid ones.
    let err = scene_with_layout("screen_layout: Splitscreen(orientation: Vertical),").unwrap_err().to_string();
    assert!(err.contains("Split") && err.contains("Shared") && err.contains("Single"), "{err}");
    // The newtype-style double paren (the `CameraModeDef` habit) is not accepted for the struct variants.
    assert!(scene_with_layout("screen_layout: Split((orientation: Horizontal)),").is_err());
    // A scene-level `split:` / `party:` (the old field names) is still a parse error.
    assert!(scene_with_layout("split: (orientation: Vertical),").is_err());
    assert!(scene_with_layout("party: (zoom_margin: 6.0),").is_err());
}

#[test]
fn a_prefab_with_the_removed_split_or_party_field_fails_to_parse_in_every_placement() {
    let prefab = |components: &str| format!(
        r#"(schema_version: 2, prefabs: {{ "p": (kind: Primitive, shape: Cuboid, components: (tags: ["player"], {components})) }})"#
    );
    let cam = "offset: (0.0, 2.5, 8.0), look_at_offset: (0.0, 1.0, 0.0), zoom_speed: 8.0, orbit_speed: 0.4, min_radius: 3.0, max_radius: 18.0";
    // Sibling placement, nested in `camera:`, nested in `camera_mode: Orbit((..))`.
    for (components, found, outer) in [
        ("split: (orientation: Vertical)".to_string(), "split", "PrefabComponents"),
        ("party: (zoom_margin: 4.0)".to_string(), "party", "PrefabComponents"),
        (format!("camera: ({cam}, split: (orientation: Vertical))"), "split", "CameraConfig"),
        (format!("camera: ({cam}, party: (zoom_margin: 4.0))"), "party", "CameraConfig"),
        (format!("camera_mode: Orbit(({cam}, split: (orientation: Vertical)))"), "split", "CameraConfig"),
    ] {
        let err = from_str::<PrefabCatalog>(&prefab(&components)).expect_err(&components);
        match &err.code {
            ron::Error::NoSuchStructField { found: f, outer: o, .. } => {
                assert_eq!((f.as_str(), o.as_deref()), (found, Some(outer)), "{components}");
            }
            other => panic!("{components}: expected NoSuchStructField, got {other:?}"),
        }
    }
    // The tuning fields are still accepted.
    assert!(from_str::<PrefabCatalog>(&prefab(&format!("camera: ({cam})"))).is_ok());
}

#[test]
fn screen_layout_variants_convert_to_the_runtime_types_with_identical_defaults() {
    use ironhold_core::schema::player::{SplitOrientation, SplitScreenDef, PartyZoomDef};
    // `Split()` (every field defaulted) must equal the runtime type's documented defaults, field by field.
    let split = scene_with_layout("screen_layout: Split(),").unwrap().screen_layout.unwrap().split().unwrap();
    assert_eq!(split.orientation, SplitOrientation::Vertical, "orientation defaults to Vertical");
    assert!(split.dynamic.is_none(), "dynamic defaults to none");
    assert!(!split.own_viewport_only, "own_viewport_only defaults to false");
    assert_eq!(split, SplitScreenDef { orientation: SplitOrientation::Vertical, dynamic: None, own_viewport_only: false });
    // `Shared(zoom_margin: x)`: only the margin is required.
    let party = scene_with_layout("screen_layout: Shared(zoom_margin: 2.5),").unwrap().screen_layout.unwrap().party().unwrap();
    assert_eq!(party.zoom_margin, 2.5);
    assert!(!party.allow_manual_zoom, "allow_manual_zoom defaults to false");
    assert_eq!(party, PartyZoomDef { zoom_margin: 2.5, allow_manual_zoom: false });
    // Every authored value survives the conversion.
    let full = scene_with_layout("screen_layout: Split(orientation: Horizontal, own_viewport_only: true, dynamic: (split_distance: 9.0, merge_distance: 4.0, merged_zoom_margin: 1.5, merged_allow_manual_zoom: true)),")
        .unwrap().screen_layout.unwrap().split().unwrap();
    assert_eq!(full.orientation, SplitOrientation::Horizontal);
    assert!(full.own_viewport_only);
    let d = full.dynamic.unwrap();
    assert_eq!((d.split_distance, d.merge_distance, d.merged_zoom_margin, d.merged_allow_manual_zoom), (9.0, 4.0, 1.5, true));
}
