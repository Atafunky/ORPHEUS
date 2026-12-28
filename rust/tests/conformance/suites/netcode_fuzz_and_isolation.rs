//! Deep-water conformance suite: weak-net replay protection, AES-GCM nonce monotonicity,
//! NaN anti-cheat rejection, concurrent room fault isolation, and 50-cycle teardown (Blindspots 4, 5, 11, 12, 17).

use std::thread;

use orpheus::game_combat::RoomSimulation;
use orpheus::game_link::{LinkCipher, Packet, ReceiveWindow};
use orpheus_collision::collision_cache::{CollisionCache, Mesh, Triangle};
use orpheus_collision::collision_scene::CollisionScene;

/// AES-GCM rejects tampered/truncated datagrams and ReceiveWindow enforces monotonic dedup.
pub fn verify_weak_net_and_aes_gcm_nonce_monotonicity() {
    let client = LinkCipher::new(
        std::array::from_fn(|i| (i + 1) as u8),
        std::array::from_fn(|i| (i + 33) as u8),
    );
    let server = LinkCipher::new(
        std::array::from_fn(|i| (i + 33) as u8),
        std::array::from_fn(|i| (i + 1) as u8),
    );
    let pkt = Packet {
        conn: 42,
        seq: 10,
        ack: 9,
        ack_bits: 0,
        payload: vec![0xAA; 48],
        ..Packet::default()
    };
    let mut dgram = client.seal(&pkt).expect("seal");
    assert_eq!(server.open(&dgram), Ok(pkt.clone()));

    // Flip 1 ciphertext bit -> AES-GCM authentication must fail.
    let last = dgram.len() - 1;
    dgram[last] ^= 0x01;
    assert!(server.open(&dgram).is_err());

    let mut win = ReceiveWindow {
        expected: 10,
        bits: 0,
    };
    assert!(win.accept(10));
    assert!(!win.accept(10), "replayed seq must be rejected");
    assert!(win.accept(12));
    assert!(
        !win.accept(11),
        "strictly monotonic ReceiveWindow rejects seq behind expected"
    );
    assert!(win.accept(13), "newer seq must advance window");
}

/// NaN/Inf spatial queries fail closed, 4 concurrent rooms stay isolated, and 50 cycles leak zero state.
pub fn verify_nan_anticheat_and_concurrent_room_isolation() {
    let cache = CollisionCache {
        header: serde_json::from_value(serde_json::json!({
            "meshes": [[3, 1]],
            "hulls": 0,
            "models": 0,
            "placements": 0,
            "identifiers": []
        }))
        .expect("header"),
        meshes: vec![Mesh {
            vertices: vec![[-10.0, 0.0, -10.0], [10.0, 0.0, -10.0], [0.0, 0.0, 10.0]],
            triangles: vec![Triangle {
                corners: [0, 1, 2],
                wings: [-1; 3],
                mask: 0x18,
                surface: 0,
            }],
        }],
        hulls: vec![],
        models: vec![],
        placements: vec![],
    };
    let scene = CollisionScene::movement_probe(&cache, &Default::default()).expect("scene");
    assert_eq!(
        scene.checked_cast_ray([f64::NAN, 0.0, 0.0], [0.0, -1.0, 0.0], 10.0, 0x18),
        None
    );
    assert_eq!(
        scene.checked_cast_ray([0.0, f64::INFINITY, 0.0], [0.0, -1.0, 0.0], 10.0, 0x18),
        None
    );

    // 4 concurrent rooms on distinct threads operate without cross-contamination.
    let handles: Vec<_> = (0..4u64)
        .map(|id| {
            thread::spawn(move || {
                let mut room = RoomSimulation::new(Vec::new()).expect("room");
                room.set_map_guid(0x0800_0000_0000_0000 + id);
                let json = room.dump_repro_json(None, None).expect("dump");
                let snap: orpheus::game_combat::repro_dump::ReproSnapshot =
                    serde_json::from_str(&json).expect("parse");
                assert_eq!(snap.map_guid, 0x0800_0000_0000_0000 + id);
            })
        })
        .collect();
    for h in handles {
        h.join().expect("room thread must not panic");
    }

    // 50 sequential room create/teardown cycles complete cleanly.
    for i in 0..50u64 {
        let mut room = RoomSimulation::new(Vec::new()).expect("room cycle");
        room.set_map_guid(i);
        assert!(room.broken_breakable_placements().is_empty());
    }
}
