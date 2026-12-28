use super::*;

fn practice_range_scene() -> PreparedScene {
    use crate::game_content::{MapCatalog, PRACTICE_RANGE_MAP, PRACTICE_RANGE_MODE};
    let dir = std::path::PathBuf::from(std::env::var_os("ORPHEUS_RUNTIME_DIR").unwrap());
    let assets = SceneAssets::load(&dir).unwrap();
    let map = MapCatalog::load(dir.join("data/game_maps_174.json"))
        .unwrap()
        .game_map(
            PRACTICE_RANGE_MAP,
            PRACTICE_RANGE_MODE,
            "Practice Range",
            false,
            &[1, 0],
        )
        .unwrap();
    let mut scene = assets.prepare(map.clone()).unwrap();
    scene.simulation_mut().seat_bots(&map, 1);
    scene
}

/// A body left alone on a narrow top beside a higher ledge must come to rest.
/// It used to climb to the support, lose it to the ledge, fall and repeat.
#[test]
#[ignore = "requires the private 104319 hero catalog and range"]
fn prepared_idle_body_rests_beside_a_higher_ledge() {
    const HANZO: u64 = 0x02e0_0000_0000_0005;
    let scene = practice_range_scene();
    let body = scene.heroes().get(HANZO).unwrap().body;
    let rays = scene.movement_index();
    let dt = crate::game_clock::TICK_PERIOD.as_secs_f64();
    for start in [[31.0, 1.55, 15.9], [36.6, -3.70, 52.6], [41.4, 9.48, 48.2]] {
        let mut mover = scene
            .player_spawn_mover_at(body, 0, start, 0)
            .expect("a body on the narrow top");
        let mut heights = Vec::new();
        for frame in 1..=300 {
            let command = Command {
                frame,
                ..Command::default()
            };
            mover.step(rays, command, dt, |_, _| {}).unwrap();
            if frame > 200 {
                heights.push(mover.pose().position[1]);
            }
        }
        let low = heights.iter().copied().fold(f64::MAX, f64::min);
        let high = heights.iter().copied().fold(f64::MIN, f64::max);
        assert!(high - low < 0.002, "{start:?} moves {:.3} m", high - low);
    }
}
