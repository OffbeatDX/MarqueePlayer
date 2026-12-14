//! The selection of a track list (or the queue): which rows are chosen, as file managers and
//! players do it. A click chooses one row, Ctrl+click adds or takes away one, Shift+click the
//! rows from the anchor (the last row clicked without Shift) to it, Ctrl+A every row, Esc none;
//! the arrows move it, Shift and the arrows stretch it from the anchor.
//!
//! Rows are known by a key that stays with the row while the list's contents stay the same
//! (`rows::TrackModel` makes new keys when its tracks change; the queue's are its items' uids),
//! never by an index alone: the anchor and what a menu was opened on are keys, and an action
//! checks them again before it acts. Each row's state is one flag beside its key, so a click
//! flips flags and says which rows changed (to be drawn again): nothing is rebuilt.
//!
//! A press on a row already chosen waits for the release before it acts (a click there chooses
//! that row alone; with Ctrl, takes it away), so that a drag from it carries every chosen row.

use std::collections::HashSet;

/// A press on a chosen row, acted on at its release (a drag in between drops it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deferred {
    /// Choose this row alone.
    Only,
    /// Take this row away.
    Remove,
}

#[derive(Debug, Default)]
pub struct Selection {
    keys: Vec<u64>,
    on: Vec<bool>,
    count: usize,
    anchor: Option<u64>,
    pending: Option<(u64, Deferred)>,
}

impl Selection {
    /// New contents: these rows, none chosen.
    pub fn reset(&mut self, keys: Vec<u64>) {
        self.on.clear();
        self.on.resize(keys.len(), false);
        self.keys = keys;
        self.count = 0;
        self.anchor = None;
        self.pending = None;
    }

    /// The same items, some moved, added or gone (the queue): the rows still there keep their
    /// state, the anchor too if it is still there.
    pub fn rekey(&mut self, keys: Vec<u64>) {
        if keys == self.keys {
            return;
        }
        let chosen: HashSet<u64> = self.selected_keys().into_iter().collect();
        self.on.clear();
        self.on.extend(keys.iter().map(|k| chosen.contains(k)));
        self.count = self.on.iter().filter(|o| **o).count();
        if self.anchor.is_some_and(|a| !keys.contains(&a)) {
            self.anchor = None;
        }
        self.pending = None;
        self.keys = keys;
    }


    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn is_selected(&self, row: usize) -> bool {
        self.on.get(row).copied().unwrap_or(false)
    }

    /// The chosen rows, in list order.
    pub fn rows(&self) -> Vec<usize> {
        self.on.iter().enumerate().filter(|(_, o)| **o).map(|(i, _)| i).collect()
    }

    /// The chosen rows' keys, in list order.
    pub fn selected_keys(&self) -> Vec<u64> {
        self.rows().into_iter().map(|i| self.keys[i]).collect()
    }

    fn set(&mut self, row: usize, on: bool, changed: &mut Vec<usize>) {
        if let Some(o) = self.on.get_mut(row)
            && *o != on
        {
            *o = on;
            if on {
                self.count += 1;
            } else {
                self.count -= 1;
            }
            changed.push(row);
        }
    }

    fn anchor_row(&self) -> Option<usize> {
        let a = self.anchor?;
        self.keys.iter().position(|k| *k == a)
    }

    fn set_anchor(&mut self, row: usize) {
        self.anchor = self.keys.get(row).copied();
    }

    /// Only these rows chosen.
    fn only_rows(&mut self, keep: impl Fn(usize) -> bool, changed: &mut Vec<usize>) {
        for i in 0..self.on.len() {
            self.set(i, keep(i), changed);
        }
    }

    /// `row` alone, the anchor on it.
    pub fn only(&mut self, row: usize, changed: &mut Vec<usize>) {
        if row >= self.keys.len() {
            return;
        }
        self.only_rows(|i| i == row, changed);
        self.set_anchor(row);
    }

    /// From the anchor (`row` when there is none) to `row`; with `add`, beside what is chosen.
    fn range(&mut self, row: usize, add: bool, changed: &mut Vec<usize>) {
        let a = self.anchor_row().unwrap_or(row);
        let (lo, hi) = (a.min(row), a.max(row));
        if add {
            for i in lo..=hi {
                self.set(i, true, changed);
            }
        } else {
            self.only_rows(|i| (lo..=hi).contains(&i), changed);
        }
        if self.anchor.is_none() {
            self.set_anchor(row);
        }
    }

    /// The left button down on `row`.
    pub fn press(&mut self, row: usize, ctrl: bool, shift: bool, changed: &mut Vec<usize>) {
        self.pending = None;
        if row >= self.keys.len() {
            return;
        }
        let key = self.keys[row];
        if shift {
            self.range(row, ctrl, changed);
        } else if self.is_selected(row) {
            self.pending = Some((key, if ctrl { Deferred::Remove } else { Deferred::Only }));
            if ctrl {
                self.anchor = Some(key);
            }
        } else if ctrl {
            self.set(row, true, changed);
            self.anchor = Some(key);
        } else {
            self.only(row, changed);
        }
    }

    /// The press on `row` ended as a click (no drag).
    pub fn release(&mut self, row: usize, changed: &mut Vec<usize>) {
        let Some((key, what)) = self.pending.take() else { return };
        if self.keys.get(row) != Some(&key) {
            return;
        }
        match what {
            Deferred::Only => self.only(row, changed),
            Deferred::Remove => self.set(row, false, changed),
        }
    }


    /// A right click (or the Menu key) on `row`: a chosen row keeps the selection, another is
    /// chosen alone. True when `row` is part of what is chosen now.
    pub fn context(&mut self, row: usize, changed: &mut Vec<usize>) -> bool {
        self.pending = None;
        if row >= self.keys.len() {
            return false;
        }
        if !self.is_selected(row) {
            self.only(row, changed);
        }
        true
    }

    /// The keyboard cursor moved from `from` to `to`: `to` alone, or with `extend` (Shift) the
    /// rows from the anchor (`from` when there is none) to it.
    pub fn cursor(&mut self, from: usize, to: usize, extend: bool, changed: &mut Vec<usize>) {
        self.pending = None;
        if to >= self.keys.len() {
            return;
        }
        if extend {
            if self.anchor_row().is_none() {
                self.set_anchor(from.min(self.keys.len() - 1));
            }
            self.range(to, false, changed);
        } else {
            self.only(to, changed);
        }
    }

    /// Every row; the anchor stays where it was (on the first row if there was none).
    pub fn all(&mut self, changed: &mut Vec<usize>) {
        self.pending = None;
        self.only_rows(|_| true, changed);
        if self.anchor_row().is_none() && !self.keys.is_empty() {
            self.set_anchor(0);
        }
    }

    /// None chosen. True when some were.
    pub fn clear(&mut self, changed: &mut Vec<usize>) -> bool {
        self.pending = None;
        let had = self.count > 0;
        if had {
            self.only_rows(|_| false, changed);
        }
        self.anchor = None;
        had
    }

    /// Exactly these rows (a block moved: where it is now), the anchor on the first.
    pub fn select_rows(&mut self, rows: std::ops::Range<usize>, changed: &mut Vec<usize>) {
        self.pending = None;
        self.only_rows(|i| rows.contains(&i), changed);
        if rows.start < self.keys.len() {
            self.set_anchor(rows.start);
        }
    }
}

/// Moving the rows `rows` (in list order, no repeats) of a list of `n` as one block, dropped on
/// the line before row `at` (0..=n, in the list before the move, as the drop line shows it):
/// the new order, as old indices, and where the block starts in it. The block keeps its order;
/// the rows around it keep theirs. Rows out of range are left where they are.
pub fn move_block(n: usize, rows: &[usize], at: usize) -> (Vec<usize>, usize) {
    let at = at.min(n);
    let mut moved = vec![false; n];
    let block: Vec<usize> = rows.iter().copied().filter(|&r| r < n && !std::mem::replace(&mut moved[r], true)).collect();
    let rest: Vec<usize> = (0..n).filter(|&i| !moved[i]).collect();
    // The line before `at` among the rows that stay.
    let start = rest.iter().take_while(|&&i| i < at).count();
    let mut order = Vec::with_capacity(n);
    order.extend_from_slice(&rest[..start]);
    order.extend_from_slice(&block);
    order.extend_from_slice(&rest[start..]);
    (order, start)
}
