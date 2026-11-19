//! Tri par tas, en place, sans mémoire en plus.
//!
//! Écrit une fois ici plutôt que `sort_unstable_by` de la bibliothèque, qui pesait près de
//! 2 Ko par type trié dans l'image. Plus lent de quelques dizaines de pour cent, ce qui ne
//! compte pas pour une mise à jour de la médiathèque. Comme lui, il ne garde pas l'ordre
//! des éléments égaux : les clés triées ici sont toutes différentes.
use core::cmp::Ordering;

/// Trie `items` selon `order`.
pub fn sort_by<T>(items: &mut [T], mut order: impl FnMut(&T, &T) -> Ordering) {
    let len = items.len();
    for start in (0..len / 2).rev() {
        sift_down(items, start, len, &mut order);
    }
    for end in (1..len).rev() {
        items.swap(0, end);
        sift_down(items, 0, end, &mut order);
    }
}

/// Fait descendre `items[root]` à sa place dans le tas `items[..end]`.
fn sift_down<T>(items: &mut [T], mut root: usize, end: usize, order: &mut impl FnMut(&T, &T) -> Ordering) {
    loop {
        let mut child = 2 * root + 1;
        if child >= end {
            return;
        }
        if child + 1 < end && order(&items[child], &items[child + 1]) == Ordering::Less {
            child += 1;
        }
        if order(&items[root], &items[child]) != Ordering::Less {
            return;
        }
        items.swap(root, child);
        root = child;
    }
}
