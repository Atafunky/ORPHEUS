//! Turns settled damage, healing, deaths, joins, and leaves into Workshop rule events.

use std::collections::{HashMap, HashSet};

use orpheus_workshop::{WorkshopEvent, WorkshopEventKind, WorkshopWorldSnapshot};

use crate::game_combat::RoomSimulation;

const MAX_PENDING_HITS: usize = 1024;

/// One settled health change, in world entity ids.
#[derive(Clone, Copy)]
struct SettledChange {
    source: u32,
    target: u32,
    delta: f64,
    killed: bool,
    critical: bool,
}

#[derive(Default)]
pub(super) struct WorkshopEventLog {
    changes: Vec<SettledChange>,
    /// Who damaged a living player, for `Player Earned Elimination`.
    contributors: HashMap<u32, Vec<u32>>,
    known: HashSet<u32>,
}

impl RoomSimulation {
    pub(super) fn log_workshop_health_change(
        &mut self,
        source: u32,
        target: u32,
        delta: f64,
        killed: bool,
        critical: bool,
    ) {
        let state = &mut self.services_mut().workshop_state;
        if state.vm.is_some() && state.events.changes.len() < MAX_PENDING_HITS {
            state.events.changes.push(SettledChange {
                source,
                target,
                delta,
                killed,
                critical,
            });
        }
    }

    /// Events since the last tick, oldest first. Only players the program can see take part.
    pub(super) fn take_workshop_events(
        &mut self,
        world: &WorkshopWorldSnapshot,
    ) -> Vec<WorkshopEvent> {
        let changes = std::mem::take(&mut self.services_mut().workshop_state.events.changes);
        let changes: Vec<_> = changes
            .into_iter()
            .map(|change| SettledChange {
                source: self.workshop_actor_key(change.source),
                target: self.workshop_actor_key(change.target),
                ..change
            })
            .collect();
        let log = &mut self.services_mut().workshop_state.events;
        let mut events = Vec::new();
        let plain = |kind, player| WorkshopEvent {
            kind,
            event_player: Some(player),
            attacker: None,
            victim: None,
            healer: None,
            damage: 0.0,
            critical: false,
        };
        let present: HashSet<u32> = world.players.iter().map(|player| player.entity).collect();
        for player in &world.players {
            if !log.known.contains(&player.entity) {
                events.push(plain(WorkshopEventKind::PlayerJoinedMatch, player.entity));
            }
        }
        let mut gone: Vec<u32> = log.known.difference(&present).copied().collect();
        gone.sort_unstable();
        for entity in gone {
            log.contributors.remove(&entity);
            events.push(plain(WorkshopEventKind::PlayerLeftMatch, entity));
        }
        for change in changes {
            let Some(target) = world.player(change.target) else {
                continue;
            };
            let source = world.player(change.source);
            if change.delta > 0.0 {
                let healer = source.map(|player| player.entity);
                let event = |kind, player| WorkshopEvent {
                    healer,
                    damage: change.delta,
                    ..plain(kind, player)
                };
                if let Some(healer) = healer {
                    events.push(event(WorkshopEventKind::PlayerDealtHealing, healer));
                }
                events.push(event(
                    WorkshopEventKind::PlayerReceivedHealing,
                    target.entity,
                ));
                continue;
            }
            let attacker = source.map(|player| player.entity);
            let event = |kind, player| WorkshopEvent {
                attacker,
                victim: Some(target.entity),
                damage: -change.delta,
                critical: change.critical,
                ..plain(kind, player)
            };
            if change.delta < 0.0 {
                if let Some(attacker) = attacker {
                    events.push(event(WorkshopEventKind::PlayerDealtDamage, attacker));
                }
                events.push(event(WorkshopEventKind::PlayerTookDamage, target.entity));
            }
            if let Some(source) = source.filter(|source| source.team != target.team) {
                let list = log.contributors.entry(target.entity).or_default();
                if !list.contains(&source.entity) {
                    list.push(source.entity);
                }
            }
            if change.killed {
                for helper in log.contributors.remove(&target.entity).unwrap_or_default() {
                    if present.contains(&helper) {
                        events.push(event(WorkshopEventKind::PlayerEarnedElimination, helper));
                    }
                }
                if let Some(attacker) = attacker.filter(|&entity| entity != target.entity) {
                    events.push(event(WorkshopEventKind::PlayerDealtFinalBlow, attacker));
                }
                events.push(event(WorkshopEventKind::PlayerDied, target.entity));
            }
        }
        log.known = present;
        events
    }
}
