//! Layer 2 OW1 Workshop combat/stat actions (health, damage scaling, ammo, cooldowns).

use crate::{
    game_combat::{PlayerBodyState, RoomSimulation},
    vitals::{ArmorRule, DamageOptions, Death},
    world::{EntityUpdate, Operation},
};

const MAX_SCRIPTED_AMMO: f64 = 9999.0;

impl RoomSimulation {
    pub(super) fn workshop_actor_key(&self, entity: u32) -> u32 {
        if self.actors_index().by_wire.contains_key(&entity) {
            return entity;
        }
        self.resolve_workshop_player_ecs(entity)
            .and_then(|ecs| self.world.get::<PlayerBodyState>(ecs))
            .map_or(entity, |state| state.owner)
    }

    /// Outgoing and incoming Workshop damage multipliers for `wire` (player body wire or bot wire).
    pub(super) fn workshop_damage_scales(&self, wire: u32) -> (f64, f64) {
        let ws = &self.services().workshop_state;
        if ws.damage_dealt_scales.is_empty() && ws.damage_received_scales.is_empty() {
            return (1.0, 1.0);
        }
        let key = self
            .actors_index()
            .players_by_wire
            .get(&wire)
            .and_then(|&ecs| self.world.get::<PlayerBodyState>(ecs))
            .map_or(wire, |state| state.owner);
        let out = ws
            .damage_dealt_scales
            .get(&key)
            .or_else(|| ws.damage_dealt_scales.get(&wire))
            .copied()
            .unwrap_or(1.0);
        let inc = ws
            .damage_received_scales
            .get(&key)
            .or_else(|| ws.damage_received_scales.get(&wire))
            .copied()
            .unwrap_or(1.0);
        (out, inc)
    }

    pub(super) fn set_workshop_damage_dealt(&mut self, entity: u32, percent: f64) {
        if !percent.is_finite() {
            return;
        }
        let key = self.workshop_actor_key(entity);
        let scale = (percent / 100.0).clamp(0.0, 10.0);
        self.services_mut()
            .workshop_state
            .damage_dealt_scales
            .insert(key, scale);
    }

    pub(super) fn set_workshop_damage_received(&mut self, entity: u32, percent: f64) {
        if !percent.is_finite() {
            return;
        }
        let key = self.workshop_actor_key(entity);
        let scale = (percent / 100.0).clamp(0.0, 10.0);
        self.services_mut()
            .workshop_state
            .damage_received_scales
            .insert(key, scale);
    }

    pub(super) fn apply_workshop_player_health(&mut self, entity: u32, amount: f64, tick: u32) {
        if !amount.is_finite() || amount < 0.0 {
            return;
        }
        let now_secs = f64::from(tick) * crate::game_clock::TICK_PERIOD.as_secs_f64();
        let death = Death {
            time: now_secs,
            frame: tick,
            killer: 0,
        };

        if let Some(ecs) = self.resolve_workshop_player_ecs(entity) {
            let info = self.world.get::<PlayerBodyState>(ecs).and_then(|state| {
                if !state.alive() {
                    return None;
                }
                let vitals = state.vitals()?;
                Some((state.id, vitals.total(), vitals.maximum()))
            });
            let Some((id, current, maximum)) = info else {
                return;
            };
            let target_hp = amount.clamp(0.0, maximum);
            let delta = target_hp - current;
            if delta > 1e-6 {
                let mut health_update = None;
                if let Some(state) = self.world.get_mut::<PlayerBodyState>(ecs) {
                    let state = state.into_inner();
                    state.heal(delta);
                    if let Some(component) = state.take_health_update() {
                        health_update = Some(EntityUpdate {
                            entity: state.id.entity,
                            operation: Some(Operation::Update(vec![component])),
                            ..EntityUpdate::default()
                        });
                    }
                }
                if let Some(update) = health_update {
                    self.events_mut().scripted_health.push(update);
                }
            } else if delta < -1e-6 {
                if let Some((_, _, Some(health))) = self.damage_player_body_with_options(
                    id,
                    -delta,
                    death,
                    None,
                    DamageOptions {
                        armor_rule: ArmorRule::Ignore,
                        health_floor: None,
                    },
                ) {
                    self.events_mut().scripted_health.push(health);
                }
            }
        }
    }

    pub(super) fn apply_workshop_ammo(&mut self, entity: u32, clip: u8, ammo: f64) {
        if !ammo.is_finite() || ammo < 0.0 {
            return;
        }
        let clip = clip.min(1);
        let key = self.workshop_actor_key(entity);
        let clamped = self
            .services()
            .workshop_state
            .actor_max_ammo
            .get(&(key, clip))
            .copied()
            .filter(|&max_ammo| max_ammo > 0.0)
            .map_or(ammo, |max_ammo| ammo.min(max_ammo))
            .clamp(0.0, MAX_SCRIPTED_AMMO);
        self.services_mut()
            .workshop_state
            .actor_ammo
            .insert((key, clip), clamped);

        if clip == 0 {
            if let Some(ecs) = self.resolve_workshop_player_ecs(entity) {
                if let Some(mut state) = self.world.get_mut::<PlayerBodyState>(ecs) {
                    if let Some(runtime) = state.runtime.as_deref_mut() {
                        if let Err(error) = runtime.set_weapon_clip(clamped.round() as i64) {
                            orpheus_core::log_warn!(
                                "workshop",
                                "Set Ammo on body {entity:08X}: {error:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    pub(super) fn apply_workshop_max_ammo(&mut self, entity: u32, clip: u8, ammo: f64) {
        if !ammo.is_finite() || ammo < 0.0 {
            return;
        }
        let clip = clip.min(1);
        let key = self.workshop_actor_key(entity);
        let ws = &mut self.services_mut().workshop_state;
        ws.actor_max_ammo.insert((key, clip), ammo);
        if let Some(cur) = ws.actor_ammo.get_mut(&(key, clip)) {
            if *cur > ammo {
                *cur = ammo;
            }
        }

        if clip == 0 {
            if let Some(ecs) = self.resolve_workshop_player_ecs(entity) {
                if let Some(mut state) = self.world.get_mut::<PlayerBodyState>(ecs) {
                    if let Some(runtime) = state.runtime.as_deref_mut() {
                        if let Err(error) = runtime.set_weapon_clip_size(ammo.round() as i64) {
                            orpheus_core::log_warn!(
                                "workshop",
                                "Set Max Ammo on body {entity:08X}: {error:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    pub(super) fn apply_workshop_ability_cooldown(
        &mut self,
        entity: u32,
        button_mask: u32,
        cooldown: f64,
    ) {
        if button_mask == 0 || !cooldown.is_finite() || cooldown < 0.0 {
            return;
        }
        if let Some(ecs) = self.resolve_workshop_player_ecs(entity) {
            if let Some(mut state) = self.world.get_mut::<PlayerBodyState>(ecs) {
                if let Some(rt) = state.runtime.as_deref_mut() {
                    if let Err(error) = rt.set_ability_cooldown(button_mask, cooldown) {
                        orpheus_core::log_warn!(
                            "workshop",
                            "Set Ability Cooldown on body {entity:08X}: {error}"
                        );
                    }
                }
            }
        }
    }
}
