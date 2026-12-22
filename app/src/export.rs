//! Files the user asks for: a result picture, CSV and the diagnostics archive.
use crate::{glass::*, icons::*, theme::*, *};
use egui::*;
use egui_wgpu::{RenderState, Renderer};
use std::{fs, io::Write, path::PathBuf};

type Failed = Box<dyn std::error::Error>;

pub fn csv(t: &Record) -> String {
    let text = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut out = String::from("device,link,test,operation,block_bytes,queue,mb_s,iops,min,max\n");
    for m in &t.result.metrics {
        let what = if m.write { "write" } else { "read" };
        out += &format!(
            "{},{},{:?},{what},{},{},{:.2},{:.0},{:.2},{:.2}\n",
            text(&t.name),
            text(t.speed.label()),
            t.result.profile,
            m.block,
            m.queue,
            m.mbs,
            m.iops,
            m.min,
            m.max
        );
    }
    if !t.result.samples.is_empty() {
        out += "\nsecond,operation,mb_s\n";
        for s in &t.result.samples {
            let what = if s.write { "write" } else { "read" };
            out += &format!("{:.2},{what},{:.2}\n", s.second, s.mbs);
        }
    }
    out
}
/// A name that is valid on every file system, with the local time.
fn file_name(t: &Record, kind: &str) -> String {
    let name: String = t
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    let name = name
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    use chrono::{Local, TimeZone};
    let when = Local.timestamp_millis_opt(t.timestamp as i64).single();
    let when = when
        .map(|d| d.format("%Y-%m-%d-%H%M%S").to_string())
        .unwrap_or_default();
    format!("USBscape-{name}-{when}.{kind}")
}
/// Read a texture back as RGBA rows.
pub fn read_back(
    state: &RenderState,
    texture: &wgpu::Texture,
    w: u32,
    h: u32,
) -> Result<Vec<u8>, Failed> {
    let (device, queue) = (&state.device, &state.queue);
    let stride = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::Wait)?;
    rx.recv()??;
    let bytes = buffer.slice(..).get_mapped_range();
    let rows = bytes.chunks(stride as usize);
    Ok(rows.flat_map(|r| &r[..(w * 4) as usize]).copied().collect())
}
/// Same device, but textures of its own, so that the window is not disturbed.
pub fn separate(state: &RenderState) -> RenderState {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = Renderer::new(&state.device, format, None, 1, false);
    RenderState {
        target_format: format,
        renderer: Arc::new(egui::mutex::RwLock::new(renderer)),
        ..state.clone()
    }
}
pub fn offscreen(state: &RenderState, w: u32, h: u32) -> wgpu::Texture {
    state.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("picture"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: state.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}
const CARD: Vec2 = vec2(1000., 620.);
/// The result as a picture, 2000 x 1240 pixels.
pub fn picture(
    state: &RenderState,
    t: &Record,
    v: &bench::Verdict,
    place: &str,
    l: Lang,
) -> Result<Vec<u8>, Failed> {
    let state = separate(state);
    let ctx = Context::default();
    fonts(&ctx);
    let pal = Palette::new(false);
    let input = || RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, CARD)),
        viewports: [(
            ViewportId::ROOT,
            ViewportInfo {
                native_pixels_per_point: Some(2.),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    };
    // Fonts and scale take effect from the second pass.
    let _ = ctx.run(input(), |_| {});
    let (w, h) = ((CARD.x * 2.) as u32, (CARD.y * 2.) as u32);
    let texture = offscreen(&state, w, h);
    let view = texture.create_view(&Default::default());
    let _ = ctx.run(input(), |ctx| {
        let p = ctx.layer_painter(LayerId::background());
        card(&p, t, v, place, l, pal);
        let shapes = ctx.graphics(|g| {
            g.get(LayerId::background())
                .map(|l| l.all_entries().cloned().collect::<Vec<_>>())
                .unwrap_or_default()
        });
        // The first upload must contain the whole atlas, not a change to it.
        let atlas = ctx.fonts(|f| f.image());
        let delta =
            epaint::ImageDelta::full(ImageData::Color(atlas.into()), TextureOptions::LINEAR);
        let id = TextureId::default();
        state
            .renderer
            .write()
            .update_texture(&state.device, &state.queue, id, &delta);
        let mut encoder = state.device.create_command_encoder(&Default::default());
        paint_to(&state, ctx, &mut encoder, &view, [w, h], shapes, pal.paper);
        state.queue.submit([encoder.finish()]);
    });
    let rgba = read_back(&state, &texture, w, h)?;
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png);
    let kind = image::ExtendedColorType::Rgba8;
    image::ImageEncoder::write_image(encoder, &rgba, w, h, kind)?;
    Ok(png)
}
fn card(p: &Painter, t: &Record, v: &bench::Verdict, place: &str, l: Lang, pal: Palette) {
    let r = Rect::from_min_size(Pos2::ZERO, CARD);
    p.rect_filled(r, 0, pal.paper);
    let inner = Rect::from_min_max(pos2(80., 34.), r.max - vec2(48., 40.));
    let y = bench::headline(p, inner, 34., v, pal) + 26.;
    bench::metrics(
        p,
        rect(inner.left(), y, inner.width(), 72.),
        &t.result,
        l,
        pal,
    );
    let top = y + 104.;
    if t.result.samples.len() > 3 {
        let area = Rect::from_min_max(
            pos2(inner.left(), top),
            pos2(inner.right(), r.bottom() - 74.),
        );
        bench::chart(p, area, &t.result, t.speed, l, pal);
    }
    let y = r.bottom() - 34.;
    draw(
        p,
        Icon::Logo,
        pos2(inner.left() + 10., y),
        20.,
        2.,
        pal.brand,
    );
    text(
        p,
        pos2(inner.left() + 28., y),
        "USBscape",
        15.,
        true,
        pal.ink,
    );
    use chrono::{Local, TimeZone};
    let when = Local.timestamp_millis_opt(t.timestamp as i64).single();
    let when = when
        .map(|d| d.format("%d.%m.%Y %H:%M").to_string())
        .unwrap_or_default();
    let s = format!(
        "{place} · {} · {} · {when}",
        t.speed.label(),
        l.profile(t.result.profile)
    );
    right(p, pos2(inner.right(), y), &s, 13., false, pal.sub);
}
impl App {
    pub fn export(&mut self, t: &Record, v: &bench::Verdict, kind: &str) {
        let done = (|| -> Result<PathBuf, Failed> {
            let data = if kind == "csv" {
                // Excel needs the mark to recognise UTF-8.
                format!("\u{feff}{}", csv(t)).into_bytes()
            } else {
                let e = self.engine.as_ref().ok_or("GPU")?;
                picture(e.state(), t, v, &self.place(&t.port), self.lang)?
            };
            let dir = platform::pictures().ok_or("Pictures")?.join("USBscape");
            fs::create_dir_all(&dir)?;
            let path = dir.join(file_name(t, kind));
            fs::write(&path, data)?;
            Ok(path)
        })();
        self.saved_file(done)
    }
    fn saved_file(&mut self, done: Result<PathBuf, Failed>) {
        match done {
            Ok(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.say(format!("{} {name}", self.lang.t("Saved:", "Zapisano:")));
                let show = self.lang.t("Show in folder", "Pokaż w folderze").into();
                if let Some(n) = &mut self.notice {
                    n.action = Some((show, Deed::Reveal(path)))
                }
            }
            Err(e) => self.trouble(e),
        }
    }
    pub fn report(&mut self) {
        let done = (|| -> Result<PathBuf, Failed> {
            let c = self.capture.as_ref().ok_or("USB")?;
            let dir = match &self.store {
                Some(db) => db.dir.clone(),
                None => platform::pictures().ok_or("Pictures")?,
            };
            let path = dir.join(format!("USBscape-{}.zip", storage::now()));
            let mut archive = zip::ZipWriter::new(fs::File::create_new(&path)?);
            let opt = zip::write::SimpleFileOptions::default();
            archive.start_file("usbscape.json", opt)?;
            serde_json::to_writer(&mut archive, c.as_ref())?;
            archive.start_file("usbscape.log", opt)?;
            if let Ok(data) = fs::read(dir.join("usbscape.log")) {
                archive.write_all(&data)?
            }
            archive.finish()?;
            Ok(path)
        })();
        self.saved_file(done)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_quotes_names_and_lists_samples() {
        let t = Record {
            name: "Disk \"A\", 1 TB".into(),
            result: disk_bench::Report {
                samples: vec![Sample {
                    second: 0.25,
                    mbs: 10.,
                    write: true,
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        let mut t2 = t.clone();
        t2.result.metrics.push(disk_bench::Metric {
            mbs: 1.5,
            ..Default::default()
        });
        assert!(csv(&t2).contains("\"Disk \"\"A\"\", 1 TB\",\"—\",Quick,read,0,0,1.50"));
        assert!(csv(&t).ends_with("0.25,write,10.00\n"));
        let name = file_name(&t, "csv");
        assert!(
            name.starts_with("USBscape-Disk-A-1-TB-") && name.ends_with(".csv"),
            "{name}"
        );
    }
}
