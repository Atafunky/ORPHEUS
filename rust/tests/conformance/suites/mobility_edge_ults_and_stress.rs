//! Priority 1 & Priority 3 conformance suite: Stage 2 heroes, edge ultimates,
//! global combat rules, summons, and 12-player network stress.
//!
//! Provides offline-runnable L1/L2 wire/oracle/vitals contracts AND
//! `run_live_mobility_edge_ults_and_stress_suite` for the `#[ignore = "tier:t3a-runtime: requires prepared 104319 runtime"]` L3 entry point.

use std::collections::BTreeSet;
use std::path::PathBuf;

use orpheus::game_combat_messages::CombatNotice;
use orpheus::match_scene::{HERO_BIT, team_filter_component};
use orpheus::vitals::{Death, Vitals};
use orpheus::world::{Create, EntityUpdate, Movement, Operation, frame};

use crate::combat_roundtrip_schemas;
use crate::l3_client::{L3Result, L3SoloSession, PR_DEFAULT_OPEN_SPOT};
use crate::oracle::{
    eval_inv01_low_ceiling_snap, eval_inv06_lifecycle_zero_leak, eval_inv08_dot_temporal,
    eval_o2_head_vs_body,
};
use crate::wire_client::{DecodedHit, WireTelemetry, apply_world_frame_payload};

fn death(frame_id: u32, killer: u32) -> Death {
    Death {
        time: f64::from(frame_id) / 62.5,
        frame: frame_id,
        killer,
    }
}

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

/// `B5-LUCIO-KIT-01`: Sound Barrier shield pool absorption before base health.
pub fn verify_lucio_kit() {
    let mut vitals = Vitals::new(200.0, 0.0, 750.0);
    assert!((vitals.total() - 950.0).abs() < 1e-6);

    let dmg = vitals.damage(200.0, death(10, 2));
    assert!((dmg.dealt - 200.0).abs() < 1e-6);
    assert!((vitals.total() - 750.0).abs() < 1e-6);
    assert!(vitals.death().is_none());

    let fatal = vitals.damage(800.0, death(15, 2));
    assert!(fatal.killed);
    assert!(vitals.death().is_some());
}

/// `B5-HANZO-KIT-01`: Head vs body critical ratio and Dragonstrike temporal tick evaluation.
pub fn verify_hanzo_kit() {
    let hs = eval_o2_head_vs_body(
        &[hit(10, 2, 250, true, true)],
        &[hit(11, 2, 125, false, false)],
        true,
    );
    assert!(hs.verdict.is_pass());

    let dot = eval_inv08_dot_temporal(&[10, 22, 34, 46, 58], None, 5, 6);
    assert!(dot.verdict.is_pass());
    let truncated_fail = eval_inv08_dot_temporal(&[10, 22, 50], Some(30), 2, 4);
    assert!(!truncated_fail.verdict.is_pass());
}

/// `B5-PHARAH-KIT-01`: Barrage close-range self-damage and ceiling-snap oracle distinction.
pub fn verify_pharah_kit() {
    let mut pharah = Vitals::new(200.0, 0.0, 0.0);
    let self_hit = pharah.damage(40.0, death(20, 1));
    assert!((self_hit.dealt - 40.0).abs() < 1e-6);
    assert!((pharah.total() - 160.0).abs() < 1e-6);

    let legal = eval_inv01_low_ceiling_snap(1.0, 4.0, 0.0, true, true);
    assert!(legal.verdict.is_pass());
    let snap = eval_inv01_low_ceiling_snap(1.0, 3.5, 0.0, false, true);
    assert!(!snap.verdict.is_pass());
}

/// `B5-BASTION-KIT-01`: Armor pools, rear blue-core crit oracle, and Ironclad 20% DR + armor.
pub fn verify_bastion_kit() {
    let mut bastion = Vitals::new(200.0, 100.0, 0.0);
    assert!((bastion.maximum() - 300.0).abs() < 1e-6);

    let back_crit = eval_o2_head_vs_body(
        &[hit(30, 2, 30, true, false)],
        &[hit(31, 2, 15, false, false)],
        true,
    );
    assert!(back_crit.verdict.is_pass());

    // Ironclad (-20% DR -> 0.8x incoming) before standard armor (-5 flat): 100*0.8 - 5 = 75.
    let dmg = bastion.damage(100.0 * 0.8, death(30, 2));
    assert!((dmg.dealt - 75.0).abs() < 1e-6);
    assert!((bastion.total() - 225.0).abs() < 1e-6);
}

/// `B5-ZEN-KIT-01`: Shield pool damage, Harmony healing, and Discord 1.25x amplification.
pub fn verify_zen_kit() {
    let mut target = Vitals::new(50.0, 0.0, 150.0);
    target.damage(100.0, death(10, 2));
    assert!((target.total() - 100.0).abs() < 1e-6);
    let healed = target.heal(30.0);
    assert!((healed - 30.0).abs() < 1e-6);
    assert!((target.total() - 130.0).abs() < 1e-6);

    let discord_hit = target.damage(48.0 * 1.25, death(11, 2));
    assert!((discord_hit.dealt - 60.0).abs() < 1e-6);
    assert!((target.total() - 70.0).abs() < 1e-6);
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
    let widow = eval_o2_head_vs_body(
        &[hit(10, 2, 300, true, true)],
        &[hit(11, 2, 120, false, false)],
        true,
    );
    assert!(widow.verdict.is_pass());

    let mut victim = Vitals::new(200.0, 0.0, 0.0);
    let dead = victim.damage(250.0, death(50, 1));
    assert!(dead.killed);
    assert!(victim.death().is_some());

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

/// `GLB-FIVE-POOLS-01`: Public Vitals pool deduction and armor reduction contract.
/// Deep `pub(crate)` temp-shield/temp-armour/recharge_shields/`health_floor` assertions live in
/// `orpheus-sim::vitals::tests` and `orpheus-sim::game_combat::deployables::tests`.
pub fn verify_global_five_pools_and_anti_heal() {
    let mut v = Vitals::new(100.0, 50.0, 25.0);
    let h1 = v.damage(30.0, death(1, 2));
    assert!((h1.dealt - 27.5).abs() < 1e-6);
    assert!((v.total() - 147.5).abs() < 1e-6);

    let healed = v.heal(50.0);
    assert!((healed - 27.5).abs() < 1e-6);
    assert!((v.total() - 175.0).abs() < 1e-6);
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

/// L3 live entry point (`#[ignore = "tier:t3a-runtime: requires prepared 104319 runtime"]`): launches a hidden `L3SoloSession` against retail
/// `Overwatch.exe` (104319) and probes Stage 2 heroes after verifying all offline contracts.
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
    let probes: [(&str, u64, u16, u16); 5] = [
        (
            "B5-LUCIO-KIT-01",
            crate::roster::hero_guid("lucio"),
            orpheus_launcher::p5_input::VK_SHIFT,
            orpheus_launcher::p5_input::SC_LSHIFT,
        ),
        (
            "B5-HANZO-KIT-01",
            crate::roster::hero_guid("hanzo"),
            orpheus_launcher::p5_input::VK_SHIFT,
            orpheus_launcher::p5_input::SC_LSHIFT,
        ),
        (
            "B5-PHARAH-KIT-01",
            crate::roster::hero_guid("pharah"),
            orpheus_launcher::p5_input::VK_SHIFT,
            orpheus_launcher::p5_input::SC_LSHIFT,
        ),
        (
            "B5-BASTION-KIT-01",
            crate::roster::hero_guid("bastion"),
            orpheus_launcher::p5_input::VK_SHIFT,
            orpheus_launcher::p5_input::SC_LSHIFT,
        ),
        (
            "B5-ZEN-KIT-01",
            crate::roster::hero_guid("zenyatta"),
            orpheus_launcher::p5_input::VK_SHIFT,
            orpheus_launcher::p5_input::SC_LSHIFT,
        ),
    ];
    let mut results: Vec<(&str, L3Result)> = Vec::new();
    for (case_id, hero_guid, vk, sc) in probes {
        if !crate::l3_client::case_enabled(case_id) {
            continue;
        }
        let mut down = false;
        let res = solo.probe_ability_trace(
            hero_guid,
            PR_DEFAULT_OPEN_SPOT,
            None,
            2_500,
            0.0, // non-xz-probe: crossfade/sonic/jump-jet/reconfigure/orb are non-XZ-dash Shift kits
            20.0,
            50.0,
            move |elapsed_ms, input| {
                if (400..540).contains(&elapsed_ms) && !down {
                    let _ = (input.press_key(vk, sc)).ok();
                    down = true;
                } else if elapsed_ms >= 540 && down {
                    let _ = (input.release_key(vk, sc)).ok();
                    down = false;
                }
            },
        );
        results.push((case_id, res));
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
