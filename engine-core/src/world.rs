use serde::{Deserialize, Serialize};

use crate::{Part, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Entity {
    index: u32,
    generation: u32,
}

impl Entity {
    pub const fn index(self) -> u32 {
        self.index
    }

    pub const fn generation(self) -> u32 {
        self.generation
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldError {
    EntityCapacityExceeded,
}

#[derive(Debug, Default)]
struct Slot {
    generation: u32,
    part: Option<Part>,
    transform: Transform,
}

#[derive(Debug, Default)]
pub struct World {
    slots: Vec<Slot>,
    free_slots: Vec<u32>,
    part_count: usize,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spawn_part(&mut self, part: Part, transform: Transform) -> Result<Entity, WorldError> {
        if let Some(index) = self.free_slots.pop() {
            let slot = &mut self.slots[index as usize];
            debug_assert!(slot.part.is_none());
            slot.part = Some(part);
            slot.transform = transform;
            self.part_count += 1;
            return Ok(Entity {
                index,
                generation: slot.generation,
            });
        }

        let index =
            u32::try_from(self.slots.len()).map_err(|_| WorldError::EntityCapacityExceeded)?;

        self.slots.push(Slot {
            generation: 0,
            part: Some(part),
            transform,
        });
        self.part_count += 1;

        Ok(Entity {
            index,
            generation: 0,
        })
    }

    pub fn despawn(&mut self, entity: Entity) -> bool {
        let Some(slot) = self.slots.get_mut(entity.index as usize) else {
            return false;
        };

        if slot.generation != entity.generation || slot.part.is_none() {
            return false;
        }

        slot.part = None;
        slot.transform = Transform::default();
        self.part_count -= 1;

        if slot.generation < u32::MAX {
            slot.generation += 1;
            self.free_slots.push(entity.index);
        }

        true
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.slot(entity).is_some_and(|slot| slot.part.is_some())
    }

    pub fn part(&self, entity: Entity) -> Option<&Part> {
        self.slot(entity)?.part.as_ref()
    }

    pub fn part_mut(&mut self, entity: Entity) -> Option<&mut Part> {
        let slot = self.slot_mut(entity)?;
        slot.part.as_mut()
    }

    pub fn transform(&self, entity: Entity) -> Option<&Transform> {
        let slot = self.slot(entity)?;
        slot.part.as_ref()?;
        Some(&slot.transform)
    }

    pub fn set_transform(&mut self, entity: Entity, transform: Transform) -> bool {
        let Some(slot) = self.slot_mut(entity) else {
            return false;
        };

        if slot.part.is_none() {
            return false;
        }

        slot.transform = transform;
        true
    }

    pub fn part_count(&self) -> usize {
        self.part_count
    }

    pub fn iter(&self) -> impl Iterator<Item = (Entity, &Part, &Transform)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            let part = slot.part.as_ref()?;
            let index = u32::try_from(index).ok()?;
            let entity = Entity {
                index,
                generation: slot.generation,
            };
            Some((entity, part, &slot.transform))
        })
    }

    fn slot(&self, entity: Entity) -> Option<&Slot> {
        let slot = self.slots.get(entity.index as usize)?;
        (slot.generation == entity.generation).then_some(slot)
    }

    fn slot_mut(&mut self, entity: Entity) -> Option<&mut Slot> {
        let slot = self.slots.get_mut(entity.index as usize)?;
        (slot.generation == entity.generation).then_some(slot)
    }
}
