//! Key poses: what a dragon looks like at the moments that matter, such as the lowest point of a
//! wingbeat or a steep dive. They come from the ontology, and everything between them is blended. See [`crate::soar`].

use defs::{Crashing, Definitions, Dodging, FlightFeel, PoseName, Stamina, Steering, WingPose};
use dragon_core::{lerp, smoothstep};

/// How a flying dragon holds its wings and its body. All angles are in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Key {
    /// How high the arms point above the horizon.
    pub up: f32,
    /// How far they sweep back.
    pub back: f32,
    /// How far the front edge is turned up at the arm, and how much more at the tip.
    pub pitch: f32,
    pub tip: f32,
    /// How far the hands bend up from the arms.
    pub hand: f32,
    /// How far elbow and fingers are open, from 0 to 1.
    pub elbow: f32,
    pub open: f32,
    /// How far the nose points above the way it flies.
    pub nose: f32,
    /// How far the tail bends up.
    pub tail: f32,
    /// How far the legs hang out, from 0 to 1.
    pub legs: f32,
}

impl From<&WingPose> for Key {
    fn from(pose: &WingPose) -> Self {
        let &WingPose { up, back, pitch, tip, hand, elbow, open, nose, tail, legs } = pose;
        Self { up, back, pitch, tip, hand, elbow, open, nose, tail, legs }
    }
}

const PARTS: usize = 10;

impl Key {
    fn parts(&self) -> [f32; PARTS] {
        [self.up, self.back, self.pitch, self.tip, self.hand, self.elbow, self.open, self.nose, self.tail, self.legs]
    }

    fn of([up, back, pitch, tip, hand, elbow, open, nose, tail, legs]: [f32; PARTS]) -> Self {
        Self { up, back, pitch, tip, hand, elbow, open, nose, tail, legs }
    }

    fn with(&self, other: &Self, each: impl Fn(f32, f32) -> f32) -> Self {
        let (a, b) = (self.parts(), other.parts());
        Self::of(std::array::from_fn(|i| each(a[i], b[i])))
    }

    /// The pose between this one and another.
    pub fn mix(&self, other: &Self, share: f32) -> Self {
        self.with(other, |a, b| a + (b - a) * share)
    }

    /// Adds a part of the way from one pose to another.
    pub fn add(&self, from: &Self, to: &Self, share: f32) -> Self {
        self.with(&from.with(to, |a, b| (b - a) * share), |a, b| a + b)
    }
}

/// A moment of a wingbeat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// The share of the beat that is over. 0 is the highest point.
    pub at: f32,
    pub key: Key,
}

/// How a dragon of some age moves, compared with an adult of its size: the young are quicker, bounce more
/// and are more curious. Every number is a factor, but for `springs`, `holds` and `looks`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    /// Steps per second, how high feet go, and the share of a stride that they stand.
    pub steps: f32,
    pub lifts: f32,
    pub stands: f32,
    /// How far hips, back and tail swing with the steps.
    pub sways: f32,
    /// How quickly it turns and starts on the ground.
    pub turns: f32,
    /// How far the body springs up and down in a trot, compared with the length of the model.
    pub springs: f32,
    /// How much higher it holds neck and tail on the ground, in degrees.
    pub holds: f32,
    /// How much it looks around and fidgets when it stands.
    pub looks: f32,
    /// Wingbeats per second, how far the body rises with them, and how quickly it leans into a turn.
    pub beats: f32,
    pub heaves: f32,
    pub rolls: f32,
}

impl Manner {
    /// Adults move like this.
    pub const GROWN: Self = Self {
        steps: 1.0,
        lifts: 1.0,
        stands: 1.0,
        sways: 1.0,
        turns: 1.0,
        springs: 0.0,
        holds: 0.0,
        looks: 0.0,
        beats: 1.0,
        heaves: 1.0,
        rolls: 1.0,
    };
}

/// All that a dragon on key poses needs to know: how it holds itself, and how it moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Poses {
    /// Wings that carry it at its usual speed. The other poses are compared with this one.
    pub glide: Key,
    /// As slow as wings can carry it.
    pub slow: Key,
    /// Faster than it can fly level.
    pub fast: Key,
    /// A dive with wings that are half closed, a fall with closed ones, and wings that pull out of it with
    /// all they can carry.
    pub dive: Key,
    pub stoop: Key,
    pub pull: Key,
    /// Stopping in the air, and standing there.
    pub brake: Key,
    pub hover: Key,
    /// The wing that goes down, and the one that goes up, while it leans into a turn.
    pub sinks: Key,
    pub rises: Key,
    /// On the ground: closed wings, wings that are ready for a leap, and wings that brake after a landing.
    pub folded: Key,
    pub ready: Key,
    pub halt: Key,
    /// A whole strong wingbeat.
    pub beat: Vec<Moment>,
    /// Where in a beat the wings pass the glide on their way up.
    pub passes: f32,
    /// How far the wings bend up, in degrees, when they carry twice the weight.
    pub gives: f32,
    /// How far the body rises and falls in a strong beat, compared with the length of the model.
    pub heaves: f32,
    /// How the youngest dragons move.
    pub young: Manner,
    /// What the keys mean, and how hard it goes for that.
    pub feel: FlightFeel,
    pub steering: Steering,
    pub stamina: Stamina,
    pub dodging: Dodging,
    /// So fast into something, in units, it loses hold of itself. See [`crate::crash`].
    pub tumbles: f32,
    /// What else happens to it then.
    pub crashing: Crashing,
}

impl Poses {
    pub fn new(defs: &Definitions) -> Self {
        // The build makes sure that there is one for each name, in their order.
        let key = |name: PoseName| Key::from(&defs.key_poses[name as usize].wings);
        let (beat, youth) = (&defs.wingbeat, &defs.youth);
        let mut moments: Vec<_> = beat.moments.iter().map(|moment| Moment { at: moment.at, key: Key::from(&moment.wings) }).collect();
        // While somebody tunes them, one may pass another.
        moments.sort_by(|a, b| a.at.total_cmp(&b.at));
        Self {
            glide: key(PoseName::Glide),
            slow: key(PoseName::Slow),
            fast: key(PoseName::Fast),
            dive: key(PoseName::Dive),
            stoop: key(PoseName::Stoop),
            pull: key(PoseName::Pull),
            brake: key(PoseName::Brake),
            hover: key(PoseName::Hover),
            sinks: key(PoseName::Sinks),
            rises: key(PoseName::Rises),
            folded: key(PoseName::Folded),
            ready: key(PoseName::Ready),
            halt: key(PoseName::Halt),
            beat: moments,
            passes: beat.passes_at,
            gives: beat.gives,
            heaves: beat.heaves,
            young: Manner {
                steps: youth.steps_faster,
                lifts: youth.lifts_feet,
                stands: youth.stands_longer,
                sways: youth.sways,
                turns: youth.turns_faster,
                springs: youth.springs,
                holds: youth.holds_higher,
                looks: youth.looks_around,
                beats: youth.beats_faster,
                heaves: youth.heaves_more,
                rolls: youth.rolls_faster,
            },
            feel: defs.flight_feel,
            steering: defs.steering,
            stamina: defs.stamina,
            dodging: defs.dodging,
            tumbles: defs.crash_harm.crash_tumbles,
            crashing: defs.crashing,
        }
    }

    /// Seconds that its strength lasts at full power, and that it needs to come back at rest.
    pub(crate) fn lasts(&self) -> [f32; 2] {
        [self.stamina.strength_lasts, self.stamina.strength_returns]
    }

    /// How a dragon moves that has this share of the length of an adult. A hatchling has about half of it.
    pub fn manner(&self, growth: f32) -> Manner {
        let young = smoothstep(1.0, 0.45, growth);
        let (from, to) = (Manner::GROWN, &self.young);
        let mix = |from: f32, to: f32| lerp(from, to, young);
        Manner {
            steps: mix(from.steps, to.steps),
            lifts: mix(from.lifts, to.lifts),
            stands: mix(from.stands, to.stands),
            sways: mix(from.sways, to.sways),
            turns: mix(from.turns, to.turns),
            springs: mix(from.springs, to.springs),
            holds: mix(from.holds, to.holds),
            looks: mix(from.looks, to.looks),
            beats: mix(from.beats, to.beats),
            heaves: mix(from.heaves, to.heaves),
            rolls: mix(from.rolls, to.rolls),
        }
    }

    /// The pose at a time of the wingbeat, on a smooth curve through all its moments.
    pub fn beating(&self, at: f32) -> Key {
        let count = self.beat.len();
        let at = at.rem_euclid(1.0);
        let next = self.beat.iter().position(|moment| moment.at > at).unwrap_or(count);
        // The moment number `next + i - 2`, around the clock.
        let near = |i: usize| {
            let i = (next + count + i - 2) as i32;
            let (round, i) = (i.div_euclid(count as i32) - 1, i.rem_euclid(count as i32) as usize);
            (self.beat[i].at + round as f32, self.beat[i].key.parts())
        };
        let [a, b, c, d] = [near(0), near(1), near(2), near(3)];
        let apart = |from: f32, to: f32| (to - from).max(1e-4);
        let long = apart(b.0, c.0);
        let t = (at - b.0) / long;
        let (t2, t3) = (t * t, t * t * t);
        Key::of(std::array::from_fn(|i| {
            // How fast it changes at a moment, from the moments on both sides.
            let slope =
                |p: f32, q: f32, r: f32, before: f32, after: f32| ((q - p) / before * after + (r - q) / after * before) / (before + after);
            let (start, end) = (slope(a.1[i], b.1[i], c.1[i], apart(a.0, b.0), long), slope(b.1[i], c.1[i], d.1[i], long, apart(c.0, d.0)));
            b.1[i] * (2.0 * t3 - 3.0 * t2 + 1.0) + c.1[i] * (3.0 * t2 - 2.0 * t3) + (start * (t3 - 2.0 * t2 + t) + end * (t3 - t2)) * long
        }))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn poses() -> Poses {
        Poses::new(&Definitions::read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"))).unwrap())
    }

    #[test]
    fn a_beat_goes_through_its_moments_and_has_no_corner() {
        let poses = poses();
        for moment in &poses.beat {
            let key = poses.beating(moment.at);
            assert!((key.up - moment.key.up).abs() < 1e-3 && (key.elbow - moment.key.elbow).abs() < 1e-4, "{key:?}");
        }
        let step = 1e-3;
        let speed = |at: f32| (poses.beating(at + step).up - poses.beating(at).up) / step;
        for i in 0..1000 {
            let at = i as f32 * step;
            assert!((speed(at + step) - speed(at)).abs() < 25.0, "a corner at {at}: {} {}", speed(at), speed(at + step));
            let key = poses.beating(at);
            assert!((0.0..=1.05).contains(&key.elbow) && (0.0..=1.05).contains(&key.open), "{at}: {key:?}");
        }
    }

    #[test]
    fn whoever_grows_up_moves_more_and_more_like_an_adult() {
        let poses = poses();
        assert_eq!(poses.manner(1.0), Manner::GROWN);
        assert_eq!(poses.manner(0.4), poses.young);
        let steps = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0].map(|growth| poses.manner(growth).steps);
        assert!(steps.is_sorted_by(|a, b| a > b), "{steps:?}");
    }

    #[test]
    fn where_a_beat_passes_the_glide_it_is_at_the_height_of_the_glide() {
        let poses = poses();
        let key = poses.beating(poses.passes);
        assert!((key.up - poses.glide.up).abs() < 4.0, "{} and {}", key.up, poses.glide.up);
        assert!(poses.beating(poses.passes + 0.02).up > key.up);
    }
}
