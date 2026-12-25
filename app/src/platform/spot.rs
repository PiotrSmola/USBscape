//! Where a panel or a notification belongs on the screen.
#[cfg(windows)]
pub use windows_sys::Win32::Foundation::RECT;
/// In pixels, or in points where the system counts in them.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::upper_case_acronyms)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
/// Screen rectangle of the panel or toast, and what part of it is visible.
pub struct Spot {
    pub window: RECT,
    pub pane: RECT,
    pub neck: Option<RECT>,
    pub scale: f32,
}
pub fn grow(r: RECT, by: i32) -> RECT {
    RECT {
        left: r.left - by,
        top: r.top - by,
        right: r.right + by,
        bottom: r.bottom + by,
    }
}
pub fn both(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}
pub fn cut(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    }
}
/// Next to the tray icon, inside the work area. `size` is in points.
pub fn layout(
    icon: RECT,
    screen: RECT,
    work: RECT,
    scale: f32,
    size: [f32; 2],
    panel: bool,
) -> Spot {
    let px = |v: f32| (v * scale).round() as i32;
    let gap = px(12.);
    let w = px(size[0]).min(work.right - work.left - 2 * gap);
    let h = px(size[1]).min(work.bottom - work.top - 2 * gap);
    let (cx, cy) = ((icon.left + icon.right) / 2, (icon.top + icon.bottom) / 2);
    let left = (cx - w * 3 / 4)
        .min(work.right - gap - w)
        .max(work.left + gap);
    let top = (cy - h / 2).min(work.bottom - gap - h).max(work.top + gap);
    let pane = RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    };
    // With the icon in the overflow window or a side taskbar there is no neck.
    let above = cy < work.top || cy >= work.bottom;
    let inside = cx > left + px(50.) && cx < left + w - px(50.);
    let neck = (panel && above && inside).then(|| {
        let half = (icon.right - icon.left) / 2 + px(14.);
        let column = RECT {
            left: cx - half,
            right: cx + half,
            ..grow(icon, px(10.))
        };
        cut(
            both(
                column,
                RECT {
                    left: cx,
                    top: cy,
                    right: cx,
                    bottom: pane.top.max(cy),
                },
            ),
            screen,
        )
    });
    let shadow = cut(grow(pane, px(24.)), work);
    let window = neck.map_or(shadow, |n| both(shadow, n));
    Spot {
        window,
        pane,
        neck,
        scale,
    }
}
impl Spot {
    /// The window as the rest of the program sees it. `icon` is what the panel
    /// grows from.
    pub fn place(&self, icon: RECT, behind: Option<crate::glass::Shot>) -> crate::Place {
        let w = self.window;
        let points = |r: RECT| {
            let v = |v: i32, from: i32| (v - from) as f32 / self.scale;
            egui::Rect::from_min_max(
                egui::pos2(v(r.left, w.left), v(r.top, w.top)),
                egui::pos2(v(r.right, w.left), v(r.bottom, w.top)),
            )
        };
        crate::Place {
            size: points(w).size(),
            pane: points(self.pane),
            icon: self.neck.map(|_| points(icon)),
            corner: Some(egui::vec2(w.left as f32, w.top as f32)),
            scale: self.scale,
            behind,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    #[test]
    fn panel_stays_on_screen_and_grows_from_the_icon() {
        let screen = r(0, 0, 1920, 1080);
        // Taskbar at the bottom, icon near the clock.
        let icon = r(1700, 1036, 1724, 1076);
        let s = layout(icon, screen, r(0, 0, 1920, 1032), 1., [720., 596.], true);
        assert_eq!((s.pane.right, s.pane.bottom), (1892, 1020));
        let n = s.neck.unwrap();
        assert!(n.left < 1700 && n.right > 1724 && n.bottom == 1080);
        assert!(s.window.bottom == 1080 && s.window.right <= 1920);
        // Icon in the overflow window, above the taskbar.
        let s = layout(
            r(1700, 900, 1724, 940),
            screen,
            r(0, 0, 1920, 1032),
            1.,
            [720., 596.],
            true,
        );
        assert!(s.neck.is_none());
        // A small screen at 150%.
        let small = r(0, 0, 1366, 768);
        let work = r(0, 0, 1366, 708);
        let s = layout(
            r(1200, 710, 1236, 766),
            small,
            work,
            1.5,
            [720., 596.],
            true,
        );
        assert!(s.pane.top >= 0 && s.pane.bottom <= 708 && s.pane.left >= 0);
    }
    #[test]
    fn panel_hangs_from_a_menu_bar() {
        let screen = r(0, 0, 1512, 982);
        let work = r(0, 37, 1512, 982);
        let s = layout(r(1200, 0, 1230, 37), screen, work, 1., [720., 596.], true);
        assert_eq!((s.pane.top, s.pane.right), (49, 1395));
        let n = s.neck.unwrap();
        assert_eq!((n.top, n.bottom), (0, 49));
        assert_eq!(s.window.top, 0);
    }
}
