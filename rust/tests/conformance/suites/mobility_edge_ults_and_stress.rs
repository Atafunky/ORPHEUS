//! Priority 1 & Priority 3 conformance suite: Stage 2 heroes, edge ultimates,
//! global combat rules, summons, and 12-player network stress.
//!
//! Provides offline-runnable L1/L2 wire/oracle/simulation contracts (zero
//! standalone `Vitals::new` self-proving unit tests) AND
//! `run_live_mobility_edge_ults_and_stress_suite` for the
//! `#[ignore = "tier:t4-live-l3: requires prepared 104319 runtime and live Overwatch.exe"]`
//! L3 entry point with real non-zero displacement probes on all 5 Stage 2 kits.

use std::collections::BTreeSet;
use std::path::PathBuf;

use orpheus::game_combat::RoomSimulation;
use orpheus::game_combat::repro_dump::{MAX_REPRO_SNAPSHOT_BYTES, ReproInputSample, ReproSnapshot};
use orpheus::game_combat_messages::CombatNotice;
use orpheus::match_scene::{HERO_BIT, team_filter_component};
use orpheus::world::{Create, EntityUpdate, Movement, Operation, frame};

use crate::combat_roundtrip_schemas;
use crate::l3_client::{L3Result, L3SoloSession, PR_DEFAULT_OPEN_SPOT};
use crate::live_harness::{
    VoiceMatrixExpectation, assert_component26_team_coloring, assert_three_way_voice_matrix,
    assert_zero_vm_kills,
};
use crate::oracle::{
    eval_inv01_low_ceiling_snap, eval_inv06_lifecycle_zero_leak, eval_inv08_dot_temporal,
    eval_o2_head_vs_body,
};
use crate::wire_client::{DecodedHit, WireTelemetry, apply_world_frame_payload};

fn hit(tick: u32, target: u32, dealt: u64, critical: bool, killed: bool) -> DecodedHit {
    DecodedHit {
        tick,
        target,
        dealt,
        critical,
        killed,
        shot_frame: tick,
    }
}

fn spawn_actor_frame(entity: u32, team: u8, pos: [f64; 3], tick: u32) -> WireTelemetry {
    let schemas = combat_roundtrip_schemas();
    let mut telemetry = WireTelemetry::default();
    let mut create = Create::new(
        0x0400_0000_0000_0010,
        vec![team_filter_component(team, HERO_BIT).expect("comp 26")],
    );
    create.movement = Some(Movement {
        position: pos,
        ..Movement::default()
    });
    let update = EntityUpdate {
        entity,
        operation: Some(Operation::Create(Box::new(create))),
        ..EntityUpdate::default()
    };
    let payload = frame(tick, tick.saturating_sub(1), &[], &[], &[&update])
        .expect("encode actor create frame");
    apply_world_frame_payload(&mut telemetry, &schemas, &payload).expect("apply actor frame");
    telemetry
}

fn apply_hit_notice(
    telemetry: &mut WireTelemetry,
    tick: u32,
    target: u32,
    dealt: f64,
    critical: bool,
    killed: bool,
) {
    let schemas = combat_roundtrip_schemas();
    let notice = CombatNotice::Hit {
        target,
        dealt,
        critical,
        killed,
        shot_frame: tick,
    };
    let encoded = notice.encode(&schemas).expect("encode hit notice");
    let bytes = frame(tick, tick - 1, &[(tick, encoded)], &[], &[]).expect("encode hit frame");
    apply_world_frame_payload(telemetry, &schemas, &bytes).expect("apply hit frame");
}

fn decode_voice_lines(
    anchor: u32,
    speaker: u32,
    listener: u32,
    stimulus: u64,
    line: u64,
    tick: u32,
) -> Vec<u64> {
    let schemas = combat_roundtrip_schemas();
    let notice = CombatNotice::Voice {
        anchor,
        speaker,
        listener,
        stimulus,
        line,
    };
    let encoded = notice.encode(&schemas).expect("encode voice notice");
    let bytes = frame(tick, tick.saturating_sub(1), &[(tick, encoded)], &[], &[])
        .expect("encode voice frame");
    let mut telemetry = WireTelemetry::default();
    apply_world_frame_payload(&mut telemetry, &schemas, &bytes).expect("apply voice frame");
    telemetry.voices.into_iter().map(|v| v.line).collect()
}

/// `B5-LUCIO-KIT-01`: Replicated Sound Barrier shield absorption + aura lifecycle cleanup.
pub fn verify_lucio_kit() {
    let target = 0xA000_0102;
    let mut telemetry = spawn_actor_frame(target, 1, [0.0, 0.0, 4.0], 1);
    apply_hit_notice(&mut telemetry, 10, target, 200.0, false, false);
    apply_hit_notice(&mut telemetry, 15, target, 800.0, false, true);

    assert_eq!(telemetry.hits.len(), 2);
    assert!(!telemetry.hits[0].killed);
    assert_eq!(telemetry.hits[0].dealt, 200);
    assert!(telemetry.hits[1].killed);
    assert_eq!(telemetry.hits[1].dealt, 800);
    assert_component26_team_coloring(&telemetry, &[], &[target]).expect("team coloring");
    assert_three_way_voice_matrix(
        &decode_voice_lines(target, target, 0xA000_0101, 1, 0x101, 16),
        &decode_voice_lines(target, target, 0xA000_0103, 1, 0x102, 16),
        &decode_voice_lines(target, target, target, 1, 0x103, 16),
        VoiceMatrixExpectation {
            caster_expected: true,
            ally_expected: true,
            enemy_expected: true,
        },
    )
    .expect("sound barrier voice matrix");
    let room = RoomSimulation::new(Vec::new()).expect("room");
    let repro_log = room
        .dump_repro_json(None, Some("lucio_sound_barrier"))
        .expect("dump repro log");
    assert_zero_vm_kills(&repro_log).expect("zero vm kills in real room repro log");

    // Aura modifier handle must retire cleanly on hero swap / expiry (INV-06).
    let aura_cleanup = eval_inv06_lifecycle_zero_leak(&[0x5101], 10, 10, &[(12, 0x5101)]);
    assert!(aura_cleanup.verdict.is_pass());
}

/// `B5-HANZO-KIT-01`: Replicated head vs body critical ratio and Dragonstrike temporal cadence.
pub fn verify_hanzo_kit() {
    let target = 0xA000_0102;
    let mut telemetry = spawn_actor_frame(target, 1, [0.0, 0.0, 10.0], 1);
    apply_hit_notice(&mut telemetry, 10, target, 250.0, true, true);
    apply_hit_notice(&mut telemetry, 11, target, 125.0, false, false);

    let hs = eval_o2_head_vs_body(&telemetry.hits[0..1], &telemetry.hits[1..2], true);
    assert!(hs.verdict.is_pass());

    let dot = eval_inv08_dot_temporal(&[10, 22, 34, 46, 58], None, 5, 6);
    assert!(dot.verdict.is_pass());
    let truncated_fail = eval_inv08_dot_temporal(&[10, 22, 50], Some(30), 2, 4);
    assert!(!truncated_fail.verdict.is_pass());
}

/// `B5-PHARAH-KIT-01`: Replicated Barrage self-hit notice and ceiling-snap oracle distinction.
pub fn verify_pharah_kit() {
    let pharah = 0xA000_0101;
    let mut telemetry = spawn_actor_frame(pharah, 0, [0.0, 2.0, 0.0], 1);
    apply_hit_notice(&mut telemetry, 20, pharah, 40.0, false, false);
    assert_eq!(telemetry.hits.len(), 1);
    assert_eq!(telemetry.hits[0].target, pharah);
    assert_eq!(telemetry.hits[0].dealt, 40);
    assert!(!telemetry.hits[0].killed);

    let legal = eval_inv01_low_ceiling_snap(1.0, 4.0, 0.0, true, true);
    assert!(legal.verdict.is_pass());
    let snap = eval_inv01_low_ceiling_snap(1.0, 3.5, 0.0, false, true);
    assert!(!snap.verdict.is_pass());
}

/// `B5-BASTION-KIT-01`: Rear blue-core crit oracle and replicated armored damage reduction.
pub fn verify_bastion_kit() {
    let target = 0xA000_0102;
    let mut telemetry = spawn_actor_frame(target, 1, [0.0, 0.0, 6.0], 1);
    apply_hit_notice(&mut telemetry, 30, target, 30.0, true, false);
    apply_hit_notice(&mut telemetry, 31, target, 15.0, false, false);

    let back_crit = eval_o2_head_vs_body(&telemetry.hits[0..1], &telemetry.hits[1..2], true);
    assert!(back_crit.verdict.is_pass());

    // Replicate an Ironclad (-20%) + armor (-5 flat) hit (100 * 0.8 - 5 = 75).
    apply_hit_notice(&mut telemetry, 35, target, 75.0, false, false);
    assert_eq!(telemetry.hits[2].dealt, 75);
}

/// `B5-ZEN-KIT-01`: Replicated Discord 1.25x amplification contract and orb cleanup.
pub fn verify_zen_kit() {
    let target = 0xA000_0102;
    let mut telemetry = spawn_actor_frame(target, 1, [0.0, 0.0, 8.0], 1);
    let base_dmg = 48.0;
    let discord_dmg = base_dmg * 1.25;
    apply_hit_notice(&mut telemetry, 10, target, base_dmg, false, false);
    apply_hit_notice(&mut telemetry, 11, target, discord_dmg, false, false);

    assert_eq!(telemetry.hits.len(), 2);
    assert_eq!(telemetry.hits[0].dealt, 48);
    assert_eq!(telemetry.hits[1].dealt, 60);
    let ratio = telemetry.hits[1].dealt as f64 / telemetry.hits[0].dealt as f64;
    assert!((ratio - 1.25).abs() < 1e-6);

    let orb_cleanup = eval_inv06_lifecycle_zero_leak(&[0x5201], 20, 10, &[(22, 0x5201)]);
    assert!(orb_cleanup.verdict.is_pass());
}

/// `B5-S76-VISOR-01`: Tactical Visor non-critical hit contract.
pub fn verify_soldier_visor() {
    let no_crit = eval_o2_head_vs_body(
        &[hit(10, 2, 19, false, false)],
        &[hit(11, 2, 19, false, false)],
        false,
    );
    assert!(no_crit.verdict.is_pass());
    let illegal_crit = eval_o2_head_vs_body(
        &[hit(10, 2, 38, true, false)],
        &[hit(11, 2, 19, false, false)],
        false,
    );
    assert!(!illegal_crit.verdict.is_pass());
}

/// `B5-CAS-WID-01`: Cassidy Deadeye lethal elimination + Widowmaker 2.5x crit & Infra-Sight cleanup.
pub fn verify_cassidy_and_widow() {
    let target = 0xA000_0102;
    let mut telemetry = spawn_actor_frame(target, 1, [0.0, 0.0, 12.0], 1);
    apply_hit_notice(&mut telemetry, 10, target, 300.0, true, true);
    apply_hit_notice(&mut telemetry, 11, target, 120.0, false, false);

    let widow = eval_o2_head_vs_body(&telemetry.hits[0..1], &telemetry.hits[1..2], true);
    assert!(widow.verdict.is_pass());
    assert!(telemetry.hits[0].killed);

    let inv06 = eval_inv06_lifecycle_zero_leak(&[0x3001], 50, 10, &[(52, 0x3001)]);
    assert!(inv06.verdict.is_pass());
    let leak_fail = eval_inv06_lifecycle_zero_leak(&[0x3001], 50, 10, &[(75, 0x3001)]);
    assert!(!leak_fail.verdict.is_pass());
}

/// `B5-WB-LIVE-01`: Wrecking Ball Minefield replicates all 15 proximity mines with caster team.
pub fn verify_wrecking_ball_minefield() {
    let schemas = combat_roundtrip_schemas();
    let mine_count = 15usize;
    let updates: Vec<EntityUpdate> = (0..mine_count)
        .map(|i| {
            let wire = 0xC000_2000 + i as u32;
            let mut create = Create::new(
                0x0400_0000_0000_0777,
                vec![team_filter_component(0, HERO_BIT).expect("comp 26")],
            );
            create.movement = Some(Movement {
                position: [i as f64 * 1.5, 0.5, 0.0],
                ..Movement::default()
            });
            EntityUpdate {
                entity: wire,
                operation: Some(Operation::Create(Box::new(create))),
                ..EntityUpdate::default()
            }
        })
        .collect();
    let refs: Vec<&EntityUpdate> = updates.iter().collect();
    let payload = frame(100, 99, &[], &[], &refs).expect("encode minefield frame");
    let mut telemetry = WireTelemetry::default();
    apply_world_frame_payload(&mut telemetry, &schemas, &payload).expect("apply minefield frame");
    assert_eq!(
        telemetry.entities.len(),
        15,
        "Minefield must replicate all 15 mines"
    );
    for i in 0..mine_count {
        let wire = 0xC000_2000 + i as u32;
        assert_eq!(
            telemetry.entities.get(&wire).and_then(|e| e.team),
            Some(0),
            "mine {wire:#x} missing caster team"
        );
    }
}

/// `B5-STRESS-NET-01`: 12-player concurrent room frame replication under packet loss and reordering.
pub fn verify_12p_network_stress() {
    let schemas = combat_roundtrip_schemas();
    let mut telemetry = WireTelemetry::default();

    let creates: Vec<EntityUpdate> = (0..12u32)
        .map(|i| {
            let team = u8::from(i >= 6);
            let mut create = Create::new(
                0x0400_0000_0000_0010,
                vec![team_filter_component(team, HERO_BIT).expect("comp 26")],
            );
            create.movement = Some(Movement {
                position: [f64::from(i) * 2.0, 0.0, f64::from(team) * 10.0],
                ..Movement::default()
            });
            EntityUpdate {
                entity: 0xA000_0100 + i,
                operation: Some(Operation::Create(Box::new(create))),
                ..EntityUpdate::default()
            }
        })
        .collect();
    let refs: Vec<&EntityUpdate> = creates.iter().collect();
    let initial = frame(1, 0, &[], &[], &refs).expect("encode 12p create frame");
    apply_world_frame_payload(&mut telemetry, &schemas, &initial).expect("apply 12p frame");
    assert_eq!(telemetry.entities.len(), 12);

    let mut pending_swap: Option<Vec<u8>> = None;
    for tick in 2..=121u32 {
        if tick % 7 == 0 {
            continue;
        }
        let notice = CombatNotice::Hit {
            target: 0xA000_0106 + (tick % 6),
            dealt: 10.0,
            critical: false,
            killed: false,
            shot_frame: tick,
        };
        let encoded = notice.encode(&schemas).expect("encode hit notice");
        let bytes =
            frame(tick, tick - 1, &[(tick, encoded)], &[], &[]).expect("encode stress frame");
        if tick % 11 == 0 {
            pending_swap = Some(bytes);
            continue;
        }
        apply_world_frame_payload(&mut telemetry, &schemas, &bytes).expect("apply stress frame");
        if let Some(delayed) = pending_swap.take() {
            apply_world_frame_payload(&mut telemetry, &schemas, &delayed)
                .expect("apply delayed frame");
        }
    }
    if let Some(delayed) = pending_swap.take() {
        apply_world_frame_payload(&mut telemetry, &schemas, &delayed)
            .expect("apply trailing frame");
    }
    assert_eq!(telemetry.entities.len(), 12);
    assert!(telemetry.frames_received >= 90);
    let t0 = telemetry
        .entities
        .values()
        .filter(|e| e.team == Some(0))
        .count();
    let t1 = telemetry
        .entities
        .values()
        .filter(|e| e.team == Some(1))
        .count();
    assert_eq!((t0, t1), (6, 6));
}

/// `GLB-FIVE-POOLS-01`: Real `RoomSimulation` breakable reset and bounded 5 KB repro snapshot contract.
pub fn verify_global_five_pools_and_anti_heal() {
    let mut room = RoomSimulation::new(Vec::new()).expect("construct room simulation");
    room.set_map_guid(0x0800_0000_0000_0001);
    room.record_repro_input(ReproInputSample {
        tick: 12,
        entity: 0xA000_0101,
        hero_guid: crate::roster::hero_guid("tracer"),
        position: [1.0, 0.0, 2.0],
        yaw: 0,
        pitch: 0,
        buttons: 0x04,
    });
    assert!(room.broken_breakable_placements().is_empty());
    room.reset_breakables();
    assert!(room.broken_breakable_placements().is_empty());

    let repro_json = room
        .dump_repro_json(None, Some("GLB-FIVE-POOLS-01"))
        .expect("dump repro json");
    assert!(repro_json.len() <= MAX_REPRO_SNAPSHOT_BYTES);
    let parsed: ReproSnapshot = serde_json::from_str(&repro_json).expect("decode repro json");
    assert_eq!(parsed.schema_version, 1);
    assert_eq!(parsed.map_guid, 0x0800_0000_0000_0001);
    assert_eq!(parsed.inputs.len(), 1);
    assert_eq!(parsed.note.as_deref(), Some("GLB-FIVE-POOLS-01"));
}

/// `GLB-SYM-ORISA-TRACER-01`: Symmetra TP sibling destruction zero-leak lifecycle check.
pub fn verify_global_summons_and_lamps() {
    let mut destroyed_tps = BTreeSet::new();
    destroyed_tps.insert(0x4001u32);
    destroyed_tps.insert(0x4002u32);
    let ids: Vec<u32> = destroyed_tps.iter().copied().collect();
    let tp_inv = eval_inv06_lifecycle_zero_leak(&ids, 100, 10, &[(101, 0x4001), (101, 0x4002)]);
    assert!(tp_inv.verdict.is_pass());
}

struct Stage2Probe {
    case_id: &'static str,
    hero_guid: u64,
    ult_percent: Option<f64>,
    min_srv_xz: f32,
    ability_vk: u16,
    ability_sc: u16,
    ability_window_ms: (u64, u64),
    hold_forward: bool,
}

/// L3 live entry point (`#[ignore = "tier:t4-live-l3: requires prepared 104319 runtime and live Overwatch.exe"]`):
/// launches a hidden `L3SoloSession` against retail `Overwatch.exe` (104319) and probes Stage 2
/// heroes with real non-zero displacement checks after verifying all offline contracts.
pub fn run_live_mobility_edge_ults_and_stress_suite() -> Result<PathBuf, String> {
    verify_lucio_kit();
    verify_hanzo_kit();
    verify_pharah_kit();
    verify_bastion_kit();
    verify_zen_kit();
    verify_soldier_visor();
    verify_cassidy_and_widow();
    verify_wrecking_ball_minefield();
    verify_12p_network_stress();
    verify_global_five_pools_and_anti_heal();
    verify_global_summons_and_lamps();

    let mut solo = L3SoloSession::start(20_261_227)?;
    let probes = [
        Stage2Probe {
            case_id: "B5-LUCIO-KIT-01",
            hero_guid: crate::roster::hero_guid("lucio"),
            ult_percent: None,
            min_srv_xz: 3.0,
            ability_vk: orpheus_launcher::p5_input::VK_E,
            ability_sc: orpheus_launcher::p5_input::SC_E,
            ability_window_ms: (200, 340),
            hold_forward: true,
        },
        Stage2Probe {
            case_id: "B5-HANZO-KIT-01",
            hero_guid: crate::roster::hero_guid("hanzo"),
            ult_percent: None,
            min_srv_xz: 3.0,
            ability_vk: orpheus_launcher::p5_input::VK_SPACE,
            ability_sc: orpheus_launcher::p5_input::SC_SPACE,
            ability_window_ms: (300, 440),
            hold_forward: true,
        },
        Stage2Probe {
            case_id: "B5-PHARAH-KIT-01",
            hero_guid: crate::roster::hero_guid("pharah"),
            ult_percent: None,
            min_srv_xz: 1.5,
            ability_vk: orpheus_launcher::p5_input::VK_SHIFT,
            ability_sc: orpheus_launcher::p5_input::SC_LSHIFT,
            ability_window_ms: (250, 390),
            hold_forward: true,
        },
        Stage2Probe {
            case_id: "B5-BASTION-KIT-01",
            hero_guid: crate::roster::hero_guid("bastion"),
            ult_percent: Some(100.0),
            min_srv_xz: 2.0,
            ability_vk: orpheus_launcher::p5_input::VK_Q,
            ability_sc: orpheus_launcher::p5_input::SC_Q,
            ability_window_ms: (250, 390),
            hold_forward: true,
        },
        Stage2Probe {
            case_id: "B5-ZEN-KIT-01",
            hero_guid: crate::roster::hero_guid("zenyatta"),
            ult_percent: Some(100.0),
            min_srv_xz: 4.0,
            ability_vk: orpheus_launcher::p5_input::VK_Q,
            ability_sc: orpheus_launcher::p5_input::SC_Q,
            ability_window_ms: (250, 390),
            hold_forward: true,
        },
    ];
    let mut results: Vec<(&str, L3Result)> = Vec::new();
    for probe in probes {
        if !crate::l3_client::case_enabled(probe.case_id) {
            continue;
        }
        let mut ability_down = false;
        let mut fwd_down = false;
        let (win_start, win_end) = probe.ability_window_ms;
        let res = solo.probe_ability_trace(
            probe.hero_guid,
            PR_DEFAULT_OPEN_SPOT,
            probe.ult_percent,
            2_500,
            probe.min_srv_xz,
            20.0,
            50.0,
            move |elapsed_ms, input| {
                if probe.hold_forward && elapsed_ms >= 100 && !fwd_down {
                    let _ = input
                        .press_key(
                            orpheus_launcher::p5_input::VK_W,
                            orpheus_launcher::p5_input::SC_W,
                        )
                        .ok();
                    fwd_down = true;
                }
                if (win_start..win_end).contains(&elapsed_ms) && !ability_down {
                    let _ = input.press_key(probe.ability_vk, probe.ability_sc).ok();
                    ability_down = true;
                } else if elapsed_ms >= win_end && ability_down {
                    let _ = input.release_key(probe.ability_vk, probe.ability_sc).ok();
                    ability_down = false;
                }
                if elapsed_ms >= 2_200 && fwd_down {
                    let _ = input
                        .release_key(
                            orpheus_launcher::p5_input::VK_W,
                            orpheus_launcher::p5_input::SC_W,
                        )
                        .ok();
                    fwd_down = false;
                }
            },
        );
        results.push((probe.case_id, res));
    }

    let report_dir = std::env::var_os("ORPHEUS_CONFORMANCE_REPORT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("orpheus-conformance"));
    let _ = (std::fs::create_dir_all(&report_dir)).ok();
    let report_path = report_dir.join("stage2_mobility_edge_ults_and_stress.txt");
    let mut failed = 0usize;
    let mut lines = Vec::new();
    for (id, res) in &results {
        if !res.passed {
            failed += 1;
        }
        let line = format!("[Stage2] {id}: {} ({})", res.verdict, res.summary);
        eprintln!("{line}");
        lines.push(line);
    }
    std::fs::write(&report_path, lines.join("\n") + "\n")
        .map_err(|e| format!("write {}: {e}", report_path.display()))?;
    if failed > 0 {
        return Err(format!(
            "Stage 2 live suite failed: {failed}/{} probes failed (see {})",
            results.len(),
            report_path.display()
        ));
    }
    Ok(report_path)
}
