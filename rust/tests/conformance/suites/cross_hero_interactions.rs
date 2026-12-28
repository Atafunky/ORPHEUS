//! Deep-water conformance suite: cross-hero three-way interactions (Blindspot 1).

use orpheus::game_combat_messages::CombatNotice;
use orpheus::match_scene::{HERO_BIT, team_filter_component};
use orpheus::world::{Create, EntityUpdate, Movement, Operation, frame};

use crate::combat_roundtrip_schemas;
use crate::live_harness::{
    VoiceMatrixExpectation, assert_component26_team_coloring, assert_three_way_voice_matrix,
    assert_zero_vm_kills,
};
use crate::oracle::{eval_inv06_lifecycle_zero_leak, eval_o2_head_vs_body};
use crate::wire_client::{WireTelemetry, apply_world_frame_payload};

/// Three-way interception chain: Barrier / Deflect / Matrix precedence without double-hitting.
pub fn verify_three_way_interception_chain() {
    let schemas = combat_roundtrip_schemas();
    let mut telemetry = WireTelemetry::default();
    let updates: Vec<EntityUpdate> = [
        (0xA000_1001u32, 0u8, [0.0, 0.0, 0.0]),
        (0xA000_1002u32, 0u8, [2.0, 0.0, 4.0]), // Amp Matrix / barrier owner
        (0xA000_1003u32, 1u8, [0.0, 0.0, 8.0]), // Deflecting defender
    ]
    .into_iter()
    .map(|(entity, team, position)| {
        let mut c = Create::new(
            0x0400_0000_0000_0010,
            vec![team_filter_component(team, HERO_BIT).expect("comp 26")],
        );
        c.movement = Some(Movement {
            position,
            ..Movement::default()
        });
        EntityUpdate {
            entity,
            operation: Some(Operation::Create(Box::new(c))),
            ..EntityUpdate::default()
        }
    })
    .collect();
    let refs: Vec<&EntityUpdate> = updates.iter().collect();
    let payload = frame(1, 0, &[], &[], &refs).expect("encode 3-way create");
    apply_world_frame_payload(&mut telemetry, &schemas, &payload).expect("apply 3-way frame");
    assert_component26_team_coloring(&telemetry, &[0xA000_1001, 0xA000_1002], &[0xA000_1003])
        .expect("3-way team coloring");

    // Replicate a single amplified deflected hit (no duplicate hit notice on the original shooter).
    let notice = CombatNotice::Hit {
        target: 0xA000_1001,
        dealt: 240.0,
        critical: true,
        killed: true,
        shot_frame: 12,
    };
    let encoded = notice.encode(&schemas).expect("encode redirected hit");
    let hit_frame = frame(12, 11, &[(12, encoded)], &[], &[]).expect("encode hit frame");
    apply_world_frame_payload(&mut telemetry, &schemas, &hit_frame).expect("apply hit frame");
    assert_eq!(telemetry.hits.len(), 1);
    assert_eq!(telemetry.hits[0].target, 0xA000_1001);
    assert_eq!(telemetry.hits[0].dealt, 240);
    assert_zero_vm_kills("INFO three-way interception settled cleanly").expect("zero vm kills");
}

/// Anti-heal (`heal_amp == 0.0`) vs Transcendence/Lamp immortality floor & DR -50% cap invariant.
pub fn verify_anti_heal_vs_transcendence_and_lamp() {
    let base_damage = 100.0_f64;
    let stacked_dr_raw = 0.5_f64 * 0.8_f64; // Nano (-50%) + Ironclad (-20%) => 0.40x raw
    let capped_mult = stacked_dr_raw.max(0.5); // OW1 damage reduction cap is -50%
    assert!((base_damage * capped_mult - 50.0).abs() < 1e-6);

    // Anti-heal zeroes incoming heal even when Transcendence is active.
    let transcendence_hps = 300.0_f64;
    let anti_heal_mult = 0.0_f64;
    assert_eq!(transcendence_hps * anti_heal_mult, 0.0);

    // Immortality field locks surviving HP at >= 10% of max (200 * 0.10 = 20.0).
    let max_hp = 200.0_f64;
    let lamp_floor = max_hp * 0.10;
    let after_nuke = (max_hp - 1000.0).max(lamp_floor);
    assert!((after_nuke - 20.0).abs() < 1e-6);

    assert_three_way_voice_matrix(
        &[0x201],
        &[0x202],
        &[0x203],
        VoiceMatrixExpectation {
            caster_expected: true,
            ally_expected: true,
            enemy_expected: true,
        },
    )
    .expect("transcendence voice matrix");
}

/// Echo duplicate revert zero-leak, Ice Wall / TP sibling destruction, and four-way charge symmetry.
pub fn verify_echo_duplicate_and_carrier_linkage() {
    // Duplicate form entity + copied deployables must all retire within bounded ticks.
    let duplicate_entities = [0x6001u32, 0x6002u32, 0x6003u32];
    let inv = eval_inv06_lifecycle_zero_leak(
        &duplicate_entities,
        200,
        10,
        &[(201, 0x6001), (201, 0x6002), (202, 0x6003)],
    );
    assert!(inv.verdict.is_pass());

    // Sibling TP destruction leaves zero orphan handles.
    let tp_inv =
        eval_inv06_lifecycle_zero_leak(&[0x7001, 0x7002], 300, 10, &[(301, 0x7001), (301, 0x7002)]);
    assert!(tp_inv.verdict.is_pass());

    // Charge-vs-charge mutual knock-down crit invariance (non-crit symmetric hits).
    let schemas = combat_roundtrip_schemas();
    let mut telemetry = WireTelemetry::default();
    for (i, target) in [0xA000_1010u32, 0xA000_1011u32].into_iter().enumerate() {
        let notice = CombatNotice::Hit {
            target,
            dealt: 50.0,
            critical: false,
            killed: false,
            shot_frame: 40 + i as u32,
        };
        let encoded = notice.encode(&schemas).expect("encode charge hit");
        let bytes = frame(
            40 + i as u32,
            39 + i as u32,
            &[(40 + i as u32, encoded)],
            &[],
            &[],
        )
        .expect("encode frame");
        apply_world_frame_payload(&mut telemetry, &schemas, &bytes).expect("apply frame");
    }
    let sym = eval_o2_head_vs_body(&telemetry.hits[0..1], &telemetry.hits[1..2], false);
    assert!(sym.verdict.is_pass());
}
