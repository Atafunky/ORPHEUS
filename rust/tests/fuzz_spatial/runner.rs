//! Headless T3a 32-hero spatial fuzzer runner (§9.3).

use std::sync::Arc;
use std::time::Instant;

use orpheus_sim::collision_scene::BreakableState;
use orpheus_sim::commands::Command;
use orpheus_sim::game_clock::{FIRST_TICK, TICK_PERIOD};
use orpheus_sim::game_combat::RoomSimulation;
use orpheus_sim::game_replication::{BodyId, BodyStep, OwnerBodyRuntime};
use orpheus_sim::scene_assets::SceneAssets;
use orpheus_sim::script_graph::RoomSpatialNeeds;
use orpheus_sim::script_player::{OwnerBodySetup, OwnerBodySpawn};
use orpheus_sim::script_snapshot_wire::View;
use orpheus_sim::world::Movement;

use super::miner::{HazardAnchor, HazardCategory, MinedMap};
use super::oracles::{AlarmHit, AlarmKind, ReproSeed, normalize_root_cause};

use orpheus_sim::game_instance::RETAIL_QUANTA;

pub struct FuzzConfig {
    pub full_angles: bool,
    pub hero_filter: Option<Vec<String>>,
}

#[derive(Default)]
pub struct FuzzStats {
    pub maps_run: usize,
    pub heroes_run: usize,
    pub total_runs: usize,
    pub total_ticks: usize,
    pub elapsed_secs: f64,
}

fn deg_to_wire_yaw(deg: f64) -> i32 {
    ((deg.rem_euclid(360.0)) * 65_536.0 / 360.0).round() as i32
}

fn deg_to_wire_pitch(deg: f64) -> i32 {
    ((deg.clamp(-89.0, 89.0)) * 65_536.0 / 360.0).round() as i32
}

pub fn fuzz_mined_map(
    mined: &MinedMap,
    assets: &SceneAssets,
    cfg: &FuzzConfig,
) -> Result<(Vec<AlarmHit>, FuzzStats), String> {
    let started = Instant::now();
    let prepared = assets
        .prepare(mined.map.clone())
        .map_err(|e| format!("prepare {}: {e}", mined.spec.tag))?;
    let ground = prepared.ground_scene();
    let combat = prepared.combat_rays_scene();
    let weapon_cat = orpheus_sim::scene_assets::weapon_terrain_category(combat);
    let breakables = Arc::new(BreakableState::new());

    let mut room = RoomSimulation::new(Vec::new())
        .map_err(|e| format!("RoomSimulation::new {}: {e}", mined.spec.tag))?;
    room.enable_spatial_queries(
        false,
        prepared.test_combat_rays(),
        RoomSpatialNeeds::Queries,
    );
    room.set_breakables(Arc::clone(&breakables));
    room.prepare_spatial_frame(FIRST_TICK)
        .map_err(|e| format!("prepare_spatial_frame {}: {e}", mined.spec.tag))?;
    let spatial_frame = room.owner_startup_spatial_frame(0);

    let heroes: Vec<_> = assets
        .heroes()
        .heroes()
        .filter(|h| {
            cfg.hero_filter.as_ref().is_none_or(|filters| {
                filters.iter().any(|f| {
                    h.name
                        .to_ascii_lowercase()
                        .contains(&f.to_ascii_lowercase())
                        || format!("0x{:016X}", h.guid).eq_ignore_ascii_case(f)
                })
            })
        })
        .cloned()
        .collect();

    let angle_offsets: &[(f64, f64)] = if cfg.full_angles {
        &[(0.0, 0.0), (45.0, 0.0), (0.0, 25.0), (0.0, -25.0)]
    } else {
        &[(0.0, 0.0), (0.0, -20.0)]
    };

    // Exercise movement + primary/secondary/ability1/ability2/ult/melee/jump.
    let phases: &[(u32, u32, i8)] = &[
        (0x1, 4, 0),     // LMB
        (0x800, 4, 127), // quick melee while closing distance
        (0x8, 5, 127),   // Shift ability
        (0x10, 5, 127),  // E ability
        (0x2, 4, 0),     // RMB
        (0x4, 3, 127),   // Jump
        (0x20, 4, 127),  // Q ult
    ];
    let timeline: Vec<(u32, u32, i8)> = phases.to_vec();

    let mut hits = Vec::new();
    let mut stats = FuzzStats {
        maps_run: 1,
        heroes_run: heroes.len(),
        ..FuzzStats::default()
    };
    let dt = TICK_PERIOD.as_secs_f64();

    for (h_idx, hero) in heroes.iter().enumerate() {
        let factory = match assets.compile_owner_factory_for_test(&prepared, hero) {
            Ok(f) => f,
            Err(err) => {
                if let Some(first) = mined.anchors.first() {
                    hits.push(AlarmHit {
                        seed: ReproSeed {
                            map_guid: first.map_guid.clone(),
                            mode_guid: first.mode_guid.clone(),
                            hero_guid: format!("0x{:016X}", hero.guid),
                            hero_name: hero.name.clone(),
                            category: first.category,
                            start_position: first.position,
                            yaw: deg_to_wire_yaw(first.yaw_deg),
                            pitch: deg_to_wire_pitch(first.pitch_deg),
                            input_timeline: Vec::new(),
                            alarm: AlarmKind::VmCrash,
                            root_cause: format!("compile_owner_factory: {err}"),
                            detail: format!("{err}"),
                        },
                    });
                }
                continue;
            }
        };

        for anchor in &mined.anchors {
            let anchor_angles: &[(f64, f64)] =
                if anchor.category == HazardCategory::BreakableRailing && !cfg.full_angles {
                    // Aim toward the breakable prop rather than -20 deg into the floor.
                    &[(0.0, 0.0), (5.0, 0.0)]
                } else {
                    angle_offsets
                };
            for &(dyaw, dpitch) in anchor_angles {
                stats.total_runs += 1;
                breakables.clear();
                let yaw = deg_to_wire_yaw(anchor.yaw_deg + dyaw);
                let pitch = deg_to_wire_pitch(anchor.pitch_deg + dpitch);
                let owner = BodyId {
                    entity: 0xa000_0200 + (h_idx as u32),
                    generation: 1,
                };
                let mut mover =
                    match prepared.player_spawn_mover_at(hero.body, 0, anchor.position, yaw) {
                        Ok(mut m) => {
                            m.set_breakables(Arc::clone(&breakables));
                            m
                        }
                        Err(err) => {
                            hits.push(AlarmHit {
                                seed: make_seed(
                                    anchor,
                                    hero.guid,
                                    &hero.name,
                                    yaw,
                                    pitch,
                                    &[],
                                    AlarmKind::VmCrash,
                                    "player_spawn_mover_at",
                                    &err.to_string(),
                                ),
                            });
                            continue;
                        }
                    };
                let mut player = match factory.start_with_setup(
                    OwnerBodySpawn {
                        controller: 0xa000_0100 + (h_idx as u32),
                        entity: owner.entity,
                        body_filter: orpheus_sim::match_scene::team_bit(0).unwrap_or(0x08),
                        slot: h_idx as u8,
                        frame: FIRST_TICK,
                        pose: Movement {
                            position: anchor.position,
                            yaw,
                            pitch,
                            ..Movement::default()
                        },
                        eye_position: Some([
                            anchor.position[0],
                            anchor.position[1] + mover.eye_height(),
                            anchor.position[2],
                        ]),
                        quanta: RETAIL_QUANTA,
                        skin: 0,
                    },
                    OwnerBodySetup {
                        spatial_frame: spatial_frame.clone(),
                        team_member_counts: Some(
                            orpheus_sim::game_instance::TeamMemberCounts::from_teams(false, [0]),
                        ),
                        room_activity: Some(prepared.owner_room_activity()),
                        mover_settings: Default::default(),
                        is_transfer_spawn: false,
                    },
                ) {
                    Ok(p) => p,
                    Err(err) => {
                        hits.push(AlarmHit {
                            seed: make_seed(
                                anchor,
                                hero.guid,
                                &hero.name,
                                yaw,
                                pitch,
                                &[],
                                AlarmKind::VmCrash,
                                "start_with_setup",
                                &err.to_string(),
                            ),
                        });
                        continue;
                    }
                };

                let mut frame = FIRST_TICK;
                // Settle one idle tick so spawn-edge depenetration is excluded from movement checks.
                let settle_cmd = Command {
                    frame,
                    yaw,
                    pitch,
                    ..Command::default()
                };
                if mover
                    .step(ground.triangles(), settle_cmd, dt, |_, _| {})
                    .is_err()
                {
                    continue;
                }
                let mut prev_pos = mover.pose().position;
                let mut peak_y = prev_pos[1];
                let mut stuck_ticks = 0u32;
                let mut vm_failed = false;
                let mut void_flagged = false;
                let mut tunnel_flagged = false;
                let mut stuck_flagged = false;

                'phase_loop: for &(buttons, ticks, forward) in phases {
                    for _ in 0..ticks {
                        frame += 1;
                        stats.total_ticks += 1;
                        let cmd = Command {
                            frame,
                            yaw,
                            pitch,
                            buttons,
                            forward,
                            ..Command::default()
                        };
                        if let Err(err) = player.advance(cmd, &mover, BodyStep::Posed) {
                            hits.push(AlarmHit {
                                seed: make_seed(
                                    anchor,
                                    hero.guid,
                                    &hero.name,
                                    yaw,
                                    pitch,
                                    &timeline,
                                    AlarmKind::VmCrash,
                                    &normalize_root_cause(&err.to_string()),
                                    &format!("advance({buttons:#x}@f{frame}): {err}"),
                                ),
                            });
                            vm_failed = true;
                            break 'phase_loop;
                        }
                        for (vc_frame, vc, _) in player.take_velocity_changes() {
                            mover.queue_velocity_change(vc_frame, vc);
                        }
                        let pose = mover.pose();
                        let eye = [
                            pose.position[0],
                            pose.position[1] + mover.eye_height(),
                            pose.position[2],
                        ];
                        let yaw_rad = f64::from(yaw) * std::f64::consts::TAU / 65_536.0;
                        let pitch_rad = f64::from(pitch) * std::f64::consts::TAU / 65_536.0;
                        let aim_dir = [
                            yaw_rad.sin() * pitch_rad.cos(),
                            pitch_rad.sin(),
                            yaw_rad.cos() * pitch_rad.cos(),
                        ];
                        for _shot in player.take_shots(Some(cmd), &mover) {
                            if let Ok(hit) = combat.cast_weapon_ray(
                                eye,
                                aim_dir,
                                50.0,
                                weapon_cat,
                                Some(&breakables),
                            ) {
                                for &(_, placement) in &hit.breakables {
                                    breakables.mark_broken(placement);
                                }
                            }
                        }
                        if buttons & 0x800 != 0 {
                            if let Ok(hit) = combat.cast_weapon_ray(
                                eye,
                                aim_dir,
                                2.8,
                                weapon_cat,
                                Some(&breakables),
                            ) {
                                for &(_, placement) in &hit.breakables {
                                    breakables.mark_broken(placement);
                                }
                            }
                            let melee_tip = [
                                eye[0] + aim_dir[0] * 1.6,
                                eye[1] + aim_dir[1] * 1.6,
                                eye[2] + aim_dir[2] * 1.6,
                            ];
                            for placement in
                                combat.breakables_in_sphere(melee_tip, 0.9, Some(&breakables))
                            {
                                breakables.mark_broken(placement);
                            }
                        }
                        if let Some((m_frame, motion)) = player.take_scripted_motion() {
                            let _ = mover.queue_scripted_motion(m_frame, motion);
                        }
                        if let Err(err) = mover.step(ground.triangles(), cmd, dt, |_, _| {}) {
                            hits.push(AlarmHit {
                                seed: make_seed(
                                    anchor,
                                    hero.guid,
                                    &hero.name,
                                    yaw,
                                    pitch,
                                    &timeline,
                                    AlarmKind::VmCrash,
                                    "Mover::step",
                                    &format!("step({buttons:#x}@f{frame}): {err:?}"),
                                ),
                            });
                            vm_failed = true;
                            break 'phase_loop;
                        }
                        let next_pos = mover.pose().position;
                        if next_pos[1] > peak_y {
                            peak_y = next_pos[1];
                        }

                        // Check VM completeness & projection invariants.
                        if let Some(snap) = player.snapshot() {
                            if !snap.initialization_complete() {
                                let diag = snap
                                    .diagnostics
                                    .first()
                                    .map(|d| format!("{d:?}"))
                                    .unwrap_or_else(|| "Incomplete".to_owned());
                                hits.push(AlarmHit {
                                    seed: make_seed(
                                        anchor,
                                        hero.guid,
                                        &hero.name,
                                        yaw,
                                        pitch,
                                        &timeline,
                                        AlarmKind::VmCrash,
                                        &normalize_root_cause(&diag),
                                        &diag,
                                    ),
                                });
                                vm_failed = true;
                                break 'phase_loop;
                            }
                            if let Err(err) = player.encoder().project(snap, View::Owner) {
                                hits.push(AlarmHit {
                                    seed: make_seed(
                                        anchor,
                                        hero.guid,
                                        &hero.name,
                                        yaw,
                                        pitch,
                                        &timeline,
                                        AlarmKind::VmCrash,
                                        "owner_projection",
                                        &err.to_string(),
                                    ),
                                });
                                vm_failed = true;
                                break 'phase_loop;
                            }
                        }

                        // ALARM-TUNNEL: non-teleport step crosses intact solid geometry at mid-capsule height.
                        let step_dx = next_pos[0] - prev_pos[0];
                        let step_dy = next_pos[1] - prev_pos[1];
                        let step_dz = next_pos[2] - prev_pos[2];
                        let step_dist = step_dx.hypot(step_dy).hypot(step_dz);
                        let move_cat = mover.collision_category();
                        if !tunnel_flagged && step_dist > 0.05 && step_dist <= 3.0 {
                            let a = [prev_pos[0], prev_pos[1] + 1.25, prev_pos[2]];
                            let dir = [
                                step_dx / step_dist,
                                step_dy / step_dist,
                                step_dz / step_dist,
                            ];
                            // Require front-facing crossing strictly past the start point
                            // (ignore <= 2cm surface grazes and one-sided back-face exits).
                            if let Ok(Some(hit)) = ground.cast_ray_with_breakables(
                                a,
                                dir,
                                step_dist,
                                move_cat,
                                Some(&breakables),
                            ) {
                                let dot = dir[0] * hit.normal[0]
                                    + dir[1] * hit.normal[1]
                                    + dir[2] * hit.normal[2];
                                // Require crossing a genuinely solid vertical barrier well inside
                                // the step (excludes sloped curb grazes and one-sided back-faces).
                                if hit.normal[1].abs() < 0.2
                                    && dot < -0.35
                                    && hit.distance > 0.05
                                    && hit.distance < step_dist - 0.05
                                {
                                    hits.push(AlarmHit {
                                        seed: make_seed(
                                            anchor,
                                            hero.guid,
                                            &hero.name,
                                            yaw,
                                            pitch,
                                            &timeline,
                                            AlarmKind::Tunnel,
                                            "Mover::step_segment_blocked",
                                            &format!(
                                                "step {prev_pos:?} -> {next_pos:?} crossed solid geometry at d={:.3}m (normal={:?})",
                                                hit.distance, hit.normal
                                            ),
                                        ),
                                    });
                                    tunnel_flagged = true;
                                }
                            }
                        }

                        // ALARM-VOID: unexpected drop >0.5m below an unbreakable railing anchor
                        // (excluding smooth grounded descent down a slope or jumping cleanly over the top).
                        let cleared_railing_top = peak_y >= anchor.position[1] + 0.75;
                        if !void_flagged
                            && matches!(anchor.category, HazardCategory::UnbreakableRailing)
                            && !cleared_railing_top
                            && next_pos[1] < anchor.position[1] - 0.5
                            && (step_dy < -0.25 || mover.pose().velocity[1] < -2.0)
                        {
                            hits.push(AlarmHit {
                                seed: make_seed(
                                    anchor,
                                    hero.guid,
                                    &hero.name,
                                    yaw,
                                    pitch,
                                    &timeline,
                                    AlarmKind::Void,
                                    "Mover::railing_drop_void",
                                    &format!(
                                        "dropped {:.2}m below railing anchor",
                                        anchor.position[1] - next_pos[1]
                                    ),
                                ),
                            });
                            void_flagged = true;
                        }

                        // ALARM-STUCK: >= 15 consecutive throttled ticks with < 1cm movement.
                        if !stuck_flagged && forward != 0 && step_dist < 0.01 {
                            stuck_ticks += 1;
                            if stuck_ticks >= 15 {
                                hits.push(AlarmHit {
                                    seed: make_seed(
                                        anchor,
                                        hero.guid,
                                        &hero.name,
                                        yaw,
                                        pitch,
                                        &timeline,
                                        AlarmKind::Stuck,
                                        "Mover::geometry_stuck_15t",
                                        &format!(
                                            "stuck for {stuck_ticks} ticks near {:?}",
                                            next_pos
                                        ),
                                    ),
                                });
                                stuck_flagged = true;
                            }
                        } else {
                            stuck_ticks = 0;
                        }

                        prev_pos = next_pos;
                    }
                }

                // ALARM-BREAKABLE: on BreakableRailing anchors, offensive phases should break at least one prop.
                if !vm_failed
                    && anchor.category == HazardCategory::BreakableRailing
                    && breakables.broken_count() == 0
                {
                    hits.push(AlarmHit {
                        seed: make_seed(
                            anchor,
                            hero.guid,
                            &hero.name,
                            yaw,
                            pitch,
                            &timeline,
                            AlarmKind::Breakable,
                            "breakable_not_shattered_in_t3a_driver",
                            "no breakable marked broken after LMB/melee/Shift/E/RMB/Q sequence",
                        ),
                    });
                }
            }
        }
    }

    stats.elapsed_secs = started.elapsed().as_secs_f64();
    Ok((hits, stats))
}

#[allow(clippy::too_many_arguments)]
fn make_seed(
    anchor: &HazardAnchor,
    hero_guid: u64,
    hero_name: &str,
    yaw: i32,
    pitch: i32,
    timeline: &[(u32, u32, i8)],
    alarm: AlarmKind,
    root_cause: &str,
    detail: &str,
) -> ReproSeed {
    ReproSeed {
        map_guid: anchor.map_guid.clone(),
        mode_guid: anchor.mode_guid.clone(),
        hero_guid: format!("0x{hero_guid:016X}"),
        hero_name: hero_name.to_owned(),
        category: anchor.category,
        start_position: anchor.position,
        yaw,
        pitch,
        input_timeline: timeline.to_vec(),
        alarm,
        root_cause: root_cause.to_owned(),
        detail: detail.to_owned(),
    }
}
