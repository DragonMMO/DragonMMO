//! Offline camera and direction for the trailer. Run from the project root, e.g.
//! cargo run --release -p tools --example trailer -- target/rushes 960 scout
//! Replace scout with render to pipe 60 Hz footage to ffmpeg. Optional shot numbers follow.
#[allow(dead_code)]
#[path = "../../client/src/eye.rs"]
mod eye;
#[path = "../src/picture.rs"]
mod picture;
#[allow(unused)]
#[path = "../../sim/src/place.rs"]
mod place;
#[allow(dead_code)]
#[path = "../../client/src/tuning.rs"]
mod tuning;

use defs::{Definitions, LookoutDragon};
use flight::{
    Anatomy, Around, Dragon, Floor, Pose, Poses, Steer,
    anatomy::{TAIL, WING},
};
use glam::{Affine3A, DVec3, Quat, Vec3};
use render::{Camera, Frame, Renderer, Scene};
use rig::{Motion, Rig};
use std::{
    error::Error,
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
};
use world::{island::Island, skin::Skin, trunks::Trunks};

// Shot 9 is the five-second alternate opening. It replaces shots 0-2.
const FRAMES: [i32; 10] = [240, 150, 180, 210, 270, 270, 210, 180, 330, 300];
const DT: f32 = 1.0 / 60.0;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn ease(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn shot_camera(eye: DVec3, at: DVec3, view: f32) -> Camera {
    let aim = (at - eye).as_vec3().normalize();
    Camera { eye, yaw: aim.x.atan2(-aim.z), pitch: aim.y.asin(), roll: 0.0, view: view.to_radians() }
}

// Tread computes idle glances, shifts, wing adjustments and tail motion on level
// ground. Add only its change since frame zero to the authored, rock-specific
// pose. This leaves the original world-space paw targets intact for rig IK.
struct Level;
impl Around for Level {
    fn floor(&self, _: DVec3) -> Floor {
        Floor { height: 0.0, up: Vec3::Y }
    }
}

// The lookout actors are miniatures. Sample the ledge in their local units
// so the normal ground solver plants each paw on the visible grass.
struct Ledge<'a> {
    island: &'a Island,
    origin: DVec3,
    scale: f64,
}

impl Around for Ledge<'_> {
    fn floor(&self, at: DVec3) -> Floor {
        let p = self.origin + at * self.scale;
        let top = |p: DVec3| self.island.floor(p.with_y(self.origin.y + 1.));
        let slope = |axis: DVec3| ((top(p + axis * 0.12) - top(p - axis * 0.12)) / 0.24) as f32;
        let up = Vec3::new(-slope(DVec3::X), 1., -slope(DVec3::Z)).normalize();
        Floor { height: (top(p) - self.origin.y) / self.scale, up }
    }
}

struct Player {
    anatomy: Anatomy,
    body: Dragon,
    base: Pose,
    rest: Pose,
    motion: Motion,
}

impl Player {
    fn play(&mut self, actor: &LookoutDragon, island: &Island, poses: &Poses, t: f32) -> Pose {
        let hatchling = actor.actor_name == "baby";
        let at = self.base.position;
        let origin = at.with_y(island.floor(at.with_y(1e4)));
        let terrain = Ledge { island, origin, scale: actor.drawn_size.into() };
        if t == 0. {
            let facing = self.base.turn * Vec3::NEG_Z;
            self.body = Dragon::standing(&self.anatomy, DVec3::ZERO, facing);
            for _ in 0..40 {
                self.body.soar(&self.anatomy, poses, &terrain, &flight::Goal { look: facing, ..Default::default() });
            }
            return self.base.clone();
        }
        // Direct the chase with the same movement wishes as a player. The
        // ground controller supplies the turning radius, gait and weight shifts.
        let (heading, throttle): (f32, f32) = if hatchling {
            if t < 0.26 {
                (5., 0.)
            } else if t < 1.18 {
                (336., 0.72)
            } else if t < 2.35 {
                (302., 1.)
            } else if t < 3.72 {
                (278., 1.)
            } else {
                (247., 0.96)
            }
        } else if t < 0.46 {
            (95., 0.)
        } else if t < 1.23 {
            (108., 0.52)
        } else if t < 1.7 {
            (82., 0.65)
        } else if t < 2.45 {
            (3., 0.33)
        } else if t < 3.32 {
            (269., 0.66)
        } else {
            (254., 1.)
        };
        let aim = Quat::from_rotation_y(-heading.to_radians()) * Vec3::NEG_Z;
        let steer = Steer { aim, walk: aim * throttle, burst: true, ..Default::default() };
        let goal = steer.goal(&self.body, &self.anatomy, &poses.feel);
        self.body.soar(&self.anatomy, poses, &terrain, &goal);
        let mut moving = self.body.pose();
        moving.position = origin + moving.position * terrain.scale;
        let blend = ease(t, 0., if hatchling { 0.55 } else { 0.44 });
        self.motion.call(actor.mouth_open * (1. - blend));
        self.base.blend(&moving, f64::from(blend))
    }

    fn new(actor: &LookoutDragon, island: &Island, poses: &Poses, i: usize) -> Self {
        let anatomy = Anatomy::new(actor.actor_mass);
        let base = rig::cast::pose(actor, &anatomy, actor.drawn_size, |p| island.floor(p));
        let mut body = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z);
        let mut motion = Motion::default();
        motion.call(actor.mouth_open);
        for _ in 0..[128, 211, 151, 102, 77][i] {
            body.soar(&anatomy, poses, &Level, &flight::Goal { look: Vec3::NEG_Z, ..Default::default() });
        }
        Self { anatomy, base, rest: body.pose(), body, motion }
    }

    fn idle(&mut self, i: usize, actor: &LookoutDragon, poses: &Poses, t: f32) -> Pose {
        // A distant call, a curious answer and the adult's reply. Give gaze
        // directions to the normal pilot. Neck and skull respond at their own pace.
        let (yaw, up): (f32, f32) = match i {
            0 if t > 7.1 => (0.36, 0.59),
            0 if t > 5.0 => (-0.49, -0.12),
            0 if t > 1.3 => (0.24, 0.29),
            1 if t > 7.5 => (0.19, 0.41),
            1 if t > 3.2 => (-0.42, 0.18),
            1 if t > 0.4 => (-0.13, -0.20),
            2 if t > 2.1 => (-0.23, 0.42),
            2 if t > 0.1 => (0.47, 0.14),
            3 if t > 1.6 => (0.75, 0.35),
            4 if t > 5.41 => (-0.14, 0.76),
            4 if t > 4.33 => (0.45, 0.14),
            4 if t > 2.0 => (0.12, 0.42),
            _ => (0.0, 0.0),
        };
        let look = Quat::from_rotation_y(-yaw) * Quat::from_rotation_x(up) * Vec3::NEG_Z;
        if t > 0.0 {
            self.body.soar(&self.anatomy, poses, &Level, &flight::Goal { look, ..Default::default() });
        }
        let now = self.body.pose();
        let mut pose = self.base.clone();
        pose.turn *= self.rest.turn.inverse() * now.turn;
        for (j, angle) in pose.angles.iter_mut().enumerate() {
            let gain = if (TAIL..WING[0]).contains(&j) { 0.65 } else { 1.0 };
            *angle += (now.angles[j] - self.rest.angles[j]) * gain;
        }
        for j in 0..2 {
            pose.open[j] += now.open[j] - self.rest.open[j];
            pose.elbow[j] += now.elbow[j] - self.rest.elbow[j];
        }
        let call = match i {
            0 => actor.mouth_open * (1.0 - ease(t, 0.35, 1.7)) + ease(t, 6.96, 7.57) * (1.0 - ease(t, 8.99, 9.62)),
            4 => 0.72 * ease(t, 4.79, 5.04) * (1.0 - ease(t, 5.58, 6.21)),
            _ => actor.mouth_open,
        };
        self.motion.call(call);
        pose
    }
}

fn lookout(shot: usize, u: f32, island: &Island) -> Camera {
    let v = DVec3::new;
    let start = &island.info.lookout;
    let s = f64::from(u);
    match shot {
        9 => Camera {
            eye: start.eye + v(-4.65, -1.57, -1.64) * s,
            yaw: start.yaw + 0.285 * u,
            pitch: start.pitch + 0.064 * u,
            roll: 0.0,
            view: Camera::VIEW - 0.055 * u,
        },
        0 => Camera {
            eye: start.eye + v(-1.81, -1.03, 0.75) * s,
            yaw: start.yaw + 0.228 * u,
            pitch: start.pitch + 0.006 * u,
            roll: 0.0,
            view: Camera::VIEW - 0.018 * u,
        },
        1 => shot_camera(v(-2661.56, 260.27, 2344.39) + v(0.35, -0.17, 0.29) * s, v(-2663.0, 259.51, 2346.33), 23.0),
        _ => shot_camera(v(-2660.8, 263.7, 2350.45) + v(0.75, 0.85, 2.55) * s, v(-2666.9, 264.10, 2354.66) + v(0.25, 0.66, 0.0) * s, 33.0),
    }
}

struct Route {
    origin: DVec3,
    yaw: f32,
    hour: f32,
    cast: &'static [usize],
    lead_in: i32,
}
impl Route {
    fn new(shot: usize) -> Self {
        let (origin, yaw, hour, cast, lead_in): (_, f32, _, &[usize], _) = match shot {
            3 => ([980., 7.1, 860.], -15., 9.5, &[2], 132),
            4 => ([-1520., 450., 1950.], 160., 10.3, &[0], 144),
            5 => ([-1480., 488., 1070.], 317., 14.9, &[0, 1, 2, 3, 4], 80),
            6 => ([850., 31., 410.], -67., 16.2, &[3], 110),
            7 => ([-2810., 166., -1100.], 191., 17.45, &[1, 2], 82),
            _ => ([-2760., 255., -1170.], -66., 18.88, &[0, 1, 2, 3, 4], 80),
        };
        Self { origin: origin.into(), yaw: yaw.to_radians(), hour, cast, lead_in }
    }
    fn local(&self, x: f64, y: f64, z: f64) -> DVec3 {
        glam::DQuat::from_rotation_y(-f64::from(self.yaw)) * DVec3::new(x, y, z)
    }
    fn start(&self, shot: usize, i: usize, a: &Anatomy, island: &Island) -> Dragon {
        let turn = Quat::from_rotation_y(-self.yaw);
        let ahead = turn * Vec3::NEG_Z;
        if shot == 3 {
            return Dragon::standing(a, self.origin.with_y(island.floor(self.origin.with_y(2000.0))), ahead);
        }
        let (x, y, z) = match (shot, i) {
            (7, 2) => (24., -7., 9.),
            (7, 1) => (0., 0., 0.),
            (5, 1) => (27., 3., 17.),
            (5, 2) => (-27., 7., 7.),
            (5, 3) => (6., -11., 16.),
            (5, 4) => (13., 19., 2.),
            (_, 1) => (28., -3., 12.),
            (_, 2) => (-22., 4., 5.),
            (_, 3) => (-6., -10., 10.),
            (_, 4) => (15., 12., -2.),
            _ => (0., 0., 0.),
        };
        let at = self.origin + self.local(x, y, z);
        let speed = if self.cast.len() > 1 { 29.0 } else { flight::pilot::unit(a) * flight::pilot::CRUISE };
        let mut body = Dragon::flying(at, ahead * speed, turn);
        // Already airborne before the cut. Let the adults coast independently
        // instead of the common post-leap effort the pilot applies at spawn.
        if shot == 8 || (shot == 5 && i == 1) {
            body.since = 5.;
        }
        body
    }
    fn controls(&self, shot: usize, i: usize, t: f32, eye: &mut eye::Eye) -> Steer {
        // Whoever wants to be a little slower than it is glides.
        let (yaw, pitch, beat, climb, burst) = match shot {
            3 => (0.0, 0.015 + 0.15 * ease(t, 0.42, 1.6), true, t > 0.58, true),
            4 => (-0.86 * ease(t, 0.25, 3.84), -0.20 - 0.48 * ease(t, -0.28, 1.65) + 0.81 * ease(t, 2.0, 4.2), t > 3.4, false, t > 3.8),
            6 => (-0.63 * ease(t, -0.35, 2.0) + 0.43 * ease(t, 1.94, 3.86), -0.08 + 0.20 * ease(t, 0.8, 3.25), t > 1.3, false, t > 1.65),
            _ => {
                let delay = if shot == 8 { [1.42, 0.09, 1.93, 0.35, 0.83][i] } else { [0.6, 1.55, 0.05, 1.84, 0.98][i] };
                let bank = if shot == 5 {
                    0.19
                } else if shot == 7 {
                    0.09
                } else {
                    -0.22
                };
                (
                    bank * ease(t, delay, delay + 2.2),
                    [0.055, 0.07, 0.006, 0.036, -0.015][i],
                    t > delay && t < delay + 1.75 + i as f32 * 0.32,
                    false,
                    i >= 2 && t > delay,
                )
            }
        };
        eye.yaw = self.yaw + yaw;
        eye.pitch = pitch - 0.10;
        let aim = eye.aim(0.);
        Steer {
            aim,
            walk: if shot == 3 { eye.walk(Vec3::Z) } else { Vec3::ZERO },
            ahead: if beat { 1.0 } else { 0.7 },
            up: f32::from(climb),
            burst,
        }
    }
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let folder = args.next().ok_or("supply a folder")?;
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    let width: u32 = args.next().ok_or("supply width")?.parse()?;
    let height = width * 9 / 16;
    let scout = match args.next().as_deref() {
        Some("render") => false,
        Some("scout") => true,
        _ => return Err("use scout or render".into()),
    };
    let mut shots = args.map(|s| s.parse()).collect::<std::result::Result<Vec<usize>, _>>()?;
    if shots.is_empty() {
        shots.extend(0..FRAMES.len());
    }
    let scene = Scene {
        island: Arc::new(Island::load(Path::new("assets/island"))?),
        nature: Arc::new(world::nature::Nature::read(Path::new("assets/data"))?),
    };
    let island = &scene.island;
    let trunks = Trunks::new(island, &scene.nature);
    let defs = Definitions::read(Path::new("assets/data"))?;
    let feel = tuning::ClientDefinitions::read(Path::new("assets/data"))?.camera_feel;
    let poses = Poses::new(&defs);
    let skin = Skin::load("assets/models/dragon.skin")?;
    let rig = Rig::new(&skin.bones)?;
    let mut wardrobe = looks::Wardrobe::new(&skin, looks::Catalogue::new(&defs))?;
    let hers = wardrobe.catalogue().known("hers").unwrap_or_default();
    let (weather, actors, aiming) = (defs.weather, defs.lookout_dragons, defs.aiming);
    let settings = render::Settings { budget: 0., shadows: 4096, cloud_steps: 72, ..render::Quality::High.into() };
    let mut renderer = Renderer::for_pictures([width, height], Path::new("assets"), &scene, settings)?;
    for shot in shots {
        let frames = *FRAMES.get(shot).ok_or("unknown shot")?;
        let mut encoder = if scout {
            None
        } else {
            Some(
                Command::new("ffmpeg")
                    .args([
                        "-loglevel",
                        "error",
                        "-y",
                        "-f",
                        "rawvideo",
                        "-pix_fmt",
                        "rgba",
                        "-s",
                        &format!("{width}x{height}"),
                        "-r",
                        "60",
                        "-i",
                        "-",
                        "-vf",
                        "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                        "-colorspace",
                        "bt709",
                        "-color_primaries",
                        "bt709",
                        "-color_trc",
                        "bt709",
                        "-c:v",
                        "h264_nvenc",
                        "-preset",
                        "p6",
                        "-tune",
                        "hq",
                        "-rc",
                        "vbr",
                        "-cq",
                        "14",
                        "-b:v",
                        "0",
                        "-g",
                        "60",
                    ])
                    .arg(folder.join(format!("shot{shot}.mp4")))
                    .stdin(Stdio::piped())
                    .spawn()?,
            )
        };
        let mut log = BufWriter::new(File::create(folder.join(format!("motion{shot}.csv")))?);
        writeln!(log, "tick,id,x,y,z,wing,mode,speed,mic,pan,feet")?;
        let route = Route::new(shot);
        let mut players: Vec<_> = actors.iter().enumerate().map(|(i, a)| Player::new(a, island, &poses, i)).collect();
        let ground = shot < 3 || shot == 9;
        let cast = if ground { &[0, 1, 2, 3, 4][..] } else { route.cast };
        let before = if shot == 9 {
            0
        } else if ground {
            FRAMES[..shot].iter().sum()
        } else {
            route.lead_in
        };
        let hour = if ground { island.info.lookout.hour } else { route.hour };
        let mut eye = eye::Eye::new(feel, aiming, route.yaw);
        let mut center = route.origin;
        if !ground {
            for &i in cast {
                players[i].body = route.start(shot, i, &players[i].anatomy, island);
            }
        }
        renderer.cut();
        let start = std::time::Instant::now();
        for tick in -before..frames {
            let u = tick.max(0) as f32 / frames as f32;
            let s = f64::from(u);
            let t = if ground { tick + before } else { tick } as f32 * DT;
            let mut dragons = Vec::new();
            let mut camera = lookout(shot, u, island);
            let mut telemetry = Vec::new();
            for &i in cast {
                let player = &mut players[i];
                let actor = &actors[i];
                let pose = if shot == 9 && matches!(actor.actor_name.as_str(), "walker" | "baby") {
                    player.play(actor, island, &poses, t)
                } else if ground {
                    player.idle(i, actor, &poses, t)
                } else {
                    let body = &mut player.body;
                    let place = place::Place { island, trunks: &trunks, at: body.position, caved: false };
                    let controls = route.controls(shot, i, t, &mut eye);
                    let goal = controls.goal(body, &player.anatomy, &poses.feel);
                    body.soar(&player.anatomy, &poses, &place, &goal);
                    body.pose()
                };
                let look = if actor.female { hers } else { Default::default() };
                let dress = wardrobe.dress(&[(look, player.anatomy.young())]).remove(0);
                let mut bones = rig.bones(&player.anatomy, &dress.figure, &pose, &mut player.motion, DT);
                if ground {
                    let scale = Affine3A::from_scale(Vec3::splat(actor.drawn_size));
                    for bone in &mut bones {
                        *bone = scale * *bone;
                    }
                } else if cast.len() == 1 {
                    let dragon = protocol::Dragon {
                        id: dragon_core::EntityId(i as u64),
                        player: None,
                        pose: pose.clone(),
                        velocity: player.body.velocity,
                        fight: Default::default(),
                        hit: 0.,
                        touch: Default::default(),
                        tumbles: false,
                        paddle: 0.,
                        mass: actor.actor_mass,
                        reserve: player.body.reserve,
                        breath: Vec3::ZERO,
                        fuel: 1.,
                        recharging: false,
                        prey: None,
                        hunts: false,
                        pool: None,
                        drinks: false,
                        fed: 1.,
                        water: 1.,
                        style: flight::Style::Poses,
                        look,
                    };
                    camera = eye.look(&eye::Followed::new(Some(&dragon)), island, 1. / 60.);
                }
                telemetry.push((
                    i,
                    pose.angles[WING[0]],
                    pose.mode,
                    player.body.velocity.length(),
                    pose.feet.map(|f| u32::from(f.down > 0.5)).iter().sum::<u32>(),
                ));
                dragons.push(render::Animal {
                    id: i as u64 + 1,
                    at: pose.position,
                    young: player.anatomy.young(),
                    female: actor.female,
                    dress: Some(dress),
                    toasted: 0.0,
                    bones,
                });
            }
            if !ground && cast.len() > 1 {
                let track = if shot == 7 { 2 } else { 0 };
                let body = &players[track].body;
                let lead = body.position + body.velocity.as_dvec3() * 0.2;
                center = if tick == -before { lead } else { center.lerp(lead, 0.076) };
                let local = |x, y, z| center + route.local(x, y, z);
                camera = match shot {
                    5 => shot_camera(local(-27. + 42. * s, 6. - 16. * s, -62. - 3. * s), local(0., 2., 8.), 37.),
                    7 => shot_camera(local(26. - 2. * s, -1.3 + 2. * s, -8. + 12. * s), local(-1., 3.1, -5.), 37.),
                    _ => shot_camera(local(-13. + 31. * s, 12. + 10. * s, 74. + 66. * s), local(0., 0., 6.), 38.),
                };
            }
            if tick < -36 {
                continue;
            }
            if tick >= 0 {
                for (d, (i, wing, mode, speed, feet)) in dragons.iter().zip(telemetry) {
                    let off = (d.at - camera.eye).as_vec3();
                    let pan = off.normalize().dot(camera.turn() * Vec3::X);
                    writeln!(
                        log,
                        "{tick},{i},{:.3},{:.3},{:.3},{wing:.4},{mode:?},{speed:.2},{:.3},{pan:.3},{feet}",
                        d.at.x,
                        d.at.y,
                        d.at.z,
                        off.length()
                    )?;
                }
            }
            let take = tick >= 0
                && (!scout || (shot == 9 && tick % 20 == 0) || [0, frames / 4, frames / 2, frames * 3 / 4, frames - 1].contains(&tick));
            if scout && tick >= 0 && !take {
                continue;
            }
            if scout && take {
                renderer.cut();
            }
            let frame = Frame {
                camera,
                hour,
                time: 100. + f64::from(t),
                weather: &weather,
                dragons: &dragons,
                sheep: &[],
                deer: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            };
            for _ in 0..if scout && take {
                20
            } else if tick == -before {
                40
            } else {
                1
            } {
                renderer.draw(&frame);
            }
            if take {
                let (_, pixels) = renderer.picture();
                if let Some(child) = encoder.as_mut() {
                    child.stdin.as_mut().unwrap().write_all(&pixels)?;
                } else {
                    picture::write(&folder.join(format!("s{shot}-{tick:03}.png")), width as usize, height as usize, 4, &pixels)?;
                }
            }
        }
        if let Some(mut child) = encoder
            && !child.wait()?.success()
        {
            return Err("ffmpeg failed".into());
        }
        println!("shot {shot} in {:.2}s", start.elapsed().as_secs_f32());
    }
    Ok(())
}
