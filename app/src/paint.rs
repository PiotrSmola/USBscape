use egui::*;
use egui_wgpu::{Callback, CallbackResources, CallbackTrait, RenderState};
use std::sync::Arc;
use storage::Quality;
use wgpu::util::DeviceExt;

pub const BLUE: Color32 = Color32::from_rgb(35, 81, 245);
pub const ORANGE: Color32 = Color32::from_rgb(218, 73, 4);
pub const GREEN: Color32 = Color32::from_rgb(12, 134, 66);
pub fn color(s: usb_core::Speed) -> Color32 {
    use usb_core::Speed::*;
    match s {
        Unknown | Low | Full => Color32::from_rgb(102, 113, 130),
        High => BLUE,
        Super => Color32::from_rgb(0, 151, 134),
        Plus => Color32::from_rgb(11, 158, 73),
        Dual => Color32::from_rgb(130, 58, 224),
    }
}
pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(
        size,
        if bold {
            FontFamily::Name("strong".into())
        } else {
            FontFamily::Proportional
        },
    )
}
pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let mut family = defs.families[&FontFamily::Proportional].clone();
    for (name, data) in [
        (
            "inter",
            include_bytes!("../assets/Inter-450.ttf").as_slice(),
        ),
        ("bold", include_bytes!("../assets/Inter-690.ttf").as_slice()),
    ] {
        defs.font_data
            .insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    family.insert(0, "bold".into());
    defs.families
        .insert(FontFamily::Name("strong".into()), family);
    defs.families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "inter".into());
    ctx.set_fonts(defs);
    ctx.all_styles_mut(|s| {
        s.text_styles.insert(TextStyle::Body, font(14., false));
        s.text_styles.insert(TextStyle::Button, font(14., false));
        s.text_styles.insert(TextStyle::Heading, font(24., true));
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.button_padding = vec2(11., 6.);
        s.spacing.interact_size.y = 26.;
    });
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn text(p: &Painter, pos: Pos2, s: &str, size: f32, bold: bool, c: Color32) {
    p.text(pos, Align2::LEFT_CENTER, s, font(size, bold), c);
}
pub fn cropped(p: &Painter, pos: Pos2, s: &str, size: f32, width: f32, bold: bool, c: Color32) {
    let mut job = text::LayoutJob::simple_singleline(s.into(), font(size, bold), c);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.));
    let g = p.layout_job(job);
    p.galley(pos - vec2(0., g.size().y * 0.5), g, c);
}
pub fn shadow(p: &Painter, r: Rect, radius: u8, large: bool) {
    let shadow = epaint::Shadow {
        offset: [0, if large { 7 } else { 3 }],
        blur: if large { 32 } else { 9 },
        spread: 1,
        color: Color32::from_black_alpha(if large { 36 } else { 27 }),
    };
    p.add(shadow.as_shape(r, radius));
}
pub fn hit(ui: &Ui, id: impl std::hash::Hash, r: Rect, name: &str) -> Response {
    let res = ui
        .interact(r, ui.make_persistent_id(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    if res.has_focus() {
        ui.painter().rect_stroke(
            r.expand(2.),
            10,
            Stroke::new(1.5_f32, BLUE),
            StrokeKind::Outside,
        );
    }
    res
}
pub fn button(
    ui: &Ui,
    id: impl std::hash::Hash,
    r: Rect,
    name: &str,
    primary: bool,
    active: bool,
) -> Response {
    let res = hit(ui, id, r, name);
    let p = ui.painter();
    let palette = Palette::new(ui.visuals().dark_mode);
    let mut bg = if primary {
        palette.ink
    } else if active {
        palette.card
    } else {
        Color32::TRANSPARENT
    };
    let fg = if primary { palette.bg } else { palette.ink };
    let r = if res.is_pointer_button_down_on() {
        r.shrink(1.)
    } else {
        r
    };
    if active && !primary {
        shadow(p, r, 13, false)
    }
    if res.hovered() {
        bg = if primary { BLUE } else { palette.hover }
    }
    p.rect_filled(r, 13, bg);
    let galley = p.layout_no_wrap(
        name.into(),
        font(if r.height() >= 42. { 15. } else { 13. }, active || primary),
        if primary && res.hovered() {
            Color32::WHITE
        } else {
            fg
        },
    );
    p.galley(r.center() - galley.size() * 0.5, galley, fg);
    res
}
pub fn logo(p: &Painter, x: f32, y: f32) {
    let a = pos2(x, y);
    let st = Stroke::new(1.9_f32, BLUE);
    for dy in [-7., 0., 7.] {
        let b = a + vec2(15., dy);
        p.line_segment([a + vec2(2., 0.), a + vec2(6., 0.)], st);
        p.line_segment([a + vec2(6., 0.), b - vec2(3., 0.)], st);
        p.circle_stroke(b, 2.4, st);
    }
    p.circle_stroke(a, 2.4, st);
}
pub fn socket(p: &Painter, r: Rect, c: Color32, type_c: bool) {
    let radius = if type_c { 12 } else { 3 };
    p.rect(
        r,
        radius,
        Color32::WHITE,
        Stroke::new(1.7_f32, c),
        StrokeKind::Inside,
    );
    p.rect_filled(r.shrink2(r.size() * 0.29), 1, c);
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub card: Color32,
    pub ink: Color32,
    pub sub: Color32,
    pub line: Color32,
    pub grid: Color32,
    pub hover: Color32,
    pub positive: Color32,
    pub warn: Color32,
}
impl Palette {
    pub fn new(dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        if dark {
            Self {
                dark,
                bg: rgb(24, 26, 32),
                card: rgb(50, 53, 62),
                ink: rgb(246, 246, 248),
                sub: rgb(193, 198, 213),
                line: rgb(76, 80, 89),
                grid: rgb(60, 64, 76),
                hover: rgb(73, 80, 99),
                positive: rgb(83, 226, 145),
                warn: rgb(255, 154, 90),
            }
        } else {
            Self {
                dark,
                bg: rgb(238, 235, 229),
                card: Color32::WHITE,
                ink: rgb(20, 23, 27),
                sub: rgb(70, 80, 96),
                line: rgb(211, 207, 199),
                grid: rgb(195, 191, 182),
                hover: rgb(214, 221, 236),
                positive: GREEN,
                warn: rgb(178, 58, 0),
            }
        }
    }
}
pub struct Glass {
    pipeline: wgpu::RenderPipeline,
    device: wgpu::Device,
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
const SHADER: &str = include_str!("glass.wgsl");
impl Glass {
    pub fn new(state: &RenderState) -> Self {
        let device = state.device.clone();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Liquid Glass"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("USBscape"),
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
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        Self { device, pipeline }
    }
    fn draw(&self, p: &Painter, r: Rect, radius: u8, pal: Palette, quality: &Quality, fly: bool) {
        let t = if pal.dark {
            [0.17, 0.18, 0.215]
        } else {
            [0.925, 0.92, 0.91]
        };
        let data = [
            r.width(),
            r.height(),
            f32::from(radius),
            if *quality == Quality::Matte { 1. } else { 2. },
            t[0],
            t[1],
            t[2],
            if fly { 0.85 } else { 0.955 },
            r.min.x,
            r.min.y,
            if pal.dark { 1. } else { 0. },
            0.,
        ];
        let b = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&data),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let params = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: b.as_entire_binding(),
            }],
        });
        p.add(Callback::new_paint_callback(
            r,
            Draw {
                pipeline: self.pipeline.clone(),
                params,
            },
        ));
    }
}
impl crate::App {
    pub fn glass(&self, p: &Painter, r: Rect, radius: u8, fly: bool) {
        if !fly {
            shadow(p, r, radius, true);
        }
        let q = &self.settings.quality;
        if self.effects.1
            && *q != Quality::Flat
            && let Some(glass) = &self.shader
        {
            let quality = if *q == Quality::Auto && !self.effects.2 {
                &Quality::Matte
            } else {
                q
            };
            glass.draw(p, r, radius, self.pal, quality, fly);
        } else {
            p.rect(
                r,
                radius,
                self.pal.bg,
                Stroke::new(1.0_f32, self.pal.card),
                StrokeKind::Inside,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn wgsl_is_valid() {
        let m = naga::front::wgsl::parse_str(super::SHADER).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&m)
        .unwrap();
    }
}
