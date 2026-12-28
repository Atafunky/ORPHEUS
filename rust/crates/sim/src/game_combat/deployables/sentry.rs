//! Emplaced sentries: authored weapon graphs whose trigger the server AI holds.

use super::{
    companion::{Aim, weapon_shot},
    *,
};
use crate::{
    commands::Command,
    game_combat::{ObservedProjectileEvent, ObservedShot},
    game_hitscan::HitscanShot,
    script_init::ReportedShot,
    script_runtime::held_button_mask,
};

/// Primary fire, the logical button an emplaced sentry's weapon graph waits on.
const PRIMARY_FIRE: u8 = 20;
const EYE_HEIGHT: f64 = 1.1;
const RANGE: f64 = 40.0;

/// The heading a sentry last published, so observers only hear about turns.
#[derive(bevy_ecs::component::Component)]
pub(super) struct SentryHeading(pub(super) Aim);

#[derive(Clone, Copy)]
pub(super) struct Source {
    pub(super) entity: u32,
    pub(super) owner: u32,
    pub(super) team: u8,
}

pub(super) struct SentryShot {
    source: Source,
    shot: HitscanShot,
    presentation: Option<ObservedShot>,
}

/// A pet with its own weapon and turret aim component, but no body that walks.
pub(super) fn is_sentry(graphs: &GraphStore, definition: u64) -> bool {
    graphs.entity_body(definition).is_some_and(|body| {
        let has = |name: &str| body.components.contains(name);
        has("STUPetComponent")
            && has("STUWeaponComponent")
            && has("STU_CDB8DEF3")
            && !has("STUCharacterMoverComponent")
            && !has("STUProjectileVisualComponent")
    })
}

/// The held trigger while a target is in sight, and a release without one.
pub(super) fn command(tick: u32, yaw: i32, aim: Option<Aim>) -> Command {
    Command {
        frame: tick,
        yaw: aim.map_or(yaw, |aim| aim.yaw),
        pitch: aim.map_or(0, |aim| aim.pitch),
        buttons: aim
            .and_then(|_| held_button_mask(PRIMARY_FIRE))
            .unwrap_or(0),
        ..Command::default()
    }
}

/// Resolve this tick's authored volleys along the sentry's aim.
pub(super) fn shots(
    component: &Component,
    host: &mut crate::room_script_world::RoomScriptWorld<'_>,
    graphs: &GraphStore,
    codecs: &crate::script_codecs::CodecTable,
    reports: Vec<ReportedShot>,
    source: Source,
    aim: Aim,
) -> Vec<SentryShot> {
    reports
        .into_iter()
        .filter_map(|report| {
            let (shot, presentation) =
                weapon_shot(component, host, Some(graphs), Some(codecs), report, aim)?;
            Some(SentryShot {
                source,
                shot,
                presentation,
            })
        })
        .collect()
}

impl RoomSimulation {
    fn sentry_obstruction(
        &self,
        frame: &RoomSpatialFrame,
        tick: u32,
        source: Source,
        origin: Vec3,
        direction: Vec3,
        reach: f64,
    ) -> Option<f64> {
        let site = Site {
            entity: source.entity,
            instance: 0,
            graph: 0,
            node: None,
        };
        let wall = frame
            .ray_cast(site, tick, origin, direction, reach)
            .flatten()
            .map(|hit| hit.distance);
        let barrier = self
            .probe_barrier_ray(
                Some(source.team),
                self.config().free_for_all,
                origin,
                direction,
                reach,
            )
            .map(|hit| hit.2);
        wall.into_iter().chain(barrier).min_by(f64::total_cmp)
    }

    /// Aim at the center of the nearest enemy this sentry can see.
    pub(super) fn sentry_aim(
        &self,
        frame: &RoomSpatialFrame,
        tick: u32,
        source: Source,
        position: Vec3,
    ) -> Option<Aim> {
        let origin = [position[0], position[1] + EYE_HEIGHT, position[2]];
        let unit = 65_536.0 / std::f64::consts::TAU;
        self.sentry_targets(frame, source)
            .filter_map(|candidate| {
                let pose = frame.actor_target_pose(candidate.entity, candidate.position);
                let target = [pose.feet[0], pose.feet[1] + pose.height / 2.0, pose.feet[2]];
                let delta: Vec3 = std::array::from_fn(|axis| target[axis] - origin[axis]);
                let distance = crate::static_ray::norm(delta);
                if !(0.1..=RANGE).contains(&distance) {
                    return None;
                }
                let direction = delta.map(|axis| axis / distance);
                let reach = (distance - pose.radius).max(0.0);
                let clear = self
                    .sentry_obstruction(frame, tick, source, origin, direction, reach)
                    .is_none();
                clear.then(|| {
                    let aim = Aim {
                        origin,
                        direction,
                        yaw: (direction[0].atan2(direction[2]) * unit).round() as i32,
                        pitch: (-direction[1].clamp(-1.0, 1.0).asin() * unit).round() as i32,
                    };
                    (distance, aim)
                })
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, aim)| aim)
    }

    fn sentry_targets<'a>(
        &self,
        frame: &'a RoomSpatialFrame,
        source: Source,
    ) -> impl Iterator<Item = &'a crate::game_combat::SpatialCandidate> + 'a {
        let free_for_all = self.config().free_for_all;
        frame.candidates().iter().filter(move |candidate| {
            candidate.entity != source.entity
                && candidate.entity != source.owner
                && (free_for_all || candidate.team != Some(source.team))
        })
    }

    pub(super) fn settle_sentry_shots(
        &mut self,
        frame: &RoomSpatialFrame,
        shots: Vec<SentryShot>,
        tick: u32,
        now: Duration,
    ) {
        for SentryShot {
            source,
            shot,
            presentation,
        } in shots
        {
            if let Some(presentation) = presentation {
                let reports = &mut self.services_mut().projectile_reports;
                let id = reports.next_id;
                if let Some(next_id) = id.checked_add(1) {
                    reports.next_id = next_id;
                    reports.events.push(ObservedProjectileEvent::Launched {
                        id,
                        presentation: Arc::new(presentation),
                        // A hitscan launch names no projectile entities.
                        count: 0,
                        script_actors: Vec::new(),
                    });
                }
            }
            let candidates: Vec<_> = self
                .sentry_targets(frame, source)
                .map(|c| (c.entity, frame.actor_target_pose(c.entity, c.position)))
                .collect();
            let hit = shot.resolve(candidates.into_iter(), |origin, direction, reach| {
                Ok(self.sentry_obstruction(frame, tick, source, origin, direction, reach))
            });
            if let Ok(Some(impact)) = hit {
                self.companion_damage(
                    source.owner,
                    impact.entity,
                    impact.damage,
                    impact.loadout,
                    Some(&impact),
                    tick,
                    now,
                );
            }
        }
    }
}
