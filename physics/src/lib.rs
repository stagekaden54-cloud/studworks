//! Server-side physics for Studworks (Rapier3D).

use std::collections::HashMap;

use rapier3d::prelude::*;
use studworks_engine_core::Transform;
use studworks_player_system::PlayerId;

pub const WALK_SPEED: f32 = 16.0;
pub const JUMP_SPEED: f32 = 8.5;
pub const GRAVITY_Y: f32 = -24.0;

struct CharacterBody {
    body: RigidBodyHandle,
    _collider: ColliderHandle,
}

pub struct PhysicsWorld {
    gravity: Vector<f32>,
    integration_parameters: IntegrationParameters,
    physics_pipeline: PhysicsPipeline,
    island_manager: IslandManager,
    broad_phase: DefaultBroadPhase,
    narrow_phase: NarrowPhase,
    rigid_body_set: RigidBodySet,
    collider_set: ColliderSet,
    impulse_joint_set: ImpulseJointSet,
    multibody_joint_set: MultibodyJointSet,
    ccd_solver: CCDSolver,
    characters: HashMap<PlayerId, CharacterBody>,
    query_pipeline: QueryPipeline,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl PhysicsWorld {
    pub fn new() -> Self {
        let mut world = Self {
            gravity: vector![0.0, GRAVITY_Y, 0.0],
            integration_parameters: IntegrationParameters::default(),
            physics_pipeline: PhysicsPipeline::new(),
            island_manager: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            rigid_body_set: RigidBodySet::new(),
            collider_set: ColliderSet::new(),
            impulse_joint_set: ImpulseJointSet::new(),
            multibody_joint_set: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            characters: HashMap::new(),
            query_pipeline: QueryPipeline::new(),
        };
        world.spawn_ground();
        world
    }

    fn spawn_ground(&mut self) {
        let body = RigidBodyBuilder::fixed()
            .translation(vector![0.0, -0.5, 0.0])
            .build();
        let handle = self.rigid_body_set.insert(body);
        let collider = ColliderBuilder::cuboid(200.0, 0.5, 200.0)
            .friction(0.9)
            .build();
        self.collider_set
            .insert_with_parent(collider, handle, &mut self.rigid_body_set);
    }

    pub fn spawn_character(&mut self, player: PlayerId, transform: &Transform) {
        self.remove_character(player);

        let pos = transform.position;
        let y = if pos[1] < 1.0 { 2.0 } else { pos[1] };

        let body = RigidBodyBuilder::dynamic()
            .translation(vector![pos[0], y, pos[2]])
            .lock_rotations()
            .build();
        let body_handle = self.rigid_body_set.insert(body);
        let collider = ColliderBuilder::capsule_y(0.5, 0.35).friction(0.8).build();
        let coll_handle =
            self.collider_set
                .insert_with_parent(collider, body_handle, &mut self.rigid_body_set);

        self.characters.insert(
            player,
            CharacterBody {
                body: body_handle,
                _collider: coll_handle,
            },
        );
    }

    pub fn remove_character(&mut self, player: PlayerId) {
        if let Some(ch) = self.characters.remove(&player) {
            self.rigid_body_set.remove(
                ch.body,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                true,
            );
        }
    }

    pub fn set_character_input(&mut self, player: PlayerId, move_x: f32, move_z: f32, jump: bool) {
        let Some(ch) = self.characters.get(&player) else {
            return;
        };
        let body_handle = ch.body;

        let mut mx = move_x.clamp(-1.0, 1.0);
        let mut mz = move_z.clamp(-1.0, 1.0);
        let len = (mx * mx + mz * mz).sqrt();
        if len > 1.0 {
            mx /= len;
            mz /= len;
        }

        let grounded = self.is_grounded(body_handle);

        let Some(body) = self.rigid_body_set.get_mut(body_handle) else {
            return;
        };

        let mut vel = *body.linvel();
        vel.x = mx * WALK_SPEED;
        vel.z = mz * WALK_SPEED;
        if jump && grounded {
            vel.y = JUMP_SPEED;
        }
        body.set_linvel(vel, true);
    }

    fn is_grounded(&self, body: RigidBodyHandle) -> bool {
        let Some(rb) = self.rigid_body_set.get(body) else {
            return false;
        };
        let origin = rb.translation();
        let ray = Ray::new(
            point![origin.x, origin.y, origin.z],
            vector![0.0, -1.0, 0.0],
        );
        let filter = QueryFilter::default().exclude_rigid_body(body);
        if let Some((_, toi)) = self.query_pipeline.cast_ray(
            &self.rigid_body_set,
            &self.collider_set,
            &ray,
            1.1,
            true,
            filter,
        ) {
            toi < 1.05
        } else {
            rb.linvel().y.abs() < 0.5 && origin.y < 1.2
        }
    }

    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.integration_parameters.dt = dt;

        self.physics_pipeline.step(
            &self.gravity,
            &self.integration_parameters,
            &mut self.island_manager,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.rigid_body_set,
            &mut self.collider_set,
            &mut self.impulse_joint_set,
            &mut self.multibody_joint_set,
            &mut self.ccd_solver,
            Some(&mut self.query_pipeline),
            &(),
            &(),
        );
    }

    pub fn character_transform(&self, player: PlayerId) -> Option<Transform> {
        let ch = self.characters.get(&player)?;
        let body = self.rigid_body_set.get(ch.body)?;
        let t = body.translation();
        Some(Transform::new([t.x, t.y, t.z], [0.0; 3], [1.0; 3]))
    }

    pub fn character_count(&self) -> usize {
        self.characters.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_falls_onto_ground() {
        let mut phys = PhysicsWorld::new();
        let id = PlayerId::new(1).unwrap();
        phys.spawn_character(id, &Transform::new([0.0, 5.0, 0.0], [0.0; 3], [1.0; 3]));

        for _ in 0..120 {
            phys.step(1.0 / 30.0);
        }

        let t = phys.character_transform(id).unwrap();
        assert!(
            t.position[1] < 2.5,
            "should settle near ground, got {}",
            t.position[1]
        );
        assert!(t.position[1] > 0.2, "should not sink through ground");
    }

    #[test]
    fn walk_input_moves_horizontally() {
        let mut phys = PhysicsWorld::new();
        let id = PlayerId::new(2).unwrap();
        phys.spawn_character(id, &Transform::new([0.0, 2.0, 0.0], [0.0; 3], [1.0; 3]));

        for _ in 0..30 {
            phys.set_character_input(id, 1.0, 0.0, false);
            phys.step(1.0 / 20.0);
        }

        let t = phys.character_transform(id).unwrap();
        assert!(t.position[0] > 0.5, "should walk +X, got {}", t.position[0]);
    }
}
