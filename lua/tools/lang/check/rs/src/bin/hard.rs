mod good {



/// Sorts by the key as `List<T>.Sort` does.
pub fn sort_by_key_dotnet<T>(items: &mut Vec<T>, key: impl Fn(&T) -> usize) {
    let mut keys: Vec<(usize, usize)> = items.iter().enumerate().map(|(i, item)| (key(item), i)).collect();
    let depth_limit = 2 * (keys.len().max(1).ilog2() + 1);
    intro_sort(&mut keys, depth_limit);
    let mut taken: Vec<Option<T>> = items.drain(..).map(Some).collect();
    items.extend(keys.iter().filter_map(|&(_, i)| taken.get_mut(i).and_then(Option::take)));
}

/// The key, and where the item was.
type Item = (usize, usize);

fn swap_if_greater(items: &mut [Item], i: usize, j: usize) {
    if items[i].0 > items[j].0 {
        items.swap(i, j);
    }
}

fn intro_sort(mut items: &mut [Item], mut depth_limit: u32) {
    while items.len() > 1 {
        match items.len() {
            2 => return swap_if_greater(items, 0, 1),
            3 => {
                swap_if_greater(items, 0, 1);
                swap_if_greater(items, 0, 2);
                return swap_if_greater(items, 1, 2);
            }
            // An insertion sort, which keeps the order of equal keys
            4..=16 => return items.sort_by_key(|item| item.0),
            _ if depth_limit == 0 => return heap_sort(items),
            _ => {}
        }
        depth_limit -= 1;
        let pivot = pick_pivot_and_partition(items);
        let (left, right) = items.split_at_mut(pivot);
        intro_sort(&mut right[1..], depth_limit);
        items = left;
    }
}

fn pick_pivot_and_partition(items: &mut [Item]) -> usize {
    let hi = items.len() - 1;
    let middle = hi / 2;
    swap_if_greater(items, 0, middle);
    swap_if_greater(items, 0, hi);
    swap_if_greater(items, middle, hi);
    let pivot = items[middle].0;
    items.swap(middle, hi - 1);

    // The first item isn't greater than the pivot and the last two aren't less, so neither scan leaves the slice
    let (mut left, mut right) = (0, hi - 1);
    while left < right {
        left += 1;
        while items[left].0 < pivot {
            left += 1;
        }
        right -= 1;
        while pivot < items[right].0 {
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

fn heap_sort(items: &mut [Item]) {
    let length = items.len();
    for i in (1..=length / 2).rev() {
        down_heap(items, i, length);
    }
    for i in (2..=length).rev() {
        items.swap(0, i - 1);
        down_heap(items, 1, i - 1);
    }
}

fn down_heap(items: &mut [Item], mut i: usize, length: usize) {
    let item = items[i - 1];
    while i <= length / 2 {
        let mut child = 2 * i;
        if child < length && items[child - 1].0 < items[child].0 {
            child += 1;
        }
        if item.0 >= items[child - 1].0 {
            break;
        }
        items[i - 1] = items[child - 1];
        i = child;
    }
    items[i - 1] = item;
}

} mod bad {



/// Sorts by the key as `List<T>.Sort` does.
pub fn sort_by_key_dotnet<T>(items: &mut Vec<T>, key: impl Fn(&T) -> usize) {
    let mut keys: Vec<(usize, usize)> = items.iter().enumerate().map(|(i, item)| (key(item), i)).collect();
    let depth_limit = 2 * (keys.len().max(1).ilog2() + 1);
    intro_sort(&mut keys, depth_limit);
    let mut taken: Vec<Option<T>> = items.drain(..).map(Some).collect();
    items.extend(keys.iter().filter_map(|&(_, i)| taken.get_mut(i).and_then(Option::take)));
}

/// The key, and where the item was.
type Item = (usize, usize);

fn swap_if_greater(items: &mut [Item], i: usize, j: usize) {
    if items[i].0 > items[j].0 {
        items.swap(i, j);
    }
}

fn intro_sort(mut items: &mut [Item], mut depth_limit: u32) {
    while items.len() > 1 {
        match items.len() {
            2 => return swap_if_greater(items, 0, 1),
            3 => {
                swap_if_greater(items, 0, 1);
                swap_if_greater(items, 0, 2);
                return swap_if_greater(items, 1, 2);
            }
            // An insertion sort, which keeps the order of equal keys
            4..=16 => return items.sort_by_key(|item| item.0),
            _ if depth_limit == 0 => return heap_sort(items),
            _ => {}
        }
        depth_limit -= 1;
        let pivot = pick_pivot_and_partition(items);
        let (left, right) = items.split_at_mut(pivot);
        intro_sort(&mut right[1..], depth_limit);
        items = left;
    }
}

fn pick_pivot_and_partition(items: &mut [Item]) -> usize {
    let hi = items.len() - 1;
    let middle = hi / 2;
    swap_if_greater(items, 0, middle);
    swap_if_greater(items, 0, hi);
    swap_if_greater(items, middle, hi);
    let pivot = items[middle].0;
    items.swap(middle, hi - 1);

    // The first item isn't greater than the pivot and the last two aren't less, so neither scan leaves the slice
    let (mut left, mut right) = (0, hi - 1);
    while left < right {
        left += 1;
        while items[left].0 < pivot {
            left += 1;
        }
        right -= 1;
        while pivot < items[right].0 {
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

fn heap_sort(items: &mut [Item]) {
    let length = items.len();
    for i in 1..=length / 2 {
        down_heap(items, i, length);
    }
    for i in (2..=length).rev() {
        items.swap(0, i - 1);
        down_heap(items, 1, i - 1);
    }
}

fn down_heap(items: &mut [Item], mut i: usize, length: usize) {
    let item = items[i - 1];
    while i <= length / 2 {
        let mut child = 2 * i;
        if child < length && items[child - 1].0 < items[child].0 {
            child += 1;
        }
        if item.0 >= items[child - 1].0 {
            break;
        }
        items[i - 1] = items[child - 1];
        i = child;
    }
    items[i - 1] = item;
}

}
fn main() {
    for line in std::fs::read_to_string("/home/user/lua-ref/lang/check/out/hard.txt").unwrap().lines() {
        let f: Vec<&str> = line.split(';').collect();
        let list = |s: &str| s.split(',').map(|x| x.parse::<usize>().unwrap()).collect::<Vec<_>>();
        let (keys, order) = (list(f[1]), list(f[2]));
        let mut a: Vec<usize> = (0..keys.len()).collect();
        let mut b = a.clone();
        good::sort_by_key_dotnet(&mut a, |&i| keys[i]);
        bad::sort_by_key_dotnet(&mut b, |&i| keys[i]);
        println!("{} {} {}", f[0], if a == order { "same" } else { "DIFFERS" }, if b == order { "" } else { "noticed" });
    }
}
