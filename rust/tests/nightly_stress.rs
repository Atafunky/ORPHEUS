//! Nightly CI headless stress, 62.5Hz tick SLA, 1230B budget, and 50,000-seed fuzz corpus (§6).
//!
//! Usage:
//!   `cargo run --release --example nightly_stress`           (full Nightly mode)
//!   `cargo run --release --example nightly_stress -- --quick` (fast local smoke verification)

#![forbid(unsafe_code)]

use std::env;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use orpheus::bits::BitReader;
use orpheus::commands::{Command, read_commands};
use orpheus::game_combat::RoomSimulation;
use orpheus::game_combat::repro_dump::{MAX_REPRO_SNAPSHOT_BYTES, ReproInputSample};
use orpheus::game_link::{LinkCipher, MAX_DATAGRAM, Packet};
use orpheus::game_messages::read_channel;
use orpheus::jam_codec::Schemas;
use orpheus::match_scene::{HERO_BIT, team_filter_component};
use orpheus::mover::Mover;
use orpheus::mover_settings::MoverSettings;
use orpheus::world::{Create, EntityUpdate, Movement, Operation, frame};
use orpheus_collision::{
    collision_cache::{Mesh, Triangle},
    collision_index::{SceneTriangle, TriangleIndex},
    contact_mesh::ContactMesh,
    contact_world::{ContactWorld, StaticGeometry, StaticShape},
    surface_mask::MOVER_CATEGORY,
};

const MAX_PAYLOAD: usize = 1230;

fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn flat_ground() -> (TriangleIndex, Arc<ContactWorld>) {
    let half = 128.0_f64;
    let half32 = 128.0_f32;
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
    let rays = TriangleIndex::new(tris).expect("ground rays");
    let geom = StaticGeometry::Mesh(Arc::new(
        ContactMesh::new(mesh, [1.0; 3], 0x18).expect("contact mesh"),
    ));
    let world = Arc::new(
        ContactWorld::new(vec![StaticShape::new(geom, None).expect("static shape")])
            .expect("contact world"),
    );
    (rays, world)
}

fn run_soak(ticks: u32) -> Result<(), String> {
    let started = Instant::now();
    let (rays, world) = flat_ground();
    let mut mover = Mover::new(
        MoverSettings::default(),
        world,
        [0.0, 0.0, 0.0],
        0,
        MOVER_CATEGORY,
    )
    .map_err(|e| format!("mover: {e}"))?;
    let mut room = RoomSimulation::new(Vec::new()).map_err(|e| format!("room: {e}"))?;

    for tick in 1..=ticks {
        let cmd = Command {
            frame: tick,
            forward: if (tick / 60) % 2 == 0 { 127 } else { -127 },
            right: if (tick / 45) % 2 == 0 { 64 } else { -64 },
            yaw: ((tick * 120) % 65_536) as i32,
            pitch: 0,
            buttons: if tick % 120 == 0 { 0x4 } else { 0 },
            ..Command::default()
        };
        mover
            .step(&rays, cmd, 0.016, |_, _| {})
            .map_err(|e| format!("soak step @{tick}: {e:?}"))?;
        let pos = mover.pose().position;
        if !pos.into_iter().all(f64::is_finite) {
            return Err(format!("non-finite position at soak tick {tick}: {pos:?}"));
        }
        if tick % 4 == 0 {
            room.record_repro_input(ReproInputSample {
                tick,
                entity: 0xA000_0001,
                hero_guid: 0,
                position: pos.map(|v| v as f32),
                yaw: cmd.yaw,
                pitch: cmd.pitch,
                buttons: cmd.buttons,
            });
        }
    }
    let dump = room
        .dump_repro_json(None, Some("nightly_soak"))
        .map_err(|e| format!("dump_repro: {e}"))?;
    if dump.len() > MAX_REPRO_SNAPSHOT_BYTES {
        return Err(format!("repro dump exceeded 5KB: {}", dump.len()));
    }
    println!(
        "soak: {ticks} ticks ok in {:.2}s (dump={}B)",
        started.elapsed().as_secs_f64(),
        dump.len()
    );
    Ok(())
}

fn run_6v6_sla(ticks: u32) -> Result<(), String> {
    let (rays, world) = flat_ground();
    let cipher = LinkCipher::new(
        std::array::from_fn(|i| (i + 1) as u8),
        std::array::from_fn(|i| (i + 65) as u8),
    );
    let mut movers: Vec<Mover> = (0..12)
        .map(|i| {
            let team = f64::from(i / 6);
            Mover::new(
                MoverSettings::default(),
                Arc::clone(&world),
                [f64::from(i % 6) * 2.5, 0.0, team * 10.0],
                0,
                MOVER_CATEGORY,
            )
            .expect("mover")
        })
        .collect();

    let mut durations_ms = Vec::with_capacity(ticks as usize);
    let mut max_datagram = 0usize;
    for tick in 1..=ticks {
        let t0 = Instant::now();
        let mut updates = Vec::with_capacity(12);
        for (i, mover) in movers.iter_mut().enumerate() {
            let cmd = Command {
                frame: tick,
                forward: 127,
                right: if i % 2 == 0 { 64 } else { -64 },
                yaw: ((tick * 300 + i as u32 * 500) % 65_536) as i32,
                pitch: 0,
                buttons: 0x20 | 0x8 | 0x1, // simultaneous ult + ability + fire
                ..Command::default()
            };
            mover
                .step(&rays, cmd, 0.016, |_, _| {})
                .map_err(|e| format!("6v6 step p{i}@{tick}: {e:?}"))?;
            let team = u8::from(i >= 6);
            let mut create = Create::new(
                0x0400_0000_0000_0010,
                vec![team_filter_component(team, HERO_BIT).expect("comp 26")],
            );
            create.movement = Some(Movement {
                position: mover.pose().position,
                yaw: cmd.yaw,
                pitch: 0,
                ..Movement::default()
            });
            updates.push(EntityUpdate {
                entity: 0xA000_0100 + i as u32,
                operation: Some(Operation::Create(Box::new(create))),
                ..EntityUpdate::default()
            });
        }
        let refs: Vec<&EntityUpdate> = updates.iter().collect();
        let payload = frame(tick, tick - 1, &[], &[], &refs).map_err(|e| format!("frame: {e}"))?;
        if payload.len() > MAX_PAYLOAD {
            return Err(format!(
                "6v6 payload exceeded {MAX_PAYLOAD}B at tick {tick}: {}B",
                payload.len()
            ));
        }
        let pkt = Packet {
            conn: 1,
            seq: tick,
            ack: tick - 1,
            ack_bits: 0,
            payload,
            ..Packet::default()
        };
        let dgram = cipher.seal(&pkt).map_err(|e| format!("seal: {e}"))?;
        max_datagram = max_datagram.max(dgram.len());
        if dgram.len() > MAX_DATAGRAM {
            return Err(format!(
                "6v6 datagram exceeded {MAX_DATAGRAM}B at tick {tick}: {}B",
                dgram.len()
            ));
        }
        durations_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    durations_ms.sort_by(|a, b| a.total_cmp(b));
    let p95_idx = ((durations_ms.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(durations_ms.len() - 1);
    let p95_ms = durations_ms[p95_idx];
    let max_ms = durations_ms[durations_ms.len() - 1];
    println!(
        "6v6 SLA: {ticks} ticks, P95={p95_ms:.3}ms (<8ms), Max={max_ms:.3}ms (<16ms), max_dgram={max_datagram}B (<={MAX_DATAGRAM}B)"
    );
    if p95_ms >= 8.0 || max_ms >= 16.0 {
        return Err(format!(
            "6v6 Tick SLA violated: P95={p95_ms:.3}ms Max={max_ms:.3}ms"
        ));
    }
    Ok(())
}

fn run_fuzz(seed_count: usize) {
    let started = Instant::now();
    let cipher = LinkCipher::new(
        std::array::from_fn(|i| (i + 32) as u8),
        std::array::from_fn(|i| i as u8),
    );
    let schemas = Schemas::from_json(
        r#"{
        "8F89E0DF":{"25001":[{"type":6,"off":120,"count":0,"array":false}]},
        "82A2F991":{"27500":[{"type":2,"off":120,"count":0,"array":false}]}
    }"#,
    )
    .expect("schemas");
    let mut state = 0xDEAD_BEEF_1043_1999_u64;
    for _ in 0..seed_count {
        let len = (xorshift64(&mut state) as usize) % (MAX_DATAGRAM + 64);
        let mut buf = vec![0u8; len];
        for b in &mut buf {
            *b = (xorshift64(&mut state) & 0xff) as u8;
        }
        if len >= 33 && (xorshift64(&mut state) & 3) == 0 {
            buf[32] = orpheus::game_link::MAGIC;
        }
        let _opened = std::hint::black_box(cipher.open(&buf));
        let mut r1 = BitReader::new(&buf);
        let _chan = std::hint::black_box(read_channel(&mut r1, &schemas));
        let mut r2 = BitReader::new(&buf);
        let _cmds = std::hint::black_box(read_commands(&mut r2));
    }
    println!(
        "fuzz: {seed_count} deterministic seeds ok in {:.2}s",
        started.elapsed().as_secs_f64()
    );
}

fn main() -> ExitCode {
    let quick = env::args().any(|a| a == "--quick");
    let (soak_ticks, sla_ticks, fuzz_seeds) = if quick {
        (3_000, 60, 2_000)
    } else {
        (112_500, 300, 50_000)
    };
    let res = run_soak(soak_ticks).and_then(|()| run_6v6_sla(sla_ticks));
    match res {
        Ok(()) => {
            run_fuzz(fuzz_seeds);
            ExitCode::SUCCESS
        }
        Err(msg) => {
            orpheus_core::log_warn!("nightly_stress", "{msg}");
            ExitCode::from(1)
        }
    }
}
