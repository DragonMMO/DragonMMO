//! Loads shaders and builds pipelines. The layout of a pass is read from its shader, so bindings are
//! written down once.
//!
//! - A line `//use name` pastes another file once.
//! - Group 0 is the same for every pass, see `shared.wgsl`. Group 1 belongs to the pass. Group 2 has
//!   the textures of trees and plants, for those that ask for it.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::path::Path;

use crate::gpu::{DEPTH, Gpu, IMMEDIATES};

const FOLDER: &str = "crates/render/src/shaders";

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        const FILES: &[(&str, &str)] = &[$(($name, include_str!(concat!("shaders/", $name, ".wgsl")))),*];
    };
}
files! {
    "air", "bare", "bare_halve", "blades", "blasts", "blazes", "bloom_down", "bloom_up", "boxes", "burnt", "cloud_body", "cloud_map", "cloud_noise", "cloud_shade", "cloud_shadow", "clouds",
    "clouds_over", "coat", "corners", "corners_blur", "cull", "dragon", "dust", "expose", "faces", "far_trees", "fire_noise", "fire_over", "fire_shut", "flame_map", "flames", "fullscreen", "grass", "grass_blades",
    "grass_cells", "ground", "halve", "heat", "hot_air", "jets", "lamps", "land",
    "lighting", "meadow", "mist", "mountains", "nature", "plants", "portrait", "pyramid", "pyramid_first", "resolve", "rings", "scatter", "settle", "shade",
    "shadows", "shafts", "shared", "show", "sky", "sky_air", "sky_ambient", "sky_light", "sky_scatter",
    "sky_transmittance", "sky_view", "solid", "sparks", "surface", "text", "trails", "under", "volumes", "water", "waves",
}

/// The file on disk if it is there, so that changes show without building again.
fn read(name: &str) -> Cow<'static, str> {
    let path = Path::new(FOLDER).join(name).with_extension("wgsl");
    if let Ok(text) = std::fs::read_to_string(path) {
        return Cow::Owned(text);
    }
    let known = FILES.iter().find(|file| file.0 == name);
    Cow::Borrowed(known.unwrap_or_else(|| panic!("no shader is called {name}")).1)
}

fn paste(name: &str, done: &mut BTreeSet<String>, to: &mut String) {
    if !done.insert(name.to_owned()) {
        return;
    }
    let text = read(name);
    for line in text.lines() {
        match line.strip_prefix("//use ") {
            Some(other) => paste(other.trim(), done, to),
            None => {
                to.push_str(line);
                to.push('\n');
            }
        }
    }
}

/// The whole text of a shader. Values replace constants: `const NAME = ...;`. Those that Rust code
/// has too are always replaced.
fn text(name: &str, values: &[(&str, String)]) -> String {
    let shared = [("PACE", format!("{:?}", world::burns::PACE)), ("SPARK_NUMBERS", format!("{}u", crate::jets::SPARK_NUMBERS))];
    let mut all = String::new();
    paste(name, &mut BTreeSet::new(), &mut all);
    let mut result = String::from("enable wgpu_binding_array;\n");
    for line in all.lines() {
        let replaced = values.iter().chain(&shared).find(|value| {
            let rest = line.strip_prefix("const ").and_then(|rest| rest.strip_prefix(value.0));
            rest.is_some_and(|rest| rest.starts_with([' ', ':', '=']))
        });
        match replaced {
            Some((name, value)) => result.push_str(&format!("const {name} = {value};")),
            None => result.push_str(line),
        }
        result.push('\n');
    }
    result
}

/// Finds the bindings of group 1.
fn bindings(text: &str, visibility: wgpu::ShaderStages) -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("@group(1) @binding(") else { continue };
        let (number, rest) = rest.split_once(')').expect("a number in brackets");
        let binding = number.parse().expect("a number");
        let rest = rest.trim();
        let (head, kind) = rest.split_once(':').expect("a type");
        let kind = kind.trim().trim_end_matches(';').trim();
        entries.push(wgpu::BindGroupLayoutEntry { binding, visibility, ty: binding_type(head, kind), count: None::<NonZeroU32> });
    }
    entries
}

fn binding_type(head: &str, kind: &str) -> wgpu::BindingType {
    let buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
    if head.starts_with("var<uniform>") {
        return buffer(wgpu::BufferBindingType::Uniform);
    }
    if head.starts_with("var<storage") {
        return buffer(wgpu::BufferBindingType::Storage { read_only: !head.contains("read_write") });
    }
    let dimension = if kind.contains("_2d_array") {
        wgpu::TextureViewDimension::D2Array
    } else if kind.contains("_3d") {
        wgpu::TextureViewDimension::D3
    } else {
        wgpu::TextureViewDimension::D2
    };
    if let Some(rest) = kind.strip_prefix("texture_storage_") {
        let inner = rest.split_once('<').expect("a format").1;
        let (format, access) = inner.trim_end_matches('>').split_once(',').expect("an access");
        return wgpu::BindingType::StorageTexture {
            access: match access.trim() {
                "write" => wgpu::StorageTextureAccess::WriteOnly,
                "read" => wgpu::StorageTextureAccess::ReadOnly,
                _ => wgpu::StorageTextureAccess::ReadWrite,
            },
            format: storage_format(format.trim()),
            view_dimension: dimension,
        };
    }
    let sample_type = if kind.starts_with("texture_depth") {
        wgpu::TextureSampleType::Depth
    } else if kind.contains("<u32>") {
        wgpu::TextureSampleType::Uint
    } else {
        wgpu::TextureSampleType::Float { filterable: true }
    };
    wgpu::BindingType::Texture { sample_type, view_dimension: dimension, multisampled: false }
}

fn storage_format(name: &str) -> wgpu::TextureFormat {
    use wgpu::TextureFormat as F;
    match name {
        "rgba16float" => F::Rgba16Float,
        "rgba32float" => F::Rgba32Float,
        "rg16float" => F::Rg16Float,
        "r16float" => F::R16Float,
        "r32float" => F::R32Float,
        "rg32float" => F::Rg32Float,
        "rgba8unorm" => F::Rgba8Unorm,
        "rg8unorm" => F::Rg8Unorm,
        "r8unorm" => F::R8Unorm,
        "rg11b10ufloat" => F::Rg11b10Ufloat,
        "r32uint" => F::R32Uint,
        other => panic!("storage format {other} is not in the list"),
    }
}

/// Builds pipelines that share group 0.
pub struct Builder<'a> {
    pub gpu: &'a Gpu,
    pub shared: &'a wgpu::BindGroupLayout,
    pub pictures: &'a wgpu::BindGroupLayout,
}

pub struct Compute {
    pub pipeline: wgpu::ComputePipeline,
    pub layout: wgpu::BindGroupLayout,
}

pub struct Draw {
    pub pipeline: wgpu::RenderPipeline,
    pub layout: wgpu::BindGroupLayout,
}

/// What a draw needs besides its shader.
pub struct Look<'a> {
    pub vertex: &'a str,
    pub fragment: Option<&'a str>,
    pub targets: &'a [wgpu::TextureFormat],
    pub blend: Option<wgpu::BlendState>,
    pub buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    /// Compares with the depth that is there, and whether to write it.
    pub depth: Option<(wgpu::CompareFunction, bool)>,
    /// Pushes shadows away from their light: steps, and steps per slope.
    pub bias: (i32, f32),
    pub cull: Option<wgpu::Face>,
    /// Each corner after the second one makes a triangle.
    pub strip: bool,
    /// Things in front of the near plane still count, for shadows.
    pub clamp: bool,
    /// For each pixel.
    pub samples: u32,
}

impl Default for Look<'_> {
    fn default() -> Self {
        Self {
            vertex: "vertex",
            fragment: Some("fragment"),
            targets: &[],
            blend: None,
            buffers: &[],
            depth: None,
            bias: (0, 0.0),
            cull: None,
            strip: false,
            clamp: false,
            samples: 1,
        }
    }
}

impl Builder<'_> {
    fn module(&self, name: &str, values: &[(&str, String)]) -> (wgpu::ShaderModule, String) {
        let text = text(name, values);
        let about = wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(&text)) };
        // SAFETY: These are our own shaders, not anybody's input. Loops in them have fixed ends, and
        // indices stay in range. Without the checks the card saves a good part of its time.
        let scope = self.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = unsafe { self.gpu.device.create_shader_module_trusted(about, wgpu::ShaderRuntimeChecks::unchecked()) };
        if let Some(error) = pollster::block_on(scope.pop()) {
            // Files are pasted together, so the line itself says more than its number.
            for message in pollster::block_on(module.get_compilation_info()).messages {
                let number = message.location.map_or(0, |at| at.line_number as usize);
                let line = text.lines().nth(number.saturating_sub(1)).unwrap_or_default();
                eprintln!("{name}: {}\n    {}", message.message, line.trim());
            }
            eprintln!("{error}");
        }
        (module, text)
    }

    fn layouts(&self, name: &str, text: &str, stages: wgpu::ShaderStages) -> (wgpu::BindGroupLayout, wgpu::PipelineLayout) {
        let own = self
            .gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(name), entries: &bindings(text, stages) });
        let groups = [Some(self.shared), Some(&own), Some(self.pictures)];
        let all = self.gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(name),
            bind_group_layouts: &groups[..if text.contains("@group(2)") { 3 } else { 2 }],
            immediate_size: IMMEDIATES,
        });
        (own, all)
    }

    pub fn compute(&self, name: &str, entry: &str) -> Compute {
        self.compute_with(name, entry, &[])
    }

    pub fn compute_with(&self, name: &str, entry: &str, values: &[(&str, String)]) -> Compute {
        let (module, text) = self.module(name, values);
        let (layout, all) = self.layouts(name, &text, wgpu::ShaderStages::COMPUTE);
        let pipeline = self.gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(&format!("{name} {entry}")),
            layout: Some(&all),
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: self.gpu.cache.as_ref(),
        });
        Compute { pipeline, layout }
    }

    pub fn draw(&self, name: &str, look: Look) -> Draw {
        self.draw_with(name, look, &[])
    }

    pub fn draw_with(&self, name: &str, look: Look, values: &[(&str, String)]) -> Draw {
        let (module, text) = self.module(name, values);
        let (layout, all) = self.layouts(name, &text, wgpu::ShaderStages::VERTEX_FRAGMENT);
        let targets: Vec<Option<wgpu::ColorTargetState>> = (look.targets.iter())
            .map(|&format| Some(wgpu::ColorTargetState { format, blend: look.blend, write_mask: wgpu::ColorWrites::ALL }))
            .collect();
        let pipeline = self.gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&all),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(look.vertex),
                compilation_options: Default::default(),
                buffers: look.buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: if look.strip { wgpu::PrimitiveTopology::TriangleStrip } else { wgpu::PrimitiveTopology::TriangleList },
                cull_mode: look.cull,
                unclipped_depth: look.clamp,
                ..Default::default()
            },
            depth_stencil: look.depth.map(|(compare, write)| wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(write),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: look.bias.0, slope_scale: look.bias.1, clamp: 0.0 },
            }),
            multisample: wgpu::MultisampleState { count: look.samples, ..Default::default() },
            fragment: look.fragment.map(|entry| wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: self.gpu.cache.as_ref(),
        });
        Draw { pipeline, layout }
    }
}

/// Something a shader reads or writes.
pub trait Bound {
    fn resource(&self) -> wgpu::BindingResource<'_>;
}

impl Bound for wgpu::Buffer {
    fn resource(&self) -> wgpu::BindingResource<'_> {
        self.as_entire_binding()
    }
}

impl Bound for wgpu::TextureView {
    fn resource(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::TextureView(self)
    }
}

impl Bound for crate::gpu::Texture {
    fn resource(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::TextureView(&self.view)
    }
}

/// Puts resources into group 1 in the order of their numbers.
pub fn group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, bound: &[&dyn Bound]) -> wgpu::BindGroup {
    let entries: Vec<wgpu::BindGroupEntry> =
        (bound.iter().enumerate()).map(|(i, bound)| wgpu::BindGroupEntry { binding: i as u32, resource: bound.resource() }).collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

/// Runs programs one after the other. All of them share a pass until something else needs the encoder, because
/// each pass costs time.
pub struct Steps<'a> {
    gpu: &'a Gpu,
    /// What all programs are bound to.
    shared: &'a wgpu::BindGroup,
    encoder: &'a mut wgpu::CommandEncoder,
    pass: Option<wgpu::ComputePass<'static>>,
}

impl<'a> Steps<'a> {
    pub fn new(gpu: &'a Gpu, shared: &'a wgpu::BindGroup, encoder: &'a mut wgpu::CommandEncoder) -> Self {
        Self { gpu, shared, encoder, pass: None }
    }

    /// Ends the pass, so that the encoder can do something else.
    pub fn encoder(&mut self) -> &mut wgpu::CommandEncoder {
        self.pass = None;
        self.encoder
    }

    /// `own` is what only this program is bound to.
    fn begin(&mut self, program: &Compute, own: &[&dyn Bound], immediates: &[u8]) -> &mut wgpu::ComputePass<'static> {
        let pass = self.pass.get_or_insert_with(|| {
            let mut pass = self.encoder.begin_compute_pass(&Default::default()).forget_lifetime();
            pass.set_bind_group(0, self.shared, &[]);
            pass
        });
        pass.set_pipeline(&program.pipeline);
        pass.set_bind_group(1, &group(self.gpu, &program.layout, own), &[]);
        if !immediates.is_empty() {
            pass.set_immediates(0, immediates);
        }
        pass
    }

    pub fn run(&mut self, program: &Compute, own: &[&dyn Bound], immediates: &[u8], [x, y, z]: [u32; 3]) {
        self.begin(program, own, immediates).dispatch_workgroups(x, y, z);
    }

    /// The number of groups is in a buffer, so many bytes after its beginning.
    pub fn run_counted(&mut self, program: &Compute, own: &[&dyn Bound], immediates: &[u8], (groups, at): (&wgpu::Buffer, u64)) {
        self.begin(program, own, immediates).dispatch_workgroups_indirect(groups, at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_are_read_from_the_text() {
        let text = "@group(0) @binding(0) var<uniform> g: Globals;
            @group(1) @binding(0) var<storage, read_write> list: array<u32>;
            @group(1) @binding(1) var layers: texture_2d_array<f32>;
            @group(1) @binding(2) var out: texture_storage_2d<rgba16float, write>;";
        let found = bindings(text, wgpu::ShaderStages::COMPUTE);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].ty, binding_type("var<storage, read_write> x", ""));
        assert!(matches!(found[1].ty, wgpu::BindingType::Texture { view_dimension: wgpu::TextureViewDimension::D2Array, .. }));
        assert!(matches!(found[2].ty, wgpu::BindingType::StorageTexture { format: wgpu::TextureFormat::Rgba16Float, .. }));
    }

    #[test]
    fn fire_in_crowns_is_as_fast_as_in_the_simulation() {
        let pace = format!("const PACE = {:?};", world::burns::PACE);
        for name in ["burnt", "flames", "sparks"] {
            assert_eq!(text(name, &[]).lines().filter(|line| line.starts_with("const PACE")).collect::<Vec<_>>(), [&pace], "{name}");
        }
    }

    #[test]
    fn every_shader_on_disk_is_built_in() {
        let on_disk = std::fs::read_dir("src/shaders").unwrap().filter_map(|file| {
            let path = file.unwrap().path();
            let is_shader = path.extension().is_some_and(|ending| ending == "wgsl");
            is_shader.then(|| path.file_stem().unwrap().to_str().unwrap().to_owned())
        });
        for name in on_disk {
            assert!(FILES.iter().any(|file| file.0 == name), "{name} is missing in the list above");
        }
    }
}
