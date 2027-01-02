//! Many crowds at once on one card, each at 60 frames per second. When so many of them keep up, a card with that share of
//! this one's power can show one. Unlike with `slower`, nothing is calculated here, and the card is as busy as a slower one.
//! Each has processors of its own, because they would slow each other down a lot if they shared caches.

use std::error::Error;
use std::io::{BufRead, BufReader, Write, stdin};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dragon_core::TICK;
use protocol::Order;
use render::{Quality, Renderer};

use crate::{DRAWN, PHASES, Scene, Show, Stage, Table};

/// What a copy says when it has loaded, and how often it draws its first picture until then.
const READY: &str = "ready";
const WARM: usize = 40;
/// Ticks until a picture has to be done: one to prepare it, and one to draw it while the next one is prepared.
const LATEST: f64 = 2.0;

/// Starts so many copies with these words, lets all of them begin at the same moment, and sums up what they say.
pub fn start(copies: usize, words: &[String], quality: Quality, scene: Scene, [width, height]: [u32; 2]) -> Result<(), Box<dyn Error>> {
    let mut all = Vec::new();
    for copy in 0..copies {
        let mut child = Command::new(std::env::current_exe()?)
            .args(words)
            .args([format!("{quality:?}").to_lowercase(), format!("one={copy}/{copies}")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let says = BufReader::new(child.stdout.take().ok_or("a copy that says nothing")?);
        all.push((child, says));
    }
    // If one fails, the others get no word to begin and end.
    for (_, says) in &mut all {
        if line(says)? != READY {
            return Err("one of the copies did not load".into());
        }
    }
    for (child, _) in &mut all {
        child.stdin.as_mut().ok_or("a copy that does not listen")?.write_all(b"begin\n")?;
    }
    println!("\n{copies} times at once, {quality:?} at {width}x{height}, each at 60 frames per second. Least and most of all copies");
    println!(
        "{:14}{:>16}{:>18}{:>16}{:>20}{:>9}{:>16}{:>8}",
        "", "frames/s", "done in time, %", "usual, ms", "slowest twentieth", "worst", "scale", "least"
    );
    let mut rows = vec![Vec::new(); PHASES.len()];
    for (child, says) in &mut all {
        for row in &mut rows {
            row.push(line(says)?.split(' ').map(str::parse).collect::<Result<Vec<f64>, _>>()?);
        }
        end(child)?;
    }
    for (name, row) in scene.phases().iter().zip(&rows) {
        let least = |i: usize| row.iter().map(|copy| copy[i]).fold(f64::INFINITY, f64::min);
        let most = |i: usize| row.iter().map(|copy| copy[i]).fold(0.0, f64::max);
        println!(
            "{name:14}{:>8.1}{:>8.1}{:>10.1}{:>8.1}{:>8.1}{:>8.1}{:>11.1}{:>9.1}{:>9.1}{:>8.2}{:>8.2}{:>8.2}",
            least(0),
            most(0),
            least(1),
            most(1),
            least(2),
            most(2),
            least(3),
            most(3),
            most(4),
            least(5),
            most(5),
            least(6)
        );
    }
    Ok(())
}

fn line(says: &mut BufReader<ChildStdout>) -> Result<String, Box<dyn Error>> {
    let mut line = String::new();
    says.read_line(&mut line)?;
    Ok(line.trim().into())
}

fn end(child: &mut Child) -> Result<(), Box<dyn Error>> {
    if child.wait()?.success() { Ok(()) } else { Err("one of the copies failed".into()) }
}

/// Keeps this copy on processors next to each other, which share a cache. There is one part more than copies, for everything
/// else that runs. It uses `most` of them, as a smaller processor would have. Only a job holds all of its threads there, and
/// those of the graphics driver, too.
#[cfg(windows)]
fn stay_apart(copy: u32, copies: u32, most: u32) -> std::io::Result<()> {
    use std::ptr::null;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectGroupInformationEx, SetInformationJobObject,
    };
    use windows_sys::Win32::System::SystemInformation::GROUP_AFFINITY;
    use windows_sys::Win32::System::Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, GetCurrentProcess};
    // SAFETY: These only read numbers.
    let (all, group) = unsafe { (GetActiveProcessorCount(ALL_PROCESSOR_GROUPS), GetActiveProcessorCount(0)) };
    let each = 1 << (all / (copies + 1)).clamp(1, usize::BITS).ilog2();
    let first = copy * each;
    let mask = (usize::MAX >> (usize::BITS - most.clamp(1, each))) << (first % group);
    let place = GROUP_AFFINITY { Mask: mask, Group: (first / group) as u16, Reserved: [0; 3] };
    // SAFETY: The job has no name, it reads the one place that it gets, and it ends with this program.
    let good = unsafe {
        let job = CreateJobObjectW(null(), null());
        let size = size_of::<GROUP_AFFINITY>() as u32;
        SetInformationJobObject(job, JobObjectGroupInformationEx, (&raw const place).cast(), size) != 0
            && AssignProcessToJobObject(job, GetCurrentProcess()) != 0
    };
    if good { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// Other systems have to do that themselves.
#[cfg(not(windows))]
fn stay_apart(_: u32, _: u32, _: u32) -> std::io::Result<()> {
    Ok(())
}

/// One of the copies, as `number/copies`. As in the game, the card draws a picture while the processor prepares the next one.
/// The drawing scale follows the time until a picture is done, with all that the other copies do in between.
pub fn one(which: &str, most: u32, show: &Show, sent: &[Vec<Order>]) -> Result<(), Box<dyn Error>> {
    let (copy, copies) = which.split_once('/').ok_or("only `together` starts these")?;
    let copies = copies.parse()?;
    // Alone, it has the whole processor, as the game does.
    if copies > 1 || most < u32::MAX {
        stay_apart(copy.parse()?, copies, most)?;
    }
    let mut stage = Stage::new(show)?;
    let mut renderer = Renderer::for_pictures(show.size, show.assets, &stage.game.scene, show.quality.into())?;
    renderer.wait_for_land(false);
    // Pictures always have the full scale, and the game does not.
    renderer.change(show.quality.into());
    // Nobody reads how long the processor takes.
    let mut table = Table::default();
    for (tick, all) in sent.iter().enumerate().take(DRAWN) {
        stage.pass(show, tick, all, &mut table);
    }
    let first = stage.pass(show, DRAWN, &sent[DRAWN], &mut table);
    for _ in 0..WARM {
        stage.draw(&mut renderer, &first);
        renderer.wait();
    }
    println!("{READY}");
    if stdin().read_line(&mut String::new())? == 0 {
        return Ok(());
    }

    let begin = Instant::now();
    let now = || begin.elapsed().as_secs_f64();
    let mut phases = vec![Phase::default(); PHASES.len()];
    let mut due = 0.0;
    let mut last = Drawn::new(renderer, DRAWN, due, now());
    for (tick, all) in sent.iter().enumerate().skip(DRAWN + 1) {
        due += TICK;
        thread::sleep(Duration::from_secs_f64((due - now()).max(0.0)));
        let shown = stage.pass(show, tick, all, &mut table);
        // Whoever comes too late misses frames, and everything after it is shown later.
        let missed;
        (renderer, missed) = last.end(begin, &mut phases)?;
        due += TICK * missed;
        let start = now();
        stage.draw(&mut renderer, &shown);
        last = Drawn::new(renderer, tick, due, start);
    }
    last.end(begin, &mut phases)?;
    phases.iter_mut().for_each(Phase::print);
    Ok(())
}

/// A picture that the card works on.
struct Drawn {
    /// Gives the renderer back when it is done, and says when that was.
    waits: JoinHandle<(Renderer, Instant)>,
    tick: usize,
    scale: f64,
    /// Seconds since all began: when it should have begun, and when the renderer got it.
    due: f64,
    start: f64,
}

impl Drawn {
    fn new(renderer: Renderer, tick: usize, due: f64, start: f64) -> Self {
        let scale = f64::from(renderer.scale());
        let waits = thread::spawn(move || {
            renderer.wait();
            (renderer, Instant::now())
        });
        Self { waits, tick, scale, due, start }
    }

    /// Waits until it is done, and gives the renderer back and how many frames it came too late.
    fn end(self, begin: Instant, phases: &mut [Phase]) -> Result<(Renderer, f64), Box<dyn Error>> {
        let (mut renderer, done) = self.waits.join().map_err(|_| "the card stopped")?;
        let done = (done - begin).as_secs_f64();
        let took = (done - self.start) * 1000.0;
        renderer.took = Some(took as f32);
        let missed = ((done - self.due) / TICK - LATEST).ceil().max(0.0);
        if let Some(phase) = PHASES.iter().position(|ticks| ticks.contains(&self.tick)) {
            phases[phase].add(took, self.scale, missed);
        }
        Ok((renderer, missed))
    }
}

#[derive(Clone, Default)]
struct Phase {
    times: Vec<f64>,
    scales: Vec<f64>,
    /// Frames of the screen that had nothing new to show, and pictures that were the reason.
    missed: f64,
    late: f64,
}

impl Phase {
    fn add(&mut self, time: f64, scale: f64, missed: f64) {
        self.times.push(time);
        self.scales.push(scale);
        self.missed += missed;
        self.late += f64::from(missed > 0.0);
    }

    fn print(&mut self) {
        let count = self.times.len() as f64;
        self.times.sort_by(f64::total_cmp);
        self.scales.sort_by(f64::total_cmp);
        let at = |values: &[f64], share: f64| values[((values.len() - 1) as f64 * share) as usize];
        println!(
            "{} {} {} {} {} {} {}",
            count / (count + self.missed) / TICK,
            100.0 * (1.0 - self.late / count),
            at(&self.times, 0.5),
            at(&self.times, 0.95),
            at(&self.times, 1.0),
            at(&self.scales, 0.5),
            self.scales[0]
        );
    }
}
