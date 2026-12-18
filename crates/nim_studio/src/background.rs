//! Animated backgrounds computed on the GPU from the board's nodes.
//!
//! The nodes in play are the roots of a polynomial. *Newton basins* colours
//! each point by the root Newton's method converges to from there, with the
//! roots slowly orbiting their nodes. A compute shader writes the basin and
//! the convergence speed for the visible part of the plane into a persistent
//! texture, at a few screen pixels per texel, whenever the view or the roots
//! change. A material draws it behind the board as chunky pixels, shaded in
//! a few ordered-dither bands of the theme's basin tints.
//!
//! The roots move in steps of [`FPS`], stop-motion style, so the field is
//! recomputed and the window redrawn only that often. *None* hides it, and
//! the app then idles between inputs.
use bevy::{
    asset::{RenderAssetUsages, load_internal_asset, uuid_handle},
    core_pipeline::schedule::camera_driver,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{storage_buffer_read_only, texture_storage_2d},
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue},
        texture::GpuImage,
    },
    shader::ShaderRef,
    sprite_render::{Material2d, Material2dPlugin},
    window::PrimaryWindow,
};

use crate::studio::Studio;
use crate::theme;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub enum Background {
    #[default]
    Newton,
    Plain,
}

impl Background {
    pub const ALL: [Self; 2] = [Self::Newton, Self::Plain];

    pub fn name(self) -> &'static str {
        match self {
            Self::Newton => "Newton basins",
            Self::Plain => "None",
        }
    }
}

/// Frames per second of the animated background.
pub const FPS: f32 = 12.0;

pub struct BackgroundPlugin;

const SHADER: Handle<Shader> = uuid_handle!("af89adc1-1059-420c-9847-5f1567b705ac");
const WAVES: Handle<Shader> = uuid_handle!("a1f373bc-590b-4077-852b-90dcd145ba29");
const SIZE: UVec2 = UVec2::new(1024, 768);
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// Logical screen pixels per texel, for the low-resolution look.
const PIXEL: f32 = 3.0;
/// Texels times roots per update, to keep large boards fast.
const BUDGET: f32 = 8_000_000.;

impl Plugin for BackgroundPlugin {
    fn build(&self, app: &mut App) {
        load_internal_asset!(app, SHADER, "background.wgsl", Shader::from_wgsl);
        load_internal_asset!(app, WAVES, "waves.wesl", Shader::from_wesl);
        app.add_plugins(Material2dPlugin::<Waves>::default())
            .init_resource::<Background>()
            .add_plugins(ExtractResourcePlugin::<Field>::default())
            .add_systems(Startup, setup)
            .add_systems(
                PostUpdate,
                refresh
                    .after(crate::view::sync_camera)
                    .before(TransformSystems::Propagate),
            );
        app.sub_app_mut(RenderApp)
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(RenderGraph, shade.before(camera_driver));
    }
}

#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
struct Field {
    image: Handle<Image>,
    params: Params,
}

#[derive(Default, Clone, PartialEq, ShaderType)]
struct Params {
    centre: Vec2,
    size: Vec2,
    resolution: UVec2,
    count: u32,
    #[shader(size(runtime))]
    roots: Vec<Vec2>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Waves {
    #[uniform(0)]
    look: Look,
    #[texture(1)]
    image: Handle<Image>,
}

/// What the material needs besides the field: its active size in texels
/// and the palette, in sRGB.
#[derive(Clone, PartialEq, ShaderType)]
struct Look {
    size: Vec2,
    ground: Vec4,
    basins: [Vec4; 4],
}

impl Default for Look {
    fn default() -> Self {
        let rgba = |c: bevy_egui::egui::Color32| Vec4::from_array(c.to_normalized_gamma_f32());
        Self {
            size: Vec2::ONE,
            ground: rgba(theme::GROUND),
            basins: theme::BASINS.map(rgba),
        }
    }
}

impl Material2d for Waves {
    fn fragment_shader() -> ShaderRef {
        WAVES.into()
    }
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut waves: ResMut<Assets<Waves>>,
) {
    let mut image = Image::new_target_texture(SIZE.x, SIZE.y, FORMAT, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_DST;
    let image = images.add(image);
    commands.spawn((
        Mesh2d(meshes.add(Rectangle::new(1., 1.))),
        MeshMaterial2d(waves.add(Waves {
            look: Look::default(),
            image: image.clone(),
        })),
        Transform::from_xyz(0., 0., -5.),
    ));
    commands.insert_resource(Field {
        image,
        params: default(),
    });
}

/// The part of the texture to compute for a window of `window` logical
/// pixels: one texel per [`PIXEL`] pixels in the window's shape, within the
/// texture, shrunk further for many roots to keep frames fast.
fn resolution(count: u32, window: Vec2) -> UVec2 {
    let mut size = window / PIXEL;
    size *= (SIZE.as_vec2() / size).min_element().min(1.);
    size *= (BUDGET / (size.x * size.y) / count.max(1) as f32)
        .sqrt()
        .min(1.);
    size.round().as_uvec2().clamp(UVec2::ONE, SIZE)
}

type Backdrop<'a> = (
    &'a MeshMaterial2d<Waves>,
    &'a mut Transform,
    &'a mut Visibility,
);

// Stagger the orbits by stable node ID so removing a node never resets
// the others. Only the polynomial moves, well inside each node's disc.
fn root_position(pos: Vec2, id: u32, seconds: f32) -> Vec2 {
    let angle = seconds * std::f32::consts::TAU / 24. + id as f32 * 2.399963;
    pos + 3. * Vec2::from_angle(angle)
}

fn refresh(
    mut field: ResMut<Field>,
    camera: Single<(&Transform, &Projection), With<Camera2d>>,
    backdrop: Single<Backdrop, Without<Camera2d>>,
    mut waves: ResMut<Assets<Waves>>,
    window: Single<&Window, With<PrimaryWindow>>,
    studio: Res<Studio>,
    style: Res<Background>,
    time: Res<Time>,
) {
    let (camera, Projection::Orthographic(projection)) = *camera else {
        return;
    };
    let (material, mut transform, mut visibility) = backdrop.into_inner();
    let size = window.size() * projection.scale;
    // Move the roots in steps of FPS. Edits and camera changes still reach
    // the GPU on the next frame.
    let seconds = (time.elapsed_secs() * FPS).floor() / FPS;
    let roots: Vec<_> = studio
        .board()
        .nodes()
        .iter()
        .filter(|n| studio.is_live(n.id))
        .map(|n| root_position(n.pos, n.id.0, seconds))
        .collect();
    if *style == Background::Plain || roots.is_empty() || size.min_element() <= 0. {
        *visibility = Visibility::Hidden;
        return;
    }
    *visibility = Visibility::Visible;
    let count = roots.len() as u32;
    let params = Params {
        centre: camera.translation.truncate(),
        size,
        resolution: resolution(count, window.size()),
        count,
        roots,
    };
    let active = params.resolution.as_vec2();
    if let Some(mut wave) = waves.get_mut(&material.0)
        && wave.look.size != active
    {
        wave.look.size = active;
    }
    if params != field.params {
        transform.scale = size.extend(1.);
        transform.translation = params.centre.extend(-5.);
        field.params = params;
    }
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedComputePipelineId,
}

fn init_pipeline(mut commands: Commands, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "Board field",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_storage_2d(FORMAT, StorageTextureAccess::WriteOnly),
                storage_buffer_read_only::<Params>(false),
            ),
        ),
    );
    let id = cache.queue_compute_pipeline(ComputePipelineDescriptor {
        layout: vec![layout.clone()],
        shader: SHADER,
        ..default()
    });
    commands.insert_resource(Pipeline { layout, id });
}

// Run before the board samples the texture. Retry initialisation until both
// the compiled pipeline and the image are available in the render world.
fn shade(
    mut context: RenderContext,
    field: Res<Field>,
    pipeline: Res<Pipeline>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut ready: Local<bool>,
    mut buffer: Local<StorageBuffer<Params>>,
) {
    if (*ready && !field.is_changed()) || field.params.count == 0 {
        return;
    }
    let Some(compute) = cache.get_compute_pipeline(pipeline.id) else {
        return;
    };
    let Some(image) = images.get(&field.image) else {
        return;
    };
    buffer.set(field.params.clone());
    buffer.write_buffer(&device, &queue);
    let group = device.create_bind_group(
        None,
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((&image.texture_view, buffer.binding().unwrap())),
    );
    let mut pass = context
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor::default());
    pass.set_pipeline(compute);
    pass.set_bind_group(0, &group, &[]);
    let size = field.params.resolution;
    pass.dispatch_workgroups(size.x.div_ceil(8), size.y.div_ceil(8), 1);
    *ready = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_orbit_their_nodes() {
        let pos = Vec2::new(40., -20.);
        let root = |id, t| root_position(pos, id, t);
        assert!((root(0, 0.).distance(pos) - 3.).abs() < 1e-5);
        assert!(root(0, 0.).distance(root(0, 24.)) < 1e-4);
        assert!(root(0, 0.).distance(root(0, 12.)) > 5.);
        assert_ne!(root(0, 0.), root(1, 0.));
    }

    #[test]
    fn dispatch_fits_the_persistent_texture() {
        for count in [1, 12, 128, 4096] {
            for window in [(200., 1000.), (900., 900.), (1400., 900.), (5000., 1000.)] {
                let size = resolution(count, Vec2::from(window));
                assert!(size.cmpgt(UVec2::ZERO).all());
                assert!(size.cmple(SIZE).all());
            }
        }
        let window = Vec2::new(1400., 900.);
        assert!(resolution(128, window).cmplt(resolution(12, window)).all());
        // A few pixels per texel on a typical window.
        assert_eq!(resolution(12, window), (window / PIXEL).round().as_uvec2());
        // Pixels stay square: the computed region has the window's shape.
        for aspect in [0.5, 1.0, 1.6, 3.0] {
            let window = Vec2::new(4000. * aspect, 4000.);
            let size = resolution(1, window).as_vec2();
            assert!((size.x / size.y - aspect).abs() < 0.01, "{aspect}: {size}");
        }
    }
}
