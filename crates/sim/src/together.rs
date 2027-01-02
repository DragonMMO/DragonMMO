//! Work that all threads share.
//!
//! It goes to the same threads that run the systems. With threads of its own, both could wait for each other for ever: a
//! system for free threads, and those for the end of other worlds that they run, as they do in tests and measurements.

use bevy_tasks::{ComputeTaskPool, TaskPool};

/// Parts for each thread, so that one with much to do doesn't make all others wait.
const PARTS: usize = 3;

/// What `each` makes of every one of these, in the same order. A thread takes at least `least` of them.
pub(crate) fn together<T: Sync, R: Send + 'static>(all: &[T], least: usize, each: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let Some((pool, size)) = shared(all.len(), least) else { return all.iter().map(each).collect() };
    let each = &each;
    let parts = pool.scope(|scope| {
        all.chunks(size).for_each(|part| scope.spawn(async move { part.iter().map(each).collect::<Vec<_>>() }));
    });
    parts.into_iter().flatten().collect()
}

/// The same for changing each of them.
pub(crate) fn change_together<T: Send>(all: &mut [T], least: usize, each: impl Fn(&mut T) + Sync) {
    let Some((pool, size)) = shared(all.len(), least) else { return all.iter_mut().for_each(each) };
    let each = &each;
    pool.scope(|scope| all.chunks_mut(size).for_each(|part| scope.spawn(async move { part.iter_mut().for_each(each) })));
}

/// The threads and how many each of them takes at a time, or nothing if one alone is as quick.
fn shared(count: usize, least: usize) -> Option<(&'static TaskPool, usize)> {
    if count < least * 2 {
        return None;
    }
    let pool: &TaskPool = ComputeTaskPool::get_or_init(TaskPool::default);
    let threads = pool.thread_num();
    (threads > 1).then(|| (pool, count.div_ceil(threads * PARTS).max(least)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_done_once_and_in_order() {
        for count in [0, 1, 7, 8, 9, 1000] {
            let all: Vec<usize> = (0..count).collect();
            assert_eq!(together(&all, 4, |i| i * 3), all.iter().map(|i| i * 3).collect::<Vec<_>>());
            let mut changed = all.clone();
            change_together(&mut changed, 4, |i| *i += 5);
            assert_eq!(changed, all.iter().map(|i| i + 5).collect::<Vec<_>>());
        }
    }

    /// All threads of another pool wait for work in this one, which waits for none of them.
    #[test]
    fn nobody_waits_for_ever() {
        use rayon::prelude::*;
        let all: Vec<usize> = (0..64).collect();
        let sums = (0..2000).into_par_iter().map(|_| together(&all, 4, |i| together(&all, 4, |j| i * j).len()).len());
        assert!(sums.all(|count| count == 64));
    }
}
