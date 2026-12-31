//! Pictures of trees without leaves, for trees far away that burned. The other pictures don't have the
//! branches behind the leaves.
//!
//! The card takes them itself, one tree in each frame, from the moment when the first tree burns.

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
    taken: usize,
}

impl Bare {
    pub fn new(gpu: &Gpu) -> Self {
        Self { pictures: layers(gpu, 1, 2, 1), large: None, taken: 0 }
    }

    /// Takes the pictures of the next tree, if there is one left.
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
        let Some(portrait) = library.portraits.get(self.taken) else {
            self.large = None;
            return;
        };
        if self.taken == 0 {
            self.pictures = layers(gpu, SIDE * FACES, count.max(2) as u32, MIPS);
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let large = self.large.get_or_insert_with(|| [4, 1].map(|samples| gpu.texture_of("bare trees", [side; 2], FORMAT, usage, samples)));
        {
            let mut pass = begin(encoder, &large[0].view, Some(&large[1].view));
            pass.set_pipeline(&programs.take.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group(gpu, &programs.take.layout, &[objects, &library.batches, visible]), &[]);
            pass.set_bind_group(2, textures, &[]);
            pass.set_vertex_buffer(0, library.corners.slice(..));
            pass.set_index_buffer(library.indices.slice(..), wgpu::IndexFormat::Uint32);
            for face in 0..FACES * FACES {
                let (x, y) = (face % FACES, face / FACES);
                let wide = (2 * SIDE) as f32;
                pass.set_viewport(x as f32 * wide, y as f32 * wide, wide, wide, 0.0, 1.0);
                pass.set_immediates(0, bytemuck::bytes_of(&[portrait.batches[0], portrait.batches[1], x, y]));
                pass.draw_indexed(portrait.indices.clone(), portrait.base, 0..1);
            }
        }
        let mip = |level| {
            self.pictures.texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_mip_level: level,
                mip_level_count: Some(1),
                base_array_layer: self.taken as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        let mut from = large[1].view.clone();
        for level in 0..MIPS {
            let to = mip(level);
            let mut pass = begin(encoder, &to, None);
            pass.set_pipeline(&programs.halve.pipeline);
            pass.set_bind_group(0, shared, &[]);
            pass.set_bind_group(1, &group(gpu, &programs.halve.layout, &[&from]), &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            from = to;
        }
        self.taken += 1;
    }
}

fn layers(gpu: &Gpu, side: u32, count: u32, mips: u32) -> Texture {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    gpu.texture_with("bare trees", [side, side, count], mips, wgpu::TextureDimension::D2, FORMAT, usage)
}

fn begin<'a>(encoder: &'a mut wgpu::CommandEncoder, to: &wgpu::TextureView, together: Option<&wgpu::TextureView>) -> wgpu::RenderPass<'a> {
    let store = if together.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("bare trees"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: to,
            depth_slice: None,
            resolve_target: together,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store },
        })],
        ..Default::default()
    })
}
