//! Learning by trying: proximal policy optimization (Schulman and others, 2017).

use std::path::Path;
use std::time::Instant;

use dragon_core::{lerp, smoothstep};
use flight::Mind;
use flight::dragon::{WILLS, will};
use flight::mind::{Net, SENSES, TURNED, mirror};
use rayon::prelude::*;

use crate::school::{Dice, End, Pupil, TASKS};

/// Cores that learn. Some stay free, so that the computer can still be used.
const WORKERS: usize = 48;
const PUPILS: usize = 48 * 48;
/// Decisions of each pupil between two lessons.
const TRIES: usize = 64;
const BATCH: usize = 12288;
const ROUNDS: usize = 4;
/// How much the next reward counts compared with this one. Dragons look about three seconds ahead.
const LATER: f32 = 0.988;
const BLEND: f32 = 0.95;
const CLIP: f32 = 0.2;
/// By how much a lesson should change them.
const CHANGE: f32 = 0.011;
/// How much of each lesson goes into the mind that is kept. It is the mean over about the last minute, because
/// from one lesson to the next they get better at one thing and worse at another.
const SHARE: f32 = 0.01;

fn add(sum: &mut [f32], more: &[f32], x: f32) {
    for (s, d) in sum.iter_mut().zip(more) {
        *s += d * x;
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut parts = [0.0f32; 32];
    let ((x, x_rest), (y, y_rest)) = (a.as_chunks::<32>(), b.as_chunks::<32>());
    let rest: f32 = x_rest.iter().zip(y_rest).map(|(x, y)| x * y).sum();
    for (x, y) in x.iter().zip(y) {
        for i in 0..32 {
            parts[i] += x[i] * y[i];
        }
    }
    parts.iter().sum::<f32>() + rest
}

/// Goes back through a network. `slopes` holds, at its end, how the loss changes with what came out.
/// Adds to `sum` how it changes with each weight.
fn back(net: &Net, cells: &[f32], slopes: &mut [f32], sum: &mut [f32]) {
    let (mut end, mut last) = (cells.len(), net.weights.len());
    for layer in (0..net.sizes.len() - 1).rev() {
        let (from, to) = (net.sizes[layer], net.sizes[layer + 1]);
        let middle = end - to;
        let begin = middle - from;
        let first = last - (from + 1) * to;
        let (before, after) = slopes[begin..end].split_at_mut(from);
        for (s, d) in sum[last - to..last].iter_mut().zip(after.iter()) {
            *s += d;
        }
        let links = net.weights[first..last - to].chunks_exact(to);
        let sums = sum[first..last - to].chunks_exact_mut(to);
        for (((&x, slope), links), sums) in cells[begin..middle].iter().zip(before).zip(links).zip(sums) {
            add(sums, after, x);
            if layer > 0 {
                let rest = 1.0 - x * x;
                *slope = dot(links, after) * rest * rest.sqrt();
            }
        }
        (end, last) = (middle, first);
    }
}

fn fresh(sizes: Vec<usize>, dice: &mut Dice, last: f32) -> Net {
    let mut weights = Vec::with_capacity(Net::count(&sizes));
    for (layer, pair) in sizes.windows(2).enumerate() {
        let wide = if layer + 2 == sizes.len() { last } else { 1.0 } / (pair[0] as f32).sqrt();
        weights.extend((0..pair[0] * pair[1]).map(|_| dice.bell() * wide));
        weights.extend((0..pair[1]).map(|_| 0.0));
    }
    Net { sizes, weights }
}

/// Follows slopes downhill with a pace of its own for each weight (Kingma and Ba, 2015).
#[derive(Clone, Default)]
struct Steps {
    mean: Vec<f32>,
    square: Vec<f32>,
    count: i32,
}

impl Steps {
    fn step(&mut self, weights: &mut [f32], slopes: &[f32], pace: f32) {
        self.mean.resize(weights.len(), 0.0);
        self.square.resize(weights.len(), 0.0);
        self.count += 1;
        let (a, b) = (1.0 - 0.9f32.powi(self.count), 1.0 - 0.999f32.powi(self.count));
        for (((w, &d), m), s) in weights.iter_mut().zip(slopes).zip(&mut self.mean).zip(&mut self.square) {
            *m += (d - *m) * 0.1;
            *s += (d * d - *s) * 0.001;
            *w -= pace * (*m / a) / ((*s / b).sqrt() + 1e-6);
        }
    }
}

/// All that is kept from one lesson to the next.
struct Progress {
    mind: Mind,
    /// How much they try something else than what they think is best.
    curious: [f32; WILLS],
    /// Guesses what is still to come.
    guess: Net,
    steps: [Steps; 3],
    pace: f32,
    seen: f64,
    spread: [f32; SENSES],
    lessons: u64,
}

impl Progress {
    fn new() -> Self {
        let mut dice = Dice(7);
        let mut net = fresh(vec![SENSES, 160, 128, WILLS], &mut dice, 0.02);
        // They begin with beating wings. It is easier to learn when to stop than to find out how to start.
        let last = net.weights.len() - WILLS;
        for (will, first) in [(will::STROKE, 1.1), (will::TEMPO, 0.6), (will::PITCH, 0.5), (will::RAISE, -0.3)] {
            net.weights[last + will] = first;
        }
        Self {
            mind: Mind { net, middle: [0.0; SENSES], scale: [1.0; SENSES] },
            curious: [-1.1; WILLS],
            guess: fresh(vec![SENSES, 256, 128, 1], &mut dice, 0.1),
            steps: Default::default(),
            pace: 3e-4,
            seen: 0.0,
            spread: [1.0; SENSES],
            lessons: 0,
        }
    }

    fn numbers(&mut self) -> Vec<&mut [f32]> {
        let [a, b, c] = &mut self.steps;
        let mut all: Vec<&mut [f32]> = vec![
            &mut self.mind.net.weights,
            &mut self.mind.middle,
            &mut self.mind.scale,
            &mut self.spread,
            &mut self.curious,
            &mut self.guess.weights,
        ];
        for steps in [a, b, c] {
            all.push(&mut steps.mean);
            all.push(&mut steps.square);
        }
        all
    }

    fn save(&mut self, path: &Path) {
        let mut bytes: Vec<u8> = Vec::new();
        bytes.extend(self.seen.to_le_bytes());
        bytes.extend(self.lessons.to_le_bytes());
        bytes.extend(self.pace.to_le_bytes());
        bytes.extend(self.steps[0].count.to_le_bytes());
        for part in self.numbers() {
            bytes.extend(part.iter().flat_map(|x| x.to_le_bytes()));
        }
        if let Err(error) = std::fs::write(path, bytes) {
            eprintln!("could not save the progress: {error}");
        }
    }

    fn load(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        let mut this = Self::new();
        for (steps, count) in this.steps.iter_mut().zip([this.mind.net.weights.len(), this.guess.weights.len(), WILLS]) {
            steps.mean.resize(count, 0.0);
            steps.square.resize(count, 0.0);
        }
        this.seen = f64::from_le_bytes(bytes.get(0..8)?.try_into().ok()?);
        this.lessons = u64::from_le_bytes(bytes.get(8..16)?.try_into().ok()?);
        this.pace = f32::from_le_bytes(bytes.get(16..20)?.try_into().ok()?);
        let count = i32::from_le_bytes(bytes.get(20..24)?.try_into().ok()?);
        this.steps.iter_mut().for_each(|steps| steps.count = count);
        let mut rest = bytes[24..].as_chunks().0.iter().map(|b| f32::from_le_bytes(*b));
        if rest.len() != this.numbers().iter().map(|part| part.len()).sum::<usize>() {
            return None;
        }
        for part in this.numbers() {
            part.iter_mut().for_each(|x| *x = rest.next().unwrap_or(0.0));
        }
        Some(this)
    }
}

/// One decision, and what came of it.
#[derive(Clone)]
struct Try {
    senses: [f32; SENSES],
    answer: [f32; WILLS],
    likely: f32,
    guess: f32,
    /// How much better it went than expected, and what there was to gain in all.
    better: f32,
    gain: f32,
}

fn value(guess: &Net, senses: &[f32; SENSES], cells: &mut Vec<f32>) -> f32 {
    cells.resize(guess.cells(), 0.0);
    cells[..SENSES].copy_from_slice(senses);
    guess.run(cells);
    cells[cells.len() - 1]
}

fn likely(answer: &[f32; WILLS], best: &[f32; WILLS], curious: &[f32; WILLS]) -> f32 {
    (0..WILLS)
        .map(|i| {
            let z = (answer[i] - best[i]) * (-curious[i]).exp();
            -0.5 * z * z - curious[i]
        })
        .sum()
}

/// What a round of tries looked like, for the log.
#[derive(Clone, Copy, Default)]
struct Report {
    reward: f32,
    ends: [[u32; 3]; TASKS],
    landing: f32,
}

fn practice(pupil: &mut Pupil, progress: &Progress, tries: &mut [Try]) -> Report {
    let mut report = Report::default();
    let (mut cells, mut more) = (Vec::new(), Vec::new());
    let mut rewards = [(0.0f32, 0.0f32, false); TRIES];
    let mind = &progress.mind;
    for (i, one) in tries.iter_mut().enumerate() {
        one.senses = pupil.senses();
        let best = mind.answer(&one.senses, &mut cells);
        one.answer = std::array::from_fn(|i| best[i] + pupil.dice.bell() * progress.curious[i].exp());
        one.likely = likely(&one.answer, &best, &progress.curious);
        one.guess = value(&progress.guess, &mind.level(&one.senses), &mut more);
        let task = pupil.task as usize;
        let (reward, end) = pupil.act(&one.answer);
        report.reward += reward;
        let mut after = 0.0;
        match end {
            End::No => {}
            End::Time => {
                after = value(&progress.guess, &mind.level(&pupil.senses()), &mut more);
                report.ends[task][0] += 1;
            }
            End::Crash => report.ends[task][1] += 1,
            End::Landed => {
                report.ends[task][2] += 1;
                report.landing += reward;
            }
        }
        if end != End::No {
            pupil.start();
        }
        rewards[i] = (reward, after, end != End::No);
    }
    // What came later says how good each decision was.
    let mut next = value(&progress.guess, &mind.level(&pupil.senses()), &mut more);
    let mut better = 0.0;
    for (one, (reward, after, ended)) in tries.iter_mut().zip(rewards).rev() {
        if ended {
            (next, better) = (after, 0.0);
        }
        better = reward + LATER * next - one.guess + LATER * BLEND * better;
        one.better = better;
        one.gain = better + one.guess;
        next = one.guess;
    }
    report
}

/// The desk of one worker: how the loss changes with each weight, summed over some tries, and space to work.
struct Desk {
    mind: Vec<f32>,
    guess: Vec<f32>,
    curious: [f32; WILLS],
    change: f32,
    wrong: f32,
    space: [Vec<f32>; 5],
}

impl Desk {
    fn new(progress: &Progress) -> Self {
        let (mind, guess) = (&progress.mind.net, &progress.guess);
        Self {
            mind: vec![0.0; mind.weights.len()],
            guess: vec![0.0; guess.weights.len()],
            curious: [0.0; WILLS],
            change: 0.0,
            wrong: 0.0,
            space: [mind.cells(), mind.cells(), mind.cells(), guess.cells(), guess.cells()].map(|count| vec![0.0; count]),
        }
    }
}

fn study(progress: &Progress, tries: &[Try], picks: &[u32], out: &mut Desk) {
    out.mind.fill(0.0);
    out.guess.fill(0.0);
    (out.curious, out.change, out.wrong) = ([0.0; WILLS], 0.0, 0.0);
    let (mind, guess) = (&progress.mind, &progress.guess);
    let count = mind.net.cells();
    let [one, two, slopes, cells, down] = &mut out.space;
    let narrow: [f32; WILLS] = std::array::from_fn(|i| (-2.0 * progress.curious[i]).exp());
    for &pick in picks {
        let this = &tries[pick as usize];
        let level = mind.level(&this.senses);
        one[..SENSES].copy_from_slice(&level);
        mind.net.run(one);
        two[..SENSES].copy_from_slice(&mind.level(&mirror(&this.senses)));
        mind.net.run(two);
        let first = count - WILLS;
        let best: [f32; WILLS] = std::array::from_fn(|i| 0.5 * (one[first + i] + TURNED[i] * two[first + i]));
        let log = likely(&this.answer, &best, &progress.curious) - this.likely;
        let ratio = log.exp();
        out.change += ratio - 1.0 - log;
        let clipped = (ratio > 1.0 + CLIP && this.better > 0.0) || (ratio < 1.0 - CLIP && this.better < 0.0);
        if !clipped {
            let push = -this.better * ratio;
            let slope: [f32; WILLS] = std::array::from_fn(|i| push * (this.answer[i] - best[i]) * narrow[i]);
            for i in 0..WILLS {
                out.curious[i] += push * ((this.answer[i] - best[i]).powi(2) * narrow[i] - 1.0);
                slopes[first + i] = 0.5 * slope[i];
            }
            back(&mind.net, one, slopes, &mut out.mind);
            for i in 0..WILLS {
                slopes[first + i] = 0.5 * TURNED[i] * slope[i];
            }
            back(&mind.net, two, slopes, &mut out.mind);
        }
        cells[..SENSES].copy_from_slice(&level);
        guess.run(cells);
        let wrong = cells[cells.len() - 1] - this.gain;
        out.wrong += wrong * wrong;
        *down.last_mut().unwrap() = wrong.clamp(-2.0, 2.0);
        back(guess, cells, down, &mut out.guess);
    }
}

/// Adds up what all workers found.
fn gather<'a>(desks: &'a [Desk], part: impl Fn(&'a Desk) -> &'a [f32] + Sync, sum: &mut [f32]) {
    const PIECE: usize = 4096;
    sum.par_chunks_mut(PIECE).enumerate().for_each(|(i, sum)| {
        sum.fill(0.0);
        for desk in desks {
            let from = &part(desk)[i * PIECE..];
            sum.iter_mut().zip(from).for_each(|(a, b)| *a += b);
        }
    });
}

/// Makes slopes a mean, and none too steep.
fn tame(slopes: &mut [f32], count: f32, most: f32) {
    slopes.iter_mut().for_each(|x| *x /= count);
    let steep = slopes.iter().map(|x| x * x).sum::<f32>().sqrt();
    if steep > most {
        slopes.iter_mut().for_each(|x| *x *= most / steep);
    }
}

pub fn learn(minutes: f32, path: &Path, result: &Path) {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(WORKERS).build().expect("no threads");
    pool.install(|| lessons(minutes, path, result));
}

fn lessons(minutes: f32, path: &Path, result: &Path) {
    let start = Instant::now();
    let mut progress = Progress::load(path).unwrap_or_else(Progress::new);
    println!("starts after {} lessons", progress.lessons);
    // Whoever trains again changed the body or the score, so it should try more for a while.
    progress.curious.iter_mut().for_each(|x| *x = x.max(-1.2));
    let seed = progress.lessons.wrapping_mul(0x5851_F42D) + 1;
    let mut pupils: Vec<Pupil> = (0..PUPILS as u64).into_par_iter().map(|i| Pupil::new((seed << 20) + i * 7919)).collect();
    let empty = Try { senses: [0.0; SENSES], answer: [0.0; WILLS], likely: 0.0, guess: 0.0, better: 0.0, gain: 0.0 };
    let mut tries = vec![empty; PUPILS * TRIES];
    let mut order: Vec<u32> = (0..tries.len() as u32).collect();
    let mut dice = Dice(seed ^ 0xABCD);
    let mut desks: Vec<Desk> = (0..WORKERS).map(|_| Desk::new(&progress)).collect();
    let (mut mind, mut guess) = (vec![0.0; progress.mind.net.weights.len()], vec![0.0; progress.guess.weights.len()]);
    let mut sum = Report::default();
    let (mut change, mut wrong, mut parts) = (0.0, 0.0, 0.0);
    let mut shown = Instant::now();
    let mut since = 0;
    let mut kept = progress.mind.net.weights.clone();
    loop {
        // Big steps at first, and small ones towards the end to settle.
        let gentle = lerp(1.0, 0.08, smoothstep(0.35, 1.0, start.elapsed().as_secs_f32() / (minutes * 60.0)));
        let report = pupils.par_iter_mut().zip(tries.par_chunks_mut(TRIES)).map(|(pupil, tries)| practice(pupil, &progress, tries)).reduce(
            Report::default,
            |mut a, b| {
                a.reward += b.reward;
                a.landing += b.landing;
                a.ends.as_flattened_mut().iter_mut().zip(b.ends.as_flattened()).for_each(|(a, b)| *a += b);
                a
            },
        );
        sum.reward += report.reward;
        sum.landing += report.landing;
        sum.ends.as_flattened_mut().iter_mut().zip(report.ends.as_flattened()).for_each(|(a, b)| *a += b);

        let count = tries.len() as f32;
        let mean = tries.par_iter().map(|one| one.better).sum::<f32>() / count;
        let wide = (tries.par_iter().map(|one| (one.better - mean).powi(2)).sum::<f32>() / count).sqrt().max(1e-4);
        tries.par_iter_mut().for_each(|one| one.better = ((one.better - mean) / wide).clamp(-6.0, 6.0));

        let mut far = 0.0;
        let mut batches = 0;
        'rounds: for _ in 0..ROUNDS {
            for i in (1..order.len()).rev() {
                order.swap(i, dice.below(i + 1));
            }
            for picks in order.as_chunks::<BATCH>().0 {
                desks.par_iter_mut().zip(picks.par_chunks(BATCH / WORKERS)).for_each(|(desk, picks)| study(&progress, &tries, picks, desk));
                gather(&desks, |desk| &desk.mind, &mut mind);
                gather(&desks, |desk| &desk.guess, &mut guess);
                let mut curious: [f32; WILLS] = std::array::from_fn(|i| desks.iter().map(|desk| desk.curious[i]).sum());
                let changed: f32 = desks.iter().map(|desk| desk.change).sum();
                let missed: f32 = desks.iter().map(|desk| desk.wrong).sum();
                let n = picks.len() as f32;
                tame(&mut mind, n, 0.5);
                tame(&mut guess, n, 0.5);
                curious.iter_mut().for_each(|x| *x = *x / n - 0.0015);
                let pace = progress.pace * gentle;
                let [a, b, c] = &mut progress.steps;
                a.step(&mut progress.mind.net.weights, &mind, pace);
                b.step(&mut progress.guess.weights, &guess, progress.pace.max(3e-4) * gentle);
                c.step(&mut progress.curious, &curious, pace);
                progress.curious.iter_mut().for_each(|x| *x = x.clamp(-3.0, -0.2));
                far += changed / n;
                batches += 1;
                (change, wrong, parts) = (change + changed / n, wrong + missed / n, parts + 1.0);
                if changed / n > CHANGE * 4.0 {
                    break 'rounds;
                }
            }
        }
        let far = far / batches as f32;
        progress.pace = if gentle < 1.0 {
            progress.pace
        } else if far > CHANGE * 1.5 {
            progress.pace / 1.3
        } else if far < CHANGE / 1.5 {
            progress.pace * 1.2
        } else {
            progress.pace
        }
        .clamp(2e-5, 1.2e-3);

        // What is usual, and what is much. It settles after a while.
        if progress.lessons < 600 {
            let some: Vec<&Try> = tries.iter().step_by(37).collect();
            let n = some.len() as f64;
            let share = (n / (progress.seen + n)).max(0.01) as f32;
            for i in 0..SENSES {
                let mean = some.iter().map(|one| one.senses[i]).sum::<f32>() / n as f32;
                let old = progress.mind.middle[i];
                let wide = some.iter().map(|one| (one.senses[i] - old).powi(2)).sum::<f32>() / n as f32;
                progress.mind.middle[i] += (mean - old) * share;
                progress.spread[i] += (wide - progress.spread[i]) * share;
                progress.mind.scale[i] = 1.0 / progress.spread[i].sqrt().max(0.02);
            }
            progress.seen += n;
        }
        kept.iter_mut().zip(&progress.mind.net.weights).for_each(|(kept, new)| *kept += (new - *kept) * SHARE);
        progress.lessons += 1;
        since += 1;

        let over = start.elapsed().as_secs_f32() > minutes * 60.0;
        if shown.elapsed().as_secs_f32() > 20.0 || over {
            let share = |task: usize, end: usize| 100.0 * sum.ends[task][end] as f32 / sum.ends[task].iter().sum::<u32>().max(1) as f32;
            let landed: u32 = sum.ends.iter().map(|ends| ends[2]).sum();
            println!(
                "{:5.1} min, lesson {:5}, {:4.0}k a second: reward {:.4}, crashes follow {:.0}% steer {:.0}% land {:.0}% leap {:.0}%, landed {:.0}% leapt {:.0}% well {:.2}, change {:.4} pace {:.5} wrong {:.3} curious {:.2}",
                start.elapsed().as_secs_f32() / 60.0,
                progress.lessons,
                (since * PUPILS * TRIES) as f32 / shown.elapsed().as_secs_f32() / 1000.0,
                sum.reward / (since * PUPILS * TRIES) as f32,
                share(0, 1),
                share(1, 1),
                share(2, 1),
                share(3, 1),
                share(2, 2),
                share(3, 0),
                sum.landing / landed.max(1) as f32,
                change / parts,
                progress.pace,
                wrong / parts,
                progress.curious.iter().map(|x| x.exp()).sum::<f32>() / WILLS as f32,
            );
            let mut all = [0.0; 10];
            for pupil in &mut pupils {
                all.iter_mut().zip(std::mem::take(&mut pupil.parts)).for_each(|(sum, part)| *sum += part);
            }
            let [count, follow, power, slip, lean, spin, jumps, large, tilt, style] = all;
            let [follow, power, slip, lean, spin, jumps, large, tilt, style] =
                [follow, power, slip, lean, spin, jumps, large, tilt, style].map(|x| x / count);
            println!(
                "      follows {follow:.3}; costs: work {power:.3} slip {slip:.3} lean {lean:.3} spin {spin:.3} jumps {jumps:.3} large {large:.3} tilt {tilt:.3} style {style:.3}"
            );
            (sum, change, wrong, parts, since, shown) = (Report::default(), 0.0, 0.0, 0.0, 0, Instant::now());
            // Whoever goes on another day goes on from what was kept.
            let last = std::mem::replace(&mut progress.mind.net.weights, kept.clone());
            progress.save(path);
            let written = std::fs::write(result, progress.mind.write());
            progress.mind.net.weights = last;
            if let Err(error) = written {
                eprintln!("could not write the result: {error}");
            }
        }
        if over {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The way back through a network agrees with trying each weight.
    #[test]
    fn slopes_are_right() {
        let mut dice = Dice(3);
        let mut net = fresh(vec![5, 7, 6, 2], &mut dice, 1.0);
        let input: Vec<f32> = (0..5).map(|_| dice.bell()).collect();
        let loss = |net: &Net| {
            let mut cells = vec![0.0; net.cells()];
            cells[..5].copy_from_slice(&input);
            net.run(&mut cells);
            (cells[18] * 1.5 - cells[19] * 0.5, cells)
        };
        let (_, cells) = loss(&net);
        let mut slopes = vec![0.0; cells.len()];
        slopes[18..].copy_from_slice(&[1.5, -0.5]);
        let mut sum = vec![0.0; net.weights.len()];
        back(&net, &cells, &mut slopes, &mut sum);
        for i in 0..net.weights.len() {
            let old = net.weights[i];
            net.weights[i] = old + 0.01;
            let more = loss(&net).0;
            net.weights[i] = old - 0.01;
            let less = loss(&net).0;
            net.weights[i] = old;
            let slope = (more - less) / 0.02;
            assert!((slope - sum[i]).abs() < 2e-3 + slope.abs() * 0.01, "weight {i}: {slope} {}", sum[i]);
        }
    }
}
