//! Back and forward history. Each app defines what makes up a visit.
pub trait Visit: Clone + Eq {
    type Tab: Copy + Eq;
    fn tab(&self) -> Self::Tab;
    fn same_view(&self, other: &Self) -> bool;
}

pub struct History<V> {
    visits: Vec<V>,
    index: usize,
}

impl<V> Default for History<V> {
    fn default() -> Self {
        Self {
            visits: Vec::new(),
            index: 0,
        }
    }
}

impl<V: Visit> History<V> {
    pub fn record(&mut self, before: Option<V>, after: V) {
        if let Some(before) = before {
            self.remember(before);
        }
        if self.visits.get(self.index) != Some(&after) {
            self.push(after);
        }
    }

    fn remember(&mut self, visit: V) {
        if let Some(current) = self.visits.get_mut(self.index)
            && current.same_view(&visit)
        {
            *current = visit;
        } else {
            self.push(visit);
        }
    }

    fn push(&mut self, visit: V) {
        self.visits.truncate(self.index + 1);
        self.visits.push(visit);
        self.index = self.visits.len() - 1;
    }

    fn destination(&self, forward: bool) -> Option<usize> {
        let index = if forward {
            self.index.checked_add(1)?
        } else {
            self.index.checked_sub(1)?
        };
        (index < self.visits.len()).then_some(index)
    }

    pub fn can_navigate(&self, forward: bool) -> bool {
        self.destination(forward).is_some()
    }

    pub fn navigate(&mut self, forward: bool, current: V) -> Option<V> {
        let index = self.destination(forward)?;
        let visit = self.visits[index].clone();
        if let Some(live) = self.visits.get_mut(self.index)
            && live.same_view(&current)
        {
            *live = current;
        }
        self.index = index;
        Some(visit)
    }

    pub fn remove(&mut self, tab: V::Tab) {
        self.retain(|visit| visit.tab() != tab);
    }

    pub fn retain(&mut self, keep: impl Fn(&V) -> bool) {
        let before = self.visits.iter().take(self.index + 1);
        let count = before.filter(|visit| keep(visit)).count();
        self.visits.retain(keep);
        self.index = count.saturating_sub(1);
    }

    /// The visits of a tab are one of something else now.
    pub fn replace(&mut self, tab: V::Tab, with: &V) {
        let mut index = 0;
        let mut visits: Vec<V> = Vec::new();
        for (at, visit) in self.visits.drain(..).enumerate() {
            let visit = if visit.tab() == tab {
                with.clone()
            } else {
                visit
            };
            if visits.last() != Some(&visit) {
                visits.push(visit);
            }
            if at == self.index {
                index = visits.len() - 1;
            }
        }
        (self.visits, self.index) = (visits, index);
    }

    /// The place one went to is this.
    pub fn arrive(&mut self, visit: V) {
        match self.visits.get_mut(self.index) {
            Some(now) => *now = visit,
            None => self.push(visit),
        }
    }
}
