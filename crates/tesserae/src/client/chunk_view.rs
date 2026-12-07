//! What the Client draws: one entity per Chunk the Server has sent a mesh for.
//!
//! The Client has no access to World state at all — not even read access. It
//! receives a finished `ChunkMesh` and a coordinate to drop, which is what lets
//! `ChunkStore`'s mutators stay private to `crate::server`. See
//! `docs/adr/0002-client-server-from-day-one.md`.
//!
//! One camera draws every LOD level into one depth buffer. A coarse fragment is
//! discarded wherever a finer level draws, and a mesh the Server unloads stays
//! drawn until other levels cover its region; see
//! `docs/adr/0019-a-level-is-drawn-until-another-replaces-it.md`.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoAutoAabb, RenderLayers};
use bevy::light::NotShadowCaster;
use bevy::pbr::ScreenSpaceTransmission;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::tasks::{ComputeTaskPool, Task};

use crate::session::SessionApp;
use bevy::render::storage::ShaderBuffer;
use tesserae_core::ChunkMesh;

use crate::client::blend_order::{BlendOrder, sort_blended};
use crate::client::camera::MainCamera;
use crate::client::chunk_mesh::{ChunkQuads, Placeholders};
use crate::client::drawn_mask::{self, DrawnMask};
use crate::client::in_flight::InFlight;
use crate::client::profile::Preferences;
use crate::render::chunk_material::{ChunkMaterial, ChunkMaterialExtension, LodParams, WaterView};
use crate::render::fog::{self, FogSettings};
use crate::render::quad_buffer::QuadBuffer;
use crate::server::streaming::{
    ChunkMeshReady, ChunkUnloaded, LodMeshReady, LodUnloaded, StreamingSettings,
};
use crate::server::{LevelRings, level_count};
use crate::world::{ChunkCoord, WorldSettings};

/// Level 0, the UI and everything that is not distant terrain.
const NEAR_LAYER: usize = 0;

fn layer_of(level: u32) -> RenderLayers {
    RenderLayers::layer(level as usize)
}

type LayerEntities = HashMap<(u32, ChunkCoord), Entity>;

/// The entities drawing each Chunk of each level, by the level's own lattice, one
/// map per mesh layer. Render entities, not World state, so the Client owns this
/// outright.
#[derive(Resource, Default)]
pub(super) struct ChunkEntities {
    opaque: LayerEntities,
    blended: LayerEntities,
    cutout: LayerEntities,
    /// Every `(level, coord)` a mesh has landed for, empty or not, and not
    /// unloaded since: the space each level has answered for.
    delivered: HashSet<(u32, ChunkCoord)>,
    /// Unloaded by the Server and still drawn, until `release` finds its region
    /// covered.
    retained: HashSet<(u32, ChunkCoord)>,
    /// Delivered and retained together, as the shader reads them.
    mask: DrawnMask,
    /// Since `publish_drawn` last ran.
    drawn_changed: bool,
    /// Landed since `apply_cover` last ran, so it sets their material.
    cover_due: HashSet<(u32, ChunkCoord)>,
    /// Something was delivered or unloaded since `release` last ran.
    release_due: bool,
    /// Each level's anchor when `release` last ran.
    anchors: Vec<ChunkCoord>,
    /// The words `publish_drawn` last wrote, for the hole count.
    #[cfg(feature = "profiling")]
    published: Vec<u32>,
}

impl ChunkEntities {
    /// Whether the Chunk is drawn, delivered or retained.
    #[cfg(feature = "profiling")]
    pub(super) fn draws(&self, key: (u32, ChunkCoord)) -> bool {
        self.delivered.contains(&key) || self.retained.contains(&key)
    }

    /// Each level-0 Chunk drawn, delivered or retained.
    #[cfg(feature = "profiling")]
    pub(super) fn level_zero_draws(&self) -> impl Iterator<Item = ChunkCoord> + '_ {
        self.delivered
            .iter()
            .chain(&self.retained)
            .filter(|&&(level, _)| level == 0)
            .map(|&(_, coord)| coord)
    }

    #[cfg(feature = "profiling")]
    pub(super) fn published(&self) -> &[u32] {
        &self.published
    }

    fn deliver(&mut self, key: (u32, ChunkCoord)) {
        self.retained.remove(&key);
        if self.delivered.insert(key) {
            self.mask.set(key, true);
            self.drawn_changed = true;
        }
        self.release_due = true;
    }

    /// Kept drawn until `release` finds its region covered.
    fn unload(&mut self, key: (u32, ChunkCoord)) {
        if self.delivered.remove(&key) {
            self.retained.insert(key);
            self.release_due = true;
        }
    }

    /// Whether some coarser level's delivered Chunk draws all of this one's
    /// region.
    fn under_delivered(&self, (level, coord): (u32, ChunkCoord), levels: u32) -> bool {
        let mut covering = coord;
        (level + 1..levels).any(|coarser| {
            covering = covering.parent();
            self.delivered.contains(&(coarser, covering))
        })
    }

    /// Whether finer levels' delivered Chunks draw all of this one's region.
    fn over_delivered(&self, (level, coord): (u32, ChunkCoord)) -> bool {
        level > 0
            && coord.children().all(|child| {
                let key = (level - 1, child);
                self.delivered.contains(&key) || self.over_delivered(key)
            })
    }

    /// Each level-0 Chunk with geometry, and whether it is retained.
    #[cfg(feature = "profiling")]
    pub(super) fn level_zero_drawn(&self) -> impl Iterator<Item = (ChunkCoord, bool)> + '_ {
        let mut seen = HashSet::new();
        [&self.opaque, &self.blended, &self.cutout]
            .into_iter()
            .flat_map(|layer| layer.keys())
            .filter(move |&&(level, coord)| level == 0 && seen.insert(coord))
            .map(|&key| (key.1, self.retained.contains(&key)))
    }

    #[cfg(feature = "profiling")]
    pub(super) fn entity_count(&self) -> usize {
        self.opaque.len() + self.blended.len() + self.cutout.len()
    }

    /// The level-0 layers a camera cannot pass through: water and glass are
    /// blended and let it in.
    pub(super) fn solid_at(&self, coord: ChunkCoord) -> impl Iterator<Item = Entity> + '_ {
        [&self.opaque, &self.cutout]
            .into_iter()
            .filter_map(move |layer| layer.get(&(0, coord)).copied())
    }
    #[cfg(test)]
    pub(super) fn insert_opaque(&mut self, coord: ChunkCoord, entity: Entity) {
        self.opaque.insert((0, coord), entity);
    }

    #[cfg(test)]
    pub(super) fn land(&mut self, key: (u32, ChunkCoord)) {
        self.deliver(key);
    }

    /// Of level 0's mesh ring around `eye`, the Cells holding a mesh, an empty
    /// one included, and the Cells in it.
    pub(super) fn ground_held(
        &self,
        streaming: &StreamingSettings,
        world: &WorldSettings,
        eye: Vec3,
    ) -> (usize, usize) {
        let anchor = world.chunk_at(eye);
        let ring = LevelRings::new(*streaming, world.cell_size(), 0)
            .mesh
            .offsets();
        let held = ring
            .iter()
            .filter(|d| {
                let coord = ChunkCoord::new(anchor.x + d.x, anchor.y + d.y, anchor.z + d.z);
                self.delivered.contains(&(0, coord))
            })
            .count();
        (held, ring.len())
    }
}

pub(super) fn terrain_arrived(entities: Option<Res<ChunkEntities>>) -> bool {
    entities.is_some_and(|e| !e.opaque.is_empty())
}

/// A material per mesh layer, for every Chunk, as the Material index is in the
/// quad buffer: they differ in alpha mode, and share the quad buffer and the
/// record of what each level draws.
#[derive(Resource)]
struct TerrainMaterial {
    opaque: Handle<ChunkMaterial>,
    blended: Handle<ChunkMaterial>,
    cutout: Handle<ChunkMaterial>,
    /// `opaque` and `cutout` without the coverage test, for Chunks no finer
    /// level draws any of. Water keeps the test everywhere.
    opaque_untested: Handle<ChunkMaterial>,
    cutout_untested: Handle<ChunkMaterial>,
    drawn: Handle<ShaderBuffer>,
}

impl TerrainMaterial {
    fn all(&self) -> [&Handle<ChunkMaterial>; 5] {
        [
            &self.opaque,
            &self.blended,
            &self.cutout,
            &self.opaque_untested,
            &self.cutout_untested,
        ]
    }
}

/// A Chunk's layers, packed off the main thread: a mesh layer with nothing to
/// draw has none.
struct Built {
    opaque: Option<ChunkQuads>,
    blended: Option<ChunkQuads>,
    order: Option<BlendOrder>,
    cutout: Option<ChunkQuads>,
}

impl Built {
    fn new(mesh: &ChunkMesh, level: u32, voxel_size: f32) -> Self {
        Self {
            opaque: ChunkQuads::pack(&mesh.opaque, level),
            blended: ChunkQuads::pack(&mesh.blended, level).map(|q| q.with_water(&mesh.water)),
            order: BlendOrder::new(&mesh.blended, voxel_size),
            cutout: ChunkQuads::pack(&mesh.cutout, level),
        }
    }
}

/// The meshes the Server sent that are still being built.
#[derive(Resource, Default)]
struct Building {
    in_flight: InFlight<(u32, ChunkCoord), Task<Built>>,
    #[cfg(test)]
    hold: std::sync::Arc<crate::server::Gate>,
}

pub(super) fn plugin(app: &mut App) {
    app.init_session_state::<ChunkEntities>()
        .init_session_state::<super::material_textures::Textures>()
        .add_session_systems(Startup, (add_material, spawn_light))
        .add_session_systems(PostStartup, spawn_camera)
        .add_session_systems(Update, follow_refraction);
    add_view_systems(app);
}

/// One place for the per-frame chain, so the tests run the one the app does.
///
/// Chained: the Server can send a mesh and its unload in one frame, and the
/// unload must cancel the mesh's build or a mesh landing after it would be
/// drawn for good; and what each level has drawn is published after both.
fn add_view_systems(app: &mut App) {
    app.init_session_state::<super::material_textures::Textures>()
        .init_session_state::<Building>()
        .init_session_state::<CurrentWind>()
        .init_session_state::<Placeholders>();
    app.add_session_systems(
        Update,
        (
            update_textures.after(super::material_textures::receive),
            receive_wind,
            follow_view,
            receive_meshes,
            drop_meshes,
            land_meshes,
            release,
            apply_cover,
            sort_blended.run_if(blend_sort_on),
            publish_drawn,
        )
            .chain(),
    );
    app.add_session_systems(
        PostUpdate,
        drop_cutout_from_last_cascade.after(bevy::light::check_dir_light_mesh_visibility),
    );
}

fn update_textures(
    textures: Res<super::material_textures::Textures>,
    terrain: Res<TerrainMaterial>,
    mut materials: ResMut<Assets<ChunkMaterial>>,
) {
    if !textures.is_changed() {
        return;
    }
    for handle in terrain.all() {
        if let Some(mut material) = materials.get_mut(handle) {
            textures.apply(&mut material.extension);
        }
    }
}

/// How far the sky's zenith may drift, in linear colour, before water's copy follows: each change
/// re-uploads the blended material, and the zenith moves every frame through the day.
const ZENITH_STEP: f32 = 1.0 / 512.0;

/// Where running water calms, as shares of the level-0 reach: gone by its edge, so it meets
/// coarse water, which carries no Flow, without a step.
const FLOW_FADE: [f32; 2] = [0.6, 0.9];

/// The World's Wind, as the Server sent it at the session's start.
#[derive(Resource, Default)]
struct CurrentWind(Option<tesserae_core::wind::Wind>);

fn receive_wind(
    mut messages: MessageReader<crate::content::WorldWind>,
    mut wind: ResMut<CurrentWind>,
) {
    if let Some(message) = messages.read().last() {
        wind.0 = Some(message.0);
    }
}

/// What [`follow_view`] reads of the World's settings.
type ViewSettings<'w> = (
    Option<Res<'w, FogSettings>>,
    Option<Res<'w, StreamingSettings>>,
    Option<Res<'w, WorldSettings>>,
);

/// Keeps what water reflects in step with the sky's zenith, where its Flow fades with the reach,
/// the Wind its waves run along, and how the fog closes in on the reach, which every layer draws.
fn follow_view(
    (settings, streaming, world): ViewSettings,
    (terrain, wind): (Res<TerrainMaterial>, Res<CurrentWind>),
    submersion: Option<Res<super::underwater::Submersion>>,
    tonemapper: Option<Res<crate::render::tonemap::Tonemapper>>,
    sway: SwaySettings,
    mut materials: ResMut<Assets<ChunkMaterial>>,
) {
    let (Some(settings), Some(streaming)) = (settings, streaming) else {
        return;
    };
    let zenith = crate::render::sky::zenith(settings.sky, tonemapper.as_deref());
    let [from, to] = FLOW_FADE.map(|share| share * streaming.view_distance_m);
    let voxel_m = world.map_or(1.0, |w| w.voxel_size);
    let flow_fade_m = Vec4::new(from, to, voxel_m, 0.0);
    let wind = wind.0.map_or(Vec4::ZERO, |w| {
        Vec4::new(w.toward[0], w.toward[1], w.strength, 0.0)
    });
    let reach_m = crate::render::fog::reach_m(streaming.view_distance_m, streaming.lod_distance_m);
    // A fluid's fog is sized to the fluid's range, not the reach, and keeps its own curve.
    let power = if submersion.is_some_and(|s| s.under()) {
        2.0
    } else {
        settings.power
    };
    let fog = Vec4::new(reach_m, power, 0.0, 0.0);
    let (preferences, switch, look) = sway;
    let fallback;
    let preferences = match preferences.as_deref() {
        Some(preferences) => preferences,
        None => {
            fallback = Preferences::default();
            &fallback
        }
    };
    let drawn = super::graphics::drawn(
        preferences,
        switch.as_deref(),
        super::anti_alias::chosen(preferences),
    );
    let look = look.map_or(tesserae_core::look::Look::NEUTRAL, |l| l.0);
    let lean_m = crate::render::sway::lean_m(look.sway, drawn.sway, preferences.reduced_motion);
    let sway_view = crate::render::sway::SwayView {
        wind: wind.with_w(lean_m),
    };
    for handle in terrain.all() {
        let Some(now) = materials.get(handle) else {
            continue;
        };
        let view = &now.extension.water_view;
        if (view.zenith - zenith).abs().max_element() <= ZENITH_STEP
            && view.flow_fade_m == flow_fade_m
            && view.wind == wind
            && view.fog == fog
            && now.extension.sway_view == sway_view
        {
            continue;
        }
        if let Some(mut material) = materials.get_mut(handle) {
            material.extension.water_view = WaterView {
                zenith,
                flow_fade_m,
                wind,
                fog,
            };
            material.extension.sway_view = sway_view;
        }
    }
}

/// What [`follow_view`] reads to set how far plants lean.
type SwaySettings<'w> = (
    Option<Res<'w, super::profile::Preferences>>,
    Option<Res<'w, super::graphics::Switch>>,
    Option<Res<'w, super::look::CurrentLook>>,
);

/// `TESSERAE_BLEND_SORT=0` under `dev` draws blended quads in the mesher's
/// order, so a capture can show what the sort fixes.
#[cfg(any(feature = "dev", feature = "profiling"))]
fn blend_sort_on() -> bool {
    !std::env::var("TESSERAE_BLEND_SORT").is_ok_and(|v| v == "0")
}

#[cfg(not(any(feature = "dev", feature = "profiling")))]
fn blend_sort_on() -> bool {
    true
}

fn add_material(
    mut commands: Commands,
    mut materials: ResMut<Assets<ChunkMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    images: Option<ResMut<Assets<Image>>>,
    mut palette: MessageReader<crate::content::MaterialPalette>,
    mut water_looks: MessageReader<crate::content::MaterialWaterLooks>,
    mut sway: MessageReader<crate::content::MaterialSway>,
) {
    let mut extension = ChunkMaterialExtension::default();
    for message in sway.read() {
        extension.sway = crate::render::sway::table(&message.0);
    }
    for message in palette.read() {
        extension.apply_palette(message);
    }
    for message in water_looks.read() {
        extension.water = crate::render::water::table(&message.0);
    }
    if let Some(mut images) = images {
        extension.water_normals = Some(images.add(crate::render::water::normal_map()));
        extension.water_foam = Some(images.add(crate::render::water::foam_mask()));
    }
    let drawn = buffers.add(ShaderBuffer::new(vec![0u32], RenderAssetUsages::default()));
    let quads = QuadBuffer::new(&mut buffers);
    let opaque = ChunkMaterial {
        base: StandardMaterial {
            perceptual_roughness: 0.95,
            ..default()
        },
        extension: ChunkMaterialExtension {
            lod: LodParams { tint: debug_tint() },
            drawn: drawn.clone(),
            quads: quads.handle.clone(),
            ..extension
        },
    };
    let blended = ChunkMaterial {
        base: StandardMaterial {
            // The shader premultiplies, so water's reflection is not faded by its body's alpha.
            alpha_mode: AlphaMode::Premultiplied,
            // The mesher hides water against water, so from inside a lake the
            // surface's underside is the only water face there is.
            double_sided: true,
            cull_mode: None,
            ..opaque.base.clone()
        },
        extension: opaque.extension.clone(),
    };
    let cutout = ChunkMaterial {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Mask(0.5),
            ..opaque.base.clone()
        },
        extension: opaque.extension.clone(),
    };
    let untested = |material: &ChunkMaterial| ChunkMaterial {
        base: material.base.clone(),
        extension: ChunkMaterialExtension {
            coverage_test: false,
            ..material.extension.clone()
        },
    };
    commands.insert_resource(quads);
    commands.insert_resource(TerrainMaterial {
        opaque_untested: materials.add(untested(&opaque)),
        cutout_untested: materials.add(untested(&cutout)),
        opaque: materials.add(opaque),
        blended: materials.add(blended),
        cutout: materials.add(cutout),
        drawn,
    });
}

/// Any transmission at all moves water into Bevy's transmissive pass, whose copy of the scene
/// behind it the shader bends through the ripples; the shader zeroes Bevy's own transmission.
const REFRACTING_TRANSMISSION: f32 = 1e-3;

type MainTransmission<'w, 's> =
    Single<'w, 's, (Entity, Has<ScreenSpaceTransmission>), With<MainCamera>>;

/// The Water refraction setting: the camera's copy of the scene and the transmissive water,
/// together.
fn follow_refraction(
    mut commands: Commands,
    preferences: Res<Preferences>,
    terrain: Option<Res<TerrainMaterial>>,
    mut materials: ResMut<Assets<ChunkMaterial>>,
    main: Option<MainTransmission>,
) {
    let on = preferences.water_refraction || refraction_forced();
    if let Some(main) = main {
        let (camera, has) = *main;
        if has != on {
            let mut camera = commands.entity(camera);
            if on {
                camera.insert(ScreenSpaceTransmission::default());
            } else {
                camera.remove::<ScreenSpaceTransmission>();
            }
        }
    }
    let wanted = if on { REFRACTING_TRANSMISSION } else { 0.0 };
    let Some(terrain) = terrain else {
        return;
    };
    if materials
        .get(&terrain.blended)
        .is_some_and(|m| m.base.specular_transmission != wanted)
        && let Some(mut blended) = materials.get_mut(&terrain.blended)
    {
        blended.base.specular_transmission = wanted;
    }
}

/// `profile-frames --switches water-refraction` times it without touching the profile.
#[cfg(any(feature = "dev", feature = "profiling"))]
fn refraction_forced() -> bool {
    std::env::var("TESSERAE_DIAG_WATER_REFRACTION").is_ok_and(|v| v != "0")
}

#[cfg(not(any(feature = "dev", feature = "profiling")))]
fn refraction_forced() -> bool {
    false
}

#[cfg(any(feature = "dev", feature = "profiling"))]
fn debug_tint() -> u32 {
    std::env::var("TESSERAE_LOD_TINT").is_ok_and(|v| v != "0") as u32
}

#[cfg(not(any(feature = "dev", feature = "profiling")))]
fn debug_tint() -> u32 {
    0
}

/// Which of the sun's cascades a layer casts into.
#[derive(Clone, Copy)]
enum Casts {
    Nowhere,
    /// The one caster whose shadow pass runs a fragment shader, its alpha
    /// test, so it is paid for only where a shadow is seen up close.
    NearCascades,
    Everywhere,
}

/// Bevy's default far bounds less its 25 m one: that cascade's pass bought no
/// visible difference.
pub(crate) const SUN_CASCADE_BOUNDS: [f32; 3] = [10.0, 60.82, 150.0];

/// Cutout casts into the cascades before this one, out to 61 m. From 25 m saved
/// a little more but left trees in flight unshaded.
const FIRST_CASCADE_WITHOUT_CUTOUT: usize = 2;

#[derive(Component)]
struct NearCascadesOnly;

fn drop_cutout_from_last_cascade(
    mut suns: Query<&mut bevy::camera::visibility::CascadesVisibleEntities>,
    near_only: Query<(), With<NearCascadesOnly>>,
) {
    for mut sun in &mut suns {
        for cascades in sun.entities.values_mut() {
            for cascade in cascades.iter_mut().skip(FIRST_CASCADE_WITHOUT_CUTOUT) {
                cascade
                    .entities
                    .retain(|&entity| !near_only.contains(entity));
            }
        }
    }
}

/// What `land_meshes` and `release` share: the pieces of a Client frame
/// that spawn, replace and despawn a Chunk's entities.
struct Draw<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    placeholders: &'a mut Placeholders,
    quads: &'a mut QuadBuffer,
    existing: &'a Existing<'a, 'a>,
}

/// Each layer entity's range, which outlives it unless given back.
type Existing<'w, 's> = Query<'w, 's, &'static ChunkQuads>;

impl Draw<'_, '_, '_> {
    /// Brings one layer's entity for `key` in line with `layer`: spawned,
    /// replaced or, if the layer has nothing, despawned. The entity, if it
    /// draws something.
    fn show(
        &mut self,
        entities: &mut LayerEntities,
        material: &Handle<ChunkMaterial>,
        layer: Option<ChunkQuads>,
        key: (u32, ChunkCoord),
        world: &WorldSettings,
        casts: Casts,
    ) -> Option<Entity> {
        let Some(mut layer) = layer else {
            self.hide(entities, key);
            return None;
        };
        let (level, coord) = key;
        let drawn = (
            Mesh3d(self.placeholders.of(self.meshes, layer.quad_count())),
            layer.land(self.quads),
            layer.aabb(),
            layer,
        );
        match entities.get(&key) {
            // Replacing rather than despawning and respawning keeps the
            // entity id stable, and giving back the old range is what stops a
            // few minutes of flying from leaking every mesh ever sent.
            Some(&entity) => {
                self.give_back(entity);
                self.commands.entity(entity).insert(drawn);
                Some(entity)
            }
            None => {
                let mut entity = self.commands.spawn((
                    drawn,
                    // The placeholder has no positions to find an `Aabb` from.
                    NoAutoAabb,
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(world.chunk_origin_at(coord, level))
                        .with_scale(Vec3::splat(world.voxel_size_at(level))),
                    coord,
                    layer_of(level),
                ));
                match casts {
                    Casts::Nowhere => {
                        entity.insert(NotShadowCaster);
                    }
                    Casts::NearCascades => {
                        entity.insert(NearCascadesOnly);
                    }
                    Casts::Everywhere => {}
                }
                entities.insert(key, entity.id());
                Some(entity.id())
            }
        }
    }

    fn hide(&mut self, entities: &mut LayerEntities, key: (u32, ChunkCoord)) {
        let Some(entity) = entities.remove(&key) else {
            return;
        };
        self.give_back(entity);
        self.commands.entity(entity).despawn();
    }

    fn give_back(&mut self, entity: Entity) {
        if let Ok(quads) = self.existing.get(entity) {
            quads.give_back(self.quads);
        }
    }
}

#[cfg_attr(
    any(feature = "dev", feature = "profiling"),
    expect(
        clippy::too_many_arguments,
        reason = "a Bevy system; the extra parameter is the dev cost counter"
    )
)]
fn land_meshes(
    mut commands: Commands,
    mut building: ResMut<Building>,
    mut entities: ResMut<ChunkEntities>,
    (mut meshes, mut placeholders, mut quads): (
        ResMut<Assets<Mesh>>,
        ResMut<Placeholders>,
        ResMut<QuadBuffer>,
    ),
    material: Res<TerrainMaterial>,
    world: Res<WorldSettings>,
    existing: Existing,
    #[cfg(any(feature = "dev", feature = "profiling"))] mut cost: ResMut<
        crate::cost::MainThreadCost,
    >,
) {
    #[cfg(any(feature = "dev", feature = "profiling"))]
    let started = cost.enabled().then(std::time::Instant::now);
    #[cfg(any(feature = "dev", feature = "profiling"))]
    let mut uploaded = 0;
    let entities = &mut *entities;
    let mut draw = Draw {
        commands: &mut commands,
        meshes: &mut meshes,
        placeholders: &mut placeholders,
        quads: &mut quads,
        existing: &existing,
    };
    for (key, built) in building.in_flight.landed() {
        // Marked drawn as it lands, not as it is sent: a bit set for a mesh
        // still building would discard the coarser level drawing its region.
        entities.deliver(key);
        entities.cover_due.insert(key);
        let opaque = draw.show(
            &mut entities.opaque,
            &material.opaque,
            built.opaque,
            key,
            &world,
            Casts::Everywhere,
        );
        let blended = draw.show(
            &mut entities.blended,
            &material.blended,
            built.blended,
            key,
            &world,
            // The flood-fill already dims sky light under water and glass, so
            // a shadow map treating them as solid would count it twice.
            Casts::Nowhere,
        );
        let cutout = draw.show(
            &mut entities.cutout,
            &material.cutout,
            built.cutout,
            key,
            &world,
            Casts::NearCascades,
        );
        if let Some(entity) = blended {
            match built.order {
                Some(order) => draw.commands.entity(entity).insert(order),
                None => draw.commands.entity(entity).remove::<BlendOrder>(),
            };
        }
        #[cfg(any(feature = "dev", feature = "profiling"))]
        {
            uploaded += [opaque, blended, cutout]
                .iter()
                .map(|e| u32::from(e.is_some()))
                .sum::<u32>();
        }
        #[cfg(not(any(feature = "dev", feature = "profiling")))]
        let _ = (opaque, cutout);
    }
    #[cfg(any(feature = "dev", feature = "profiling"))]
    if let Some(started) = started.filter(|_| uploaded > 0) {
        cost.uploaded(started.elapsed(), uploaded);
    }
}

/// Takes the meshes rather than reading them, so each moves into its build
/// uncopied: the Client is these messages' only reader.
///
/// On the compute pool, not the async one the Server's jobs fill, so a mesh is
/// not queued behind a stream of generation.
fn receive_meshes(
    mut level0: ResMut<Messages<ChunkMeshReady>>,
    mut coarse: ResMut<Messages<LodMeshReady>>,
    mut building: ResMut<Building>,
    world: Res<WorldSettings>,
    #[cfg(feature = "profiling")] mut lines: Option<ResMut<super::sight::SightLines>>,
    #[cfg(any(feature = "dev", feature = "profiling"))] mut cost: ResMut<
        crate::cost::MainThreadCost,
    >,
) {
    #[cfg(any(feature = "dev", feature = "profiling"))]
    let started = cost.enabled().then(std::time::Instant::now);
    #[cfg(any(feature = "dev", feature = "profiling"))]
    let mut received = 0;
    let pool = ComputeTaskPool::get();
    // Drained, so the walk's connectivity is taken here or never.
    let level0 = level0.drain().map(|m| {
        #[cfg(feature = "profiling")]
        if let Some(lines) = lines.as_mut() {
            lines.saw(m.coord, m.connectivity);
        }
        (0, m.coord, m.mesh)
    });
    let coarse = coarse.drain().map(|m| (m.level, m.coord, m.mesh));
    for (level, coord, mesh) in level0.chain(coarse) {
        let voxel_size = world.voxel_size_at(level);
        let build = async move { Built::new(&mesh, level, voxel_size) };
        #[cfg(test)]
        let build = {
            let hold = std::sync::Arc::clone(&building.hold);
            async move {
                hold.passed().await;
                build.await
            }
        };
        building.in_flight.send((level, coord), pool.spawn(build));
        #[cfg(any(feature = "dev", feature = "profiling"))]
        {
            received += 1;
        }
    }
    // The meshes are counted as they land.
    #[cfg(any(feature = "dev", feature = "profiling"))]
    if let Some(started) = started.filter(|_| received > 0) {
        cost.uploaded(started.elapsed(), 0);
    }
}

fn drop_meshes(
    mut level0: MessageReader<ChunkUnloaded>,
    mut coarse: MessageReader<LodUnloaded>,
    mut entities: ResMut<ChunkEntities>,
    mut building: ResMut<Building>,
    #[cfg(feature = "profiling")] mut lines: Option<ResMut<super::sight::SightLines>>,
) {
    let level0 = level0.read().map(|m| {
        #[cfg(feature = "profiling")]
        if let Some(lines) = lines.as_mut() {
            lines.lost(m.coord);
        }
        (0, m.coord)
    });
    let coarse = coarse.read().map(|m| (m.level, m.coord));
    for key in level0.chain(coarse) {
        building.in_flight.cancel(key);
        entities.unload(key);
    }
}

/// Despawns each retained mesh whose region other levels now cover, or which
/// lies outside every level's mesh extent around the camera. Its bit clears in
/// the same frame, so nothing is drawn twice or not at all.
fn release(
    mut commands: Commands,
    mut entities: ResMut<ChunkEntities>,
    (mut meshes, mut placeholders, mut quads): (
        ResMut<Assets<Mesh>>,
        ResMut<Placeholders>,
        ResMut<QuadBuffer>,
    ),
    existing: Existing,
    streaming: Res<StreamingSettings>,
    world: Res<WorldSettings>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
) {
    let levels = level_count(&streaming);
    let camera_m = camera.iter().next().map(GlobalTransform::translation);
    let anchors: Vec<ChunkCoord> = camera_m
        .map(|at| (0..levels).map(|l| world.chunk_at_level(at, l)).collect())
        .unwrap_or_default();
    let entities = &mut *entities;
    if entities.retained.is_empty()
        || !(std::mem::take(&mut entities.release_due) || entities.anchors != anchors)
    {
        entities.anchors = anchors;
        return;
    }
    let outside = |(level, coord): (u32, ChunkCoord)| {
        camera_m.is_some_and(|camera_m| {
            // A level a new curve dropped is held to its own rings, which stop at the reach.
            (level..levels.max(level + 1)).all(|at| {
                let covering = coord.ancestor(at - level);
                let rings = LevelRings::new(*streaming, world.cell_size(), at);
                let a = world.chunk_at_level(camera_m, at);
                let d = IVec3::new(covering.x - a.x, covering.y - a.y, covering.z - a.z);
                let outer = rings.mesh.outer;
                // `contains` squares the offset, which overflows a teleport away.
                d.abs().max_element() > outer.horizontal.max(outer.vertical) || !outer.contains(d)
            })
        })
    };
    let released: Vec<_> = entities
        .retained
        .iter()
        .copied()
        .filter(|&key| {
            entities.under_delivered(key, levels) || entities.over_delivered(key) || outside(key)
        })
        .collect();
    let mut draw = Draw {
        commands: &mut commands,
        meshes: &mut meshes,
        placeholders: &mut placeholders,
        quads: &mut quads,
        existing: &existing,
    };
    for key in released {
        draw.hide(&mut entities.opaque, key);
        draw.hide(&mut entities.blended, key);
        draw.hide(&mut entities.cutout, key);
        entities.retained.remove(&key);
        entities.mask.set(key, false);
        entities.drawn_changed = true;
    }
    entities.anchors = anchors;
}

/// Gives each opaque and cutout Chunk whose finer cover changed, or which
/// landed, the material its cover needs, in the frame the mask is published:
/// none covered, no coverage test; part, the test; all, not drawn, since the
/// test would discard every fragment. Water keeps the test and is not hidden.
fn apply_cover(
    mut commands: Commands,
    mut entities: ResMut<ChunkEntities>,
    terrain: Res<TerrainMaterial>,
    current: Query<(&MeshMaterial3d<ChunkMaterial>, Option<&Visibility>)>,
) {
    let entities = &mut *entities;
    let due: HashSet<_> = entities
        .mask
        .take_changed()
        .chain(entities.cover_due.drain())
        .collect();
    for key in due {
        let cover = entities.mask.finer_cover(key);
        let visibility = if cover & drawn_mask::ALL != 0 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        for (layer, tested, untested) in [
            (&entities.opaque, &terrain.opaque, &terrain.opaque_untested),
            (&entities.cutout, &terrain.cutout, &terrain.cutout_untested),
        ] {
            let Some(&entity) = layer.get(&key) else {
                continue;
            };
            let material = if cover == 0 { untested } else { tested };
            let Ok((now, shown)) = current.get(entity) else {
                continue;
            };
            if now.0 != *material {
                commands
                    .entity(entity)
                    .insert(MeshMaterial3d(material.clone()));
            }
            if shown != Some(&visibility) {
                commands.entity(entity).insert(visibility);
            }
        }
    }
}

/// Rewrites the record of what each level draws, when it changed. Padded to a
/// power of two so its size, and with it the GPU buffer, rarely changes: Bevy
/// writes a same-sized buffer in place and remakes the materials' bind groups
/// only when it replaces one. Touching the materials instead would mark every
/// Chunk mesh changed.
fn publish_drawn(
    mut entities: ResMut<ChunkEntities>,
    terrain: Res<TerrainMaterial>,
    world: Res<WorldSettings>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    if !std::mem::take(&mut entities.drawn_changed) {
        return;
    }
    let mut words = entities.mask.words(&world);
    words.resize(words.len().next_power_of_two().max(MIN_DRAWN_WORDS), 0);
    if let Some(mut buffer) = buffers.get_mut(&terrain.drawn) {
        buffer.clear();
        buffer.extend_from_slice(&words);
    }
    #[cfg(feature = "profiling")]
    {
        entities.published = words;
    }
}

/// 16 KiB, so the mask grows past its buffer rarely.
const MIN_DRAWN_WORDS: usize = 4096;

#[cfg(feature = "profiling")]
fn shadows_enabled() -> bool {
    !crate::profiling::switch("TESSERAE_DIAG_NO_SHADOWS")
}

#[cfg(not(feature = "profiling"))]
fn shadows_enabled() -> bool {
    true
}

pub(super) fn spawn_light(mut commands: Commands, mut ambient: ResMut<GlobalAmbientLight>) {
    // A light's layers are also its shadow-caster mask, so level 0 alone
    // casts: a coarse caster would shadow the finer ground it stands over.
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: shadows_enabled(),
            illuminance: SUN_LUX,
            ..default()
        },
        bevy::light::CascadeShadowConfig {
            bounds: SUN_CASCADE_BOUNDS.to_vec(),
            ..default()
        },
        Transform::from_xyz(1.0, 2.2, 0.8).looking_at(Vec3::ZERO, Vec3::Y),
        RenderLayers::layer(NEAR_LAYER),
    ));

    // The sky dome's radiance: the chunk shader gates it per face by the
    // flood-fill's sky channel, so a face that cannot see the sky does not
    // receive it. The sun's own occlusion is the shadow map plus
    // the same sky channel; see `render/chunk_material.wesl`.
    ambient.brightness = SKY_AMBIENT;
}

/// Under Bevy's 10 000 lux: a sunlit sand or snow top lands in the tonemapper's
/// flat shoulder, so only less light brings it under about 85% value on screen.
/// The noon the Sky state's light strengths are shares of.
pub(crate) const SUN_LUX: f32 = 3600.0;

/// Beside [`SUN_LUX`], enough that a floor lit by the sky alone, such as under a
/// canopy, reads instead of going black. [`tesserae_core::sky::CAVE_FLOOR`] is a
/// share of it, which keeps a cave as dim. The noon the Sky state's ambient
/// strengths are shares of.
pub(crate) const SKY_AMBIENT: f32 = 1500.0;

/// How far the view tips down. Framing is a Client decision; where the Eye
/// starts is the Server's, so the Client's camera starts where the Player does.
const VIEW_PITCH: f32 = -0.3;

/// In `PostStartup`, so the Server's `Startup` commands have been applied and
/// [`SpawnPoint`] exists. Ordering through the schedule rather than through an
/// edge between two plugins' systems, which would have to be kept in step.
///
/// One camera draws every level into one depth buffer: the coverage rule in
/// `chunk_material.wesl` already discards a coarse fragment wherever a finer
/// level draws, so depth alone decides the rest. See
/// `docs/adr/0019-a-level-is-drawn-until-another-replaces-it.md`.
///
/// [`SpawnPoint`]: crate::server::world_state::SpawnPoint
fn spawn_camera(
    mut commands: Commands,
    spawn: Res<crate::server::world_state::SpawnPoint>,
    streaming: Res<StreamingSettings>,
    declared: Option<Res<crate::server::quality::DeclaredStreaming>>,
    world: Res<WorldSettings>,
    fog_settings: Res<FogSettings>,
) {
    let eye = spawn.entry_eye();
    let direction = Vec3::new(0.0, VIEW_PITCH, -1.0).normalize();
    let pose = Transform::from_translation(eye).looking_to(direction, Vec3::Y);
    // Layers and far plane cover any curve the Player may apply later; the fog follows it.
    let ceiling = declared
        .as_ref()
        .map_or(*streaming, |declared| declared.ceiling);
    let layers: Vec<usize> = (0..level_count(&ceiling).max(1))
        .map(|level| level as usize)
        .collect();
    #[cfg(feature = "profiling")]
    let layers = if crate::profiling::switch("TESSERAE_DIAG_LEVEL0_ONLY") {
        vec![NEAR_LAYER]
    } else {
        layers
    };

    let camera = commands
        .spawn((
            Camera3d::default(),
            Camera::default(),
            RenderLayers::from_layers(&layers),
            // Bevy's reverse-Z projection has no far plane; this one bounds
            // frustum culling, which must reach the coarsest level.
            Projection::Perspective(PerspectiveProjection {
                far: ceiling.lod_distance_m.max(ceiling.view_distance_m) + world.cell_size(),
                ..default()
            }),
            MainCamera,
            IsDefaultUiCamera,
            pose,
            // Propagation runs in `PostUpdate`; without this the first frame's pose
            // report and intent would carry the origin, not the camera.
            GlobalTransform::from(pose),
            super::camera::FlyCamera {
                eye,
                ..super::camera::FlyCamera::looking_along(direction)
            },
            super::camera::CameraHome(pose),
        ))
        .id();
    if let Some(fog) = fog::camera_fog(
        fog::enabled(),
        &fog_settings,
        &streaming,
        declared.as_deref(),
    ) {
        commands.entity(camera).insert(fog);
    }
    if crate::render::tonemap::hdr() {
        commands.entity(camera).insert(bevy::camera::Hdr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::chunk_mesh::expand;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::mesh::MeshTag;
    use tesserae_core::light::{Light, MAX_LIGHT};
    use tesserae_core::mesh::Soup;
    use tesserae_core::{Chunk, ChunkLight, LitChunk, MaterialId, Tables, Voxel, mesh_chunk};

    fn watered() -> (Tables, MaterialId) {
        let tables = crate::server::fixture_tables();
        let water = tesserae_core::testgen::fixtures().water;
        (tables, water)
    }

    fn camera_app(eye: Vec3, streaming: StreamingSettings) -> App {
        let mut app = App::new();
        app.insert_resource(crate::server::world_state::SpawnPoint::for_tests(eye))
            .insert_resource(streaming)
            .init_resource::<FogSettings>()
            .init_resource::<WorldSettings>();
        app.world_mut().run_system_once(spawn_camera).unwrap();
        app
    }

    #[test]
    fn the_camera_and_the_water_refract_with_the_setting() {
        let mut app = App::new();
        app.insert_resource(Preferences::default())
            .init_resource::<Assets<ChunkMaterial>>();
        let blended = app
            .world_mut()
            .resource_mut::<Assets<ChunkMaterial>>()
            .add(ChunkMaterial {
                base: StandardMaterial::default(),
                extension: ChunkMaterialExtension::default(),
            });
        app.insert_resource(TerrainMaterial {
            opaque: Handle::default(),
            blended: blended.clone(),
            cutout: Handle::default(),
            opaque_untested: Handle::default(),
            cutout_untested: Handle::default(),
            drawn: Handle::default(),
        });
        app.world_mut().spawn((Camera3d::default(), MainCamera));
        let state = |app: &mut App| {
            app.world_mut().run_system_once(follow_refraction).unwrap();
            let copied = app
                .world_mut()
                .query_filtered::<Has<ScreenSpaceTransmission>, With<MainCamera>>()
                .single(app.world())
                .unwrap();
            let transmission = app
                .world()
                .resource::<Assets<ChunkMaterial>>()
                .get(&blended)
                .unwrap()
                .base
                .specular_transmission;
            (copied, transmission > 0.0)
        };
        assert_eq!(state(&mut app), (false, false), "off by default");
        app.world_mut()
            .resource_mut::<Preferences>()
            .water_refraction = true;
        assert_eq!(state(&mut app), (true, true));
        app.world_mut()
            .resource_mut::<Preferences>()
            .water_refraction = false;
        assert_eq!(state(&mut app), (false, false));
    }

    #[test]
    fn the_camera_is_where_it_is_placed_before_the_first_propagation() {
        let mut app = camera_app(Vec3::new(3.0, 4.0, 5.0), StreamingSettings::default());
        let (local, global) = app
            .world_mut()
            .query_filtered::<(&Transform, &GlobalTransform), With<MainCamera>>()
            .single(app.world())
            .unwrap();
        assert_eq!(global.translation(), local.translation);
        assert_ne!(global.translation(), Vec3::ZERO);
    }

    fn projection_of_main(app: &mut App) -> PerspectiveProjection {
        let projection = app
            .world_mut()
            .query_filtered::<&Projection, With<MainCamera>>()
            .single(app.world())
            .unwrap();
        let Projection::Perspective(p) = projection else {
            panic!("the camera is perspective");
        };
        p.clone()
    }

    #[test]
    fn one_camera_draws_every_level_clears_the_target_and_owns_the_ui() {
        let streaming = StreamingSettings::default();
        let mut app = camera_app(Vec3::ZERO, streaming);
        let cameras = app.world_mut().query::<&Camera>().iter(app.world()).count();
        assert_eq!(cameras, 1);
        let (camera, ui, layers) = {
            let mut query = app
                .world_mut()
                .query_filtered::<(&Camera, Has<IsDefaultUiCamera>, &RenderLayers), With<MainCamera>>();
            let (c, ui, l) = query.single(app.world()).unwrap();
            (c.clone(), ui, l.clone())
        };
        assert!(ui);
        assert!(matches!(camera.clear_color, ClearColorConfig::Default));
        for level in 0..level_count(&streaming) {
            assert!(layers.intersects(&layer_of(level)), "level {level}");
        }
    }

    #[test]
    fn the_projection_reaches_the_lod_distance_from_the_default_near_plane() {
        let streaming = StreamingSettings::default();
        let mut app = camera_app(Vec3::ZERO, streaming);
        let cell = WorldSettings::default().cell_size();
        let projection = projection_of_main(&mut app);
        assert!(projection.far >= streaming.lod_distance_m + cell);
        assert_eq!(projection.near, PerspectiveProjection::default().near);
    }

    #[test]
    fn the_camera_draws_and_reaches_every_level_the_ceiling_allows_while_low_streams_fewer() {
        let declared = crate::server::quality::DeclaredStreaming {
            ceiling: StreamingSettings {
                view_distance_m: 160.0,
                lod_distance_m: 8192.0,
                ..default()
            },
            low_reach_m: 3000.0,
        };
        let low = declared.low();
        let mut app = App::new();
        app.insert_resource(crate::server::world_state::SpawnPoint::for_tests(
            Vec3::ZERO,
        ))
        .insert_resource(low)
        .insert_resource(declared)
        .init_resource::<FogSettings>()
        .init_resource::<WorldSettings>();
        app.world_mut().run_system_once(spawn_camera).unwrap();

        assert_eq!((level_count(&low), level_count(&declared.ceiling)), (6, 7));
        let layers = app
            .world_mut()
            .query_filtered::<&RenderLayers, With<MainCamera>>()
            .single(app.world())
            .unwrap()
            .clone();
        assert!(layers.intersects(&layer_of(6)));
        assert!(projection_of_main(&mut app).far >= 8192.0);
        let fog = app
            .world_mut()
            .query_filtered::<&DistanceFog, With<MainCamera>>()
            .single(app.world())
            .unwrap()
            .clone();
        assert_same_fog(
            &fog::streamed_fog(&FogSettings::default(), &low, Some(&declared)),
            &fog,
        );
    }

    #[test]
    fn a_world_with_no_coarse_levels_still_has_a_far_plane_past_its_view() {
        let streaming = StreamingSettings {
            lod_distance_m: 100.0,
            ..default()
        };
        let mut app = camera_app(Vec3::ZERO, streaming);
        assert!(projection_of_main(&mut app).far > streaming.view_distance_m);
    }

    #[test]
    fn the_fog_is_derived_from_the_streaming_distances() {
        let streaming = StreamingSettings::default();
        let mut app = camera_app(Vec3::ZERO, streaming);
        let want = fog::streamed_fog(&FogSettings::default(), &streaming, None);
        let fog = app
            .world_mut()
            .query_filtered::<&DistanceFog, With<MainCamera>>()
            .single(app.world())
            .unwrap()
            .clone();
        assert_same_fog(&want, &fog);
    }

    fn assert_same_fog(a: &DistanceFog, b: &DistanceFog) {
        use bevy::pbr::FogFalloff::ExponentialSquared;
        assert_eq!(a.color, b.color);
        assert_eq!(a.directional_light_color, b.directional_light_color);
        assert_eq!(a.directional_light_exponent, b.directional_light_exponent);
        let (ExponentialSquared { density: da }, ExponentialSquared { density: db }) =
            (&a.falloff, &b.falloff)
        else {
            panic!(
                "{:?} and {:?} are not both exponential squared",
                a.falloff, b.falloff
            );
        };
        assert_eq!(da, db);
    }

    #[test]
    fn one_sun_lights_every_level_and_only_level_zero_casts() {
        let mut app = App::new();
        app.init_resource::<GlobalAmbientLight>();
        app.world_mut().run_system_once(spawn_light).unwrap();
        let mut suns = app.world_mut().query::<(
            &DirectionalLight,
            &RenderLayers,
            &bevy::light::CascadeShadowConfig,
        )>();
        let suns: Vec<_> = suns.iter(app.world()).collect();
        assert_eq!(
            suns.len(),
            1,
            "a second sun would light coarse terrain twice"
        );
        let (sun, layers, cascades) = suns[0];
        assert!(sun.shadow_maps_enabled);
        assert_eq!(*layers, RenderLayers::layer(NEAR_LAYER));
        assert_eq!(cascades.bounds, SUN_CASCADE_BOUNDS);
    }

    /// Bevy's diffuse terms at its default Exposure, per unit albedo: the sun's
    /// Lambert on a top face, and the ambient's `EnvBRDFApprox` at roughness 1.
    fn top_face_light(app: &mut App) -> (f32, f32) {
        let exposure = bevy::camera::Exposure::default().exposure();
        let (sun, place) = app
            .world_mut()
            .query::<(&DirectionalLight, &Transform)>()
            .single(app.world())
            .unwrap();
        let n_dot_l = place.back().dot(Vec3::Y);
        let sun = sun.illuminance * exposure * n_dot_l / std::f32::consts::PI;
        let sky = app.world().resource::<GlobalAmbientLight>().brightness * exposure * 0.45;
        (sun, sky)
    }

    #[test]
    fn sun_and_sky_keep_a_sunlit_snow_top_under_the_tonemappers_shoulder() {
        let mut app = App::new();
        app.init_resource::<GlobalAmbientLight>();
        app.world_mut().run_system_once(spawn_light).unwrap();
        let (sun, sky) = top_face_light(&mut app);
        // Snow is about 90% value, 0.79 in linear albedo; measured on `cold-ground`,
        // 1.3 before the tonemapper is about 85% value after it.
        assert!(0.79 * (sun + sky) < 1.35, "snow top {}", 0.79 * (sun + sky));
        assert!(sun > sky, "the sun still casts a shadow you can see");
        assert!(
            sky > 0.5 * sun,
            "shade under a canopy is not black: {sky} of {sun}"
        );
    }

    /// `MinimalPlugins` rather than `DefaultPlugins`: these systems only need
    /// assets and messages, and `DefaultPlugins` wants a window.
    fn app() -> App {
        app_with_palette(None)
    }

    fn app_with_palette(palette: Option<crate::content::MaterialPalette>) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<ChunkMaterial>()
            .init_asset::<ShaderBuffer>()
            .init_resource::<WorldSettings>()
            .init_resource::<StreamingSettings>()
            .init_resource::<ChunkEntities>()
            .add_message::<ChunkMeshReady>()
            .add_message::<ChunkUnloaded>()
            .add_message::<LodMeshReady>()
            .add_message::<LodUnloaded>()
            .add_message::<crate::content::MaterialPalette>()
            .add_message::<crate::content::MaterialWaterLooks>()
            .add_message::<crate::content::MaterialSway>()
            .add_message::<crate::content::WorldWind>()
            .add_systems(Startup, add_material);
        add_view_systems(&mut app);
        // The mesh systems take the dev-only counter as a `ResMut`, so without
        // it they fail parameter validation instead of running.
        #[cfg(any(feature = "dev", feature = "profiling"))]
        app.init_resource::<crate::cost::MainThreadCost>();
        if let Some(palette) = palette {
            app.world_mut().write_message(palette);
        }
        app.update();
        app
    }

    #[test]
    fn terrain_takes_the_face_array_item_models_the_atlas_and_both_clear_removed_rows() {
        use crate::client::{
            edit::Holding,
            material_textures::{self, Textures},
        };
        use crate::content::{MaterialTexture, MaterialTextures};
        use tesserae_mods::TileVariation::Fixed;
        let mut app = app();
        app.init_asset::<Image>()
            .add_plugins(material_textures::plugin);
        app.world_mut().write_message(MaterialTextures(vec![
            MaterialTexture::new(23, vec![255; tesserae_mods::MATERIAL_TEXTURE_BYTES], Fixed),
            MaterialTexture::new(63, vec![120; tesserae_mods::MATERIAL_TEXTURE_BYTES], Fixed),
        ]));
        app.update();
        let held = Holding::solid(23, 0);
        let first = app.world().resource::<Textures>().texture(held).unwrap();
        let faces = app.world().resource::<Textures>().faces().unwrap().clone();
        assert_ne!(faces, first);
        use crate::render::{chunk_material::FLAME_SLOT, texture_atlas::face_word};
        let word = |extension: &crate::render::chunk_material::ChunkMaterialExtension,
                    slot: usize| extension.face_words[slot / 4][slot % 4];
        let terrain = app.world().resource::<TerrainMaterial>();
        let materials = app.world().resource::<Assets<ChunkMaterial>>();
        for handle in terrain.all() {
            let extension = &materials.get(handle).unwrap().extension;
            assert_eq!(extension.texture.as_ref(), Some(&faces));
            // Slot order: each slot's three identical faces share one layer.
            assert_eq!(word(extension, 23), face_word([0; 3], Fixed));
            assert_eq!(word(extension, 63), face_word([1; 3], Fixed));
            assert_eq!(word(extension, FLAME_SLOT), face_word([2; 3], Fixed));
            assert_eq!(word(extension, 24), 0);
        }
        let item = app
            .world()
            .resource::<Textures>()
            .material(held, Vec4::ONE, false);
        assert_eq!(item.base_color_texture, Some(first.clone()));
        assert_eq!(app.world().resource::<Assets<Image>>().len(), 2);
        app.world_mut().write_message(MaterialTextures(Vec::new()));
        app.update();
        assert!(app.world().resource::<Textures>().texture(held).is_none());
        for old in [first.id(), faces.id()] {
            assert!(app.world().resource::<Assets<Image>>().get(old).is_none());
        }
        let terrain = app.world().resource::<TerrainMaterial>();
        let materials = app.world().resource::<Assets<ChunkMaterial>>();
        for handle in terrain.all() {
            let extension = &materials.get(handle).unwrap().extension;
            assert_eq!(word(extension, 23), 0);
            assert_eq!(word(extension, FLAME_SLOT), face_word([0; 3], Fixed));
        }
    }

    #[test]
    fn the_palette_message_reaches_every_terrain_material_uniform() {
        let app = app_with_palette(Some(crate::content::MaterialPalette(vec![(
            8,
            [64, 128, 192, 128],
        )])));
        let terrain = app.world().resource::<TerrainMaterial>();
        let materials = app.world().resource::<Assets<ChunkMaterial>>();
        let expected = Color::srgba(64.0 / 255.0, 128.0 / 255.0, 192.0 / 255.0, 128.0 / 255.0)
            .to_linear()
            .to_vec4();
        for handle in terrain.all() {
            let palette = materials.get(handle).unwrap().extension.palette;
            assert_eq!(palette[8], expected);
            assert_eq!(palette[9], Vec4::new(1.0, 0.0, 1.0, 1.0));
        }
    }

    #[test]
    fn the_water_look_message_marks_exactly_its_slots_as_water() {
        use crate::content::{MaterialWaterLooks, WaterLook};
        use crate::render::water::ROWS_PER_SLOT;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<ChunkMaterial>()
            .init_asset::<ShaderBuffer>()
            .init_asset::<Image>()
            .add_message::<crate::content::MaterialPalette>()
            .add_message::<MaterialWaterLooks>()
            .add_message::<crate::content::MaterialSway>()
            .add_systems(Startup, add_material);
        app.world_mut()
            .write_message(MaterialWaterLooks(vec![(5, WaterLook::PURE)]));
        app.update();
        let terrain = app.world().resource::<TerrainMaterial>();
        let materials = app.world().resource::<Assets<ChunkMaterial>>();
        for handle in terrain.all() {
            let extension = &materials.get(handle).unwrap().extension;
            let water: Vec<usize> = (0..=crate::render::chunk_material::PALETTE_LEN)
                .filter(|slot| extension.water[slot * ROWS_PER_SLOT].w == 1.0)
                .collect();
            assert_eq!(water, [5]);
            assert!(extension.water_normals.is_some() && extension.water_foam.is_some());
        }
    }

    /// Whether the materials discard a level-`level` upward face at `point`,
    /// read the way the shader reads it.
    fn cuts_at(app: &App, level: u32, point: Vec3) -> bool {
        cuts_facing(app, level, point, Vec3::Y)
    }

    /// `cuts_at` for a face of any orientation: the Chunk asked about is the one
    /// behind the face, so its normal decides which side of a boundary it is on.
    /// All three materials read one buffer, so all three answer alike.
    fn cuts_facing(app: &App, level: u32, point: Vec3, normal: Vec3) -> bool {
        let terrain = app.world().resource::<TerrainMaterial>();
        let materials = app.world().resource::<Assets<ChunkMaterial>>();
        for handle in terrain.all() {
            assert_eq!(
                materials.get(handle).unwrap().extension.drawn,
                terrain.drawn,
                "every material reads the one record"
            );
        }
        let buffer = app
            .world()
            .resource::<Assets<ShaderBuffer>>()
            .get(&terrain.drawn)
            .unwrap();
        crate::client::drawn_mask::finer_drawn(
            buffer.cast_slice::<u32>().unwrap(),
            level,
            point,
            normal,
        )
    }

    /// Which material an opaque Chunk draws with, if it is drawn at all.
    fn coverage_tested(app: &mut App, level: u32, coord: ChunkCoord) -> Option<bool> {
        let entity = entity_at(app, level, coord)?;
        let world = app.world();
        if world.get::<Visibility>(entity) == Some(&Visibility::Hidden) {
            return None;
        }
        let handle = &world.get::<MeshMaterial3d<ChunkMaterial>>(entity)?.0;
        let materials = world.resource::<Assets<ChunkMaterial>>();
        Some(materials.get(handle)?.extension.coverage_test)
    }

    #[test]
    fn untested_materials_differ_from_the_tested_ones_only_in_the_test() {
        let app = app();
        let terrain = app.world().resource::<TerrainMaterial>();
        let materials = app.world().resource::<Assets<ChunkMaterial>>();
        for (tested, untested) in [
            (&terrain.opaque, &terrain.opaque_untested),
            (&terrain.cutout, &terrain.cutout_untested),
        ] {
            let (a, b) = (
                materials.get(tested).unwrap(),
                materials.get(untested).unwrap(),
            );
            assert!(a.extension.coverage_test && !b.extension.coverage_test);
            assert_eq!(a.base.alpha_mode, b.base.alpha_mode);
            assert_eq!(a.extension.drawn, b.extension.drawn);
        }
        assert!(
            materials
                .get(&terrain.blended)
                .unwrap()
                .extension
                .coverage_test
        );
    }

    #[test]
    fn level_zero_is_drawn_without_the_coverage_test() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, geometry());
        assert_eq!(coverage_tested(&mut app, 0, coord), Some(false));
    }

    #[test]
    fn a_coarse_chunk_takes_the_test_only_while_finer_levels_draw_part_of_it() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coarse = ChunkCoord::new(0, 0, 0);
        send_coarse(&mut app, 1, coarse, geometry());
        assert_eq!(
            coverage_tested(&mut app, 1, coarse),
            Some(false),
            "uncovered"
        );

        let children: Vec<_> = coarse.children().collect();
        send_mesh(&mut app, children[0], geometry());
        assert_eq!(coverage_tested(&mut app, 1, coarse), Some(true), "partly");

        for &child in &children[1..7] {
            send_mesh(&mut app, child, geometry());
        }
        assert_eq!(coverage_tested(&mut app, 1, coarse), Some(true));
        // An empty mesh covers its region too.
        send_mesh(&mut app, children[7], tesserae_core::ChunkMesh::default());
        assert_eq!(coverage_tested(&mut app, 1, coarse), None, "wholly: hidden");
        assert!(entity_at(&app, 1, coarse).is_some(), "but kept");

        app.world_mut()
            .write_message(ChunkUnloaded { coord: children[3] });
        app.update();
        // Far from the camera, an unloaded child is released at once.
        assert_eq!(
            coverage_tested(&mut app, 1, coarse),
            Some(true),
            "part again"
        );
        for &child in &children {
            app.world_mut()
                .write_message(ChunkUnloaded { coord: child });
        }
        app.update();
        assert_eq!(
            coverage_tested(&mut app, 1, coarse),
            Some(false),
            "uncovered again"
        );
    }

    #[test]
    fn a_coarse_chunk_landing_under_drawn_children_is_hidden_as_it_lands() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coarse = ChunkCoord::new(0, 0, 0);
        for child in coarse.children() {
            send_mesh(&mut app, child, geometry());
        }
        send_coarse(&mut app, 1, coarse, geometry());
        assert!(entity_at(&app, 1, coarse).is_some());
        assert_eq!(coverage_tested(&mut app, 1, coarse), None);
    }

    /// Past every level's mesh extent, so nothing retained survives.
    const FAR_M: Vec3 = Vec3::new(1.0e7, 0.0, 1.0e7);

    #[test]
    fn coarse_water_is_cut_exactly_where_the_finer_level_has_delivered_its_chunk() {
        let mut app = app();
        let world = *app.world().resource::<WorldSettings>();
        let inside = |coord: ChunkCoord, level: u32| {
            world.chunk_origin_at(coord, level) + Vec3::splat(world.cell_size_at(level) / 2.0)
        };
        let (a, b, c) = (
            ChunkCoord::new(0, 0, 0),
            ChunkCoord::new(1, 0, 0),
            ChunkCoord::new(2, 0, 0),
        );
        send_mesh(&mut app, a, geometry());
        send_mesh(&mut app, c, geometry());
        // An empty mesh is still the finer level's answer for that space.
        send_mesh(
            &mut app,
            ChunkCoord::new(0, 1, 0),
            tesserae_core::ChunkMesh::default(),
        );
        assert!(cuts_at(&app, 1, inside(a, 0)));
        assert!(cuts_at(&app, 1, inside(c, 0)));
        assert!(cuts_at(&app, 1, inside(ChunkCoord::new(0, 1, 0), 0)));
        assert!(
            !cuts_at(&app, 1, inside(b, 0)),
            "inside the window, not sent"
        );
        assert!(
            !cuts_at(&app, 1, inside(ChunkCoord::new(9, 0, 0), 0)),
            "outside it"
        );

        put_eye(&mut app, FAR_M);
        app.world_mut().write_message(ChunkUnloaded { coord: a });
        app.update();
        assert!(!cuts_at(&app, 1, inside(a, 0)), "unloaded and released");

        send_coarse(&mut app, 1, a, geometry());
        assert!(cuts_at(&app, 2, inside(a, 1)), "level 2 asks level 1");
        assert!(!cuts_at(&app, 1, inside(a, 1) + Vec3::splat(40.0)));
    }

    #[test]
    fn coarse_water_is_discarded_where_any_finer_level_draws_and_only_there() {
        let mut app = app();
        let world = *app.world().resource::<WorldSettings>();
        let inside = |coord: ChunkCoord| {
            world.chunk_origin_at(coord, 0) + Vec3::splat(world.cell_size_at(0) / 2.0)
        };
        // Level 2's Chunk at the origin spans level-0 Chunks 0..4 on each axis;
        // level 1 draws none of it.
        send_coarse(&mut app, 2, ChunkCoord::new(0, 0, 0), blended_geometry());
        let sent = [ChunkCoord::new(0, 0, 0), ChunkCoord::new(3, 1, 2)];
        for coord in sent {
            send_mesh(&mut app, coord, blended_geometry());
        }
        for x in 0..4 {
            for y in 0..4 {
                for z in 0..4 {
                    let coord = ChunkCoord::new(x, y, z);
                    assert_eq!(
                        cuts_at(&app, 2, inside(coord)),
                        sent.contains(&coord),
                        "{coord:?}"
                    );
                }
            }
        }
    }

    /// Ticket 17: `level_the_water` puts a coarse water surface at level 0's own
    /// height, which a Mod's water level can place exactly on a Chunk boundary.
    #[test]
    fn a_face_on_a_chunk_boundary_asks_the_chunk_whose_mesh_holds_it() {
        let mut app = app();
        let world = *app.world().resource::<WorldSettings>();
        let sent = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, sent, geometry());
        let cell_m = world.cell_size_at(0);
        let boundary = world.chunk_origin_at(ChunkCoord::new(0, 1, 0), 0)
            + Vec3::new(cell_m / 2.0, 0.0, cell_m / 2.0);
        assert!(
            cuts_facing(&app, 1, boundary, Vec3::Y),
            "an upward face there is the sent Chunk's own top"
        );
        assert!(
            !cuts_facing(&app, 1, boundary, Vec3::NEG_Y),
            "a downward face there belongs to the Chunk above, which was not sent"
        );
    }

    #[test]
    fn level_zero_is_never_discarded() {
        let mut app = app();
        send_mesh(&mut app, ChunkCoord::new(0, 0, 0), geometry());
        assert!(cuts_at(&app, 1, Vec3::splat(16.0)));
        assert!(!cuts_at(&app, 0, Vec3::splat(16.0)));
    }

    fn mask_has(app: &App, level: u32, coord: ChunkCoord) -> bool {
        let terrain = app.world().resource::<TerrainMaterial>();
        let buffer = app
            .world()
            .resource::<Assets<ShaderBuffer>>()
            .get(&terrain.drawn)
            .unwrap();
        crate::client::drawn_mask::cover_at(
            buffer.cast_slice::<u32>().unwrap(),
            level,
            IVec3::new(coord.x, coord.y, coord.z),
        ) & crate::client::drawn_mask::ALL
            != 0
    }

    fn unload_coarse(app: &mut App, level: u32, coord: ChunkCoord) {
        app.world_mut().write_message(LodUnloaded { level, coord });
        app.update();
    }

    #[test]
    fn a_coarse_chunk_the_server_unloads_is_drawn_until_all_eight_children_land() {
        let mut app = app();
        put_eye(&mut app, Vec3::ZERO);
        let coarse = ChunkCoord::new(0, 0, 0);
        send_coarse(&mut app, 1, coarse, geometry());
        unload_coarse(&mut app, 1, coarse);
        assert!(entity_at(&app, 1, coarse).is_some(), "retained");
        assert!(mask_has(&app, 1, coarse));

        let children: Vec<_> = coarse.children().collect();
        for &child in &children[..7] {
            send_mesh(&mut app, child, geometry());
        }
        assert!(entity_at(&app, 1, coarse).is_some(), "one child is missing");
        // An empty mesh is the finer level's answer too.
        send_mesh(&mut app, children[7], tesserae_core::ChunkMesh::default());
        assert_eq!(entity_at(&app, 1, coarse), None, "released");
        assert!(mask_has(&app, 1, coarse), "its children cover it");
    }

    #[test]
    fn a_coarse_chunk_is_covered_by_children_that_are_themselves_covered() {
        let mut app = app();
        put_eye(&mut app, Vec3::ZERO);
        let coarse = ChunkCoord::new(0, 0, 0);
        send_coarse(&mut app, 2, coarse, geometry());
        unload_coarse(&mut app, 2, coarse);
        let level_one: Vec<_> = coarse.children().collect();
        for &child in &level_one[1..] {
            send_coarse(&mut app, 1, child, geometry());
        }
        for grandchild in level_one[0].children() {
            assert!(entity_at(&app, 2, coarse).is_some());
            send_mesh(&mut app, grandchild, geometry());
        }
        assert_eq!(entity_at(&app, 2, coarse), None);
    }

    #[test]
    fn a_finer_chunk_the_server_unloads_is_drawn_until_a_coarser_one_covers_it() {
        let mut app = app();
        put_eye(&mut app, Vec3::ZERO);
        let fine = ChunkCoord::new(5, 0, -3);
        send_mesh(&mut app, fine, geometry());
        app.world_mut().write_message(ChunkUnloaded { coord: fine });
        app.update();
        assert!(entity_for(&app, fine).is_some(), "retained");
        assert!(mask_has(&app, 0, fine));

        send_coarse(&mut app, 2, ChunkCoord::new(1, 0, -1), geometry());
        assert_eq!(entity_for(&app, fine), None, "its grandparent covers it");
        assert!(!mask_has(&app, 0, fine), "in the same frame");
        assert!(mask_has(&app, 2, ChunkCoord::new(1, 0, -1)));
    }

    #[test]
    fn a_level_a_new_curve_drops_is_drawn_until_the_finer_levels_cover_it() {
        let mut app = app();
        put_eye(&mut app, Vec3::ZERO);
        let coarse = ChunkCoord::new(0, 0, 0);
        send_coarse(&mut app, 5, coarse, geometry());
        unload_coarse(&mut app, 5, coarse);
        let high =
            crate::server::quality::QualityCurve::HIGH.applied_to(StreamingSettings::default());
        assert_eq!(level_count(&high), 5, "level 5 is dropped");
        app.insert_resource(high);
        app.update();
        assert!(entity_at(&app, 5, coarse).is_some(), "retained");

        for child in coarse.children() {
            send_coarse(&mut app, 4, child, geometry());
        }
        assert_eq!(entity_at(&app, 5, coarse), None, "covered");
    }

    #[test]
    fn a_retained_chunk_sent_again_is_delivered_and_kept() {
        let mut app = app();
        put_eye(&mut app, Vec3::ZERO);
        let coord = ChunkCoord::new(0, 0, 0);
        send_coarse(&mut app, 1, coord, geometry());
        unload_coarse(&mut app, 1, coord);
        send_coarse(&mut app, 1, coord, geometry());
        for child in coord.children() {
            send_mesh(&mut app, child, geometry());
        }
        assert!(
            entity_at(&app, 1, coord).is_some(),
            "delivered, not retained"
        );
    }

    #[test]
    fn a_teleport_releases_every_retained_mesh() {
        let mut app = app();
        put_eye(&mut app, Vec3::ZERO);
        send_mesh(&mut app, ChunkCoord::new(0, 0, 0), both_layers());
        send_coarse(&mut app, 1, ChunkCoord::new(4, 0, 0), both_layers());
        send_coarse(&mut app, 3, ChunkCoord::new(0, 0, 1), geometry());
        let world = app.world_mut();
        world.write_message(ChunkUnloaded {
            coord: ChunkCoord::new(0, 0, 0),
        });
        world.write_message(LodUnloaded {
            level: 1,
            coord: ChunkCoord::new(4, 0, 0),
        });
        world.write_message(LodUnloaded {
            level: 3,
            coord: ChunkCoord::new(0, 0, 1),
        });
        app.update();
        assert_eq!(drawn(&mut app), 5, "nothing covers them yet");
        put_eye(&mut app, FAR_M);
        assert_eq!(drawn(&mut app), 0);
        assert_eq!(app.world().resource::<QuadBuffer>().used(), 0);
        assert!(app.world().resource::<ChunkEntities>().retained.is_empty());
    }

    /// Two panes of glass one behind the other along z, in one Chunk.
    fn two_panes() -> tesserae_core::ChunkMesh {
        let mut c = Chunk::air();
        c.set(
            5,
            5,
            5,
            Voxel::cube(tesserae_core::testgen::fixtures().glass),
        );
        c.set(
            5,
            5,
            10,
            Voxel::cube(tesserae_core::testgen::fixtures().glass),
        );
        let air = Chunk::air();
        let sky = ChunkLight::filled(Light::new(MAX_LIGHT, 0));
        mesh_chunk(
            LitChunk::new(&c, &sky),
            [Some(LitChunk::new(&air, &sky)); 6],
            &crate::server::fixture_tables(),
        )
    }

    /// Two pools side by side along x in a stone basin: two water quads in one
    /// plane, facing up, and nothing else blended.
    fn two_pools() -> tesserae_core::ChunkMesh {
        let (tables, water) = watered();
        let mut c = Chunk::air();
        for x in 0..=12 {
            for z in 0..=6 {
                c.set(
                    x,
                    4,
                    z,
                    Voxel::cube(tesserae_core::testgen::fixtures().ground.rock),
                );
                let rim = x == 0 || x == 6 || x == 12 || z == 0 || z == 6;
                c.set(
                    x,
                    5,
                    z,
                    Voxel::cube(if rim {
                        tesserae_core::testgen::fixtures().ground.rock
                    } else {
                        water
                    }),
                );
            }
        }
        let air = Chunk::air();
        let sky = ChunkLight::filled(Light::new(MAX_LIGHT, 0));
        let mesh = mesh_chunk(
            LitChunk::new(&c, &sky),
            [Some(LitChunk::new(&air, &sky)); 6],
            &tables,
        );
        assert_eq!(mesh.blended.quad_count(), 2, "the fixture is two pools");
        mesh
    }

    fn put_eye(app: &mut App, eye: Vec3) {
        let existing = app
            .world_mut()
            .query_filtered::<Entity, With<MainCamera>>()
            .iter(app.world())
            .next();
        let transform = GlobalTransform::from_translation(eye);
        match existing {
            Some(camera) => {
                app.world_mut().entity_mut(camera).insert(transform);
            }
            None => {
                app.world_mut().spawn((MainCamera, transform));
            }
        }
        app.update();
    }

    fn geometry() -> tesserae_core::ChunkMesh {
        let solid = Chunk::filled(Voxel::cube(tesserae_core::testgen::fixtures().ground.rock));
        let air = Chunk::air();
        let dark = ChunkLight::dark();
        let sky = ChunkLight::filled(Light::new(MAX_LIGHT, 0));
        let mut neighbors = [Some(LitChunk::new(&solid, &dark)); 6];
        neighbors[0] = Some(LitChunk::new(&air, &sky));
        let mesh = mesh_chunk(
            LitChunk::new(&solid, &dark),
            neighbors,
            &crate::server::fixture_tables(),
        );
        assert!(!mesh.is_empty(), "the fixture must have geometry");
        mesh
    }

    /// A Chunk of water beside open sky: all of its geometry is blended.
    fn blended_geometry() -> tesserae_core::ChunkMesh {
        let (tables, water) = watered();
        let water = Chunk::filled(Voxel::cube(water));
        let air = Chunk::air();
        let dark = ChunkLight::dark();
        let sky = ChunkLight::filled(Light::new(MAX_LIGHT, 0));
        let mut neighbors = [Some(LitChunk::new(&water, &dark)); 6];
        neighbors[0] = Some(LitChunk::new(&air, &sky));
        let mesh = mesh_chunk(LitChunk::new(&water, &dark), neighbors, &tables);
        assert!(mesh.opaque.is_empty(), "the fixture must be all blended");
        assert!(!mesh.blended.is_empty(), "the fixture must have geometry");
        mesh
    }

    /// Stone and water in one Chunk, so both layers have geometry.
    fn both_layers() -> tesserae_core::ChunkMesh {
        tesserae_core::ChunkMesh {
            blended: blended_geometry().blended,
            ..geometry()
        }
    }

    fn ready(coord: ChunkCoord, mesh: tesserae_core::ChunkMesh) -> ChunkMeshReady {
        ChunkMeshReady {
            coord,
            mesh,
            #[cfg(any(feature = "dev", feature = "profiling"))]
            connectivity: tesserae_core::visibility::Connectivity::ALL,
        }
    }

    fn send_mesh(app: &mut App, coord: ChunkCoord, mesh: tesserae_core::ChunkMesh) {
        app.world_mut().write_message(ready(coord, mesh));
        settle(app);
    }

    fn send_coarse(app: &mut App, level: u32, coord: ChunkCoord, mesh: tesserae_core::ChunkMesh) {
        app.world_mut()
            .write_message(LodMeshReady { level, coord, mesh });
        settle(app);
    }

    /// Updates until every mesh in flight has landed.
    fn settle(app: &mut App) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            app.update();
            if app.world().resource::<Building>().in_flight.is_empty() {
                return;
            }
            assert!(std::time::Instant::now() < deadline, "a build never ends");
            std::thread::yield_now();
        }
    }

    fn hold_builds(app: &App) -> std::sync::Arc<crate::server::Gate> {
        let gate = std::sync::Arc::clone(&app.world().resource::<Building>().hold);
        gate.hold();
        gate
    }

    #[test]
    fn a_mesh_in_flight_is_marked_drawn_in_the_frame_its_entity_lands() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        let gate = hold_builds(&app);
        app.world_mut().write_message(ready(coord, geometry()));
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(entity_for(&app, coord), None);
        assert!(
            !mask_has(&app, 0, coord),
            "a coarser level still draws here"
        );

        gate.release();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while entity_for(&app, coord).is_none() {
            assert!(std::time::Instant::now() < deadline, "never landed");
            app.update();
            assert_eq!(mask_has(&app, 0, coord), entity_for(&app, coord).is_some());
        }
    }

    /// Released when its children are drawn, not when they are sent: between
    /// the two, nothing would draw its region.
    #[test]
    fn a_retained_coarse_chunk_is_drawn_until_its_children_land() {
        let mut app = app();
        put_eye(&mut app, Vec3::ZERO);
        let coarse = ChunkCoord::new(0, 0, 0);
        send_coarse(&mut app, 1, coarse, geometry());
        unload_coarse(&mut app, 1, coarse);
        let gate = hold_builds(&app);
        for child in coarse.children() {
            app.world_mut().write_message(ready(child, geometry()));
        }
        app.update();
        app.update();
        assert!(entity_at(&app, 1, coarse).is_some());
        assert!(mask_has(&app, 1, coarse));
        assert!(coarse.children().all(|child| !mask_has(&app, 0, child)));

        gate.release();
        settle(&mut app);
        assert_eq!(entity_at(&app, 1, coarse), None);
        assert!(coarse.children().all(|child| mask_has(&app, 0, child)));
    }

    #[test]
    fn a_mesh_still_in_flight_when_its_chunk_unloads_never_lands() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coord = ChunkCoord::new(2, 0, -1);
        let gate = hold_builds(&app);
        app.world_mut().write_message(ready(coord, geometry()));
        app.update();
        app.world_mut().write_message(ChunkUnloaded { coord });
        app.update();

        gate.release();
        settle(&mut app);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(entity_for(&app, coord), None);
        assert!(!mask_has(&app, 0, coord));
        assert_eq!(app.world().resource::<QuadBuffer>().used(), 0);
    }

    fn entity_at(app: &App, level: u32, coord: ChunkCoord) -> Option<Entity> {
        app.world()
            .resource::<ChunkEntities>()
            .opaque
            .get(&(level, coord))
            .copied()
    }

    fn blended_at(app: &App, level: u32, coord: ChunkCoord) -> Option<Entity> {
        app.world()
            .resource::<ChunkEntities>()
            .blended
            .get(&(level, coord))
            .copied()
    }

    fn entity_for(app: &App, coord: ChunkCoord) -> Option<Entity> {
        entity_at(app, 0, coord)
    }

    /// The words `entity`'s range holds in the quad buffer.
    fn held(app: &App, entity: Entity) -> u32 {
        app.world().get::<ChunkQuads>(entity).unwrap().words().len() as u32
    }

    fn queued(app: &App) -> usize {
        app.world().resource::<QuadBuffer>().queued()
    }

    fn drawn(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<Entity, With<Mesh3d>>()
            .iter(app.world())
            .count()
    }

    /// What the shader draws for `entity`, read from the quad buffer as the
    /// GPU would hold it, through its bucket's vertices and indices, the
    /// padding left out.
    fn decoded(app: &App, entity: Entity) -> Soup {
        let world = app.world();
        let tag = world.get::<MeshTag>(entity).expect("a Chunk layer").value;
        let buffer = &world.resource::<QuadBuffer>().mirror;
        let handle = &world.get::<Mesh3d>(entity).unwrap().0;
        let mesh = world.resource::<Assets<Mesh>>().get(handle).unwrap();
        let vertices: Vec<_> = (0..mesh.count_vertices() as u32)
            .map(|vertex| expand(buffer, tag, vertex))
            .collect();
        let drawn = vertices.iter().take_while(|v| v.is_some()).count();
        assert!(vertices[drawn..].iter().all(Option::is_none));
        let mut soup = Soup::default();
        for expanded in vertices.into_iter().flatten() {
            soup.positions.push(expanded.corner.position);
            soup.normals.push(expanded.corner.normal);
            soup.uvs.push(expanded.corner.uv);
            soup.materials.push(expanded.material);
            soup.light.push(expanded.light);
        }
        soup.indices = mesh
            .indices()
            .unwrap()
            .iter()
            .take_while(|&i| i < drawn)
            .map(|i| i as u32)
            .collect();
        soup
    }

    /// In metres from the entity's origin.
    fn positions(app: &App, entity: Entity) -> Vec<[f32; 3]> {
        let scale = app.world().get::<Transform>(entity).unwrap().scale;
        decoded(app, entity)
            .positions
            .iter()
            .map(|p| (Vec3::from(*p) * scale).to_array())
            .collect()
    }

    #[test]
    fn a_chunk_with_only_blended_geometry_is_drawn() {
        let mut app = app();
        send_mesh(&mut app, ChunkCoord::new(0, 0, 0), blended_geometry());
        assert_eq!(drawn(&mut app), 1);
    }

    #[test]
    fn a_chunk_with_both_layers_is_two_entities_and_one_with_only_opaque_is_one() {
        let mut app = app();
        send_mesh(&mut app, ChunkCoord::new(0, 0, 0), both_layers());
        assert_eq!(drawn(&mut app), 2);
        send_mesh(&mut app, ChunkCoord::new(1, 0, 0), geometry());
        assert_eq!(drawn(&mut app), 3, "no blended Voxel is still one entity");
    }

    #[test]
    fn a_blended_entity_is_placed_scaled_tagged_and_layered_like_the_opaque_one() {
        let mut app = app();
        let coord = ChunkCoord::new(3, -1, 2);
        send_mesh(&mut app, coord, both_layers());
        send_coarse(&mut app, 2, coord, both_layers());
        for level in [0, 2] {
            let opaque = entity_at(&app, level, coord).unwrap();
            let blended = blended_at(&app, level, coord).expect("a blended entity");
            assert_ne!(opaque, blended);
            let world = app.world();
            assert_eq!(
                world.get::<Transform>(blended),
                world.get::<Transform>(opaque),
                "level {level}"
            );
            assert_eq!(world.get::<ChunkCoord>(blended), Some(&coord));
            assert_eq!(world.get::<ChunkQuads>(blended).unwrap().level(), level);
            assert_eq!(
                world.get::<RenderLayers>(blended),
                Some(&layer_of(level)),
                "the level's camera draws it, or the mask and the sun miss it"
            );
        }
        // A coarse Voxel is bigger, so the same layer spans more metres.
        let extent = |app: &App, entity| {
            let max = |p: Vec<[f32; 3]>| p.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
            max(positions(app, entity))
        };
        let near = extent(&app, blended_at(&app, 0, coord).unwrap());
        let far = extent(&app, blended_at(&app, 2, coord).unwrap());
        assert_eq!(far, near * 4.0);
    }

    #[test]
    fn blended_surfaces_cast_no_shadow_and_opaque_ones_still_do() {
        use bevy::light::NotShadowCaster;
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, both_layers());
        send_mesh(&mut app, ChunkCoord::new(1, 0, 0), blended_geometry());
        let world = app.world();
        for blended in [
            blended_at(&app, 0, coord).unwrap(),
            blended_at(&app, 0, ChunkCoord::new(1, 0, 0)).unwrap(),
        ] {
            assert!(world.get::<NotShadowCaster>(blended).is_some());
        }
        assert!(
            world
                .get::<NotShadowCaster>(entity_for(&app, coord).unwrap())
                .is_none()
        );
    }

    #[test]
    fn moving_inside_one_cell_of_the_meshs_planes_never_reindexes() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        put_eye(&mut app, Vec3::new(5.5, 5.5, 8.4));
        send_mesh(&mut app, coord, two_panes());
        let before = queued(&app);
        // Between the panes and inside their x and y span, where a nearest-centre
        // order would change and the separating planes' cannot.
        for z in [8.0, 7.2, 9.6] {
            put_eye(&mut app, Vec3::new(5.4, 5.6, z));
        }
        assert_eq!(queued(&app), before, "no record was rewritten");
    }

    /// One drawn quad of a blended mesh, axis-aligned, in the entity's metres.
    struct DrawnQuad {
        axis: usize,
        plane: f32,
        min: Vec3,
        max: Vec3,
        normal: Vec3,
    }

    /// The blended mesh's quads in the order the GPU draws them.
    fn drawn_quads(app: &App, entity: Entity) -> Vec<DrawnQuad> {
        let positions = positions(app, entity);
        let Soup {
            normals, indices, ..
        } = decoded(app, entity);
        indices
            .chunks(6)
            .map(|quad| {
                let corners: Vec<Vec3> = quad
                    .iter()
                    .map(|&i| Vec3::from(positions[i as usize]))
                    .collect();
                let normal = Vec3::from(normals[quad[0] as usize]);
                let axis = (0..3).find(|&a| normal[a] != 0.0).unwrap();
                let min = corners.iter().copied().fold(Vec3::MAX, Vec3::min);
                let max = corners.iter().copied().fold(Vec3::MIN, Vec3::max);
                DrawnQuad {
                    axis,
                    plane: min[axis],
                    min,
                    max,
                    normal,
                }
            })
            .collect()
    }

    /// Rays from `eye` towards `target` that meet two blended quads drawn in the
    /// wrong order: the nearer one first, so the farther one blends over it.
    /// Back faces are culled, as `StandardMaterial` does.
    fn rays_drawn_out_of_order(quads: &[DrawnQuad], eye: Vec3, target: Vec3) -> usize {
        let forward = (target - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let n = 96;
        let half = 30f32.to_radians().tan();
        let mut wrong = 0;
        for py in 0..n {
            for px in 0..n {
                let sx = (px as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let sy = (py as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let d = (forward + sx * half * right + sy * half * up).normalize();
                let hits: Vec<f32> = quads
                    .iter()
                    .map(|q| {
                        if q.normal.dot(d) >= 0.0 || d[q.axis] == 0.0 {
                            return f32::NAN;
                        }
                        let t = (q.plane - eye[q.axis]) / d[q.axis];
                        let p = eye + t * d;
                        let inside = (0..3)
                            .filter(|&a| a != q.axis)
                            .all(|a| p[a] > q.min[a] && p[a] < q.max[a]);
                        if t > 0.0 && inside { t } else { f32::NAN }
                    })
                    .collect();
                let drawn: Vec<f32> = hits.into_iter().filter(|t| !t.is_nan()).collect();
                // In draw order, every later hit must be nearer.
                let farther_later =
                    (0..drawn.len()).any(|i| drawn[i + 1..].iter().any(|&later| later > drawn[i]));
                wrong += usize::from(farther_later);
            }
        }
        wrong
    }

    /// Eyes all around `target`, 8 headings at 10, 30 and 60 degrees up.
    fn around(target: Vec3, distance: f32) -> Vec<Vec3> {
        let mut eyes = vec![];
        for elevation in [10f32, 30.0, 60.0] {
            for step in 0..8 {
                let (e, a) = (
                    elevation.to_radians(),
                    step as f32 * std::f32::consts::FRAC_PI_4,
                );
                eyes.push(
                    target + distance * Vec3::new(e.cos() * a.sin(), e.sin(), e.cos() * a.cos()),
                );
            }
        }
        eyes
    }

    /// The dev gallery's glass house in front of its pool, a lantern inside.
    fn glass_house_and_pool() -> tesserae_core::ChunkMesh {
        let (tables, water) = watered();
        let mut c = Chunk::air();
        for x in 0..11 {
            for z in 0..12 {
                c.set(
                    x,
                    9,
                    z,
                    Voxel::cube(tesserae_core::testgen::fixtures().ground.rock),
                );
            }
        }
        for k in 0..=5 {
            for i in 0..=8 {
                let rim = i == 0 || i == 8 || k == 0 || k == 5;
                c.set(
                    i,
                    10,
                    k,
                    Voxel::cube(if rim {
                        tesserae_core::testgen::fixtures().ground.rock
                    } else {
                        water
                    }),
                );
            }
        }
        for k in 7..=10 {
            for i in 1..=5 {
                let wall = i == 1 || i == 5 || k == 7 || k == 10;
                for j in 0..=2 {
                    if wall {
                        c.set(
                            i,
                            10 + j,
                            k,
                            Voxel::cube(tesserae_core::testgen::fixtures().glass),
                        );
                    }
                }
                c.set(
                    i,
                    13,
                    k,
                    Voxel::cube(tesserae_core::testgen::fixtures().glass),
                );
            }
        }
        c.set(
            3,
            10,
            8,
            Voxel::cube(tesserae_core::testgen::fixtures().lantern),
        );
        let air = Chunk::air();
        let sky = ChunkLight::filled(Light::new(MAX_LIGHT, 0));
        mesh_chunk(
            LitChunk::new(&c, &sky),
            [Some(LitChunk::new(&air, &sky)); 6],
            &tables,
        )
    }

    /// A long strip of water over a small glass cube near one end: seen from
    /// above that end, the strip is in front of the cube, but its centre is far
    /// down the strip and farther from the Eye than the cube's.
    fn strip_over_a_cube() -> tesserae_core::ChunkMesh {
        let (tables, water) = watered();
        let mut c = Chunk::air();
        for x in 0..30 {
            c.set(x, 5, 10, Voxel::cube(water));
        }
        c.set(
            2,
            3,
            10,
            Voxel::cube(tesserae_core::testgen::fixtures().glass),
        );
        let air = Chunk::air();
        let sky = ChunkLight::filled(Light::new(MAX_LIGHT, 0));
        mesh_chunk(
            LitChunk::new(&c, &sky),
            [Some(LitChunk::new(&air, &sky)); 6],
            &tables,
        )
    }

    #[test]
    fn blended_layers_are_drawn_back_to_front_along_every_ray_from_all_around() {
        let house = Vec3::new(5.5, 11.5, 6.0);
        let panes = Vec3::new(5.5, 5.5, 8.0);
        let ends = [Vec3::new(5.5, 5.5, 60.0), Vec3::new(5.5, 5.5, -60.0)];
        let strip = Vec3::new(15.0, 5.0, 10.5);
        let above_the_cube = Vec3::new(0.0, 20.0, 10.5);
        for (name, mesh, target, eyes) in [
            (
                "glass house and pool",
                glass_house_and_pool(),
                house,
                around(house, 30.0),
            ),
            (
                "two panes",
                two_panes(),
                panes,
                [around(panes, 20.0), ends.to_vec()].concat(),
            ),
            (
                "strip over a cube",
                strip_over_a_cube(),
                Vec3::new(2.5, 4.0, 10.5),
                [around(strip, 25.0), vec![above_the_cube]].concat(),
            ),
        ] {
            let mut app = app();
            let coord = ChunkCoord::new(0, 0, 0);
            put_eye(&mut app, eyes[0]);
            send_mesh(&mut app, coord, mesh);
            let entity = blended_at(&app, 0, coord).unwrap();
            for eye in eyes {
                put_eye(&mut app, eye);
                let wrong = rays_drawn_out_of_order(&drawn_quads(&app, entity), eye, target);
                assert_eq!(wrong, 0, "{name}, eye at {eye}");
            }
        }
    }

    /// Glass and water in a 3D checkerboard, six Voxels a side, so every face is
    /// its own quad and the mesh has about 1300, over the old exact-order cap;
    /// and in the same Chunk the strip of water over a glass cube that a
    /// nearest-centre order draws wrong.
    fn checkerboard_and_a_strip() -> tesserae_core::ChunkMesh {
        let (tables, water) = watered();
        let mut c = Chunk::air();
        for x in 0..6 {
            for y in 0..6 {
                for z in 0..6 {
                    let m = if (x + y + z) % 2 == 0 {
                        tesserae_core::testgen::fixtures().glass
                    } else {
                        water
                    };
                    c.set(10 + x, 10 + y, 10 + z, Voxel::cube(m));
                }
            }
        }
        for x in 0..30 {
            c.set(x, 5, 25, Voxel::cube(water));
        }
        c.set(
            2,
            3,
            25,
            Voxel::cube(tesserae_core::testgen::fixtures().glass),
        );
        let air = Chunk::air();
        let sky = ChunkLight::filled(Light::new(MAX_LIGHT, 0));
        let mesh = mesh_chunk(
            LitChunk::new(&c, &sky),
            [Some(LitChunk::new(&air, &sky)); 6],
            &tables,
        );
        assert!(
            mesh.blended.quad_count() > 1000,
            "{}",
            mesh.blended.quad_count()
        );
        mesh
    }

    #[test]
    fn a_large_blended_mesh_is_drawn_back_to_front_too() {
        let checkerboard = Vec3::new(13.0, 13.0, 13.0);
        let cube = Vec3::new(2.5, 4.0, 25.5);
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        let mut views: Vec<(Vec3, Vec3)> = around(checkerboard, 25.0)
            .into_iter()
            .step_by(5)
            .map(|eye| (eye, checkerboard))
            .collect();
        views.push((Vec3::new(0.0, 20.0, 25.5), cube));
        put_eye(&mut app, views[0].0);
        send_mesh(&mut app, coord, checkerboard_and_a_strip());
        let entity = blended_at(&app, 0, coord).unwrap();
        for (eye, target) in views {
            put_eye(&mut app, eye);
            let wrong = rays_drawn_out_of_order(&drawn_quads(&app, entity), eye, target);
            assert_eq!(wrong, 0, "eye at {eye}");
        }
    }

    /// What the strip fixture is for: the nearest-centre order gets it wrong.
    #[test]
    fn a_nearest_centre_order_gets_the_strip_over_a_cube_wrong() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        let eye = Vec3::new(0.0, 20.0, 10.5);
        put_eye(&mut app, eye);
        send_mesh(&mut app, coord, strip_over_a_cube());
        let entity = blended_at(&app, 0, coord).unwrap();
        let mut quads = drawn_quads(&app, entity);
        let centre = |q: &DrawnQuad| (q.min + q.max) / 2.0;
        quads.sort_by(|a, b| eye.distance(centre(b)).total_cmp(&eye.distance(centre(a))));
        assert!(rays_drawn_out_of_order(&quads, eye, Vec3::new(2.5, 4.0, 10.5)) > 0);
    }

    #[test]
    fn a_flat_sheet_of_water_is_never_reindexed() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        put_eye(&mut app, Vec3::new(60.0, 50.0, 3.0));
        send_mesh(&mut app, coord, two_pools());
        assert!(blended_at(&app, 0, coord).is_some());
        let before = queued(&app);
        put_eye(&mut app, Vec3::new(-60.0, 50.0, 3.0));
        assert_eq!(queued(&app), before, "a sheet's draw order cannot matter");
    }

    /// Two leaf cubes beside open sky: every face is in the cutout layer.
    fn leaves() -> tesserae_core::ChunkMesh {
        let mut c = Chunk::air();
        c.set(
            5,
            5,
            5,
            Voxel::cube(tesserae_core::testgen::fixtures().leaves),
        );
        c.set(
            6,
            5,
            5,
            Voxel::cube(tesserae_core::testgen::fixtures().leaves),
        );
        let air = Chunk::air();
        let sky = ChunkLight::filled(Light::new(MAX_LIGHT, 0));
        let mesh = mesh_chunk(
            LitChunk::new(&c, &sky),
            [Some(LitChunk::new(&air, &sky)); 6],
            &crate::server::fixture_tables(),
        );
        assert!(mesh.opaque.is_empty() && !mesh.cutout.is_empty());
        mesh
    }

    fn cutout_at(app: &App, level: u32, coord: ChunkCoord) -> Option<Entity> {
        app.world()
            .resource::<ChunkEntities>()
            .cutout
            .get(&(level, coord))
            .copied()
    }

    #[test]
    fn leaves_are_drawn_masked_casting_their_shadow_and_follow_their_chunk() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, leaves());
        let entity = cutout_at(&app, 0, coord).expect("a cutout entity");
        assert_eq!(drawn(&mut app), 1);
        let handle = &app
            .world()
            .get::<MeshMaterial3d<ChunkMaterial>>(entity)
            .unwrap()
            .0;
        let material = app
            .world()
            .resource::<Assets<ChunkMaterial>>()
            .get(handle)
            .unwrap();
        assert!(matches!(material.base.alpha_mode, AlphaMode::Mask(_)));
        assert!(
            app.world()
                .get::<bevy::light::NotShadowCaster>(entity)
                .is_none(),
            "a canopy's shadow has its holes, not none"
        );
        assert_eq!(app.world().get::<ChunkQuads>(entity).unwrap().level(), 0);

        send_mesh(&mut app, coord, geometry());
        assert_eq!(
            cutout_at(&app, 0, coord),
            None,
            "a replacement without leaves"
        );
        send_mesh(&mut app, coord, leaves());
        put_eye(&mut app, FAR_M);
        app.world_mut().write_message(ChunkUnloaded { coord });
        app.update();
        assert_eq!(drawn(&mut app), 0);
    }

    /// Bevy's caster check under a sun whose cascades each take in the whole
    /// test World, so only an edit to the lists can leave a caster out; returns
    /// the view the cascades belong to.
    fn sun_over_everything(app: &mut App) -> Entity {
        use bevy::camera::primitives::{CascadesFrusta, Frustum};
        let everything = Frustum(bevy::shape::ViewFrustum::from_clip_from_world(
            &Mat4::from_scale(Vec3::splat(1e-4)),
        ));
        let view = app.world_mut().spawn_empty().id();
        app.init_resource::<GlobalAmbientLight>();
        app.world_mut()
            .run_system_once(spawn_light)
            .expect("the sun was spawned");
        let sun = app
            .world_mut()
            .query_filtered::<Entity, With<DirectionalLight>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(sun).insert((
            DirectionalLight {
                shadow_maps_enabled: true,
                ..default()
            },
            CascadesFrusta {
                frusta: [(view, vec![everything; SUN_CASCADE_BOUNDS.len()])]
                    .into_iter()
                    .collect(),
            },
            ViewVisibility::VISIBLE,
        ));
        app.add_systems(PostUpdate, bevy::light::check_dir_light_mesh_visibility);
        // No visibility plugin runs here to propagate it.
        let meshes: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<Mesh3d>>()
            .iter(app.world())
            .collect();
        for entity in meshes {
            app.world_mut()
                .entity_mut(entity)
                .insert(InheritedVisibility::VISIBLE);
        }
        view
    }

    fn cascades_of(app: &mut App, view: Entity) -> Vec<Vec<Entity>> {
        let mut suns = app
            .world_mut()
            .query::<&bevy::camera::visibility::CascadesVisibleEntities>();
        suns.single(app.world()).unwrap().entities[&view]
            .iter()
            .map(|cascade| cascade.entities.clone())
            .collect()
    }

    #[test]
    fn leaves_cast_in_the_two_near_cascades_only_and_ground_in_all_three() {
        let mut app = app();
        let (leafy, bare) = (ChunkCoord::new(0, 0, 0), ChunkCoord::new(1, 0, 0));
        send_mesh(&mut app, leafy, leaves());
        send_mesh(&mut app, bare, geometry());
        let canopy = cutout_at(&app, 0, leafy).expect("a cutout entity");
        let ground = entity_at(&app, 0, bare).expect("an opaque entity");
        let view = sun_over_everything(&mut app);
        app.update();

        let cascades = cascades_of(&mut app, view);
        assert_eq!(cascades.len(), 3);
        for (i, cascade) in cascades.iter().enumerate() {
            assert!(cascade.contains(&ground), "ground in cascade {i}");
            assert_eq!(cascade.contains(&canopy), i < 2, "leaves in cascade {i}");
        }
    }

    #[test]
    fn no_coarse_mesh_casts_a_sun_shadow_under_any_curve() {
        use crate::server::quality::{DeclaredStreaming, QualityCurve};
        let game = DeclaredStreaming::default();
        for curve in [
            QualityCurve::low(game),
            QualityCurve::MEDIUM,
            QualityCurve::HIGH,
            QualityCurve {
                unit_m: 288.0,
                reach_m: 2500.0,
            },
        ] {
            let streaming = curve.applied_to(game.ceiling);
            let mut app = app();
            app.insert_resource(streaming);
            let coord = ChunkCoord::new(0, 0, 0);
            send_mesh(&mut app, coord, geometry());
            let ground = entity_at(&app, 0, coord).expect("level 0's ground");
            let mut coarse = Vec::new();
            for level in 1..level_count(&streaming) {
                for (mesh, at) in [(both_layers(), coord), (leaves(), ChunkCoord::new(1, 0, 0))] {
                    send_coarse(&mut app, level, at, mesh);
                    let entities = app.world().resource::<ChunkEntities>();
                    coarse.extend(
                        [&entities.opaque, &entities.blended, &entities.cutout]
                            .into_iter()
                            .filter_map(|layer| layer.get(&(level, at)).copied()),
                    );
                }
            }
            assert!(coarse.len() >= 3 * (level_count(&streaming) as usize - 1));
            let view = sun_over_everything(&mut app);
            app.update();

            for (i, cascade) in cascades_of(&mut app, view).iter().enumerate() {
                assert!(
                    cascade.contains(&ground),
                    "{curve:?}: ground in cascade {i}"
                );
                for entity in &coarse {
                    assert!(
                        !cascade.contains(entity),
                        "{curve:?}: a coarse mesh casts into cascade {i}"
                    );
                }
            }
        }
    }

    #[test]
    fn only_the_blended_entity_is_alpha_blended() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, both_layers());
        let alpha_of = |app: &App, entity: Entity| {
            let handle = &app
                .world()
                .get::<MeshMaterial3d<ChunkMaterial>>(entity)
                .unwrap()
                .0;
            app.world()
                .resource::<Assets<ChunkMaterial>>()
                .get(handle)
                .unwrap()
                .base
                .alpha_mode
        };
        assert_eq!(
            alpha_of(&app, blended_at(&app, 0, coord).unwrap()),
            AlphaMode::Premultiplied
        );
        assert_eq!(
            alpha_of(&app, entity_for(&app, coord).unwrap()),
            AlphaMode::Opaque
        );
    }

    #[test]
    fn a_replacement_that_drops_or_adds_the_blended_layer_follows_it() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, both_layers());

        send_mesh(&mut app, coord, geometry());
        assert_eq!(blended_at(&app, 0, coord), None);
        assert_eq!(drawn(&mut app), 1, "only the opaque entity is left");
        assert_eq!(
            app.world().resource::<QuadBuffer>().used(),
            held(&app, entity_for(&app, coord).unwrap()),
            "the dropped layer's range is given back"
        );

        send_mesh(&mut app, coord, both_layers());
        assert!(blended_at(&app, 0, coord).is_some());
        assert_eq!(drawn(&mut app), 2);

        send_mesh(&mut app, coord, blended_geometry());
        assert_eq!(entity_for(&app, coord), None, "the opaque layer is gone");
        assert_eq!(drawn(&mut app), 1);
    }

    #[test]
    fn layers_in_one_bucket_share_one_placeholder_for_the_session() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, both_layers());
        send_coarse(&mut app, 1, coord, both_layers());
        send_mesh(&mut app, ChunkCoord::new(1, 0, 0), geometry());
        let world = app.world();
        // One quad each, every level and layer.
        let placeholders = [
            entity_for(&app, coord),
            entity_at(&app, 1, coord),
            entity_for(&app, ChunkCoord::new(1, 0, 0)),
            blended_at(&app, 0, coord),
        ]
        .map(|e| world.get::<Mesh3d>(e.unwrap()).unwrap().0.clone());
        assert!(placeholders.iter().all(|h| *h == placeholders[0]));
        assert_eq!(world.resource::<Assets<Mesh>>().len(), 1);

        app.world_mut().write_message(ChunkUnloaded { coord });
        app.update();
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 1);
    }

    #[test]
    fn unloading_removes_both_entities_and_gives_back_both_ranges() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, both_layers());
        send_coarse(&mut app, 1, coord, both_layers());

        app.world_mut().write_message(ChunkUnloaded { coord });
        app.world_mut()
            .write_message(LodUnloaded { level: 1, coord });
        app.update();

        assert_eq!(drawn(&mut app), 0);
        assert_eq!(
            app.world().resource::<QuadBuffer>().used(),
            0,
            "every range given back"
        );
    }

    #[test]
    fn a_mesh_with_a_blended_layer_and_its_unload_in_one_frame_leave_nothing_drawn() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coord = ChunkCoord::new(0, 0, 0);
        app.world_mut().write_message(ready(coord, both_layers()));
        app.world_mut().write_message(ChunkUnloaded { coord });
        app.update();
        assert_eq!(drawn(&mut app), 0);
    }

    #[test]
    fn a_mesh_with_geometry_spawns_one_chunk_entity_at_its_origin() {
        let mut app = app();
        let coord = ChunkCoord::new(2, 0, -1);
        send_mesh(&mut app, coord, geometry());

        let entity = entity_for(&app, coord).expect("an entity for the Chunk");
        assert_eq!(drawn(&mut app), 1);
        let world = *app.world().resource::<WorldSettings>();
        let transform = app.world().get::<Transform>(entity).expect("a Transform");
        assert_eq!(transform.translation, world.chunk_origin(coord));
        assert_eq!(app.world().get::<ChunkCoord>(entity), Some(&coord));
    }

    #[test]
    fn a_coarse_chunk_sits_at_its_levels_cell_and_is_scaled_by_its_levels_voxel() {
        let mut app = app();
        let coord = ChunkCoord::new(1, -1, 2);
        send_mesh(&mut app, coord, geometry());
        send_coarse(&mut app, 2, coord, geometry());

        let coarse = entity_at(&app, 2, coord).expect("an entity for the coarse Chunk");
        let fine = entity_for(&app, coord).expect("level 0 is a different entity");
        assert_ne!(coarse, fine);

        let world = *app.world().resource::<WorldSettings>();
        assert_eq!(
            app.world().get::<Transform>(coarse).unwrap().translation,
            Vec3::new(128.0, -128.0, 256.0)
        );
        assert_eq!(
            app.world().get::<Transform>(coarse).unwrap().translation,
            world.chunk_origin_at(coord, 2)
        );
        let fine_positions = positions(&app, fine);
        let coarse_positions = positions(&app, coarse);
        assert_eq!(fine_positions.len(), coarse_positions.len());
        for (f, c) in fine_positions.iter().zip(&coarse_positions) {
            assert_eq!(*c, f.map(|v| v * 4.0));
        }
    }

    #[test]
    fn level_zero_is_on_the_near_layer_and_level_k_on_layer_k_with_its_tag() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, geometry());
        for level in [1, 3] {
            send_coarse(&mut app, level, coord, geometry());
        }

        let check = |app: &App, level: u32| {
            let entity = entity_at(app, level, coord).unwrap();
            let world = app.world();
            assert_eq!(world.get::<ChunkQuads>(entity).unwrap().level(), level);
            assert_eq!(
                world.get::<RenderLayers>(entity),
                Some(&RenderLayers::layer(level as usize)),
                "level {level}"
            );
        };
        for level in [0, 1, 3] {
            check(&app, level);
        }
    }

    #[test]
    fn a_second_mesh_replaces_the_first_and_gives_back_its_range() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, geometry());

        let entity = entity_for(&app, coord).unwrap();
        let first = app.world().get::<Mesh3d>(entity).unwrap().0.clone();

        send_mesh(&mut app, coord, geometry());
        assert_eq!(entity_for(&app, coord), Some(entity), "entity id moved");
        assert_eq!(drawn(&mut app), 1, "spawned a second entity");

        let second = app.world().get::<Mesh3d>(entity).unwrap().0.clone();
        assert_eq!(second, first, "the bucket's placeholder");
        // The leak this guards: a few minutes of flying re-meshes the same
        // Chunk many times over.
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 1);
        assert_eq!(
            app.world().resource::<QuadBuffer>().used(),
            held(&app, entity),
            "the superseded range is given back"
        );
        assert_eq!(
            decoded(&app, entity).indices.len(),
            6,
            "the one face open to the air"
        );
    }

    #[test]
    fn a_second_coarse_mesh_replaces_the_first_and_gives_back_its_range() {
        let mut app = app();
        let coord = ChunkCoord::new(4, 0, 1);
        send_coarse(&mut app, 1, coord, geometry());
        let entity = entity_at(&app, 1, coord).unwrap();

        send_coarse(&mut app, 1, coord, geometry());

        assert_eq!(entity_at(&app, 1, coord), Some(entity));
        assert_eq!(drawn(&mut app), 1);
        assert_eq!(
            app.world().resource::<QuadBuffer>().used(),
            held(&app, entity)
        );
    }

    #[test]
    fn an_empty_mesh_despawns_rather_than_drawing_nothing() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, geometry());
        assert_eq!(drawn(&mut app), 1);

        send_mesh(&mut app, coord, tesserae_core::ChunkMesh::default());
        assert_eq!(entity_for(&app, coord), None);
        assert_eq!(drawn(&mut app), 0);
    }

    #[test]
    fn an_empty_coarse_mesh_despawns_only_its_own_level() {
        let mut app = app();
        let coord = ChunkCoord::new(0, 0, 0);
        send_mesh(&mut app, coord, geometry());
        send_coarse(&mut app, 1, coord, geometry());
        send_coarse(&mut app, 2, coord, geometry());

        send_coarse(&mut app, 1, coord, tesserae_core::ChunkMesh::default());

        assert_eq!(entity_at(&app, 1, coord), None);
        assert!(entity_at(&app, 2, coord).is_some());
        assert!(entity_for(&app, coord).is_some());
        assert_eq!(drawn(&mut app), 2);
        assert_eq!(
            app.world().resource::<QuadBuffer>().used(),
            held(&app, entity_at(&app, 2, coord).unwrap())
                + held(&app, entity_for(&app, coord).unwrap())
        );
    }

    #[test]
    fn an_empty_mesh_for_an_unknown_chunk_is_not_an_error() {
        let mut app = app();
        send_mesh(
            &mut app,
            ChunkCoord::new(9, 9, 9),
            tesserae_core::ChunkMesh::default(),
        );
        send_coarse(
            &mut app,
            3,
            ChunkCoord::new(9, 9, 9),
            tesserae_core::ChunkMesh::default(),
        );
        assert_eq!(drawn(&mut app), 0);
    }

    #[test]
    fn unloading_despawns_and_frees_the_range() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coord = ChunkCoord::new(-3, 1, 4);
        send_mesh(&mut app, coord, geometry());

        app.world_mut().write_message(ChunkUnloaded { coord });
        app.update();

        assert_eq!(entity_for(&app, coord), None);
        assert_eq!(drawn(&mut app), 0);
        assert_eq!(app.world().resource::<QuadBuffer>().used(), 0);
    }

    #[test]
    fn unloading_a_coarse_chunk_frees_it_and_leaves_the_other_levels_alone() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coord = ChunkCoord::new(-3, 1, 4);
        send_mesh(&mut app, coord, geometry());
        send_coarse(&mut app, 1, coord, geometry());

        app.world_mut()
            .write_message(LodUnloaded { level: 1, coord });
        app.update();

        assert_eq!(entity_at(&app, 1, coord), None);
        assert!(entity_for(&app, coord).is_some());
        assert_eq!(drawn(&mut app), 1);
        assert_eq!(
            app.world().resource::<QuadBuffer>().used(),
            held(&app, entity_for(&app, coord).unwrap())
        );
    }

    #[test]
    fn a_mesh_and_its_unload_in_one_frame_leave_nothing_drawn() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let coord = ChunkCoord::new(2, 0, -1);
        let world = app.world_mut();
        world.write_message(ready(coord, geometry()));
        world.write_message(ChunkUnloaded { coord });
        world.write_message(LodMeshReady {
            level: 2,
            coord,
            mesh: geometry(),
        });
        world.write_message(LodUnloaded { level: 2, coord });
        app.update();

        assert_eq!(entity_for(&app, coord), None);
        assert_eq!(entity_at(&app, 2, coord), None);
        assert_eq!(drawn(&mut app), 0);
    }

    #[test]
    fn unloading_a_chunk_leaves_its_neighbours_alone() {
        let mut app = app();
        put_eye(&mut app, FAR_M);
        let kept = ChunkCoord::new(0, 0, 0);
        let dropped = ChunkCoord::new(1, 0, 0);
        send_mesh(&mut app, kept, geometry());
        send_mesh(&mut app, dropped, geometry());
        assert_eq!(drawn(&mut app), 2);

        app.world_mut()
            .write_message(ChunkUnloaded { coord: dropped });
        app.update();

        assert_eq!(drawn(&mut app), 1);
        assert!(entity_for(&app, kept).is_some());
    }

    #[test]
    fn water_is_drawn_from_below_and_solid_terrain_is_not() {
        let app = app();
        let terrain = app.world().resource::<TerrainMaterial>();
        let materials = app.world().resource::<Assets<ChunkMaterial>>();
        let base = |handle| &materials.get(handle).unwrap().base;
        assert!(base(&terrain.blended).double_sided);
        assert_eq!(base(&terrain.blended).cull_mode, None);
        for handle in [
            &terrain.opaque,
            &terrain.cutout,
            &terrain.opaque_untested,
            &terrain.cutout_untested,
        ] {
            assert!(!base(handle).double_sided);
            assert!(base(handle).cull_mode.is_some());
        }
    }
}
