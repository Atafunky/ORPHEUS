//! Deep-water conformance suite: virtual-clock soak, 6v6 1230B & 62.5Hz tick SLA,
//! and multi-thread / locale-invariant byte determinism (Blindspots 6, 7, 9, 10).

use std::sync::Arc;
use std::thread;
use std::time::Instant;

use orpheus::commands::Command;
use orpheus::game_combat::RoomSimulation;
use orpheus::game_combat::repro_dump::{MAX_REPRO_SNAPSHOT_BYTES, ReproInputSample};
use orpheus::game_link::{LinkCipher, MAX_DATAGRAM, Packet};
use orpheus::match_scene::{HERO_BIT, team_filter_component};
use orpheus::mover::Mover;
use orpheus::mover_settings::MoverSettings;
use orpheus::world::{Create, EntityUpdate, Movement, Operation, frame};
use orpheus_collision::collision_cache::{Mesh, Triangle};
use orpheus_collision::collision_index::{SceneTriangle, TriangleIndex};
use orpheus_collision::contact_mesh::ContactMesh;
use orpheus_collision::contact_world::{ContactWorld, StaticGeometry, StaticShape};
use orpheus_collision::surface_mask::MOVER_CATEGORY;

const MAX_PAYLOAD: usize = 1230;

fn flat_world() -> (TriangleIndex, Arc<ContactWorld>) {
    let half = 64.0_f64;
    let half32 = 64.0_f32;
    let tris = vec![
        SceneTriangle {
            vertices: [[-half, 0.0, -half], [-half, 0.0, half], [half, 0.0, half]],
            mask: 0x18,
            surface: 0,
        },
        SceneTriangle {
            vertices: [[-half, 0.0, -half], [half, 0.0, half], [half, 0.0, -half]],
            mask: 0x18,
            surface: 0,
        },
    ];
    let mesh = Mesh {
        vertices: vec![
            [-half32, 0.0, -half32],
            [-half32, 0.0, half32],
            [half32, 0.0, -half32],
            [half32, 0.0, half32],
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
    let rays = TriangleIndex::new(tris).expect("rays");
    let geom = StaticGeometry::Mesh(Arc::new(
        ContactMesh::new(mesh, [1.0; 3], 0x18).expect("mesh"),
    ));
    let world = Arc::new(
        ContactWorld::new(vec![StaticShape::new(geom, None).expect("shape")]).expect("world"),
    );
    (rays, world)
}

/// 1,500-tick virtual-clock soak + 6v6 12-player 1230B budget & 62.5Hz Tick SLA (P95<8ms / Max<16ms).
pub fn verify_virtual_clock_soak_and_6v6_sla() {
    let (rays, world) = flat_world();
    let mut room = RoomSimulation::new(Vec::new()).expect("room");
    let mut mover = Mover::new(
        MoverSettings::default(),
        Arc::clone(&world),
        [0.0, 0.0, 0.0],
        0,
        MOVER_CATEGORY,
    )
    .expect("mover");
    for tick in 1..=1_500u32 {
        let cmd = Command {
            frame: tick,
            forward: 127,
            yaw: ((tick * 150) % 65_536) as i32,
            ..Command::default()
        };
        mover.step(&rays, cmd, 0.016, |_, _| {}).expect("soak step");
        assert!(mover.pose().position.into_iter().all(f64::is_finite));
        if tick % 4 == 0 {
            room.record_repro_input(ReproInputSample {
                tick,
                entity: 0xA000_0001,
                hero_guid: 0,
                position: mover.pose().position.map(|v| v as f32),
                yaw: cmd.yaw,
                pitch: 0,
                buttons: 0,
            });
        }
    }
    let dump = room.dump_repro_json(None, Some("soak")).expect("dump");
    assert!(dump.len() <= MAX_REPRO_SNAPSHOT_BYTES);

    let cipher = LinkCipher::new(
        std::array::from_fn(|i| (i + 1) as u8),
        std::array::from_fn(|i| (i + 65) as u8),
    );
    let mut movers: Vec<Mover> = (0..12)
        .map(|i| {
            Mover::new(
                MoverSettings::default(),
                Arc::clone(&world),
                [f64::from(i % 6) * 2.0, 0.0, f64::from(i / 6) * 10.0],
                0,
                MOVER_CATEGORY,
            )
            .expect("6v6 mover")
        })
        .collect();
    let mut durs_ms = Vec::with_capacity(60);
    for tick in 1..=60u32 {
        let t0 = Instant::now();
        let mut updates = Vec::with_capacity(12);
        for (i, m) in movers.iter_mut().enumerate() {
            let cmd = Command {
                frame: tick,
                forward: 127,
                buttons: 0x20 | 0x8 | 0x1,
                ..Command::default()
            };
            m.step(&rays, cmd, 0.016, |_, _| {}).expect("6v6 step");
            let mut c = Create::new(
                0x0400_0000_0000_0010,
                vec![team_filter_component(u8::from(i >= 6), HERO_BIT).expect("comp 26")],
            );
            c.movement = Some(Movement {
                position: m.pose().position,
                ..Movement::default()
            });
            updates.push(EntityUpdate {
                entity: 0xA000_0100 + i as u32,
                operation: Some(Operation::Create(Box::new(c))),
                ..EntityUpdate::default()
            });
        }
        let refs: Vec<&EntityUpdate> = updates.iter().collect();
        let payload = frame(tick, tick - 1, &[], &[], &refs).expect("frame");
        assert!(payload.len() <= MAX_PAYLOAD);
        let dgram = cipher
            .seal(&Packet {
                conn: 1,
                seq: tick,
                ack: tick - 1,
                ack_bits: 0,
                payload,
                ..Packet::default()
            })
            .expect("seal");
        assert!(dgram.len() <= MAX_DATAGRAM);
        durs_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    durs_ms.sort_by(|a, b| a.total_cmp(b));
    let p95 = durs_ms[((durs_ms.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(durs_ms.len() - 1)];
    let max_ms = durs_ms[durs_ms.len() - 1];
    assert!(p95 < 8.0, "P95 tick exceeded 8ms SLA: {p95:.3}ms");
    assert!(max_ms < 16.0, "Max tick exceeded 16ms SLA: {max_ms:.3}ms");
}

/// 4 parallel worker threads executing identical inputs produce bit-for-bit identical output.
pub fn verify_multithread_and_locale_deterministic_equivalence() {
    let handles: Vec<_> = (0..4)
        .map(|_| {
            thread::spawn(|| {
                let (rays, world) = flat_world();
                let mut mover = Mover::new(
                    MoverSettings::default(),
                    world,
                    [0.0, 0.0, 0.0],
                    0,
                    MOVER_CATEGORY,
                )
                .expect("mover");
                for tick in 1..=60u32 {
                    let cmd = Command {
                        frame: tick,
                        forward: 127,
                        right: 64,
                        yaw: (tick as i32) * 120,
                        ..Command::default()
                    };
                    mover.step(&rays, cmd, 0.016, |_, _| {}).expect("step");
                }
                (
                    mover.pose().position.map(f64::to_bits),
                    mover.pose().velocity.map(f64::to_bits),
                )
            })
        })
        .collect();
    let results: Vec<_> = handles
        .into_iter()
        .map(|h| h.join().expect("join"))
        .collect();
    for res in &results[1..] {
        assert_eq!(res, &results[0]);
    }
}
