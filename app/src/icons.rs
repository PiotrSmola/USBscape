//! Line icons on a 24 unit grid.
use egui::*;
use usb_core::Kind;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Logo,
    Search,
    Close,
    Minimize,
    Maximize,
    Expand,
    Pin,
    Gear,
    Shield,
    Plus,
    Minus,
    Fit,
    Lens,
    Filter,
    Refresh,
    Advice,
    Image,
    Table,
    Trash,
    /// A drive in a case of its own, as opposed to a stick.
    Disk,
    Device(Kind),
}
enum Part {
    Line(&'static [(f32, f32)]),
    Ring(f32, f32, f32),
    Dot(f32, f32, f32),
    Box(f32, f32, f32, f32, f32),
}
use Part::*;
fn parts(icon: Icon) -> &'static [Part] {
    match icon {
        Icon::Logo => &[
            Ring(5., 12., 2.5),
            Ring(19., 5., 2.5),
            Ring(19., 12., 2.5),
            Ring(19., 19., 2.5),
            Line(&[(7.5, 12.), (16.5, 12.)]),
            Line(&[
                (12., 12.),
                (12.3, 9.2),
                (13.2, 6.8),
                (14.6, 5.4),
                (16.5, 5.),
            ]),
            Line(&[
                (12., 12.),
                (12.3, 14.8),
                (13.2, 17.2),
                (14.6, 18.6),
                (16.5, 19.),
            ]),
        ],
        Icon::Search => &[Ring(11., 11., 7.), Line(&[(20., 20.), (16., 16.)])],
        Icon::Close => &[Line(&[(6., 6.), (18., 18.)]), Line(&[(18., 6.), (6., 18.)])],
        Icon::Minimize | Icon::Minus => &[Line(&[(5., 12.), (19., 12.)])],
        Icon::Maximize => &[Box(5., 5., 14., 14., 2.5)],
        Icon::Plus => &[
            Line(&[(5., 12.), (19., 12.)]),
            Line(&[(12., 5.), (12., 19.)]),
        ],
        Icon::Expand => &[
            Line(&[(14., 4.), (20., 4.), (20., 10.)]),
            Line(&[(10., 20.), (4., 20.), (4., 14.)]),
            Line(&[(20., 4.), (13., 11.)]),
            Line(&[(4., 20.), (11., 13.)]),
        ],
        Icon::Pin => &[
            Line(&[
                (8., 4.),
                (16., 4.),
                (15., 10.),
                (18., 14.),
                (6., 14.),
                (9., 10.),
                (8., 4.),
            ]),
            Line(&[(12., 14.), (12., 21.)]),
        ],
        Icon::Gear => &[
            Ring(12., 12., 3.2),
            Line(&[(12., 3.), (12., 5.5)]),
            Line(&[(12., 18.5), (12., 21.)]),
            Line(&[(3., 12.), (5.5, 12.)]),
            Line(&[(18.5, 12.), (21., 12.)]),
            Line(&[(5.6, 5.6), (7.4, 7.4)]),
            Line(&[(16.6, 16.6), (18.4, 18.4)]),
            Line(&[(5.6, 18.4), (7.4, 16.6)]),
            Line(&[(16.6, 7.4), (18.4, 5.6)]),
        ],
        Icon::Shield => &[
            Line(&[
                (12., 3.),
                (19., 5.8),
                (19., 11.5),
                (17.5, 16.),
                (12., 21.),
                (6.5, 16.),
                (5., 11.5),
                (5., 5.8),
                (12., 3.),
            ]),
            Line(&[(9., 12.), (11.2, 14.2), (15., 10.)]),
        ],
        Icon::Fit => &[
            Line(&[(4., 9.), (4., 4.), (9., 4.)]),
            Line(&[(15., 4.), (20., 4.), (20., 9.)]),
            Line(&[(20., 15.), (20., 20.), (15., 20.)]),
            Line(&[(9., 20.), (4., 20.), (4., 15.)]),
        ],
        Icon::Lens => &[
            Ring(10.5, 10.5, 6.5),
            Line(&[(20., 20.), (15.4, 15.4)]),
            Line(&[(7.7, 10.5), (13.3, 10.5)]),
            Line(&[(10.5, 7.7), (10.5, 13.3)]),
        ],
        Icon::Filter => &[
            Line(&[(4., 7.), (20., 7.)]),
            Line(&[(7., 12.), (17., 12.)]),
            Line(&[(10., 17.), (14., 17.)]),
        ],
        Icon::Refresh => &[
            Line(&[
                (19., 12.),
                (18.1, 15.5),
                (15.5, 18.1),
                (12., 19.),
                (8.5, 18.1),
                (5.9, 15.5),
                (5., 12.),
                (5.9, 8.5),
                (8.5, 5.9),
                (12., 5.),
                (15.8, 6.2),
                (18.4, 9.),
            ]),
            Line(&[(18.8, 4.6), (18.6, 9.2), (14., 9.)]),
        ],
        Icon::Advice => &[
            Line(&[(4., 8.), (17., 8.)]),
            Line(&[(13.5, 4.5), (17., 8.), (13.5, 11.5)]),
            Line(&[(20., 16.), (7., 16.)]),
            Line(&[(10.5, 12.5), (7., 16.), (10.5, 19.5)]),
        ],
        Icon::Image => &[
            Box(4., 5., 16., 14., 2.5),
            Ring(9., 10., 1.5),
            Line(&[(5., 17.), (11., 12.5), (14., 15.), (16.5, 13.), (20., 16.)]),
        ],
        Icon::Table => &[
            Box(4., 5., 16., 14., 2.5),
            Line(&[(4., 10.), (20., 10.)]),
            Line(&[(4., 14.5), (20., 14.5)]),
            Line(&[(10., 10.), (10., 19.)]),
        ],
        Icon::Disk => &[
            Box(4., 5., 16., 14., 3.),
            Line(&[(4., 14.), (20., 14.)]),
            Dot(16.5, 16.5, 0.9),
        ],
        Icon::Trash => &[
            Line(&[(4., 7.), (20., 7.)]),
            Line(&[(9., 7.), (9., 4.), (15., 4.), (15., 7.)]),
            Line(&[(6., 7.), (7., 20.), (17., 20.), (18., 7.)]),
        ],
        Icon::Device(kind) => match kind {
            Kind::Mouse => &[Box(7., 3., 10., 18., 5.), Line(&[(12., 7.), (12., 10.5)])],
            Kind::Keyboard => &[
                Box(3., 6., 18., 12., 2.5),
                Dot(7., 10., 0.9),
                Dot(10.3, 10., 0.9),
                Dot(13.7, 10., 0.9),
                Dot(17., 10., 0.9),
                Line(&[(8., 14.2), (16., 14.2)]),
            ],
            Kind::Storage => &[
                Box(7., 9., 10., 12., 2.2),
                Line(&[(9., 9.), (9., 3.), (15., 3.), (15., 9.)]),
                Dot(11., 6., 0.8),
                Dot(13.2, 6., 0.8),
            ],
            Kind::Hub => &[
                Ring(12., 5., 2.2),
                Ring(5., 18.5, 2.2),
                Ring(12., 18.5, 2.2),
                Ring(19., 18.5, 2.2),
                Line(&[(12., 7.2), (12., 16.3)]),
                Line(&[(5., 16.3), (5., 12.), (19., 12.), (19., 16.3)]),
            ],
            Kind::Camera => &[
                Ring(12., 10., 7.),
                Ring(12., 10., 2.6),
                Line(&[(8., 21.), (16., 21.)]),
                Line(&[(12., 17.), (12., 21.)]),
            ],
            Kind::Audio => &[
                Line(&[
                    (4., 15.),
                    (4., 12.),
                    (6.3, 6.6),
                    (12., 4.),
                    (17.7, 6.6),
                    (20., 12.),
                    (20., 15.),
                ]),
                Box(3., 14., 4.5, 6.5, 1.8),
                Box(16.5, 14., 4.5, 6.5, 1.8),
            ],
            Kind::Network => &[
                Box(4., 4., 16., 16., 3.),
                Line(&[
                    (8., 16.),
                    (8., 10.),
                    (10.5, 10.),
                    (10.5, 8.),
                    (13.5, 8.),
                    (13.5, 10.),
                    (16., 10.),
                    (16., 16.),
                ]),
            ],
            Kind::Bluetooth => &[Line(&[
                (7., 7.5),
                (16.5, 16.5),
                (12., 21.),
                (12., 3.),
                (16.5, 7.5),
                (7., 16.5),
            ])],
            Kind::Serial => &[
                Box(6.5, 6.5, 11., 11., 2.),
                Line(&[(10., 3.), (10., 6.5)]),
                Line(&[(14., 3.), (14., 6.5)]),
                Line(&[(10., 17.5), (10., 21.)]),
                Line(&[(14., 17.5), (14., 21.)]),
                Line(&[(3., 10.), (6.5, 10.)]),
                Line(&[(3., 14.), (6.5, 14.)]),
                Line(&[(17.5, 10.), (21., 10.)]),
                Line(&[(17.5, 14.), (21., 14.)]),
            ],
            Kind::Phone => &[
                Box(6.5, 2.5, 11., 19., 2.8),
                Line(&[(10.5, 18.), (13.5, 18.)]),
            ],
            Kind::Printer => &[
                Line(&[(7., 9.), (7., 3.5), (17., 3.5), (17., 9.)]),
                Line(&[
                    (7., 17.),
                    (4., 17.),
                    (4., 9.),
                    (20., 9.),
                    (20., 17.),
                    (17., 17.),
                ]),
                Box(7., 14., 10., 6.5, 1.),
            ],
            Kind::Gamepad => &[
                Box(2.5, 7., 19., 11., 5.),
                Line(&[(6., 12.5), (10., 12.5)]),
                Line(&[(8., 10.5), (8., 14.5)]),
                Dot(15., 13.8, 1.1),
                Dot(17.6, 11.2, 1.1),
            ],
            Kind::Other => &[
                Line(&[(8., 3.), (8., 8.)]),
                Line(&[(16., 3.), (16., 8.)]),
                Line(&[
                    (5., 8.),
                    (19., 8.),
                    (19., 12.),
                    (17., 16.),
                    (12., 17.5),
                    (7., 16.),
                    (5., 12.),
                    (5., 8.),
                ]),
                Line(&[(12., 17.5), (12., 21.)]),
            ],
        },
    }
}
pub fn draw(p: &Painter, icon: Icon, center: Pos2, size: f32, weight: f32, c: Color32) {
    let k = size / 24.;
    let at = |x: f32, y: f32| center + vec2(x - 12., y - 12.) * k;
    let stroke = Stroke::new(weight * k, c);
    for part in parts(icon) {
        match *part {
            Line(points) => {
                let points: Vec<_> = points.iter().map(|v| at(v.0, v.1)).collect();
                for end in [points[0], points[points.len() - 1]] {
                    p.circle_filled(end, weight * k * 0.5, c);
                }
                p.add(Shape::line(points, stroke));
            }
            Ring(x, y, r) => {
                p.circle_stroke(at(x, y), r * k, stroke);
            }
            Dot(x, y, r) => {
                p.circle_filled(at(x, y), r * k, c);
            }
            Box(x, y, w, h, r) => {
                let area = Rect::from_min_size(at(x, y), vec2(w, h) * k);
                let radius = (r * k).round() as u8;
                p.rect_stroke(area, radius, stroke, StrokeKind::Middle);
            }
        }
    }
}
/// A USB socket seen from the front.
pub fn socket(p: &Painter, r: Rect, c: Color32, fill: Color32, type_c: bool, busy: bool) {
    let radius = if type_c {
        r.height() * 0.5
    } else {
        r.height() * 0.17
    };
    let width = r.height() * 0.105;
    p.rect(r, radius, fill, Stroke::new(width, c), StrokeKind::Inside);
    if busy {
        let tongue = if type_c {
            Rect::from_center_size(r.center(), r.size() * vec2(0.46, 0.16))
        } else {
            Rect::from_min_size(
                r.min + r.size() * vec2(0.15, 0.24),
                r.size() * vec2(0.7, 0.28),
            )
        };
        p.rect_filled(tongue, tongue.height() * 0.3, c);
    }
}
/// The same socket with nothing in it.
pub fn empty_socket(p: &Painter, r: Rect, c: Color32, fill: Color32) {
    p.rect_filled(r, r.height() * 0.17, fill);
    let k = r.height();
    let [a, b] = [r.left_top(), r.right_bottom()];
    let edge = [a, r.right_top(), b, r.left_bottom(), a];
    let stroke = Stroke::new(k * 0.08, c);
    p.extend(Shape::dashed_line(&edge, stroke, k * 0.2, k * 0.17));
}

pub fn of(d: &usb_core::Device) -> Icon {
    // USB Attached SCSI or a size that sticks rarely have.
    let uas = d.id.codes.contains(&[8, 6, 0x62]);
    let large = d.id.volumes.iter().any(|v| v.total > 256_000_000_000);
    match d.kind() {
        Kind::Storage if uas || large => Icon::Disk,
        k => Icon::Device(k),
    }
}
