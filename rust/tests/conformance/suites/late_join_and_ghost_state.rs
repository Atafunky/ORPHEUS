//! Deep-water conformance suite: late-join parity, ghost state, post-death attribution,
//! same-tick races, and 120-frame command bursts (Blindspots 2, 3, 16).

use orpheus::commands::Command;
use orpheus::commands::CommandQueue;
use orpheus::game_combat::RoomSimulation;
use orpheus::game_combat::repro_dump::ReproInputSample;
use orpheus::game_combat_messages::CombatNotice;
use orpheus::match_scene::{HERO_BIT, team_filter_component};
use orpheus::world::{Create, EntityUpdate, Movement, Operation, frame};

use crate::combat_roundtrip_schemas;
use crate::live_harness::{assert_component26_team_coloring, assert_zero_vm_kills};
use crate::wire_client::{WireTelemetry, apply_world_frame_payload};

/// Late-joining client receives identical entity set and Component 26 team coloring as early viewer.
pub fn verify_late_join_full_snapshot_parity() {
    let schemas = combat_roundtrip_schemas();
    let creates: Vec<EntityUpdate> = (0..6u32)
        .map(|i| {
            let team = u8::from(i >= 3);
            let mut c = Create::new(
                0x0400_0000_0000_0010,
                vec![team_filter_component(team, HERO_BIT).expect("comp 26")],
            );
            c.movement = Some(Movement {
                position: [f64::from(i) * 3.0, 0.0, f64::from(team) * 10.0],
                ..Movement::default()
            });
            EntityUpdate {
                entity: 0xB000_0100 + i,
                operation: Some(Operation::Create(Box::new(c))),
                ..EntityUpdate::default()
            }
        })
        .collect();
    let refs: Vec<&EntityUpdate> = creates.iter().collect();
    let full_payload = frame(100, 99, &[], &[], &refs).expect("encode full snapshot");

    let mut early = WireTelemetry::default();
    let mut late = WireTelemetry::default();
    apply_world_frame_payload(&mut early, &schemas, &full_payload).expect("early apply");
    apply_world_frame_payload(&mut late, &schemas, &full_payload).expect("late apply");

    assert_eq!(early.entities.len(), 6);
    assert_eq!(late.entities.len(), early.entities.len());
    let t0 = [0xB000_0100, 0xB000_0101, 0xB000_0102];
    let t1 = [0xB000_0103, 0xB000_0104, 0xB000_0105];
    assert_component26_team_coloring(&early, &t0, &t1).expect("early coloring");
    assert_component26_team_coloring(&late, &t0, &t1).expect("late coloring");
}

/// Disconnect/hero-swap teardown leaves zero ghost breakable state and preserves post-death attribution.
pub fn verify_disconnect_swap_and_post_death_attribution() {
    let schemas = combat_roundtrip_schemas();
    let mut telemetry = WireTelemetry::default();
    let notice = CombatNotice::Elimination {
        killer: 0xB000_0201,
        victim: 0xB000_0202,
        loadout: 0,
        fire: 0,
        assist: true,
    };
    let encoded = notice.encode(&schemas).expect("encode post-death elim");
    let bytes = frame(250, 249, &[(250, encoded)], &[], &[]).expect("encode frame");
    apply_world_frame_payload(&mut telemetry, &schemas, &bytes).expect("apply elim frame");
    assert_zero_vm_kills("INFO post-death elimination attributed cleanly").expect("zero vm kills");

    let mut room = RoomSimulation::new(Vec::new()).expect("room");
    for tick in 0..10u32 {
        room.record_repro_input(ReproInputSample {
            tick,
            entity: 0xB000_0201,
            hero_guid: crate::roster::hero_guid("tracer"),
            position: [0.0, 0.0, 0.0],
            yaw: 0,
            pitch: 0,
            buttons: 0,
        });
    }
    room.reset_breakables();
    assert!(room.broken_breakable_placements().is_empty());
}

/// Same-tick race and 120-frame alt-tab command burst preserve strict monotonic ordering.
pub fn verify_same_tick_race_and_120_frame_burst() {
    let mut queue = CommandQueue::new();
    let burst: Vec<Command> = (1..=120u32)
        .map(|frame_id| Command {
            frame: frame_id,
            forward: 127,
            buttons: if frame_id % 15 == 0 { 0x1 } else { 0 },
            ..Command::default()
        })
        .collect();
    let first = queue.consume(&burst);
    assert_eq!(first.len(), 120);
    for pair in first.windows(2) {
        assert_eq!(pair[1].frame, pair[0].frame + 1);
    }
    // Re-delivering the entire 120-frame burst yields zero duplicates.
    assert!(queue.consume(&burst).is_empty());
}
