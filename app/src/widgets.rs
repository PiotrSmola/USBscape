//! The few controls the app needs, drawn to match the design.
use crate::{icons::*, theme::*};
use egui::*;
use usb_core::Speed;

pub fn hit(ui: &Ui, id: impl std::hash::Hash, r: Rect, name: &str) -> Response {
    let res = ui
        .interact(r, ui.make_persistent_id(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    if res.gained_focus() {
        ui.scroll_to_rect(r, None)
    }
    if res.has_focus() {
        let ring = Stroke::new(2.0_f32, BLUE);
        ui.painter()
            .rect_stroke(r.expand(2.), 8, ring, StrokeKind::Outside);
    }
    res
}
fn squash(ui: &Ui, res: &Response, r: Rect) -> Rect {
    let t = ui.ctx().animate_bool_with_time(
        res.id.with("press"),
        res.is_pointer_button_down_on(),
        0.09,
    );
    Rect::from_center_size(r.center(), r.size() - vec2(-2., 3.) * t)
}
/// The one dark button of a view.
pub fn primary(ui: &Ui, id: impl std::hash::Hash, r: Rect, name: &str, pal: Palette) -> bool {
    let res = hit(ui, id, r, name);
    let (bg, fg) = pal.solid();
    let bg = if res.hovered() {
        bg.lerp_to_gamma(pal.brand, 0.35)
    } else {
        bg
    };
    let r = squash(ui, &res, r);
    ui.painter().rect_filled(r, r.height() * 0.3, bg);
    let size = if r.height() >= 42. { 14.5 } else { 13.5 };
    centered(ui.painter(), r.center(), name, size, true, fg);
    res.clicked()
}
pub fn disabled(ui: &Ui, r: Rect, name: &str, pal: Palette) {
    let res = ui.interact(r, ui.make_persistent_id(("off", name)), Sense::hover());
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, false, name));
    ui.painter().rect_filled(r, r.height() * 0.3, pal.line);
    centered(ui.painter(), r.center(), name, 14., true, pal.sub);
}
/// Bold text that acts. Returns the response and its rectangle grows to the text.
pub fn link(ui: &Ui, id: impl std::hash::Hash, pos: Pos2, name: &str, c: Color32) -> Response {
    let g = galley(ui.painter(), name, 13.5, true, c, f32::INFINITY);
    let r = Rect::from_min_size(pos - vec2(0., g.size().y * 0.5), g.size());
    let res = hit(ui, id, r.expand2(vec2(6., 7.)), name);
    ui.painter().galley(r.min, g, c);
    if res.hovered() {
        let y = r.bottom() + 1.;
        ui.painter().hline(r.x_range(), y, Stroke::new(1.3_f32, c));
    }
    res
}
pub fn link_right(ui: &Ui, id: impl std::hash::Hash, pos: Pos2, s: &str, c: Color32) -> Response {
    let w = galley(ui.painter(), s, 13.5, true, c, f32::INFINITY)
        .size()
        .x;
    link(ui, id, pos - vec2(w, 0.), s, c)
}
pub fn icon_button(ui: &Ui, icon: Icon, r: Rect, name: &str, on: bool, pal: Palette) -> Response {
    let res = hit(ui, ("icon", name), r, name).on_hover_text(name);
    let p = ui.painter();
    let round = r.height() * 0.5;
    if on {
        let (bg, _) = pal.solid();
        p.rect_filled(r.shrink(3.), round, bg);
    } else if res.hovered() {
        p.rect_filled(r.shrink(3.), round, pal.hover);
    }
    let c = if on { pal.solid().1 } else { pal.ink };
    draw(p, icon, r.center(), 17., 2., c);
    res
}
pub fn toggle(ui: &mut Ui, pos: Pos2, on: &mut bool, name: &str, pal: Palette) -> bool {
    let g = galley(ui.painter(), name, 13.5, false, pal.ink, 460.);
    let r = Rect::from_min_size(pos - vec2(0., 14.), vec2(48. + g.size().x, 28.));
    let res = hit(ui, ("toggle", name), r, name);
    if res.clicked() {
        *on = !*on
    }
    res.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *on, name));
    let p = ui.painter();
    let body = Rect::from_min_size(pos - vec2(0., 11.), vec2(38., 22.));
    let t = ease(ui.ctx(), res.id.with("t"), *on, true, 0.16);
    let off = pal.faint.gamma_multiply(0.55);
    p.rect_filled(body, 11, off.lerp_to_gamma(pal.solid().0, t));
    let knob = pos2(body.left() + 11. + 16. * t, body.center().y);
    p.circle_filled(knob, 8., if *on { pal.solid().1 } else { Color32::WHITE });
    p.galley(pos + vec2(48., -g.size().y * 0.5), g, pal.ink);
    res.clicked()
}
/// One of several options with a caption. The words may start further right.
#[allow(clippy::too_many_arguments)]
pub fn choice(
    ui: &Ui,
    id: impl std::hash::Hash,
    r: Rect,
    label: Rect,
    on: bool,
    [name, note]: [&str; 2],
    note_color: Color32,
    pal: Palette,
) -> bool {
    let res = hit(ui, id, r, name);
    res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, name));
    let p = ui.painter();
    if on || res.hovered() {
        let c = if on { pal.raised() } else { pal.hover };
        p.rect_filled(r, 9, c);
    }
    let w = label.width() - 24.;
    let at = label.left_center() + vec2(14., -8.5);
    cropped(p, at, name, 14., w, true, pal.ink);
    cropped(p, at + vec2(0., 18.), note, 12., w, false, note_color);
    res.clicked()
}
/// A few words to choose one from. The chosen one lies on a chip that slides.
pub fn words<T: PartialEq + Copy>(
    ui: &Ui,
    id: &str,
    pos: Pos2,
    value: &mut T,
    items: &[(T, &str)],
    pal: Palette,
) -> f32 {
    let p = ui.painter();
    let bold = |s: &str| galley(p, s, 13., true, pal.ink, 400.).size().x + 22.;
    let widths: Vec<f32> = items.iter().map(|i| bold(i.1)).collect();
    let all = rect(pos.x, pos.y - 15., widths.iter().sum::<f32>() + 4., 30.);
    p.rect_filled(all, 9, pal.hover);
    let slot = p.add(Shape::Noop);
    let mut x = pos.x + 2.;
    for (i, ((v, name), w)) in items.iter().zip(&widths).enumerate() {
        let r = rect(x, all.top() + 2., *w, 26.);
        let res = hit(ui, (id, i), r, name);
        if res.clicked() {
            *value = *v
        }
        let on = v == value;
        res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *name));
        if on {
            let key = Id::new(("chip", id));
            let at = spring(ui.ctx(), key, x - pos.x, true, 520., 38.).0;
            let wide = spring(ui.ctx(), key.with("w"), *w, true, 520., 38.).0;
            let chip = rect(pos.x + at, r.top(), wide, 26.);
            p.set(slot, Shape::rect_filled(chip, 7, pal.raised()));
        }
        let c = if on || res.hovered() {
            pal.ink
        } else {
            pal.sub
        };
        centered(p, r.center(), name, 13., on, c);
        x += w;
    }
    all.right()
}
/// Label left, value right. Returns the next y.
pub fn row(p: &Painter, r: Rect, y: f32, k: &str, v: &str, pal: Palette) -> f32 {
    let w = right(p, pos2(r.right(), y + 14.), v, 13.5, false, pal.ink);
    let room = r.width() - w - 12.;
    cropped(p, pos2(r.left(), y + 14.), k, 13.5, room, false, pal.sub);
    y + 28.
}
/// How thick a cable for this speed is drawn. The same everywhere in the window.
pub fn gauge(s: Speed) -> f32 {
    match s {
        Speed::Unknown | Speed::Low | Speed::Full => 3.5,
        Speed::High => 6.,
        Speed::Super => 10.,
        Speed::Plus => 14.,
        Speed::Dual => 19.,
        Speed::Quad => 21.,
        Speed::Octo => 23.,
    }
}
fn shell(pal: Palette) -> (Color32, Color32, Color32) {
    if pal.dark {
        (
            Color32::from_white_alpha(26),
            Color32::from_white_alpha(120),
            Color32::from_white_alpha(46),
        )
    } else {
        (
            Color32::from_white_alpha(120),
            Color32::from_white_alpha(235),
            Color32::from_black_alpha(84),
        )
    }
}
/// A bent glass tube as wide as the device can go, filled as far as the link does.
pub fn tube(p: &Painter, path: &[Pos2], wide: f32, core: f32, c: Color32, pal: Palette) {
    let beside = |by: f32| -> Vec<Pos2> {
        (0..path.len())
            .map(|i| {
                let a = path[i.saturating_sub(1)];
                let b = path[(i + 1).min(path.len() - 1)];
                path[i] + (b - a).normalized().rot90() * by
            })
            .collect()
    };
    let line = |by, w: f32, c| p.add(Shape::line(beside(by), Stroke::new(w, c)));
    let (body, light, shade) = shell(pal);
    line(0., wide, body);
    if core > 0. {
        line(0., core, c);
        if core > 5. {
            line(core * -0.24, core * 0.2, Color32::from_white_alpha(90));
        }
    }
    line(wide * 0.5, 1., shade);
    line(wide * -0.5, 1., light);
}
/// A straight tube, filled from the left.
/// How full a drive is. From nine tenths on it stands out.
pub fn fullness(p: &Painter, r: Rect, [free, total]: [u64; 2], pal: Palette) {
    let part = total.saturating_sub(free) as f32 / total.max(1) as f32;
    let c = match part >= 0.9 {
        true => pal.warn,
        false => pal.ink.gamma_multiply(0.75),
    };
    vial(p, r, part, c, pal)
}
pub fn vial(p: &Painter, r: Rect, part: f32, c: Color32, pal: Palette) {
    let (body, light, shade) = shell(pal);
    let round = r.height() * 0.5;
    p.rect(
        r,
        round,
        body,
        Stroke::new(1.0_f32, shade),
        StrokeKind::Inside,
    );
    p.hline(
        r.left() + round..=r.right() - round,
        r.top() + 0.5,
        Stroke::new(1.0_f32, light),
    );
    if part > 0. {
        let inner = r.shrink(if r.height() > 8. { 2. } else { 1. });
        let h = inner.height();
        let w = (inner.width() * part.min(1.)).max(h);
        let fill = Rect::from_min_size(inner.min, vec2(w, h));
        p.rect_filled(fill, h * 0.5, c);
        if h > 5. {
            let shine = Rect::from_min_size(
                fill.min + vec2(h * 0.4, h * 0.18),
                vec2((w - h * 0.8).max(0.), h * 0.2),
            );
            p.rect_filled(shine, h * 0.1, Color32::from_white_alpha(90));
        }
    }
}
/// A cable that gets thicker with every standard. Filled up to the link, empty
/// up to what the device can do.
pub fn speed_cable(p: &Painter, r: Rect, speed: Speed, max: Speed, pal: Palette) {
    let w = r.width() / 5.;
    for (i, (label, step)) in steps(speed.max(max)).into_iter().enumerate() {
        let here = step == speed || speed == Speed::Low && i == 0;
        let on = here || step < speed;
        let c = pos2(r.left() + w * (i as f32 + 0.5), r.top() + 12.);
        let h = gauge(step) + 4.;
        let part = Rect::from_center_size(c, vec2(w - 3., h));
        if on || step <= max {
            let ink = if speed < max {
                ORANGE
            } else {
                pal.speed(speed)
            };
            vial(p, part, f32::from(u8::from(on)), ink, pal)
        } else {
            let mark = Rect::from_center_size(c, vec2(w - 3., 2.));
            p.rect_filled(mark, 1, pal.line);
        }
        let c = if here { pal.ink } else { pal.sub };
        text(
            p,
            pos2(part.left() + 1., r.top() + 34.),
            label,
            11.,
            here,
            c,
        );
    }
}
/// The five steps around a speed. Only Thunderbolt and USB4 go past 20 Gb/s.
fn steps(speed: Speed) -> [(&'static str, Speed); 5] {
    if speed > Speed::Dual {
        [
            ("5G", Speed::Super),
            ("10G", Speed::Plus),
            ("20G", Speed::Dual),
            ("40G", Speed::Quad),
            ("80G", Speed::Octo),
        ]
    } else {
        STEPS
    }
}
const STEPS: [(&str, Speed); 5] = [
    ("12M", Speed::Full),
    ("480M", Speed::High),
    ("5G", Speed::Super),
    ("10G", Speed::Plus),
    ("20G", Speed::Dual),
];
/// Five steps with the current one outlined.
pub fn speed_bar(p: &Painter, r: Rect, speed: Speed, max: Speed, pal: Palette) {
    let w = (r.width() + 3.) / 5.;
    for (i, (label, step)) in steps(speed.max(max)).into_iter().enumerate() {
        let bar = rect(r.left() + w * i as f32, r.top(), w - 3., 8.);
        let here = step == speed || speed == Speed::Low && i == 0;
        let on = here || step < speed;
        p.rect_filled(bar, 2, if on { pal.speed(speed) } else { pal.line });
        if !on && step <= max {
            // What the device could reach in a better socket.
            let c = pal.speed(max).gamma_multiply(0.75);
            p.rect_stroke(bar, 2, Stroke::new(1.2_f32, c), StrokeKind::Inside);
        }
        if here {
            let ring = |by: f32, w: f32, c| {
                let kind = StrokeKind::Outside;
                p.rect_stroke(bar.expand(by), 3, Stroke::new(w, c), kind);
            };
            ring(0., 2., pal.card);
            ring(2., 1.5, pal.ink);
        }
        let c = if here { pal.ink } else { pal.sub };
        text(p, pos2(bar.left(), r.top() + 19.), label, 10.5, here, c);
    }
}
/// A percentage. Arrow keys change it by 5.
pub fn slider(ui: &mut Ui, id: &str, r: Rect, value: &mut u8, name: &str, pal: Palette) {
    let track = r.with_max_x(r.right() - 52.);
    let res = ui.interact(track, Id::new(id), Sense::click_and_drag());
    let (from, to) = (track.left() + 15., track.right() - 15.);
    if let Some(m) = res.interact_pointer_pos() {
        *value = (((m.x - from) / (to - from)).clamp(0., 1.) * 100.).round() as u8;
    }
    if res.has_focus() {
        let filter = EventFilter {
            horizontal_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(res.id, filter));
        let by = |k| ui.input(|i| i.num_presses(k)) as i32 * 5;
        let now = i32::from(*value) + by(Key::ArrowRight) - by(Key::ArrowLeft);
        *value = now.clamp(0, 100) as u8;
    }
    let v = *value;
    res.widget_info(|| WidgetInfo::slider(true, v.into(), name));
    let p = ui.painter();
    let c = pos2(from + (to - from) * f32::from(v) / 100., r.center().y);
    let line = Rect::from_center_size(track.center(), vec2(track.width(), 6.));
    p.rect_filled(line, 3, pal.line);
    p.rect_filled(line.with_max_x(c.x), 3, pal.brand);
    let knob = Rect::from_center_size(c, vec2(30., 22.));
    let shade = Color32::from_black_alpha(46);
    p.rect_filled(knob.translate(vec2(0., 1.5)), 11, shade);
    p.rect_filled(knob, 11, Color32::WHITE);
    let ring = if res.has_focus() { pal.brand } else { shade };
    let ring = Stroke::new(1.2_f32, ring);
    p.rect_stroke(knob, 11, ring, StrokeKind::Inside);
    let at = pos2(r.right(), c.y);
    right(p, at, &format!("{v}%"), 13.5, true, pal.ink);
}
/// `id` is fixed, so the field keeps its focus when the page around it changes.
pub fn field(
    ui: &mut Ui,
    id: &str,
    r: Rect,
    value: &mut String,
    hint: &str,
    pal: Palette,
) -> Response {
    let res = ui.put(
        r,
        TextEdit::singleline(value)
            .id(Id::new(id))
            .frame(false)
            .char_limit(64)
            .vertical_align(Align::Center)
            .desired_width(r.width())
            .hint_text(RichText::new(hint).color(pal.faint)),
    );
    let c = if res.has_focus() {
        pal.brand
    } else {
        pal.faint
    };
    ui.painter()
        .hline(r.x_range(), r.bottom(), Stroke::new(1.3_f32, c));
    res
}
/// A clipped child area that scrolls vertically. `draw` returns its height.
pub fn scroll(ui: &mut Ui, id: &str, r: Rect, draw: impl FnOnce(&mut Ui, Rect) -> f32) {
    // The bar runs beside the content, not over it.
    let wide = Rect::from_min_max(r.min, r.max + vec2(14., 0.));
    // Content may pass under the toolbar, the bar may not.
    let bar = wide.with_min_y(wide.top().max(84.));
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(wide));
    child.set_clip_rect(r.expand2(vec2(48., 0.)).intersect(ui.clip_rect()));
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .scroll_bar_rect(bar)
        .show(&mut child, |ui| {
            let origin = ui.max_rect().min;
            let area = Rect::from_min_size(origin, vec2(r.width(), r.height()));
            let h = draw(ui, area);
            ui.allocate_rect(
                Rect::from_min_size(origin, vec2(r.width() - 12., h)),
                Sense::hover(),
            );
        });
}
