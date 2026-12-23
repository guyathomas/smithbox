//! The rules of [`Selection`].

use std::time::{Duration, Instant};

use sb_viewport::*;

fn ids(selection: &Selection) -> Vec<u32> {
    selection.iter().collect()
}

fn of(ids: impl IntoIterator<Item = u32>) -> Selection {
    let mut selection = Selection::default();
    let _ = selection.set(ids);
    selection
}

/// Selected and no longer selected.
fn both(change: &SelectionChange) -> (&[u32], &[u32]) {
    (&change.selected, &change.deselected)
}

/// C# reuses the place of a removed object in its set, so there the order after a removal is anyone's guess.
#[test]
fn keeps_the_order_of_selecting() {
    let mut selection = of([5, 3, 9, 3]);
    assert_eq!(ids(&selection), [5, 3, 9]);
    assert_eq!(both(&selection.add([7, 5])), (&[7][..], &[][..]));
    assert_eq!(both(&selection.remove(3)), (&[][..], &[3][..]));
    assert_eq!(both(&selection.add([3])), (&[3][..], &[][..]));
    assert_eq!(ids(&selection), [5, 9, 7, 3]);
    assert_eq!(both(&selection.set([3, 4, 5])), (&[4][..], &[9, 7][..]));
    assert_eq!(ids(&selection), [3, 4, 5]);
}

#[test]
fn nothing_changed() {
    let mut selection = of([1, 2]);
    assert!(selection.add([2, 1]).is_empty());
    assert!(selection.remove(3).is_empty());
    assert!(selection.set([1, 2]).is_empty());
    assert!(selection.retain(|_| true).is_empty());
    assert!(selection.select(SelectMode::Toggle, []).is_empty());
    assert!(of([]).select(SelectMode::Replace, None).is_empty());
    let turned = selection.set([2, 1]);
    assert_eq!(both(&turned), (&[][..], &[][..]));
    assert!(!turned.is_empty(), "the page has to hear of the new order");
}

#[test]
fn how_a_click_or_a_box_selects() {
    let mut selection = of([1, 2]);
    assert_eq!(both(&selection.select(SelectMode::Toggle, [2, 3])), (&[3][..], &[2][..]));
    assert_eq!(ids(&selection), [1, 3]);
    let mut many = of([1, 2, 3, 4]);
    assert_eq!(both(&many.select(SelectMode::Toggle, [1])), (&[][..], &[1][..]));
    assert_eq!(ids(&many), [2, 3, 4], "the others keep their order");
    assert_eq!(both(&selection.select(SelectMode::Add, [3, 4])), (&[4][..], &[][..]));
    assert_eq!(both(&selection.select(SelectMode::Replace, [4])), (&[][..], &[1, 3][..]));
    assert_eq!(both(&selection.select(SelectMode::Add, None)), (&[][..], &[][..]));
    assert_eq!(both(&selection.select(SelectMode::Replace, None)), (&[][..], &[4][..]), "a click beside everything");
    assert!(selection.is_empty());
}

#[test]
fn questions() {
    let is_even = |id: u32| id.is_multiple_of(2);
    let selection = of([1, 2, 3]);
    assert_eq!((selection.len(), selection.is_empty()), (3, false));
    assert_eq!((selection.contains(2), selection.contains(4)), (true, false));
    assert_eq!((selection.single(), selection.single_of(is_even)), (None, Some(2)));
    assert_eq!(selection.single_of(|_| false), None);
    assert_eq!(of([1, 2, 4]).single_of(is_even), None);
    assert_eq!((of([7]).single(), of([]).single()), (Some(7), None));
}

#[test]
fn objects_that_are_gone() {
    let mut selection = of([1, 2, 3, 4]);
    selection.goto = Some(3);
    let _ = selection.set([4, 3, 2, 1]);
    assert_eq!(selection.goto, Some(3), "only the list takes it out");
    assert_eq!(both(&selection.retain(|id| id < 4)), (&[][..], &[4][..]));
    assert_eq!((ids(&selection), selection.goto), (vec![3, 2, 1], Some(3)));
    assert_eq!(both(&selection.retain(|id| id != 3 && id != 1)), (&[][..], &[3, 1][..]));
    assert_eq!((ids(&selection), selection.goto), (vec![2], None));
}

/// Every object of several big maps. Looking each of them up in a list, as C#'s `IsSelected` does, would take minutes.
#[test]
fn a_hundred_thousand_objects() {
    const COUNT: u32 = 100_000;
    let start = Instant::now();
    let mut selection = Selection::default();
    assert_eq!(selection.add(0..COUNT).selected.len(), COUNT as usize);
    assert!((0..COUNT).all(|id| selection.contains(id)) && !selection.contains(COUNT));
    assert_eq!(selection.set((0..COUNT).rev()).selected.len(), 0);
    assert_eq!(selection.retain(|id| id.is_multiple_of(2)).deselected.len(), COUNT as usize / 2);
    assert_eq!(selection.set([]).deselected.len(), COUNT as usize / 2);
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
}
