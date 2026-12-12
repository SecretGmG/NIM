import bevy_sprite_render::mesh2d::{vertex_output::VertexOutput, view_bindings::globals};

// xy = active texture size, z = style.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> settings: vec3<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var field: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var field_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let pos = clamp(in.uv * settings.xy, vec2f(0.5), settings.xy - 0.5);
    let uv = pos / vec2f(textureDimensions(field));
    let sample = textureSample(field, field_sampler, uv);
    var rgb = sample.rgb;
    if (settings.z == 1.) {
        // Cycle the potential contours by one interval every six seconds.
        let phase = sample.a + globals.time / 6.;
        let distance = abs(phase - round(phase));
        let crest = 1. - smoothstep(0., 0.12 + min(fwidth(phase), 0.12), distance);
        rgb += vec3f(7., 18., 20.) * crest;
    }
    let linear = pow((rgb + 0.055 * 255.) / (1.055 * 255.), vec3f(2.4));
    return vec4f(linear, 1.);
}
