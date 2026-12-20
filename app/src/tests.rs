use super::*;
use egui::{Pos2, RawInput, Rect};
use egui_wgpu::{RenderState, ScreenDescriptor};

fn fixture(pl: bool) -> (App, Context) {
    let ctx = Context::default();
    paint::fonts(&ctx);
    let (tx, rx) = mpsc::channel();
    let mut a = App::state(
        Settings {
            polish: pl,
            theme: Theme::Light,
            ..Default::default()
        },
        None,
        mpsc::channel().0,
        rx,
        tx,
        mpsc::channel().1,
    );
    a.replay = true;
    a.message = None;
    let c = demo::capture();
    a.notify(
        &ctx,
        Event::Scan(Arc::new(c.clone()), Arc::new(c.decode(1))),
    );
    let key = a.snap.volumes().last().unwrap().0.key.clone();
    a.select(&key);
    (a, ctx)
}
fn input(w: u32, h: u32) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w as _, h as _))),
        focused: true,
        ..Default::default()
    }
}
#[test]
fn bilingual_pages_are_interactive_and_replay_stays_safe() {
    for pl in [false, true] {
        let (mut a, ctx) = fixture(pl);
        for page in [Page::Map, Page::Bench, Page::History, Page::Settings] {
            a.page = page;
            for (w, h) in [(910, 600), (1440, 900)] {
                let out = ctx.run(input(w, h), |ctx| a.frame(ctx));
                assert!(out.shapes.len() > 100);
                assert!(a.bench.active.is_none());
            }
        }
        let (_, d, _) = a.snap.volumes()[0];
        assert!(!a.can_eject(d));
        a.panel = true;
        let output = ctx.run(input(760, 600), |ctx| a.frame(ctx));
        assert!(output.shapes.len() > 30);
        assert!(a.bench.consent.is_none());
    }
}
#[test]
fn faster_port_belongs_to_the_same_hub() {
    let mut snap = demo::capture().decode(1);
    {
        let current = &snap.roots[0].ports[2];
        let other = map::faster_port(current, &snap.ports()).unwrap();
        assert_eq!(other.number, 5);
        assert_eq!(current.hub_path, other.hub_path);
    }
    snap.roots[0].ports[4].internal = true;
    snap.roots[0].ports[5].error = Some(5);
    assert!(map::faster_port(&snap.roots[0].ports[2], &snap.ports()).is_none());
}

#[test]
fn removing_target_cancels_pending_consent() {
    let (mut a, ctx) = fixture(false);
    let (p, d, v) = a.snap.volumes()[0];
    let t = TestTarget {
        volume: v.clone(),
        record: Record {
            device: d.key(),
            port: p.key.clone(),
            ..Default::default()
        },
    };
    assert!(a.present(&t));
    a.bench.consent = Some(Consent {
        target: t,
        bytes: 256 * disk_bench::MIB,
        typed: String::new(),
        checked: false,
    });
    a.notify(&ctx, Event::Scan(Arc::default(), Arc::default()));
    assert!(a.bench.consent.is_none());
    assert_eq!(a.bench.error, Some(Failure::Changed));
}

// Set USBSCAPE_RENDER_DIR to a scratch directory to exercise wgpu offscreen.
#[test]
#[ignore = "requires a wgpu adapter and USBSCAPE_RENDER_DIR"]
fn render_reference_views() {
    let dir = std::env::var_os("USBSCAPE_RENDER_DIR").expect("set USBSCAPE_RENDER_DIR");
    let instance = wgpu::Instance::default();
    let state = pollster::block_on(RenderState::create(
        &Default::default(),
        &instance,
        None,
        None,
        1,
        false,
    ))
    .unwrap();
    let (d, q) = (&state.device, &state.queue);
    let (mut a, ctx) = fixture(true);
    a.shader = Some(Glass::new(&state));
    a.effects = (true, true, true);
    for (name, page, w, h) in [
        ("map", Page::Map, 1344, 820),
        ("test", Page::Bench, 1280, 768),
        ("settings", Page::Settings, 960, 640),
        ("flyout", Page::Map, 768, 600),
    ] {
        a.page = page;
        a.panel = name == "flyout";
        a.settings.expert = name == "map";
        let mut renderer = state.renderer.write();
        let mut out = ctx.run(input(w, h), |ctx| a.frame(ctx));
        out.append(ctx.run(input(w, h), |ctx| a.frame(ctx)));
        let desc = ScreenDescriptor {
            size_in_pixels: [w, h],
            pixels_per_point: 1.,
        };
        let primitives = ctx.tessellate(out.shapes, 1.);
        for (id, delta) in out.textures_delta.set {
            renderer.update_texture(d, q, id, &delta)
        }
        let mut encoder = d.create_command_encoder(&Default::default());
        let extra = renderer.update_buffers(d, q, &mut encoder, &primitives, &desc);
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let tex = d.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: state.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        {
            let view = tex.create_view(&Default::default());
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, &primitives, &desc);
        }
        let buf = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(w * h * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: None,
                },
            },
            size,
        );
        q.submit(extra.into_iter().chain([encoder.finish()]));
        buf.slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.unwrap());
        d.poll(wgpu::PollType::Wait).unwrap();
        let bytes = buf.slice(..).get_mapped_range();
        assert!(bytes.iter().any(|b| *b < 90));
        image::save_buffer(
            std::path::Path::new(&dir).join(format!("{name}.png")),
            &bytes,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
