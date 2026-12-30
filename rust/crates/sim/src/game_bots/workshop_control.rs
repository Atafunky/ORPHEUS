//! Workshop-driven facing, movement throttle, and button overrides for players.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkshopFacingControl {
    pub direction: [f64; 3],
    pub turn_rate: f64,
    pub to_player: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkshopThrottleControl {
    pub direction: [f64; 3],
    pub magnitude: f64,
    pub to_player: bool,
    pub add_to_existing: bool,
}

/// Per-actor Workshop input override state (buttons, view facing, movement throttle).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkshopBotControl {
    pub held_buttons: u32,
    pub pulse_buttons: u32,
    pub pulse_applied_tick: Option<u32>,
    pub disallowed_buttons: u32,
    pub facing: Option<WorkshopFacingControl>,
    pub throttle: Option<WorkshopThrottleControl>,
}

impl WorkshopBotControl {
    pub fn press_button(&mut self, mask: u32) {
        if mask != 0 {
            self.pulse_buttons |= mask;
            self.pulse_applied_tick = None;
        }
    }

    pub fn start_holding_button(&mut self, mask: u32) {
        self.held_buttons |= mask;
    }

    pub fn stop_holding_button(&mut self, mask: u32) {
        self.held_buttons &= !mask;
    }

    pub fn expire_stale_pulse(&mut self, tick: u32) {
        if self
            .pulse_applied_tick
            .is_some_and(|applied| applied < tick)
        {
            self.pulse_buttons = 0;
            self.pulse_applied_tick = None;
        }
    }

    /// Safely apply forced buttons, facing, and throttle onto a human player's `Command`.
    pub fn apply_to_command(
        &mut self,
        current_yaw: i32,
        current_pitch: i32,
        tick: u32,
        command: &mut Command,
    ) {
        self.expire_stale_pulse(tick);
        let forced = self.held_buttons | self.pulse_buttons;
        if self.pulse_buttons != 0 && self.pulse_applied_tick.is_none() {
            self.pulse_applied_tick = Some(tick);
        }
        command.buttons = (command.buttons | forced) & !self.disallowed_buttons;

        let dt = TICK_PERIOD.as_secs_f64();
        if let Some(facing) = self.facing {
            let (next_yaw, next_pitch) =
                step_facing_angles(f64::from(current_yaw), f64::from(current_pitch), facing, dt);
            command.yaw = s16(next_yaw.round_ties_even()) as i32;
            command.pitch = next_pitch.round_ties_even() as i32;
        }

        if let Some(throttle) = self.throttle {
            let [right, forward] = throttle_bytes_for_yaw(f64::from(command.yaw), throttle);
            if throttle.add_to_existing {
                command.right =
                    (i16::from(command.right) + i16::from(right)).clamp(-127, 127) as i8;
                command.forward =
                    (i16::from(command.forward) + i16::from(forward)).clamp(-127, 127) as i8;
            } else {
                command.right = right;
                command.forward = forward;
            }
        }
    }
}

pub(crate) fn step_facing_angles(
    current_yaw: f64,
    current_pitch: f64,
    facing: WorkshopFacingControl,
    dt: f64,
) -> (f64, f64) {
    let dir = facing.direction;
    if !dir.iter().all(|c| c.is_finite()) {
        return (current_yaw, current_pitch);
    }
    let world_dir = if facing.to_player {
        let (sin, cos) = (current_yaw * consts::TAU / YAW_UNITS).sin_cos();
        // Local basis: Left = (cos, 0, -sin), Forward = (sin, 0, cos).
        [
            dir[0] * cos + dir[2] * sin,
            dir[1],
            -dir[0] * sin + dir[2] * cos,
        ]
    } else {
        dir
    };
    let horiz = world_dir[0].hypot(world_dir[2]);
    if horiz <= EPSILON && world_dir[1].abs() <= EPSILON {
        return (current_yaw, current_pitch);
    }
    let target_yaw = if horiz > EPSILON {
        heading([world_dir[0], world_dir[2]])
    } else {
        current_yaw
    };
    let pitch_rad = (-world_dir[1]).atan2(horiz);
    let max_pitch = 89.0 * YAW_UNITS / 360.0;
    let target_pitch = (pitch_rad * YAW_UNITS / consts::TAU).clamp(-max_pitch, max_pitch);

    let max_step = if !facing.turn_rate.is_finite() || facing.turn_rate <= 0.0 {
        YAW_UNITS
    } else {
        (facing.turn_rate * YAW_UNITS / 360.0) * dt
    };
    let dyaw = s16(target_yaw - current_yaw);
    let next_yaw = if dyaw.abs() <= max_step {
        s16(target_yaw)
    } else {
        s16(current_yaw + dyaw.clamp(-max_step, max_step))
    };
    let dpitch = target_pitch - current_pitch;
    let next_pitch = if dpitch.abs() <= max_step {
        target_pitch
    } else {
        (current_pitch + dpitch.clamp(-max_step, max_step)).clamp(-max_pitch, max_pitch)
    };
    (next_yaw, next_pitch)
}

fn throttle_world_dir(yaw: f64, throttle: WorkshopThrottleControl) -> Option<[f64; 2]> {
    let dir = throttle.direction;
    if !dir[0].is_finite() || !dir[2].is_finite() {
        return None;
    }
    let (wx, wz) = if throttle.to_player {
        let (sin, cos) = (yaw * consts::TAU / YAW_UNITS).sin_cos();
        (dir[0] * cos + dir[2] * sin, -dir[0] * sin + dir[2] * cos)
    } else {
        (dir[0], dir[2])
    };
    let len = wx.hypot(wz);
    if len <= EPSILON {
        None
    } else {
        Some([wx / len, wz / len])
    }
}

fn throttle_bytes_for_yaw(yaw: f64, throttle: WorkshopThrottleControl) -> [i8; 2] {
    let mag = if throttle.magnitude.is_finite() {
        throttle.magnitude.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if mag <= EPSILON {
        return [0; 2];
    }
    let Some([ux, uz]) = throttle_world_dir(yaw, throttle) else {
        return [0; 2];
    };
    let (sin, cos) = (yaw * consts::TAU / YAW_UNITS).sin_cos();
    let right = (-ux * cos + uz * sin) * mag;
    let forward = (ux * sin + uz * cos) * mag;
    [
        (right * FORWARD).round_ties_even().clamp(-127.0, 127.0) as i8,
        (forward * FORWARD).round_ties_even().clamp(-127.0, 127.0) as i8,
    ]
}
