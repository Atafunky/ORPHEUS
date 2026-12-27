//! Ground support and swept movement for room collision layers.

use super::*;

impl Mover {
    pub fn set_yaw_lock(&mut self, yaw: Option<i32>) {
        self.yaw_lock = yaw;
    }

    /// Resolve the shape supporting the current pose in the supplied room layer.
    pub fn supporting_shape(
        &self,
        rays: &TriangleIndex,
        world: &ContactWorld,
        dt: f64,
    ) -> Result<Option<u32>, PointSetSize> {
        let settings = MoverSettings {
            gravity_scale: self.pose.gravity,
            ..*self.effective_base()
        };
        let support = self.probe.probe_with_breakables(
            rays,
            world,
            &settings,
            ProbePose {
                feet: self.pose.position,
                velocity: self.pose.velocity,
                spring: self.posture.spring_offset(),
                crouched: self.posture.crouched(),
                airborne: self.posture.ground() != Ground::Standing,
            },
            dt,
            self.category,
            self.body.breakables(),
        )?;
        Ok(support.supporting_shape)
    }

    pub(super) fn apply_swept_displacement(
        &mut self,
        displacement: SweptDisplacement,
        dt: f64,
        actors: &[CapsulePose],
    ) -> Result<(bool, [f64; 3]), HullContactError> {
        let start = self.body.position();
        let mut staged = self.body.fresh_at(start);
        let movement = staged.move_capsule_against(displacement.delta(), dt as f32, actors)?;
        let actor_contact = movement.actor_contact;
        let end = movement.position;
        let unsnapped = std::array::from_fn(|axis| {
            self.pose.position[axis] + f64::from(end[axis]) - f64::from(start[axis])
        });
        let feet = unsnapped.map(snap);
        staged.teleport(self.capsule_origin(feet));
        self.body = staged;
        self.pose.position = feet;
        Ok((
            actor_contact,
            std::array::from_fn(|axis| unsnapped[axis] - feet[axis]),
        ))
    }

    pub fn set_room_contacts(
        &mut self,
        world: Arc<ContactWorld>,
        carry: Option<([f64; 3], &Arc<ContactWorld>)>,
        dt: f64,
    ) -> Result<(), HullContactError> {
        let displacement = carry.and_then(|(delta, rider_world)| {
            let displacement = SweptDisplacement::new(std::array::from_fn(|axis| {
                delta[axis] + self.room_carry_remainder[axis]
            }))?;
            Some((displacement, rider_world))
        });
        let carry_result = match displacement {
            Some((displacement, rider_world)) => {
                // The rider and support undergo the same transform. Sweep the
                // displacement against the world around the support.
                self.body.set_contact_layer(Arc::clone(rider_world));
                self.apply_swept_displacement(displacement, dt, &[])
                    .map(|(_, remainder)| remainder)
            }
            None => Ok([0.0; 3]),
        };
        self.body.set_contact_layer(world);
        self.room_carry_remainder = carry_result?;
        Ok(())
    }

    /// Swap the mover's contact world without clearing an active room carry remainder.
    pub fn set_contact_layer(&mut self, world: Arc<ContactWorld>) {
        self.body.set_contact_layer(world);
    }

    pub fn apply_ally_separation(&mut self, delta: [f64; 2], blockers: &[CapsulePose], dt: f64) {
        if delta == [0.0; 2]
            || !delta[0].is_finite()
            || !delta[1].is_finite()
            || dt <= 0.0
            || !dt.is_finite()
            || !self
                .pose
                .frame
                .is_some_and(|frame| self.character_collision_at(frame))
        {
            return;
        }
        let start = self.body.position();
        let mut staged = self.body.fresh_at(start);
        let Ok(moved) = staged.move_capsule_against(
            [delta[0] as f32, 0.0, delta[1] as f32],
            dt as f32,
            blockers,
        ) else {
            return;
        };
        let feet = std::array::from_fn(|axis| {
            self.pose.position[axis] + f64::from(moved.position[axis]) - f64::from(start[axis])
        })
        .map(snap);
        if feet == self.pose.position {
            return;
        }
        staged.teleport(self.capsule_origin(feet));
        self.body = staged;
        self.pose.position = feet;
        self.actor_contact = true;
    }

    pub(super) fn apply_relocation(
        &mut self,
        relocation: Relocation,
        blockers: &[CapsulePose],
    ) -> Result<(), HullContactError> {
        let Some(feet) = relocation
            .destination_from(self.pose.position)
            .map(|feet| feet.map(snap))
        else {
            return Ok(());
        };
        let delta = std::array::from_fn(|axis| feet[axis] - self.pose.position[axis]);
        if SweptDisplacement::new(delta).is_none() {
            return Ok(());
        }
        let origin = self.capsule_origin(feet);
        if self.body.relocate_if_clear(origin, blockers)? {
            self.pose.position = feet;
        }
        Ok(())
    }

    pub fn reset_motion_for_teleport(&mut self) {
        self.owner_move = None;
        self.move_request = None;
        self.tether = None;
        self.owner_drive_velocity = [0.0; 3];
        self.drive_release_keep = false;
        self.pose.velocity = [0.0; 3];
    }

    pub(super) fn apply_teleport(
        &mut self,
        relocation: Relocation,
        rays: &TriangleIndex,
        blockers: &[CapsulePose],
    ) -> Result<bool, HullContactError> {
        let Some(feet) = relocation.teleport_destination().map(|feet| feet.map(snap)) else {
            return Ok(false);
        };
        let origin = self.capsule_origin(feet);
        if self.body.relocate_if_clear(origin, blockers)? {
            self.pose.position = feet;
            self.pose.velocity = [0.0; 3];
            return Ok(true);
        }
        let active = *self.effective_base();
        let max_slope_cos = active.max_slope.to_radians().clamp(0.0, 1.5707845).cos();
        if let Some(hit) = rays.ground_with_breakables(
            feet[0],
            feet[2],
            feet[1] + active.step_down,
            feet[1] - active.step_down,
            self.category,
            self.body.breakables(),
        ) {
            if hit.surface & NOT_GROUND == 0 && hit.normal[1] > max_slope_cos {
                let grounded_feet = [feet[0], snap(hit.y), feet[2]];
                if self
                    .body
                    .relocate_if_clear(self.capsule_origin(grounded_feet), blockers)?
                {
                    self.pose.position = grounded_feet;
                    self.pose.velocity = [0.0; 3];
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(super) fn step_surface_target(
        &mut self,
        rays: &TriangleIndex,
        velocity: [f64; 3],
        dt: f64,
        mode: orpheus_statescript::script_init::SurfaceTargetMode,
    ) -> Result<(), HullContactError> {
        self.drive_pose_moved = false;
        let active = *self.effective_base();
        let radius = if self.posture.crouched() {
            active.crouch_radius
        } else {
            active.stand_radius
        };
        let max_slope_cos = active.max_slope.to_radians().clamp(0.0, 1.5707845).cos();
        let max_step = (radius * 0.9).max(0.05);
        let [mut cx, mut cy, mut cz] = self.pose.position;
        let start = [cx, cy, cz];
        let total_dx = velocity[0] * dt;
        let total_dz = velocity[2] * dt;
        let total_dist = total_dx.hypot(total_dz);
        let substeps = (total_dist / max_step).ceil().max(1.0) as usize;
        let step_dx = total_dx / substeps as f64;
        let step_dz = total_dz / substeps as f64;
        let world_floor = ray_probe_floor(rays.lowest());
        let sample_ground = |gx: f64,
                             gz: f64,
                             top: f64,
                             bottom: f64|
         -> Result<Option<f64>, HullContactError> {
            let ray_y = rays
                .ground_with_breakables(gx, gz, top, bottom, self.category, self.body.breakables())
                .map(|hit| hit.y);
            let contact_y = if top > bottom {
                self.body
                    .world()
                    .scene_sweep_with_breakables(
                        orpheus_collision::contact_gjk::sweep::MeshProbe {
                            points: &[[0.0, 0.0, 0.0]],
                            radius: 0.015,
                            start: [gx as f32, top as f32, gz as f32],
                            end: [gx as f32, bottom as f32, gz as f32],
                            category: self.category,
                        },
                        self.body.breakables(),
                    )
                    .map_err(HullContactError::PointSetSize)?
                    .filter(|hit| f64::from(hit.hit.normal[1]) > max_slope_cos)
                    .map(|hit| top + (bottom - top) * f64::from(hit.hit.fraction))
            } else {
                None
            };
            Ok(match (ray_y, contact_y) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            })
        };

        let try_step = |ox: f64,
                        oy: f64,
                        oz: f64,
                        nx: f64,
                        nz: f64|
         -> Result<Option<f64>, HullContactError> {
            let mut ceiling_y = oy + mode.max_climb_height;
            if mode.stay_under_roof {
                let probe_start_y = oy + radius;
                let probe_len = mode.max_climb_height + active.stand_height;
                if let Some(roof) = rays
                    .cast_ray_with_breakables(
                        [ox, probe_start_y, oz],
                        [0.0, 1.0, 0.0],
                        probe_len,
                        self.category,
                        self.body.breakables(),
                    )
                    .map_err(|_| HullContactError::NonFiniteSweep)?
                {
                    ceiling_y =
                        ceiling_y.min((probe_start_y + roof.distance - radius * 0.5).max(oy));
                }
                if let Some(roof) = self
                    .body
                    .world()
                    .scene_sweep_with_breakables(
                        orpheus_collision::contact_gjk::sweep::MeshProbe {
                            points: &[[0.0, 0.0, 0.0]],
                            radius: 0.015,
                            start: [ox as f32, probe_start_y as f32, oz as f32],
                            end: [ox as f32, (probe_start_y + probe_len) as f32, oz as f32],
                            category: self.category,
                        },
                        self.body.breakables(),
                    )
                    .map_err(HullContactError::PointSetSize)?
                {
                    let roof_dist = probe_len * f64::from(roof.hit.fraction);
                    ceiling_y = ceiling_y.min((probe_start_y + roof_dist - radius * 0.5).max(oy));
                }
            }
            let min_y = mode.min_y.max(world_floor);
            let Some(floor_y) = sample_ground(nx, nz, ceiling_y, min_y)? else {
                return Ok(None);
            };
            let ddx = nx - ox;
            let ddz = nz - oz;
            let dist = ddx.hypot(ddz);
            if dist > 1e-4 {
                let lift = self.capsule_origin([ox, oy, oz])[1] - oy as f32;
                let from = [ox as f32, (oy.max(floor_y) as f32) + lift, oz as f32];
                let to = [nx as f32, (oy.max(floor_y) as f32) + lift, nz as f32];
                if let Some(hit) = self
                    .body
                    .sweep(from, to)
                    .map_err(HullContactError::PointSetSize)?
                {
                    if f64::from(hit.hit.normal[1]).abs() < max_slope_cos && hit.hit.fraction < 1.0
                    {
                        let dir = [ddx / dist, 0.0, ddz / dist];
                        let probe_x = ox + dir[0] * (dist + radius);
                        let probe_z = oz + dir[2] * (dist + radius);
                        let Some(ledge_y) = sample_ground(probe_x, probe_z, ceiling_y, min_y)?
                        else {
                            return Ok(None);
                        };
                        if ledge_y <= oy {
                            return Ok(None);
                        }
                        let top_y = (ledge_y.max(floor_y) as f32) + lift;
                        if let Some(upper) = self
                            .body
                            .sweep([ox as f32, top_y, oz as f32], [nx as f32, top_y, nz as f32])
                            .map_err(HullContactError::PointSetSize)?
                        {
                            if f64::from(upper.hit.normal[1]).abs() < max_slope_cos
                                && upper.hit.fraction < 1.0
                            {
                                return Ok(None);
                            }
                        }
                    }
                }
            }
            Ok(Some(snap(floor_y)))
        };

        for _ in 0..substeps {
            if let Some(ny) = try_step(cx, cy, cz, cx + step_dx, cz + step_dz)? {
                cx += step_dx;
                cy = ny;
                cz += step_dz;
            } else if let Some(ny) = if step_dx.abs() > 1e-6 {
                try_step(cx, cy, cz, cx + step_dx, cz)?
            } else {
                None
            } {
                cx += step_dx;
                cy = ny;
            } else if let Some(ny) = if step_dz.abs() > 1e-6 {
                try_step(cx, cy, cz, cx, cz + step_dz)?
            } else {
                None
            } {
                cz += step_dz;
                cy = ny;
            } else {
                if let Some(ny) = try_step(cx, cy, cz, cx, cz)? {
                    cy = ny;
                }
                break;
            }
        }
        let next_pos = [snap(cx), snap(cy), snap(cz)];
        self.pose.position = next_pos;
        self.body = self.body.fresh_at(self.capsule_origin(next_pos));
        if dt > 1e-6 {
            self.pose.velocity = [
                f64::from(((next_pos[0] - start[0]) / dt) as f32),
                0.0,
                f64::from(((next_pos[2] - start[2]) / dt) as f32),
            ];
        } else {
            self.pose.velocity = [velocity[0], 0.0, velocity[2]];
        }
        Ok(())
    }
}
