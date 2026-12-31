use std::ops::{Deref, DerefMut};

use gpui_kit::{Entity, EntityId};

pub trait Item {
    type Id: Copy + Eq;

    fn id(&self) -> Self::Id;
}

impl<T: 'static> Item for Entity<T> {
    type Id = EntityId;

    fn id(&self) -> EntityId {
        self.entity_id()
    }
}

/// Ordered document items. An app may attach auxiliary views to an item ID.
pub struct Tabs<T>(Vec<T>);

impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Deref for Tabs<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T> DerefMut for Tabs<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.0
    }
}

impl<T: Item> Tabs<T> {
    pub fn push(&mut self, tab: T) {
        self.0.push(tab);
    }

    pub fn insert(&mut self, index: usize, tab: T) {
        self.0.insert(index, tab);
    }

    pub fn index(&self, id: T::Id) -> Option<usize> {
        self.iter().position(|tab| tab.id() == id)
    }

    pub fn get_id(&self, id: T::Id) -> Option<&T> {
        self.get(self.index(id)?)
    }

    pub fn remove(&mut self, index: usize) -> T {
        self.0.remove(index)
    }

    pub fn neighbor_after_close(&self, index: usize) -> Option<T::Id> {
        self.get(index.min(self.len().saturating_sub(1)))
            .map(Item::id)
    }

    pub fn move_to(&mut self, from: T::Id, to: T::Id) -> bool {
        if from == to {
            return false;
        }
        let (Some(from), Some(to)) = (self.index(from), self.index(to)) else {
            return false;
        };
        let tab = self.remove(from);
        self.insert(to, tab);
        true
    }
}
