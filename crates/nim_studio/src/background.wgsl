struct Params {
    centre: vec2f,
    size: vec2f,
    resolution: vec2u,
    style: u32,
    count: u32,
    roots: array<vec2f>,
}

@group(0) @binding(0) var output_field: texture_storage_2d<rgba16float, write>;
@group(0) @binding(1) var<storage, read> params: Params;

const palette = array<vec3f, 4>(
    vec3f(14, 37, 40), vec3f(30, 25, 52), vec3f(12, 30, 55), vec3f(33, 23, 40)
);

fn newton(point: vec2f) -> vec3f {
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
            return palette[index % 4u] * (0.15 + 0.51 * (1. - exp(-0.065 * t)) + 0.065 * cos(t * 2.4));
        }
        let norm = dot(sum, sum);
        if (norm < 1e-16) { break; }
        z -= sum / norm;
    }
    // Avoid flashing between arbitrary basin colors near critical points.
    return vec3f(16., 21., 34.);
}

fn field(point: vec2f) -> vec4f {
    if (params.style == 0u) {
        return vec4f(newton(point), 0.);
    }
    var potential = 0.;
    for (var i = 0u; i < params.count; i++) {
        let d = point - params.roots[i];
        potential += 1. / (dot(d, d) + 100.);
    }
    let phase = log2(potential) * 2.;
    return vec4f(palette[0] * (0.14 + 0.12 * cos(phase * 0.7)), phase);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if (any(id.xy >= params.resolution)) { return; }
    let step = params.size / vec2f(params.resolution) * vec2f(1., -1.);
    let point = params.centre + (vec2f(id.xy) + 0.5 - 0.5 * vec2f(params.resolution)) * step;
    let value = field(point);
    textureStore(output_field, id.xy, vec4f(vec3f(12., 17., 27.) + value.rgb, value.a));
}
