use super::*;

impl<'graph, 'world, 'machine> Vm<'graph, 'world, 'machine> {
    #[inline(never)]
    pub(in crate::script_init) fn begin(
        &mut self,
        key: StateKey,
        depth: usize,
    ) -> Result<(), InitFault> {
        self.begin_with_subgraph(key, depth, true)
    }

    #[inline(never)]
    pub(in crate::script_init) fn begin_with_subgraph(
        &mut self,
        key: StateKey,
        depth: usize,
        start_subgraph: bool,
    ) -> Result<(), InitFault> {
        let id = key.instance;
        let Some(node) = self.graph(id).state(usize::from(key.raw)) else {
            self.report(
                Site {
                    entity: self.machine.snapshot.entity,
                    instance: id,
                    graph: self.graph(id).index,
                    node: None,
                },
                Issue::MissingState(key.raw),
            );
            return Ok(());
        };
        if !self.observed_server_path(id, node) {
            return Ok(());
        }
        if let Some(state) = self.state(key).filter(|state| state.active) {
            let kind = state.kind;
            if kind == StateKind::ForCode {
                self.publish_for_code(key, node)?;
            }
            if matches!(kind, StateKind::SprayPlacement(_)) {
                if let Some(state) = self.state_mut(key) {
                    state.activation = state.activation.wrapping_add(1);
                }
                return self.place_spray(key, node, depth);
            }
            if kind == StateKind::ExplosionContact {
                self.refresh_contact(key, node)?;
            }
            if kind == StateKind::PhaseScriptList {
                self.refresh_phase_scripts(key, node)?;
            }
            if let StateKind::ClientPulse { count, .. } = kind {
                let pulse = self.client_pulse(id, node, count);
                self.state_mut(key).expect("active client pulser").kind = pulse;
            }
            if configured(node, "m_0DBAFD7F") {
                match kind {
                    StateKind::Wait => {
                        self.machine
                            .queues
                            .retain(id, |_, event| event.state() != Some(key.raw));
                        self.clear_tick(key);
                        self.state_mut(key).expect("active wait").start_ms = self.machine.now_ms;
                        self.arm_wait(key, node)?;
                    }
                    StateKind::WaitFrames { .. } => self.arm_frame_wait(key, node)?,
                    _ => (),
                }
            }
            if kind == StateKind::ChaseVar && configured(node, "m_9FF96195") {
                self.finish_chase(key, depth)?;
                let now = self.machine.now_ms;
                if let Some(state) = self.state_mut(key) {
                    state.start_ms = now;
                    state.activation = state.activation.wrapping_add(1);
                }
                self.begin_chase(key, node, depth)?;
            }
            return Ok(());
        }
        let mut registration = RegistrationChecks::default();
        let interval_frames = node.interval_frames();
        let button_lock = node.button_lock();
        let movement_scale = node.movement_scale();
        let timed_graph_duration = parent_owned_graph_duration(node);
        let position_duration = crate::script_init::shapes::timed_position_duration(node);
        let mut wave_bonus = false;
        let kind = match self.classify_state_kind(
            id,
            key,
            node,
            &mut registration,
            interval_frames,
            button_lock.is_some(),
            movement_scale.is_some(),
            timed_graph_duration.is_some(),
            position_duration.is_some(),
            &mut wave_bonus,
        ) {
            Some(kind) => kind,
            None => return Ok(()),
        };
        self.activate_state(
            id,
            key,
            node,
            kind,
            depth,
            start_subgraph,
            wave_bonus,
            button_lock,
            movement_scale,
            timed_graph_duration,
            position_duration,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn classify_state_kind(
        &mut self,
        id: u16,
        key: StateKey,
        node: &Node,
        registration: &mut RegistrationChecks,
        interval_frames: Option<std::num::NonZeroU32>,
        has_button_lock: bool,
        has_movement_scale: bool,
        has_timed_graph_duration: bool,
        has_position_duration: bool,
        wave_bonus: &mut bool,
    ) -> Option<StateKind> {
        let site = self.site(id, node);
        if let Some(kind) = self.classify_state_stage_a(id, node, registration) {
            return kind;
        }
        if encounter_base_state_shape(node) {
            return Some(StateKind::Plain);
        }
        if let Some(kind) = self.classify_state_stage_b(
            id,
            key,
            node,
            registration,
            has_timed_graph_duration,
            has_position_duration,
            wave_bonus,
        ) {
            return kind;
        }
        if node.is_ai_weapon_fire() {
            return Some(StateKind::AiWeaponFire(None));
        }
        match node.class.as_str() {
            "STUStatescriptStateLogicalButton" => {
                return Some(StateKind::LogicalButton { down: false });
            }
            "STU_E4A30BCF" => return Some(StateKind::ButtonBlock(None)),
            _ => {}
        }
        if has_button_lock {
            return Some(StateKind::ButtonBlock(None));
        }
        if matches!(
            node.class.as_str(),
            "STUStatescriptStateStack" | "STU_A97E6999"
        ) || node.declares_stack_claim()
        {
            return Some(StateKind::Stack {
                top: false,
                under: false,
            });
        }
        match node.class.as_str() {
            "STUStatescriptStateAbility" => return Some(StateKind::Ability { flags: 0 }),
            "STU_316CFEF2" => return Some(StateKind::MovementMod),
            _ => {}
        }
        if has_movement_scale {
            return Some(StateKind::MovementMod);
        }
        if let Some(kind) = self.classify_state_stage_c(id, key, node, registration) {
            return kind;
        }
        if node.declares_observe_state() {
            return Some(StateKind::Observe {
                sampled_frame: self.machine.frame,
            });
        }
        if node.target_child_binding().is_some() {
            return Some(StateKind::TrackEntities {
                sampled_frame: self.machine.frame,
            });
        }
        if let Some(period_frames) = interval_frames {
            return Some(StateKind::Interval {
                period_frames,
                next_frame: self.machine.frame.checked_add(period_frames.get()),
            });
        }
        if node.class == "STU_582E0D5F" {
            return Some(StateKind::CameraOrbit(
                crate::script_init::CameraOrbitSettings::default(),
            ));
        }
        if let Some(kind) = self.classify_state_stage_d(key, node, registration) {
            return Some(kind);
        }
        if registration.allows_runtime_fallback() && node.is_state() {
            if let Some(kind) = classify_generic_player_state(node) {
                return Some(kind);
            }
        }
        if registration.allows_runtime_fallback() && node.declares_runtime_plain_state() {
            return Some(StateKind::Plain);
        }
        if !self.machine.strict {
            self.record_tolerated_unknown(site, Issue::UnsupportedState(node.class.clone()));
            return Some(StateKind::Plain);
        }
        self.report_diagnostic(
            site,
            Issue::UnsupportedState(node.class.clone()),
            registration.rejected(),
        );
        None
    }

    fn classify_state_stage_a(
        &mut self,
        id: u16,
        node: &Node,
        registration: &mut RegistrationChecks,
    ) -> Option<Option<StateKind>> {
        let kind = match node.class.as_str() {
            "STUStatescriptStateCreateEntity" => {
                // authored creation source is a body selector (resolves controller-to-body relation)
                let copy_spec = field(&node.fields, "m_AA26E7DD");
                if copy_spec.get("$").and_then(Json::as_str) == Some("STU_0AC15F78") {
                    if let Some(Value::Entity(target)) = self.evaluate(id, node, copy_spec, None) {
                        if crate::script_expr::valid_entity(target) {
                            let site = self.site(id, node);
                            if !self
                                .world
                                .spawns_ai_mut()
                                .is_some_and(|__w| __w.duplicate_target_entity(site, target))
                            {
                                self.report(
                                    site,
                                    Issue::UnsupportedField("duplicate target entity service"),
                                );
                            }
                        }
                    }
                }
                StateKind::Plain
            }
            "STU_49FE0019"
                if {
                    let __arg0 = self.site(id, node);
                    self.world
                        .movement()
                        .is_some_and(|__w| __w.has_rail_speed(__arg0))
                } =>
            {
                StateKind::RailDrive
            }
            // These client presentation states use the base state lifecycle on the server.
            "STUStatescriptState"
            | "STU_0C3A5D53"
            | "STU_B1FA9C2A"
            | "STU_63D801B1"
            | "STU_49FE0019"
            | "STU_9D7BF987"
            | "STU_B4CD94F4"
            | "STU_90C3BCEA"
            | "STUStatescriptStateDataFlowMapping"
            | "STU_E13B30A8"
            | "STUStatescriptStateUXPresenter" => StateKind::Plain,
            // Build 104319 resolves E9485CAF through the base State typeinfo:
            // registration 160, constructor AA826B0, vtable 8B6BC800.
            "STU_E9485CAF" => StateKind::Plain,
            "STU_58E77FC5"
                if registration.shape({
                    let mode = field(&node.fields, "m_4DA577AC");
                    node.remote == -1
                        && script_expr::native_shape(mode, "STUConfigVarInt", Some("m_value"))
                        && matches!(field(mode, "m_value").as_i64(), Some(0..=3))
                }) =>
            {
                // 90CA80/90CDE0 set and clear a local animation mode. The
                // owner's state stream carries activation with no payload.
                StateKind::Plain
            }
            "STU_ABEDF4B8"
                if registration.shape(is_empty_optional_plug(
                    field(&node.fields, "m_3DE788AE"),
                    "STU_774760EA",
                )) =>
            {
                // D3FAB0/D3FC40 retain and poll client resources. Without a
                // ready output, completing the request changes no graph state.
                StateKind::Plain
            }
            "STUStatescriptStateAnimatedCamera"
                if registration.shape(
                    node.is_state()
                        && !field(&node.fields, "m_678E6DC9").is_null()
                        && !field(&node.fields, "m_F8072B62").is_null(),
                ) =>
            {
                // Client-only animated camera presentation; server keeps the base lifecycle.
                StateKind::Plain
            }
            "STU_96333BBE" | "STU_E8D976BE" | "STU_06AB2ECE"
                if registration.shape(
                    {
                        let __arg0 = self.site(id, node);
                        self.world
                            .spatial()
                            .and_then(|__w| __w.spatial_binding_owner_available(__arg0))
                    } == Some(false),
                ) =>
            {
                // 911920, AE03F0 and 8E3B60 return before binding or
                // evaluating authored fields if 978A30 finds no auxiliary owner.
                StateKind::Plain
            }
            "STU_D040C3EF"
                if registration.shape(
                    is_self_target(node, "m_4A5CA514")
                        && self.world.spatial().and_then(|__w| {
                            __w.spatial_binding_owner_available(self.site(id, node))
                        }) == Some(false),
                ) =>
            {
                // 9AE1F0 returns when the auxiliary service is absent before
                // acquiring a binding. 9AB2D0 skips cleanup without a binding.
                StateKind::Plain
            }
            "STU_9028E035" | "STU_43994F1B" | "STU_93B8758C" | "STU_A875CA49"
                if registration.shape(registered_state(self.graph(id), node).is_some()) =>
            {
                StateKind::Registered { next: None }
            }
            "STU_33A46033" => {
                let site = self.site(id, node);
                if let Some(entry) = crate::script_init::shapes::registered_state_for_subject(
                    self.graph(id),
                    node,
                    self.world
                        .movement()
                        .is_some_and(|__w| __w.is_live_rigid_subject(site)),
                ) {
                    if entry.suppresses_model
                        && (self.machine.snapshot.instances[&id].is_server_only()
                            || !self
                                .world
                                .spawns_ai()
                                .is_some_and(|__w| __w.supports_static_model_protection(site)))
                    {
                        self.report(
                            site,
                            Issue::UnsupportedField("static model protection context"),
                        );
                        return Some(None);
                    }
                    StateKind::Registered { next: None }
                } else {
                    self.report(site, Issue::UnsupportedState(node.class.clone()));
                    return Some(None);
                }
            }
            "STU_9935FBC8"
                if registration.shape(registered_state(self.graph(id), node).is_some()) =>
            {
                StateKind::Registered { next: None }
            }
            "STU_9935FBC8"
                if node.is_state()
                    && !node.is_action()
                    && (!field(&node.fields, "m_A53161C8").is_null()
                        || !field(&node.fields, "m_AB37A892").is_null()) =>
            {
                // Presentation-only state with no server-side simulation effect.
                StateKind::Plain
            }
            // The authored zero-valued form inherits the base state reader.
            "STU_D9843704"
                if registration.shape(
                    node.is_networked() && node.remote == -1 && {
                        let value = field(&node.fields, "m_0B528B1E");
                        script_expr::native_shape(value, "STUConfigVarFloat", Some("m_value"))
                            && field(value, "m_value").as_f64() == Some(0.0)
                    },
                ) =>
            {
                StateKind::Plain
            }
            "STU_BD02E168"
                if registration.shape(is_client_subgraph_controller(self.graph(id), node)) =>
            {
                StateKind::Plain
            }
            // ForCodeSynced publishes to native game-code registration outside
            // the graph. Its VM plugs and empty wire payload use the base state.
            "STU_CD46AF93" | "STU_6A926B21"
                if registration.shape(
                    is_networked_for_code_synced(node) || {
                        let __arg0 = self.site(id, node);
                        self.world
                            .messaging()
                            .and_then(|__w| __w.for_code_transport(__arg0))
                    } == Some(false),
                ) =>
            {
                StateKind::ForCode
            }
            // Tips register their state key with native presentation code.
            // The graph still runs the base state's plugs and lifecycle.
            "STU_F5A99B2A"
                if registration.shape(
                    node.is_networked()
                        && field(&node.fields, "m_tips")
                            .as_array()
                            .is_some_and(|tips| {
                                !tips.is_empty()
                                    && tips
                                        .iter()
                                        .all(|tip| field(tip, "$").as_str() == Some("STUTip"))
                            }),
                ) =>
            {
                StateKind::Plain
            }
            // Base-lifecycle state carrying no additional server-side state payload.
            "STU_7B9E8909" => StateKind::Plain,
            _ => return None,
        };
        Some(Some(kind))
    }

    #[allow(clippy::too_many_arguments)]
    fn classify_state_stage_b(
        &mut self,
        id: u16,
        key: StateKey,
        node: &Node,
        registration: &mut RegistrationChecks,
        has_timed_graph_duration: bool,
        has_position_duration: bool,
        wave_bonus: &mut bool,
    ) -> Option<Option<StateKind>> {
        let kind = match node.class.as_str() {
            "STU_B5C87F3D" => {
                let site = self.site(id, node);
                if self
                    .world
                    .combat()
                    .and_then(|__w| __w.local_combat_context_available(site))
                    == Some(false)
                {
                    StateKind::Plain
                } else if node.is_state()
                    && self
                        .world
                        .combat()
                        .is_some_and(|__w| __w.can_break_breakables(site))
                {
                    StateKind::SpatialQuery
                } else {
                    self.report(site, Issue::UnsupportedState(node.class.clone()));
                    return Some(None);
                }
            }
            "STU_6CC90892" if is_self_target(node, "m_D7AC2990") && node.is_state() => {
                StateKind::SameTeamContact { registered: false }
            }
            "STUStatescriptStateCombatModFilter"
                if registration.shape(
                    asset_guid(field(&node.fields, "m_60703B1E")) == Some(0x0d80_0000_0000_0317)
                        && field(&node.fields, "m_41B10FF2").as_u64() == Some(0),
                ) =>
            {
                StateKind::OutgoingDamageFilter { registered: false }
            }
            "STU_40E05F6B" => {
                if let Some(cue) = self
                    .world
                    .presentation()
                    .and_then(|__w| __w.boss_intro_cue(node))
                {
                    StateKind::BossIntroVoice(cue)
                } else if self
                    .world
                    .presentation()
                    .is_some_and(|__w| __w.is_victory_voice(node))
                {
                    StateKind::VictoryVoice
                } else if let Some(cue) = self
                    .world
                    .presentation()
                    .and_then(|__w| __w.gate_voice_cue(node))
                {
                    StateKind::GateVoice(cue)
                } else {
                    StateKind::VoiceStimulus
                }
            }
            "STU_DC80F7E6"
                if registration.shape(
                    {
                        let __arg0 = self.site(id, node);
                        self.world
                            .presentation()
                            .and_then(|__w| __w.outline_context_available(__arg0))
                    } == Some(false),
                ) =>
            {
                StateKind::Plain
            }
            "STU_441B50E4"
                if registration.shape(is_self_stat_timer(node)) && {
                    let site = self.site(id, node);
                    let stats_available = if is_self_target(node, "m_targets") {
                        self.world
                            .presentation()
                            .and_then(|__w| __w.player_stats_available(site))
                    } else {
                        self.world
                            .presentation()
                            .and_then(|__w| __w.player_stats_service_available(site))
                    };
                    stats_available == Some(false)
                        || (stats_available == Some(true)
                            && self
                                .world
                                .presentation()
                                .is_some_and(|__w| __w.player_stats_sink_ready(site)))
                } =>
            {
                StateKind::Plain
            }
            "STU_97B1B3EC" if node.is_state() => StateKind::AiControlSetting,
            "STU_473549CA" | "STU_CF8C7CC5" => StateKind::AiControlOverride { record: None },
            "StateFacingClaim" if node.declares_facing_claim() => StateKind::AiFacing(None),
            "STU_FC16FF45" if node.is_state() => StateKind::AiFacing(None),
            "STU_B61E6681" | "STU_CFA338CB" | "STU_600E3C59" => {
                StateKind::AiBehavior { record: None }
            }
            "STU_E88BA88B"
                if {
                    let __arg0 = self.site(id, node);
                    self.world
                        .spawns_ai_mut()
                        .and_then(|__w| __w.selects_ai_behavior(__arg0))
                } == Some(true) =>
            {
                StateKind::Plain
            }
            "STU_066B4605" if self.has_no_ai_control_target(id, node) => StateKind::Plain,
            "STU_066B4605" => StateKind::AiWeaponOverride { record: None },
            "STUStatescriptStateHealthPool" => {
                if registration.shape(is_health_capacity_pool(node)) {
                    StateKind::HealthCapacity
                } else if is_base_health_pool(node) || named_temporary_pool(node, key.raw).is_some()
                {
                    StateKind::HealthPool { pool: None }
                } else if is_wave_health_pool(node) {
                    *wave_bonus = true;
                    StateKind::HealthPool { pool: None }
                } else {
                    return None;
                }
            }
            "STU_B7D2C9C0" => StateKind::DisplayName { binding: None },
            "STU_E56BA8D8" if registration.shape(node.is_networked() && node.remote == -1) => {
                StateKind::TargetTag {
                    effect: None,
                    target_generation: None,
                }
            }
            "STU_160F2578"
                if registration.shape(
                    static_target_operand(node).is_some()
                        || participant_filter(node).is_some()
                        || excluded_target_tags(node).is_some()
                        || required_target_operands(node).is_some(),
                ) =>
            {
                StateKind::Plain
            }
            "STU_1F5ED928" if registration.shape(has_position_duration) => StateKind::Plain,
            "STUStatescriptStateBooleanSwitch" => StateKind::BooleanSwitch(false),
            "STU_B591EBFE" => StateKind::DelayedSwitch {
                current: false,
                undecided: true,
            },
            "STU_DEBD057B" => StateKind::Switch { case: None },
            "STU_01178155" => StateKind::ActiveQuery,
            "STUStatescriptStateGamePadVibration" => StateKind::GamePadVibration,
            "STU_37D754C8" | "STUStatescriptStateSubScript" => StateKind::SubScript { child: None },
            "STUStatescriptStateGameMessageEntry"
                if node.game_message_id() == Some(crate::script_runtime::BOSS_PAUSE) =>
            {
                StateKind::BossPauseReceiver { receiving: false }
            }
            "STUStatescriptStateGameMessageEntry"
                if self
                    .world
                    .messaging()
                    .and_then(|__w| __w.persistent_message_policy(self.site(id, node)))
                    .is_some()
                    && crate::script_init::vm::message_state::receiver_shape(node) =>
            {
                StateKind::PersistentReceive { sender: 0 }
            }
            "STUStatescriptStateGameMessageEntry" => StateKind::MessageIdle,
            "STUStatescriptStateWait" if registration.shape(is_elapsed_wait(node)) => {
                StateKind::Wait
            }
            "STUStatescriptStateShockwave" => StateKind::Shockwave {
                managed: false,
                traveled: 0.0,
            },
            "STU_861D9015" => StateKind::SprayPlacement(None),
            "STU_4C96470A" => StateKind::PlacementSelector {
                confirmed: false,
                sampled: false,
            },
            "STU_4BBC5D09" => StateKind::StaticTrace {
                origin: [0.0; 3],
                direction: [0.0; 3],
                speed: 0.0,
                length: 0.0,
                distance: 0.0,
                category: 0,
                anchor: None,
                raw_hit: None,
                face: None,
                promoted: false,
                standing: None,
            },
            "STUStatescriptStateMoveTo" => StateKind::MoveTo { movement: None },
            "STU_194D744E"
                if field(&node.fields, "m_89AABA94").as_u64() == Some(0)
                    && field(&node.fields, "m_293715CB").is_null()
                    && {
                        let __arg0 = self.site(id, node);
                        self.world
                            .spawns_ai()
                            .and_then(|__w| __w.ai_walk_speed(__arg0))
                    }
                    .is_some() =>
            {
                StateKind::MoveTo { movement: None }
            }
            "STU_ECAEE401"
                if matches!(
                    self.evaluate(id, node, field(&node.fields, "m_6F4283C8"), None),
                    Some(Value::Integer(3))
                ) && [
                    "m_1B09389D",
                    "m_3D5F729C",
                    "m_80E8303C",
                    "m_881FC2B2",
                    "m_5D988756",
                ]
                .into_iter()
                .all(|plug| node.links(plug).next().is_none())
                    && {
                        let __arg0 = self.site(id, node);
                        self.world
                            .spawns_ai()
                            .and_then(|__w| __w.ai_walk_speed(__arg0))
                    }
                    .is_some() =>
            {
                // This navigation group has no result edges. Its owning graph
                // observes position and releases the movement child on exit.
                StateKind::Plain
            }
            "STU_54FEB21C"
                if registration
                    .shape(is_parent_owned_timed_graph(node) || has_timed_graph_duration)
                    || (node.is_state()
                        && !node.is_action()
                        && field(&node.fields, "m_ED97A97C").is_null()
                        && script_expr::dynamic(field(&node.fields, "m_C7A42E2A"))
                            .is_ok_and(|var| var.is_some())) =>
            {
                // This class uses the base lifecycle and wire state. The
                // duration shape arms a regular state-owned timer on entry.
                StateKind::Plain
            }
            "STUStatescriptStatePhysicsExplosion" => {
                let site = self.site(id, node);
                if node.is_state()
                    && self
                        .world
                        .movement()
                        .is_some_and(|__w| __w.can_simulate_physics_explosion(site))
                {
                    StateKind::PhysicsExplosion
                } else if registration.shape(is_static_map_explosion(self.graph(id), node, key.raw))
                {
                    if self
                        .world
                        .spatial()
                        .and_then(|__w| __w.has_dynamic_map_rigid_bodies(site))
                        != Some(false)
                    {
                        self.report(site, Issue::UnsupportedState(node.class.clone()));
                        return Some(None);
                    }
                    // No map body can receive the impulse. The ordinary lifecycle
                    // still drives authored transitions and boundary projection.
                    StateKind::Plain
                } else if node.is_state()
                    && !node.is_action()
                    && node.is_networked()
                    && !field(&node.fields, "m_direction").is_null()
                    && !field(&node.fields, "m_position").is_null()
                    && self
                        .world
                        .spatial()
                        .and_then(|__w| __w.has_dynamic_map_rigid_bodies(site))
                        == Some(false)
                {
                    // Status-script directional impact burst (e.g. `0D07[44]`):
                    // no dynamic map rigid body can receive the impulse.
                    StateKind::Plain
                } else {
                    return None;
                }
            }
            "STU_D74D4F47" => StateKind::WaitFrames { target: 0 },
            "STU_2F07848F"
                if registration.shape(is_cinematic_time_scale_envelope(
                    self.graph(id),
                    node,
                    key.raw,
                )) =>
            {
                StateKind::CinematicTimeScale { boundary_frame: 0 }
            }
            "STU_91EF24A9" => StateKind::AiCandidate { selected: false },
            _ => return None,
        };
        Some(Some(kind))
    }

    fn classify_state_stage_c(
        &mut self,
        id: u16,
        key: StateKey,
        node: &Node,
        registration: &mut RegistrationChecks,
    ) -> Option<Option<StateKind>> {
        let kind = match node.class.as_str() {
            "STU_9C9A422A" => StateKind::Defer,
            "STU_75D1C308" if node.is_networked() && node.is_state() => {
                // Retain the base lifecycle and the native linked wire record.
                StateKind::RollMovementParameter
            }
            "STU_3BC72DE1" if node.is_networked() && node.is_state() => {
                StateKind::RollMovementParameter
            }
            "STU_96F1DBCF" if registration.shape(is_owner_movement_sampler(node)) => {
                match self.state(key).map(|state| state.kind) {
                    Some(kind @ StateKind::MovementSample { .. }) => kind,
                    _ => StateKind::MovementSample {
                        flags: 0,
                        pose_frame: None,
                        sampled_at: None,
                    },
                }
            }
            "STUStatescriptStateAnim" => StateKind::Anim,
            "STU_B9898052" => {
                let count = match self.state(key).map(|state| state.kind) {
                    Some(StateKind::ClientPulse { count, .. }) => count,
                    _ => 0,
                };
                self.client_pulse(id, node, count)
            }
            "STUStatescriptStateTrackTargets" => {
                if registration.shape(node.view_track().is_some()) {
                    StateKind::ViewTargets {
                        next_sample: self.machine.frame,
                    }
                } else if registration.shape(
                    node.tagged_placement_radius().is_some()
                        || (node.radius_sight_profile().is_some()
                            && self.world.spatial().is_some_and(|__w| {
                                __w.has_profiled_radius_targets(self.site(key.instance, node))
                            }))
                        || (node.tracks_placed_actor_radius()
                            && self
                                .world
                                .spatial()
                                .and_then(|__w| {
                                    __w.placed_radius_sample(
                                        self.site(key.instance, node),
                                        self.machine.now_ms,
                                    )
                                })
                                .is_some()),
                ) {
                    StateKind::GenericTrackedTargets
                } else if registration.shape(
                    node.contact_volume_bindings().is_some()
                        || (!field(&node.fields, "m_1B89EA79").is_null()
                            && field(&node.fields, "m_8A2905A0").is_null()
                            && (field(&node.fields, "m_radius").is_null()
                                || (field(&node.fields, "m_filter").is_null()
                                    && field(&node.fields, "m_3D667CE3").is_null())
                                || (field(&node.fields, "m_05BE62DD").is_null()
                                    && field(&node.fields, "m_8DCA77B6").is_null()))),
                ) {
                    StateKind::EmptyTargets
                } else if registration.shape(
                    (field(&node.fields, "m_08285CD6")
                        .as_i64()
                        .is_some_and(|v| v != 0)
                        || !field(&node.fields, "m_8A2905A0").is_null())
                        && field(&node.fields, "m_762A56C0").is_null()
                        && field(&node.fields, "m_A30B383E").is_null()
                        && (!field(&node.fields, "m_8DCA77B6").is_null()
                            || !field(&node.fields, "m_05BE62DD").is_null())
                        && !field(&node.fields, "m_radius").is_null(),
                ) {
                    StateKind::TrackedTargets
                } else {
                    return None;
                }
            }
            "STU_691BFA55" | "STU_7CA2FBAF" => StateKind::Effect,
            "STU_23A00A53" => {
                if registration.shape(node.contact_effect_resource().is_some()) {
                    StateKind::ExplosionContact
                } else if node.is_state() {
                    // No contact effect resource authored; retain base state lifecycle.
                    StateKind::Plain
                } else {
                    return None;
                }
            }
            "STUStatescriptStateModifyHealth" => {
                if registration.shape(self.contact_damage_tracker(key, node).is_some()) {
                    StateKind::Plain
                } else if registration.shape(is_named_shield_decay(node, key.raw)) {
                    StateKind::NamedShieldDecay
                } else if registration.shape(is_self_shield_recharge(node, key.raw)) {
                    StateKind::ShieldRecharge
                } else if registration.shape(immediate_self_damage(node, key.raw).is_some()) {
                    StateKind::ModifyHealth
                } else if node.server_only
                    && field(&node.fields, "m_7B2B3F5C").as_u64() == Some(1)
                    && field(field(&node.fields, "m_modifyHealth"), "m_93CDFD2F").as_u64()
                        == Some(1)
                {
                    StateKind::SummonerBeamDamage
                } else if field(field(&node.fields, "m_modifyHealth"), "m_93CDFD2F").as_u64()
                    == Some(0)
                    && !field(field(&node.fields, "m_modifyHealth"), "m_amount").is_null()
                    && !field(field(&node.fields, "m_modifyHealth"), "m_loadout").is_null()
                    && field(field(&node.fields, "m_modifyHealth"), "m_instigator").is_null()
                    && !node.server_only
                    && field(&node.fields, "m_7B2B3F5C").as_u64() == Some(1)
                {
                    StateKind::GenericModifyHealth {
                        continuous: true,
                        on_enter: false,
                    }
                } else if node.is_state()
                    && !node.is_action()
                    && field(&node.fields, "m_DD792FF0").as_u64() == Some(3)
                    && field(field(&node.fields, "m_modifyHealth"), "m_amount").is_null()
                    && !field(field(&node.fields, "m_modifyHealth"), "m_knockbackRings").is_null()
                {
                    // Knockback-only contact state (e.g. Reinhardt Charge bumper `125[140]`).
                    StateKind::Plain
                } else if node.is_state()
                    && !node.is_action()
                    && field(&node.fields, "m_modifyHealth").is_null()
                {
                    StateKind::ModifyHealth
                } else {
                    return None;
                }
            }
            "STU_431F3FCC" => {
                if node.is_state()
                    && node
                        .field("m_A76A8CF6.m_A76A8CF6")
                        .and_then(asset_guid)
                        .is_some()
                {
                    StateKind::TargetAura { effect: 0 }
                } else {
                    return None;
                }
            }
            "STUStatescriptStateTrackRay" => {
                if registration.shape(node.tracks_ground_contact()) {
                    StateKind::GroundRay
                } else if node.is_state() {
                    StateKind::SummonerBeamRay
                } else {
                    return None;
                }
            }
            "STU_BA4C2296"
                if {
                    let __arg0 = self.site(id, node);
                    self.world
                        .presentation()
                        .and_then(|__w| __w.outline_context_available(__arg0))
                } == Some(false) =>
            {
                StateKind::Plain
            }
            "STU_E3CEF6B9" if registration.shape(is_literal_frame_wait(node)) => {
                StateKind::WaitFrames { target: 0 }
            }
            "STU_38EE1100"
                if self
                    .world
                    .messaging()
                    .is_some_and(|__w| __w.samples_room_publications())
                    && persistent_message(node).is_some() =>
            {
                StateKind::PersistentSend(
                    persistent_message(node).expect("checked persistent message"),
                )
            }
            "STU_38EE1100"
                if node.game_message_id().is_some_and(|topic| {
                    (self.graphs.is_projected_message_topic(topic)
                        && is_message_recipient_set(field(&node.fields, "m_target")))
                        || (node.is_networked()
                            && is_message_recipient_set(field(&node.fields, "m_target"))
                            && self.world.messaging().is_some_and(|__w| {
                                __w.accepts_client_self_message(self.site(id, node), topic)
                            }))
                }) =>
            {
                let site = self.site(id, node);
                let topic = node.game_message_id().unwrap_or(0);
                let explicit_projected = self.graphs.is_projected_message_topic(topic);
                let valid = script_expr::valid_entity(self.machine.snapshot.entity)
                    && !self.machine.snapshot.instances[&id].is_server_only()
                    && (is_projected_self_message(self.graph(id), node, key.raw)
                        || (!explicit_projected
                            && node.is_networked()
                            && node.is_state()
                            && is_message_recipient_set(field(&node.fields, "m_target"))
                            && node.valid_message_parameters(usize::MAX)));
                if !valid {
                    self.report(site, Issue::UnsupportedMessageRegistration);
                    return Some(None);
                }
                StateKind::ProjectedSelfSend
            }
            "STU_38EE1100"
                if self
                    .world
                    .messaging()
                    .and_then(|__w| __w.persistent_message_policy(self.site(id, node)))
                    .is_some()
                    && crate::script_init::vm::message_state::sender_shape(node) =>
            {
                StateKind::PersistentMessageSend
            }
            "STU_38EE1100" => {
                match sampled_room_publication(node, |topic| {
                    self.world
                        .messaging()
                        .is_some_and(|__w| __w.samples_synchronized_room_publication(topic))
                })
                .filter(|_| {
                    self.world
                        .messaging()
                        .is_some_and(|__w| __w.samples_room_publications())
                }) {
                    Some(topic) => StateKind::PersistentSend(topic),
                    None => persistent_message(node)
                        .map_or(StateKind::SendMessage, StateKind::PersistentSend),
                }
            }
            // The hook line's presentation attachment state (remote mirror;
            // the effect/hardpoint operands ride the ring): same no-server-
            // presentation behaviour as a plain cosmetic entity state, and
            // it carries no m_1DEF59FA operand, so begin links nothing.
            "STUStatescriptStateCosmeticEntity" | "STU_9932D728" => StateKind::CosmeticEntity,
            "STUStatescriptStateChaseVar" => StateKind::ChaseVar,
            "STU_77E13026"
                if !field(&node.fields, "m_0647CAD7").is_null()
                    && !field(&node.fields, "m_C41A9BE2").is_null() =>
            {
                StateKind::PhaseScriptList
            }
            "STU_77E13026"
                if registration.shape(
                    node.remote >= 0
                        && ["m_814F8EC3", "m_3DC6FAAA"].into_iter().all(|name| {
                            script_expr::lvalue(field(&node.fields, name))
                                .is_ok_and(|variable| variable.is_some())
                        }),
                ) =>
            {
                // Remote phase-script variable mirror; server drives base lifecycle only.
                StateKind::Plain
            }
            "STU_CB4905E9" if !field(&node.fields, "m_69F4B52C").is_null() => {
                StateKind::PhaseScript
            }
            "STU_4BD2E886" if !field(&node.fields, "m_45216F79").is_null() => {
                StateKind::PhaseTransition
            }
            "STU_2F4E2E3F" => StateKind::Watch,
            _ => return None,
        };
        Some(Some(kind))
    }

    fn classify_state_stage_d(
        &self,
        key: StateKey,
        node: &Node,
        _registration: &RegistrationChecks,
    ) -> Option<StateKind> {
        let kind = match node.class.as_str() {
            "STU_BA2FCDEB" if node.is_state() => StateKind::SpawnSearch,
            "STU_5E805B5A" if node.is_state() => StateKind::RecentInput,
            "STU_0A6BE10E" if living_body_array_shape(node) => StateKind::LivingBodyArray,
            "STU_0A6BE10E" if node.is_state() => StateKind::FilterArray,
            "STUStatescriptStateCombatModFilter" if node.is_state() && !node.is_action() => {
                StateKind::CombatModFilter { registered: false }
            }
            "STUStatescriptStateWeaponVolley" => StateKind::WeaponVolley {
                volleys: 1,
                offset_ms: 0,
                ammo0: 0,
                ammo_var: None,
            },
            "STUStatescriptStateTrackTargets"
                if node.is_state()
                    && !node.is_action()
                    && ((!field(&node.fields, "m_8DCA77B6").is_null()
                        && (field(&node.fields, "m_08285CD6").is_null()
                            || field(&node.fields, "m_08285CD6").as_i64() == Some(0)))
                        || (!field(&node.fields, "m_762A56C0").is_null()
                            && !field(&node.fields, "m_A30B383E").is_null())
                        || !field(&node.fields, "m_05BE62DD").is_null()
                        || !field(&node.fields, "m_A30B383E").is_null()
                        || !field(&node.fields, "m_1C2A9945").is_null()) =>
            {
                StateKind::GenericTrackedTargets
            }
            "STUStatescriptStateModifyHealth"
                if node.is_state()
                    && !node.is_action()
                    && self.contact_damage_tracker(key, node).is_none()
                    && (!is_self_target(node, "m_FA3ECC43")
                        || (node.server_only
                            && field(&node.fields, "m_7B2B3F5C").as_u64() == Some(1)
                            && field(field(&node.fields, "m_95F1FB0B"), "m_value").as_u64()
                                == Some(1)
                            && !script_expr::native_shape(
                                field(field(&node.fields, "m_modifyHealth"), "m_instigator"),
                                "STU_B5A0CAF0",
                                None,
                            )
                            && field(field(&node.fields, "m_modifyHealth"), "m_93CDFD2F")
                                .as_u64()
                                == Some(0))
                        || (field(&node.fields, "m_8B707686").as_u64() == Some(1)
                            && field(field(&node.fields, "m_modifyHealth"), "m_93CDFD2F")
                                .as_u64()
                                == Some(0))
                        || (field(&node.fields, "m_DD792FF0").as_u64() == Some(3)
                            && field(&node.fields, "m_8B707686").as_u64() == Some(1)
                            && field(field(&node.fields, "m_modifyHealth"), "m_93CDFD2F")
                                .as_u64()
                                == Some(1)
                            && script_expr::dynamic(field(
                                field(&node.fields, "m_modifyHealth"),
                                "m_instigator",
                            ))
                            .is_ok_and(|var| var.is_some()))
                        || (field(&node.fields, "m_DD792FF0").as_u64() == Some(3)
                            && field(&node.fields, "m_8B707686").as_u64() == Some(0)
                            && field(field(&node.fields, "m_95F1FB0B"), "$").as_str()
                                == Some("STU_919FD47C")
                            && field(field(&node.fields, "m_modifyHealth"), "m_93CDFD2F")
                                .as_u64()
                                == Some(0)
                            && !field(field(&node.fields, "m_modifyHealth"), "m_loadout")
                                .is_null()))
                    && ((field(&node.fields, "m_DD792FF0").as_u64() == Some(3)
                        && !field(field(&node.fields, "m_modifyHealth"), "m_amount")
                            .is_null())
                        || (!field(&node.fields, "m_FA3ECC43").is_null()
                            && !field(field(&node.fields, "m_modifyHealth"), "m_amount")
                                .is_null())) =>
            {
                let continuous = field(&node.fields, "m_7B2B3F5C").as_u64() == Some(1)
                    || crate::script_init::vm::effects::timed_health_spread(node);
                let on_enter = !continuous
                    && matches!(field(&node.fields, "m_DD792FF0").as_u64(), Some(1 | 3));
                StateKind::GenericModifyHealth {
                    continuous,
                    on_enter,
                }
            }
            _ => return None,
        };
        Some(kind)
    }
}

fn classify_generic_player_state(node: &Node) -> Option<StateKind> {
    let kind = match node.class.as_str() {
        "STUStatescriptStatePet" => StateKind::Pet { entity: None },
        "STUStatescriptStateCombatModFilter" => StateKind::CombatModFilter { registered: false },
        "STUStatescriptStateDeflectProjectiles" => StateKind::DeflectProjectiles {
            reflect: false,
            half_angle_deg: 0.0,
            range: 0.0,
            width: 0.0,
        },
        "STU_23A00A53"
            if node.contact_volume_bindings().is_none()
                && node.links("m_subgraphPlug").next().is_none() =>
        {
            StateKind::GenericContactSweep
        }
        "STU_431F3FCC" => StateKind::TargetAura { effect: 0 },
        "STU_CB4905E9" => StateKind::TargetSubScript { child: None },
        "STU_A9C4FF83" => StateKind::ConstantAccel,
        "STU_798B41F4" | "STU_92ED01D0" => StateKind::WallClimb,
        "STU_8B4B379C" => StateKind::Grapple,
        "STU_0A6BE10E" => StateKind::FilterArray,
        "STU_CF950CB5" => StateKind::RecallHistory,
        "STU_41B3FC2B" => StateKind::RecallRewind,
        "STU_C537444C" => StateKind::BallRoll { fireball: false },
        "STU_550D0C5C" | "STU_C18969E1" => StateKind::HitTracker { hit_count: 0 },
        "STUStatescriptStateRayCast" => StateKind::RayCast,
        "STU_D07EBF01" | "STU_72DDE005" | "STU_85124386" | "STU_61FE0F01" | "STU_5AFB02C7"
        | "STU_45D3C742" => StateKind::EntityAttach { target: 0 },
        "STU_E3C424E1" => StateKind::InputControlLock {
            blocks_input: false,
        },
        "STU_C1BA7545" => StateKind::FreeFlight,
        "STU_FBFF5DE7" => StateKind::WallCollisionDetector,
        "STU_C168636D" => StateKind::YawSteer(crate::script_init::YawSteerConfig {
            max_rate_deg: 0.0,
            accel_deg: 0.0,
            decel_deg: 0.0,
        }),
        "STU_54A1A6B6" => StateKind::ModelPoseRecord,
        "STU_4773DA56" => StateKind::ServerMotionDrive,
        "STU_4D076571" => StateKind::StatusVisualEffect,
        "STU_D1BF5FA6" => StateKind::ModifierScale,
        "STU_D09BD154" => StateKind::SubgraphLifecycle,
        "STU_EF4C12FB" => StateKind::DirectionalDash,
        "STU_1E356736" if crate::script_init::shapes::is_zero_motion_curve(node) => {
            StateKind::ZeroMotionCurve
        }
        "STU_6154B909" => StateKind::SurfaceTargetControl,
        "STU_1E356736" => StateKind::MotionCurveControl,
        "STU_43DB06B1" | "STU_41484EE1" | "STU_6C7C71D8" | "STU_C3CA88AA" => {
            StateKind::PlacementCast { valid: false }
        }
        "STU_746F8777" | "STUStatescriptStateBlinkEffect" => StateKind::TeleportEffect,
        "STU_FAC489FF" | "STU_57BDCAB6" => StateKind::ProximityTrigger { triggered: false },
        "STU_C5D842D8" => StateKind::CombatStatusMod,
        "STU_B63ECEB8" => StateKind::ContactEntityLink,
        "STU_75C1D62C" => StateKind::DynamicValueSync,
        "STU_12F037C4" | "STU_1B2CD7F2" | "STU_37072672" | "STU_63B7ADFD" | "STU_AB09B113"
        | "STU_BF916E6E" | "STU_C72FF969" => StateKind::SyncVars,
        "STU_250A27EF" | "STU_531AE5E5" | "STU_818FAE46" => {
            StateKind::TargetSubScript { child: None }
        }
        "STU_7E39EDFE" | "STU_A66E6E4B" => StateKind::LogicalButton { down: false },
        "STU_7CB2AE01" | "STU_913C09E4" | "STU_AEBCA9BA" | "STU_D74BF5C8" | "STU_EDA8D10B" => {
            StateKind::SpatialQuery
        }
        // 104319 base lifecycle state (`m_64C3E07E` entity ref; e.g. Brig G3812[59], Ana G5986[11], Tracer G26[56]).
        "STU_F08E1453" | "STU_87621906" => StateKind::Plain,
        // 104319 status/HUD presentation states:
        // - `STU_F4876F8D`: screen/color overlay (`m_1C413B73: [STU_8BD0ACB3]`, Junk Tire G563[99], Moira G4103[70,71], Reaper G68[51,53,55]).
        // - `STU_7D71FDF3`: target status marker (`m_BBBF2499: STU_0C963938`, Brig G3812[56]).
        // - `STU_757BBC46`: networked target status value (`m_40AF7E2D`, `m_target`, Brig G3812[64]).
        // - `STU_0DB9E66B`: target status timer/float (`m_43B917C6`, `m_CABF569E`, Ana G2975[5]).
        // - `STU_30667BB6`: countdown/status flag (`m_3016B9A1`, Hog G456[147,211]).
        // - `STU_94DAAA8C`: anim-curve status weight (`m_0CD88782: STUAnimCurve`, Ana Nade G5986[19]).
        "STU_F4876F8D" | "STU_7D71FDF3" | "STU_757BBC46" | "STU_0DB9E66B" | "STU_30667BB6"
        | "STU_94DAAA8C" => StateKind::StatusVisualEffect,
        // 104319 AI tactic configuration states carrying `m_A60150E2` (e.g. Sym/turret probe G6237).
        "STU_200B27C5" | "STU_55F72184" | "STU_632B74B9" | "STU_724DFBC6" | "STU_93088159"
        | "STU_AF1A4047" | "STU_B17E88C9" | "STU_D3CDCF04" | "STU_D52B9026" | "STU_E0D2F3AA"
        | "STU_E834E718" | "STU_F4BBA185" => StateKind::Plain,
        _ => return None,
    };
    Some(kind)
}
