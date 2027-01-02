//! The list of passes that make one picture.

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use defs::Weather;
use glam::{DVec2, DVec3, Mat4, Quat, Vec2, Vec3, Vec4, Vec4Swizzles};
use world::burns::Burns;
use world::island::Island;
use world::nature::Nature;
use world::wind::{self, sun};

use crate::Settings;
use crate::animals::{Animal, Animals, DEER_OFF, DRAGON_OFF, SHEEP_OFF, SKIN, TROUT_OFF, Wound};
use crate::balls::Balls;
use crate::bare::{self, Bare};
use crate::blaze::Blazes;
use crate::burn::{self, Burning};
use crate::crowds::{CROWDS, Crowds, ROOM};
use crate::dust::{self, Dust};
use crate::gpu::{DEPTH, Gpu, HDR, Texture, Timers, Unsupported};
use crate::jets::{Fire, Jets};
use crate::land::{Land, SQUARE, Square};
use crate::nature::{CORNER, FACE_SIDE, FACES, Library, MOST_BATCHES, PICTURES};
use crate::pace::Pace;
use crate::rings::{self, Rings};
use crate::shader::{Bound, Builder, Compute, Draw, Look, Steps, group};
use crate::sky;
use crate::solids::{self, POINT};
use crate::streams::PUFF;
use crate::text::{LETTER, Letter, Letters, Line, Sign, Tile};
use crate::trails::{self, Trails};
use crate::water::{self, RIPPLE, WAVES};

/// Columns, rows and slices of the haze in front of the camera.
const AIR: [u32; 3] = [48, 96, 32];
const NEAR: f32 = 0.08;
pub(crate) const VIEWS: usize = 5;
/// Lists of what to draw: one for each view, and one for what the camera sees changing its detail.
const LISTS: usize = 6;
const CHANGING: usize = 5;
const CASCADES: usize = 4;
/// So many times coarser shadows, steps through fire and steps through clouds get at most, when the card is too slow.
const MOST_COARSE: f32 = 2.0;
/// Room for small plants around the camera.
const PLANTS: u32 = 60_000;
/// Room for what one view sees. From high above the first island, with 4K, that is nearly half a million.
const SEEN: u32 = 512_000;
/// Room for squares of land with grass, and for blades of four kinds with their corners. The same as
/// in `blades.wgsl`.
const GRASS_GROUPS: u64 = 16_384;
const BLADES: [(u32, u32); 4] = [(32_768, 15), (65_536, 7), (98_304, 5), (163_840, 3)];
/// Points in a row of the two maps with the shadows of mountains, and metres between them: one around the camera, and
/// one for the whole world.
const SHADE: u32 = 2048;
const SHADE_STEPS: [f64; 2] = [4.0, 16.0];
/// Rows of one of them that are done in a frame, and how many frames both take.
const SHADE_ROWS: u32 = 64;
const SHADE_TURNS: usize = (2 * SHADE / SHADE_ROWS) as usize;
/// Metres that the camera may go until all of the first one is done again. It covers 4096 m, and is used up to 3700.
const SHADE_ROOM: f64 = 350.0;
const GBUFFER: [wgpu::TextureFormat; 3] =
    [wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::TextureFormat::Rgb10a2Unorm, wgpu::TextureFormat::Rg16Float];
/// Light on top, and alpha says how much of what is behind it is left.
const OVER: wgpu::BlendState = {
    let add = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::SrcAlpha,
        operation: wgpu::BlendOperation::Add,
    };
    wgpu::BlendState {
        color: add,
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, ..add },
    }
};
/// The same for what lies behind all that is there, with how much it covers instead of what is left.
const UNDER: wgpu::BlendState = {
    let add = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    wgpu::BlendState { color: add, alpha: add }
};
const WAVE_MIPS: u32 = 7;
const MOST_SQUARES: usize = 8192;
const GLOW_STEPS: u32 = 6;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: DVec3,
    /// In radians. 0 looks north, and more turns to the right.
    pub yaw: f32,
    /// In radians. More looks up.
    pub pitch: f32,
    /// In radians. More tilts to the right.
    pub roll: f32,
    /// Radians from the bottom of the picture to its top.
    pub view: f32,
}

impl Camera {
    pub const VIEW: f32 = 55.0 * std::f32::consts::PI / 180.0;

    pub fn turn(&self) -> Quat {
        Quat::from_rotation_y(-self.yaw) * Quat::from_rotation_x(self.pitch) * Quat::from_rotation_z(-self.roll)
    }

    pub fn ahead(&self) -> Vec3 {
        self.turn() * -Vec3::Z
    }
}

/// What to show in one frame.
pub struct Frame<'a> {
    pub camera: Camera,
    /// From 0 to 24.
    pub hour: f32,
    /// Seconds that never start again.
    pub time: f64,
    pub weather: &'a Weather,
    pub dragons: &'a [Animal],
    pub sheep: &'a [Animal],
    pub deer: &'a [Animal],
    pub trout: &'a [Animal],
    pub fires: &'a [Fire],
    /// What burned so far, if anything did.
    pub burns: Option<&'a Burns>,
    /// Shapes on the screen, and text in front of them.
    pub signs: &'a [Sign],
    pub text: &'a [Line],
}

/// What stays the same while the game runs.
#[derive(Clone)]
pub struct Scene {
    pub island: Arc<Island>,
    pub nature: Arc<Nature>,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Globals {
    clip: Mat4,
    unclip: Mat4,
    steady: Mat4,
    before: Mat4,
    eye_cell: Vec3,
    time: f32,
    eye_rest: Vec3,
    last_time: f32,
    eye: Vec3,
    frame: u32,
    size: Vec2,
    output: Vec2,
    jitter: Vec2,
    focal: f32,
    near: f32,
    to_sun: Vec3,
    haze: f32,
    to_moon: Vec3,
    mist: f32,
    to_light: Vec3,
    cloud_base: f32,
    light: Vec3,
    cloud_cover: f32,
    wind: Vec2,
    drift: Vec2,
    shadow_clip: [Mat4; CASCADES],
    shadow_texel: Vec4,
    shadow_depth: Vec4,
    patch_area: [f32; 4],
    land_blends: [Vec4; 2],
    lawn: Vec4,
    shadow_size: f32,
    grass_reach: f32,
    under: f32,
    ahead: f32,
    focus: Vec3,
    burn_time: f32,
    trees: f32,
    fire_step: u32,
    shadow_part: f32,
    coarse: f32,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct View {
    pub sides: [Vec4; 5],
    /// Pixels of something as large as its distance, or of a metre in shadows.
    pub pixels: f32,
    density: f32,
    /// Smaller things are left out, in pixels.
    pub smallest: f32,
    pictures: f32,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Instance {
    now: Vec4,
    before: Vec4,
}

/// The place of a mesh in the buffers of all solid meshes.
#[derive(Clone)]
struct Part {
    indices: std::ops::Range<u32>,
    base: i32,
}

struct Programs {
    transmittance: Compute,
    scatter: Compute,
    view: Compute,
    air: Compute,
    ambient: Compute,
    shade: Compute,
    strew: Compute,
    strewn: Compute,
    grass_cells: Compute,
    grass_groups: Compute,
    grass_blades: Compute,
    grass_draws: Compute,
    find: Compute,
    order: Compute,
    settle: Compute,
    pyramid_first: Compute,
    pyramid: Compute,
    corners: Compute,
    corners_blur: Compute,
    shafts: Compute,
    resolve: Compute,
    count: Compute,
    expose: Compute,
    bloom_down: Compute,
    bloom_up: Compute,
    land_depth: Draw,
    land_depth_hole: Draw,
    land: Draw,
    land_shadow: Draw,
    solid: Draw,
    solid_shadow: Draw,
    dragon: Draw,
    dragon_shadow: Draw,
    nature: Draw,
    nature_changing: Draw,
    grass: Draw,
    nature_shadow: Draw,
    bare: bare::Programs,
    far_trees: Draw,
    far_trees_shadow: Draw,
    lighting: Draw,
    wave_rows: Compute,
    wave_columns: Compute,
    halve: Compute,
    sea: Draw,
    fresh: Draw,
    mist: Draw,
    dust: Draw,
    trails: Draw,
    cloud_noise: Compute,
    cloud_map: Compute,
    cloud_shade: Compute,
    clouds: Compute,
    clouds_over: Draw,
    burn: burn::Programs,
    show: Draw,
    text: Draw,
}

impl Programs {
    fn new(build: &Builder, settings: &Settings, screen: wgpu::TextureFormat) -> Self {
        let nearer = Some((wgpu::CompareFunction::Greater, true));
        let same = Some((wgpu::CompareFunction::Equal, false));
        let back = Some(wgpu::Face::Back);
        let shadow = |name: &str, buffers: &[Option<wgpu::VertexBufferLayout>], cull| {
            build.draw(
                name,
                Look {
                    vertex: "shadow",
                    fragment: None,
                    buffers,
                    depth: nearer,
                    bias: (-2, -1.6),
                    clamp: true,
                    cull,
                    ..Default::default()
                },
            )
        };
        let water = |vertex: &str, buffer| {
            let targets = [HDR, wgpu::TextureFormat::Rg16Float];
            build.draw("water", Look { vertex, targets: &targets, buffers: &[Some(buffer)], depth: nearer, ..Default::default() })
        };
        let taps = [("TAPS", settings.shadow_taps.to_string())];
        let slices = [("SLICES", settings.corners.max(1).to_string())];
        Self {
            transmittance: build.compute("sky_transmittance", "main"),
            scatter: build.compute("sky_scatter", "main"),
            view: build.compute("sky_view", "main"),
            air: build.compute("sky_air", "main"),
            ambient: build.compute("sky_ambient", "main"),
            shade: build.compute("shade", "main"),
            strew: build.compute("scatter", "main"),
            strewn: build.compute("scatter", "finish"),
            grass_cells: build.compute("grass_cells", "main"),
            grass_groups: build.compute("grass_cells", "finish"),
            grass_blades: build.compute("grass_blades", "main"),
            grass_draws: build.compute("grass_blades", "finish"),
            find: build.compute("cull", "find"),
            order: build.compute("cull", "order"),
            settle: build.compute("settle", "main"),
            pyramid_first: build.compute("pyramid_first", "main"),
            pyramid: build.compute("pyramid", "main"),
            corners: build.compute_with("corners", "main", &slices),
            corners_blur: build.compute("corners_blur", "main"),
            shafts: build.compute("shafts", "main"),
            resolve: build.compute("resolve", "main"),
            count: build.compute("expose", "count"),
            expose: build.compute("expose", "settle"),
            bloom_down: build.compute("bloom_down", "main"),
            bloom_up: build.compute("bloom_up", "main"),
            land_depth: build
                .draw("land", Look { fragment: None, buffers: &[Some(SQUARE)], depth: nearer, cull: back, ..Default::default() }),
            land_depth_hole: build
                .draw("land", Look { fragment: Some("hole"), buffers: &[Some(SQUARE)], depth: nearer, cull: back, ..Default::default() }),
            land: build.draw("land", Look { targets: &GBUFFER, buffers: &[Some(SQUARE)], depth: same, cull: back, ..Default::default() }),
            land_shadow: shadow("land", &[Some(SQUARE)], None),
            solid: build
                .draw("solid", Look { targets: &GBUFFER, buffers: &[Some(POINT)], depth: nearer, cull: back, ..Default::default() }),
            solid_shadow: shadow("solid", &[Some(POINT)], None),
            // The two sides of a folded wing touch in places. Without this, the inner one shows through.
            dragon: build.draw("dragon", Look { targets: &GBUFFER, buffers: &SKIN, depth: nearer, cull: back, ..Default::default() }),
            dragon_shadow: shadow("dragon", &SKIN, None),
            nature: build.draw("nature", Look { targets: &GBUFFER, buffers: &[Some(CORNER)], depth: nearer, ..Default::default() }),
            nature_changing: build.draw(
                "nature",
                Look { fragment: Some("changing"), targets: &GBUFFER, buffers: &[Some(CORNER)], depth: nearer, ..Default::default() },
            ),
            grass: build.draw("grass", Look { targets: &GBUFFER, depth: nearer, ..Default::default() }),
            nature_shadow: shadow("nature", &[Some(CORNER)], None),
            far_trees: build.draw("far_trees", Look { targets: &GBUFFER, depth: nearer, ..Default::default() }),
            far_trees_shadow: build.draw(
                "far_trees",
                Look { vertex: "shadow", fragment: Some("silhouette"), depth: nearer, bias: (-2, -1.6), clamp: true, ..Default::default() },
            ),
            lighting: build.draw_with("lighting", Look { targets: &[HDR], ..Default::default() }, &taps),
            wave_rows: build.compute("waves", "rows"),
            wave_columns: build.compute("waves", "columns"),
            halve: build.compute("halve", "main"),
            sea: water("sea", SQUARE),
            fresh: water("fresh", RIPPLE),
            mist: build.draw(
                "mist",
                Look {
                    targets: &[HDR],
                    blend: Some(OVER),
                    buffers: &[Some(PUFF)],
                    depth: nearer.map(|(compare, _)| (compare, false)),
                    ..Default::default()
                },
            ),
            dust: build.draw(
                "dust",
                Look { targets: &[HDR], blend: Some(OVER), depth: nearer.map(|(compare, _)| (compare, false)), ..Default::default() },
            ),
            trails: build.draw(
                "trails",
                Look { targets: &[HDR], blend: Some(OVER), depth: nearer.map(|(compare, _)| (compare, false)), ..Default::default() },
            ),
            cloud_noise: build.compute("cloud_noise", "main"),
            cloud_map: build.compute("cloud_map", "main"),
            cloud_shade: build.compute("cloud_shade", "main"),
            clouds: build.compute_with("clouds", "main", &[("STEPS", settings.cloud_steps.to_string())]),
            clouds_over: build.draw("clouds_over", Look { targets: &[HDR], blend: Some(OVER), ..Default::default() }),
            burn: burn::Programs::new(build, UNDER, OVER),
            bare: bare::Programs::new(build),
            show: build.draw("show", Look { targets: &[screen], ..Default::default() }),
            text: build.draw(
                "text",
                Look { targets: &[screen], buffers: &[Some(LETTER)], blend: Some(wgpu::BlendState::ALPHA_BLENDING), ..Default::default() },
            ),
        }
    }
}

/// Textures that depend on the size of the picture.
struct Targets {
    size: [u32; 2],
    output: [u32; 2],
    depth: Texture,
    gbuffer: [Texture; 3],
    pyramid: Texture,
    pyramid_mips: Vec<wgpu::TextureView>,
    corners: Texture,
    /// The same without noise, in this frame and in the last one.
    smooth_corners: [Texture; 2],
    shafts: Texture,
    /// What was solid in the last frame, as it was lit. It is the same as `behind`, but for the first frame of a new scale.
    last_light: Texture,
    light: Texture,
    /// Copies of light and depth for looking through water.
    behind: Texture,
    depth_behind: Texture,
    clouds: [Texture; 2],
    cloud_far: [Texture; 2],
    /// The light of fire, and how it moves. Many flames only take a quarter of it, see `fire_step`.
    fire: [Texture; 2],
    /// Where fire already hides all that is behind it.
    fire_shut: Texture,
    hot_air: Texture,
    history: [Texture; 2],
    glow: Vec<Texture>,
    glow_up: Vec<Texture>,
}

impl Targets {
    fn new(gpu: &Gpu, output: [u32; 2], scale: f32) -> Self {
        use wgpu::TextureUsages as U;
        let size = output.map(|x| ((x as f32 * scale).round() as u32).max(16));
        let half = size.map(|x| x.div_ceil(2));
        let mips = half[0].max(half[1]).ilog2() + 1;
        let pyramid = gpu.texture_with(
            "pyramid",
            [half[0], half[1], 1],
            mips,
            wgpu::TextureDimension::D2,
            wgpu::TextureFormat::R32Float,
            U::STORAGE_BINDING,
        );
        let attached = |label, format| gpu.texture(label, size, format, U::RENDER_ATTACHMENT);
        let glow = |i: u32| output.map(|x| (x >> (i + 1)).max(1));
        let behind = gpu.texture("behind", size, HDR, U::COPY_DST);
        Self {
            depth: gpu.texture("depth", size, DEPTH, U::RENDER_ATTACHMENT | U::COPY_SRC),
            depth_behind: gpu.texture("depth behind", size, DEPTH, U::COPY_DST),
            last_light: behind.clone(),
            behind,
            clouds: [0, 1].map(|_| gpu.texture("clouds", half, HDR, U::STORAGE_BINDING)),
            cloud_far: [0, 1].map(|_| gpu.texture("cloud distance", half, wgpu::TextureFormat::R32Float, U::STORAGE_BINDING)),
            fire: [0, 1].map(|_| gpu.texture("flames", size, HDR, U::RENDER_ATTACHMENT)),
            fire_shut: attached("shut by flames", DEPTH),
            hot_air: gpu.texture("hot air", size.map(|x| x.div_ceil(8)), HDR, U::STORAGE_BINDING),
            gbuffer: GBUFFER.map(|format| attached("surface", format)),
            pyramid_mips: (0..mips).map(|mip| pyramid.mip(mip)).collect(),
            pyramid,
            corners: gpu.texture("corners", half, HDR, U::STORAGE_BINDING),
            smooth_corners: [0, 1].map(|_| gpu.texture("smooth corners", half, HDR, U::STORAGE_BINDING)),
            shafts: gpu.texture("shafts", half, wgpu::TextureFormat::R16Float, U::STORAGE_BINDING),
            light: gpu.texture("light", size, HDR, U::RENDER_ATTACHMENT | U::STORAGE_BINDING | U::COPY_SRC),
            history: [0, 1].map(|_| gpu.texture("history", output, HDR, U::STORAGE_BINDING)),
            glow: (0..GLOW_STEPS).map(|i| gpu.texture("glow", glow(i), HDR, U::STORAGE_BINDING)).collect(),
            glow_up: (0..GLOW_STEPS - 1).map(|i| gpu.texture("glow", glow(i), HDR, U::STORAGE_BINDING)).collect(),
            size,
            output,
        }
    }

    /// The same for another scale. What was seen before stays, so the picture doesn't flash.
    fn at(&self, gpu: &Gpu, scale: f32) -> Self {
        let copy = |all: &[Texture; 2]| [all[0].clone(), all[1].clone()];
        Self {
            clouds: copy(&self.clouds),
            cloud_far: copy(&self.cloud_far),
            smooth_corners: copy(&self.smooth_corners),
            history: copy(&self.history),
            last_light: self.last_light.clone(),
            glow: self.glow.clone(),
            glow_up: self.glow_up.clone(),
            ..Self::new(gpu, self.output, scale)
        }
    }

    /// Clouds and dark corners are drawn at half size. After a change of scale the old ones have another size.
    fn fit_halves(&mut self, gpu: &Gpu, now: usize) {
        let half = self.pyramid.size();
        if self.clouds[now].size() != half {
            let texture = |label, format| gpu.texture(label, half, format, wgpu::TextureUsages::STORAGE_BINDING);
            self.clouds[now] = texture("clouds", HDR);
            self.cloud_far[now] = texture("cloud distance", wgpu::TextureFormat::R32Float);
            self.smooth_corners[now] = texture("smooth corners", HDR);
        }
    }
}

struct Window {
    surface: wgpu::Surface<'static>,
    about: wgpu::SurfaceConfiguration,
}

pub struct Renderer {
    gpu: Gpu,
    window: Option<Window>,
    /// The picture, if there is no window.
    canvas: Option<Texture>,
    screen: wgpu::TextureFormat,
    settings: Settings,
    shared_layout: wgpu::BindGroupLayout,
    shared: wgpu::BindGroup,
    pictures_layout: wgpu::BindGroupLayout,
    pictures: wgpu::BindGroup,
    programs: Programs,
    targets: Targets,
    timers: Timers,
    pace: Pace,
    /// The scale that detail is chosen for. It follows the one in use.
    detail_scale: f32,
    /// Pixels along each side of the shadow maps that are in use. The rest is empty.
    shadow_side: u32,
    /// Milliseconds that the last frame took, if somebody knows them better than the timers. They don't
    /// see how long a frame waits for other programs.
    pub took: Option<f32>,
    land: Land,
    library: Library,
    globals: wgpu::Buffer,
    views: wgpu::Buffer,
    crowds: Crowds,
    crowd_list: wgpu::Buffer,
    strewn: wgpu::Buffer,
    counts: wgpu::Buffer,
    found: wgpu::Buffer,
    totals: wgpu::Buffer,
    draws: wgpu::Buffer,
    visible: wgpu::Buffer,
    squares: wgpu::Buffer,
    solid_points: wgpu::Buffer,
    solid_indices: wgpu::Buffer,
    /// Parts of the island: where they are, and the mesh.
    fixed: Vec<(DVec3, Part)>,
    grass_cells: wgpu::Buffer,
    grass_groups: wgpu::Buffer,
    grass_blades: wgpu::Buffer,
    grass_draws: wgpu::Buffer,
    grass_indices: wgpu::Buffer,
    bodies: wgpu::Buffer,
    dragons: Animals,
    sheep: Animals,
    deer: Animals,
    trout: Animals,
    burning: Burning,
    jets: Jets,
    bare: Bare,
    /// In the place of the picture of a fire while there is none.
    empty: Texture,
    hole: Texture,
    hole_area: wgpu::Buffer,
    /// Corner and side of the map of the hole.
    hole_square: [f32; 4],
    /// Where the grass is short: a middle, and where that begins to end and ends.
    lawn: Vec4,
    shadow_maps: Texture,
    shadow_layers: Vec<wgpu::TextureView>,
    /// How each shadow map was made: its matrix, texel and depth, and where the camera was.
    maps: [Option<(Cascade, DVec3)>; CASCADES],
    /// Where the light of the shadow maps comes from.
    map_light: Vec3,
    transmittance: Texture,
    scatter: Texture,
    sky: Texture,
    air: Texture,
    ambient: wgpu::Buffer,
    shade: Texture,
    cloud_shade: Texture,
    spectrum: wgpu::Buffer,
    spectrum_wind: Vec2,
    waves: wgpu::Buffer,
    /// What moves calm water, and that as shaders read it.
    rings: Rings,
    ringed: wgpu::Buffer,
    dust: Dust,
    trails: Trails,
    balls: Balls,
    blazes: Blazes,
    wounds: HashMap<u64, Vec<Wound>>,
    dusty: wgpu::Buffer,
    threads: wgpu::Buffer,
    wave_shift: Texture,
    wave_slope: Texture,
    wave_mips: Vec<[wgpu::TextureView; 2]>,
    ripples: wgpu::Buffer,
    ripple_indices: wgpu::Buffer,
    ripple_count: u32,
    spray: wgpu::Buffer,
    spray_count: u32,
    cloud_lumps: Texture,
    cloud_map: Texture,
    island: Arc<Island>,
    bins: wgpu::Buffer,
    exposure: wgpu::Buffer,
    letters: Letters,
    letter_buffer: wgpu::Buffer,
    #[cfg(feature = "overlay")]
    overlay: crate::overlay::Painter,
    /// What the last frame showed, for motion.
    last: Option<Last>,
    frame: u32,
    /// Whose turn it is in the maps with the shadows of mountains, and where the camera was at each turn.
    shade_turn: usize,
    shaded_from: [DVec2; SHADE_TURNS],
    waits: bool,
    shaded_hour: f32,
    air_haze: f32,
    /// Where detail is chosen from, if that is not the eye.
    focus: Option<DVec3>,
}

/// The matrix of a shadow map, the metres of a texel, and its depth.
type Cascade = (Mat4, f32, f32);

struct Last {
    steady: Mat4,
    eye: DVec3,
    time: f64,
}

impl Renderer {
    /// Draws into a window, which has to live as long as the renderer.
    pub fn for_window<W>(
        window: Arc<W>,
        size: [u32; 2],
        assets: &Path,
        scene: &Scene,
        settings: Settings,
    ) -> Result<Self, Box<dyn std::error::Error>>
    where
        W: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + Send + Sync + 'static,
    {
        let (gpu, surface) = Gpu::new(Some(window.into()))?;
        let (surface, adapter) = surface.expect("there was a window");
        let can = surface.get_capabilities(&adapter);
        let wanted = [wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::TextureFormat::Rgba8UnormSrgb];
        let format = wanted.into_iter().find(|format| can.formats.contains(format));
        let format = format.ok_or(Unsupported("the window has no usual colours".into()))?;
        let mut about = surface
            .get_default_config(&adapter, size[0].max(1), size[1].max(1))
            .ok_or(Unsupported("it can't draw into the window".into()))?;
        about.format = format;
        about.present_mode = wgpu::PresentMode::AutoVsync;
        about.desired_maximum_frame_latency = 2;
        surface.configure(&gpu.device, &about);
        Ok(Self::new(gpu, Some(Window { surface, about }), size, format, assets, scene, settings)?)
    }

    /// Bytes on the card by name, the largest first, and all that the driver holds for the game.
    pub fn memory(&self) -> (Vec<(String, u64)>, u64) {
        let Some(report) = self.gpu.device.generate_allocator_report() else { return Default::default() };
        let mut names = std::collections::BTreeMap::new();
        for one in &report.allocations {
            *names.entry(one.name.clone()).or_insert(0) += one.size;
        }
        let mut names: Vec<_> = names.into_iter().collect();
        names.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
        (names, report.total_reserved_bytes)
    }

    /// Draws into a picture that can be read back. Its scale stays, however long that takes.
    pub fn for_pictures(size: [u32; 2], assets: &Path, scene: &Scene, settings: Settings) -> Result<Self, Box<dyn std::error::Error>> {
        let (gpu, _) = Gpu::new(None)?;
        let settings = Settings { budget: 0.0, ..settings };
        Ok(Self::new(gpu, None, size, wgpu::TextureFormat::Rgba8UnormSrgb, assets, scene, settings)?)
    }

    fn new(
        gpu: Gpu,
        window: Option<Window>,
        size: [u32; 2],
        screen: wgpu::TextureFormat,
        assets: &Path,
        scene: &Scene,
        settings: Settings,
    ) -> io::Result<Self> {
        use wgpu::{BufferUsages as B, TextureUsages as U};
        let island = &*scene.island;
        let land = Land::load(&gpu, assets, island)?;
        let library = crate::nature::load(&gpu, assets, &scene.nature)?;
        let dragons = Animals::load(&gpu, assets, "dragon", &DRAGON_OFF)?;
        let sheep = Animals::load(&gpu, assets, "sheep", &SHEEP_OFF)?;
        let deer = Animals::load(&gpu, assets, "deer", &DEER_OFF)?;
        let trout = Animals::load(&gpu, assets, "trout", &TROUT_OFF)?;

        let crowds = Crowds::new(&gpu, island, &library.balls, PLANTS);
        let (burning, jets) = (Burning::new(&gpu, &scene.nature), Jets::new(&gpu));
        let crowd_list = gpu.buffer("crowds", CROWDS as u64 * 8, B::STORAGE);
        let lists = LISTS as u64;
        let most = MOST_BATCHES as u64;

        let mut points = Vec::new();
        let mut indices = Vec::new();
        let mut keep = |mesh: solids::Mesh| {
            let part = Part { indices: indices.len() as u32..(indices.len() + mesh.indices.len()) as u32, base: points.len() as i32 };
            points.extend(mesh.points);
            indices.extend(mesh.indices);
            part
        };
        let (at, mesh) = solids::cave(island);
        // The shader takes the first one for the cave.
        let mut fixed = vec![(at, keep(mesh))];
        fixed.extend(solids::crags(island).into_iter().map(|(at, mesh)| (at, keep(mesh))));

        const HOLE: usize = 1024;
        let (hole_area, holes) = solids::hole(island, HOLE);
        let hole = gpu.texture("hole", [HOLE as u32; 2], wgpu::TextureFormat::R32Float, U::COPY_DST);
        gpu.upload(&hole.texture, 0, 0, [HOLE as u32; 2], bytemuck::cast_slice(&holes));

        let (shadow_maps, shadow_layers) = shadow_maps(&gpu, settings.shadows);
        let lut = |label, size, format| gpu.texture(label, size, format, U::STORAGE_BINDING);
        let waves = |mips| {
            let size = [WAVES, WAVES, water::CASCADES];
            gpu.texture_with("waves", size, mips, wgpu::TextureDimension::D2, HDR, U::STORAGE_BINDING)
        };
        let (wave_shift, wave_slope) = (waves(1), waves(WAVE_MIPS));
        let level = |mip| {
            wave_slope.texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: mip,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let wave_mips = (1..WAVE_MIPS).map(|mip| [level(mip - 1), level(mip)]).collect();
        let (ripples, ripple_indices, spray) = water::fresh(island);

        let globals = gpu.buffer("globals", size_of::<Globals>() as u64, B::UNIFORM);
        let shared_layout = shared_layout(&gpu);
        let shared = shared_group(&gpu, &shared_layout, &globals, &land, &library, &burning);
        let pictures_layout = pictures_layout(&gpu);
        let pictures = pictures_group(&gpu, &pictures_layout, &library);
        let builder = Builder { gpu: &gpu, shared: &shared_layout, pictures: &pictures_layout };
        let programs = Programs::new(&builder, &settings, screen);
        gpu.keep_cache();
        let waits = window.is_none();
        let canvas = waits.then(|| canvas(&gpu, size, screen));
        let pace = Pace::new(settings.budget, settings.scale);
        Ok(Self {
            targets: Targets::new(&gpu, size, pace.scale()),
            pace,
            detail_scale: settings.scale,
            shadow_side: settings.shadows,
            took: None,
            timers: Timers::new(&gpu),
            views: gpu.buffer("views", VIEWS as u64 * size_of::<View>() as u64, B::UNIFORM),
            strewn: gpu.buffer("strewn", 16, B::STORAGE | B::INDIRECT),
            counts: gpu.buffer("counts", lists * most * 4, B::STORAGE),
            found: gpu.buffer("found", lists * u64::from(SEEN) * 8, B::STORAGE),
            totals: gpu.buffer("totals", lists * 32, B::STORAGE | B::INDIRECT | B::COPY_SRC),
            draws: gpu.buffer("draws", lists * most * 20, B::STORAGE | B::INDIRECT),
            visible: gpu.buffer("visible", lists * u64::from(SEEN) * 8, B::STORAGE),
            squares: gpu.buffer("squares", (MOST_SQUARES * size_of::<Square>()) as u64, B::VERTEX),
            solid_points: gpu.filled("solids", &points, B::VERTEX),
            solid_indices: gpu.filled("solids", &indices, B::INDEX),
            grass_cells: gpu.buffer("grass cells", GRASS_GROUPS * 4, B::STORAGE),
            grass_groups: gpu.buffer("grass groups", 16, B::STORAGE | B::INDIRECT),
            grass_blades: gpu.buffer("blades", BLADES.iter().map(|&(count, _)| u64::from(count) * 32).sum(), B::STORAGE),
            grass_draws: gpu.buffer("blades", BLADES.len() as u64 * 20, B::STORAGE | B::INDIRECT),
            grass_indices: gpu.filled("blades", &blade_indices(), B::INDEX),
            bodies: gpu.buffer("bodies", (fixed.len() * size_of::<Instance>()) as u64, B::STORAGE),
            hole_area: gpu.filled("hole", &[hole_area], B::UNIFORM),
            hole_square: hole_area,
            lawn: Vec4::new(island.info.lookout.eye.x as f32, island.info.lookout.eye.z as f32, 130.0, 190.0),
            transmittance: lut("transmittance", [256, 64], HDR),
            scatter: lut("scatter", [32, 32], HDR),
            sky: lut("sky", [256, 128], HDR),
            air: gpu.texture_with("air", AIR, 1, wgpu::TextureDimension::D3, HDR, U::STORAGE_BINDING),
            ambient: gpu.buffer("ambient", 9 * 16, B::STORAGE),
            shade: gpu.texture_with(
                "shade",
                [SHADE, SHADE, 2],
                1,
                wgpu::TextureDimension::D2,
                wgpu::TextureFormat::Rg16Float,
                U::STORAGE_BINDING,
            ),
            spectrum: gpu.buffer("spectrum", u64::from(WAVES * WAVES * water::CASCADES) * 16, B::STORAGE),
            spectrum_wind: Vec2::ZERO,
            rings: Rings::default(),
            ringed: gpu.buffer("rings", rings::BYTES, B::STORAGE),
            dust: Dust::default(),
            trails: Trails::default(),
            balls: Balls::default(),
            blazes: Blazes::default(),
            wounds: HashMap::new(),
            dusty: gpu.buffer("dust", dust::BYTES, B::STORAGE),
            threads: gpu.buffer("trails", trails::BYTES, B::STORAGE),
            waves: gpu.buffer("waves", u64::from(WAVES * WAVES * water::CASCADES) * 32, B::STORAGE),
            wave_shift,
            wave_slope,
            wave_mips,
            ripples: gpu.filled("ripples", &ripples, B::VERTEX),
            ripple_indices: gpu.filled("ripples", &ripple_indices, B::INDEX),
            ripple_count: ripple_indices.len() as u32,
            spray: gpu.filled("spray", &spray, B::VERTEX),
            spray_count: spray.len() as u32,
            cloud_lumps: gpu.texture_with(
                "cloud lumps",
                [128; 3],
                1,
                wgpu::TextureDimension::D3,
                wgpu::TextureFormat::Rgba8Unorm,
                U::STORAGE_BINDING,
            ),
            cloud_map: lut("cloud map", [512; 2], wgpu::TextureFormat::Rgba8Unorm),
            cloud_shade: lut("cloud shade", [512; 2], wgpu::TextureFormat::Rgba8Unorm),
            island: scene.island.clone(),
            burning,
            jets,
            bare: Bare::new(&gpu, library.portraits.len()),
            empty: gpu.texture("empty", [1; 2], HDR, U::COPY_DST),
            bins: gpu.buffer("bins", 64 * 4, B::STORAGE),
            exposure: gpu.buffer("exposure", 32, B::STORAGE | B::COPY_SRC),
            letters: Letters::load(&gpu, assets)?,
            letter_buffer: gpu.buffer("letters", 8192 * size_of::<Letter>() as u64, B::VERTEX),
            #[cfg(feature = "overlay")]
            overlay: crate::overlay::Painter::new(&gpu, screen),
            gpu,
            window,
            canvas,
            screen,
            settings,
            shared_layout,
            shared,
            pictures_layout,
            pictures,
            programs,
            land,
            library,
            globals,
            crowds,
            crowd_list,
            fixed,
            dragons,
            sheep,
            deer,
            trout,
            hole,
            shadow_maps,
            shadow_layers,
            maps: [None; CASCADES],
            map_light: Vec3::ZERO,
            last: None,
            frame: 0,
            waits,
            shade_turn: 0,
            shaded_from: [DVec2::MAX; SHADE_TURNS],
            shaded_hour: -1.0,
            air_haze: -1.0,
            focus: None,
        })
    }

    pub fn card(&self) -> &str {
        &self.gpu.name
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Milliseconds of the card for each pass, averaged over some frames.
    pub fn times(&self) -> &[(&'static str, f32)] {
        &self.timers.times
    }

    /// The same for one frame, which was drawn a few frames ago.
    pub fn last_times(&self) -> &[(&'static str, f32)] {
        &self.timers.last
    }

    /// Milliseconds that a thread beside the game needed to send the last frame. Only for measurements, because it waits.
    pub fn sending(&self) -> f32 {
        self.gpu.sending()
    }

    /// Drawn pixels per pixel of the screen, along each side. It goes down when the card is too slow.
    pub fn scale(&self) -> f32 {
        self.pace.scale()
    }

    /// Changes the scale as a slow frame would. Only for measurements.
    pub fn choose_scale(&mut self, scale: f32) {
        self.pace.choose(scale);
        self.targets = self.targets.at(&self.gpu, scale);
    }

    pub fn change(&mut self, settings: Settings) {
        if settings == self.settings {
            return;
        }
        if settings.shadows != self.settings.shadows {
            (self.shadow_maps, self.shadow_layers) = shadow_maps(&self.gpu, settings.shadows);
            self.maps = [None; CASCADES];
        }
        self.pace = Pace::new(settings.budget, settings.scale);
        self.targets = Targets::new(&self.gpu, self.targets.output, self.pace.scale());
        self.settings = settings;
        let builder = Builder { gpu: &self.gpu, shared: &self.shared_layout, pictures: &self.pictures_layout };
        self.programs = Programs::new(&builder, &self.settings, self.screen);
        self.last = None;
    }

    /// Reads the shaders again. If one of them is wrong, the old ones stay and this says why.
    pub fn reload(&mut self) -> Result<(), String> {
        let scope = self.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let builder = Builder { gpu: &self.gpu, shared: &self.shared_layout, pictures: &self.pictures_layout };
        let programs = Programs::new(&builder, &self.settings, self.screen);
        match pollster::block_on(scope.pop()) {
            Some(error) => Err(error.to_string()),
            None => {
                self.programs = programs;
                self.air_haze = -1.0;
                Ok(())
            }
        }
    }

    pub fn resize(&mut self, size: [u32; 2]) {
        if size.contains(&0) || size == self.targets.output {
            return;
        }
        // No frame may be on its way to the window while that changes.
        self.gpu.settle();
        if let Some(window) = &mut self.window {
            [window.about.width, window.about.height] = size;
            window.surface.configure(&self.gpu.device, &window.about);
        } else {
            self.canvas = Some(canvas(&self.gpu, size, self.screen));
        }
        self.targets = Targets::new(&self.gpu, size, self.pace.scale());
        self.last = None;
    }

    /// Whether to wait for the screen before showing the next picture.
    pub fn wait_for_screen(&mut self, wait: bool) {
        self.gpu.settle();
        if let Some(window) = &mut self.window {
            window.about.present_mode = if wait { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
            window.surface.configure(&self.gpu.device, &window.about);
        }
    }

    /// Whether each frame waits until all of its land is there, as pictures do. In a window it comes bit by bit.
    pub fn wait_for_land(&mut self, wait: bool) {
        self.waits = wait;
    }

    /// Forgets the last frames, after the camera jumped.
    pub fn cut(&mut self) {
        self.last = None;
    }

    /// Chooses all detail as if the eye were at another place, and starts anew, so that the same
    /// frames always give the same picture. Two of them differ only in what pops in between.
    pub fn choose_detail_from(&mut self, place: Option<DVec3>) {
        self.focus = place;
        self.frame = 0;
        self.maps = Default::default();
        (self.shade_turn, self.shaded_hour) = (0, -1.0);
        self.cut();
    }

    /// Takes the pictures that stand in for far trees. For each tree it gives the name, and colours,
    /// normals, depths and openness of all pictures, `over` times as large as the game wants them.
    pub fn portraits(&mut self, over: u32, mut take: impl FnMut(&str, usize, Vec<[f32; 8]>)) {
        const SHAPE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
        const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
        let builder = Builder { gpu: &self.gpu, shared: &self.shared_layout, pictures: &self.pictures_layout };
        let look = Look {
            vertex: "portrait",
            fragment: Some("develop"),
            targets: &[COLOR, SHAPE],
            buffers: &[Some(CORNER)],
            depth: Some((wgpu::CompareFunction::Greater, true)),
            ..Default::default()
        };
        let program = builder.draw("portrait", look);
        let side = FACE_SIDE * over;
        let size = [side * FACES, side];
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        let targets = [COLOR, SHAPE].map(|format| self.gpu.texture("portraits", size, format, usage));
        let depth = self.gpu.texture("portraits", size, DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let bytes = u64::from(size[0] * size[1]) * 8;
        let copies = [0, 1].map(|_| self.gpu.buffer("portraits", bytes, wgpu::BufferUsages::COPY_SRC));
        let bound = group(&self.gpu, &program.layout, &[&self.crowds.objects, &self.library.batches, &self.visible]);
        for portrait in &self.library.portraits {
            let mut all = Vec::with_capacity((size[0] * size[0]) as usize);
            for row in 0..FACES {
                let mut encoder = self.gpu.encoder("portraits");
                {
                    let clear = Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store });
                    let mut pass = begin(&mut encoder, "portraits", &[&targets[0].view, &targets[1].view], Some((&depth.view, clear)));
                    pass.set_pipeline(&program.pipeline);
                    pass.set_bind_group(0, &self.shared, &[]);
                    pass.set_bind_group(1, &bound, &[]);
                    pass.set_bind_group(2, &self.pictures, &[]);
                    pass.set_vertex_buffer(0, self.library.corners.slice(..));
                    pass.set_index_buffer(self.library.indices.slice(..), wgpu::IndexFormat::Uint32);
                    for x in 0..FACES {
                        pass.set_viewport((x * side) as f32, 0.0, side as f32, side as f32, 0.0, 1.0);
                        pass.set_immediates(0, bytemuck::bytes_of(&[portrait.batches[0], portrait.batches[1], x, row]));
                        pass.draw_indexed(portrait.indices.clone(), portrait.base, 0..1);
                    }
                }
                for (texture, copy) in targets.iter().zip(&copies) {
                    encoder.copy_texture_to_buffer(
                        texture.texture.as_image_copy(),
                        wgpu::TexelCopyBufferInfo {
                            buffer: copy,
                            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 8), rows_per_image: None },
                        },
                        texture.texture.size(),
                    );
                }
                self.gpu.queue().submit([encoder.finish()]);
                let [colors, shapes]: [Vec<[u16; 4]>; 2] = [0, 1].map(|i| self.gpu.read(&copies[i], (size[0] * size[1]) as usize));
                all.extend(colors.iter().zip(&shapes).map(|(color, shape)| {
                    let number = |i: usize| from_half(if i < 4 { color[i] } else { shape[i - 4] });
                    std::array::from_fn::<f32, 8, _>(number)
                }));
            }
            take(&portrait.name, size[0] as usize, all);
        }
    }

    /// The rings on calm water, until someone says otherwise.
    pub fn rings(&mut self, rings: &Rings) {
        self.rings.clone_from(rings);
    }

    /// What flies through the air where something hit the land, until someone says otherwise.
    pub fn dust(&mut self, dust: &Dust) {
        self.dust.clone_from(dust);
    }

    /// The threads of mist behind the tips of wings, until someone says otherwise.
    pub fn trails(&mut self, trails: &Trails) {
        self.trails.clone_from(trails);
    }

    /// The balls of fire in the air, and what is left of them, until someone says otherwise.
    pub fn balls(&mut self, balls: &Balls) {
        self.balls.clone_from(balls);
    }

    /// What claws did to dragons, for the number of each that has any of that, until someone says otherwise.
    pub fn wounds(&mut self, wounds: HashMap<u64, Vec<Wound>>) {
        self.wounds = wounds;
    }

    /// The dragons that burn, and the breath that lands on them, until someone says otherwise.
    pub fn blazes(&mut self, blazes: &Blazes) {
        self.blazes.clone_from(blazes);
    }

    /// What the next frame shows above everything else.
    #[cfg(feature = "overlay")]
    pub fn overlay(&mut self, overlay: crate::overlay::Overlay) {
        // The last frame may still be on its way to the card, and it needs the textures as they are.
        self.gpu.settle();
        self.overlay.take(&self.gpu, overlay);
    }

    /// Draws one frame. Without a window it goes to [`Self::picture`].
    pub fn draw(&mut self, frame: &Frame) {
        self.draw_with_tiles(frame, &[]);
    }

    /// As in [Self::draw], with pictures and plates below the signs and letters.
    pub fn draw_with_tiles(&mut self, frame: &Frame, overlay: &[Tile]) {
        use wgpu::CurrentSurfaceTexture as Current;
        self.gpu.settle();
        let measured = self.timers.measured;
        self.timers.collect();
        if self.timers.measured != measured {
            let time = self.took.take().unwrap_or_else(|| self.timers.last.iter().map(|time| time.1).sum());
            if let Some(scale) = self.pace.feed(time, self.timers.scale) {
                self.targets = self.targets.at(&self.gpu, scale);
            }
        }
        let shown = match &self.window {
            None => None,
            Some(window) => match window.surface.get_current_texture() {
                Current::Success(shown) | Current::Suboptimal(shown) => Some(shown),
                Current::Outdated | Current::Lost => {
                    window.surface.configure(&self.gpu.device, &window.about);
                    return;
                }
                _ => return,
            },
        };
        let screen = match (&shown, &self.canvas) {
            (Some(shown), _) => shown.texture.create_view(&Default::default()),
            (None, Some(canvas)) => canvas.view.clone(),
            (None, None) => return,
        };
        let mut encoder = self.gpu.encoder("frame");
        self.timers.begin(&mut encoder);
        self.record(&mut encoder, frame, &screen, overlay);
        let sent = self.timers.finish(&mut encoder, self.pace.scale());
        let ask = self.timers.ask(sent);
        self.gpu.send(encoder, move |queue| {
            ask();
            if let Some(shown) = shown {
                queue.present(shown);
            }
        });
        self.frame = self.frame.wrapping_add(1);
    }

    /// Waits until the card has drawn everything.
    pub fn wait(&self) {
        self.gpu.settle();
        // It only fails if the card is gone, and then the next frame says so.
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
    }

    /// Triangles of trees and plants in each view, camera first, and at last those that change their
    /// detail. This waits for the card.
    pub fn triangles(&self) -> [u32; LISTS] {
        let totals: Vec<u32> = self.gpu.read(&self.totals, LISTS * 8);
        std::array::from_fn(|i| totals[i * 8 + 5])
    }

    /// What the last frame was asked to show, and how much of that there was room for. Only for measurements.
    pub fn room(&self) -> [(&'static str, [usize; 2]); 9] {
        let [pages, boxes] = self.burning.room();
        let totals: Vec<u32> = self.gpu.read(&self.totals, LISTS * 8);
        let seen = (0..LISTS).map(|i| totals[i * 8 + 3] as usize).max().unwrap_or(0);
        [
            ("trees, rocks", self.crowds.count()),
            ("in one view", [seen, seen.min(SEEN as usize)]),
            ("dragons", self.dragons.room()),
            ("sheep", self.sheep.room()),
            ("deer", self.deer.room()),
            ("trout", self.trout.room()),
            ("breaths", [self.jets.wanted, self.jets.count]),
            ("burning land", pages),
            ("flames, smoke", boxes),
        ]
    }

    /// The size and the pixels of the last frame, four bytes for each. Only without a window.
    pub fn picture(&self) -> ([u32; 2], Vec<u8>) {
        let canvas = self.canvas.as_ref().expect("a renderer for pictures");
        let [width, height] = canvas.size();
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let copy = self.gpu.buffer("picture", u64::from(row * height), wgpu::BufferUsages::COPY_SRC);
        let mut encoder = self.gpu.encoder("picture");
        encoder.copy_texture_to_buffer(
            canvas.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &copy,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            canvas.texture.size(),
        );
        self.gpu.queue().submit([encoder.finish()]);
        let bytes: Vec<u8> = self.gpu.read(&copy, (row * height) as usize);
        let rows = bytes.chunks(row as usize).flat_map(|line| &line[..width as usize * 4]);
        ([width, height], rows.copied().collect())
    }

    /// Fits the shadow maps to the camera. Each covers a ball, so it doesn't change size when the
    /// camera turns.
    fn cascades(&self, camera: &Camera, to_light: Vec3) -> [Cascade; CASCADES] {
        let output = self.targets.output;
        let aspect = output[0] as f32 / output[1] as f32;
        let wide = (camera.view / 2.0).tan() * (1.0 + aspect * aspect).sqrt();
        let reach = self.settings.shadow_reach;
        let ends = [0.018, 0.075, 0.28, 1.0].map(|share| share * reach);
        // The axes of the light: z points to it.
        let up = if to_light.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
        let right = up.cross(to_light).normalize();
        let axes = [right, to_light.cross(right), to_light];
        let ahead = camera.ahead();
        let mut start = 0.0;
        ends.map(|end| {
            // The smallest ball around this part of the view.
            let middle = ((start + end) / 2.0 * (1.0 + wide * wide)).min(end);
            let radius = (middle - end).hypot(end * wide).max((middle - start).hypot(start * wide));
            start = end * 0.92;
            let texel = 2.0 * radius / self.shadow_side as f32;
            // Steps of whole texels in the world keep edges still.
            let middle = (ahead * middle).as_dvec3() + camera.eye;
            let snap = |axis: Vec3| {
                let along = axis.as_dvec3().dot(middle);
                let whole = (along / f64::from(texel)).round() * f64::from(texel);
                (whole - axis.as_dvec3().dot(camera.eye)) as f32
            };
            let [x, y, z] = axes.map(snap);
            let deep = radius + 600.0;
            // Reversed depth: 1 is nearest to the light.
            let row = |axis: Vec3, scale: f32, add: f32| axis.extend(0.0) * scale + Vec4::W * add;
            let clip = Mat4::from_cols(
                row(axes[0], 1.0 / radius, -x / radius),
                row(axes[1], 1.0 / radius, -y / radius),
                row(axes[2], 0.5 / deep, 0.5 - 0.5 * z / deep),
                Vec4::W,
            )
            .transpose();
            (clip, texel, 2.0 * deep)
        })
    }

    fn record(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &Frame, screen: &wgpu::TextureView, overlay: &[Tile]) {
        let camera = &frame.camera;
        let chooser = self.focus.unwrap_or(camera.eye);
        let focus = (chooser - camera.eye).as_vec3();
        // After a jump nobody should see the land come.
        let wait = self.waits || self.last.is_none();
        self.land.mosaic.follow(&self.gpu, &self.island, chooser, wait);
        for (first, numbers) in self.crowds.follow(&self.gpu, &self.island, chooser, wait) {
            self.burning.stand(&self.gpu, first, numbers);
        }
        self.island.tiles.rest();
        let weather = frame.weather;
        let [now, old] = if self.frame.is_multiple_of(2) { [0, 1] } else { [1, 0] };
        self.targets.fit_halves(&self.gpu, now);
        let size = Vec2::from(self.targets.size.map(|x| x as f32));
        let output = Vec2::from(self.targets.output.map(|x| x as f32));
        let fresh = u32::from(self.last.is_none());

        // The camera.
        let focal = size.y / 2.0 / (camera.view / 2.0).tan();
        let project = |jitter: Vec2| {
            let (x, y) = (2.0 * focal / size.x, 2.0 * focal / size.y);
            // Nothing is too far away: depth is NEAR divided by the distance.
            Mat4::from_cols(
                Vec4::new(x, 0.0, 0.0, 0.0),
                Vec4::new(0.0, y, 0.0, 0.0),
                Vec4::new(-jitter.x * 2.0 / size.x, jitter.y * 2.0 / size.y, 0.0, -1.0),
                Vec4::new(0.0, 0.0, NEAR, 0.0),
            )
        };
        let turn = Mat4::from_quat(camera.turn().inverse());
        // More steps if there are fewer pixels.
        let steps = (8.0 / (self.pace.scale() * self.pace.scale())).ceil() as u32;
        let i = self.frame % steps + 1;
        let jitter = Vec2::new(halton(i, 2) - 0.5, halton(i, 3) - 0.5);
        let steady = project(Vec2::ZERO) * turn;
        let clip = project(jitter) * turn;
        let (before, last_time) = match &self.last {
            Some(last) => (last.steady * Mat4::from_translation((camera.eye - last.eye).as_vec3()), last.time),
            None => (steady, frame.time),
        };
        let cell = (camera.eye / 64.0).round() * 64.0;

        // The light.
        let (to_light, light) = sky::light(frame.hour, camera.eye.y as f32, weather.haze);
        // Detail follows the scale within a few tenths of a second, or a whole wood would change in one frame.
        let behind = if fresh == 1 { 0.0 } else { self.detail_scale - self.pace.scale() };
        self.detail_scale = self.pace.scale() + behind * 0.9;
        // What nobody can see in fewer pixels is also left out of shadows, fire and clouds.
        let eased = self.detail_scale / self.settings.scale;
        let shadow_side = shadow_side(self.settings.shadows, eased);
        let turned = self.map_light.dot(to_light) < 0.99995 || shadow_side != self.shadow_side;
        self.shadow_side = shadow_side;
        let mut cascades = self.cascades(camera, to_light);
        let mut fresh_maps = [true; CASCADES];
        for (i, cascade) in cascades.iter_mut().enumerate() {
            // The third in every second frame, and the last in every fourth, but never both.
            let turn = [true, true, self.frame.is_multiple_of(2), self.frame % 4 == 1][i];
            match &self.maps[i] {
                Some((old, eye)) if !turn && !turned && self.last.is_some() => {
                    fresh_maps[i] = false;
                    *cascade = (old.0 * Mat4::from_translation((camera.eye - *eye).as_vec3()), old.1, old.2);
                }
                _ => self.maps[i] = Some((*cascade, camera.eye)),
            }
        }
        if fresh_maps == [true; CASCADES] || turned {
            self.map_light = to_light;
        }
        // Flames are drawn as fine as everything else, until there are so many that it would take too long.
        let fire_step = self.burning.step(self.settings.fire * size.x * size.y);
        // What each view sees. Shadows get simpler together with the picture.
        let share = eased.powi(2);
        let pixels = focal * self.detail_scale / self.pace.scale();
        let camera_sides = frustum(&steady, true);
        let mut views =
            vec![View { sides: camera_sides, pixels, density: self.settings.detail, smallest: 1.6, pictures: self.settings.pictures }];
        views.extend(cascades.iter().map(|(clip, texel, _)| View {
            sides: frustum(clip, false),
            pixels: 1.0 / texel,
            density: self.settings.detail * 0.35 * share,
            smallest: 2.2,
            pictures: 0.0,
        }));
        // Far shadows hardly change, so they are drawn only now and then.
        for (view, _) in views[1..].iter_mut().zip(&fresh_maps).filter(|(_, fresh)| !**fresh) {
            view.smallest = f32::MAX;
        }
        self.gpu.write(&self.views, &views);
        let blowing = wind::blowing(weather);
        // Trees, everything that burns, and the rest need nothing from each other.
        let trees = || {
            let near = self.crowds.near(|crowd| {
                let p = (crowd.middle - camera.eye.as_vec3()).extend(1.0);
                let far = p.xyz().length() - crowd.radius;
                let seen = views.iter().enumerate().map(|(i, view)| {
                    let size = 2.0 * crowd.largest * view.pixels / if i == 0 { far.max(0.5) } else { 1.0 };
                    let inside = view.sides.iter().all(|side| side.dot(p) > -crowd.radius);
                    u32::from(size >= view.smallest && inside) << i
                });
                seen.sum()
            });
            self.gpu.write(&self.crowd_list, &near);
            near.len() as u32
        };
        let others = || {
            let mut squares = Vec::new();
            let mut ranges = Vec::new();
            for (i, view) in views.iter().enumerate() {
                let start = squares.len();
                if i > 0 && !fresh_maps[i - 1] {
                    ranges.push(start as u32..start as u32);
                    continue;
                }
                self.land.select(camera.eye, focus, self.settings.land, &view.sides, i.saturating_sub(1).min(3), &mut squares);
                squares.truncate(MOST_SQUARES);
                squares[start..].sort_by_key(|square| square.touches(self.hole_square));
                ranges.push(start as u32..squares.len() as u32);
            }
            let start = squares.len();
            water::sea(&self.land, camera.eye, focus, self.settings.land * 0.35, &camera_sides, &mut squares);
            squares.truncate(MOST_SQUARES);
            let sea = start as u32..squares.len() as u32;
            self.gpu.write(&self.squares, &squares);
            // Only patches with the cave have to ask where the hole is.
            let around_hole = squares[..ranges[0].end as usize].partition_point(|square| !square.touches(self.hole_square));
            let around_hole = around_hole as u32..ranges[0].end;
            if self.spectrum_wind != blowing {
                self.gpu.write(&self.spectrum, &water::spectrum(blowing));
                self.spectrum_wind = blowing;
            }

            // Meshes that stand alone. The camera moves, and they don't.
            let instances: Vec<_> = (self.fixed.iter())
                .map(|&(at, _)| {
                    let now = (at - camera.eye).as_vec3().extend(0.0);
                    Instance { now, before: now }
                })
                .collect();
            self.gpu.write(&self.bodies, &instances);
            self.dragons.show(&self.gpu, frame.dragons, (&self.blazes.soot(), &self.wounds), camera.eye, self.last.is_some(), &views);
            let clean = (&HashMap::new(), &HashMap::new());
            self.sheep.show(&self.gpu, frame.sheep, clean, camera.eye, self.last.is_some(), &views);
            self.deer.show(&self.gpu, frame.deer, clean, camera.eye, self.last.is_some(), &views);
            self.trout.show(&self.gpu, frame.trout, clean, camera.eye, self.last.is_some(), &views);
            self.gpu.write(&self.ringed, &self.rings.packed(camera.eye, frame.time));
            let bursts = self.dust.packed(camera.eye, frame.time);
            if !bursts.is_empty() {
                self.gpu.write(&self.dusty, &bursts);
            }
            let threads = self.trails.packed(camera.eye, frame.time);
            if !threads.is_empty() {
                self.gpu.write(&self.threads, &threads);
            }
            (ranges, sea, around_hole, bursts.len() as u32, threads.len() as u32)
        };
        let fire = || {
            let keep = || self.burning.keep(&self.gpu, frame, &self.island, &self.crowds);
            let breathe = || self.jets.show(&self.gpu, frame.fires, (&self.balls, &self.blazes), frame.time, camera.eye.as_vec3(), blowing);
            let (_, breath) = rayon::join(keep, breathe);
            self.burning.show(&self.gpu, frame, (&self.jets, breath), &self.island, &views[0]);
        };
        let (_, (near, (ranges, sea, around_hole, bursts, threads))) = rayon::join(fire, || rayon::join(trees, others));

        // Seconds are counted from a round number, because 32 bits don't last for days.
        let wrapped = |time: f64| (time % 3600.0) as f32;
        self.gpu.write(
            &self.globals,
            &[Globals {
                clip,
                unclip: clip.inverse(),
                steady,
                before,
                eye_cell: cell.as_vec3(),
                time: wrapped(frame.time),
                eye_rest: (camera.eye - cell).as_vec3(),
                last_time: wrapped(frame.time) - (frame.time - last_time) as f32,
                eye: camera.eye.as_vec3(),
                frame: self.frame,
                size,
                output,
                jitter,
                focal,
                near: NEAR,
                to_sun: sun(frame.hour),
                haze: weather.haze,
                to_moon: sky::moon(frame.hour),
                mist: sky::mist(frame.hour) * weather.haze,
                to_light,
                cloud_base: weather.cloud_base,
                light,
                cloud_cover: weather.cloud_cover,
                wind: blowing,
                drift: (blowing.as_dvec2() * 1.4 * frame.time % 96_000.0).as_vec2(),
                shadow_clip: cascades.map(|cascade| cascade.0),
                shadow_texel: Vec4::from(cascades.map(|cascade| cascade.1)),
                shadow_depth: Vec4::from(cascades.map(|cascade| cascade.2)),
                patch_area: self.land.patch_area,
                land_blends: self.land.mosaic.blends(chooser),
                lawn: self.lawn,
                shadow_size: shadow_side as f32,
                grass_reach: self.settings.grass,
                under: self.island.water(camera.eye.x, camera.eye.z).map_or(0.0, |level| (f64::from(level) - camera.eye.y).max(0.0) as f32),
                ahead: self.pace.scale() / self.detail_scale,
                focus,
                burn_time: self.burning.beat(frame.time),
                trees: self.crowds.reach()[0],
                fire_step,
                shadow_part: shadow_side as f32 / self.settings.shadows as f32,
                coarse: (1.0 / eased).clamp(1.0, MOST_COARSE),
            }],
        );

        let gpu = &self.gpu;
        let programs = &self.programs;
        let targets = &self.targets;
        let shared = &self.shared;
        let steps = &mut Steps::new(gpu, shared, encoder);
        let tiles = |size: [u32; 2]| [size[0].div_ceil(8), size[1].div_ceil(8), 1];

        // Sky.
        if self.air_haze != weather.haze {
            steps.run(&programs.transmittance, &[&self.transmittance], &[], tiles([256, 64]));
            steps.run(&programs.scatter, &[&self.transmittance, &self.scatter], &[], tiles([32, 32]));
            steps.run(&programs.cloud_noise, &[&self.cloud_lumps], &[], [32; 3]);
            self.air_haze = weather.haze;
        }
        let jumped = (frame.hour - self.shaded_hour).abs() > 0.15;
        self.shaded_hour = frame.hour;
        let here = DVec2::new(chooser.x, chooser.z);
        let mut shade = |map: usize, row: u32, rows: u32| {
            let corner = (here / SHADE_STEPS[map]).round().as_ivec2() - SHADE as i32 / 2;
            let part = [corner.x as u32, corner.y as u32, row, map as u32];
            steps.run(&programs.shade, &[&self.shade], bytemuck::bytes_of(&part), tiles([SHADE, rows]));
        };
        if jumped {
            shade(1, 0, SHADE);
        }
        if jumped || self.shaded_from.iter().any(|from| from.distance(here) > SHADE_ROOM) {
            shade(0, 0, SHADE);
            self.shaded_from = [here; SHADE_TURNS];
        }
        shade(self.shade_turn % 2, self.shade_turn as u32 / 2 * SHADE_ROWS, SHADE_ROWS);
        self.shaded_from[self.shade_turn] = here;
        self.shade_turn = (self.shade_turn + 1) % SHADE_TURNS;
        steps.run(&programs.view, &[&self.transmittance, &self.scatter, &self.sky], &[], tiles([256, 128]));
        steps.run(
            &programs.air,
            &[&self.transmittance, &self.scatter, &self.shade, &self.cloud_shade, &self.air],
            &[],
            tiles([AIR[0], AIR[1]]),
        );
        steps.run(&programs.ambient, &[&self.sky, &self.ambient], &[], [1, 1, 1]);
        // Clouds drift slowly, so their map and their shadows take turns.
        let turn = self.shade_turn % 4;
        if jumped || turn == 0 {
            steps.run(&programs.cloud_map, &[&self.cloud_map], &[], tiles([512; 2]));
        }
        if jumped || turn == 2 {
            steps.run(&programs.cloud_shade, &[&self.cloud_map, &self.cloud_lumps, &self.cloud_shade], &[], tiles([512; 2]));
        }
        self.timers.mark(steps.encoder(), "sky");
        self.burning.burn(steps, &programs.burn);
        self.bare.want(self.burning.fresh().filter_map(|[kind, luck]| self.library.portrait(kind, luck)));
        if self.bare.waits() {
            let lists: [&dyn Bound; 2] = [&self.crowds.objects, &self.visible];
            self.bare.take(gpu, steps.encoder(), &programs.bare, &self.library, [&self.shared, &self.pictures], lists);
        }
        self.timers.mark(steps.encoder(), "fire");

        // Waves.
        let level = &self.wave_mips[0][0];
        let bound: [&dyn Bound; 4] = [&self.spectrum, &self.waves, &self.wave_shift, level];
        steps.run(&programs.wave_rows, &bound, &[], [WAVES, water::CASCADES, 1]);
        steps.run(&programs.wave_columns, &bound, &[], [WAVES, water::CASCADES, 1]);
        for (i, [large, small]) in self.wave_mips.iter().enumerate() {
            let [x, y, _] = tiles([WAVES >> (i + 1); 2]);
            steps.run(&programs.halve, &[large, small], &[], [x, y, water::CASCADES]);
        }
        self.timers.mark(steps.encoder(), "waves");

        // Depth of the land, which hides things behind it.
        let land_group = group(gpu, &programs.land.layout, &[&self.hole, &self.hole_area]);
        let clear = Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store });
        let draw_land = |pass: &mut wgpu::RenderPass, program: &Draw, range: std::ops::Range<u32>, view: Option<u32>| {
            pass.set_pipeline(&program.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &land_group, &[]);
            if let Some(view) = view {
                pass.set_immediates(0, bytemuck::bytes_of(&view));
            }
            pass.set_vertex_buffer(0, self.squares.slice(..));
            pass.set_index_buffer(self.land.indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..self.land.index_count, 0, range);
        };
        {
            let mut pass = begin(steps.encoder(), "land depth", &[], Some((&targets.depth.view, clear)));
            draw_land(&mut pass, &programs.land_depth, 0..around_hole.start, None);
            draw_land(&mut pass, &programs.land_depth_hole, around_hole.clone(), None);
        }
        let half = targets.pyramid.size();
        steps.run(&programs.pyramid_first, &[&targets.depth, &targets.pyramid_mips[0]], &[], tiles(half));
        for i in 1..targets.pyramid_mips.len() {
            let size = half.map(|x| (x >> i).max(1));
            steps.run(&programs.pyramid, &[&targets.pyramid_mips[i - 1], &targets.pyramid_mips[i]], &[], tiles(size));
        }
        self.timers.mark(steps.encoder(), "land depth");

        // Small plants around the camera, and then everything that a view sees.
        steps.encoder().clear_buffer(&self.strewn, 0, None);
        for (tall, square, reach) in [(0u32, 0.95f32, self.settings.plants), (1, 1.7, self.settings.plants * 2.4)] {
            let side = ((2.0 * reach / square) as u32 + 2).next_multiple_of(8);
            let range = [ROOM, PLANTS, side, tall, square.to_bits(), reach.to_bits()];
            let bound: [&dyn Bound; 4] = [&self.views, &self.crowds.objects, &self.strewn, &self.library.plants];
            steps.run(&programs.strew, &bound, bytemuck::bytes_of(&range), [side / 8, side / 8, 1]);
        }
        let bound: [&dyn Bound; 4] = [&self.views, &self.crowds.objects, &self.strewn, &self.library.plants];
        steps.run(&programs.strewn, &bound, bytemuck::bytes_of(&[ROOM, PLANTS, 0, 0, 0, 0]), [1, 1, 1]);
        // Blades of grass: squares of land first, and then each blade in them.
        steps.encoder().clear_buffer(&self.grass_groups, 0, None);
        steps.encoder().clear_buffer(&self.grass_draws, 0, None);
        let side = ((2.0 * self.settings.grass / 4.0) as u32 + 2).next_multiple_of(8);
        let range = [side, self.settings.thick.to_bits()];
        let bound: [&dyn Bound; 4] = [&self.views, &self.grass_cells, &self.grass_groups, &targets.pyramid];
        steps.run(&programs.grass_cells, &bound, bytemuck::bytes_of(&range), [side / 8, side / 8, 1]);
        steps.run(&programs.grass_groups, &bound, bytemuck::bytes_of(&range), [1, 1, 1]);
        let bound: [&dyn Bound; 4] = [&self.views, &self.grass_cells, &self.grass_blades, &self.grass_draws];
        steps.run_counted(&programs.grass_blades, &bound, bytemuck::bytes_of(&range), (&self.grass_groups, 0));
        steps.run(&programs.grass_draws, &bound, bytemuck::bytes_of(&range), [1, 1, 1]);
        self.timers.mark(steps.encoder(), "strew plants");

        steps.encoder().clear_buffer(&self.counts, 0, None);
        steps.encoder().clear_buffer(&self.totals, 0, None);
        let library = &self.library;
        let bound: [&dyn Bound; 14] = [
            &self.views,
            &self.crowds.objects,
            &self.strewn,
            &library.kinds,
            &library.variants,
            &library.batches,
            &self.counts,
            &self.found,
            &self.totals,
            &self.draws,
            &self.visible,
            &targets.pyramid,
            &self.crowd_list,
            &self.shade,
        ];
        let pictures = library.batch_count as u32;
        let [large, small] = self.crowds.reach().map(f32::to_bits);
        let range = [0, 0, SEEN, pictures, large, small];
        steps.run(&programs.find, &bound, bytemuck::bytes_of(&range), [near, 1, 1]);
        // The number of plants is only known to the card.
        steps.run_counted(&programs.find, &bound, bytemuck::bytes_of(&[ROOM, 1, SEEN, pictures, large, small]), (&self.strewn, 0));
        steps.run(&programs.order, &bound, bytemuck::bytes_of(&range), [LISTS as u32, 1, 1]);
        let bound: [&dyn Bound; 4] = [&self.found, &self.totals, &self.counts, &self.visible];
        for view in 0..LISTS as u32 {
            let counted = (&self.totals, u64::from(view) * 32);
            steps.run_counted(&programs.settle, &bound, bytemuck::bytes_of(&[view, SEEN]), counted);
        }
        self.timers.mark(steps.encoder(), "cull");

        let nature_group = group(gpu, &programs.nature.layout, &[&self.crowds.objects, &library.batches, &self.visible]);
        let draw_nature = |pass: &mut wgpu::RenderPass, program: &Draw, view: usize| {
            pass.set_pipeline(&program.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &nature_group, &[]);
            pass.set_vertex_buffer(0, library.corners.slice(..));
            pass.set_index_buffer(library.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(2, &self.pictures, &[]);
            if (1..VIEWS).contains(&view) {
                pass.set_immediates(0, bytemuck::bytes_of(&(view as u32 - 1)));
            }
            let (draws, totals) = ((view * MOST_BATCHES * 20) as u64, view as u64 * 32 + 16);
            pass.multi_draw_indexed_indirect_count(&self.draws, draws, &self.totals, totals, pictures);
        };
        let faces = &library.faces;
        let around: [&dyn Bound; 6] = [&self.crowds.objects, &library.batches, &self.visible, &faces[0], &faces[1], &self.bare.pictures];
        let far_group = group(gpu, &programs.far_trees.layout, &around);
        let draw_far = |pass: &mut wgpu::RenderPass, program: &Draw, view: usize| {
            pass.set_pipeline(&program.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &far_group, &[]);
            pass.set_immediates(0, bytemuck::bytes_of(&[(view as u32).saturating_sub(1), 0]));
            // Their draw is in the last place of the list.
            pass.draw_indirect(&self.draws, ((view + 1) * MOST_BATCHES * 20 - 20) as u64);
        };
        let solid_group = group(gpu, &programs.solid.layout, &[&self.bodies]);
        let draw_solids = |pass: &mut wgpu::RenderPass, program: &Draw, view: Option<u32>| {
            pass.set_pipeline(&program.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &solid_group, &[]);
            if let Some(view) = view {
                pass.set_immediates(0, bytemuck::bytes_of(&view));
            }
            pass.set_vertex_buffer(0, self.solid_points.slice(..));
            pass.set_index_buffer(self.solid_indices.slice(..), wgpu::IndexFormat::Uint32);
            for (i, (_, part)) in self.fixed.iter().enumerate() {
                pass.draw_indexed(part.indices.clone(), part.base, i as u32..i as u32 + 1);
            }
        };
        let dragon_groups = self.dragons.groups(gpu, &programs.dragon);
        let sheep_groups = self.sheep.groups(gpu, &programs.dragon);
        let deer_groups = self.deer.groups(gpu, &programs.dragon);
        let trout_groups = self.trout.groups(gpu, &programs.dragon);
        let draw_animals = |pass: &mut wgpu::RenderPass, program: &Draw, view: usize| {
            pass.set_pipeline(&program.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_immediates(0, bytemuck::bytes_of(&(view as u32).saturating_sub(1)));
            self.dragons.draw(pass, &dragon_groups, view);
            self.sheep.draw(pass, &sheep_groups, view);
            self.deer.draw(pass, &deer_groups, view);
            self.trout.draw(pass, &trout_groups, view);
        };

        // Shadows.
        for i in (0..CASCADES).filter(|&i| fresh_maps[i]) {
            let mut pass = begin(steps.encoder(), "shadows", &[], Some((&self.shadow_layers[i], clear)));
            pass.set_viewport(0.0, 0.0, shadow_side as f32, shadow_side as f32, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, shadow_side, shadow_side);
            draw_land(&mut pass, &programs.land_shadow, ranges[i + 1].clone(), Some(i as u32));
            draw_nature(&mut pass, &programs.nature_shadow, i + 1);
            draw_far(&mut pass, &programs.far_trees_shadow, i + 1);
            draw_solids(&mut pass, &programs.solid_shadow, Some(i as u32));
            draw_animals(&mut pass, &programs.dragon_shadow, i + 1);
        }
        self.timers.mark(steps.encoder(), "shadows");

        // Surfaces.
        {
            let colors: Vec<_> = targets.gbuffer.iter().map(|texture| &texture.view).collect();
            let keep = Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store });
            let mut pass = begin(steps.encoder(), "surfaces", &colors, Some((&targets.depth.view, keep)));
            draw_solids(&mut pass, &programs.solid, None);
            draw_animals(&mut pass, &programs.dragon, 0);
            draw_nature(&mut pass, &programs.nature, 0);
            draw_far(&mut pass, &programs.far_trees, 0);
            draw_nature(&mut pass, &programs.nature_changing, CHANGING);
            draw_far(&mut pass, &programs.far_trees, CHANGING);
        }
        self.timers.mark(steps.encoder(), "nature");
        {
            let colors: Vec<_> = targets.gbuffer.iter().map(|texture| &texture.view).collect();
            let keep = Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store });
            let mut pass = begin_with(steps.encoder(), "grass", &colors, wgpu::LoadOp::Load, Some((&targets.depth.view, keep)));
            pass.set_pipeline(&programs.grass.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group(gpu, &programs.grass.layout, &[&self.grass_blades]), &[]);
            pass.set_index_buffer(self.grass_indices.slice(..), wgpu::IndexFormat::Uint32);
            for i in 0..BLADES.len() as u64 {
                pass.draw_indexed_indirect(&self.grass_draws, i * 20);
            }
        }
        self.timers.mark(steps.encoder(), "grass");
        {
            let colors: Vec<_> = targets.gbuffer.iter().map(|texture| &texture.view).collect();
            let keep = Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store });
            let mut pass = begin_with(steps.encoder(), "land", &colors, wgpu::LoadOp::Load, Some((&targets.depth.view, keep)));
            draw_land(&mut pass, &programs.land, ranges[0].clone(), None);
        }
        self.timers.mark(steps.encoder(), "land");

        // Dark corners.
        // The pyramid was made of the land alone. Now everything solid is there.
        steps.run(&programs.pyramid_first, &[&targets.depth, &targets.pyramid_mips[0]], &[], tiles(half));
        for i in 1..5.min(targets.pyramid_mips.len()) {
            let size = half.map(|x| (x >> i).max(1));
            steps.run(&programs.pyramid, &[&targets.pyramid_mips[i - 1], &targets.pyramid_mips[i]], &[], tiles(size));
        }
        let bound: [&dyn Bound; 4] = [&targets.pyramid, &targets.gbuffer[1], &targets.corners, &targets.last_light];
        steps.run(&programs.corners, &bound, bytemuck::bytes_of(&fresh), tiles(half));
        let [smooth, was] = [now, old].map(|i| &targets.smooth_corners[i]);
        let bound: [&dyn Bound; 4] = [&targets.corners, &targets.pyramid, was, smooth];
        steps.run(&programs.corners_blur, &bound, bytemuck::bytes_of(&fresh), tiles(half));
        steps.run(&programs.shafts, &[&targets.pyramid, &self.shadow_maps, &self.shade, &targets.shafts], &[], tiles(half));
        self.timers.mark(steps.encoder(), "corners");

        // Light.
        let fill = |encoder: &mut wgpu::CommandEncoder, program: &Draw, bound: &[&dyn Bound], to: &wgpu::TextureView| {
            let group = group(gpu, &program.layout, bound);
            let mut pass = begin(encoder, "fill", &[to], None);
            pass.set_pipeline(&program.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.draw(0..3, 0..1);
        };
        let bound: [&dyn Bound; 14] = [
            &targets.depth,
            &targets.gbuffer[0],
            &targets.gbuffer[1],
            smooth,
            &self.shadow_maps,
            &self.shade,
            &self.cloud_shade,
            &self.sky,
            &self.air,
            &self.ambient,
            &self.burning.lamps,
            &self.exposure,
            &targets.pyramid,
            &targets.shafts,
        ];
        fill(steps.encoder(), &programs.lighting, &bound, &targets.light.view);
        self.timers.mark(steps.encoder(), "lighting");

        // Water, which shows what is behind it.
        for (from, to) in [(&targets.light, &targets.behind), (&targets.depth, &targets.depth_behind)] {
            steps.encoder().copy_texture_to_texture(from.texture.as_image_copy(), to.texture.as_image_copy(), from.texture.size());
        }
        {
            let bound: [&dyn Bound; 13] = [
                &targets.behind,
                &targets.depth_behind,
                &self.wave_shift,
                &self.wave_slope,
                &self.shadow_maps,
                &self.shade,
                &self.cloud_shade,
                &self.sky,
                &self.air,
                &self.ambient,
                &self.cloud_map,
                &self.burning.lamps,
                &self.ringed,
            ];
            let group = group(gpu, &programs.sea.layout, &bound);
            let keep = Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store });
            let colors = [&targets.light.view, &targets.gbuffer[2].view];
            let mut pass = begin_with(steps.encoder(), "water", &colors, wgpu::LoadOp::Load, Some((&targets.depth.view, keep)));
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.set_pipeline(&programs.sea.pipeline);
            pass.set_vertex_buffer(0, self.squares.slice(..));
            pass.set_index_buffer(self.land.indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..self.land.index_count, 0, sea);
            pass.set_pipeline(&programs.fresh.pipeline);
            pass.set_vertex_buffer(0, self.ripples.slice(..));
            pass.set_index_buffer(self.ripple_indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.ripple_count, 0, 0..1);
        }
        {
            let bound: [&dyn Bound; 6] =
                [&targets.depth_behind, &self.shadow_maps, &self.shade, &self.cloud_shade, &self.air, &self.ambient];
            let group = group(gpu, &programs.mist.layout, &bound);
            let mut pass =
                begin_with(steps.encoder(), "mist", &[&targets.light.view], wgpu::LoadOp::Load, Some((&targets.depth.view, None)));
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.set_pipeline(&programs.mist.pipeline);
            pass.set_vertex_buffer(0, self.spray.slice(..));
            pass.draw(0..6, 0..self.spray_count);
            if bursts > 0 {
                let bound: [&dyn Bound; 7] =
                    [&targets.depth_behind, &self.shadow_maps, &self.shade, &self.cloud_shade, &self.air, &self.ambient, &self.dusty];
                let group = crate::shader::group(gpu, &programs.dust.layout, &bound);
                pass.set_bind_group(1, &group, &[]);
                pass.set_pipeline(&programs.dust.pipeline);
                pass.draw(0..6, 0..dust::EACH * bursts);
            }
            if threads > 1 {
                let bound: [&dyn Bound; 7] =
                    [&targets.depth_behind, &self.shadow_maps, &self.shade, &self.cloud_shade, &self.air, &self.ambient, &self.threads];
                let group = crate::shader::group(gpu, &programs.trails.layout, &bound);
                pass.set_bind_group(1, &group, &[]);
                pass.set_pipeline(&programs.trails.pipeline);
                pass.draw(0..6, 0..threads - 1);
            }
        }
        self.timers.mark(steps.encoder(), "water");

        // Clouds.
        let bound: [&dyn Bound; 10] = [
            &self.cloud_map,
            &self.cloud_lumps,
            &targets.pyramid,
            &self.sky,
            &self.air,
            &self.ambient,
            &targets.clouds[old],
            &targets.cloud_far[old],
            &targets.clouds[now],
            &targets.cloud_far[now],
        ];
        steps.run(&programs.clouds, &bound, bytemuck::bytes_of(&fresh), tiles(half));
        {
            let group = group(gpu, &programs.clouds_over.layout, &[&targets.clouds[now], &targets.cloud_far[now], &targets.depth]);
            let mut pass = begin_with(steps.encoder(), "clouds", &[&targets.light.view], wgpu::LoadOp::Load, None);
            pass.set_pipeline(&programs.clouds_over.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.timers.mark(steps.encoder(), "clouds");

        // Fire, and what it set on fire.
        let burns = self.burning.burns();
        if burns {
            let ([flames, blasts], [boxes, jets, map, noise]) = self.burning.flames(&self.jets, &programs.burn);
            let bound: [&dyn Bound; 9] =
                [boxes, map, noise, &targets.depth, &self.air, &self.ambient, &self.exposure, jets, &self.burning.lamps];
            // Both programs need the same.
            let group = group(gpu, &flames.layout, &bound);
            let [x, y] = targets.size.map(|x| x.div_ceil(fire_step) as f32);
            let shut = &programs.burn.shut;
            let covered = crate::shader::group(gpu, &shut.layout, &[&targets.fire[0]]);
            let depth = |load| Some((&targets.fire_shut.view, Some(wgpu::Operations { load, store: wgpu::StoreOp::Store })));
            let mut load = (wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), depth(wgpu::LoadOp::Clear(0.0)));
            for (i, part) in self.burning.parts().iter().enumerate() {
                if i > 0 {
                    let mut pass = begin_with(steps.encoder(), "shut", &[], wgpu::LoadOp::Load, depth(wgpu::LoadOp::Load));
                    pass.set_viewport(0.0, 0.0, x, y, 0.0, 1.0);
                    pass.set_pipeline(&shut.pipeline);
                    pass.set_bind_group(0, shared, &[]);
                    pass.set_bind_group(1, &covered, &[]);
                    pass.draw(0..3, 0..1);
                }
                let mut pass = begin_with(steps.encoder(), "flames", &[&targets.fire[0].view, &targets.fire[1].view], load.0, load.1);
                load = (wgpu::LoadOp::Load, depth(wgpu::LoadOp::Load));
                pass.set_viewport(0.0, 0.0, x, y, 0.0, 1.0);
                pass.set_bind_group(0, shared, &[]);
                pass.set_bind_group(1, &group, &[]);
                for (ball, boxes) in part {
                    pass.set_pipeline(&if *ball { blasts } else { flames }.pipeline);
                    pass.draw(0..36, boxes.clone());
                }
            }
        }
        if burns {
            let program = &programs.burn.over;
            let bound: [&dyn Bound; 8] = [
                &targets.fire[0],
                &targets.fire[1],
                &targets.depth,
                &targets.clouds[now],
                &targets.cloud_far[now],
                &self.air,
                &self.ambient,
                &self.exposure,
            ];
            let group = group(gpu, &program.layout, &bound);
            let mut pass = begin_with(steps.encoder(), "flames", &[&targets.light.view], wgpu::LoadOp::Load, None);
            pass.set_pipeline(&program.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.draw(0..3, 0..1);
            let (program, [boxes, map, places, jets], [corners, count]) = self.burning.sparks(&self.jets, &programs.burn);
            let group = crate::shader::group(gpu, &program.layout, &[boxes, map, places, &targets.depth, jets]);
            pass.set_pipeline(&program.pipeline);
            pass.set_bind_group(1, &group, &[]);
            pass.set_immediates(0, bytemuck::bytes_of(&self.burning.sparkling()));
            pass.draw(0..corners, 0..count);
        }
        if burns {
            steps.run(&programs.burn.hot_air, &[&targets.fire[1], &targets.hot_air], &[], tiles(targets.hot_air.size()));
        }
        self.timers.mark(steps.encoder(), "flames");

        // Many frames become one.
        let flames = if burns { &targets.fire[1] } else { &self.empty };
        let bound: [&dyn Bound; 6] =
            [&targets.light, &targets.gbuffer[2], &targets.depth, &targets.history[old], &targets.history[now], flames];
        // By day, the sun outshines what flickers.
        let flickers = if burns { 1.0 - crate::jets::smoothstep(-0.12, 0.10, sun(frame.hour).y) } else { 0.0 };
        steps.run(&programs.resolve, &bound, bytemuck::cast_slice(&[fresh, flickers.to_bits()]), tiles(targets.output));
        self.timers.mark(steps.encoder(), "anti-aliasing");

        // Glow and exposure.
        let whole = &targets.history[now];
        for i in 0..GLOW_STEPS as usize {
            let from = if i == 0 { whole } else { &targets.glow[i - 1] };
            steps.run(
                &programs.bloom_down,
                &[from, &targets.glow[i]],
                bytemuck::bytes_of(&u32::from(i == 0)),
                tiles(targets.glow[i].size()),
            );
        }
        for i in (0..GLOW_STEPS as usize - 1).rev() {
            let small = if i == GLOW_STEPS as usize - 2 { &targets.glow[i + 1] } else { &targets.glow_up[i + 1] };
            steps.run(&programs.bloom_up, &[small, &targets.glow[i], &targets.glow_up[i]], &[], tiles(targets.glow_up[i].size()));
        }
        let small = &targets.glow[2];
        let bound: [&dyn Bound; 4] = [small, &self.bins, &self.exposure, &self.burning.lamps];
        steps.run(&programs.count, &bound, bytemuck::bytes_of(&fresh), tiles(small.size()));
        steps.run(&programs.expose, &bound, bytemuck::bytes_of(&fresh), [1, 1, 1]);
        let hot_air = if burns { &targets.hot_air } else { &self.empty };
        fill(steps.encoder(), &programs.show, &[whole, &targets.glow_up[0], &self.exposure, hot_air, &targets.depth], screen);

        let letters = self.letters.lay_out(gpu, overlay, frame.signs, frame.text);
        let count = letters.len().min(8192);
        if count > 0 {
            gpu.write(&self.letter_buffer, &letters[..count]);
            let group = group(gpu, &programs.text.layout, &[&self.letters.texture, &self.letters.icons]);
            let mut pass = begin_with(steps.encoder(), "text", &[screen], wgpu::LoadOp::Load, None);
            pass.set_pipeline(&programs.text.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.set_vertex_buffer(0, self.letter_buffer.slice(..));
            pass.draw(0..6, 0..count as u32);
        }
        self.timers.mark(steps.encoder(), "glow, display");
        #[cfg(feature = "overlay")]
        if self.overlay.draw(gpu, steps.encoder(), screen, targets.output) {
            self.timers.mark(steps.encoder(), "tools");
        }
        self.last = Some(Last { steady, eye: camera.eye, time: frame.time });
        self.targets.last_light = self.targets.behind.clone();
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.gpu.settle();
        self.gpu.keep_cache();
    }
}

/// Triangles of all blades. A corner is the number of its blade times 8, and its place on the blade.
fn blade_indices() -> Vec<u32> {
    let mut all = Vec::new();
    let mut first = 0;
    for (count, corners) in BLADES {
        for blade in first..first + count {
            for i in 0..corners - 2 {
                let [a, b] = if i % 2 == 0 { [i, i + 1] } else { [i + 1, i] };
                all.extend([a, b, i + 2].map(|corner| blade * 16 + corner));
            }
        }
        first += count;
    }
    all
}

/// A number of 16 bits, without the rare ones that are tiny or infinite.
fn from_half(bits: u16) -> f32 {
    let (sign, power, rest) = (bits >> 15, i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    let size = if power == 0 { 0.0 } else { (1.0 + rest / 1024.0) * 2f32.powi(power - 15) };
    if sign == 1 { -size } else { size }
}

fn halton(mut i: u32, base: u32) -> f32 {
    let (mut result, mut share) = (0.0, 1.0);
    while i > 0 {
        share /= base as f32;
        result += share * (i % base) as f32;
        i /= base;
    }
    result
}

/// The sides of what a matrix shows, facing inwards. The last one is the near side, or for the sun
/// the side that is farthest from it.
fn frustum(clip: &Mat4, camera: bool) -> [Vec4; 5] {
    let row = |i| clip.row(i);
    let last = if camera { row(3) } else { row(2) };
    [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1), last].map(|side| side / side.xyz().length())
}

fn canvas(gpu: &Gpu, size: [u32; 2], format: wgpu::TextureFormat) -> Texture {
    gpu.texture("picture", size, format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC)
}

/// Pixels along each side of the shadow maps for a picture with fewer pixels than the settings want. `eased` is how many
/// there are along each side, next to that. Half of a map takes half the time. In steps, because all maps change with it.
fn shadow_side(most: u32, eased: f32) -> u32 {
    const STEP: u32 = 256;
    (((most as f32 * eased.max(1.0 / MOST_COARSE)) as u32).next_multiple_of(STEP)).min(most)
}

fn shadow_maps(gpu: &Gpu, side: u32) -> (Texture, Vec<wgpu::TextureView>) {
    let maps = gpu.texture_with(
        "shadows",
        [side, side, CASCADES as u32],
        1,
        wgpu::TextureDimension::D2,
        DEPTH,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let layers = (0..CASCADES as u32).map(|layer| maps.layer(layer)).collect();
    (maps, layers)
}

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    colors: &[&wgpu::TextureView],
    depth: Option<(&wgpu::TextureView, Option<wgpu::Operations<f32>>)>,
) -> wgpu::RenderPass<'a> {
    begin_with(encoder, label, colors, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), depth)
}

fn begin_with<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    colors: &[&wgpu::TextureView],
    load: wgpu::LoadOp<wgpu::Color>,
    depth: Option<(&wgpu::TextureView, Option<wgpu::Operations<f32>>)>,
) -> wgpu::RenderPass<'a> {
    let colors: Vec<_> = (colors.iter())
        .map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })
        })
        .collect();
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &colors,
        depth_stencil_attachment: depth.map(|(view, ops)| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: ops,
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

fn shared_layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    use wgpu::{BindingType as T, SamplerBindingType as S, TextureViewDimension as V};
    let picture = |view_dimension| T::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension,
        multisampled: false,
    };
    let numbers = T::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: V::D2, multisampled: false };
    let buffer = |ty| T::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
    let kinds = [
        buffer(wgpu::BufferBindingType::Uniform),
        T::Sampler(S::Filtering),
        T::Sampler(S::Filtering),
        T::Sampler(S::Filtering),
        T::Sampler(S::Filtering),
        T::Sampler(S::Comparison),
        picture(V::D2Array),
        picture(V::D2Array),
        picture(V::D2Array),
        picture(V::D2Array),
        picture(V::D2Array),
        picture(V::D2Array),
        picture(V::D2),
        buffer(wgpu::BufferBindingType::Storage { read_only: true }),
        picture(V::D2),
        numbers,
        numbers,
        buffer(wgpu::BufferBindingType::Storage { read_only: true }),
        buffer(wgpu::BufferBindingType::Storage { read_only: true }),
    ];
    let entries: Vec<_> = (kinds.into_iter().enumerate())
        .map(|(i, ty)| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: wgpu::ShaderStages::all() & (wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE),
            ty,
            count: None,
        })
        .collect();
    gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("shared"), entries: &entries })
}

fn shared_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    land: &Land,
    library: &Library,
    burning: &Burning,
) -> wgpu::BindGroup {
    use wgpu::{AddressMode as A, FilterMode as F};
    let samplers = [
        gpu.sampler(A::Repeat, F::Linear, 1),
        gpu.sampler(A::ClampToEdge, F::Linear, 1),
        gpu.sampler(A::ClampToEdge, F::Nearest, 1),
        gpu.sampler(A::Repeat, F::Linear, 8),
        gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: F::Linear,
            min_filter: F::Linear,
            compare: Some(wgpu::CompareFunction::GreaterEqual),
            ..Default::default()
        }),
    ];
    let mut resources = vec![globals.as_entire_binding()];
    resources.extend(samplers.iter().map(wgpu::BindingResource::Sampler));
    let mosaic = &land.mosaic;
    for texture in [&mosaic.heights, &mosaic.normals, &mosaic.ground, &mosaic.woods, &land.colors, &land.shapes, &land.patch] {
        resources.push(texture.resource());
    }
    resources.push(library.materials.as_entire_binding());
    resources.push(land.noise.resource());
    let burned: [&dyn Bound; 4] = [&burning.pages, &burning.marks, &burning.tree_places, &burning.trees];
    resources.extend(burned.map(|bound| bound.resource()));
    let entries: Vec<_> =
        (resources.into_iter().enumerate()).map(|(i, resource)| wgpu::BindGroupEntry { binding: i as u32, resource }).collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shared"), layout, entries: &entries })
}

fn pictures_layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("pictures"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: std::num::NonZeroU32::new(PICTURES),
        }],
    })
}

/// All textures of trees and plants in one list, from which a shader picks by number.
fn pictures_group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, library: &Library) -> wgpu::BindGroup {
    let views: Vec<&wgpu::TextureView> = library.pictures.iter().map(|picture| &picture.view).collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("pictures"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureViewArray(&views) }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_maps_follow_the_picture() {
        for most in [1024, 1536, 2048] {
            assert_eq!(shadow_side(most, 1.0), most);
            // A moment after a change, detail may still be ahead of the scale.
            assert_eq!(shadow_side(most, 1.3), most);
            assert_eq!(shadow_side(most, 0.5), most / 2);
            assert_eq!(shadow_side(most, 0.1), most / 2);
            let sides: Vec<_> = (0..=50).map(|i| shadow_side(most, 0.5 + i as f32 / 100.0)).collect();
            assert!(sides.is_sorted() && sides.iter().all(|side| side % 256 == 0), "{sides:?}");
        }
    }

    /// Needs a graphics card. Without one there is nothing to check.
    #[test]
    fn all_shaders_fit_the_card() {
        let Ok((gpu, _)) = Gpu::new(None) else { return };
        let shared = shared_layout(&gpu);
        let pictures = pictures_layout(&gpu);
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let builder = Builder { gpu: &gpu, shared: &shared, pictures: &pictures };
        Programs::new(&builder, &crate::Quality::High.into(), wgpu::TextureFormat::Rgba8UnormSrgb);
        assert!(pollster::block_on(scope.pop()).is_none());
    }

    #[test]
    fn the_frustum_faces_inwards() {
        let clip = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::new(0.0, 0.0, 0.0, -1.0), Vec4::new(0.0, 0.0, NEAR, 0.0));
        for side in frustum(&clip, true) {
            assert!(side.xyz().dot(-Vec3::Z * 5.0) + side.w > 0.0);
            assert!(side.xyz().dot(Vec3::new(20.0, 20.0, 5.0)) + side.w < 40.0);
        }
    }
}
