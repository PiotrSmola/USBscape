//! Settings: a label on the left, words to choose from on the right.
use crate::{art::*, theme::*, widgets::*, *};
use egui::*;

impl App {
    /// What the desktop behind the window costs.
    pub fn clarity_note(&self, p: &Painter, at: Pos2, w: f32) -> f32 {
        if !cfg!(any(windows, test)) {
            return 0.;
        }
        let s = self.lang.t(
            "Above 0% the desktop shines through, and recordings and screen sharing do not show the window. Print Screen does.",
            "Powyżej 0% przez okno widać pulpit, ale nagrania i udostępniany ekran go nie pokażą. Print Screen działa.",
        );
        para(p, at, s, 12.5, false, w, self.pal.sub)
    }
    pub fn settings_view(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let pane = history::page(r, 1000.);
        self.sheet(ui, pane);
        scroll(ui, "settings", pane.shrink2(vec2(36., 2.)), |ui, r| {
            let p = ui.painter().clone();
            let mut y = r.top() + 20.;
            // Groups on the left, their settings on the right.
            let first = r.width() * 0.24;
            let second = first + if r.width() > 860. { 190. } else { 150. };
            let x = r.left() + second;
            let group = |y: &mut f32, name: &str| {
                text(&p, pos2(r.left(), *y + 23.), name, 19., true, pal.ink);
            };
            let line = |y: &mut f32, name: &str| {
                let at = pos2(r.left() + first, *y + 23.);
                cropped(&p, at, name, 13.5, second - first - 12., false, pal.sub);
                *y += 46.;
                pos2(x, *y - 23.)
            };
            group(&mut y, l.t("Look", "Wygląd"));
            let at = line(&mut y, "Język / Language");
            let items = [(true, "Polski"), (false, "English")];
            words(ui, "lang", at, &mut self.settings.polish, &items, pal);
            let at = line(&mut y, l.t("Theme", "Motyw"));
            let mut theme = match self.settings.theme {
                storage::Theme::System => 0,
                storage::Theme::Light => 1,
                storage::Theme::Dark => 2,
            };
            let items = [
                (0, l.t("Like the system", "Jak w systemie")),
                (1, l.t("Light", "Jasny")),
                (2, l.t("Dark", "Ciemny")),
            ];
            words(ui, "theme", at, &mut theme, &items, pal);
            self.settings.theme = [
                storage::Theme::System,
                storage::Theme::Light,
                storage::Theme::Dark,
            ][theme]
                .clone();
            let at = line(&mut y, l.t("Glass", "Szkło"));
            let all = [Quality::Auto, Quality::Glass, Quality::Matte, Quality::Flat];
            let mut q = all
                .iter()
                .position(|q| *q == self.settings.quality)
                .unwrap_or(0);
            let items = [
                (0, l.t("Automatic", "Automatycznie")),
                (1, l.t("Full", "Pełne")),
                (2, l.t("Frosted", "Matowe")),
                (3, l.t("Off", "Wyłączone")),
            ];
            words(ui, "quality", at, &mut q, &items, pal);
            self.settings.quality = all[q].clone();
            if q == 0 {
                let now = match self.finish() {
                    Finish::Glass => l.t("now: full", "teraz: pełne"),
                    Finish::Matte => l.t("now: frosted", "teraz: matowe"),
                    Finish::Flat => l.t("now: off", "teraz: wyłączone"),
                };
                right(&p, pos2(r.right() - 4., at.y), now, 12., false, pal.sub);
            }
            let at = line(&mut y, l.t("Transparency", "Przezroczystość"));
            let area = rect(at.x, at.y - 14., (r.right() - at.x).min(330.), 28.);
            slider(
                ui,
                "clarity",
                area,
                &mut self.settings.clarity,
                l.t("Transparency", "Przezroczystość"),
                pal,
            );
            y += self.clarity_note(&p, pos2(at.x, at.y + 18.), r.right() - at.x) + 2.;
            let at = line(&mut y, l.t("Map", "Mapa"));
            let names = [
                (false, l.t("Simple", "Prosta")),
                (true, l.t("Everything", "Ze szczegółami")),
            ];
            let before = self.settings.expert;
            words(ui, "mode", at, &mut self.settings.expert, &names, pal);
            if before != self.settings.expert {
                self.map.fit = true;
                self.technical = self.settings.expert;
            }
            let at = line(&mut y, l.t("Motion", "Ruch"));
            let s = l.t("Animate changes on the map", "Animuj zmiany na mapie");
            toggle(ui, at, &mut self.settings.motion, s, pal);
            if self.tray || self.demo {
                y += 26.;
                group(&mut y, l.t("Background", "Praca w tle"));
                let at = line(&mut y, l.t("Behaviour", "Zachowanie"));
                toggle(ui, at, &mut self.settings.autostart, l.starts(), pal);
                y += 34.;
                let at = pos2(x, at.y + 34.);
                let s = l.t(
                    "Tell me when a device is slow or fails",
                    "Powiadamiaj, gdy urządzenie działa wolno lub nie działa",
                );
                toggle(ui, at, &mut self.settings.notifications, s, pal);
                y += 34.;
                let at = pos2(x, at.y + 34.);
                let s = l.t(
                    "Offer a test when I plug in a drive",
                    "Proponuj test po wpięciu nośnika",
                );
                toggle(ui, at, &mut self.settings.prompt, s, pal);
                // Other systems let people give shortcuts to any program.
                if cfg!(any(windows, test)) {
                    let at = line(&mut y, l.t("Shortcut", "Skrót panelu"));
                    let w = text(&p, at, "Win + Shift +", 13.5, false, pal.ink);
                    let area = rect(at.x + w + 10., at.y - 15., 26., 28.);
                    let mut key = self.settings.hotkey.clone();
                    field(ui, "shortcut", area, &mut key, "U", pal);
                    self.settings.hotkey = one_letter(&key, &self.settings.hotkey);
                }
            }
            y += 26.;
            group(&mut y, l.t("Computer", "Komputer"));
            let at = line(&mut y, l.t("Ports on the case", "Porty na obudowie"));
            let s = l.t("Show the layout", "Pokaż rozmieszczenie");
            toggle(ui, at, &mut self.case, s, pal);
            if self.case {
                y = self.case_view(ui, r, y);
            }
            let at = line(&mut y, l.t("Diagnostics", "Diagnostyka"));
            let s = l.t("Save a report", "Zapisz raport");
            if link(ui, "report", at, s, pal.brand).clicked() {
                self.report()
            }
            let s = l.t(
                "A ZIP with the USB tree, serial numbers and drive names. Nothing is sent anywhere.",
                "ZIP z drzewem USB, numerami seryjnymi i nazwami dysków. Nic nie jest nigdzie wysyłane.",
            );
            y += para(
                &p,
                pos2(x, at.y + 16.),
                s,
                12.5,
                false,
                r.right() - x,
                pal.sub,
            );
            let at = line(&mut y, l.t("Help", "Pomoc"));
            let s = l.t("Start the tour", "Włącz samouczek");
            let res = link(ui, "tour", at, s, pal.brand);
            if res.clicked() {
                self.start_tour()
            }
            let at = pos2(res.rect.right() + 18., at.y);
            let s = l.t("What's new", "Co nowego");
            if link(ui, "news", at, s, pal.brand).clicked() {
                self.all_news()
            }
            let at = line(&mut y, l.t("Program", "Program"));
            let s = format!("USBscape {}", env!("CARGO_PKG_VERSION"));
            let w = text(&p, at, &s, 13.5, false, pal.ink);
            if self.tray {
                let s = l.t("Quit", "Zakończ");
                if link(ui, "quit", at + vec2(w + 24., 0.), s, pal.warn).clicked() {
                    self.leave()
                }
            }
            y + 30. - r.top()
        });
    }
    /// Drag sockets to where they are on the real computer.
    fn case_view(&mut self, ui: &mut Ui, r: Rect, y: f32) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let s = l.t(
            "Drag each port to where it sits on your computer. Click one to name it.",
            "Przeciągnij porty tam, gdzie są w Twoim komputerze. Kliknij port, żeby go nazwać.",
        );
        para(&p, pos2(r.left(), y), s, 13., false, r.width(), pal.sub);
        let case = rect(r.left(), y + 30., r.width() - 6., 250.);
        let edge = Stroke::new(1.0_f32, pal.line);
        p.rect(case, map::CORNER, pal.hover, edge, StrokeKind::Inside);
        let inner = case.shrink2(vec2(74., 34.));
        let snap = self.snap.clone();
        let external: Vec<_> = snap
            .roots
            .iter()
            .flat_map(|h| &h.ports)
            .filter(|p| !p.internal)
            .collect();
        for (i, port) in external.iter().enumerate() {
            let mut label = self.labels.get(&port.key).cloned().unwrap_or_default();
            let [kx, ky] = label
                .position
                .unwrap_or([(i % 5) as f32 / 4., ((i / 5) as f32 / 2.).min(1.)]);
            let c = inner.min + inner.size() * vec2(kx, ky);
            let area = Rect::from_center_size(c, vec2(136., 52.));
            let id = ui.make_persistent_id(("case", &port.key));
            let res = ui
                .interact(area, id, Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::Grab);
            let plugged = match &port.device {
                Some(d) if d.limited() || d.failed() => Plugged::Plug(ORANGE),
                Some(d) => Plugged::Plug(pal.speed(d.speed)),
                None => Plugged::Nothing(port.usb3),
            };
            if res.hovered() || res.dragged() {
                p.rect_filled(area, 10, pal.hover);
            }
            let at = Rect::from_center_size(c - vec2(0., 10.), vec2(46., 20.));
            socket(&p, at, plugged, self.form(port), pal);
            let name = self.port_name(port);
            let g = galley(&p, &name, 12., port.device.is_some(), pal.ink, 128.);
            p.galley(c + vec2(g.size().x * -0.5, 6.), g, pal.ink);
            if res.dragged()
                && let Some(at) = res.interact_pointer_pos()
            {
                let k = ((at - inner.min) / inner.size()).clamp(Vec2::ZERO, Vec2::splat(1.));
                label.position = Some([k.x, k.y]);
                self.labels.insert(port.key.clone(), label.clone());
            }
            if res.drag_stopped() {
                self.label_port(&port.key, label)
            }
            if res.clicked() {
                self.select(&port.key);
                self.page = Page::Map;
            }
        }
        case.bottom() + 24.
    }
}
/// The letter typed next to the old one replaces it. The field may be empty.
fn one_letter(typed: &str, old: &str) -> String {
    let typed = typed.to_ascii_uppercase();
    let mut letters = typed.chars().filter(char::is_ascii_alphabetic);
    letters
        .clone()
        .find(|c| !old.contains(*c))
        .or_else(|| letters.next())
        .map(String::from)
        .unwrap_or_default()
}
#[cfg(test)]
mod tests {
    #[test]
    fn shortcut_takes_the_new_letter_on_either_side() {
        for (typed, key) in [("Ua", "A"), ("aU", "A"), ("U", "U"), ("U1", "U"), ("", "")] {
            assert_eq!(super::one_letter(typed, "U"), key);
        }
    }
}
