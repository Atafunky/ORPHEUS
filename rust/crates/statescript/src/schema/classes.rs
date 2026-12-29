//! Semantic names for reverse-engineered `STU_XXXXXXXX` class identifiers.
//!
//! Grouped by domain: weapons/projectiles, deployables/combat, native queries/VM,
//! and presentation/mode/scene/wire.

// --- Weapons, projectiles & hitscan ---

/// Ring-distributed pellet launch configuration (`m_launch`).
pub const LAUNCH_RING_PATTERN: &str = "STU_613BDDB0";
/// Random-cone fan spread launch configuration (shotguns / scatter hitscan).
pub const LAUNCH_FAN_SPREAD: &str = "STU_1145C42E";
/// Direct single-projectile launch configuration.
pub const LAUNCH_DIRECT_PROJECTILE: &str = "STU_239B571E";
/// Terrain/actor rebound coefficient block on a volley config.
pub const PROJECTILE_TERRAIN_REBOUND: &str = "STU_3FE1A93B";
/// Volley impact-spawn payload (entity definition + optional on-spawn script).
pub const VOLLEY_IMPACT_SPAWN: &str = "STU_78BF9026";
/// Entity definition asset wrapper inside a volley spawn payload.
pub const VOLLEY_ENTITY_DEF_WRAPPER: &str = "STU_8556841E";
/// Projectile natural-expiry secondary volley transition (build 104319 profile).
pub const VOLLEY_EXPIRY_TRANSITION: &str = "STU_DB5FDC79";
/// Projectile / volley state node checked for charge receiver links.
pub const CHARGE_VOLLEY_STATE: &str = "STU_37D754C8";

// --- Deployables, mines, targeting & combat ---

/// Impact-spawn descriptor referencing deployed entity definition and script.
pub const IMPACT_SPAWN_DESCRIPTOR: &str = "STU_105E1BCC";
/// Emptiness / predicate condition wrapper gating a target variable.
pub const CONDITION_PREDICATE_WRAPPER: &str = "STU_3387AB5D";
/// Actor-attached or placed-device health/target descriptor.
pub const DEPLOYABLE_HEALTH_DESC: &str = "STU_919FD47C";
/// Proximity / trigger scan state for deployed devices.
pub const PROXIMITY_TRIGGER_STATE: &str = "STU_431F3FCC";
/// View-targeting candidate cone/range query config.
pub const VIEW_TARGET_QUERY: &str = "STU_153DF0E5";
/// View-targeting LOS/filter config wrapper.
pub const VIEW_TARGET_FILTER: &str = "STU_2399BBA2";
/// View-targeting distance/angle weight config.
pub const VIEW_TARGET_WEIGHT: &str = "STU_2FD4C482";
/// View-targeting secondary occlusion/priority rule.
pub const VIEW_TARGET_RULE: &str = "STU_AD7331B0";
/// Movement modifier state (including `server_only` dash/drive modifiers).
pub const MOVEMENT_MODIFIER_STATE: &str = "STU_316CFEF2";
/// Duplicate / echo copy hero-selection state descriptor.
pub const DUPLICATE_TARGET_STATE: &str = "STU_32E6E4D8";
/// Duplicate / echo copy lifecycle/revert state descriptor.
pub const DUPLICATE_LIFECYCLE_STATE: &str = "STU_7D7D2470";
/// Player projectile owner-filter / hit-check node.
pub const PLAYER_PROJECTILE_CHECK: &str = "STU_357DABBB";
/// Owner-wire deployable creation/tracking binding node.
pub const OWNER_WIRE_BINDING: &str = "STU_582E0D5F";
/// Owner-wire deployable state descriptor node.
pub const OWNER_WIRE_DESCRIPTOR: &str = "STU_F6AAC17F";
/// Pet model attachment transform/parent bone config.
pub const PET_MODEL_ATTACHMENT: &str = "STU_72DDE005";
/// Emplaced sentry turret targeting/firing state node.
pub const SENTRY_TURRET_STATE: &str = "STU_CDB8DEF3";
/// Array / list entity filter wrapper used in proximity & targeting queries.
pub const TARGET_ARRAY_FILTER: &str = "STU_B5A0CAF0";
/// Tagged entity / placement metadata query config.
pub const ENTITY_TAG_METADATA: &str = "STU_A3DEF368";
/// ConfigVar holding an entity reference (voice / projectile / owner queries).
pub const CONFIG_VAR_ENTITY_REF: &str = "STU_06610EBC";
/// ConfigVar asset/tag literal wrapper used in voice/projectile/NPC queries.
pub const CONFIG_VAR_ASSET_TAG: &str = "STU_AC829876";

// --- Native STU expressions & room_script_world queries ---

/// Native float lookup wrapper (`m_DBF61E9A` -> tuning GUID).
pub const NATIVE_TUNING_LOOKUP: &str = "STU_082FA44E";
/// Inner GUID literal payload for `NATIVE_TUNING_LOOKUP`.
pub const NATIVE_TUNING_GUID: &str = "STU_D9BDAA46";
/// Native query returning the current game mode / room entity.
pub const NATIVE_MODE_ENTITY: &str = "STU_9622CAD6";
/// Native query returning entity position / transform vector.
pub const NATIVE_ENTITY_POSITION: &str = "STU_021D01CD";
/// Native query returning NPC target / aim entity.
pub const NATIVE_NPC_TARGET: &str = "STU_0340A42A";
/// Native query inspecting practice/owner entity state.
pub const NATIVE_ENTITY_STATE_QUERY: &str = "STU_1FF67CA6";
/// Native query returning entity facing / forward vector.
pub const NATIVE_ENTITY_FACING: &str = "STU_24087C9E";
/// Native query returning player hero/role metadata.
pub const NATIVE_PLAYER_METADATA: &str = "STU_295D117D";
/// Native query returning owner ability cooldown/charge state.
pub const NATIVE_ABILITY_STATE: &str = "STU_310D6529";
/// Native query returning actor team / relation.
pub const NATIVE_ENTITY_TEAM: &str = "STU_37F20D24";
/// Native query returning NPC navigation / pathfinding target.
pub const NATIVE_NPC_NAV_QUERY: &str = "STU_4049CF77";
/// Native query returning actor alive/active status.
pub const NATIVE_ACTOR_STATUS: &str = "STU_4A101787";
/// Native query returning owner ability weapon/slot state.
pub const NATIVE_ABILITY_SLOT: &str = "STU_4C96470A";
/// Native query returning actor velocity / speed metric.
pub const NATIVE_ACTOR_VELOCITY: &str = "STU_65ABFCCC";
/// Native query returning distance / range between entities.
pub const NATIVE_ENTITY_DISTANCE: &str = "STU_66F3B89E";
/// Native query returning encounter / wave actor metadata.
pub const NATIVE_ENCOUNTER_QUERY: &str = "STU_7BD2CA19";
/// Native query returning actor eye / hardpoint position.
pub const NATIVE_HARDPOINT_QUERY: &str = "STU_967463AB";
/// Native query returning room/map anchor or objective transform.
pub const NATIVE_ANCHOR_QUERY: &str = "STU_A77AC2AC";
/// Native query checking ability/entity creation capability.
pub const NATIVE_ENTITY_CAPABILITY: &str = "STU_B182C5C9";
/// Native expression wrapper for charge/effect parameter tuples.
pub const NATIVE_CHARGE_EFFECT_PARAMS: &str = "STU_B3E67A36";
/// Native query returning owner ability target/landing point.
pub const NATIVE_ABILITY_LANDING: &str = "STU_D3685C04";
/// Native query returning player match / lobby flag.
pub const NATIVE_MATCH_FLAG: &str = "STU_D3EB8D87";
/// Native query returning player spawn / room membership status.
pub const NATIVE_ROOM_MEMBERSHIP: &str = "STU_DAAE1875";
/// Native query returning actor health / pool ratio.
pub const NATIVE_ACTOR_HEALTH_RATIO: &str = "STU_DB742151";
/// Native query returning player equipped cosmetic/skin reference.
pub const NATIVE_EQUIPPED_COSMETIC: &str = "STU_E72F6348";
/// Native query returning player on-fire / score metric.
pub const NATIVE_ON_FIRE_METRIC: &str = "STU_EB216A0B";
/// Native query returning actor grounding / contact state.
pub const NATIVE_ACTOR_GROUNDED: &str = "STU_ED45C5E8";
/// Native query returning owner ability secondary target.
pub const NATIVE_ABILITY_TARGET: &str = "STU_ED807E07";
/// Native query returning actor capsule / volume bounds.
pub const NATIVE_ACTOR_BOUNDS: &str = "STU_EE66D6C3";
/// Native query returning owner ability resource/ammo state.
pub const NATIVE_ABILITY_RESOURCE: &str = "STU_F4C77F4A";
/// Native query returning actor yaw / pitch angles.
pub const NATIVE_ACTOR_ANGLES: &str = "STU_FC99C77E";

// --- Presentation, PvP mode, scene assets, voice & snapshot wire ---

/// Cart / payload progress tracking node.
pub const CART_TRACKING_STATE: &str = "STU_0A6BE10E";
/// Game controller root mode configuration node.
pub const GAME_CONTROLLER_MODE_CONFIG: &str = "STU_0E913A0B";
/// Route gate effect / visual toggle state node.
pub const ROUTE_GATE_EFFECT_STATE: &str = "STU_0F647E55";
/// Objective / cart HUD text/heading binding state node.
pub const OBJECTIVE_HEADING_STATE: &str = "STU_100EF8C2";
/// Wire snapshot arming / deploy readiness state node.
pub const SNAPSHOT_ARMING_STATE: &str = "STU_12F5D52D";
/// Wire snapshot entity projection node.
pub const SNAPSHOT_PROJECTION_STATE: &str = "STU_1470EF32";
/// Objective registration body phase state node.
pub const OBJECTIVE_BODY_PHASE: &str = "STU_1D719351";
/// Control HUD phase transition state node.
pub const CONTROL_HUD_PHASE: &str = "STU_2F07848F";
/// Objective respawn candidate selector state node.
pub const RESPAWN_CANDIDATE_SELECTOR: &str = "STU_2F4E2E3F";
/// Model attachment / presenter visibility binding node.
pub const PRESENTER_MODEL_ATTACHMENT: &str = "STU_33A46033";
/// Generic graph state node carrying synced presenter/mode bindings.
pub const PRESENTER_BINDING_STATE: &str = "STU_38EE1100";
/// Cart / payload drive & push-block physics state node.
pub const CART_DRIVE_STATE: &str = "STU_49FE0019";
/// Presentation binding animation/clip descriptor node.
pub const PRESENTATION_CLIP_STATE: &str = "STU_4BD2E886";
/// Practice Range target console/pedestal interaction node.
pub const PRACTICE_CONSOLE_STATE: &str = "STU_550D0C5C";
/// Message / topic listener & event dispatch state node.
pub const MESSAGE_DISPATCH_STATE: &str = "STU_57692020";
/// PvE encounter director host state node.
pub const PVE_ENCOUNTER_STATE: &str = "STU_5D1A2B26";
/// Presenter / route-gate visibility effect node.
pub const PRESENTER_EFFECT_STATE: &str = "STU_691BFA55";
/// Objective HUD / goal progress value binding node.
pub const OBJECTIVE_GOAL_BINDING: &str = "STU_6A926B21";
/// Wire snapshot replicated state-variable group node.
pub const SNAPSHOT_VAR_GROUP: &str = "STU_77E13026";
/// Practice Range target picker UI binding node.
pub const PRACTICE_PICKER_STATE: &str = "STU_8985E00A";
/// PvE encounter wave trigger / spawn node.
pub const PVE_WAVE_TRIGGER: &str = "STU_9028E035";
/// Shared map/mode/practice asset descriptor wrapper.
pub const MODE_ASSET_DESCRIPTOR: &str = "STU_9D7BF987";
/// Route gate door open/close animation state node.
pub const ROUTE_GATE_DOOR_STATE: &str = "STU_B1FA9C2A";
/// Presentation binding scoreboard / summary attachment node.
pub const PRESENTATION_SUMMARY_STATE: &str = "STU_B49F8723";
/// Opening guidance / countdown presenter state node.
pub const OPENING_GUIDANCE_STATE: &str = "STU_B9898052";
/// Presentation binding audio/music trigger state node.
pub const PRESENTATION_AUDIO_STATE: &str = "STU_BCD1C634";
/// Shared mode/practice objective overlay node.
pub const OBJECTIVE_OVERLAY_STATE: &str = "STU_BD02E168";
/// Presentation binding secondary HUD attachment node.
pub const PRESENTATION_HUD_ATTACHMENT: &str = "STU_BD6CC023";
/// Cart dwell / handoff feedback state node.
pub const CART_DWELL_FEEDBACK: &str = "STU_C43F9944";
/// Wire snapshot state projection helper node.
pub const SNAPSHOT_PROJECTION_HELPER: &str = "STU_CBE8BDAA";
/// Control mode room/stage appearance provider node.
pub const CONTROL_APPEARANCE_PROVIDER: &str = "STU_CD46AF93";
/// Sound/effect/music callout action node.
pub const SOUND_EFFECT_CALLOUT: &str = "STU_DEBD057B";
/// Control mode stage selector state node.
pub const CONTROL_STAGE_SELECTOR: &str = "STU_E0A69706";
/// PvE encounter voice/cleanup host node.
pub const PVE_CLEANUP_STATE: &str = "STU_EE3B5B63";

// --- Additional combat, projectile, status, voice & player lifecycle classes ---

/// Player ability modifier / status graph class (`STU_1E356736`).
pub const PLAYER_MODIFIER_STATE_A: &str = "STU_1E356736";
/// Projectile terrain-collision radius config wrapper (`STU_20C861FB`).
pub const PROJECTILE_TERRAIN_RADIUS_CFG: &str = "STU_20C861FB";
/// Player lifecycle secondary aura/state marker (`STU_28839E23`).
pub const PLAYER_LIFECYCLE_STATE_MARKER: &str = "STU_28839E23";
/// Status script bone-attachment source expression (`STU_2B2E2F6D`).
pub const STATUS_ATTACH_SOURCE_EXPR: &str = "STU_2B2E2F6D";
/// Scene asset voice stimulus action node (`STU_353AF1A9`).
pub const SCENE_VOICE_STIMULUS_NODE: &str = "STU_353AF1A9";
/// Control HUD selection variable operand wrapper (`STU_3832D36C`).
pub const CONTROL_HUD_VAR_OPERAND: &str = "STU_3832D36C";
/// Room membership transition relay node (`STU_42578342`).
pub const MEMBERSHIP_TRANSITION_NODE: &str = "STU_42578342";
/// Player ability modifier / status graph class (`STU_4773DA56`).
pub const PLAYER_MODIFIER_STATE_B: &str = "STU_4773DA56";
/// Prepared scene asset entity filter class (`STU_4867E869`).
pub const SCENE_PREPARED_MARKER_CLASS: &str = "STU_4867E869";
/// Player ability modifier / status graph class (`STU_54A1A6B6`).
pub const PLAYER_MODIFIER_STATE_C: &str = "STU_54A1A6B6";
/// Player ability modifier / status graph class (`STU_6154B909`).
pub const PLAYER_MODIFIER_STATE_D: &str = "STU_6154B909";
/// Player ability modifier / status graph class (`STU_746F8777`).
pub const PLAYER_MODIFIER_STATE_E: &str = "STU_746F8777";
/// Projectile motion constant-velocity config (`STU_7A5DFFF8`).
pub const PROJECTILE_MOTION_CONSTANT: &str = "STU_7A5DFFF8";
/// Control HUD branch state class (`STU_94E489DB`).
pub const CONTROL_HUD_BRANCH_STATE: &str = "STU_94E489DB";
/// Projectile controller modifier state (`STU_96DB5529`).
pub const PROJECTILE_CTRL_MODIFIER_STATE: &str = "STU_96DB5529";
/// Health modifier condition class A (`STU_9AF0FA80`).
pub const HEALTH_MODIFIER_COND_A: &str = "STU_9AF0FA80";
/// Status script entity target argument wrapper (`STU_A58C1E63`).
pub const STATUS_ENTITY_ARG_WRAPPER: &str = "STU_A58C1E63";
/// Deployable / status server-side gate state (`STU_BB4AC733`).
pub const DEPLOYABLE_SERVER_GATE_STATE: &str = "STU_BB4AC733";
/// Player shot/lifecycle ability state (`STU_CA861E44`).
pub const PLAYER_ABILITY_TRIGGER_STATE: &str = "STU_CA861E44";
/// Enemy AI ability activation state (`STU_D3CDCF04`).
pub const ENEMY_ABILITY_ACTIVATION_STATE: &str = "STU_D3CDCF04";
/// Health modifier condition class B (`STU_D8CC6B10`).
pub const HEALTH_MODIFIER_COND_B: &str = "STU_D8CC6B10";
/// Projectile motion gravity/acceleration config (`STU_E1A5B579`).
pub const PROJECTILE_MOTION_GRAVITY: &str = "STU_E1A5B579";
/// Knockback / impulse modifier state (`STU_ED2B22BD`).
pub const MODIFY_KNOCKBACK_STATE: &str = "STU_ED2B22BD";
/// Player ability modifier / status graph class (`STU_EF4C12FB`).
pub const PLAYER_MODIFIER_STATE_F: &str = "STU_EF4C12FB";
/// Deployable spawning marker class (`STU_FBBC6291`).
pub const DEPLOYABLE_SPAWN_MARKER: &str = "STU_FBBC6291";
/// Player ability modifier / status graph class (`STU_FBFF5DE7`).
pub const PLAYER_MODIFIER_STATE_G: &str = "STU_FBFF5DE7";
/// Unsupported / special health modifier marker (`STU_FF3471E9`).
pub const SPECIAL_HEALTH_MODIFIER_STATE: &str = "STU_FF3471E9";
