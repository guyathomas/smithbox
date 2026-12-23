/// Sorts exactly as .NET's `List<T>.Sort` does. That isn't stable, so files written from a sorted list have the same
/// bytes as SoulsFormats' only if equal items end up in the same order.
pub fn sort_unstable_dotnet<T: Copy>(items: &mut [T], less: impl Fn(&T, &T) -> bool) {
    if items.len() > 1 {
        intro_sort(items, 2 * (items.len().ilog2() + 1), &less);
    }
}

fn swap_if_greater<T>(items: &mut [T], less: &impl Fn(&T, &T) -> bool, i: usize, j: usize) {
    if less(&items[j], &items[i]) {
        items.swap(i, j);
    }
}

fn intro_sort<T: Copy>(mut items: &mut [T], mut depth_limit: u32, less: &impl Fn(&T, &T) -> bool) {
    while items.len() > 1 {
        match items.len() {
            2 => return swap_if_greater(items, less, 0, 1),
            3 => {
                swap_if_greater(items, less, 0, 1);
                swap_if_greater(items, less, 0, 2);
                return swap_if_greater(items, less, 1, 2);
            }
            4..=16 => return insertion_sort(items, less),
            _ if depth_limit == 0 => return heap_sort(items, less),
            _ => {}
        }
        depth_limit -= 1;
        let pivot = pick_pivot_and_partition(items, less);
        let (left, right) = items.split_at_mut(pivot);
        intro_sort(&mut right[1..], depth_limit, less);
        items = left;
    }
}

fn pick_pivot_and_partition<T: Copy>(items: &mut [T], less: &impl Fn(&T, &T) -> bool) -> usize {
    let hi = items.len() - 1;
    let middle = hi / 2;
    swap_if_greater(items, less, 0, middle);
    swap_if_greater(items, less, 0, hi);
    swap_if_greater(items, less, middle, hi);
    let pivot = items[middle];
    items.swap(middle, hi - 1);

    // The first item isn't greater than the pivot and the last two aren't less, so neither scan leaves the slice
    let (mut left, mut right) = (0, hi - 1);
    while left < right {
        left += 1;
        while less(&items[left], &pivot) {
            left += 1;
        }
        right -= 1;
        while less(&pivot, &items[right]) {
            right -= 1;
        }
        if left >= right {
            break;
        }
        items.swap(left, right);
    }
    if left != hi - 1 {
        items.swap(left, hi - 1);
    }
    left
}

fn heap_sort<T: Copy>(items: &mut [T], less: &impl Fn(&T, &T) -> bool) {
    let length = items.len();
    for i in (1..=length / 2).rev() {
        down_heap(items, i, length, less);
    }
    for i in (2..=length).rev() {
        items.swap(0, i - 1);
        down_heap(items, 1, i - 1, less);
    }
}

fn down_heap<T: Copy>(items: &mut [T], mut i: usize, length: usize, less: &impl Fn(&T, &T) -> bool) {
    let item = items[i - 1];
    while i <= length / 2 {
        let mut child = 2 * i;
        if child < length && less(&items[child - 1], &items[child]) {
            child += 1;
        }
        if !less(&item, &items[child - 1]) {
            break;
        }
        items[i - 1] = items[child - 1];
        i = child;
    }
    items[i - 1] = item;
}

fn insertion_sort<T: Copy>(items: &mut [T], less: &impl Fn(&T, &T) -> bool) {
    for i in 1..items.len() {
        let item = items[i];
        let mut j = i;
        while j > 0 && less(&item, &items[j - 1]) {
            items[j] = items[j - 1];
            j -= 1;
        }
        items[j] = item;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Equal keys and an order that makes quicksort degrade to the heap sort, against .NET's result.
    #[test]
    fn matches_dotnet() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sort.json");
        let cases: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(!cases.is_empty());
        let numbers = |value: &serde_json::Value| -> Vec<u64> { serde_json::from_value(value.clone()).unwrap() };
        for (i, case) in cases.iter().enumerate() {
            let mut items: Vec<(u64, u64)> = numbers(&case["Keys"]).into_iter().zip(0..).collect();
            sort_unstable_dotnet(&mut items, |a, b| a.0 < b.0);
            let order: Vec<u64> = items.iter().map(|item| item.1).collect();
            assert_eq!(order, numbers(&case["Order"]), "case {i}");
        }
    }
}
