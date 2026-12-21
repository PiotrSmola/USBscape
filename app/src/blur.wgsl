// Dual use: offset 1 downsamples, larger offsets are Kawase passes.
@group(0) @binding(0) var<uniform> step: vec4<f32>; // texel size of the source, offset
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}
@fragment
fn fs(v: Out) -> @location(0) vec4<f32> {
    let o = step.xy * step.z;
    let c = textureSampleLevel(src, smp, v.uv + vec2<f32>(o.x, o.y), 0.0)
        + textureSampleLevel(src, smp, v.uv + vec2<f32>(-o.x, o.y), 0.0)
        + textureSampleLevel(src, smp, v.uv + vec2<f32>(o.x, -o.y), 0.0)
        + textureSampleLevel(src, smp, v.uv - o, 0.0);
    return c * 0.25;
}
