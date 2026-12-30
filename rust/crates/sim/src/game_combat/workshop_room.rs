//! Room side of Workshop requests that need the map.

use std::{f64::consts::TAU, sync::Arc};

use orpheus_workshop::{WorkshopGround, WorkshopSight, WorkshopSightBarriers};

use crate::{
    collision_scene::CollisionScene,
    game_combat::{RoomSimulation, deployables::BarrierProbeEntry},
    scene_assets::{queries::floor_between, weapon_terrain_category},
    static_ray::norm,
};

/// Rings searched around a point that has no floor of its own, in metres.
const RINGS: [f64; 6] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0];
const RING_PROBES: u32 = 8;
/// How far above the asked height a floor still counts.
const REACH_UP: f64 = 2.0;
/// Floors near the asked height win over ones far below it, such as the ground under a cliff.
const REACH_DOWN: [f64; 2] = [8.0, 60.0];

fn nearest_floor(ground: &CollisionScene, position: [f64; 3]) -> Option<[f64; 3]> {
    if !position.iter().all(|axis| axis.is_finite()) {
        return None;
    }
    REACH_DOWN.iter().find_map(|&down| {
        nearest_spot(position, |x, z| {
            let y = position[1];
            floor_between(ground, x, z, y + REACH_UP, y - down)
        })
    })
}

fn nearest_spot([x, y, z]: [f64; 3], floor: impl Fn(f64, f64) -> Option<f64>) -> Option<[f64; 3]> {
    if let Some(height) = floor(x, z) {
        return Some([x, height, z]);
    }
    RINGS.iter().find_map(|radius| {
        (0..RING_PROBES)
            .filter_map(|step| {
                let (sin, cos) = (TAU * f64::from(step) / f64::from(RING_PROBES)).sin_cos();
                let (x, z) = (x + radius * cos, z + radius * sin);
                floor(x, z).map(|height| [x, height, z])
            })
            .min_by(|a, b| (a[1] - y).abs().total_cmp(&(b[1] - y).abs()))
    })
}

impl RoomSimulation {
    pub(super) fn workshop_ground(&self) -> WorkshopGround {
        let Some(queries) = &self.spatial().spatial_queries else {
            return WorkshopGround::default();
        };
        let ground = Arc::clone(&queries.ground);
        WorkshopGround::new(move |position| nearest_floor(&ground, position))
    }

    /// The geometry bullets use, so that seeing and hitting agree.
    pub fn set_workshop_rays(&mut self, rays: Arc<CollisionScene>) {
        self.services_mut().workshop_state.rays = Some(rays);
    }

    /// Walls and props always block; barriers only when the script asks for them.
    pub(super) fn workshop_sight(&self) -> WorkshopSight {
        let Some(queries) = &self.spatial().spatial_queries else {
            return WorkshopSight::default();
        };
        let rays = self.services().workshop_state.rays.as_ref();
        let rays = Arc::clone(rays.unwrap_or(&queries.ground));
        let breakables = queries.breakables.clone();
        let category = weapon_terrain_category(&rays);
        let barriers: Vec<_> = if self.has_barrier_probe_targets() {
            self.barrier_probe_entries()
                .into_iter()
                .filter(BarrierProbeEntry::blocks_sight)
                .collect()
        } else {
            Vec::new()
        };
        WorkshopSight::new(move |from, to, rule| {
            let open =
                rays.segment_clear_with_breakables(from, to, category, breakables.as_deref());
            let delta: [f64; 3] = std::array::from_fn(|axis| to[axis] - from[axis]);
            let distance = norm(delta);
            if open != Some(true) || distance <= 1e-6 {
                return open == Some(true);
            }
            let direction = delta.map(|axis| axis / distance);
            RoomSimulation::probe_barrier_ray_entries_matching(
                &barriers,
                from,
                direction,
                distance,
                |entry| match rule {
                    WorkshopSightBarriers::Ignore => false,
                    WorkshopSightBarriers::All => true,
                    WorkshopSightBarriers::EnemiesOf(team) => team != Some(entry.team()),
                },
            )
            .is_none()
        })
    }
}

#[cfg(test)]
mod tests {
    use orpheus_workshop::{WorkshopValue, parse_workshop};

    use super::*;

    #[test]
    fn the_nearest_spot_is_the_floor_below_or_the_closest_ring() {
        let ledge = |x: f64, _z: f64| (x >= 3.0).then_some(1.0);
        assert_eq!(nearest_spot([5.0, 2.0, 0.0], ledge), Some([5.0, 1.0, 0.0]));
        assert_eq!(nearest_spot([0.0, 2.0, 0.0], ledge), Some([4.0, 1.0, 0.0]));
        assert_eq!(nearest_spot([-90.0, 2.0, 0.0], ledge), None);
    }

    #[test]
    fn a_wall_hides_what_is_behind_it() {
        let program = parse_workshop(
            r#"
rule("sight")
{
    event { Ongoing - Global; }
    actions
    {
        Global.Hidden = Is In Line of Sight(Vector(0, 0.5, 0.2), Vector(-2, 0.5, 0.2), Barriers Do Not Block LOS);
        Global.Open = Is In Line of Sight(Vector(0, 0.5, 5), Vector(-2, 0.5, 5), All Barriers Block LOS);
    }
}
"#,
        )
        .unwrap();
        assert!(program.unknown_names.is_empty());
        let mut room = RoomSimulation::new(Vec::new()).unwrap();
        room.enable_spatial_queries(
            false,
            Arc::new(crate::game_combat::tests::fixture_ground()),
            crate::game_combat::RoomSpatialNeeds::Queries,
        );
        room.attach_workshop_program(program);
        room.step_workshop_tick(1);
        let vm = room.workshop_vm().unwrap();
        assert_eq!(vm.global_var("Hidden"), Some(&WorkshopValue::Bool(false)));
        assert_eq!(vm.global_var("Open"), Some(&WorkshopValue::Bool(true)));
    }
}
