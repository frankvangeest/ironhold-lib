---
name: bevy-log-default-filter-contents
description: Bevy 0.18 LogPlugin DEFAULT_FILTER is not just "wgpu=error,naga=warn" - it also mutes symphonia demuxers and calloop; RUST_LOG replaces it wholesale
metadata:
  type: project
---

Bevy 0.18 `bevy::log::DEFAULT_FILTER` (bevy_log-0.18.0/src/lib.rs:278) = `wgpu=error,naga=warn,` plus seven `symphonia_*::demuxer=warn,` entries and `calloop::loop_logic=error,` (trailing comma). The plugin builds `"{level},{filter}"` and parses it lossily; if `RUST_LOG` is set and parses, it REPLACES the whole thing (level and filter), so `RUST_LOG=ironhold_core=debug` alone silences every other target, including Bevy/wgpu warnings and errors.

**Why:** feature/action_log_quiet (2026-11-26) hand-wrote `"wgpu=error,naga=warn"` as "Bevy's own default", silently un-muting `symphonia_bundle_mp3::demuxer` info lines ("estimating duration from bitrate...") for the shipped `assets/shared/audio/*.mp3`. The unit test only checked `contains("wgpu=error")`, so it passed.

**How to apply:** any `LogPlugin { filter: ... }` override must build on `bevy::log::DEFAULT_FILTER` (append, it already ends with a comma), and a test should assert equality/prefix with that const, not substrings. Re-check the const's contents at every Bevy upgrade. Related: [[bevy-wasm-all-logs-are-console-log]].
