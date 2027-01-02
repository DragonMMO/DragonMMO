//! Draws the tools for developers above everything else. The client lays them out with egui, and here that gets onto the
//! card. Only builds with the feature `overlay` have it.

use egui::epaint::ClippedPrimitive;
use egui::{TextureId, TexturesDelta};
use egui_wgpu::{RendererOptions, ScreenDescriptor};

use crate::gpu::Gpu;

/// What egui wants to have drawn in the next frame.
pub struct Overlay {
    pub shapes: Vec<ClippedPrimitive>,
    /// What changed in its textures. They have to get all of that, also if the frame is never shown.
    pub textures: TexturesDelta,
    /// Pixels of the screen for each of its points.
    pub scale: f32,
}

pub struct Painter {
    egui: egui_wgpu::Renderer,
    shapes: Vec<ClippedPrimitive>,
    scale: f32,
    /// Textures that the shapes above are the last to use.
    done_with: Vec<TextureId>,
}

impl Painter {
    pub fn new(gpu: &Gpu, screen: wgpu::TextureFormat) -> Self {
        Self {
            egui: egui_wgpu::Renderer::new(&gpu.device, screen, RendererOptions::default()),
            shapes: Vec::new(),
            scale: 1.0,
            done_with: Vec::new(),
        }
    }

    pub fn take(&mut self, gpu: &Gpu, overlay: Overlay) {
        let Overlay { shapes, mut textures, scale } = overlay;
        (self.shapes, self.scale) = (shapes, scale);
        for gone in self.done_with.drain(..) {
            self.egui.free_texture(&gone);
        }
        for (id, changes) in textures.set.drain() {
            for change in &changes {
                self.egui.update_texture(&gpu.device, gpu.queue(), id, change);
            }
        }
        self.done_with.extend(textures.free.drain());
    }

    /// Draws it once. Says whether there was something.
    pub fn draw(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, screen: &wgpu::TextureView, size: [u32; 2]) -> bool {
        let shapes = std::mem::take(&mut self.shapes);
        if shapes.is_empty() {
            return false;
        }
        let about = ScreenDescriptor { size_in_pixels: size, pixels_per_point: self.scale };
        // Only shapes with code of their own give commands back, and there are none.
        self.egui.update_buffers(&gpu.device, gpu.queue(), encoder, &shapes, &about);
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: screen,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        self.egui.render(&mut pass.forget_lifetime(), &shapes, &about);
        true
    }
}
