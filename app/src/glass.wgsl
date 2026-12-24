// Every piece of glass is one draw: up to six rounded shapes joined with a
// smooth minimum, a bezel that bends light (Snell, n = 1.5), dispersion, tint,
// rim light and shadow. The scene below is a texture of what egui painted.
struct Params {
    screen: vec4<f32>, // width, height in pixels, pixels per point, shape count
    look: vec4<f32>,   // bezel width, joint softness, refraction 0/1, shadow
    tint: vec4<f32>,   // rgb, rim strength
    box: array<vec4<f32>, 6>, // centre, half size
    opt: array<vec4<f32>, 6>, // corner radius, zoom, tint amount, blur amount
    more: vec4<f32>,   // y where the shadow has to end, least tint, brightness to reach,
                       // how far a shadow may go
}
@group(0) @binding(0) var<uniform> u: Params;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var frosted: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
fn one(p: vec2<f32>, i: u32) -> f32 {
    let r = u.opt[i].x;
    let q = abs(p - u.box[i].xy) - u.box[i].zw + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}
fn field(p: vec2<f32>) -> f32 {
    var d = one(p, 0u);
    let k = u.look.y;
    for (var i = 1u; i < u32(u.screen.w); i++) {
        let e = one(p, i);
        let h = max(k - abs(d - e), 0.0) / k;
        d = min(d, e) - h * h * k * 0.25;
    }
    return d;
}
fn look_up(p: vec2<f32>, blur: f32) -> vec3<f32> {
    let uv = p * u.screen.z / u.screen.xy;
    let soft = textureSampleLevel(frosted, smp, uv, 0.0).rgb;
    if (blur >= 1.0) {
        return soft;
    }
    return mix(textureSampleLevel(scene, smp, uv, 0.0).rgb, soft, blur);
}
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = pos.xy / u.screen.z;
    let d = field(p);
    let cover = clamp(0.5 - d * u.screen.z, 0.0, 1.0);
    // Most of the area around joined shapes is too far away for a shadow.
    if (cover == 0.0 && (u.look.w == 0.0 || d > 90.0)) {
        return vec4<f32>(0.0);
    }
    var shadow = 0.0;
    if (cover < 1.0) {
        let below = max(field(p - vec2<f32>(0.0, 9.0)) + 4.0, 0.0);
        let room = (1.0 - smoothstep(u.more.x - 12.0, u.more.x, p.y))
            * (1.0 - smoothstep(0.0, u.more.w, d));
        shadow = u.look.w * exp(-below * below / 900.0) * (1.0 - cover) * room;
    }
    if (cover == 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, shadow);
    }
    // Far inside the glass is flat, and no light from the rim gets there.
    let bezel = u.look.x;
    let deep = d < -max(bezel, 48.0);
    var n = vec2<f32>(0.0);
    if (!deep) {
        let e = vec2<f32>(0.5, 0.0);
        let g = vec2<f32>(field(p + e.xy) - field(p - e.xy), field(p + e.yx) - field(p - e.yx));
        n = g / max(length(g), 0.0001);
    }
    // Options of the nearest shapes, blended across a joint.
    var opt = vec4<f32>(0.0);
    var q = p;
    var sum = 0.0;
    for (var i = 0u; i < u32(u.screen.w); i++) {
        let w = exp(-clamp(one(p, i), -40.0, 40.0) / 5.0);
        sum += w;
        opt += u.opt[i] * w;
        q += (u.box[i].xy - p) * (1.0 - 1.0 / u.opt[i].y) * w;
    }
    opt /= sum;
    q = p + (q - p) / sum;

    // Squircle bezel: the surface is steep at the rim and flat inside.
    let t = clamp(-d / bezel, 0.0, 1.0);
    var shift = vec2<f32>(0.0);
    if (t < 1.0 && u.look.z > 0.0) {
        let s = 1.0 - t;
        let s4 = min(s * s * s * s, 0.9995);
        let height = pow(1.0 - s4, 0.25);
        let slope = s * s * s / pow(1.0 - s4, 0.75) * 0.9;
        let angle = atan(slope);
        let bend = tan(angle - asin(sin(angle) / 1.5));
        shift = -n * (bezel * 0.75 * height + 9.0) * bend;
    }
    let inner = smoothstep(0.0, 1.0, t);
    let blur = opt.w * mix(mix(0.92, 0.4, u.look.z), 1.0, inner);
    var c = look_up(q + shift, blur);
    if (u.look.z > 0.0 && t < 1.0) {
        c.r = look_up(q + shift * 0.85, blur).r;
        c.b = look_up(q + shift * 1.15, blur).b;
    }
    let grey = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    c = clamp(mix(vec3<f32>(grey), c, mix(1.15, 1.45, u.look.z)), vec3<f32>(0.0), vec3<f32>(1.0));
    // Little tint over a background of the same tone and more over the opposite
    // one, decided for every spot, so that text stays readable anywhere.
    let luma = vec3<f32>(0.299, 0.587, 0.114);
    let behind = dot(textureSampleLevel(frosted, smp, (q + shift) * u.screen.z / u.screen.xy, 0.0).rgb, luma);
    let own = dot(u.tint.rgb, luma);
    let goal = u.more.z;
    let need = clamp((goal - behind) / (own - goal + sign(own - goal) * 0.001) , 0.0, 100.0);
    let amount = max(u.more.y, need / (1.0 + need)) * opt.z;
    c = mix(c, u.tint.rgb, min(amount, 1.0) * mix(0.42, 1.0, inner));

    if (deep) {
        return vec4<f32>(c, 1.0);
    }
    // Light comes from the top left and leaves at the bottom right.
    let facing = dot(n, vec2<f32>(-0.55, -0.835));
    let rim = u.tint.w;
    let broad = exp(d / 5.0) * (0.10 + 0.30 * max(facing, 0.0) + 0.14 * max(-facing, 0.0));
    let edge = exp(d / 1.1) * (0.30 + 0.70 * facing * facing);
    c -= vec3<f32>(0.055) * exp(d / 13.0) * max(-facing, 0.0);
    c = mix(c, vec3<f32>(1.0), clamp((broad + edge) * rim, 0.0, 0.96));
    return vec4<f32>(c * cover, cover + shadow);
}
