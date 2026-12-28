//! Pair equal elements in order, as in EmevdMergeLines.Align and EsdMergeLists.Lcs. Reversed
//! positions and ambiguous repetitions matter to control flow, so ties consume the left side first.

/// From each left-hand index to the right-hand element found in the longest common subsequence.
/// Return None if a large divergent middle would take more than 16 million cells. The caller
/// can still offer a whole-event or whole-state conflict.
pub fn align(n: usize, m: usize, same: impl Fn(usize, usize) -> bool) -> Option<Vec<Option<usize>>> {
    const MAX_CELLS: usize = 16_000_000;
    let mut positions = vec![None; n];
    let mut start = 0;
    while start < n.min(m) && same(start, start) {
        positions[start] = Some(start);
        start += 1;
    }
    let (mut end_a, mut end_b) = (n, m);
    while end_a > start && end_b > start && same(end_a - 1, end_b - 1) {
        end_a -= 1;
        end_b -= 1;
        positions[end_a] = Some(end_b);
    }
    let (n, m) = (end_a - start, end_b - start);
    if n == 0 || m == 0 {
        return Some(positions);
    }
    let width = m.checked_add(1)?;
    let cells = n.checked_add(1)?.checked_mul(width)?;
    if cells > MAX_CELLS {
        return None;
    }
    let mut lengths = vec![0u32; cells];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let at = i * width + j;
            lengths[at] = if same(start + i, start + j) {
                lengths[at + width + 1] + 1
            } else {
                lengths[at + width].max(lengths[at + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if same(start + i, start + j) {
            positions[start + i] = Some(start + j);
            i += 1;
            j += 1;
        } else if lengths[(i + 1) * width + j] >= lengths[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    Some(positions)
}

#[cfg(test)]
mod tests {
    use super::align;

    #[test]
    fn trims_outer_matches_and_prefers_dropping_the_left_item_on_ties() {
        let a = b"XABY";
        let b = b"XBAY";
        assert_eq!(align(a.len(), b.len(), |i, j| a[i] == b[j]).unwrap(), [Some(0), None, Some(1), Some(3)]);
        assert_eq!(align(3, 0, |_, _| true).unwrap(), [None; 3]);
        assert_eq!(align(4000, 4000, |_, _| false), None);
        assert_eq!(align(4000, 4000, |i, j| i == j).unwrap()[3999], Some(3999));
    }
}
