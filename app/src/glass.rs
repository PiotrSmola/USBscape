//! Liquid Glass. The real UI under a pane is rendered to a texture, blurred and
//! bent by the shader. Nothing is faked with gradients, so whatever moves under
//! the glass is visible through it.
use egui::*;
use egui_wgpu::{Callback, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor};
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};
use wgpu::util::DeviceExt;

const SHAPES: usize = 6;
/// The scene of sheets and bubbles, which can lie over a lens.
pub const SHEET: usize = 3;
/// With one more for the desktop under the full window.
const SCENES: usize = SHEET + 2;
/// Blur works on a quarter of the resolution.
const SCALE: u32 = 4;
const PASSES: [f32; 5] = [1., 0.5, 1.5, 2.5, 3.5];
/// Clear glass keeps shapes behind it readable, a whole window needs more calm.
pub const LIGHT: usize = 3;
pub const HEAVY: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// Refraction, dispersion and blur.
    Glass,
    /// Blur only, for weak GPUs and battery power.
    Matte,
    /// Solid panels, for software rendering and disabled transparency.
    Flat,
}
/// A piece of the desktop, in pixels of the whole screen.
#[derive(Clone)]
pub struct Shot {
    pub origin: [i32; 2],
    pub image: ColorImage,
}
/// The desktop under the window, ready to be drawn.
pub struct Backdrop {
    pub id: TextureId,
    texture: wgpu::Texture,
    pub origin: [i32; 2],
    /// Mean brightness, 0 to 1.
    pub luma: f32,
    /// Grows with every new picture.
    pub turn: u64,
}
impl Backdrop {
    pub fn size(&self) -> [u32; 2] {
        [self.texture.width(), self.texture.height()]
    }
}
pub fn brightness(c: Color32) -> f32 {
    let [r, g, b, _] = c.to_array().map(|v| f32::from(v) / 255.);
    0.299 * r + 0.587 * g + 0.114 * b
}
/// One rounded shape. Shapes in the same draw flow into each other.
#[derive(Clone, Copy)]
pub struct Blob {
    pub rect: Rect,
    pub radius: f32,
    pub zoom: f32,
    /// 1 is the usual amount for the background, see `Look::least`.
    pub tint: f32,
    pub blur: f32,
}
impl Blob {
    pub fn pane(rect: Rect, radius: f32) -> Self {
        let radius = radius.min(rect.width().min(rect.height()) * 0.5);
        Self {
            rect,
            radius,
            zoom: 1.,
            tint: 1.,
            blur: 1.,
        }
    }
    pub fn lens(center: Pos2, radius: f32) -> Self {
        Self {
            rect: Rect::from_center_size(center, Vec2::splat(radius * 2.)),
            radius,
            zoom: 2.,
            tint: 0.,
            blur: 0.,
        }
    }
    pub fn tint(self, tint: f32) -> Self {
        Self { tint, ..self }
    }
}
#[derive(Clone, Copy)]
pub struct Look {
    pub bezel: f32,
    pub join: f32,
    pub shadow: f32,
    pub tint: Color32,
    pub rim: f32,
    /// Which scene to sample: 0 is below all glass, 1 includes it, 2 is for
    /// lenses and `SHEET` for a sheet or a bubble over everything.
    pub level: usize,
    /// Least amount of tint, and the brightness that text on it needs.
    pub least: f32,
    pub goal: f32,
    /// No shadow from this height down, for a panel above the taskbar.
    pub floor: f32,
    /// The window ends this far from the glass, and so does the shadow.
    pub reach: f32,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    screen: [f32; 4],
    look: [f32; 4],
    tint: [f32; 4],
    rects: [[f32; 4]; SHAPES],
    opts: [[f32; 4]; SHAPES],
    more: [f32; 4],
}
struct Scene {
    size: [u32; 2],
    full: wgpu::TextureView,
    small: [wgpu::TextureView; 2],
    binds: Vec<wgpu::BindGroup>,
    /// How many blur passes the latest capture used.
    passes: usize,
}
pub struct Engine {
    state: RenderState,
    draw: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    scenes: [Option<Scene>; SCENES],
    paper: Option<Paper>,
    /// What each scene shows, to leave it alone while that stays the same.
    taken: [Option<Taken>; SCENES],
    /// Grows whenever a scene is drawn again.
    turns: [u64; SCENES],
    /// Grows whenever a texture gets another picture under the same name.
    stamp: Cell<u64>,
    /// The panes of the last frames. An unchanged pane keeps its shape, so that
    /// the scenes above it can tell that nothing happened.
    panes: RefCell<Vec<Pane>>,
}
#[derive(PartialEq)]
struct Taken {
    shapes: Vec<epaint::ClippedShape>,
    near: Vec<Rect>,
    clear: Color32,
    passes: usize,
    scale: f32,
    stamp: u64,
}
struct Pane {
    level: usize,
    turn: u64,
    params: Params,
    shape: epaint::PaintCallback,
    frame: u64,
}
/// New pictures reach the graphics card after the frame that loaded them, so
/// scenes of that frame lack them.
pub fn stale(ctx: &Context) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(Id::new("stale"), frame));
}
/// The finished background of the full window, a quarter of its size. It covers
/// a little more than the window, so that a move only has to shift it.
struct Paper {
    id: TextureId,
    view: wgpu::TextureView,
    size: [u32; 2],
    key: u64,
}
struct Draw {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::BindGroup,
}
impl CallbackTrait for Draw {
    fn paint(
        &self,
        _: PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        _: &CallbackResources,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.params, &[]);
        pass.draw(0..3, 0..1);
    }
}
fn pipeline(state: &RenderState, name: &str, source: &str, blend: bool) -> wgpu::RenderPipeline {
    let device = &state.device;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(name),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(name),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: state.target_format,
                blend: blend.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    })
}
/// Render egui primitives into a texture. Also used for exported result cards.
pub fn paint_to(
    state: &RenderState,
    ctx: &Context,
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    size: [u32; 2],
    shapes: Vec<epaint::ClippedShape>,
    clear: Color32,
) {
    let scale = ctx.pixels_per_point();
    let mut renderer = state.renderer.write();
    // Glyphs first used in this frame are not on the GPU yet. Egui keeps track of
    // the atlas size, so it must get the same change as well.
    if let Some(delta) = ctx.fonts(|f| f.font_image_delta()) {
        let id = TextureId::default();
        renderer.update_texture(&state.device, &state.queue, id, &delta);
        ctx.tex_manager().write().set(id, delta);
    }
    let jobs = ctx.tessellate(shapes, scale);
    let desc = ScreenDescriptor {
        size_in_pixels: size,
        pixels_per_point: scale,
    };
    let extra = renderer.update_buffers(&state.device, &state.queue, encoder, &jobs, &desc);
    debug_assert!(extra.is_empty());
    let [r, g, b, a] = clear.to_array().map(|v| f64::from(v) / 255.);
    let mut pass = target(encoder, view, wgpu::Color { r, g, b, a }).forget_lifetime();
    renderer.render(&mut pass, &jobs, &desc);
}
fn target<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    clear: wgpu::Color,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}
impl Engine {
    /// How often each scene was drawn.
    #[cfg(test)]
    pub fn turns(&self) -> [u64; SCENES] {
        self.turns
    }
    /// Wait until the graphics card has drawn everything it was given.
    pub fn finish(&self) {
        let _ = self.state.device.poll(wgpu::PollType::Wait);
    }
    pub fn new(state: &RenderState) -> Self {
        // A mistake in one picture must not end the program, and with it a test
        // of a drive. While developing it should be loud.
        if !cfg!(debug_assertions) {
            state.device.on_uncaptured_error(Box::new(|e| match e {
                wgpu::Error::Validation { .. } => eprintln!("{e}"),
                e => panic!("{e}"),
            }))
        }
        let sampler = state.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            draw: pipeline(state, "glass", include_str!("glass.wgsl"), true),
            blur: pipeline(state, "blur", include_str!("blur.wgsl"), false),
            state: state.clone(),
            sampler,
            scenes: [const { None }; SCENES],
            paper: None,
            taken: [const { None }; SCENES],
            turns: [0; SCENES],
            stamp: Cell::new(0),
            panes: RefCell::default(),
        }
    }
    pub fn state(&self) -> &RenderState {
        &self.state
    }
    /// Make a picture usable in shapes of this very frame. The texture of the
    /// previous picture is reused, since this can run many times a second.
    pub fn backdrop(&self, old: Option<Backdrop>, shot: &Shot) -> Backdrop {
        let (state, image) = (&self.state, &shot.image);
        let size = wgpu::Extent3d {
            width: image.width() as u32,
            height: image.height() as u32,
            depth_or_array_layers: 1,
        };
        let step = (image.pixels.len() / 4000).max(1);
        let some = || image.pixels.iter().step_by(step);
        let luma = some().map(|c| brightness(*c)).sum::<f32>() / some().count().max(1) as f32;
        let fits = |b: &Backdrop| b.size() == [size.width, size.height];
        let mut b = match old {
            Some(b) if fits(&b) => b,
            old => {
                let texture = state.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("backdrop"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let view = texture.create_view(&Default::default());
                let filter = wgpu::FilterMode::Linear;
                let mut renderer = state.renderer.write();
                if let Some(old) = old {
                    renderer.free_texture(&old.id)
                }
                Backdrop {
                    id: renderer.register_native_texture(&state.device, &view, filter),
                    texture,
                    origin: shot.origin,
                    luma,
                    turn: 0,
                }
            }
        };
        state.queue.write_texture(
            b.texture.as_image_copy(),
            bytemuck::cast_slice(&image.pixels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.width * 4),
                rows_per_image: None,
            },
            size,
        );
        self.stamp.set(self.stamp.get() + 1);
        b.origin = shot.origin;
        b.luma = luma;
        b.turn += 1;
        b
    }
    /// A software adapter spends CPU time on every pixel.
    pub fn software(&self) -> bool {
        self.state.adapter.get_info().device_type == wgpu::DeviceType::Cpu
    }
    fn bind(
        &self,
        pipe: &wgpu::RenderPipeline,
        uniform: &[u8],
        views: &[&wgpu::TextureView],
    ) -> wgpu::BindGroup {
        let device = &self.state.device;
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: uniform,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }];
        for (i, v) in views.iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: i as u32 + 1,
                resource: wgpu::BindingResource::TextureView(v),
            });
        }
        entries.push(wgpu::BindGroupEntry {
            binding: views.len() as u32 + 1,
            resource: wgpu::BindingResource::Sampler(&self.sampler),
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &entries,
        })
    }
    fn scene(&self, size: [u32; 2]) -> Scene {
        let texture = |size| canvas(&self.state, size);
        let small = size.map(|v| v.div_ceil(SCALE));
        let full = texture(size);
        let small_views = [texture(small), texture(small)];
        let binds = PASSES
            .iter()
            .enumerate()
            .map(|(i, offset)| {
                let (from, of) = if i == 0 {
                    (&full, size)
                } else {
                    (&small_views[(i + 1) % 2], small)
                };
                let step = [1. / of[0] as f32, 1. / of[1] as f32, *offset, 0.];
                self.bind(&self.blur, bytemuck::cast_slice(&step), &[from])
            })
            .collect();
        Scene {
            size,
            full,
            small: small_views,
            binds,
            passes: LIGHT,
        }
    }
    /// Snapshot what has been painted so far in this frame. Only shapes that can
    /// show up in `regions` are drawn again.
    pub fn capture(
        &mut self,
        ctx: &Context,
        layers: &[LayerId],
        (level, passes): (usize, usize),
        regions: &[Rect],
        clear: Color32,
    ) {
        let near = joined(regions.iter().map(|r| r.expand(64.)));
        let panes = self.panes.borrow();
        let shapes = ctx.graphics(|g| {
            layers
                .iter()
                .filter_map(|id| g.get(*id))
                .flat_map(|l| l.all_entries())
                .filter(|s| {
                    // Glass that looks at this very scene cannot be part of it.
                    // The graphics card refuses that.
                    if let Shape::Callback(c) = &s.shape
                        && panes.iter().any(|o| {
                            o.level == level && Arc::ptr_eq(&o.shape.callback, &c.callback)
                        })
                    {
                        return false;
                    }
                    let r = s.shape.visual_bounding_rect().intersect(s.clip_rect);
                    r.is_positive() && near.iter().any(|n| n.intersects(r))
                })
                .cloned()
                .collect::<Vec<_>>()
        });
        drop(panes);
        let screen = ctx.screen_rect().size();
        self.expose(ctx, screen, shapes, (level, passes), &near, clear)
    }
    fn expose(
        &mut self,
        ctx: &Context,
        area: Vec2,
        shapes: Vec<epaint::ClippedShape>,
        (level, passes): (usize, usize),
        near: &[Rect],
        clear: Color32,
    ) {
        let scale = ctx.pixels_per_point();
        let limit = self.state.device.limits().max_texture_dimension_2d;
        let size = area * scale;
        let size = [size.x, size.y].map(|v| (v.round() as u32).clamp(1, limit));
        // Counts as another picture in the frame after the loading one.
        let loaded = ctx.data(|d| d.get_temp::<u64>(Id::new("stale")));
        if loaded.is_some_and(|f| f < ctx.cumulative_frame_nr()) {
            ctx.data_mut(|d| d.remove::<u64>(Id::new("stale")));
            self.stamp.set(self.stamp.get() + 1);
        }
        let taken = Taken {
            shapes,
            near: near.to_vec(),
            clear,
            passes,
            scale,
            stamp: self.stamp.get(),
        };
        let fits = self.scenes[level].as_ref().is_some_and(|s| s.size == size);
        if fits && self.taken[level].as_ref() == Some(&taken) {
            return;
        }
        self.turns[level] += 1;
        // Only the pieces under glass, and each of them from the bottom up.
        let shapes = near
            .iter()
            .flat_map(|n| {
                taken.shapes.iter().filter_map(|s| {
                    let clip_rect = s.clip_rect.intersect(*n);
                    let seen = s.shape.visual_bounding_rect().intersect(clip_rect);
                    seen.is_positive().then(|| epaint::ClippedShape {
                        clip_rect,
                        shape: s.shape.clone(),
                    })
                })
            })
            .collect();
        self.taken[level] = Some(taken);
        if !fits {
            self.scenes[level] = Some(self.scene(size));
        }
        let Some(scene) = &mut self.scenes[level] else {
            return;
        };
        scene.passes = passes;
        let scene = &*scene;
        let mut encoder = self
            .state
            .device
            .create_command_encoder(&Default::default());
        paint_to(
            &self.state,
            ctx,
            &mut encoder,
            &scene.full,
            size,
            shapes,
            clear,
        );
        let hull = near
            .iter()
            .fold(Rect::NOTHING, |a, b| a.union(*b))
            .intersect(Rect::from_min_size(Pos2::ZERO, area));
        let small = size.map(|v| v.div_ceil(SCALE));
        let px = |v: f32, max: u32| ((v * scale / SCALE as f32).max(0.) as u32).min(max);
        let (x, y) = (px(hull.left(), small[0]), px(hull.top(), small[1]));
        let (x2, y2) = (
            px(hull.right() + 8., small[0]),
            px(hull.bottom() + 8., small[1]),
        );
        if x2 > x && y2 > y {
            for (i, bind) in scene.binds.iter().take(passes).enumerate() {
                let mut pass = target(&mut encoder, &scene.small[i % 2], wgpu::Color::BLACK);
                pass.set_scissor_rect(x, y, x2 - x, y2 - y);
                pass.set_pipeline(&self.blur);
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        self.state.queue.submit([encoder.finish()]);
    }
    /// The desktop as seen through the whole window, for all of a picture with
    /// this size in points. Blurring it is the most expensive step, so the
    /// result is kept until something changes.
    pub fn paper(
        &mut self,
        ctx: &Context,
        (desktop, area): (TextureId, Vec2),
        key: u64,
        passes: usize,
        (look, tint, finish): (&Look, f32, Finish),
    ) -> TextureId {
        if let Some(p) = self.paper.as_ref().filter(|p| p.key == key) {
            return p.id;
        }
        let whole = Rect::from_min_size(Pos2::ZERO, area);
        let mut mesh = epaint::Mesh::with_texture(desktop);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        mesh.add_rect_with_uv(whole, uv, Color32::WHITE);
        let shape = epaint::ClippedShape {
            clip_rect: whole,
            shape: Shape::mesh(mesh),
        };
        let own = self.scenes.len() - 1;
        self.expose(ctx, area, vec![shape], (own, passes), &[whole], look.tint);
        let full = self.scenes[own].as_ref().map_or([1, 1], |s| s.size);
        let size = full.map(|v| v.div_ceil(SCALE));
        let old = self.paper.take_if(|p| p.size != size);
        let (state, scenes) = (&self.state, &self.scenes);
        if let Some(old) = old {
            state.renderer.write().free_texture(&old.id)
        }
        let (id, view) = match self.paper.take() {
            Some(p) => (p.id, p.view),
            None => {
                let view = canvas(state, size);
                let filter = wgpu::FilterMode::Linear;
                let mut renderer = state.renderer.write();
                let id = renderer.register_native_texture(&state.device, &view, filter);
                (id, view)
            }
        };
        if let Some(scene) = &scenes[own] {
            let sheet = Blob::pane(whole.expand(40.), 0.).tint(tint);
            let small = SCALE as f32;
            let mut data = params(full, ctx.pixels_per_point(), &[sheet], look, finish);
            for v in &mut data.screen[..3] {
                *v /= small
            }
            let bind = self.ready(scene, &data);
            let mut encoder = state.device.create_command_encoder(&Default::default());
            {
                let mut pass = target(&mut encoder, &view, wgpu::Color::BLACK);
                pass.set_pipeline(&self.draw);
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(0..3, 0..1);
            }
            state.queue.submit([encoder.finish()]);
        }
        self.stamp.set(self.stamp.get() + 1);
        self.paper = Some(Paper {
            id,
            view,
            size,
            key,
        });
        id
    }
    fn ready(&self, scene: &Scene, data: &Params) -> wgpu::BindGroup {
        let soft = &scene.small[(scene.passes - 1) % 2];
        self.bind(&self.draw, bytemuck::bytes_of(data), &[&scene.full, soft])
    }
    fn draw(&self, p: &Painter, blobs: &[Blob], look: &Look, finish: Finish) {
        let Some(scene) = &self.scenes[look.level] else {
            return;
        };
        let blobs = &blobs[..blobs.len().min(SHAPES)];
        let data = params(scene.size, p.ctx().pixels_per_point(), blobs, look, finish);
        let frame = p.ctx().cumulative_frame_nr();
        let turn = self.turns[look.level];
        let mut panes = self.panes.borrow_mut();
        panes.retain(|o| o.frame + 1 >= frame);
        let same = |o: &&mut Pane| (o.level, o.turn, o.params) == (look.level, turn, data);
        let screen = p.ctx().screen_rect();
        let shape = match panes.iter_mut().find(same) {
            Some(old) => {
                old.frame = frame;
                old.shape.clone()
            }
            None => {
                let draw = Draw {
                    pipeline: self.draw.clone(),
                    params: self.ready(scene, &data),
                };
                let shape = Callback::new_paint_callback(screen, draw);
                panes.push(Pane {
                    level: look.level,
                    turn,
                    params: data,
                    shape: shape.clone(),
                    frame,
                });
                shape
            }
        };
        let hull = blobs.iter().fold(Rect::NOTHING, |a, b| a.union(b.rect));
        let hull = hull.expand(if look.shadow > 0. { 76. } else { 14. });
        p.with_clip_rect(hull.intersect(p.clip_rect())).add(shape);
    }
}
/// Rectangles that cover the same place. Two become one where that is not more
/// work than drawing both.
fn joined(all: impl Iterator<Item = Rect>) -> Vec<Rect> {
    let mut out: Vec<Rect> = vec![];
    for mut r in all {
        while let Some(i) = out
            .iter()
            .position(|o| o.union(r).area() <= (o.area() + r.area()) * 1.1)
        {
            r = r.union(out.swap_remove(i))
        }
        out.push(r)
    }
    out
}
fn params(size: [u32; 2], scale: f32, blobs: &[Blob], look: &Look, finish: Finish) -> Params {
    let mut data = Params {
        screen: [size[0] as f32, size[1] as f32, scale, blobs.len() as f32],
        look: [
            look.bezel,
            look.join.max(0.01),
            if finish == Finish::Glass { 1. } else { 0. },
            look.shadow,
        ],
        tint: [0., 0., 0., look.rim],
        rects: [[0.; 4]; SHAPES],
        opts: [[0., 1., 0., 0.]; SHAPES],
        more: [look.floor, look.least, look.goal, look.reach],
    };
    for (out, v) in data.tint.iter_mut().zip(&look.tint.to_array()[..3]) {
        *out = f32::from(*v) / 255.;
    }
    for (i, b) in blobs.iter().enumerate() {
        let (c, h) = (b.rect.center(), b.rect.size() * 0.5);
        data.rects[i] = [c.x, c.y, h.x, h.y];
        data.opts[i] = [b.radius, b.zoom, b.tint, b.blur];
    }
    data
}
fn canvas(state: &RenderState, [width, height]: [u32; 2]) -> wgpu::TextureView {
    state
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("glass scene"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: state.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}
/// Draw joined shapes, or plain panels where glass is not available.
pub fn pour(p: &Painter, engine: Option<&Engine>, finish: Finish, blobs: &[Blob], look: &Look) {
    if let Some(engine) = engine.filter(|_| finish != Finish::Flat) {
        engine.draw(p, blobs, look, finish);
        return;
    }
    for b in blobs {
        if b.zoom != 1. {
            // Nothing can be magnified without a scene, so only mark the spot.
            let line = Stroke::new(2.0_f32, Color32::from_gray(128));
            p.circle_stroke(b.rect.center(), 9., line);
            continue;
        }
        let radius = CornerRadius::from(b.radius);
        if look.shadow > 0. {
            let shadow = epaint::Shadow {
                offset: [0, 5],
                blur: 22,
                spread: 0,
                color: Color32::from_black_alpha((look.shadow * 130.) as u8),
            };
            p.add(shadow.as_shape(b.rect, radius));
        }
        let line = Stroke::new(1.0_f32, Color32::from_black_alpha(26));
        p.rect(b.rect, radius, look.tint, line, StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_close_pieces_are_drawn_as_one() {
        let r = |x: f32, w: f32| Rect::from_min_size(pos2(x, 0.), vec2(w, 100.));
        assert_eq!(
            joined([r(0., 100.), r(90., 100.)].into_iter()),
            [r(0., 190.)]
        );
        assert_eq!(joined([r(0., 100.), r(300., 100.)].into_iter()).len(), 2);
        // The third one closes the gap.
        let all = [r(0., 100.), r(200., 100.), r(100., 100.)];
        assert_eq!(joined(all.into_iter()), [r(0., 300.)]);
    }
    #[test]
    fn wgsl_is_valid() {
        for source in [include_str!("glass.wgsl"), include_str!("blur.wgsl")] {
            let m = naga::front::wgsl::parse_str(source).unwrap();
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&m)
            .unwrap();
        }
    }
}
