//! Smaller versions of pictures and maps, for what is far away.

use rayon::prelude::*;

/// Averages squares of 2 × 2, until there are `count` versions. The first one is the full size.
pub fn smaller<T: Copy + Send + Sync>(first: Vec<T>, side: usize, count: usize, mean: fn([T; 4]) -> T) -> Vec<(usize, Vec<T>)> {
    let mut all = vec![(side, first)];
    while all.len() < count {
        let (side, last) = &all[all.len() - 1];
        let next = (side / 2).max(1);
        let mut values = vec![last[0]; next * next];
        values.par_chunks_mut(next).enumerate().for_each(|(z, row)| {
            for (x, value) in row.iter_mut().enumerate() {
                let at = |i: usize, j: usize| last[(z * 2 + j).min(side - 1) * side + (x * 2 + i).min(side - 1)];
                *value = mean([at(0, 0), at(1, 0), at(0, 1), at(1, 1)]);
            }
        });
        all.push((next, values));
    }
    all
}

pub fn mean_bytes<const N: usize>(of: [[u8; N]; 4]) -> [u8; N] {
    std::array::from_fn(|i| ((of.iter().map(|v| u32::from(v[i])).sum::<u32>() + 2) / 4) as u8)
}

pub fn mean_signed(of: [[i8; 2]; 4]) -> [i8; 2] {
    std::array::from_fn(|i| (of.iter().map(|v| i32::from(v[i])).sum::<i32>() / 4) as i8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaller_versions_keep_the_mean() {
        let levels = smaller(vec![[0u8, 100], [100, 100], [200, 100], [100, 100]], 2, 2, mean_bytes);
        assert_eq!(levels[1], (1, vec![[100, 100]]));
    }
}
