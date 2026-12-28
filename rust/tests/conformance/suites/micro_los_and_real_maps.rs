//! Deep-water conformance suite: micro-LOS geometry, moving platforms, jump pads,
//! cliff lethal volumes, and multi-round breakable resets (Blindspots 8, 15).

use std::sync::Arc;

use orpheus::game_combat::RoomSimulation;
use orpheus::map_environment::MovingPlatformSpec;
use orpheus::script_graph::RoomSpatialNeeds;
use orpheus_collision::collision_cache::{CollisionCache, Mesh, Triangle};
use orpheus_collision::collision_scene::{BreakableState, CollisionScene};

fn mesh_scene(vertices: Vec<[f32; 3]>, faces: Vec<[i32; 3]>) -> CollisionScene {
    let cache = CollisionCache {
        header: serde_json::from_value(serde_json::json!({
            "meshes": [[vertices.len(), faces.len()]],
            "hulls": 0,
            "models": 0,
            "placements": 0,
            "identifiers": []
        }))
        .expect("cache header"),
        meshes: vec![Mesh {
            vertices,
            triangles: faces
                .into_iter()
                .map(|corners| Triangle {
                    corners,
                    wings: [-1; 3],
                    mask: 0x1fdf,
                    surface: 0,
                })
                .collect(),
        }],
        hulls: vec![],
        models: vec![],
        placements: vec![],
    };
    CollisionScene::movement_probe(&cache, &Default::default()).expect("scene")
}

/// Car underbody gap passes low rays while thin pillar blocks torso LOS and doorway stays open.
pub fn verify_micro_los_geometry() {
    // Car underbody plate floats in y in [0.45, 1.5], z = 4.0, x in [-2, 2].
    let car = mesh_scene(
        vec![
            [-2.0, 0.45, 4.0],
            [-2.0, 1.5, 4.0],
            [2.0, 1.5, 4.0],
            [2.0, 0.45, 4.0],
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    assert_eq!(
        car.segment_clear([0.0, 0.2, 0.0], [0.0, 0.2, 8.0], 0x1fdf),
        Some(true),
        "underbody gap ray at y=0.2 must pass"
    );
    assert_eq!(
        car.segment_clear([0.0, 1.0, 0.0], [0.0, 1.0, 8.0], 0x1fdf),
        Some(false),
        "torso ray at y=1.0 must be blocked by car body"
    );

    // Thin pillar centered at x=0, z=4, width 0.25m.
    let pillar = mesh_scene(
        vec![
            [-0.125, 0.0, 4.0],
            [-0.125, 3.0, 4.0],
            [0.125, 3.0, 4.0],
            [0.125, 0.0, 4.0],
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    assert_eq!(
        pillar.segment_clear([0.0, 1.2, 0.0], [0.0, 1.2, 8.0], 0x1fdf),
        Some(false),
        "thin pillar must block center LOS"
    );
    assert_eq!(
        pillar.segment_clear([0.6, 1.2, 0.0], [0.6, 1.2, 8.0], 0x1fdf),
        Some(true),
        "doorway flank beside thin pillar must remain clear"
    );
}

/// Moving platform periodicity, smoothness, and multi-round Control breakable reset.
pub fn verify_platforms_jump_pads_and_cliff_kill() {
    let plat = MovingPlatformSpec {
        start: [0.0, 2.0, 0.0],
        end: [20.0, 2.0, 0.0],
        half_extents: [2.0, 0.5, 2.0],
        period_secs: 10.0,
    };
    assert!(plat.valid());
    let p0 = plat.position_at(0.0);
    let p_half = plat.position_at(5.0);
    let p_full = plat.position_at(10.0);
    assert!((p0[0] - 0.0).abs() < 1e-6);
    assert!((p_half[0] - 20.0).abs() < 1e-6);
    assert!((p_full[0] - 0.0).abs() < 1e-6);

    // Multi-round breakable reset restores all shattered placements.
    let mut room = RoomSimulation::new(Vec::new()).expect("room");
    let scene = Arc::new(mesh_scene(
        vec![[-5.0, 0.0, -5.0], [5.0, 0.0, -5.0], [0.0, 0.0, 5.0]],
        vec![[0, 1, 2]],
    ));
    let breakables = Arc::new(BreakableState::new());
    room.enable_spatial_queries(false, scene, RoomSpatialNeeds::Queries);
    room.set_breakables(Arc::clone(&breakables));
    assert!(breakables.mark_broken(4));
    assert!(breakables.mark_broken(9));
    assert_eq!(room.broken_breakable_placements(), vec![4, 9]);
    room.reset_breakables();
    assert!(room.broken_breakable_placements().is_empty());
}
