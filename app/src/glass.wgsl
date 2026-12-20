// Local coordinates are in logical points. Refract the dotted canvas analytically
// so glass has no extra full-window render target on integrated graphics.
struct Glass { size: vec2f, radius: f32, quality: f32, tint: vec4f, origin: vec2f, dark:f32, panel:f32 }
@group(0) @binding(0) var<uniform> g: Glass;
struct Out { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) n:u32) -> Out {
    let v=vec2f(f32((n<<1u)&2u),f32(n&2u));
    return Out(vec4f(2.*v.x-1.,1.-2.*v.y,0.,1.),v);
}
fn sdf(p:vec2f)->f32 {
    let q=abs(p)-g.size*0.5+g.radius;
    return min(max(q.x,q.y),0.)+length(max(q,vec2f(0.)))-g.radius;
}
fn dot_grid(p:vec2f)->f32 {
    let d=length(fract((p-12.)/24.+0.5)*24.-12.);
    return 1.-smoothstep(0.25,2.,d);
}
@fragment fn fs(i:Out)->@location(0) vec4f {
    let p=(i.uv-0.5)*g.size;
    let d=-sdf(p);
    let n=normalize(vec2f(sdf(p+vec2f(.5,0.))-sdf(p-vec2f(.5,0.)),sdf(p+vec2f(0.,.5))-sdf(p-vec2f(0.,.5)))+vec2f(.00001));
    let t=clamp(d/min(32.,g.size.y*.42),.001,1.);
    let h=pow(1.-pow(1.-t,4.),.25);
    let a=atan(pow((1.-t)/h,3.));
    let full=step(1.5,g.quality);
    let offset=n*(tan(a-asin(sin(a)/1.5))*24.*full);
    let pos=g.origin+i.uv*g.size;
    let dispersion=vec3f(dot_grid(pos-offset*.85),dot_grid(pos-offset),dot_grid(pos-offset*1.15));
    let fresnel=pow(1.-t,3.);
    let light=clamp(dot(n,vec2f(-.5,-.866))*.38+.58,0.,1.);
    let rim=(1.-smoothstep(.2,1.8,d))*.65;
    let shine=full*(fresnel*(.32+.45*light)+.07*(1.-i.uv.y)-.06*sin(t*3.14159))+rim;
    var c=mix(g.tint.rgb,vec3f(1.),shine*(1.-g.dark*.66));
    c-=full*dispersion*fresnel*.14;
    let alpha=mix(g.tint.a,1.,rim)*(smoothstep(-.65,.65,d));
    return vec4f(c*alpha,alpha);
}
