import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

struct Look {
    // The active part of the field texture, in texels.
    size: vec2f,
    ground: vec4f,
    basins: array<vec4f, 4>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> look: Look;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var field: texture_2d<f32>;

// A 4x4 Bayer matrix, as thresholds in [0, 1).
const bayer = array<f32, 16>(
    0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.
);
const bands = 3.;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // Nearest texel: the field is meant to look low-resolution.
    let texel = vec2u(clamp(floor(in.uv * look.size), vec2f(0.), look.size - 1.));
    let value = textureLoad(field, texel, 0).rg;
    var rgb = look.ground.rgb;
    if (value.r >= 0.) {
        // Ordered dither between a few bands, from a dim tint near the
        // roots to the full tint along basin boundaries.
        let threshold = (bayer[(texel.y % 4u) * 4u + texel.x % 4u] + 0.5) / 16.;
        let band = min(floor(value.g * bands + threshold), bands) / bands;
        rgb = mix(look.ground.rgb, look.basins[u32(value.r)].rgb, 0.25 + 0.75 * band);
    }
    let linear = pow((rgb + 0.055) / 1.055, vec3f(2.4));
    return vec4f(linear, 1.);
}
