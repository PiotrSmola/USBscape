//! Pictures of devices and sockets. They were rendered with Blender, see
//! `art/render.py`. Each is scaled down once for the size it is shown at.
use crate::{icons, theme::*};
use egui::{load::SizedTexture, *};
use std::collections::HashMap;
use usb_core::{Device, Kind};

macro_rules! art {
    ($($name:literal)*) => {
        fn file(name: &str) -> &'static [u8] {
            match name {
                $($name => include_bytes!(concat!("../assets/art/", $name, ".webp")),)*
                _ => include_bytes!("../assets/art/other.webp"),
            }
        }
        #[cfg(test)]
        const ALL: &[&str] = &[$($name),*];
    };
}
art!("storage" "disk" "mouse" "keyboard" "gamepad" "video" "audio" "microphone" "network" "bluetooth"
    "serial" "hub" "phone" "printer" "wifi" "soundcard" "speaker" "instrument" "capture" "scanner"
    "tablet" "display" "key" "lights" "reader" "card" "port-sd" "port-sd-plug" "port-a" "port-a3" "port-a-plug" "port-c"
    "port-c3" "port-c-plug");

type Cache = HashMap<(&'static str, u32, bool), Option<TextureHandle>>;

fn decode(name: &str, width: u32, lift: bool) -> Option<ColorImage> {
    let image = image::load_from_memory(file(name)).ok()?.to_rgba8();
    let height = (width * image.height()).div_ceil(image.width());
    // Scale with colours multiplied by alpha, or edges would get a dark fringe.
    let mut image = image;
    for p in image.pixels_mut() {
        let a = u16::from(p[3]);
        for i in 0..3 {
            if lift {
                // Black plastic would vanish on a dark background.
                p[i] = ((f32::from(p[i]) / 255.).powf(0.7) * 255.) as u8
            }
            p[i] = (u16::from(p[i]) * a / 255) as u8
        }
    }
    let kind = image::imageops::FilterType::Triangle;
    let small = image::imageops::resize(&image, width, height, kind);
    let size = [width as usize, height as usize];
    Some(ColorImage::from_rgba_premultiplied(size, &small))
}
/// Draws a picture around a centre. Its height follows from the width.
fn put(p: &Painter, name: &'static str, c: Pos2, width: f32, tint: Color32) {
    let need = width * p.ctx().pixels_per_point();
    // Few sizes, so that zooming does not make a picture for every step.
    let sizes = [32, 48, 64, 96, 144, 216, 324];
    let size = sizes.into_iter().find(|s| *s as f32 >= need * 0.98);
    let lift = p.ctx().style().visuals.dark_mode && !name.starts_with("port");
    let key = (name, size.unwrap_or(420), lift);
    let id = Id::new("art");
    let ready = p
        .ctx()
        .data(|d| d.get_temp::<Cache>(id).and_then(|c| c.get(&key).cloned()));
    let texture = ready.unwrap_or_else(|| {
        let made = decode(name, key.1, lift).map(|image| {
            let label = format!("{name} {} {lift}", key.1);
            p.ctx().load_texture(label, image, TextureOptions::LINEAR)
        });
        p.ctx().data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<Cache>(id);
            cache.insert(key, made.clone());
        });
        // Glass that lies over it can only show it from the next frame on.
        crate::glass::stale(p.ctx());
        p.ctx().request_repaint();
        made
    });
    let Some(texture) = texture else { return };
    let size = texture.size_vec2();
    let r = Rect::from_center_size(c, vec2(width, width * size.y / size.x));
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    p.image(SizedTexture::from_handle(&texture).id, r, whole, tint);
}
/// Forget all pictures, for a context that moves to another renderer.
#[cfg(test)]
pub fn forget(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Cache>(Id::new("art")));
}
/// A device as an object.
pub fn device(p: &Painter, d: &Device, c: Pos2, width: f32) {
    if icons::of(d) == icons::Icon::Disk {
        put(p, "disk", c, width, Color32::WHITE)
    } else {
        kind(p, d.kind(), c, width)
    }
}
/// The usual look of such a device.
pub fn kind(p: &Painter, kind: Kind, c: Pos2, width: f32) {
    let name = match kind {
        Kind::Storage => "storage",
        Kind::Hub => "hub",
        Kind::Mouse => "mouse",
        Kind::Keyboard => "keyboard",
        Kind::Gamepad => "gamepad",
        Kind::Camera => "video",
        Kind::Capture => "capture",
        Kind::Speaker => "speaker",
        Kind::SoundCard => "soundcard",
        Kind::Instrument => "instrument",
        Kind::Wifi => "wifi",
        Kind::Scanner => "scanner",
        Kind::Tablet => "tablet",
        Kind::Display => "display",
        Kind::Key => "key",
        Kind::Lights => "lights",
        Kind::Reader => "reader",
        Kind::Card => "card",
        Kind::Audio => "audio",
        Kind::Microphone => "microphone",
        Kind::Network => "network",
        Kind::Bluetooth => "bluetooth",
        Kind::Serial => "serial",
        Kind::Phone => "phone",
        Kind::Printer => "printer",
        Kind::Other => "other",
    };
    // Tall things would look bigger than long ones of the same width.
    let tall = matches!(
        name,
        "audio"
            | "microphone"
            | "phone"
            | "gamepad"
            | "bluetooth"
            | "video"
            | "speaker"
            | "lights"
            | "scanner"
            | "card"
            | "reader"
            | "wifi"
    );
    let width = width * if tall { 0.82 } else { 1. };
    put(p, name, c, width, Color32::WHITE);
}
/// Some drive that is not here.
pub fn stick(p: &Painter, c: Pos2, width: f32) {
    put(p, "storage", c, width, Color32::from_white_alpha(150));
}
/// What is in a socket.
#[derive(Clone, Copy, PartialEq)]
pub enum Plugged {
    /// Free. True for the coloured tongue of a USB 3 socket.
    Nothing(bool),
    /// A plug, in the colour of its speed.
    Plug(Color32),
}
/// The shape of a socket.
#[derive(Clone, Copy, PartialEq)]
pub enum Form {
    A,
    C,
    /// For memory cards.
    Slot,
}
/// A socket from the front, in the middle of `r`.
pub fn socket(p: &Painter, r: Rect, plugged: Plugged, form: Form, pal: Palette) {
    // All keep their real size next to each other as far as it is legible.
    let (w, h, round) = match form {
        Form::A => (1., 5.96 / 13.34, 0.06),
        Form::C => (0.86, 3.42 / 9.2, 0.5),
        Form::Slot => (1.12, 4.7 / 26.4, 0.2),
    };
    let w = r.width() * w;
    let h = w * h;
    if !pal.dark {
        // Polished steel is bright. On a bright background it needs an edge.
        let edge = Rect::from_center_size(r.center(), vec2(w * 0.955, h * 0.97));
        let round = h * round;
        let line = Stroke::new((h * 0.05).max(0.8), Color32::from_black_alpha(120));
        p.rect_stroke(edge, round, line, StrokeKind::Outside);
    }
    let name = match (form, plugged) {
        (Form::A, Plugged::Nothing(true)) => "port-a3",
        (Form::A, _) => "port-a",
        (Form::C, Plugged::Nothing(true)) => "port-c3",
        (Form::C, _) => "port-c",
        (Form::Slot, _) => "port-sd",
    };
    put(p, name, r.center(), w, Color32::WHITE);
    if let Plugged::Plug(c) = plugged {
        let name = match form {
            Form::A => "port-a-plug",
            Form::C => "port-c-plug",
            Form::Slot => "port-sd-plug",
        };
        put(p, name, r.center(), w, c);
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn every_picture_can_be_read() {
        for name in super::ALL {
            let i = super::decode(name, 96, false).unwrap();
            assert_eq!(i.size[0], 96, "{name}");
            assert!(i.pixels.iter().any(|p| p.a() > 200), "{name}");
        }
    }
}
