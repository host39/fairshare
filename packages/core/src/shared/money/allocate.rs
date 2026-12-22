/// Splits `total` into parts proportional to `weights` with the largest remainder method. The
/// parts always add up to `total`, and equal remainders go to the earlier entry, so the result is
/// the same everywhere. `None` when a weight is negative or all are zero.
pub fn allocate(total: i64, weights: &[i128]) -> Option<Vec<i64>> {
    if weights.iter().any(|weight| *weight < 0) {
        return None;
    }
    let sum: i128 = weights.iter().sum();
    if sum == 0 {
        return None;
    }
    let amount = i128::from(total).abs();
    let mut parts = Vec::with_capacity(weights.len());
    let mut remainders = Vec::with_capacity(weights.len());
    for (index, weight) in weights.iter().enumerate() {
        let product = amount.checked_mul(*weight)?;
        parts.push(product / sum);
        remainders.push((product % sum, index));
    }
    let left = usize::try_from(amount - parts.iter().sum::<i128>()).ok()?;
    remainders.sort_by_key(|(remainder, _)| std::cmp::Reverse(*remainder));
    for (_, index) in remainders.iter().take(left) {
        parts[*index] += 1;
    }
    let sign = if total < 0 { -1 } else { 1 };
    parts
        .into_iter()
        .map(|part| i64::try_from(part * sign).ok())
        .collect()
}

/// Splits `total` into `count` parts that differ by at most one.
pub fn even(total: i64, count: usize) -> Vec<i64> {
    allocate(total, &vec![1; count]).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_parts_add_up() {
        for (total, count) in [(100, 3), (1, 3), (9999, 7), (-100, 3), (0, 4)] {
            assert_eq!(even(total, count).iter().sum::<i64>(), total);
        }
        assert_eq!(even(100, 3), [34, 33, 33]);
        assert_eq!(even(-100, 3), [-34, -33, -33]);
        assert!(even(100, 0).is_empty());
    }

    #[test]
    fn follows_the_weights() {
        assert_eq!(allocate(1000, &[1, 2, 2]), Some(vec![200, 400, 400]));
        assert_eq!(
            allocate(1000, &[3333, 3333, 3334]),
            Some(vec![333, 333, 334])
        );
        assert_eq!(allocate(10, &[0]), None);
        assert_eq!(allocate(10, &[2, -1]), None);
    }
}
