//! Multi-selection logic for lists (pure, no UI).

use std::collections::HashSet;
use std::hash::Hash;

/// Selected ids plus the anchor used for range selection.
#[derive(Debug, Clone)]
pub struct MultiSelect<T: Copy + Eq + Hash> {
    selected: HashSet<T>,
    anchor: Option<usize>,
}

impl<T: Copy + Eq + Hash> Default for MultiSelect<T> {
    fn default() -> Self {
        Self {
            selected: HashSet::new(),
            anchor: None,
        }
    }
}

impl<T: Copy + Eq + Hash> MultiSelect<T> {
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn contains(&self, id: &T) -> bool {
        self.selected.contains(id)
    }

    /// Selected ids in the order of `items`.
    pub fn ids_in(&self, items: &[T]) -> Vec<T> {
        items
            .iter()
            .filter(|i| self.selected.contains(i))
            .copied()
            .collect()
    }

    /// Toggles the item at `index` and makes it the range anchor.
    pub fn toggle(&mut self, items: &[T], index: usize) {
        let Some(id) = items.get(index) else { return };
        if !self.selected.remove(id) {
            self.selected.insert(*id);
        }
        self.anchor = Some(index);
    }

    /// Adds the items between the anchor and `index` (inclusive). Without an anchor this
    /// selects only `index`. The anchor stays where it is.
    pub fn select_range(&mut self, items: &[T], index: usize) {
        if index >= items.len() {
            return;
        }
        let anchor = self.anchor.unwrap_or(index).min(items.len() - 1);
        let (from, to) = (anchor.min(index), anchor.max(index));
        self.selected.extend(items[from..=to].iter().copied());
        self.anchor.get_or_insert(index);
    }

    pub fn select_all(&mut self, items: &[T]) {
        self.selected.extend(items.iter().copied());
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Drops ids that are no longer in `items` (after a reload).
    pub fn retain_existing(&mut self, items: &[T]) {
        let present: HashSet<T> = items.iter().copied().collect();
        self.selected.retain(|i| present.contains(i));
        if self.selected.is_empty() || self.anchor.is_some_and(|a| a >= items.len()) {
            self.anchor = None;
        }
    }
}

/// Pagination: number of rows to request for `pages` pages (one extra row tells whether
/// there is more).
pub fn fetch_limit(pages: usize, page_size: usize) -> usize {
    pages.max(1) * page_size + 1
}

/// Truncates a fetched list to `pages` pages and reports whether more rows exist.
pub fn split_page<T>(rows: &mut Vec<T>, pages: usize, page_size: usize) -> bool {
    let keep = pages.max(1) * page_size;
    let more = rows.len() > keep;
    rows.truncate(keep);
    more
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: [u32; 6] = [10, 11, 12, 13, 14, 15];

    #[test]
    fn toggle_adds_and_removes() {
        let mut s = MultiSelect::default();
        s.toggle(&ITEMS, 2);
        assert!(s.contains(&12));
        s.toggle(&ITEMS, 2);
        assert!(s.is_empty());
        s.toggle(&ITEMS, 99);
        assert!(s.is_empty());
    }

    #[test]
    fn range_from_anchor_both_directions() {
        let mut s = MultiSelect::default();
        s.toggle(&ITEMS, 1);
        s.select_range(&ITEMS, 3);
        assert_eq!(s.ids_in(&ITEMS), [11, 12, 13]);
        s.select_range(&ITEMS, 0);
        assert_eq!(s.ids_in(&ITEMS), [10, 11, 12, 13]);
    }

    #[test]
    fn range_without_anchor_selects_one() {
        let mut s = MultiSelect::default();
        s.select_range(&ITEMS, 4);
        assert_eq!(s.ids_in(&ITEMS), [14]);
        s.select_range(&ITEMS, 5);
        assert_eq!(s.ids_in(&ITEMS), [14, 15]);
    }

    #[test]
    fn select_all_and_clear() {
        let mut s = MultiSelect::default();
        s.select_all(&ITEMS);
        assert_eq!(s.len(), 6);
        s.clear();
        assert!(s.is_empty());
        s.select_range(&ITEMS, 2);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn retain_drops_missing_ids() {
        let mut s = MultiSelect::default();
        s.select_all(&ITEMS);
        s.retain_existing(&[11, 13, 99]);
        assert_eq!(s.ids_in(&ITEMS), [11, 13]);
        s.retain_existing(&[]);
        assert!(s.is_empty());
    }

    #[test]
    fn pagination() {
        assert_eq!(fetch_limit(1, 100), 101);
        assert_eq!(fetch_limit(0, 100), 101);
        assert_eq!(fetch_limit(3, 100), 301);
        let mut rows: Vec<u32> = (0..101).collect();
        assert!(split_page(&mut rows, 1, 100));
        assert_eq!(rows.len(), 100);
        let mut rows: Vec<u32> = (0..100).collect();
        assert!(!split_page(&mut rows, 1, 100));
        assert_eq!(rows.len(), 100);
        let mut rows: Vec<u32> = (0..150).collect();
        assert!(!split_page(&mut rows, 2, 100));
    }
}
