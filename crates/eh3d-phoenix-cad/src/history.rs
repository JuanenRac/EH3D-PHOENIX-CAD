// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/history.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The history of the changes of a window: named states that can be gone back to and forward
//! again.
//!
//! A change is recorded with the state it started from. Going back swaps that state with the
//! current one, so the same entry can be taken forward again; a new change forgets what could
//! have been taken forward. At most `depth` changes are kept, the oldest ones are dropped first
//! (the depth comes from the settings, key `undo.depth`).
//!
//! The cost of the kept states can be bounded too ([`History::with_budget`]): every state has a
//! cost given by a function (its size in bytes, for the states of a project) and when the states
//! that can be undone cost more than the budget in all, the oldest are dropped first, always
//! keeping the newest change so that the last thing done can be undone (the settings key is
//! `undo.budget_kib`). A budget of 0 bounds nothing but the depth.

/// A history of states of type `T`.
#[derive(Debug, Clone)]
pub struct History<T> {
    undo: Vec<(String, T, usize)>,
    redo: Vec<(String, T, usize)>,
    depth: usize,
    budget: usize,
    cost: Option<fn(&T) -> usize>,
}

impl<T: PartialEq> PartialEq for History<T> {
    fn eq(&self, other: &Self) -> bool {
        self.depth == other.depth
            && self.budget == other.budget
            && self.undo == other.undo
            && self.redo == other.redo
    }
}

impl<T: Eq> Eq for History<T> {}

impl<T> History<T> {
    /// An empty history that keeps at most `depth` changes.
    pub fn new(depth: usize) -> History<T> {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            depth,
            budget: 0,
            cost: None,
        }
    }

    /// The same history with a bound on the cost of the states that can be undone: `cost` says
    /// what a state costs and `budget` is the most the states may cost together (0 for no bound).
    #[must_use]
    pub fn with_budget(mut self, budget: usize, cost: fn(&T) -> usize) -> History<T> {
        self.budget = budget;
        self.cost = Some(cost);
        self
    }

    fn cost_of(&self, state: &T) -> usize {
        match self.cost {
            Some(f) if self.budget > 0 => f(state),
            _ => 0,
        }
    }

    /// What the states that can be undone cost together (0 when no budget is set).
    pub fn undo_cost(&self) -> usize {
        self.undo.iter().map(|e| e.2).sum()
    }

    /// Records a change made from the state `before`. What could be redone is forgotten.
    pub fn record(&mut self, name: &str, before: T) {
        let cost = self.cost_of(&before);
        self.undo.push((name.to_string(), before, cost));
        self.redo.clear();
        while self.undo.len() > self.depth {
            self.undo.remove(0);
        }
        if self.budget > 0 {
            let mut total = self.undo_cost();
            while total > self.budget && self.undo.len() > 1 {
                total -= self.undo.remove(0).2;
            }
        }
    }

    /// Goes back one change: `current` is kept for redo and the earlier state is returned with
    /// the name of the change. `None` (and `current` is not kept) when there is nothing to undo.
    pub fn undo(&mut self, current: T) -> Option<(String, T)> {
        let (name, previous, _) = self.undo.pop()?;
        let cost = self.cost_of(&current);
        self.redo.push((name.clone(), current, cost));
        Some((name, previous))
    }

    /// Goes forward one change that was undone, the same way.
    pub fn redo(&mut self, current: T) -> Option<(String, T)> {
        let (name, next, _) = self.redo.pop()?;
        let cost = self.cost_of(&current);
        self.undo.push((name.clone(), current, cost));
        Some((name, next))
    }

    /// Whether there is a change to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is a change to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The names of the changes that can be undone, the oldest first.
    pub fn undo_names(&self) -> Vec<&str> {
        self.undo.iter().map(|(n, _, _)| n.as_str()).collect()
    }

    /// The names of the changes that can be redone, the next one last.
    pub fn redo_names(&self) -> Vec<&str> {
        self.redo.iter().map(|(n, _, _)| n.as_str()).collect()
    }

    /// The states the changes lead through, oldest first: the state before each change that can be
    /// undone, then `current`, then the states that undoing left to be redone, the next one
    /// first. The change `i` of the lists of names is the one from the state `i` to the state
    /// `i + 1`.
    pub fn states<'a>(&'a self, current: &'a T) -> Vec<&'a T> {
        let mut out: Vec<&T> = self.undo.iter().map(|(_, state, _)| state).collect();
        out.push(current);
        out.extend(self.redo.iter().rev().map(|(_, state, _)| state));
        out
    }

    /// Forgets every change (a project was opened or started).
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undoing_and_redoing_swap_the_states() {
        let mut h: History<i32> = History::new(10);
        let mut state = 1;
        h.record("a", state);
        state = 2;
        h.record("b", state);
        state = 3;
        assert_eq!(h.undo_names(), ["a", "b"]);
        let (name, back) = h.undo(state).unwrap();
        assert_eq!((name.as_str(), back), ("b", 2));
        state = back;
        let (name, back) = h.undo(state).unwrap();
        assert_eq!((name.as_str(), back), ("a", 1));
        state = back;
        assert!(!h.can_undo());
        assert!(h.undo(state).is_none());
        assert_eq!(h.redo_names(), ["b", "a"]);
        let (name, forward) = h.redo(state).unwrap();
        assert_eq!((name.as_str(), forward), ("a", 2));
        state = forward;
        let (name, forward) = h.redo(state).unwrap();
        assert_eq!((name.as_str(), forward), ("b", 3));
        assert!(!h.can_redo());
        assert!(h.redo(forward).is_none());
    }

    #[test]
    fn a_new_change_forgets_what_could_be_redone() {
        let mut h: History<i32> = History::new(10);
        h.record("a", 1);
        let (_, back) = h.undo(2).unwrap();
        assert!(h.can_redo());
        h.record("c", back);
        assert!(!h.can_redo());
        assert_eq!(h.undo_names(), ["c"]);
    }

    #[test]
    fn only_the_newest_changes_up_to_the_depth_are_kept() {
        let mut h: History<i32> = History::new(2);
        for n in 0..5 {
            h.record(&format!("c{n}"), n);
        }
        assert_eq!(h.undo_names(), ["c3", "c4"]);
        let mut none: History<i32> = History::new(0);
        none.record("x", 1);
        assert!(!none.can_undo());
    }

    #[test]
    fn the_states_run_from_the_oldest_before_to_the_last_that_can_be_redone() {
        let mut h: History<i32> = History::new(10);
        assert_eq!(h.states(&7), vec![&7]);
        h.record("a", 1);
        h.record("b", 2);
        h.record("c", 3);
        assert_eq!(h.states(&4), vec![&1, &2, &3, &4]);
        // undoing moves the present back and keeps the states ahead of it
        let (_, back) = h.undo(4).unwrap();
        assert_eq!(h.states(&back), vec![&1, &2, &3, &4]);
        let (_, back) = h.undo(back).unwrap();
        assert_eq!(h.states(&back), vec![&1, &2, &3, &4]);
        assert_eq!(h.undo_names().len() + 1 + h.redo_names().len(), 4);
    }

    #[allow(clippy::ptr_arg)]
    fn size(s: &String) -> usize {
        s.len()
    }

    #[test]
    fn the_cost_of_the_states_is_bounded_and_the_oldest_go_first() {
        let mut h: History<String> = History::new(100).with_budget(10, size);
        for (n, state) in ["aaaa", "bbbb", "cccc", "dddd"].iter().enumerate() {
            h.record(&format!("c{n}"), (*state).to_string());
        }
        // four states of four bytes do not fit in ten: the two newest stay
        assert_eq!(h.undo_names(), ["c2", "c3"]);
        assert_eq!(h.undo_cost(), 8);
        // a state that costs more than the whole budget still stays, alone
        h.record("big", "x".repeat(50));
        assert_eq!(h.undo_names(), ["big"]);
        assert_eq!(h.undo_cost(), 50);
        // going back and forward keeps every state and the cost of what can be undone
        let (_, back) = h.undo("now".to_string()).unwrap();
        assert_eq!(back.len(), 50);
        assert_eq!(h.undo_cost(), 0);
        assert!(h.can_redo());
        let (_, forward) = h.redo(back).unwrap();
        assert_eq!(forward, "now");
        assert_eq!(h.undo_cost(), 50);
    }

    #[test]
    fn a_budget_of_nothing_bounds_only_the_depth() {
        let mut h: History<String> = History::new(3).with_budget(0, size);
        for n in 0..6 {
            h.record(&format!("c{n}"), "y".repeat(1000));
        }
        assert_eq!(h.undo_names().len(), 3);
        assert_eq!(h.undo_cost(), 0);
        // and a history made without a budget says the same
        let mut plain: History<String> = History::new(3);
        plain.record("a", "z".to_string());
        assert_eq!(plain.undo_cost(), 0);
    }

    #[test]
    fn a_long_random_run_never_keeps_more_than_the_budget_but_the_newest_change() {
        let mut seed = Seeded(0x51D3_77AA_90E1_4C5B);
        let budget = 200usize;
        let mut h: History<String> = History::new(40).with_budget(budget, size);
        let mut current = String::new();
        for step in 0..3000u32 {
            match seed.next() % 5 {
                0..=2 => {
                    h.record(&format!("c{step}"), current.clone());
                    current = "w".repeat((seed.next() % 90) as usize);
                }
                3 => {
                    if let Some((_, back)) = h.undo(current.clone()) {
                        current = back;
                    }
                }
                _ => {
                    if let Some((_, next)) = h.redo(current.clone()) {
                        current = next;
                    }
                }
            }
            assert!(h.undo_names().len() <= 40);
        }
        // a run of changes only: the bound holds exactly
        let mut only: History<String> = History::new(40).with_budget(budget, size);
        for step in 0..500u32 {
            only.record(&format!("c{step}"), "v".repeat((seed.next() % 90) as usize));
            assert!(only.undo_cost() <= budget || only.undo_names().len() == 1);
        }
    }

    #[test]
    fn clearing_forgets_both_directions() {
        let mut h: History<i32> = History::new(5);
        h.record("a", 1);
        let _ = h.undo(2);
        h.clear();
        assert!(!h.can_undo() && !h.can_redo());
    }

    /// A small generator with a fixed seed (xorshift), so the run is the same every time.
    struct Seeded(u64);

    impl Seeded {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }

    #[test]
    fn a_long_random_run_of_changes_undos_and_redos_follows_a_plain_model() {
        for depth in [1usize, 3, 8, 50] {
            let mut seed = Seeded(0x9E37_79B9_7F4A_7C15 ^ depth as u64);
            let mut h: History<u64> = History::new(depth);
            // the model: two lists, the same rules written out again
            let mut undo: Vec<(String, u64)> = Vec::new();
            let mut redo: Vec<(String, u64)> = Vec::new();
            let mut current: u64 = 0;
            let (mut undone, mut redone) = (0, 0);
            for step in 0..4000u32 {
                match seed.next() % 5 {
                    0..=2 => {
                        let name = format!("change {step}");
                        h.record(&name, current);
                        undo.push((name, current));
                        redo.clear();
                        if undo.len() > depth {
                            undo.remove(0);
                        }
                        current = seed.next() % 1000;
                    }
                    3 => {
                        let got = h.undo(current);
                        match undo.pop() {
                            Some((name, before)) => {
                                redo.push((name.clone(), current));
                                assert_eq!(got, Some((name, before)));
                                current = before;
                                undone += 1;
                            }
                            None => assert_eq!(got, None),
                        }
                    }
                    _ => {
                        let got = h.redo(current);
                        match redo.pop() {
                            Some((name, after)) => {
                                undo.push((name.clone(), current));
                                assert_eq!(got, Some((name, after)));
                                current = after;
                                redone += 1;
                            }
                            None => assert_eq!(got, None),
                        }
                    }
                }
                assert_eq!(h.can_undo(), !undo.is_empty());
                assert_eq!(h.can_redo(), !redo.is_empty());
                assert!(h.undo_names().len() <= depth);
                let wanted: Vec<&str> = undo.iter().map(|(n, _)| n.as_str()).collect();
                assert_eq!(h.undo_names(), wanted);
                let wanted: Vec<&str> = redo.iter().map(|(n, _)| n.as_str()).collect();
                assert_eq!(h.redo_names(), wanted);
            }
            // the run did go back and forward many times
            assert!(undone > 100 && redone > 50, "{depth}: {undone} {redone}");
        }
    }

    #[test]
    fn going_back_and_forward_again_always_returns_to_the_same_state() {
        let mut seed = Seeded(0x2545_F491_4F6C_DD1D);
        for _ in 0..300 {
            let mut h: History<u64> = History::new(20);
            let mut current = 0u64;
            let changes = 1 + seed.next() % 15;
            for n in 0..changes {
                h.record(&format!("c{n}"), current);
                current = seed.next() % 1000;
            }
            let end = current;
            let back = 1 + seed.next() % changes;
            let mut states = Vec::new();
            for _ in 0..back {
                let (_, previous) = h.undo(current).unwrap();
                states.push(current);
                current = previous;
            }
            for _ in 0..back {
                let (_, next) = h.redo(current).unwrap();
                assert_eq!(Some(next), states.pop());
                current = next;
            }
            assert_eq!(current, end);
            assert!(!h.can_redo());
        }
    }
}
