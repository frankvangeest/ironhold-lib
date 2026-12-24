use std::collections::HashSet;
use std::path::{Path, PathBuf};

use clap::Subcommand;

use ironhold_core::schema::catalog::{AssetCatalog, EffectDef, EffectPriority, PrefabCatalog, PrefabDef};
use ironhold_core::schema::project::StateMachineAsset;
use ironhold_core::schema::scene_v2::{walk_ui_nodes, GameSceneV2};
use ironhold_core::schema::{Action, ProjectConfig};

use super::utils::{find_project_ron, glob_dir, rel, resolve_catalog_paths, ron_from_str, silent_parse};
use crate::output::OutputMode;

// ── CLI surface ───────────────────────────────────────────────────────────────

#[derive(Subcommand)]
pub enum QueryCommand {
    #[command(
        about = "List prefab definitions in a project",
        after_help = "Examples:\n  ironhold query prefabs assets/projects/particles_demo/\n  ironhold query prefabs assets/projects/particles_demo/ --keys-only\n  ironhold query prefabs assets/projects/particles_demo/ --filter kind=actor\n  ironhold query prefabs assets/projects/particles_demo/ --filter tag=player\n  ironhold --json query prefabs assets/projects/particles_demo/ --keys-only"
    )]
    Prefabs {
        /// Path to the project directory (e.g. assets/projects/particles_demo)
        project_dir: PathBuf,
        #[arg(long, help = "Print only prefab keys, one per line")]
        keys_only: bool,
        #[arg(long, value_name = "key=value",
              help = "Filter: kind=actor, kind=prop, kind=primitive, tag=<value>, behavior=true, npc=true")]
        filter: Option<String>,
    },
    #[command(
        about = "Show every seat's effective key bindings and controller, and where each one came from",
        after_help = "One block per seat and per control scheme the project's player prefabs use. Each binding is `authored` (written in the seat's `seat_inputs:` entry), `scheme:FirstPerson` (supplied by a prefab's `components.controls: FirstPerson`) or `default` (the engine default); `(unbound)` means no key. A seat with no entry shows the defaults (`seat_unconfigured` in `validate` for p2 to p4).

Examples:
  ironhold query bindings assets/projects/camera_modes/
  ironhold --json query bindings assets/projects/first_person_starter/"
    )]
    Bindings {
        /// Path to the project directory (e.g. assets/projects/camera_modes)
        project_dir: PathBuf,
    },
    #[command(
        about = "List particle effect definitions in a project",
        after_help = "Examples:\n  ironhold query effects assets/projects/particles_demo/\n  ironhold query effects assets/projects/particles_demo/ --keys-only\n  ironhold query effects assets/projects/particles_demo/ --filter additive=true\n  ironhold query effects assets/projects/particles_demo/ --filter priority=Ambient\n  ironhold --json query effects assets/projects/particles_demo/"
    )]
    Effects {
        /// Path to the project directory (e.g. assets/projects/particles_demo)
        project_dir: PathBuf,
        #[arg(long, help = "Print only effect keys, one per line")]
        keys_only: bool,
        #[arg(long, value_name = "key=value",
              help = "Filter: additive=true, priority=Player, priority=Npc, priority=Ambient, layers=true, sprite=true")]
        filter: Option<String>,
    },
    #[command(
        about = "List scene files in a project",
        after_help = "Examples:\n  ironhold query scenes assets/projects/3rd_person_game_demo/\n  ironhold --json query scenes assets/projects/quick_scene/"
    )]
    Scenes {
        /// Path to the project directory (e.g. assets/projects/particles_demo)
        project_dir: PathBuf,
    },
    #[command(
        about = "List the state machine (project logic) in a project",
        after_help = "Examples:\n  ironhold query logic assets/projects/3rd_person_game_demo/\n  ironhold query logic assets/projects/entity_logic_demo/\n  ironhold --json query logic assets/projects/quick_scene/"
    )]
    Logic {
        /// Path to the project directory (e.g. assets/projects/particles_demo)
        project_dir: PathBuf,
    },
    #[command(
        about = "List all action types used across a project's logic files",
        after_help = "Examples:\n  ironhold query actions assets/projects/3rd_person_game_demo/\n  ironhold --json query actions assets/projects/particles_demo/"
    )]
    Actions {
        /// Path to the project directory (e.g. assets/projects/particles_demo)
        project_dir: PathBuf,
    },
    #[command(
        about = "List all event triggers used across a project's logic files",
        after_help = "Examples:\n  ironhold query events assets/projects/3rd_person_game_demo/\n  ironhold --json query events assets/projects/particles_demo/"
    )]
    Events {
        /// Path to the project directory (e.g. assets/projects/particles_demo)
        project_dir: PathBuf,
    },
}

pub fn run(cmd: QueryCommand, mode: &OutputMode) -> Result<(), Box<dyn std::error::Error>> {
    match cmd {
        QueryCommand::Prefabs { project_dir, keys_only, filter } => {
            query_prefabs(&project_dir, keys_only, filter.as_deref(), mode)
        }
        QueryCommand::Effects { project_dir, keys_only, filter } => {
            query_effects(&project_dir, keys_only, filter.as_deref(), mode)
        }
        QueryCommand::Bindings { project_dir } => query_bindings(&project_dir, mode),
        QueryCommand::Scenes { project_dir } => query_scenes(&project_dir, mode),
        QueryCommand::Logic { project_dir } => query_logic(&project_dir, mode),
        QueryCommand::Actions { project_dir } => query_actions(&project_dir, mode),
        QueryCommand::Events { project_dir } => query_events(&project_dir, mode),
    }
}

// ── Filter helper ─────────────────────────────────────────────────────────────

fn parse_filter(
    filter: Option<&str>,
) -> Result<(Option<String>, Option<String>), Box<dyn std::error::Error>> {
    match filter {
        None => Ok((None, None)),
        Some(f) => {
            let parts: Vec<&str> = f.splitn(2, '=').collect();
            if parts.len() != 2 {
                return Err(format!("Invalid filter {:?}: expected key=value", f).into());
            }
            Ok((Some(parts[0].to_string()), Some(parts[1].to_string())))
        }
    }
}

// ── query bindings ────────────────────────────────────────────────────────────

/// One resolved binding for display: `(field, shown value, source text)`.
fn binding_rows(inputs: &ironhold_core::schema::player::InputMap) -> Vec<(&'static str, String, String)> {
    use ironhold_core::schema::player::BindingSource;
    let source_text = |field: &str, set: bool| -> String {
        match inputs.sources.get(field) {
            Some(BindingSource::Authored) => "seat_inputs".to_string(),
            Some(BindingSource::Scheme(scheme)) => format!("scheme:{scheme:?}"),
            Some(BindingSource::Default) => "default".to_string(),
            // Fields the schemes never touch (the `camera_*` keys) are authored when set.
            None => if set { "seat_inputs".to_string() } else { "default".to_string() },
        }
    };
    let key = |v: &Option<String>| v.clone().unwrap_or_else(|| "(unbound)".to_string());
    let mut rows = Vec::new();
    for role in ironhold_core::schema::player::KeyRole::ALL {
        let (field, v) = (role.field(), inputs.field(role));
        rows.push((field, key(v), source_text(field, v.is_some())));
    }
    // The pad buttons, from `PadRole::ALL` (an unbound button shows as "(unbound)").
    for role in ironhold_core::schema::player::PadRole::ALL {
        let (field, v) = (role.field(), inputs.pad_field(role));
        rows.push((field, key(v), source_text(field, v.is_some())));
    }
    // The two stick dead zones (raw stick units, radial): the effective value and whether the seat wrote it.
    for (field, zone, default) in [
        ("left_stick_deadzone", inputs.left_stick_deadzone, ironhold_core::runtime::stick::DEFAULT_LEFT_STICK_DEADZONE),
        ("right_stick_deadzone", inputs.right_stick_deadzone, ironhold_core::runtime::stick::DEFAULT_RIGHT_STICK_DEADZONE),
    ] {
        rows.push((field, format!("{zone}"), if zone == default { "default".to_string() } else { "seat_inputs".to_string() }));
    }
    rows.push(("run_mode", format!("{:?}", inputs.run_mode), source_text("run_mode", true)));
    // The silent "my stick does nothing" mistake: a seat that writes `gamepad: None` ignores every controller.
    rows.push((
        "controller",
        inputs.gamepad_index.map_or_else(|| "(none: keyboard only)".to_string(), |i| (i + 1).to_string()),
        source_text("gamepad", inputs.gamepad_index.is_some()),
    ));
    rows
}

fn query_bindings(project_dir: &Path, mode: &OutputMode) -> Result<(), Box<dyn std::error::Error>> {
    use super::validate::{fsm_actions, player_spawns, scene_seat_uses};
    use ironhold_core::schema::player::{ControlScheme, InputMap};
    let paths = resolve_catalog_paths(project_dir);
    let path = paths.prefab_catalog;
    let catalog: PrefabCatalog = silent_parse(project_dir, &path).ok_or_else(|| {
        format!("{path} not found or could not be parsed in {}", project_dir.display())
    })?;
    catalog.validate().map_err(|e| format!("{path}: {e}"))?;
    let config: Option<ProjectConfig> = find_project_ron(project_dir).and_then(|name| silent_parse(project_dir, &name));

    // The seats the project actually uses: every scene's placed players, join slots and `Spawn`s of player prefabs (`validate` reads the same data).
    let scenes: Vec<(String, GameSceneV2)> = glob_dir(project_dir, "scenes", ".scene.ron")
        .into_iter()
        .filter_map(|p| {
            let rel_path = rel(project_dir, &p);
            silent_parse::<GameSceneV2>(project_dir, &rel_path).map(|s| (rel_path, s))
        })
        .collect();
    let actions: Vec<(String, Action)> = silent_parse::<StateMachineAsset>(project_dir, &paths.state_machine_path)
        .map(|fsm| fsm_actions(&fsm).into_iter().map(|a| (paths.state_machine_path.clone(), a)).collect())
        .unwrap_or_default();
    let spawns = player_spawns(&actions, &catalog);
    // (slot, controls) -> the prefabs placed in that seat with that scheme, and the resolved inputs.
    let mut blocks: std::collections::BTreeMap<(u32, bool), (Vec<String>, InputMap, bool)> = std::collections::BTreeMap::new();
    let mut highest = 0u32;
    for (_, scene) in &scenes {
        for u in scene_seat_uses(scene, &catalog, &spawns, config.as_ref()) {
            highest = highest.max(u.slot);
            let first_person = u.controls == ControlScheme::FirstPerson;
            let block = blocks.entry((u.slot, first_person)).or_insert_with(|| (Vec::new(), u.inputs.clone(), u.has_entry));
            if !block.0.contains(&u.prefab_key) {
                block.0.push(u.prefab_key.clone());
            }
        }
    }
    // Seat p1 up to the highest seat used is always shown; a seat nobody uses (or no entry) shows the defaults.
    for slot in 0..=highest {
        if !blocks.keys().any(|(s, _)| *s == slot) {
            let entry = config.as_ref().and_then(|c| c.seat_inputs.iter().find(|e| e.seat.index() == slot));
            blocks.insert((slot, false), (Vec::new(), InputMap::resolve(entry, ControlScheme::ThirdPerson, slot), entry.is_some()));
        }
    }

    if mode.json {
        let items: Vec<_> = blocks
            .iter()
            .map(|((slot, first_person), (prefabs, inputs, has_entry))| {
                serde_json::json!({
                    "seat": ironhold_core::schema::seat_name(*slot),
                    "has_entry": has_entry,
                    "controls": if *first_person { "FirstPerson" } else { "ThirdPerson" },
                    "prefabs": prefabs,
                    "bindings": binding_rows(inputs).into_iter().map(|(field, value, source)| {
                        serde_json::json!({ "field": field, "key": value, "source": source })
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!(items)).unwrap());
        return Ok(());
    }

    println!("Bindings: {} ({} seats)", project_dir.display(), highest + 1);
    for ((slot, first_person), (prefabs, inputs, has_entry)) in &blocks {
        println!();
        let controls = if *first_person { "FirstPerson" } else { "ThirdPerson" };
        let used_by = if prefabs.is_empty() { "no player placed".to_string() } else { prefabs.join(", ") };
        let entry_note = if *has_entry { "" } else { ", no seat_inputs entry: defaults" };
        println!("  seat {}  (controls: {controls}, used by {used_by}{entry_note})", ironhold_core::schema::seat_name(*slot));
        for (field, value, source) in binding_rows(inputs) {
            println!("    {field:<22} {value:<14} {source}");
        }
    }
    Ok(())
}

// ── query prefabs ─────────────────────────────────────────────────────────────

fn query_prefabs(
    project_dir: &Path,
    keys_only: bool,
    filter: Option<&str>,
    mode: &OutputMode,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = resolve_catalog_paths(project_dir).prefab_catalog;
    let catalog: PrefabCatalog = silent_parse(project_dir, &path).ok_or_else(|| {
        format!("{path} not found or could not be parsed in {}", project_dir.display())
    })?;
    // Neither `PrefabCatalog` nor `AssetCatalog` carries `deny_unknown_fields`, and every field
    // but `schema_version` is `#[serde(default)]` -- so a `prefab_catalog`/`asset_catalog` field
    // accidentally pointed at some OTHER parseable RON file (a scene, a different catalog)
    // deserializes into a valid-looking but entirely EMPTY catalog rather than failing to parse
    // at all. Before `resolve_catalog_paths` existed this was moot (the hardcoded literal was
    // always the real file); now that a misconfigured field is reachable, `query`/`stats` must
    // catch it explicitly or they report a misconfigured project as an empty one -- worse than
    // before this fix, since the old hardcoded path would have still found the real file
    // (debug-detective finding, `feature/cli_query_stats_paths`'s review, 2026-09-11).
    catalog.validate().map_err(|e| format!("{path}: {e}"))?;

    let (filter_key, filter_val) = parse_filter(filter)?;

    let mut prefabs: Vec<(&String, &PrefabDef)> = catalog.prefabs.iter().collect();
    prefabs.sort_by_key(|(k, _)| k.as_str());

    if let (Some(k), Some(v)) = (&filter_key, &filter_val) {
        prefabs.retain(|(_, def)| prefab_matches(def, k, v));
    }

    if mode.json {
        let items: Vec<_> = prefabs
            .iter()
            .map(|(key, def)| {
                if keys_only {
                    serde_json::json!(key)
                } else {
                    serde_json::json!({
                        "key": key,
                        "kind": format!("{:?}", def.kind),
                        "model": def.model,
                        "tags": def.components.tags,
                        "behavior": def.behavior,
                        "has_npc": def.components.npc.is_some(),
                        "has_trigger_zone": def.trigger_zone.is_some(),
                        "has_interactable": def.interactable.is_some(),
                    })
                }
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!(items)).unwrap());
        return Ok(());
    }

    if keys_only {
        for (key, _) in &prefabs {
            println!("{key}");
        }
        return Ok(());
    }

    let suffix = filter
        .map(|f| format!(" — filtered by {f}"))
        .unwrap_or_default();
    println!("Prefabs: {} ({} prefabs{})", project_dir.display(), prefabs.len(), suffix);
    println!();

    let col_width = prefabs.iter().map(|(k, _)| k.len()).max().unwrap_or(8) + 4;

    for (key, def) in &prefabs {
        let mut parts = vec![format!("kind:{:?}", def.kind)];
        if !def.model.is_empty() {
            parts.push(format!("model:{}", def.model));
        }
        if !def.components.tags.is_empty() {
            parts.push(format!("tags:{}", def.components.tags.join(",")));
        }
        if def.components.npc.is_some() {
            parts.push("npc".to_string());
        }
        if def.trigger_zone.is_some() {
            parts.push("trigger_zone".to_string());
        }
        if def.interactable.is_some() {
            parts.push("interactable".to_string());
        }
        if let Some(b) = &def.behavior {
            parts.push(format!("behavior:{b}"));
        }
        println!("  {:<width$} {}", key, parts.join("  "), width = col_width);
    }

    Ok(())
}

fn prefab_matches(def: &PrefabDef, key: &str, val: &str) -> bool {
    match key {
        "kind" => format!("{:?}", def.kind).to_lowercase() == val.to_lowercase(),
        "model" => def.model.contains(val),
        "tag" | "tags" => def.components.tags.iter().any(|t| t == val),
        "behavior" => match val {
            "true" | "yes" => def.behavior.is_some(),
            "false" | "no" | "none" => def.behavior.is_none(),
            v => def.behavior.as_deref() == Some(v),
        },
        "npc" => match val {
            "true" | "yes" => def.components.npc.is_some(),
            _ => def.components.npc.is_none(),
        },
        _ => false,
    }
}

// ── query effects ─────────────────────────────────────────────────────────────

fn query_effects(
    project_dir: &Path,
    keys_only: bool,
    filter: Option<&str>,
    mode: &OutputMode,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = resolve_catalog_paths(project_dir).asset_catalog;
    let catalog: AssetCatalog = silent_parse(project_dir, &path).ok_or_else(|| {
        format!("{path} not found or could not be parsed in {}", project_dir.display())
    })?;
    // See `query_prefabs`'s identical check above -- a misconfigured `asset_catalog` field
    // parses cleanly into an empty catalog otherwise.
    catalog.validate().map_err(|e| format!("{path}: {e}"))?;

    let (filter_key, filter_val) = parse_filter(filter)?;

    let mut effects: Vec<(&String, &EffectDef)> = catalog.effects.iter().collect();
    effects.sort_by_key(|(k, _)| k.as_str());

    if let (Some(k), Some(v)) = (&filter_key, &filter_val) {
        effects.retain(|(_, def)| effect_matches(def, k, v));
    }

    if mode.json {
        let items: Vec<_> = effects
            .iter()
            .map(|(key, def)| {
                if keys_only {
                    serde_json::json!(key)
                } else {
                    serde_json::json!({
                        "key": key,
                        "particle_count": def.particle_count,
                        "lifetime_secs": def.lifetime_secs,
                        "layers": def.layers.len(),
                        "additive": def.additive,
                        "priority": format!("{:?}", def.priority),
                        "has_sprite": def.sprite.is_some() || !def.sprites.is_empty(),
                        "has_light": def.light.is_some(),
                    })
                }
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!(items)).unwrap());
        return Ok(());
    }

    if keys_only {
        for (key, _) in &effects {
            println!("{key}");
        }
        return Ok(());
    }

    let suffix = filter
        .map(|f| format!(" — filtered by {f}"))
        .unwrap_or_default();
    println!("Effects: {} ({} effects{})", project_dir.display(), effects.len(), suffix);
    println!();

    let col_width = effects.iter().map(|(k, _)| k.len()).max().unwrap_or(8) + 4;

    for (key, def) in &effects {
        let mut parts = Vec::new();
        if def.layers.is_empty() {
            parts.push(format!("count:{}", def.particle_count));
            parts.push(format!("lifetime:{:.1}s", def.lifetime_secs));
        } else {
            parts.push(format!("layers:{}", def.layers.len()));
        }
        if def.additive {
            parts.push("additive".to_string());
        }
        if def.sprite.is_some() || !def.sprites.is_empty() {
            parts.push("sprite".to_string());
        }
        if def.light.is_some() {
            parts.push("light".to_string());
        }
        match def.priority {
            EffectPriority::Player => parts.push("priority:Player".to_string()),
            EffectPriority::Ambient => parts.push("priority:Ambient".to_string()),
            EffectPriority::Npc => {}
        }
        println!("  {:<width$} {}", key, parts.join("  "), width = col_width);
    }

    Ok(())
}

fn effect_matches(def: &EffectDef, key: &str, val: &str) -> bool {
    match key {
        "additive" => match val {
            "true" | "yes" => def.additive,
            _ => !def.additive,
        },
        "priority" => format!("{:?}", def.priority) == val,
        "layers" => match val {
            "true" | "yes" | "multi" => !def.layers.is_empty(),
            _ => def.layers.is_empty(),
        },
        "sprite" => match val {
            "true" | "yes" => def.sprite.is_some() || !def.sprites.is_empty(),
            _ => def.sprite.is_none() && def.sprites.is_empty(),
        },
        _ => false,
    }
}

// ── query scenes ──────────────────────────────────────────────────────────────

fn query_scenes(project_dir: &Path, mode: &OutputMode) -> Result<(), Box<dyn std::error::Error>> {
    let scene_paths = glob_dir(project_dir, "scenes", ".scene.ron");

    if scene_paths.is_empty() {
        if mode.json {
            println!("[]");
        } else {
            println!("No scenes found in {}", project_dir.display());
        }
        return Ok(());
    }

    let prefab_path = resolve_catalog_paths(project_dir).prefab_catalog;
    let prefab_catalog: Option<PrefabCatalog> = silent_parse(project_dir, &prefab_path)
        .filter(|c: &PrefabCatalog| match c.validate() {
            Ok(()) => true,
            Err(e) => {
                eprintln!("Warning: {prefab_path} failed validation ({e}), treating as absent for player detection");
                false
            }
        });
    let player_prefab_keys: HashSet<String> = prefab_catalog
        .as_ref()
        .map(|c| {
            c.prefabs
                .iter()
                .filter(|(_, def)| def.is_player())
                .map(|(k, _)| k.clone())
                .collect()
        })
        .unwrap_or_default();

    struct SceneInfo {
        rel_path: String,
        name: String,
        entity_count: usize,
        ui_count: usize,
        /// All `ui:` nodes including nested ones; `ui_count` stays top-level only.
        ui_node_count: usize,
        has_player: bool,
        overlay: bool,
    }

    let mut scenes: Vec<SceneInfo> = Vec::new();
    for path in &scene_paths {
        let r = rel(project_dir, path);
        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("Warning: could not read {r}: {e}");
                continue;
            }
        };
        let scene: GameSceneV2 = match ron_from_str(&content) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Warning: could not parse {r}: {e}");
                continue;
            }
        };
        let has_player = scene.entities.iter().any(|e| player_prefab_keys.contains(&e.prefab));
        // Overlay: no world entities and no terrain — only UI
        let overlay = scene.entities.is_empty() && scene.terrain.is_none();
        scenes.push(SceneInfo {
            rel_path: r,
            name: scene.name.clone(),
            entity_count: scene.entities.len(),
            ui_count: scene.ui.len(),
            ui_node_count: walk_ui_nodes(&scene.ui).count(),
            has_player,
            overlay,
        });
    }

    if mode.json {
        let arr: Vec<_> = scenes
            .iter()
            .map(|s| {
                serde_json::json!({
                    "path": s.rel_path,
                    "name": s.name,
                    "entities": s.entity_count,
                    "ui_elements": s.ui_count,
                    "ui_node_count": s.ui_node_count,
                    "has_player": s.has_player,
                    "overlay": s.overlay,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!(arr)).unwrap());
        return Ok(());
    }

    println!("Scenes: {} ({} scenes)", project_dir.display(), scenes.len());
    println!();

    let col_width = scenes.iter().map(|s| s.rel_path.len()).max().unwrap_or(20) + 4;

    for s in &scenes {
        let mut parts = Vec::new();
        if !s.name.is_empty() {
            parts.push(format!("name:{}", s.name));
        }
        if s.entity_count > 0 {
            parts.push(format!("entities:{}", s.entity_count));
        }
        if s.ui_count > 0 {
            parts.push(format!("ui:{}", s.ui_count));
        }
        if s.has_player {
            parts.push("player:true".to_string());
        }
        if s.overlay {
            parts.push("overlay".to_string());
        }
        println!("  {:<width$} {}", s.rel_path, parts.join("  "), width = col_width);
    }

    Ok(())
}

// ── query logic ───────────────────────────────────────────────────────────────

fn query_logic(project_dir: &Path, mode: &OutputMode) -> Result<(), Box<dyn std::error::Error>> {
    // Only state_machine.ron is supported; rules.ron has been removed.
    let state_machine_path = resolve_catalog_paths(project_dir).state_machine_path;
    let fsm: Option<StateMachineAsset> = silent_parse(project_dir, &state_machine_path);

    if fsm.is_none() {
        if mode.json {
            println!("[]");
        } else {
            println!("No logic files found in {}", project_dir.display());
        }
        return Ok(());
    }

    if mode.json {
        let fsm = fsm.unwrap();
        let states_json: Vec<_> = fsm
            .states
            .iter()
            .map(|state| {
                serde_json::json!({
                    "name": state.name,
                    "entry_actions": state.entry_actions.len(),
                    "exit_actions": state.exit_actions.len(),
                    "on_bindings": state.on.len(),
                })
            })
            .collect();
        let arr = serde_json::json!([{
            "type": "state_machine",
            "path": state_machine_path,
            "initial_state": fsm.initial_state,
            "states": states_json,
            "transitions": fsm.transitions.len(),
            "global_on": fsm.global_on.len(),
        }]);
        println!("{}", serde_json::to_string_pretty(&arr).unwrap());
        return Ok(());
    }

    println!("Logic: {}", project_dir.display());
    println!();

    let fsm = fsm.unwrap();
    let global_note = if fsm.global_on.is_empty() {
        String::new()
    } else {
        format!(", {} global binding{}", fsm.global_on.len(), if fsm.global_on.len() == 1 { "" } else { "s" })
    };
    println!(
        "  {}  initial:{}  ({} states, {} transitions{})",
        state_machine_path,
        fsm.initial_state,
        fsm.states.len(),
        fsm.transitions.len(),
        global_note
    );
    for state in &fsm.states {
        println!(
            "    state: {}  entry:{} exit:{} on:{}",
            state.name,
            state.entry_actions.len(),
            state.exit_actions.len(),
            state.on.len()
        );
    }
    if !fsm.transitions.is_empty() {
        for t in &fsm.transitions {
            let from = t.from.as_deref().unwrap_or("*");
            println!("    transition: {from} --({})--> {}", t.on, t.to);
        }
    }
    for b in &fsm.global_on {
        println!("    global_on: {} → {} action{}", b.event, b.do_actions.len(), if b.do_actions.len() == 1 { "" } else { "s" });
    }

    Ok(())
}

// ── Action kind name ──────────────────────────────────────────────────────────

fn action_kind(a: &Action) -> &'static str {
    match a {
        Action::LoadScene(_) => "LoadScene",
        Action::Quit => "Quit",
        Action::Log(_) => "Log",
        Action::Spawn { .. } => "Spawn",
        Action::Despawn(_) => "Despawn",
        Action::SetDespawnTimer { .. } => "SetDespawnTimer",
        Action::PlayAnimation(_) => "PlayAnimation",
        Action::PlaySound { .. } => "PlaySound",
        Action::PlayMusicLoop { .. } => "PlayMusicLoop",
        Action::StopMusic => "StopMusic",
        Action::LoadSceneOverlay(_) => "LoadSceneOverlay",
        Action::UnloadOverlay => "UnloadOverlay",
        Action::ToggleOverlay(_) => "ToggleOverlay",
        Action::SetVolume(_) => "SetVolume",
        Action::PreloadScene(_) => "PreloadScene",
        Action::PreloadPrefab(_) => "PreloadPrefab",
        Action::PreloadGlb(_) => "PreloadGlb",
        Action::SetVariable(_, _) => "SetVariable",
        Action::IncrementVariable(_, _) => "IncrementVariable",
        Action::PlayAnimationOn { .. } => "PlayAnimationOn",
        Action::EmitEvent(_) => "EmitEvent",
        Action::ModifyStat { .. } => "ModifyStat",
        Action::SetStat { .. } => "SetStat",
        Action::ApplyModifier { .. } => "ApplyModifier",
        Action::RemoveModifier { .. } => "RemoveModifier",
        Action::ShowDamagePopup { .. } => "ShowDamagePopup",
        Action::SetEntityVisible { .. } => "SetEntityVisible",
        Action::SetUiVisible { .. } => "SetUiVisible",
        Action::EmitEventAfterDelay { .. } => "EmitEventAfterDelay",
        Action::SpawnEffect { .. } => "SpawnEffect",
        Action::ProjectDecal { .. } => "ProjectDecal",
        Action::SetParticleQuality(_) => "SetParticleQuality",
        Action::ShowFloatingText { .. } => "ShowFloatingText",
        Action::SetTarget(_) => "SetTarget",
        Action::ClearTarget => "ClearTarget",
        Action::ToggleMute => "ToggleMute",
        Action::SyncAudioState => "SyncAudioState",
        Action::ResetToSpawn(_) => "ResetToSpawn",
        Action::CameraShake { .. } => "CameraShake",
        Action::SetCameraMode { .. } => "SetCameraMode",
        Action::StartDialogue { .. } => "StartDialogue",
        Action::AdvanceDialogue => "AdvanceDialogue",
        Action::EndDialogue => "EndDialogue",
        Action::AddItem { .. } => "AddItem",
        Action::RemoveItem { .. } => "RemoveItem",
        Action::TransferItem { .. } => "TransferItem",
        Action::OpenInventory => "OpenInventory",
        Action::CloseInventory => "CloseInventory",
        Action::ToggleInventory => "ToggleInventory",
        Action::OpenShop(_) => "OpenShop",
        Action::CloseShop => "CloseShop",
        Action::BuyItem(_) => "BuyItem",
        Action::UseItem(_) => "UseItem",
        Action::SellItem { .. } => "SellItem",
        Action::DestroyItem { .. } => "DestroyItem",
        Action::AssignBarSlot { .. } => "AssignBarSlot",
        Action::ClearBarSlot { .. } => "ClearBarSlot",
        Action::OpenContainer(_) => "OpenContainer",
        Action::CloseContainer => "CloseContainer",
        Action::TakeAllFromContainer => "TakeAllFromContainer",
        Action::ToggleOwnNameplate => "ToggleOwnNameplate",
        Action::JoinPlayer => "JoinPlayer",
        Action::JoinPlayerBySeat(_) => "JoinPlayerBySeat",
        Action::PauseGame => "PauseGame",
        Action::ResumeGame => "ResumeGame",
        Action::TogglePause => "TogglePause",
        Action::SignIn => "SignIn",
        Action::SignOut => "SignOut",
        Action::SubmitScore { .. } => "SubmitScore",
        Action::FetchLeaderboard { .. } => "FetchLeaderboard",
        Action::ListLobbies => "ListLobbies",
        Action::CreateLobby { .. } => "CreateLobby",
        Action::JoinLobby { .. } => "JoinLobby",
        Action::LeaveLobby => "LeaveLobby",
        Action::StartLobby => "StartLobby",
    }
}

// ── Logic collection (shared by query actions + query events) ─────────────────

/// One record per event binding (rule, FSM on-binding, global_on binding, or FSM transition).
struct EventRecord {
    source: String,
    event: String,
    /// Action kind names fired directly by this binding's do_actions.
    action_kinds: Vec<String>,
    /// True when this record represents an FSM transition (do_actions is always empty).
    is_transition: bool,
}

/// One record per individual action (everywhere in the project's logic files).
struct ActionRecord {
    source: String,
    kind: String,
}

struct LogicCollection {
    actions: Vec<ActionRecord>,
    events: Vec<EventRecord>,
}

fn collect_logic(project_dir: &Path) -> LogicCollection {
    let mut actions = Vec::new();
    let mut events = Vec::new();

    // state_machine.ron (or wherever `state_machine_path` points, defaulting to the convention path)
    let state_machine_path = resolve_catalog_paths(project_dir).state_machine_path;
    if let Some(fsm) = silent_parse::<StateMachineAsset>(project_dir, &state_machine_path) {
        collect_fsm(&fsm, &state_machine_path, &mut actions, &mut events);
    }

    // behavior files
    for path in glob_dir(project_dir, "behaviors", ".behavior.ron") {
        let r = rel(project_dir, &path);
        if let Some(content) = std::fs::read_to_string(&path).ok() {
            if let Ok(fsm) = ron_from_str::<StateMachineAsset>(&content) {
                collect_fsm(&fsm, &r, &mut actions, &mut events);
            }
        }
    }

    LogicCollection { actions, events }
}

fn collect_fsm(
    fsm: &StateMachineAsset,
    src: &str,
    actions: &mut Vec<ActionRecord>,
    events: &mut Vec<EventRecord>,
) {
    for state in &fsm.states {
        for a in &state.entry_actions {
            actions.push(ActionRecord { source: src.to_string(), kind: action_kind(a).to_string() });
        }
        for a in &state.exit_actions {
            actions.push(ActionRecord { source: src.to_string(), kind: action_kind(a).to_string() });
        }
        for binding in &state.on {
            let kinds: Vec<String> = binding.do_actions.iter().map(|a| action_kind(a).to_string()).collect();
            for a in &binding.do_actions {
                actions.push(ActionRecord { source: src.to_string(), kind: action_kind(a).to_string() });
            }
            events.push(EventRecord {
                source: src.to_string(),
                event: binding.event.clone(),
                action_kinds: kinds,
                is_transition: false,
            });
        }
    }
    for t in &fsm.transitions {
        events.push(EventRecord {
            source: src.to_string(),
            event: t.on.clone(),
            action_kinds: vec![],
            is_transition: true,
        });
    }
    for binding in &fsm.global_on {
        let kinds: Vec<String> = binding.do_actions.iter().map(|a| action_kind(a).to_string()).collect();
        for a in &binding.do_actions {
            actions.push(ActionRecord { source: src.to_string(), kind: action_kind(a).to_string() });
        }
        events.push(EventRecord {
            source: src.to_string(),
            event: binding.event.clone(),
            action_kinds: kinds,
            is_transition: false,
        });
    }
}

// ── query actions ─────────────────────────────────────────────────────────────

fn query_actions(project_dir: &Path, mode: &OutputMode) -> Result<(), Box<dyn std::error::Error>> {
    if !project_dir.is_dir() {
        return Err(format!("{}: not a directory", project_dir.display()).into());
    }

    let logic = collect_logic(project_dir);

    if logic.actions.is_empty() {
        if mode.json {
            println!("[]");
        } else {
            println!("No logic files found in {}", project_dir.display());
        }
        return Ok(());
    }

    // Group by kind: count and collect unique sources
    let mut kind_map: std::collections::BTreeMap<String, (usize, Vec<String>)> =
        std::collections::BTreeMap::new();
    for rec in &logic.actions {
        let entry = kind_map.entry(rec.kind.clone()).or_insert((0, vec![]));
        entry.0 += 1;
        if !entry.1.contains(&rec.source) {
            entry.1.push(rec.source.clone());
        }
    }

    // Sort by count descending, then kind name
    let mut rows: Vec<(String, usize, Vec<String>)> = kind_map
        .into_iter()
        .map(|(k, (count, sources))| (k, count, sources))
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    let total: usize = rows.iter().map(|(_, c, _)| c).sum();

    if mode.json {
        let arr: Vec<_> = rows.iter().map(|(kind, count, sources)| {
            serde_json::json!({ "kind": kind, "count": count, "sources": sources })
        }).collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!(arr)).unwrap());
        return Ok(());
    }

    println!(
        "Actions: {}  ({} distinct, {} total)",
        project_dir.display(),
        rows.len(),
        total
    );
    println!();

    let col_width = rows.iter().map(|(k, _, _)| k.len()).max().unwrap_or(12) + 4;

    for (kind, count, sources) in &rows {
        println!(
            "  {:<width$} ×{:<4}  {}",
            kind,
            count,
            sources.join("  "),
            width = col_width
        );
    }

    Ok(())
}

// ── query events ──────────────────────────────────────────────────────────────

fn query_events(project_dir: &Path, mode: &OutputMode) -> Result<(), Box<dyn std::error::Error>> {
    if !project_dir.is_dir() {
        return Err(format!("{}: not a directory", project_dir.display()).into());
    }

    let logic = collect_logic(project_dir);

    if logic.events.is_empty() {
        if mode.json {
            println!("[]");
        } else {
            println!("No logic files found in {}", project_dir.display());
        }
        return Ok(());
    }

    // Group by event name
    struct EventGroup {
        count: usize,
        sources: Vec<String>,
        action_kinds: Vec<String>,
        has_transition: bool,
    }

    let mut event_map: std::collections::BTreeMap<String, EventGroup> =
        std::collections::BTreeMap::new();

    for rec in &logic.events {
        let entry = event_map.entry(rec.event.clone()).or_insert(EventGroup {
            count: 0,
            sources: vec![],
            action_kinds: vec![],
            has_transition: false,
        });
        entry.count += 1;
        if !entry.sources.contains(&rec.source) {
            entry.sources.push(rec.source.clone());
        }
        for k in &rec.action_kinds {
            if !entry.action_kinds.contains(k) {
                entry.action_kinds.push(k.clone());
            }
        }
        if rec.is_transition {
            entry.has_transition = true;
        }
    }

    // Sort alphabetically by event name
    let mut rows: Vec<(String, EventGroup)> = event_map.into_iter().collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));

    if mode.json {
        let arr: Vec<_> = rows.iter().map(|(event, g)| {
            serde_json::json!({
                "event": event,
                "count": g.count,
                "sources": g.sources,
                "action_kinds": g.action_kinds,
                "has_transition": g.has_transition,
            })
        }).collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!(arr)).unwrap());
        return Ok(());
    }

    println!(
        "Events: {}  ({} distinct)",
        project_dir.display(),
        rows.len()
    );
    println!();

    let col_width = rows.iter().map(|(e, _)| e.len()).max().unwrap_or(20) + 4;

    for (event, g) in &rows {
        let mut tag_parts: Vec<String> = g.action_kinds.clone();
        if g.has_transition {
            tag_parts.push("[transition]".to_string());
        }
        let tags = if tag_parts.is_empty() {
            String::new()
        } else {
            format!("→ {}", tag_parts.join(" "))
        };
        let count_str = if g.count > 1 { format!("×{}", g.count) } else { String::new() };
        println!(
            "  {:<width$} {:<5}  {}",
            event,
            count_str,
            tags,
            width = col_width
        );
    }

    Ok(())
}
