//! Clean-room session protocol for Studworks.

mod codec;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use studworks_engine_core::{Entity, Transform, World};
use studworks_physics::PhysicsWorld;
use studworks_player_system::{Player, PlayerDirectory, PlayerError, PlayerId};

pub use codec::{encode, try_decode, CodecError, WireEnvelope};

pub const TICK_HZ: f32 = 20.0;
pub const INTEREST_RADIUS: f32 = 120.0;
pub const MAX_INPUTS_PER_SEC: u32 = 30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientMessage {
    Join {
        player_id: PlayerId,
        username: String,
    },
    RequestCharacter,
    Input {
        move_x: f32,
        move_z: f32,
        jump: bool,
    },
    Leave,
}

/// One character entry inside a late-join snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CharacterSnapshot {
    pub player_id: PlayerId,
    pub entity: Entity,
    pub transform: Transform,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    JoinAccepted {
        player_id: PlayerId,
    },
    JoinRejected {
        reason: JoinRejectReason,
    },
    /// Full character set for a late joiner (directed to that player only).
    WorldSnapshot {
        characters: Vec<CharacterSnapshot>,
    },
    CharacterSpawned {
        player_id: PlayerId,
        entity: Entity,
        transform: Transform,
    },
    CharacterDespawned {
        player_id: PlayerId,
        entity: Entity,
    },
    TransformUpdated {
        entity: Entity,
        transform: Transform,
    },
    PlayerLeft {
        player_id: PlayerId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JoinRejectReason {
    InvalidPlayerId,
    InvalidUsername,
    DuplicatePlayer,
}

impl From<PlayerError> for JoinRejectReason {
    fn from(value: PlayerError) -> Self {
        match value {
            PlayerError::InvalidId => JoinRejectReason::InvalidPlayerId,
            PlayerError::InvalidUsername => JoinRejectReason::InvalidUsername,
            PlayerError::DuplicatePlayer => JoinRejectReason::DuplicatePlayer,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct PlayerInput {
    move_x: f32,
    move_z: f32,
    jump: bool,
}

#[derive(Debug, Default)]
struct RateWindow {
    count: u32,
    elapsed: f32,
}

pub struct Session {
    world: World,
    players: PlayerDirectory,
    physics: PhysicsWorld,
    inputs: HashMap<PlayerId, PlayerInput>,
    rates: HashMap<PlayerId, RateWindow>,
    outbound: Vec<(Option<PlayerId>, ServerMessage)>,
    interest_radius: f32,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            world: World::new(),
            players: PlayerDirectory::new(),
            physics: PhysicsWorld::new(),
            inputs: HashMap::new(),
            rates: HashMap::new(),
            outbound: Vec::new(),
            interest_radius: INTEREST_RADIUS,
        }
    }
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn players(&self) -> &PlayerDirectory {
        &self.players
    }

    pub fn handle(&mut self, from: PlayerId, message: ClientMessage) {
        match message {
            ClientMessage::Join {
                player_id,
                username,
            } => self.handle_join(from, player_id, username),
            ClientMessage::RequestCharacter => self.handle_request_character(from),
            ClientMessage::Input {
                move_x,
                move_z,
                jump,
            } => self.handle_input(from, move_x, move_z, jump),
            ClientMessage::Leave => self.handle_leave(from),
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }

        for window in self.rates.values_mut() {
            window.elapsed += dt;
            if window.elapsed >= 1.0 {
                window.elapsed = 0.0;
                window.count = 0;
            }
        }

        let ids: Vec<PlayerId> = self.players.iter().map(|p| p.id()).collect();
        for player_id in &ids {
            let input = self.inputs.get(player_id).copied().unwrap_or_default();
            self.physics
                .set_character_input(*player_id, input.move_x, input.move_z, input.jump);
            if let Some(stored) = self.inputs.get_mut(player_id) {
                stored.jump = false;
            }
        }

        self.physics.step(dt);

        for player_id in ids {
            let Some(player) = self.players.get(player_id) else {
                continue;
            };
            let Some(entity) = player.character() else {
                continue;
            };
            let Some(next) = self.physics.character_transform(player_id) else {
                continue;
            };
            let prev = self.world.transform(entity).copied().unwrap_or_default();
            if next.position != prev.position && next.is_finite() {
                self.world.set_transform(entity, next);
                self.push_transform_interested(entity, next, player_id);
            }
        }
    }

    pub fn drain_outbound(&mut self) -> Vec<(Option<PlayerId>, ServerMessage)> {
        std::mem::take(&mut self.outbound)
    }

    fn push(&mut self, target: Option<PlayerId>, message: ServerMessage) {
        self.outbound.push((target, message));
    }

    /// Builds the current character set for a late joiner (excludes `except`).
    fn character_snapshot(&self, except: PlayerId) -> Vec<CharacterSnapshot> {
        self.players
            .iter()
            .filter_map(|p| {
                let player_id = p.id();
                if player_id == except {
                    return None;
                }
                let entity = p.character()?;
                let transform = self.world.transform(entity).copied()?;
                Some(CharacterSnapshot {
                    player_id,
                    entity,
                    transform,
                })
            })
            .collect()
    }

    fn push_transform_interested(&mut self, entity: Entity, transform: Transform, owner: PlayerId) {
        let origin = transform.position;
        let radius_sq = self.interest_radius * self.interest_radius;
        let msg = ServerMessage::TransformUpdated { entity, transform };

        self.push(Some(owner), msg.clone());

        let observers: Vec<(PlayerId, [f32; 3])> = self
            .players
            .iter()
            .filter_map(|p| {
                let id = p.id();
                if id == owner {
                    return None;
                }
                let entity = p.character()?;
                let pos = self.world.transform(entity)?.position;
                Some((id, pos))
            })
            .collect();

        for (observer, pos) in observers {
            let dx = pos[0] - origin[0];
            let dy = pos[1] - origin[1];
            let dz = pos[2] - origin[2];
            if dx * dx + dy * dy + dz * dz <= radius_sq {
                self.push(Some(observer), msg.clone());
            }
        }
    }

    fn handle_join(&mut self, from: PlayerId, player_id: PlayerId, username: String) {
        if from != player_id {
            self.push(
                Some(from),
                ServerMessage::JoinRejected {
                    reason: JoinRejectReason::InvalidPlayerId,
                },
            );
            return;
        }

        let player = match Player::new(player_id, username) {
            Ok(player) => player,
            Err(err) => {
                self.push(
                    Some(from),
                    ServerMessage::JoinRejected { reason: err.into() },
                );
                return;
            }
        };

        if let Err(err) = self.players.insert(player) {
            self.push(
                Some(from),
                ServerMessage::JoinRejected { reason: err.into() },
            );
            return;
        }

        self.inputs.insert(player_id, PlayerInput::default());
        self.rates.insert(player_id, RateWindow::default());
        self.push(Some(from), ServerMessage::JoinAccepted { player_id });

        // Late join: send every character already in the session.
        let characters = self.character_snapshot(player_id);
        if !characters.is_empty() {
            self.push(
                Some(from),
                ServerMessage::WorldSnapshot { characters },
            );
        }
    }

    fn handle_request_character(&mut self, from: PlayerId) {
        if let Ok(entity) = self.players.spawn_character(&mut self.world, from) {
            let transform = self.world.transform(entity).copied().unwrap_or_default();
            self.physics.spawn_character(from, &transform);
            if let Some(phys_t) = self.physics.character_transform(from) {
                self.world.set_transform(entity, phys_t);
            }
            let transform = self.world.transform(entity).copied().unwrap_or(transform);
            self.push(
                None,
                ServerMessage::CharacterSpawned {
                    player_id: from,
                    entity,
                    transform,
                },
            );
        }
    }

    fn handle_input(&mut self, from: PlayerId, move_x: f32, move_z: f32, jump: bool) {
        if self.players.get(from).is_none() {
            return;
        }
        if !move_x.is_finite() || !move_z.is_finite() {
            return;
        }

        let window = self.rates.entry(from).or_default();
        if window.count >= MAX_INPUTS_PER_SEC {
            return;
        }
        window.count += 1;

        self.inputs.insert(
            from,
            PlayerInput {
                move_x,
                move_z,
                jump,
            },
        );
    }

    fn handle_leave(&mut self, from: PlayerId) {
        if let Some(player) = self.players.get(from) {
            if let Some(entity) = player.character() {
                self.players.despawn_character(&mut self.world, from);
                self.physics.remove_character(from);
                self.push(
                    None,
                    ServerMessage::CharacterDespawned {
                        player_id: from,
                        entity,
                    },
                );
            }
        }

        self.inputs.remove(&from);
        self.rates.remove(&from);
        self.physics.remove_character(from);

        if self.players.remove(from).is_some() {
            self.push(None, ServerMessage::PlayerLeft { player_id: from });
        }
    }
}

#[derive(Debug, Default)]
pub struct ClientView {
    pub local_player: Option<PlayerId>,
    pub parts: HashMap<Entity, (String, Transform)>,
}

impl ClientView {
    pub fn apply(&mut self, message: &ServerMessage) {
        match message {
            ServerMessage::JoinAccepted { player_id } => {
                self.local_player = Some(*player_id);
            }
            ServerMessage::JoinRejected { .. } => {}
            ServerMessage::WorldSnapshot { characters } => {
                for entry in characters {
                    self.parts.insert(
                        entry.entity,
                        ("character".to_string(), entry.transform),
                    );
                }
            }
            ServerMessage::CharacterSpawned {
                entity, transform, ..
            } => {
                self.parts
                    .insert(*entity, ("character".to_string(), *transform));
            }
            ServerMessage::CharacterDespawned { entity, .. } => {
                self.parts.remove(entity);
            }
            ServerMessage::TransformUpdated { entity, transform } => {
                if let Some(entry) = self.parts.get_mut(entity) {
                    entry.1 = *transform;
                }
            }
            ServerMessage::PlayerLeft { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u64) -> PlayerId {
        PlayerId::new(value).unwrap()
    }

    #[test]
    fn late_joiner_receives_world_snapshot() {
        let mut session = Session::new();
        let first = id(1);
        let second = id(2);

        session.handle(
            first,
            ClientMessage::Join {
                player_id: first,
                username: "First".into(),
            },
        );
        session.handle(first, ClientMessage::RequestCharacter);
        let _ = session.drain_outbound();

        session.handle(
            second,
            ClientMessage::Join {
                player_id: second,
                username: "Second".into(),
            },
        );

        let mut snapshots = 0;
        let mut snapshot_chars = 0;
        for (target, msg) in session.drain_outbound() {
            if let ServerMessage::WorldSnapshot { characters } = msg {
                assert_eq!(target, Some(second));
                snapshots += 1;
                snapshot_chars = characters.len();
                assert_eq!(characters[0].player_id, first);
            }
        }
        assert_eq!(snapshots, 1);
        assert_eq!(snapshot_chars, 1);
    }

    #[test]
    fn empty_session_join_has_no_snapshot() {
        let mut session = Session::new();
        let first = id(9);
        session.handle(
            first,
            ClientMessage::Join {
                player_id: first,
                username: "OnlyOne".into(),
            },
        );
        let has_snapshot = session
            .drain_outbound()
            .into_iter()
            .any(|(_, msg)| matches!(msg, ServerMessage::WorldSnapshot { .. }));
        assert!(!has_snapshot);
    }
}
