struct Params {
    centre: vec2f,
    size: vec2f,
    resolution: vec2u,
    count: u32,
    roots: array<vec2f>,
}

@group(0) @binding(0) var output_field: texture_storage_2d<rgba16float, write>;
@group(0) @binding(1) var<storage, read> params: Params;

// The basin as r (-1 if Newton's method does not settle) and in g how
// slowly it converges, from 0 near a root towards 1 at basin boundaries.
fn newton(point: vec2f) -> vec2f {
    var z = point;
    var index = 0u;
    for (var k = 0u; k < 40u; k++) {
        // P'/P = sum 1/(z-r). Conjugation cancels in the second reciprocal.
        var sum = vec2f(0.);
        var nearest = 1e30;
        for (var i = 0u; i < params.count; i++) {
            let d = z - params.roots[i];
            let r2 = dot(d, d);
            if (r2 < nearest) {
                nearest = r2;
                index = i;
            }
            sum += d / max(r2, 1e-12);
        }
        if (nearest < 0.25) {
            let t = f32(k) + sqrt(nearest);
            return vec2f(f32(index % 4u), clamp((t - 2.) / 12., 0., 1.));
        }
        let norm = dot(sum, sum);
        if (norm < 1e-16) { break; }
        z -= sum / norm;
    }
    // Avoid flashing between arbitrary basin colours near critical points.
    return vec2f(-1., 0.);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if (any(id.xy >= params.resolution)) { return; }
    let step = params.size / vec2f(params.resolution) * vec2f(1., -1.);
    let point = params.centre + (vec2f(id.xy) + 0.5 - 0.5 * vec2f(params.resolution)) * step;
    textureStore(output_field, id.xy, vec4f(newton(point), 0., 1.));
}
