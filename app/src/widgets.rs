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
/// Radio row with a caption and a divider, as in the test options.
pub fn choice(
    ui: &Ui,
    id: impl std::hash::Hash,
    r: Rect,
    on: bool,
    [name, note]: [&str; 2],
    note_color: Color32,
    pal: Palette,
) -> bool {
    let res = hit(ui, id, r, name);
    res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, name));
    let p = ui.painter();
    if res.hovered() && !on {
        p.rect_filled(r.expand2(vec2(8., 0.)), 8, pal.hover);
    }
    let c = pos2(r.left() + 8., r.top() + 18.);
    if on {
        p.circle(
            c,
            5.2,
            Color32::TRANSPARENT,
            Stroke::new(5.6_f32, pal.solid().0),
        );
        p.circle_filled(c, 2.9, pal.solid().1);
    } else {
        p.circle_stroke(c, 7.3, Stroke::new(1.2_f32, pal.faint));
    }
    let w = r.width() - 30.;
    cropped(
        p,
        pos2(r.left() + 28., r.top() + 18.),
        name,
        14.,
        w,
        true,
        pal.ink,
    );
    cropped(
        p,
        pos2(r.left() + 28., r.top() + 35.),
        note,
        12.,
        w,
        false,
        note_color,
    );
    p.hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, pal.line));
    res.clicked()
}
/// Words with an underline under the chosen one: "Simple / Expert".
pub fn words<T: PartialEq + Copy>(
    ui: &Ui,
    id: &str,
    pos: Pos2,
    value: &mut T,
    items: &[(T, &str)],
    pal: Palette,
) -> f32 {
    let mut x = pos.x;
    let p = ui.painter();
    for (i, (v, name)) in items.iter().enumerate() {
        let on = v == value;
        let g = galley(p, name, 13., on, if on { pal.ink } else { pal.sub }, 400.);
        let r = Rect::from_min_size(pos2(x, pos.y - g.size().y * 0.5), g.size());
        let res = hit(ui, (id, i), r.expand2(vec2(5., 8.)), name);
        res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *name));
        if res.clicked() {
            *value = *v
        }
        if on || res.hovered() {
            let c = if on { pal.ink } else { pal.faint };
            p.hline(r.x_range(), r.bottom() + 3., Stroke::new(2.0_f32, c));
        }
        p.galley(r.min, g, pal.ink);
        x = r.right() + 8.;
        if i + 1 < items.len() {
            x += text(p, pos2(x, pos.y), "/", 13., false, pal.faint) + 8.;
        }
    }
    x
}
/// Label left, value right, hairline below. Returns the next y.
pub fn row(p: &Painter, r: Rect, y: f32, k: &str, v: &str, last: bool, pal: Palette) -> f32 {
    let w = right(p, pos2(r.right(), y + 17.), v, 13.5, false, pal.ink);
    cropped(
        p,
        pos2(r.left(), y + 17.),
        k,
        13.5,
        r.width() - w - 12.,
        false,
        pal.sub,
    );
    if !last {
        p.hline(r.x_range(), y + 34.5, Stroke::new(1.0_f32, pal.line));
    }
    y + 35.
}
/// Five steps from 12 Mb/s to 20 Gb/s with the current one outlined.
pub fn speed_bar(p: &Painter, r: Rect, speed: Speed, max: Speed, pal: Palette) {
    let steps = [
        ("12M", Speed::Full),
        ("480M", Speed::High),
        ("5G", Speed::Super),
        ("10G", Speed::Plus),
        ("20G", Speed::Dual),
    ];
    let w = (r.width() + 3.) / 5.;
    for (i, (label, step)) in steps.into_iter().enumerate() {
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
/// A text field that is only a line until it is used.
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
