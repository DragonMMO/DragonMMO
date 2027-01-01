//! Pictures of trees without leaves, for trees far away that burned. The other pictures don't have the
//! branches behind the leaves.
//!
//! The card takes them itself, for each kind of tree when the first one of it burns. Most often that is when much else burns
//! too, so each frame only does a small part: a few rows of the pictures of one tree.

use std::collections::VecDeque;

use crate::gpu::{Gpu, Texture};
use crate::nature::{CORNER, FACES, Library};
use crate::shader::{Bound, Builder, Draw, Look, group};

/// Pixels of one picture, a little less than those with leaves have.
const SIDE: u32 = 128;
const MIPS: u32 = 5;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;

pub struct Programs {
    take: Draw,
    halve: Draw,
}

impl Programs {
    pub fn new(build: &Builder) -> Self {
        // Of all twigs in a pixel the nearest one counts.
        let most = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let look = Look {
            vertex: "wood",
            fragment: Some("cover"),
            targets: &[FORMAT],
            blend: Some(wgpu::BlendState { color: most, alpha: most }),
            buffers: &[Some(CORNER)],
            samples: 4,
            ..Default::default()
        };
        Self { take: build.draw("bare", look), halve: build.draw("bare_halve", Look { targets: &[FORMAT], ..Default::default() }) }
    }
}

pub struct Bare {
    /// How much of each pixel wood covers, and that times its depth. One layer for each tree.
    pub pictures: Texture,
    /// The same twice as large, with four samples for each pixel, and those together.
    large: Option<[Texture; 2]>,
    /// The trees that someone asked for, and those of them that aren't done yet, with the rows of the first one that are.
    asked: Vec<bool>,
    waiting: VecDeque<usize>,
    rows: u32,
}

impl Bare {
    pub fn new(gpu: &Gpu) -> Self {
        Self { pictures: layers(gpu, 1, 2, 1), large: None, asked: Vec::new(), waiting: VecDeque::new(), rows: 0 }
    }

    /// These trees will be seen without leaves. They are places in `Library::portraits`.
    pub fn want(&mut self, trees: impl Iterator<Item = usize>) {
        for tree in trees {
            if self.asked.len() <= tree {
                self.asked.resize(tree + 1, false);
            }
            if !std::mem::replace(&mut self.asked[tree], true) {
                self.waiting.push_back(tree);
            }
        }
    }

    pub fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Takes the next pictures, if there are some left.
    pub fn take(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        programs: &Programs,
        library: &Library,
        [shared, textures]: [&wgpu::BindGroup; 2],
        [objects, visible]: [&dyn Bound; 2],
    ) {
        let side = 2 * SIDE * FACES;
        let count = library.portraits.len();
        let Some(&tree) = self.waiting.front() else { return };
        let portrait = &library.portraits[tree];
        if self.pictures.size()[0] == 1 {
            self.pictures = layers(gpu, SIDE * FACES, count.max(2) as u32, MIPS);
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let large = self.large.get_or_insert_with(|| [4, 1].map(|samples| gpu.texture_of("bare trees", [side; 2], FORMAT, usage, samples)));
        if self.rows < FACES {
            // Leaves are gone after a second, so many kinds at once have to go faster.
            let first = self.rows;
            self.rows = (first + 1 + self.waiting.len() as u32 / 4).min(first + 3).min(FACES);
            let together = (self.rows == FACES).then_some(&large[1].view);
            let mut pass = begin(encoder, &large[0].view, first == 0, together);
            pass.set_pipeline(&programs.take.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group(gpu, &programs.take.layout, &[objects, &library.batches, visible]), &[]);
            pass.set_bind_group(2, textures, &[]);
            pass.set_vertex_buffer(0, library.corners.slice(..));
            pass.set_index_buffer(library.indices.slice(..), wgpu::IndexFormat::Uint32);
            for (x, y) in (first..self.rows).flat_map(|y| (0..FACES).map(move |x| (x, y))) {
                let wide = (2 * SIDE) as f32;
                pass.set_viewport(x as f32 * wide, y as f32 * wide, wide, wide, 0.0, 1.0);
                pass.set_immediates(0, bytemuck::bytes_of(&[portrait.batches[0], portrait.batches[1], x, y]));
                pass.draw_indexed(portrait.indices.clone(), portrait.base, 0..1);
            }
            return;
        }
        let mip = |level| {
            self.pictures.texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_mip_level: level,
                mip_level_count: Some(1),
                base_array_layer: tree as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        let mut from = large[1].view.clone();
        for level in 0..MIPS {
            let to = mip(level);
            let mut pass = begin(encoder, &to, true, None);
            pass.set_pipeline(&programs.halve.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group(gpu, &programs.halve.layout, &[&from]), &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            from = to;
        }
        self.waiting.pop_front();
        self.rows = 0;
        if self.waiting.is_empty() {
            self.large = None;
        }
    }
}

fn layers(gpu: &Gpu, side: u32, count: u32, mips: u32) -> Texture {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    gpu.texture_with("bare trees", [side, side, count], mips, wgpu::TextureDimension::D2, FORMAT, usage)
}

/// Goes on with a picture, or begins it `anew`. At the end its samples can be put `together`.
fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    to: &wgpu::TextureView,
    anew: bool,
    together: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'a> {
    let load = if anew { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
    let store = if together.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("bare trees"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: to,
            depth_slice: None,
            resolve_target: together,
            ops: wgpu::Operations { load, store },
        })],
        ..Default::default()
    })
}
