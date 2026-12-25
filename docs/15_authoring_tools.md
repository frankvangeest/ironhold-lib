# Authoring tools: check, watch and inspect your project

> **Audience:** game designers and anyone writing RON. The `ironhold` command-line tool is **optional** — everything
> in the engine works without it — but it catches most authoring mistakes before you ever start the game.

The `ironhold` tool reads your project's RON files and assets **without starting the
engine**. Elsewhere in these docs it also appears as `ironhold_cli validate …`; it is the same tool.

> **If you only have the web build** (no tool): you lose the early checks, not the engine. The same mistakes show up
> later as warnings in the browser's DevTools console (F12 → Console). A mistake in the project file or in one of
> its catalogs (state machine, asset catalog, prefab catalog, stats, items, model fixes) stops the game on an
> **error screen** that names the file, the line and column and what the parser said (see
> [The error screen](#the-error-screen-project-file-and-catalogs)); a typo in a scene, a behavior or a dialogue file is only
> logged in the console and that file is ignored. Before the error screen existed, a broken `.project.ron` left
> a black canvas. A scene that a `LoadScene` action loads (the pause menu's Main Menu, a Retry) and that cannot be loaded (file
> missing, RON error) also ends on the error screen, with the entry labelled `scene`. One known cause is left: a `?scene=` name in the page address that does not exist still leaves a
> black canvas (the console has the error); if you see one, open the console.
> Everything the tool checks is also described in [20_data_formats.md](20_data_formats.md).

## 1. Getting the tool

Today you build it once from the repository: `cargo build -p ironhold_cli --release`. That produces a single
`ironhold` program (`ironhold.exe` on Windows) in your Cargo output folder (`target/release` unless your machine
redirects it) that needs no install, so an engineer can build it once and hand you the file. You can also run it
without copying anything: `cargo run -p ironhold_cli -- <args>`. A prebuilt download on a GitHub release is planned;
this section will link to it when it exists.

## 2. The edit–check loop

1. Start `ironhold watch <project_dir>` in a terminal and leave it running. Every time you save a `.ron` file in the
   project it re-checks and prints one line: `OK`, or the problems with the file, line and column.
2. Before you commit or share a project, run `ironhold validate <project_dir>` once; add `--strict` to also catch
   dead data (see §4).
3. Exit codes (useful in scripts): `0` all valid · `1` errors, or strict warnings when `--strict` · `2` tool/IO error.

```bash
ironhold watch    assets/projects/quick_scene/
ironhold validate assets/projects/particles_demo/
ironhold validate --strict assets/projects/particles_demo/
```

Sample `watch` output (each save prints the changed file and a result):

```
[14:24:15] scenes\main.scene.ron
           →  ERROR (1 issue)
             scenes/main.scene.ron: line 12, col 5: unknown field `directioonal`

[14:24:32] scenes\main.scene.ron
           →  OK (6 files)
```

(The tool prints your operating system's path separator in its own output. In RON files always write `/`.)

## 3. Reading a report

- **Fix the first parse error first.** If a file does not parse, the checks that depend on it (for example the
  button-wiring checks when `state_machine.ron` is broken) are skipped rather than guessed, so later problems only
  appear once the earlier one is fixed.
- **Per-file errors** (parse errors with line and column) come first; **Cross-file checks** are mistakes that only
  show up when files are compared (a key that does not exist in `assets.ron`, a button nothing listens to).
- **Strict checks** (`--strict`) are advisory "dead data" and "probably not what you meant" findings; they also make
  the exit code `1`.
- **Finding a problem's code.** The plain output prints the message but **not** the short diagnostic code. Add
  `--json` (before the command name: `ironhold --json validate …`) to see each problem's `type`, e.g.
  `unreachable_trigger`. The tables below list both the message wording and the code so you can look either up.
  Parse errors report the type `parse_error`.

## 4. What `validate` catches

**Always checked** (errors). "Fix" says what to change; the matching format is in [20_data_formats.md](20_data_formats.md).

### Typos and missing keys
| What you see / what is wrong | Code | What breaks if ignored | Fix |
|---|---|---|---|
| a RON parse error (line and column, e.g. "unknown field") | `parse_error` | the project file and the catalogs it names (state machine, asset, prefab, stats, items, model fixes): the game stops on an error screen; scenes, behaviors and dialogues: the file is ignored | fix the spelling/structure at that line; struct fields are strict |
| an effect/decal/audio/prefab/modifier key used in an action or scene that is not defined in `assets.ron` / `prefabs.ron` / `stats.ron` | `missing_reference` | the action does nothing or the entity does not spawn | add the key to the catalog or fix the typo |
| a prefab's `behavior` / `dialogue` / `animation_policy` file path that does not exist | `missing_file` | a character with a missing animation policy is **permanently invisible** in the web build | fix the path |
| a `Spawn(...)` action's `spawn_point` is not in any scene's `spawn_points` | `missing_reference` | the entity silently appears at the world origin | add the spawn point or fix the name (a `{self}`/`{target}` template is skipped) |
| a merchant's `currency_stat`, a `stock[].item_key`, an `inventory.initial_items[].item_key`, an `AddItem`/`RemoveItem`/`TransferItem`/`UseItem`/`BuyItem` item key, an `ItemDef.currency_stat`, or an `interactable.requires_item` that does not exist | `missing_reference` | the shop/item does not work; a `requires_item` typo **permanently blocks every player** | fix the key |
| `UseItem("x")` where item `x` has no `use:` block in `items.ron` | `use_item_without_use_block` | using it always fails (`item.use_failed`) | add a `use:` block, or remove the action |
| `SellItem` / `DestroyItem` with `count: 0` and no `all: true` | `item_count_zero` | it does nothing and is always refused | set `count` to 1 or more, or `all: true` |
| an action bar slot with both `item:` and `do_actions:` | `action_slot_item_and_actions` | the `do_actions` are dead (the item slot fires `UseItem`; at load the item wins) | remove one of them |
| an `assignable: true` action bar slot with `do_actions:` or with its own `icon:` | `action_slot_assignable_and_actions`, `action_slot_assignable_with_icon` | the `do_actions` never run (it fires the item it holds), or the own icon would cover every item assigned | remove `do_actions` / `icon:` |
| two `ActionBar`s of one scene with the same `id` when either has an assignable slot | `action_bar_duplicate_id` | the player's assignments are kept per bar id and slot key, so they collide | give each bar its own `id` |
| `AssignBarSlot` / `ClearBarSlot` naming a bar and slot that no scene has as an `assignable` slot; `AssignBarSlot` with an item with no `use:` block, a currency item or an unknown one | `assign_unknown_slot`, `assign_item_without_use_block`, `assign_currency_item`, `missing_reference` | the action is always refused (`action_bar.assign_failed`) | fix the bar id, slot key or item, or mark the slot `assignable: true` |
| an action bar slot `item:` that is not in `items.ron` or has no `use:` block | `missing_reference` / `use_item_without_use_block` (the slot counts as a `UseItem`) | the slot reads 0 and never fires, or pressing it only reports `item.use_failed` | fix the key, or add a `use:` block |
| an `InventoryPanel` (in any scene, also inside a `Group`) with fewer cells (`columns * rows`) than the player's bag (`player_inventory.max_slots`, default 20) | `inventory_panel_smaller_than_bag` | items in the extra bag slots are invisible and cannot be used | set `player_inventory: (max_slots: N)` in the `.project.ron` to the panel's slot count, or make the panel bigger |
| a `UseItem` inside an item's own `use:` `do_actions` | `use_item_inside_use` | it is skipped at runtime (it could loop forever inside one frame) | remove it; run the other item from a rule on `item.used:<key>` |
| `{target}` inside an item's `use:` `do_actions` | `use_item_target_token` | it is never filled in there (only `{self}`, the player, is) | remove it |
| a dialogue `jump_to` that names no node (and is not `"__end__"`) | `missing_reference` | the dialogue panel silently closes mid-conversation | fix the node id |
| a dialogue condition `stat_key` that is not in `stats.ron` | `missing_reference` | the choice is hidden forever, with no message | fix the stat key |
| two dialogue nodes with the same `id` in one file | `duplicate_node_id` | every later duplicate is unreachable | make ids unique |
| an `ItemDef.icon_sheet`, an action-bar `icon`/`icon_sheet`, an `IconButton` `icon_on`/`icon_off`, a world stat bar icon/texture, or a `target_indicator.texture` (looked up in `decals`, not `textures`) that is not in the matching `assets.ron` section | `missing_catalog_key` / `missing_reference` | a blank image with no warning | add or fix the key |

### Files and paths
| What you see | Code | What breaks if ignored | Fix |
|---|---|---|---|
| a scene/dialogue/behavior/catalog/`state_machine_path` path that does not exist (including `initial_scene` and every `LoadScene`/`LoadSceneOverlay`/`PreloadScene`/`ToggleOverlay` target) | `missing_file` | the scene never loads | fix the path; scenes outside `scenes/` are parsed and checked too |
| a path that exists but with the wrong **case** or a `\` separator | `path_case_mismatch` | works on Windows, **404s in the browser** | write every path with forward slashes and the file's exact on-disk casing |
| an `assets.ron` model/texture/audio/decal path, a material's texture/shader/splatmap path, a `global_environment` path, or a scene terrain path whose file is missing or mis-cased | `missing_file` / `path_case_mismatch` | 404 in the browser | fix the path (these are relative to the `assets/` folder) |
| an absolute path (pasted from a file browser) in any of those fields | `absolute_asset_path` | resolves against your machine only | use a path relative to `assets/` |
| a catalog path configured in the `.project.ron` that does not exist | `missing_file` | that catalog does not load | fix the field |

### Logic wiring
| What you see | Code | What breaks if ignored | Fix |
|---|---|---|---|
| a `Button`, `IconButton`, key binding or gamepad binding whose `ui.button_pressed:<trigger>` is not handled by any binding in `state_machine.ron` or a `behaviors/*.behavior.ron` file (also the built-in panel triggers such as `close_inventory`, `take_all_from_container` when that panel is in a scene; `buy_item:<key>` and `use_item:<key>` are not checked: the engine runs Buy and Use itself unless a rule binds the click) | `unreachable_trigger` | "I clicked the button and nothing happened" | add a binding for the trigger, or remove the button |
| a state machine / behavior / dialogue file that fails to parse | `parse_error` | the button-wiring checks are skipped for the whole project | fix that file's parse error first |

### Online backend

`ironhold backend config <project>... [--out <dir>]` generates the server config for the Nakama module (a server-admin step, see [Running against a Nakama server](20_data_formats.md#running-against-a-nakama-server); `backend/up.sh` runs it for you on a local development server, see [backend/README.md](../backend/README.md)): it prints `ironhold_games.lua`, or with `--out` writes it together with the generic `ironhold.lua`. Always name every project the server hosts: the file is the complete list of games, and a game left out can no longer sign in. It refuses an invalid `backend.ron` or a `game_id` used twice.

| What you see | Code | What breaks if ignored | Fix |
|---|---|---|---|
| a `backend.ron` that does not parse, has an unsupported `schema_version`, an invalid or duplicate `game_id`/leaderboard name (`[a-z0-9_]`, 1-32 characters) (or, when `game_id` is omitted, an invalid or missing `project_id`), a bad `fake://` option, a `request_timeout_secs` outside 1-120, a `server_key` that is empty, longer than 64 characters, or contains a space, a `:` or a non-ASCII character, or an `endpoint` that is not `fake://`, `https://` or `http://` | `backend_config` | the project runs offline; the engine logs the same reason | fix the file |
| an `endpoint` using plain `http://` to a host outside localhost/LAN | `backend_endpoint_http` | a hosted `https` page cannot reach it, and traffic is unencrypted | use `https://` |
| `SubmitScore`/`FetchLeaderboard` naming a leaderboard that `backend.ron` does not declare | `undeclared_leaderboard` | the action always answers its failure event | declare it in `backend.ron` or fix the name |
| `FetchLeaderboard` with `count` 0 or above 10 | `leaderboard_count_range` | the engine clamps it to 1-10 | use 1-10 |
| `JoinLobby` with `row` outside 1-10 | `lobby_row_range` | the action always answers `lobby.join_failed:no_lobby` | use 1-10 |
| `CreateLobby` with `max_players` outside 2-8 | `lobby_max_players_range` | the engine clamps it to 2-8 | use 2-8 |
| `CreateLobby` with a `name` that is not in `lobby_names` of `backend.ron` | `lobby_name_not_declared` | the action always fails (`lobby.create_failed:server`); a server refuses any other name | add the name to `lobby_names` or use a declared one |
| a lobby action in a project whose `backend.ron` does not list `Lobbies` in `features` (reported once per file) | `lobby_feature_not_declared` | every lobby action answers `lobby.<op>_failed:not_enabled` | add `Lobbies` to `features` |
| `--strict`: a rule that writes an engine-owned variable (`SetVariable`/`IncrementVariable` on a key starting `backend.`, `leaderboard.` or `lobby.`) | `reserved_variable_write` | the engine overwrites it at the next backend reply | read it with a `Label` instead of writing it |
| `--strict`: `sell_price` on a currency item; `SellItem` on an item no merchant buys; `DestroyItem` on a `destroyable: false` item; an interactable's `requires_item` key that can be destroyed or sold; a merchant `sell_price` above its own `buy_price` | `sell_price_on_currency_item`, `sell_item_never_succeeds`, `destroy_item_not_destroyable`, `key_item_destroyable`, `key_item_sellable`, `sell_price_above_buy_price` | the sale or destroy is always refused, or a quest key can be thrown away or sold (soft-lock), or buying and selling back makes gold | give the item a `sell_price` (or the merchant one), set `destroyable: false` / drop the key's `sell_price`, or lower the sell price |
| `--strict`: an item slot whose item is a currency item; an item slot with no `icon:` in a scene with no `InventoryPanel`; an item slot on a bar for seat p2 or higher | `action_slot_currency_item`, `action_slot_item_no_icon_source`, `action_slot_item_other_player` | the slot always reads 0, or has no picture (the item icon is read from an `InventoryPanel`; any scene of the project counts, and the check does not know which scene is loaded together), or uses the item on player 1 | use a non-currency item, set `icon:` on the slot (or add an `InventoryPanel`), or keep item slots on player 1's bar |
| `--strict`: an assignable slot in a project with no `InventoryPanel`; an assignable slot while an `InventoryPanel` is always on screen (`initially_hidden: false`); an assignable slot on a bar for seat p2 or higher | `assignable_slot_no_panel`, `assignable_slot_bag_always_open`, `assignable_slot_other_player` | the player can only fill it with an `AssignBarSlot` action, or a click can only pick its item up (the bag is always open) and never use it, or an item put on it acts on player 1 | add an `InventoryPanel` (the bag menu's Put on bar), or keep assignable slots on player 1's bar |
| `--strict`: an `InventoryPanel` with more cells than the player's bag holds | `inventory_panel_larger_than_bag` | the extra cells are drawn faded and do nothing (fine for deliberate locked slots) | set `player_inventory: (max_slots: N)` to the panel's slot count, or shrink the panel |
| `--strict`: an online action in a project with no `backend_path` | `online_action_without_backend` | it only ever answers `backend.offline` | add `backend_path` or remove the action |
| `--strict`: `JoinLobby` when no rule in the project runs `ListLobbies` | `join_without_list` | no row is ever filled, so every join answers `lobby.join_failed:no_lobby` | run `ListLobbies` first (e.g. on `backend.signed_in`) |
| `--strict`: an item's `use:` with an empty `do_actions` | `empty_item_use` | using it only consumes the item | add actions, or drop the `use:` block |
| `--strict`: `use:` on a currency item (`currency_stat`) | `use_on_currency_item` | it can never run: a currency item becomes its stat and never sits in the bag | drop the `use:` block |
| `--strict`: a rule bound to a `lobby.` event the engine never emits (a typo such as `lobby.joind` or `lobby.join_failed:fulll`) | `unknown_lobby_event` | the rule never fires | fix the name (the events are in the table under [Online events](20_data_formats.md#online-events), the reasons in [Lobbies](20_data_formats.md#lobbies)); the `lobby.` prefix is reserved for the engine, so name your own events differently |
| `--strict`: a Label bound to a `lobby.` variable the engine never writes (`lobby.current.nmae`) | `unknown_lobby_variable` | the label stays empty | fix the name |
| `--strict`: a Label bound to a lobby row past the end (`lobby.11.name`, `lobby.member.9.name`) | `lobby_row_binding_out_of_range` | the list shows at most 10 rows and a lobby holds at most 8 players, so it is always empty | use a row in range |
| `--strict`: `SubmitScore` whose `score_var` nothing in the project writes | `score_var_never_written` | the submit fails or sends a stale value | write it with `SetVariable`/`IncrementVariable` |
| `--strict`: a `game_id` also used by another project in the same folder | `duplicate_game_id` | both games would share leaderboards on one server | give each project its own `game_id` |
| `--strict`: a local-network `http://` endpoint | `backend_plain_http` | fine on a LAN, unusable from a hosted page | use `https://` before publishing |
| `--strict`: `server_key` next to a `fake://` or missing `endpoint` | `backend_server_key_unused` | the key is never used | remove it, or set a real `endpoint` |
| `--strict`: `server_key: "defaultkey"` on an `https://` endpoint | `backend_default_server_key` | Nakama's built-in key is known to everyone, so it does not tell your server from any other | set your own `socket.server_key` on the server and use it here |

### Scenes and UI layout
| What you see | Code | What breaks if ignored | Fix |
|---|---|---|---|
| a scene with a wrong `schema_version`, an empty or duplicate entity / world-label / UI id (a `Group` may have no id; UI ids must be unique across nested groups) | `invalid_scene` | unpredictable results; only the first problem per scene is reported, so fix and re-run | make ids unique and non-empty |
| a `Group` with a negative or non-finite `gap`/`padding`/`width`/`height` | `invalid_group_value` | the layout is wrong | use numbers >= 0 |
| a `Group` nested deeper than 16 levels | `ui_depth_exceeded` | the deeper children are **never spawned** | flatten the nesting |
| a `SetUiVisible` with an empty id, or an id that matches no UI node in any scene or overlay (nested groups and `ActionBar` slot actions are scanned) | `set_ui_visible_empty_id` / `set_ui_visible_unknown_id` | the action does nothing at runtime (a typo is the usual cause) | use the `id` of a `ui:` node. Validate only checks the id exists somewhere in the project; at runtime it must be in the currently loaded scene or overlay |
| a `SetUiVisible` whose target is, or contains, a dialogue/inventory/shop/container panel or an `ActionBar` | `set_ui_visible_unhideable_target` | panels open and close with their own actions, and an `ActionBar`'s keys would keep firing while hidden (an `ActionBar` itself cannot be hidden yet) | target a `Group` that does not contain them; move the bar/panel outside it |
| a `Label`/`Button` with `font_size` <= 0 | `invalid_font_size` | renders nothing | use a positive size |
| a scene's `default_focus` that is not the id of a `Button` / `IconButton` of that scene | `unknown_default_focus` | the pad focus falls back to the top-left-most button (one warning at load) | write the id of a button of that scene (the message lists them) |
| a `Button` / `IconButton` whose rule runs `Quit` (directly, or through a transition into a state whose `entry_actions` run it) with neither `requires_quit: true` nor an `app.quit_unsupported` rule in `global_on` or in the state the game is in when the `Quit` runs (for a `Quit` reached through a transition, the transition's target state) (`--strict`) | `quit_button_unhandled` | in a browser `Quit` cannot close the tab, so the button does nothing | add `requires_quit: true` to the button (the web build then leaves it out), or add a rule for `app.quit_unsupported` |
| `requires_quit: true` on a button that no rule in `state_machine.ron` runs `Quit` for (`--strict`; behavior files are not scanned) | `requires_quit_without_quit` | the button disappears on the web for no reason | remove `requires_quit`, or bind `Quit` |
| a scene's `default_focus` that names a `requires_quit: true` button (`--strict`) | `default_focus_requires_quit` | the button does not exist on the web, so the focus falls back | choose another button |
| two `Button` / `IconButton` with one id in a scene (`--strict`) | `duplicate_button_id` | `default_focus` and id lookups use the first one | give each button its own id |
| a scene with buttons whose `scene_key_bindings` or the project's `global_key_bindings` bind Enter, NumpadEnter or an arrow key (`--strict`) | `menu_key_binding_overlap` | in a menu those keys also press and move the focused button, so the binding fires as well | use other keys for those bindings |
| a `label_depth_scale.min_scale` outside `[0.0, 1.0]` | `label_depth_scale_min_scale_out_of_range` | labels scale incorrectly | use a value in range |
| a scene `lighting.ambient` with a negative or non-finite (`NaN`, `inf`) component, an `ambient_brightness` that is negative or non-finite, a `shadow_map_size` / `point_shadow_map_size` that is not a power of two between 64 and 4096, or a directional light with `num_cascades: 0`, a `shadow_distance` of 0.1 or less (or non-finite), or a `cascade_overlap` outside 0.0 up to but not including 1.0 | `invalid_lighting` | a NaN poisons the whole scene's lighting and a negative value darkens it; an oversized shadow map exhausts GPU memory (a point map of 0 or above the device limit is a GPU error); the cascade values make Bevy panic, killing the game. The runtime warns and falls back: white at brightness 80 for both ambient fields, 2048 / 1024 for a bad directional / point shadow size, Bevy's default cascades | use finite values >= 0, a size such as 512, 1024, 2048 or 4096, `num_cascades` >= 1, `shadow_distance` > 0.1 and `cascade_overlap` in [0, 1) |

### Cameras and input
| What you see | Code | What breaks if ignored | Fix |
|---|---|---|---|
| a `camera_modes:` preset named the reserved key `"default"` | `reserved_camera_mode_key` | `SetCameraMode(mode: "default")` always restores the camera's own starting mode, never your preset | rename the preset |
| a `Party(...)` entry in the `camera_modes:` registry | `unsupported_registry_camera_mode` | a `SetCameraMode` cannot reach it | use `Orbit(...)` or another single-camera mode |
| a `Fixed.look_at_entity` that does not exist, or a `SetCameraMode` whose `mode` is in no scene's registry | `missing_reference` | the camera mode never applies | fix the entity id or the registry |
| a scene with 2 or more `tags: ["player"]` entities and no `screen_layout:` (a scene with a flycam entity is exempt) | `missing_screen_layout` | the runtime keeps one camera on the first player and warns | write `screen_layout: Split(orientation: Vertical)`, `Shared(zoom_margin: 6.0)` or `Single` |
| a scene with `seats:` (open seats) whose `screen_layout` is not `Split(orientation: Grid, ..)` (was `join_prefab_keys_without_grid`) | `open_seat_needs_grid` | a hot join only happens on a Grid split, so nobody can ever join | add the Grid layout or remove the `seats:` entries |
| a Grid scene with `seats:` that places fewer than 2 players, or that has a flycam entity (was `join_prefab_keys_not_joinable`, and `unreachable_join_slot`: a seat beyond p4 is now a parse error naming the seat) | `open_seat_unjoinable` | a hot join needs the scene to start with 2 or more placed players (no flycam) in a `Split(orientation: Grid, ..)` layout, so nobody can ever join | place 2 players (or remove the flycam) or remove the `seats:` entries |
| `--strict`: a `Split` or `Shared` `screen_layout` on a scene with fewer than 2 placed players | `screen_layout_needs_two_players` | the runtime ignores the layout below 2 players | use `Single` or remove the field (with open seats present the message says the open seats need 2 placed players in a Grid layout instead) |
| `split:` / `party:` written at the top level of a scene | parse error with a hint | the scene does not load | write `screen_layout: Split(..)` / `Shared(..)` instead |
| `screen_layout: Split(orientation: Grid, dynamic: ..)` | `grid_with_dynamic` | dynamic split is always 2-way; the runtime ignores the grid | drop `dynamic`, or use Vertical / Horizontal |
| `split:` / `party:` still on a player prefab (`components:`, `camera:` or inside `camera_mode: Orbit(..)`) | parse error with a hint (only one prefab is reported at a time: search `prefabs.ron` for `split:` and `party:`) | the prefab catalog does not load | move the block to the scene as `screen_layout:` (see "Removed: split/party on the player prefab" in [20_data_formats.md](20_data_formats.md)) |
| a `seat:` that is not `"p1"` to `"p4"` in lowercase (`"P2"`, `"p0"`, `"p5"`, `"2"`), on a scene entity, `Spawn`, `ActionBar`, `CameraShake` or `SetCameraMode` | parse error with a hint (`unknown seat "P2"; write "p1" to "p4"`) | the file that contains it does not load | write `"p1"` to `"p4"`, lowercase (see "Players and seats" in [20_data_formats.md](20_data_formats.md#players-and-seats)) |
| `player_index:` still on a player prefab, or `owner_player:` still on an `ActionBar`, `CameraShake` or `SetCameraMode` | parse error with a hint naming `seat:` (`player_index` 0 is `"p1"`, 1 is `"p2"`; `owner_player` 0 is `"p1"`, 1 is `"p2"`). `ironhold validate` prints the hint for every file kind; the error screen shows it only for the project file and the catalogs it loads (prefab catalog, state machine, items), not for scenes, behaviors or dialogues (run `ironhold validate` or open the console there) | the file that contains it does not load | write `seat: "p{N+1}"` on the scene entity (and on a `Spawn`) instead of `player_index`, and `seat: "p{N+1}"` instead of `owner_player` (see "Removed: `player_index` and `owner_player`" in [20_data_formats.md](20_data_formats.md#removed-player_index-and-owner_player)) |
| `inputs:` still on a player prefab (keys and controller moved to the project's `seat_inputs:`, the scheme to `components.controls`) | parse error with a hint (only one prefab is reported at a time: search `prefabs.ron` for `inputs:`; `gamepad_index: 0` is now `gamepad: 1`) | the project does not load | move the keys into a `seat_inputs:` entry, `controls:` into the prefab's `components:` |
| `controls:`, `gamepad_index:` or `target_range:` inside a `seat_inputs:` entry | parse error with a hint each (`controls` and `target_range` belong to the prefab's `components:`; `gamepad_index` is `gamepad:`, counted from 1) | the project does not load | follow the hint |
| `left:` or `right:` inside a `seat_inputs:` entry | parse error with a hint: removed, write `turn_left`/`turn_right` (Q/E by default) for keys that turn the character or `strafe_left`/`strafe_right` (A/D by default) for keys that move it sideways | the project does not load | follow the hint |
| `strafe_mouse_button:` inside a `seat_inputs:` entry | parse error with a hint: removed, A/D always strafe; hold the right mouse button to turn with the camera, the left to orbit it | the project does not load | follow the hint |
| `look_left`, `look_right`, `look_up` or `look_down` inside a `seat_inputs:` entry | parse error with a hint: renamed `camera_left`, `camera_right`, `camera_up`, `camera_down` | the project does not load | rename them |
| `gamepad_deadzone:` inside a `seat_inputs:` entry | parse error with a hint: removed, split into `left_stick_deadzone` (default 0.15) and `right_stick_deadzone` (default 0.22) | the project does not load | write the old value into both to keep about the same zone, or raise `right_stick_deadzone` if the camera keeps turning after you let go |

(The three hints above fire only for a `seat_inputs:` entry in the project file; `InputMap` is never written in RON and prefab `inputs:` is gone.)

| `Party(...)` as a player prefab's own `camera_mode`, or a `flycam`-tagged prefab whose `camera_mode` is not `Flycam(...)` | `unsupported_prefab_camera_mode` | the runtime silently falls back | use `Orbit(...)` / `Flycam(...)` |
| an unrecognised `orbit_button` / `character_rotate_button` / `look_button` value, or an unrecognised gamepad button name in `global_unclaimed_gamepad_bindings`, `global_claimed_gamepad_bindings` or `scene_unclaimed_gamepad_bindings` | `invalid_binding` | the orbit/look settings fall back to `"Either"`; a bad gamepad button name makes that binding never fire | use a supported value (see [20_data_formats.md](20_data_formats.md)) |
| a camera `recenter` with a negative `delay_secs` or a `speed_deg` of 0 or less | `invalid_recenter` | the camera would never settle, or swing the wrong way | write `delay_secs` of 0 or more and a positive `speed_deg` |
| an unrecognised flycam movement key (`forward`, `backward`, `left`, `right`, `up`, `down`), an unrecognised action-bar slot `key`, or an unrecognised key name in a `seat_inputs:` entry of the project file (`forward`, `turn_left`, `strafe_left`, `jump`, `target_next`, `camera_*`, ...) | `invalid_key` | a flycam key silently falls back to its default key, and a seat's key is silently left unbound, with **no warning at all** at runtime | fix the key name |

### Action bars
| What you see | Code | What breaks if ignored | Fix |
|---|---|---|---|
| two slots in one `ActionBar` whose keys resolve to the same key | `duplicate_key` | they share one cooldown and one set of event names | give each slot a unique key |
| slots in two different `ActionBar`s that resolve to the same key | `cross_bar_duplicate_key` | cooldown and intent events are keyed by the slot key scene-wide, so a rule for one bar's slot also fires for the other | use distinct keys across bars |
| an unrecognised slot `gamepad_key` | `invalid_gamepad_key` | the slot never fires from the gamepad | fix the button name |
| one player with two or more slots on the same gamepad button | `same_player_gamepad_duplicate_key` | the slots collide | give each slot its own button |
| a slot with a `gamepad_key` on a bar whose seat writes `gamepad: None` in `seat_inputs` (a bar with no `seat:` counts as p1; this check was `gamepad_key_without_gamepad_index`, when the controller was written on the prefab) | `gamepad_key_on_keyboard_seat` | the controller binding never fires (the keyboard key still works) | remove `gamepad: None` from that seat, or remove the `gamepad_key` |
| a slot `cost` stat that the prefab of the player in the bar's seat does not declare in `stat_templates` (a bar with no `seat:` counts as p1) | `missing_player_stat_template` | the cost silently uses the shared global stat pool instead of that player's own | add the stat to the prefab's `stat_templates` |
| an action-bar slot's `mouse_button` that is not `"Left"`, `"Right"` or `"Middle"`, or two slots of one player on the same mouse button | `invalid_mouse_button` / `duplicate_mouse_button` | the slot never fires from the mouse / one click fires both slots | fix the name; give each slot its own button |

### Flycam and spawning
| What you see | Code | What breaks if ignored | Fix |
|---|---|---|---|
| two or more `tags: ["flycam"]` entities in one scene | `duplicate_flycam_entity` | only the last one is used, the rest are discarded | keep one flycam entity |
| a prefab tagged both `"player"` and `"flycam"` | `flycam_player_tag_conflict` | it spawns as a camera only and its player parts never spawn | use `camera_mode: Flycam(...)` on a `"player"` prefab, or drop the `"player"` tag |
| a flycam prefab that sets a `model`, `shape`, `primitive` or `children` | `flycam_model_never_renders` | a flycam is camera-only, so that body never appears | remove the field, or spawn the body as a separate entity |
| an open seat (`seats:`) whose prefab has no `"player"` tag, is primitive-shaped, or is tagged both `player` and `flycam` (it spawns as a flycam) (was `unsupported_join_prefab`) | `open_seat_prefab_not_player` | hot-join refuses the prefab, so nobody can join there; the load drops the entry with a warning | use a GLB (Actor-kind) player prefab |
| an open seat (`seats:`) whose prefab is not in `prefabs.ron`, or whose prefab's model key is not in the asset catalog (the runtime drops such an entry at scene load with the same wording) | `missing_reference` | nobody can join there; fix the prefab name or the model key |
| a primitive-shaped player prefab in a scene that has `terrain` | `unsupported_primitive_player_on_terrain` | primitive players are not supported on terrain yet | use a GLB (Actor-kind) player prefab, or remove the terrain |
| `{new_id}` used anywhere except a `Spawn` action's `id` | `misplaced_new_id_token` | it is not substituted and appears as literal text at runtime | move it into the `Spawn` `id` |
| a `FirstPerson` camera's `aim_target` with `radius_deg` outside 0 to 90, or `range` of 0 or less | `invalid_aim_target` | the crosshair never targets anything | use a radius between 0 and 90 (default 3) and a positive range |
| `Spawn` of a prefab that is `kind: Primitive` | `spawn_primitive_prefab` | `Spawn` builds the entity from a `model`, so a primitive-shaped prefab is skipped at runtime and nothing appears | place it in the scene's `entities:` (to bring one back, hide it with `SetEntityVisible` and reset its stats), or give the prefab a model |
| a `PlayAnimationOn` `start_at_fraction` outside `[0.0, 1.0]` | `animation_start_at_fraction_out_of_range` | it is a fraction of the clip, not seconds | use a value between 0 and 1 |
| a prefab `stat_label`/`world_stat_bar` keyed `{self}.<stat>` with no matching `stat_templates` entry | `missing_stat_widget_template` | the widget renders empty with no further warning | add the stat to the prefab's `stat_templates` |

### Players, items and dialogue
| What you see | Code | What breaks if ignored | Fix |
|---|---|---|---|
| two player entities in one scene with the same explicit `seat:` (this check was `duplicate_player_index`, strict-only, before seats; it is now always on) | `duplicate_seat` | the engine gives the later player the lowest free seat at run time (warning `seat p2 is already taken in this scene; this player takes seat p3. Give each player its own seat:.`), so the label and ring stay unique, but the seat you wrote is not the one you get: its P-label, and any `seat:` bar or camera action, follow the new seat | give each player their own seat |
| a scene with 2 or more placed players where one has no `seat:` | `missing_seat` | a seatless player takes the lowest free seat, which may not be the one you meant (the engine warns when that is not p1) | write `seat: "p1"` to `"p4"` on every player |
| a `seat:` on a scene entity or `Spawn` whose prefab is not tagged `"player"` | `seat_on_non_player` | the engine ignores the seat and warns | remove the seat, or tag the prefab `"player"` |
| an `ActionBar`, `CameraShake` or `SetCameraMode` with a `seat:` that no player in the project can fill (no scene places one, no `Spawn` names it, no hot-join entry covers it) | `unknown_seat_ref` | the bar never fires and the camera action does nothing (with a warning). The check is project-wide: it does not know which scene is loaded together | fix the seat, or place a player in it |
| a seat that is used in a scene (placed, or created by a `Spawn`, or an open seat of `seats:`) but has no entry in the project's `seat_inputs:` (seat p1 needs none) | `seat_unconfigured` | the seat gets the default keys, the same as seat p1, so both players move together | add `(seat: "p2", forward: .., run: .., target_next: ..)` to `seat_inputs:` |
| two seats of one scene using the same keyboard key (compared on the keys each seat resolves to, defaults included; `interact`, the controller buttons and the mouse buttons are not compared). Not reported for a seat that is already `seat_unconfigured` | `seats_share_key` | one press drives both players (a key left out is the SAME default for every seat) | write another key in the `seat_inputs:` entry of the later seat |
| two seats of one scene on the same controller (`gamepad:` written twice, or a written number that is another seat's default). A join-only seat is left out (its controller is ignored) | `duplicate_gamepad` | one physical controller drives both players (this check was `duplicate_gamepad_index`, when the controller was written on the prefab) | `gamepad: None` on the seat that plays on the keyboard, or give each seat its own number |
| `gamepad: 0` in a `seat_inputs:` entry | parse error, no check code | the project does not load (the error screen shows the text `controllers count from 1: write gamepad: 1 for the first controller, or None for keyboard only`) | controllers count from 1: write `gamepad: 1`, or `None` for keyboard only |
| two entries for one seat in `seat_inputs:` | parse error, no check code | the project does not load (`seat p2 has two entries in seat_inputs; keep one entry per seat`) | keep one entry per seat |
| a `seats:` entry for a seat beyond p4 (`seat: "p5"`) | parse error naming the seat, no check code | the scene does not load (it was `unreachable_join_slot`) | use `p1` to `p4` |
| an open seat (`seats:`) whose spawn point (the written `spawn_point:`, else `player_{N}_start`, `N` the seat number: p3 needs `player_3_start`) is not in the scene's `spawn_points` | `open_seat_spawn_point_missing` | the joining player spawns next to player 1 | add the spawn point, or name another one with `spawn_point:` |
| a `seats:` entry for a seat a placed player holds, or two `seats:` entries for one seat | `duplicate_seat` | an open seat starts empty, so a placed player cannot sit in it; the second entry can never be used | remove the entry, or give the placed player another seat |
| `JoinPlayerBySeat("p4")` (in any rule, action bar slot, dialogue, item or behavior) when no scene of the project opens that seat in `seats:` (a seat a placed player holds is not open) | `join_seat_not_open` | the join is always refused | add a `seats:` entry for the seat to the scene that should open it, or fix the seat |
| `join_prefab_keys` on a scene | parse error with a hint (`join_prefab_keys moved to seats:`; the CLI prints the hint, in the browser the scene fails to load and the error is in the console only) | the scene does not load | one `seats:` entry per `Some` slot: list position N (from 0) is seat p{N+1}; drop the `None` entries |
| a catalog file (`assets.ron`, `prefabs.ron`, `stats.ron`, `items.ron`) that fails its own rules, e.g. an empty model path, a `Foliage` prefab missing its `foliage` block, a stat with `min > max`, an item with `max_stack: 0` | `invalid_asset_catalog` / `invalid_prefab_catalog` / `invalid_stat_catalog` / `invalid_item_catalog` | the catalog misbehaves at runtime | fix the entry named in the message |
| the `.project.ron` itself invalid (`schema_version`, `max_frame_delta_secs` outside about 0.03 to 60 seconds, or a `ui_scale` block with a non-positive `reference`, a `min_scale` below 0.05 or above `max_scale`, a non-positive `max_scale`, or a negative or oversized `snap`, or a `player_inventory.max_slots` outside 1 to 256) | `invalid_project_config` | a crash, permanent slow motion, or (for `ui_scale`) the engine ignoring the block and leaving the UI at 1.0; a `player_inventory.max_slots` outside 1-256 does not crash: the game uses the nearest allowed value and the console says so | fix the field; the message names it, e.g. "`ui_scale.min_scale` (1.5) > `ui_scale.max_scale` (1): swap them" |

### Strict-only checks (`--strict`)
Every row here, including the pause checks (`unrecoverable_pause`, `toggle_pause_in_entry_exit`, `pause_in_behavior`, `pause_without_resume`, `delayed_event_while_paused`, `claimed_gamepad_collision`, `overlay_scene_bindings_ignored`) and `sub_step_duration`, only run with `ironhold validate --strict`.

| What you see | Code | Meaning |
|---|---|---|
| a slot with `mouse_button` in a scene where no player camera is a `FirstPerson` camera with `capture_cursor: true` | `mouse_button_without_capture` | the slot never fires (it fires only while the mouse is captured): give the player a captured first-person camera, or use a key |
| a slot with `mouse_button` in a scene that has such a first-person camera **and** a player with an Orbit camera whose `character_rotate_button` (it steers the character) or `orbit_button` is the same button | `mouse_button_shared_binding` | one click also steers or orbits: use `mouse_button: "Middle"`, or set `character_rotate_button: None` / another `orbit_button` |
| a `recenter` block on a prefab with a `FirstPerson` camera, or on a player of a scene whose `screen_layout` is `Shared` | `recenter_ignored` | those cameras have no yaw offset to recenter, so the block does nothing; remove it or use an Orbit camera |
| a player's first-person camera has `aim_target` but no placed entity has a `targetable: true` prefab | `aim_target_without_targetable` | the crosshair has nothing to aim at; place a targetable entity, or ignore if the targets are created by `Action::Spawn` (not seen by `validate`) |
| a prefab, effect, audio or decal key defined but never used | `unused_prefab` / `unused_effect` / `unused_audio` / `unused_decal` | dead data; delete or use it |
| text containing a non-ASCII character in a `Label`/`Button`/entity `label:`/`world_labels:`/dialogue text | `non_ascii_char_in_text` | renders as a box (the built-in font is ASCII-only); use plain ASCII (hyphen, straight quotes) |
| a `ui.button_pressed:<trigger>` binding that no button, key or gamepad binding can ever fire | `orphan_binding` | dead code left over from a scene rewrite |
| a catalog file exists at its default location but the `.project.ron` field is unset | `unset_catalog_path_with_convention_file` | the runtime loads **nothing** for that catalog even though `validate` read it |
| `logic/state_machine.ron` exists but `state_machine_path` is unset | `unset_logic_path_with_convention_file` | the file is checked by no tool and loaded by the runtime never |
| a `logic/rules.ron` file left on disk (`rules.ron` was folded into `state_machine.ron`'s `global_on`) | `leftover_rules_ron` | nothing loads it, so its rules never run; move them into `state_machine.ron` (`global_on`, or a state's `on:` for rules with a `when:` guard) and delete the file. Not reported when `state_machine_path` points at `logic/rules.ron` (that file is live) |
| a `Fixed(...)` camera with both or neither of `look_at`/`look_at_entity` | `camera_mode_fixed_ambiguous_look_at` / `camera_mode_fixed_missing_look_at` | working but ambiguous |
| a player's jump apex cannot clear its ground sensor | `jump_cannot_clear_ground_sensor` | the jump may never leave the ground; see `MovementConfig` in [20_data_formats.md](20_data_formats.md) |
| `max_walkable_slope_deg` outside `(0, 90]`, a negative `coyote_time_secs`, or a coyote time longer than the jump | `invalid_walkable_slope_limit` / `negative_coyote_time_secs` / `coyote_time_exceeds_jump_airtime` | the setting is ignored or masks the whole jump |
| `label_depth_scale.reference_distance` far outside the camera's radius range | `label_depth_scale_reference_distance_outside_camera_range` | depth scaling may never engage |
| a scene that places players in p1 and p3 but leaves p2 empty (a seat a `Spawn(seat: ..)` fills does not count as a gap; a scene with no placed players is skipped) | `seat_gap` | the viewports stay next to each other, the later player's viewport is labelled with its own seat number (P3), and a seat with no `seats:` entry can never be joined later either; fill the gap, open it in `seats:`, or move the player down |
| a `Spawn` of a player prefab without `seat:`, while a scene already places a player | `missing_seat` | the `Spawn` means p1 and is refused if p1 is filled. Only a warning, because a `Spawn` is not tied to one scene (so it can be a false alarm when the `Spawn` belongs to another scene) | write `seat: "p1"` (or the seat you mean) on the `Spawn` |
| an `ActionBar` with no `seat:` in a scene with 2 or more players | `action_bar_without_seat` | the bar belongs to p1 (a false alarm if a shared bar is deliberate); write `seat: "p1"` to say so, or give each player their own bar |
| a key written as an empty string `""` in a `seat_inputs:` entry | `empty_key_binding` | treated as an unrecognised key, so the binding is silently ignored; write `None` to unbind on purpose |
| one key bound to two actions in the same `seat_inputs:` entry (e.g. `turn_left` and `strafe_left` on `ArrowLeft`, compared on the resolved key) | `duplicate_input_key` | one press triggers both actions (turn **and** strafe); give each action its own key, or set one to `None` |
| `components: (controls: FirstPerson)` on a player prefab whose authored `camera_mode` is not `FirstPerson(...)` | `controls_camera_mismatch` | `controls: FirstPerson` only makes the run key hold-to-sprint, which is meant for a first-person camera; A/D strafe and Q/E turn in every scheme (a runtime `SetCameraMode` switch is invisible to `validate`, so a deliberate switch can ignore this); give the prefab a `FirstPerson(...)` camera |
| a seat's key (as resolved from its `seat_inputs:` entry, including the default WASD/Space/Shift/F/Tab keys of a seat with no entry) that is also an action-bar slot `key`, or a `scene_key_bindings` / `global_key_bindings` entry, in a scene that uses the seat | `movement_key_slot_collision` | one press both moves/acts and fires the slot or binding; rebind one of them, or set the seat's key to `None` |
| the key whose trigger runs `JoinPlayer` or `JoinPlayerBySeat(s)` (a `scene_key_bindings` / `global_key_bindings` entry) that is also a key of a seat that only fills by joining (for `JoinPlayerBySeat(s)` exactly seat `s`; for `JoinPlayer` any open seat) | `join_key_collides_with_seat` | pressing it moves the joined player and joins again; give the seat another key, or bind the join to another key |
| a scene with `seats:` where no `JoinPlayer` and no `JoinPlayerBySeat` for the seat is found **anywhere in the project's actions** (state machine, behaviors, dialogues, items and action bar slots; the trigger that runs the action is not checked, and an `EmitEvent` chain is not followed, so the message says "no join action found", never "unreachable") | `open_seat_no_join_action` | nobody can fill the seat; add a rule that runs `JoinPlayer`, or `JoinPlayerBySeat("p3")` |
| a `coop.player_joined:<suffix>` event binding (state machine, behaviors, transitions) whose suffix is not a seat (`p1` to `p4`, spelled like everywhere else in RON), or names a seat that no scene opens in `seats:` | `coop_player_joined_unknown_seat` | the event never fires; name a seat a scene opens, e.g. `coop.player_joined:p3` (the bare `coop.player_joined` is always fine) |
| a scene that itself triggers `JoinPlayerBySeat(s)` (**only the triggers the scene itself binds**: one of its action bar slots, or one of its own `scene_key_bindings` / `scene_unclaimed_gamepad_bindings` whose rule runs it; state-machine and behavior rules can run in any scene and are not attributed to one) but has no `seats:` entry for `s` | `join_seat_not_open_here` | the join is refused in this scene; add a `seats:` entry for the seat to this scene, or trigger the join from a scene that opens it |
| a `seat_inputs:` entry with `gamepad:` for a seat that only fills by joining in a scene (a joiner binds the controller that pressed the join button) | `gamepad_on_join_only_seat` | the written controller is ignored there; remove `gamepad:` from the entry |
| a `seat_inputs:` entry for a seat that no scene places, no open seat (`seats:`) covers and no `Spawn` names | `unused_seat_inputs` | the entry does nothing; remove it, or fill the seat |
| `gamepad:` above the number of seats (4) | `gamepad_number_above_seats` | probably a typo (a controller 5 does work when five controllers are connected); check the number |
| `components.controls` / `components.target_range` on a prefab that is not a player | `controls_on_non_player` | the settings do nothing there; remove them, or tag the prefab `"player"` |
| `components.target_range` of a player prefab that is not a number above 0 | `invalid_target_range` | an error: `target_next` never finds a target; write a range above 0 (the default is 30) |
| a scene with open seats (`seats:`) whose placed seats keep the default controller (no `gamepad:` written) | `join_scene_seat_seeds_pad` | a newcomer's controller can bind to such a seat instead of joining; write `gamepad: None` on a keyboard seat, or the controller number you mean |
| a `Group` whose `justify_content` spreads space but whose main axis is `Auto` | `inert_justify_content` | the setting does nothing; give it a `Px`/`Percent` size |
| a `Group` with `clip: true` and both axes `Auto` | `inert_clip` | the setting does nothing |
| an `Auto`-sized `Group` whose children are all `absolute: true` | `collapsed_group` | the group has zero size |
| a `Percent` size under an `Auto` parent (or a `Percent` group directly in a `ui_panel:` with no width/height) | `percent_under_auto` | resolves against the parent's content size |
| an `ActionBar`/`DialoguePanel`/`InventoryPanel`/`ShopPanel`/`ContainerPanel` inside a `Group` | `panel_nested_in_group` | its `position:` is measured from the group, not the screen; move it to the top level |
| a state in `state_machine.ron` with `PauseGame` in `entry_actions` and no `ResumeGame` in its own `exit_actions`, when a `transitions` row can leave it (its `from`, or any state) on a non-`scene.*` event such as a Resume button, even if another button does a `LoadScene`; or, with no such transition, when it has no Replace-mode `LoadScene` either | `unrecoverable_pause` | leaving the state keeps the game frozen (only a Replace-mode scene load auto-resumes, so a `LoadScene` excuses the state only when every way out is a `scene.*` event); add `ResumeGame` to that state's `exit_actions` |
| `TogglePause` in a state's `entry_actions` or `exit_actions` | `toggle_pause_in_entry_exit` | entering the state while already paused would unpause; use `PauseGame`/`ResumeGame` there |
| `PauseGame` or `TogglePause` in a `.behavior.ron` | `pause_in_behavior` | the entity may despawn and nothing resumes; pause from `state_machine.ron` instead |
| an `on:`/`global_on` binding with `PauseGame` while no `ResumeGame`/`TogglePause` exists anywhere in the state machine, behaviors or dialogue | `pause_without_resume` | the game can never be resumed; add a `ResumeGame` (or use `TogglePause`). ActionBar slot actions are not scanned, so a resume wired only through a slot is reported too |
| `EmitEventAfterDelay` `delay_secs` or an ActionBar slot `cooldown_secs` above 0 and below 1/64 s (about 0.016 s) | `sub_step_duration` | the timer is counted in whole simulation steps and rounded up, so 0.005 s really takes one step (15.6 ms). For `delay_secs` write `0.0` for "next step" or at least `0.016`; for `cooldown_secs` omit it for no cooldown or use at least `0.016` (see docs/20 "Timing resolution") |
| `EmitEventAfterDelay` in the same state (`entry_actions` or `on:`) or `global_on` binding as a `PauseGame` | `delayed_event_while_paused` | the delay timer is held while paused, so the event never fires until the game is resumed (a permanent freeze if that event is the way out of the pause); use a plain `EmitEvent` or resume first |
| a `global_claimed_gamepad_bindings` button that is also a player's `gamepad_jump`/`gamepad_run`/`gamepad_interact`/`gamepad_target_next`/`gamepad_camera_reset` (Orbit cameras only; defaults included, `None` skipped) or an `ActionBar` slot `gamepad_key` | `claimed_gamepad_collision` | pressing it does both things for a joined player; pick another button (use `global_claimed_gamepad_bindings` for a pause/resume button on a joined pad, `global_key_bindings` for keys). A gamepad-only player still cannot click Quit/Mute buttons (focus navigation is not built yet) |
| an `ActionBar` slot `gamepad_key` that is also the same seat's `gamepad_jump`/`gamepad_run`/`gamepad_interact`/`gamepad_target_next`/`gamepad_camera_reset` button (R3 by default; the reset counts for Orbit cameras only), also for a player created by `Action::Spawn` | `pad_button_slot_collision` | one button press does both; rebind the slot, or write `None` for the seat's button (`gamepad_camera_reset: None` frees R3) |
| two of one seat's pad roles (`gamepad_jump`, `gamepad_run`, `gamepad_interact`, `gamepad_target_next`, `gamepad_camera_reset` (Orbit cameras only)) resolve to the same button, `None` ignored | `duplicate_pad_button` | one press triggers both actions; give one of them another button or write `None` (for example `gamepad_camera_reset: None`) |
| a scene that is only ever loaded as an overlay (`LoadSceneOverlay`/`ToggleOverlay`, never `LoadScene` or `initial_scene`; `./` and `\` in paths are normalised) but has `scene_key_bindings` or `scene_unclaimed_gamepad_bindings` | `overlay_scene_bindings_ignored` | the runtime ignores those bindings for overlays (and logs a warning); move them to `global_key_bindings` (keys) or `global_claimed_gamepad_bindings` / `global_unclaimed_gamepad_bindings` (gamepad: claimed = already-joined pads, e.g. pause/resume; unclaimed = free pads) in the `.project.ron`. ActionBar slot actions are not scanned for overlay loads |

## 5. Inspect assets before you author

Use these to find the exact names and numbers you need to write RON, without opening the engine.

```bash
ironhold inspect glb     assets/shared/models/creatures/orc-enemy.glb
ironhold inspect texture assets/shared/textures/decals/circle_filled.png
ironhold inspect audio   assets/shared/audio/boulder/boulder-push1.wav
```

- **`inspect glb`**: animation clip names and durations (copy the names into an `AnimationPolicy`), mesh names with
  vertex/triangle counts, materials and root scene nodes.
- **`inspect texture`**: dimensions, format and channels, file size — catches oversized textures before they bloat
  the web download. PNG, JPEG, WebP, GIF, BMP and TIFF; AVIF is not supported.
- **`inspect audio`**: format, **duration**, sample rate and channels. Use the duration to set a sound-synchronised
  `delay_secs` in `EmitEventAfterDelay`. Reads WAV and MP3 only: it cannot read OGG, the format
  [20_data_formats.md](20_data_formats.md) recommends for music, so check OGG files in an audio editor.

## 6. Looking things up

```bash
ironhold stats  assets/projects/particles_demo/        # a one-screen project summary
ironhold query prefabs assets/projects/particles_demo/ --keys-only
ironhold query prefabs assets/projects/particles_demo/ --filter kind=actor
ironhold query effects assets/projects/particles_demo/ --filter additive=true
ironhold query scenes  assets/projects/3rd_person_game_demo/
ironhold query logic   assets/projects/3rd_person_game_demo/
ironhold query actions assets/projects/3rd_person_game_demo/
ironhold query events  assets/projects/3rd_person_game_demo/
ironhold query bindings assets/projects/first_person_starter/
```

- `stats`: scene/prefab/effect/rule counts, catalog sizes and project size on disk.
- `query prefabs|effects`: the catalog keys you can reference (`--keys-only` for one per line; `--filter` by kind,
  tag, behavior, additive, priority, layers, sprite).
- `query bindings`: every player prefab's effective key bindings and where each came from (`authored`, `scheme:FirstPerson`,
  `default`), so a `controls:` scheme can be checked without running the game.
- `query scenes|logic|actions|events`: every scene (entities, UI elements, player, overlay), the state machine's
  shape, every action type used and where, and every event trigger and what it fires.
- Any command accepts `--json` (placed **before** the command: `ironhold --json stats …`) for machine-readable
  output. `watch` ignores it.

## 7. "`validate` is clean but it still breaks"

`validate` cannot see everything. Known blind spots:
- an action-bar slot's own `do_actions` are not read at all, so effect, audio, prefab, item and spawn-point keys,
  `{token}` use and path casing inside a slot go unchecked, and a scene reachable **only** through a slot is not
  parsed or cross-checked;
- values that depend on runtime state (an enemy's behaviour, physics feel) are not checked at all;
- a button's **label text** is checked only for non-ASCII characters (and only with `--strict`), not for fit — text longer than its `size:` box
  overflows visibly (see the sizing note under `Button` in [20_data_formats.md](20_data_formats.md));
- anything the browser does differently from your machine (autoplay audio, GPU limits). Sound not playing? Click in the game once (browsers stay silent until then; see [Sound in the browser](20_data_formats.md#sound-in-the-browser)), then open the browser console (F12, Console tab) and run `window.__ironholdAudioContexts.map(c => c.state)`: `["running"]` means audio is on, `["suspended"]` means click or press a letter key in the game again, and `[]` means the page is not `play.html` or the engine has not started yet.

When something misbehaves with a clean report, open the browser console first — the engine logs a warning for most
of what the tool cannot see. To see every action as it runs (which event fired, which variable changed), add `&log=debug` to the page address, for example `play.html?project=<name>&log=debug`.

### The error screen (project file and catalogs)

When the project file or a catalog it names cannot be loaded, the game does not start. It stops on a full-screen
error panel (plain text on a dark background; it cannot be styled and is the same in every project):

```
The game cannot start: a project file is missing or has an error

Fix the file, save it, then reload this page.
(If the error stays after your fix, do a hard reload.)

assets/projects/<name>/<name>.project.ron
line 4, col 5: Unexpected field named `rules_path` in `ProjectConfig`, expected one of `schema_version`, ...
rules_path / rules were removed: point state_machine_path at a state_machine.ron (see docs/20_data_formats.md, Removed: rules.ron)

Optional: ironhold validate assets/projects/<name> checks every file at once.
```

- A scene that a `LoadScene` action could not load (missing file, RON error) shows the same panel (title "A scene could not be loaded, so the game stopped"; the old level, overlay and music are removed behind it) with the scene's path (`scene failed to load` in the console), so a Main Menu button with a wrong path does not leave the player stuck. The game's first scene (`initial_scene`, `?scene=`) is not covered by this.
- The path is where the file lives in the repository (`assets/` plus the asset path). A catalog failure adds a line
  `named by <field>` (for example `named by state_machine_path`), the field of `.project.ron` that points at the file.
- The message line is one of `line N, col M: <what the parser said>` (the file was read but RON rejected it),
  `file not found`, or `could not be downloaded (<status>)` (check your connection).
- **One typo disables the whole file**: RON stops at the first error, so fix it, reload, and read the next one if
  there is one. If two files are broken the panel lists both (the first three in full, then one line each).
- A file that is still loading when the panel appears is listed as `still loading - not checked, reload to check it`.
- There is no Retry button and no hot reload: after you save the fix, reload the page. If the same error stays, do a
  hard reload (Ctrl+F5) so the browser does not serve the old file.
- The panel cuts a very long message with `...` and shows `?` for any non-ASCII character in your file; the browser
  console has the full text, and the page's `#debug-state` JSON (DevTools, Elements tab) has it as `load_error`.
- Hints the panel knows today: `rules_path` / `rules` in the project file (`rules_path / rules were removed: point
  state_machine_path at a state_machine.ron`, see "Removed: rules.ron" in [20_data_formats.md](20_data_formats.md));
  `split:` / `party:` still on a player prefab in `prefabs.ron` (`split / party moved to the scene: write screen_layout: ...`, see "Removed: split/party on the player prefab" in [20_data_formats.md](20_data_formats.md)); a `rules:` body pasted into `state_machine.ron` (`rules.ron` was removed: put the rules under `global_on`); an old numeric player field in `prefabs.ron`, the project file, the state machine or `items.ron` (the hint says `write seat: "p1" to "p4"`; the removed-fields row under "Cameras and input" above names the fields; the same field in a scene, behavior or dialogue shows only in `ironhold validate` and the console); a catalog that is `file not found` (check the field, paths are relative
  to the project folder and upper/lower case matters on the web); a project file that is `file not found` (the folder
  name and the file name `<name>.project.ron` must match the `?project=` name in the address); a download failure
  (check your connection, then reload).
- **Scene parse errors are still console-only.** A typo in a scene (for example `screen_layout: Split(orientaton: ..)`, an unknown variant, or a stray field inside a `camera_modes:` entry) fails that scene's load without an on-screen panel; `ironhold validate` and the browser console report it.
- Only a field that is **present** and fails is fatal; an absent field is fine. `backend.ron` is the exception by
  design: a backend that fails to load leaves the game running offline and says why (`backend.last_error`), it does
  not stop the game.
