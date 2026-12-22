//! Palette, type and springs.
use egui::*;
use std::sync::Arc;
use usb_core::Speed;

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub const BLUE: Color32 = rgb(0x2563EB);
pub const ORANGE: Color32 = rgb(0xEA580C);
pub const TEAL: Color32 = rgb(0x0E9F8E);

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub paper: Color32,
    pub card: Color32,
    pub ink: Color32,
    pub sub: Color32,
    pub faint: Color32,
    pub line: Color32,
    pub hover: Color32,
    pub glass: Color32,
    pub brand: Color32,
    pub good: Color32,
    pub warn: Color32,
    /// See `on_glass`.
    pub clear: bool,
}
impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                paper: rgb(0x141A1E),
                card: rgb(0x25282E),
                ink: rgb(0xF4F3F0),
                sub: rgb(0xB6BAC2),
                faint: rgb(0x858B95),
                line: Color32::from_white_alpha(30),
                hover: Color32::from_white_alpha(20),
                glass: rgb(0x293036),
                brand: rgb(0x7F97FF),
                good: rgb(0x55D98A),
                warn: rgb(0xFF9D66),
                clear: false,
            }
        } else {
            Self {
                dark,
                paper: rgb(0xE2E8EA),
                card: Color32::WHITE,
                ink: rgb(0x121417),
                sub: rgb(0x3D424A),
                faint: rgb(0x6A6F78),
                line: Color32::from_black_alpha(26),
                hover: Color32::from_black_alpha(13),
                glass: rgb(0xF1F4F5),
                brand: rgb(0x1E3FD8),
                good: rgb(0x15803D),
                warn: rgb(0xB4410C),
                clear: false,
            }
        }
    }
    /// Stronger text colours for clear glass, where any colour may be behind.
    pub fn on_glass(mut self) -> Self {
        self.clear = true;
        if self.dark {
            self.sub = rgb(0xCDD0D6);
            self.faint = rgb(0xB0B5BE);
        } else {
            self.sub = rgb(0x30343B);
            self.faint = rgb(0x474C55);
            self.brand = rgb(0x1832B4);
            self.good = rgb(0x0B5528);
            self.warn = rgb(0x862F08);
        }
        self
    }
    /// The colour of a speed for words instead of lines.
    pub fn speed_text(self, s: Speed) -> Color32 {
        let c = self.speed(s);
        if self.dark {
            return c;
        }
        c.lerp_to_gamma(Color32::BLACK, if self.clear { 0.48 } else { 0.2 })
    }
    pub fn speed(self, s: Speed) -> Color32 {
        let c = match s {
            Speed::Unknown | Speed::Low | Speed::Full => rgb(0x6B7280),
            Speed::High => BLUE,
            Speed::Super => TEAL,
            Speed::Plus => rgb(0x16A34A),
            Speed::Dual => rgb(0x7C3AED),
            Speed::Quad => rgb(0xC026D3),
            Speed::Octo => rgb(0xDB2777),
        };
        if self.dark {
            c.lerp_to_gamma(Color32::WHITE, 0.22)
        } else {
            c
        }
    }
    /// The chosen one of several options lies a little above the others.
    pub fn raised(self) -> Color32 {
        if self.dark {
            Color32::from_white_alpha(44)
        } else {
            Color32::from_white_alpha(190)
        }
    }
    /// Fill of a dark button and its label.
    pub fn solid(self) -> (Color32, Color32) {
        if self.dark {
            (self.ink, rgb(0x121417))
        } else {
            (self.ink, Color32::WHITE)
        }
    }
}
pub fn font(size: f32, bold: bool) -> FontId {
    let family = if bold {
        FontFamily::Name("strong".into())
    } else {
        FontFamily::Proportional
    };
    FontId::new(size, family)
}
pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let mut strong = defs.families[&FontFamily::Proportional].clone();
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
    strong.insert(0, "bold".into());
    defs.families
        .insert(FontFamily::Name("strong".into()), strong);
    if let Some(f) = defs.families.get_mut(&FontFamily::Proportional) {
        f.insert(0, "inter".into())
    }
    ctx.set_fonts(defs);
}
/// Colours for the few stock egui parts in use: text fields, menus, tooltips.
pub fn apply(ctx: &Context, pal: Palette) {
    ctx.all_styles_mut(|s| {
        s.text_styles.insert(TextStyle::Body, font(13.5, false));
        s.text_styles.insert(TextStyle::Button, font(13.5, false));
        s.text_styles.insert(TextStyle::Small, font(12., false));
        s.spacing.item_spacing = vec2(8., 4.);
        s.spacing.scroll = style::ScrollStyle {
            bar_width: 6.,
            floating_width: 3.,
            foreground_color: true,
            dormant_background_opacity: 0.,
            active_background_opacity: 0.,
            interact_background_opacity: 0.,
            dormant_handle_opacity: 0.25,
            active_handle_opacity: 0.35,
            interact_handle_opacity: 0.6,
            ..style::ScrollStyle::floating()
        };
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.35;
        let v = &mut s.visuals;
        v.override_text_color = Some(pal.ink);
        v.selection.bg_fill = pal.brand.gamma_multiply(0.28);
        v.selection.stroke = Stroke::new(1.0_f32, pal.ink);
        v.text_cursor.stroke = Stroke::new(1.5_f32, pal.brand);
        v.extreme_bg_color = Color32::TRANSPARENT;
        v.window_fill = pal.card;
        v.window_stroke = Stroke::new(1.0_f32, pal.line);
        v.menu_corner_radius = 12.into();
        v.weak_text_color = Some(pal.faint);
        v.popup_shadow = Shadow {
            offset: [0, 5],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(34),
        };
    });
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
/// Text cut with an ellipsis at `width`. Large sizes are set tighter.
pub fn galley(p: &Painter, s: &str, size: f32, bold: bool, c: Color32, width: f32) -> Arc<Galley> {
    let mut job = text::LayoutJob::default();
    let format = TextFormat {
        font_id: font(size, bold),
        color: c,
        extra_letter_spacing: if bold && size >= 17. {
            size * -0.022
        } else {
            0.
        },
        ..Default::default()
    };
    job.append(s, 0., format);
    job.wrap = text::TextWrapping::truncate_at_width(width.max(1.));
    p.layout_job(job)
}
/// Left aligned, vertically centred on `pos`. Returns the drawn width.
pub fn text(p: &Painter, pos: Pos2, s: &str, size: f32, bold: bool, c: Color32) -> f32 {
    cropped(p, pos, s, size, f32::INFINITY, bold, c)
}
pub fn cropped(
    p: &Painter,
    pos: Pos2,
    s: &str,
    size: f32,
    width: f32,
    bold: bool,
    c: Color32,
) -> f32 {
    let g = galley(p, s, size, bold, c, width);
    let w = g.size().x;
    p.galley(pos - vec2(0., g.size().y * 0.5), g, c);
    w
}
pub fn right(p: &Painter, pos: Pos2, s: &str, size: f32, bold: bool, c: Color32) -> f32 {
    let g = galley(p, s, size, bold, c, f32::INFINITY);
    let w = g.size().x;
    p.galley(pos - vec2(w, g.size().y * 0.5), g, c);
    w
}
pub fn centered(p: &Painter, pos: Pos2, s: &str, size: f32, bold: bool, c: Color32) {
    let g = galley(p, s, size, bold, c, f32::INFINITY);
    p.galley(pos - g.size() * 0.5, g, c);
}
/// Wrapped text from the top left. Returns the height.
pub fn para(p: &Painter, pos: Pos2, s: &str, size: f32, bold: bool, width: f32, c: Color32) -> f32 {
    let mut job = text::LayoutJob::simple(s.into(), font(size, bold), c, width);
    for part in &mut job.sections {
        part.format.line_height = Some(size * 1.46)
    }
    let g = p.layout_job(job);
    let h = g.size().y;
    p.galley(pos, g, c);
    h
}
/// A damped spring towards `target`. Returns position and velocity.
pub fn spring(
    ctx: &Context,
    id: Id,
    target: f32,
    motion: bool,
    stiff: f32,
    damp: f32,
) -> (f32, f32) {
    let (mut x, mut v) = ctx
        .data(|d| d.get_temp::<(f32, f32)>(id))
        .unwrap_or((target, 0.));
    if motion {
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        for _ in 0..6 {
            v += ((target - x) * stiff - v * damp) * dt / 6.;
            x += v * dt / 6.;
        }
    }
    if !motion || (target - x).abs() < 0.05 && v.abs() < 0.6 {
        (x, v) = (target, 0.)
    } else {
        ctx.request_repaint()
    }
    ctx.data_mut(|d| d.insert_temp(id, (x, v)));
    (x, v)
}
pub fn set_spring(ctx: &Context, id: Id, x: f32) {
    ctx.data_mut(|d| d.insert_temp(id, (x, 0_f32)))
}
/// 0 to 1 with an ease-out, for hover states and appearing panels.
pub fn ease(ctx: &Context, id: Id, on: bool, motion: bool, seconds: f32) -> f32 {
    let t = ctx.animate_bool_with_time(id, on, if motion { seconds } else { 0. });
    1. - (1. - t).powi(3)
}
