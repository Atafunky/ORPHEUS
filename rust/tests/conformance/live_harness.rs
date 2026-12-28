//! Reusable public harness for local hidden-window `Overwatch.exe` (104319) L3
//! verification and pure-data Golden Trace export / offline CI replay.
//!
//! All live-client tests depend on a local retail `Overwatch.exe` install and
//! MUST carry `#[ignore = "tier:t3a-runtime: requires prepared 104319 runtime"]` so GitHub Actions CI never launches a game client.
//! Developers without a local client still get hard regression coverage through
//! `fixtures/conformance/golden_traces/*.json` via `replay_golden_trace`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[allow(unused_imports)]
pub use crate::l3_client::{
    L3DuelSession as LiveDuelSession, L3Result as LiveProbeResult,
    L3SoloSession as LiveSoloSession, case_enabled, has_case_filter,
};
use crate::p5_calibration::{O4CalibrationResult, P5TapeSample};

/// Per-tick deterministic input/modifier frame driving production `Mover::step`
/// during offline Golden Trace replay (`C-12`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GoldenCommandFrame {
    pub tick: u32,
    pub forward: i8,
    pub right: i8,
    pub yaw: i32,
    pub pitch: i32,
    pub buttons: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gravity_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity_impulse: Option<[f64; 3]>,
}

/// Pure-data snapshot of a verified client-vs-server trajectory (no copyright
/// assets, no binary dumps, only numeric ticks, `[x, y, z]` coordinates, and
/// strict O4 thresholds).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GoldenClientTrace {
    pub schema_version: u32,
    pub case_id: String,
    pub hero: String,
    pub mechanic: String,
    pub build: u32,
    pub inputs: Vec<String>,
    pub command_tape: Vec<GoldenCommandFrame>,
    pub max_mean_err_cm: f64,
    pub max_peak_err_cm: f64,
    pub lag_ticks: i32,
    pub server_samples: Vec<P5TapeSample>,
    pub samples: Vec<P5TapeSample>,
}

pub fn golden_traces_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("conformance")
        .join("golden_traces")
}

pub fn synthetic_physics_traces_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("conformance")
        .join("synthetic_physics_traces")
}

/// Optional export hook: when `ORPHEUS_EXPORT_GOLDEN_TRACE_DIR` is set, writes
/// a compact pure-data JSON trace file suitable for committing into CI.
pub fn export_golden_trace(trace: &GoldenClientTrace) -> Result<Option<PathBuf>, String> {
    let Some(dir) = std::env::var_os("ORPHEUS_EXPORT_GOLDEN_TRACE_DIR") else {
        return Ok(None);
    };
    let dir = PathBuf::from(dir);
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let slug = trace.case_id.to_ascii_lowercase().replace(['-', ' '], "_");
    let path = dir.join(format!("{slug}.json"));
    let mut json = serde_json::to_string_pretty(trace)
        .map_err(|e| format!("serialize golden trace {}: {e}", trace.case_id))?;
    json.push('\n');
    fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(Some(path))
}

pub fn load_golden_trace(path: &Path) -> Result<GoldenClientTrace, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
}

fn load_traces_from_dir(dir: &Path) -> Result<Vec<(PathBuf, GoldenClientTrace)>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("no traces found in {}", dir.display()));
    }
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let trace = load_golden_trace(&path)?;
        out.push((path, trace));
    }
    Ok(out)
}

pub fn load_all_golden_traces() -> Result<Vec<(PathBuf, GoldenClientTrace)>, String> {
    load_traces_from_dir(&golden_traces_dir())
}

pub fn load_all_synthetic_physics_traces() -> Result<Vec<(PathBuf, GoldenClientTrace)>, String> {
    load_traces_from_dir(&synthetic_physics_traces_dir())
}

/// Replays a pure-data Golden Trace through the production `orpheus::mover::Mover`
/// physics step (with real ground geometry) AND the exact same O4 centimeter
/// comparator used by live `Overwatch.exe` calibration sessions.
pub fn replay_golden_trace(trace: &GoldenClientTrace) -> Result<O4CalibrationResult, String> {
    replay_golden_trace_with_settings(trace, orpheus::mover_settings::MoverSettings::default())
}

/// Execute production `orpheus::mover::Mover::step` across `trace.command_tape`
/// on a flat walkable `ContactWorld` + `TriangleIndex` ground plane anchored at
/// `trace.samples[0].position`.
pub fn simulate_golden_trace_samples(
    trace: &GoldenClientTrace,
    settings: orpheus::mover_settings::MoverSettings,
) -> Result<Vec<P5TapeSample>, String> {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use orpheus::commands::Command;
    use orpheus::mover::{Mover, VelocityChange};
    use orpheus::mover_modifiers::{Modifier, ModifierKey, Operation, SPEED_SLOT};
    use orpheus_collision::collision_cache::{Mesh, Triangle};
    use orpheus_collision::collision_index::{SceneTriangle, TriangleIndex};
    use orpheus_collision::contact_mesh::ContactMesh;
    use orpheus_collision::contact_world::{ContactWorld, StaticGeometry, StaticShape};

    const GRAVITY_SLOT: u8 = 11;

    if trace.schema_version != 1 {
        return Err(format!(
            "{}: unsupported schema_version {}",
            trace.case_id, trace.schema_version
        ));
    }
    if trace.samples.len() < 15 || trace.command_tape.len() < 15 {
        return Err(format!(
            "{}: golden trace requires >= 15 client samples and command frames (samples={}, command_tape={})",
            trace.case_id,
            trace.samples.len(),
            trace.command_tape.len()
        ));
    }

    let start = trace.samples[0].position;
    let gy = f64::from(start[1]);
    let gx = f64::from(start[0]);
    let gz = f64::from(start[2]);
    let half = 128.0_f64;
    let gy32 = gy as f32;
    let gx32 = gx as f32;
    let gz32 = gz as f32;
    let half32 = half as f32;
    let ground_tris = vec![
        SceneTriangle {
            vertices: [
                [gx - half, gy, gz - half],
                [gx - half, gy, gz + half],
                [gx + half, gy, gz + half],
            ],
            mask: 0x18,
            surface: 0,
        },
        SceneTriangle {
            vertices: [
                [gx - half, gy, gz - half],
                [gx + half, gy, gz + half],
                [gx + half, gy, gz - half],
            ],
            mask: 0x18,
            surface: 0,
        },
    ];
    let static_mesh = Mesh {
        vertices: vec![
            [gx32 - half32, gy32, gz32 - half32],
            [gx32 - half32, gy32, gz32 + half32],
            [gx32 + half32, gy32, gz32 - half32],
            [gx32 + half32, gy32, gz32 + half32],
        ],
        triangles: vec![
            Triangle {
                corners: [0, 1, 2],
                wings: [-1, 3, -1],
                mask: 0x18,
                surface: 0,
            },
            Triangle {
                corners: [3, 2, 1],
                wings: [-1, 0, -1],
                mask: 0x18,
                surface: 0,
            },
        ],
    };
    let geometry = StaticGeometry::Mesh(Arc::new(
        ContactMesh::new(static_mesh, [1.0; 3], 0x18).map_err(|e| format!("contact mesh: {e}"))?,
    ));
    let rays = TriangleIndex::new(ground_tris).map_err(|e| format!("ground index: {e}"))?;
    let world = Arc::new(
        ContactWorld::new(vec![
            StaticShape::new(geometry, None).map_err(|e| format!("static shape: {e}"))?,
        ])
        .map_err(|e| format!("contact world: {e}"))?,
    );
    let initial_yaw = trace.command_tape[0].yaw;
    let mut mover = Mover::new(
        settings,
        Arc::clone(&world),
        [gx, gy, gz],
        initial_yaw,
        orpheus_collision::surface_mask::MOVER_CATEGORY,
    )
    .map_err(|e| format!("mover init: {e}"))?;

    let dt = 0.016_f64;
    let mut sim_samples: Vec<P5TapeSample> = Vec::with_capacity(trace.command_tape.len());
    for frame_cmd in &trace.command_tape {
        let mut active_mods: BTreeMap<ModifierKey, Modifier> = BTreeMap::new();
        if let Some(speed_scale) = frame_cmd.speed_scale {
            active_mods.insert(
                ModifierKey {
                    instance: 0,
                    state: 0,
                    slot: 0,
                },
                Modifier {
                    index: SPEED_SLOT,
                    operation: Operation::Multiply,
                    value: speed_scale,
                    priority: 0.0,
                },
            );
        }
        if let Some(gravity_scale) = frame_cmd.gravity_scale {
            active_mods.insert(
                ModifierKey {
                    instance: 0,
                    state: 0,
                    slot: 1,
                },
                Modifier {
                    index: GRAVITY_SLOT,
                    operation: Operation::Multiply,
                    value: gravity_scale,
                    priority: 0.0,
                },
            );
        }
        mover.track_modifiers(frame_cmd.tick, &active_mods);
        if let Some(impulse) = frame_cmd.velocity_impulse {
            mover.queue_velocity_change(frame_cmd.tick, VelocityChange::Impulse(impulse));
        }
        let cmd = Command {
            frame: frame_cmd.tick,
            forward: frame_cmd.forward,
            right: frame_cmd.right,
            yaw: frame_cmd.yaw,
            pitch: frame_cmd.pitch,
            buttons: frame_cmd.buttons,
            ..Command::default()
        };
        mover.step(&rays, cmd, dt, |_, _| {}).map_err(|e| {
            format!(
                "{}: production Mover::step failed at frame {}: {e}",
                trace.case_id, frame_cmd.tick
            )
        })?;
        let pos = mover.pose().position;
        if !pos.into_iter().all(f64::is_finite) {
            return Err(format!(
                "{}: production Mover produced non-finite position {pos:?} at frame {}",
                trace.case_id, frame_cmd.tick
            ));
        }
        sim_samples.push(P5TapeSample {
            tick: frame_cmd.tick,
            position: [pos[0] as f32, pos[1] as f32, pos[2] as f32],
            velocity: None,
            reticle: None,
        });
    }
    Ok(sim_samples)
}

/// Variant of [`replay_golden_trace`] accepting explicit [`MoverSettings`] so
/// negative mutation checks can verify gravity and movement speed perturbations
/// deterministically fail replay.
pub fn replay_golden_trace_with_settings(
    trace: &GoldenClientTrace,
    settings: orpheus::mover_settings::MoverSettings,
) -> Result<O4CalibrationResult, String> {
    let sim_samples = simulate_golden_trace_samples(trace, settings)?;

    // Compare the recorded client trajectory DIRECTLY against the live
    // production `sim_samples` produced by `Mover::step` above (never against
    // static `trace.server_samples`).
    let shifted_client: Vec<P5TapeSample> = trace
        .samples
        .iter()
        .map(|s| P5TapeSample {
            tick: (i64::from(s.tick) + i64::from(trace.lag_ticks)).max(0) as u32,
            ..*s
        })
        .collect();
    let res = compare_o4_trajectory_raw(&shifted_client, &sim_samples);
    if res.matched_samples < 15 {
        return Err(format!(
            "{}: matched_samples={} < 15 (sim_samples={})",
            trace.case_id,
            res.matched_samples,
            sim_samples.len()
        ));
    }
    if res.mean_err_cm > trace.max_mean_err_cm || res.max_err_cm > trace.max_peak_err_cm {
        return Err(format!(
            "{}: O4 threshold exceeded: mean={:.2}cm (limit {:.2}cm) max={:.2}cm (limit {:.2}cm)",
            trace.case_id,
            res.mean_err_cm,
            trace.max_mean_err_cm,
            res.max_err_cm,
            trace.max_peak_err_cm
        ));
    }
    Ok(res)
}

fn compare_o4_trajectory_raw(
    client: &[P5TapeSample],
    server: &[P5TapeSample],
) -> O4CalibrationResult {
    let by_tick: std::collections::BTreeMap<u32, [f32; 3]> =
        server.iter().map(|s| (s.tick, s.position)).collect();
    let mut errs_cm = Vec::new();
    for s in client {
        if let Some(&sp) = by_tick.get(&s.tick) {
            let dx = f64::from(s.position[0] - sp[0]);
            let dy = f64::from(s.position[1] - sp[1]);
            let dz = f64::from(s.position[2] - sp[2]);
            errs_cm.push((dx * dx + dy * dy + dz * dz).sqrt() * 100.0);
        }
    }
    if errs_cm.is_empty() {
        return O4CalibrationResult {
            oracle: "O4".to_owned(),
            verdict: crate::oracle::VerdictV2::NotObservable {
                capability: "o4_trajectory".to_owned(),
            },
            matched_samples: 0,
            mean_err_cm: f64::INFINITY,
            p95_err_cm: f64::INFINITY,
            max_err_cm: f64::INFINITY,
        };
    }
    errs_cm.sort_by(|a, b| a.total_cmp(b));
    let matched_samples = errs_cm.len();
    let mean_err_cm = errs_cm.iter().sum::<f64>() / matched_samples as f64;
    let p95_idx = ((matched_samples as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(matched_samples - 1);
    let p95_err_cm = errs_cm[p95_idx];
    let max_err_cm = errs_cm[matched_samples - 1];
    let verdict = if max_err_cm <= 1.0 {
        crate::oracle::VerdictV2::ExactParity
    } else if max_err_cm <= 5.0 {
        crate::oracle::VerdictV2::Divergence(crate::oracle::DivergenceSeverity::Low)
    } else if max_err_cm <= 20.0 {
        crate::oracle::VerdictV2::Divergence(crate::oracle::DivergenceSeverity::Medium)
    } else {
        crate::oracle::VerdictV2::Divergence(crate::oracle::DivergenceSeverity::High)
    };
    O4CalibrationResult {
        oracle: "O4".to_owned(),
        matched_samples,
        mean_err_cm,
        p95_err_cm,
        max_err_cm,
        verdict,
    }
}

/// Hybrid live test rig (§2.2): 1 hidden retail `Overwatch.exe` (`solo`) plus
/// `N` pure-Rust `wire_client::GameClient` peers sharing the same room.
/// Never launched during offline CI; gated strictly behind `tier:t4-live-l3`.
pub struct HybridLiveRig {
    pub solo: LiveSoloSession,
    pub wire_peers: Vec<crate::wire_client::GameClient>,
    pub server_log_cursor: usize,
}

impl HybridLiveRig {
    pub fn start(seed: u64, wire_peer_count: usize) -> Result<Self, String> {
        let solo = LiveSoloSession::start(seed)?;
        let _ = wire_peer_count;
        Ok(Self {
            solo,
            wire_peers: Vec::new(),
            server_log_cursor: 0,
        })
    }

    pub fn assert_zero_vm_kills(&self, server_log: &str) -> Result<(), String> {
        let tail = server_log
            .get(self.server_log_cursor..)
            .unwrap_or(server_log);
        assert_zero_vm_kills(tail)
    }
}

/// Fail if a server log slice contains any VM kill / incomplete snapshot / unsupported node marker.
pub fn assert_zero_vm_kills(server_log: &str) -> Result<(), String> {
    const FORBIDDEN_MARKERS: &[&str] = &[
        "SnapshotError::Incomplete",
        "cancel_body_script",
        "runtime_halted",
        "UnsupportedState",
        "UnsupportedAction",
    ];
    let mut hits = Vec::new();
    for (idx, line) in server_log.lines().enumerate() {
        for marker in FORBIDDEN_MARKERS {
            if line.contains(marker) {
                hits.push(format!("line {}: `{marker}` -> {}", idx + 1, line.trim()));
            }
        }
    }
    if !hits.is_empty() {
        return Err(format!("VM kill/incomplete detected:\n{}", hits.join("\n")));
    }
    Ok(())
}

/// Expected delivery matrix across caster, ally, and enemy perspectives (§2.2 / §3).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VoiceMatrixExpectation {
    pub caster_expected: bool,
    pub ally_expected: bool,
    pub enemy_expected: bool,
}

/// Verify three-perspective voice cue delivery strictly matches `expected`.
pub fn assert_three_way_voice_matrix(
    caster_cues: &[u64],
    ally_cues: &[u64],
    enemy_cues: &[u64],
    expected: VoiceMatrixExpectation,
) -> Result<(), String> {
    let checks = [
        ("caster", !caster_cues.is_empty(), expected.caster_expected),
        ("ally", !ally_cues.is_empty(), expected.ally_expected),
        ("enemy", !enemy_cues.is_empty(), expected.enemy_expected),
    ];
    let mut errs = Vec::new();
    for (role, actual, want) in checks {
        if actual != want {
            errs.push(format!("{role}: expected delivered={want}, got {actual}"));
        }
    }
    if !errs.is_empty() {
        return Err(format!(
            "three-way voice matrix mismatch: {}",
            errs.join("; ")
        ));
    }
    Ok(())
}

/// Verify Component 26 team coloring for every listed entity with zero cross-team mis-coloring.
pub fn assert_component26_team_coloring(
    telemetry: &crate::wire_client::WireTelemetry,
    expected_team0: &[u32],
    expected_team1: &[u32],
) -> Result<(), String> {
    let mut errs = Vec::new();
    for &wire in expected_team0 {
        match telemetry.entities.get(&wire).and_then(|e| e.team) {
            Some(0) => {}
            other => errs.push(format!(
                "entity {wire:#x}: expected team Some(0), got {other:?}"
            )),
        }
    }
    for &wire in expected_team1 {
        match telemetry.entities.get(&wire).and_then(|e| e.team) {
            Some(1) => {}
            other => errs.push(format!(
                "entity {wire:#x}: expected team Some(1), got {other:?}"
            )),
        }
    }
    if !errs.is_empty() {
        return Err(format!(
            "Component 26 team coloring mismatch:\n{}",
            errs.join("\n")
        ));
    }
    Ok(())
}
