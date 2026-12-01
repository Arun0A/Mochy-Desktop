// offscreen pictures reused frame to frame, so layers and blur passes don't allocate gpu memory while things move

use super::{Gpu, LAYER_FORMAT};

// sizes are rounded up to 64px buckets so animating layers reuse the same textures instead of allocating new ones
const SIZE_STEP: u32 = 64;

// a texture nobody asked for in this many frames is handed back to the gpu
const IDLE_FRAMES: u64 = 240;

pub(crate) struct PoolTex {
    pub view: wgpu::TextureView,
    pub bind: wgpu::BindGroup,
    pub width: u32,
    pub height: u32,
    busy: bool,
    last_used: u64,
    _texture: wgpu::Texture,
}

#[derive(Default)]
pub(crate) struct Pool {
    pub items: Vec<PoolTex>,
    pub generation: u64,
    frame: u64,
}

impl Pool {
    // best-fit free texture at least this big (up to 2x each side so animating blurs reuse without creating dozens of textures)
    pub fn acquire(&mut self, gpu: &Gpu, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, w: u32, h: u32) -> usize {
        let width = w.max(1).div_ceil(SIZE_STEP) * SIZE_STEP;
        let height = h.max(1).div_ceil(SIZE_STEP) * SIZE_STEP;
        let max_w = width.saturating_mul(2);
        let max_h = height.saturating_mul(2);
        let best = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.busy && t.width >= width && t.height >= height && t.width <= max_w && t.height <= max_h)
            .min_by_key(|(_, t)| (t.width as u64) * (t.height as u64))
            .map(|(i, _)| i);
        if let Some(i) = best {
            self.items[i].busy = true;
            self.items[i].last_used = self.frame;
            return i;
        }
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pool"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LAYER_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = texture_bind(gpu, layout, sampler, &view);
        self.items.push(PoolTex { view, bind, width, height, busy: true, last_used: self.frame, _texture: texture });
        self.items.len() - 1
    }

    // passes run in the order they were planned, so a texture can be reused once its last reader is planned
    pub fn release(&mut self, i: usize) {
        self.items[i].busy = false;
    }

    pub fn end_frame(&mut self) {
        self.frame += 1;
        for t in &mut self.items {
            t.busy = false;
        }
        if !self.frame.is_multiple_of(60) {
            return;
        }
        let frame = self.frame;
        let before = self.items.len();
        self.items.retain(|t| frame - t.last_used < IDLE_FRAMES);
        if self.items.len() != before {
            self.generation += 1;
        }
    }
}

pub(crate) fn texture_bind(gpu: &Gpu, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, view: &wgpu::TextureView) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}
