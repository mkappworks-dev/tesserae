//! Synchronous Mod loading, completed before the App and its World exist.

pub(in crate::server) mod runtime;
pub use runtime::ModDisabled;

pub(in crate::server) use runtime::{Drain, EditHistory};

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

use crate::launch::Installed;
use crate::session::{SessionApp, SessionTeardown};
use bevy::prelude::*;
use tesserae_core::loot::LootTable;
use tesserae_core::settlement::Settlement;
use tesserae_core::template::{Template, Turn};
use tesserae_core::{MaterialId, SHAPE_FULL_CUBE, ShapeId, Tables, WorldgenParams};
use tesserae_mods::{
    Kind, ModHost, ModInstance, Registered, Registry, Scan, Trust, Verdict, ViewParams, WorldInfo,
    apply, biome_rows, games_dir, migrate_legacy_games, plan, resolve, resolve_biomes,
    resolve_items, resolve_sounds, scan,
};

use crate::content::{
    CatalogueMaterial, CatalogueShape, CatalogueTemplate, CatalogueTool, CharacterModel,
    ContentCatalogue, MaterialPalette, MaterialTexture, MaterialTextures, MaterialWaterLooks,
    WaterLook,
};
use crate::world::WorldSettings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustMode {
    All,
    None,
    /// Only for the in-repo Terra a `dev` build picks itself, never for a named directory.
    ThisRun,
}

struct LoadOptions {
    directory: PathBuf,
    trust_file: PathBuf,
    trust: TrustMode,
}

impl LoadOptions {
    /// `None` when a `dev` build's default, Terra, has not been built: the World opens with
    /// no Game.
    fn resolve(
        args: impl IntoIterator<Item = OsString>,
        mods_env: Option<OsString>,
        trust_env: Option<OsString>,
        default_directory: Option<PathBuf>,
        dev_terra: Option<PathBuf>,
    ) -> Result<Option<Self>, String> {
        let mut directory = mods_env.map(PathBuf::from);
        let mut trust = if trust_env.as_deref() == Some(std::ffi::OsStr::new("1")) {
            TrustMode::All
        } else {
            TrustMode::None
        };
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--mods" {
                directory = Some(args.next().ok_or("--mods needs a directory")?.into());
            } else if arg == "--trust-all" {
                trust = TrustMode::All;
            } else {
                return Err(format!("unknown argument: {}", arg.to_string_lossy()));
            }
        }
        let directory = match (directory, dev_terra) {
            (Some(directory), _) => directory,
            (None, Some(terra)) if games_dir(&terra).is_dir() => {
                trust = TrustMode::ThisRun;
                terra
            }
            (None, Some(_)) => return Ok(None),
            (None, None) => default_directory
                .ok_or("cannot resolve the user data directory; pass --mods <dir>")?,
        };
        let trust_file = directory.with_file_name("trust.json");
        Ok(Some(Self {
            directory,
            trust_file,
            trust,
        }))
    }
}

impl LoadOptions {
    fn from_args(args: &[OsString]) -> Result<Option<Self>, String> {
        Self::resolve(
            args.iter().cloned(),
            std::env::var_os("TESSERAE_MODS_DIR"),
            std::env::var_os("TESSERAE_TRUST_MODS"),
            tesserae_mods::default_mods_dir(),
            dev_terra(),
        )
    }
}

/// The empty Mods directory beside the `games/` that `./scripts/build-guests` puts Terra in,
/// fixed at compile time because a `dev` binary runs from its own checkout whatever the working
/// directory.
fn dev_terra() -> Option<PathBuf> {
    cfg!(feature = "dev")
        .then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../games/terra/dist/mods"))
}

pub struct LoadedMods {
    pub tables: Tables,
    pub registry: Registry,
    pub world: Option<WorldgenParams>,
    /// The Templates a reopened World was made with, which its Biomes' Structures index into.
    /// `None` is a new World, which stands the Game's own.
    pub world_templates: Option<Vec<Template>>,
    /// The Settlements a reopened World was made with, alongside [`Self::world_templates`].
    pub world_settlements: Option<Vec<Settlement>>,
    /// Each Biome's loot by id, what its wilderness Structures' chests hold.
    pub biome_loot: Vec<Option<LootTable>>,
    /// The Biome loot a reopened World was made with, alongside [`Self::world_templates`].
    pub world_biome_loot: Option<Vec<Option<LootTable>>>,
    pub view: Option<ViewParams>,
    pub appearance: Vec<(MaterialId, [u8; 4])>,
    pub textures: Vec<MaterialTexture>,
    pub remove_times: Vec<(MaterialId, std::time::Duration)>,
    pub mods: Vec<ModInstance>,
    pub game: bool,
    pub movement: Option<tesserae_mods::MovementPolicy>,
    pub map: Option<tesserae_mods::MapPolicy>,
    /// The Game's day; `None` holds the World at noon.
    pub sky: Option<tesserae_core::sky::SkyParams>,
    /// The Game's Look; `None` declared none, which draws the neutral one.
    pub look: Option<tesserae_core::look::Look>,
    pub character: Option<tesserae_mods::Character>,
    pub tools: Vec<tesserae_mods::ToolDef>,
    pub items: Vec<tesserae_mods::ItemDef>,
    pub required: Vec<tesserae_core::save::RequiredMod>,
    pub survival: Option<tesserae_core::SurvivalRules>,
    pub contact_damage: Vec<(MaterialId, f32)>,
    pub sounds: tesserae_mods::Sounds,
    pub recipes: Vec<tesserae_core::craft::Recipe>,
    pub water_looks: Vec<(MaterialId, WaterLook)>,
    /// The Materials whose crosses lean in the Wind.
    pub sway: Vec<MaterialId>,
}

impl Default for LoadedMods {
    fn default() -> Self {
        Self {
            tables: Tables::builtin(),
            registry: Registry::builtin(),
            world: None,
            world_templates: None,
            world_settlements: None,
            biome_loot: Vec::new(),
            world_biome_loot: None,
            view: None,
            appearance: Vec::new(),
            textures: Vec::new(),
            remove_times: Vec::new(),
            mods: Vec::new(),
            game: false,
            movement: None,
            map: None,
            sky: None,
            look: None,
            character: None,
            tools: Vec::new(),
            items: Vec::new(),
            required: Vec::new(),
            survival: None,
            contact_damage: Vec::new(),
            sounds: tesserae_mods::Sounds::default(),
            recipes: Vec::new(),
            water_looks: Vec::new(),
            sway: Vec::new(),
        }
    }
}

impl LoadedMods {
    /// The declared Items and an implicit one for each placeable Material none
    /// places, in the order a Dropped item's id indexes.
    pub(super) fn every_item(&self, voxel_size: f32) -> super::items::Items {
        let colour = |id| {
            self.appearance
                .iter()
                .find(|&&(material, _)| material == id)
                .map_or([128, 128, 128, 255], |&(_, c)| c)
        };
        let placeable = self
            .registry
            .names(Kind::Material)
            .map(|(id, name)| (id as MaterialId, name))
            .filter(|&(id, _)| placeable(&self.tables, id))
            .map(|(id, name)| (id, name, colour(id)));
        super::items::Items::with_implicit(self.items.clone(), placeable, voxel_size)
    }
}

/// Whether a Player can hold and place `material`: a solid or a fluid, but not
/// an open Door, which only Use makes and which drops the closed one's Item.
fn placeable(tables: &Tables, material: MaterialId) -> bool {
    (tables.materials.def(material).solid || tables.fluids.rank(material).is_some())
        && !tables.uses.is_open(material)
        && !tables.plants.is_grown(material)
}

#[derive(Resource)]
pub(super) struct WorldParameters(
    pub WorldgenParams,
    pub Vec<Template>,
    pub Vec<Settlement>,
    pub Vec<Option<LootTable>>,
);

/// One Game or Mod a World was made with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub id: String,
    pub version: String,
    pub game: bool,
}

/// Which installed Games and Mods a World loads. Nothing else is read, so installing or
/// removing an unrelated Mod cannot change a World's content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// A World with no record to follow, such as an ephemeral one: the default Game and every Mod.
    Everything,
    /// A World saved without a Game: it is empty sky and loads no Mods.
    Nothing,
    Named(Vec<Wanted>),
}

impl Selection {
    /// The installed items that satisfy it, or every one that does not, by id and version.
    fn choose(&self, installed: Scan) -> Result<Vec<tesserae_mods::Found>, String> {
        let wanted = match self {
            Selection::Everything => {
                let default = installed.default_game().cloned();
                return Ok(default.into_iter().chain(installed.mods).collect());
            }
            Selection::Nothing => return Ok(Vec::new()),
            Selection::Named(wanted) => wanted,
        };
        let mut chosen = Vec::new();
        let mut unmet = Vec::new();
        for want in wanted {
            let (kind, pool) = if want.game {
                ("Game", &installed.games)
            } else {
                ("Mod", &installed.mods)
            };
            match pool.iter().find(|f| f.manifest.id == want.id) {
                None => unmet.push(format!(
                    "{kind} `{}` {} is not installed",
                    want.id, want.version
                )),
                Some(f) if f.manifest.version != want.version => unmet.push(format!(
                    "{kind} `{}` {} is needed but {} is installed",
                    want.id, want.version, f.manifest.version
                )),
                Some(f) => chosen.push(f.clone()),
            }
        }
        if unmet.is_empty() {
            Ok(chosen)
        } else {
            Err(format!(
                "This World needs content that is not installed: {}",
                unmet.join("; ")
            ))
        }
    }
}

pub fn load_world(
    args: &[OsString],
    world: &WorldSettings,
    opening: &super::persistence::Opening,
) -> Result<LoadedMods, String> {
    let Some(options) = LoadOptions::from_args(args)? else {
        eprintln!("No Game: Terra is not built; run ./scripts/build-guests");
        return Ok(LoadedMods::default());
    };
    let stdin = io::stdin();
    load_prompted(
        (Some(opening), world),
        &options.directory,
        &options.trust_file,
        options.trust,
        stdin.is_terminal(),
        &mut stdin.lock(),
        &mut io::stderr().lock(),
    )
}

pub fn installed(args: &[OsString]) -> Installed {
    let options = match LoadOptions::from_args(args) {
        Ok(Some(options)) => options,
        Ok(None) => return Installed::none(None),
        Err(e) => return Installed::none(Some(e)),
    };
    let installed = match prepare(&options) {
        Ok(installed) => installed,
        Err(e) => return Installed::none(Some(e.to_string())),
    };
    Installed::new(
        installed,
        options.trust == TrustMode::None,
        options.trust_file,
    )
}

/// Moves a legacy root out of `mods/`, then lists what is installed. The dev terra is generated
/// output, so it is never rearranged.
fn prepare(options: &LoadOptions) -> Result<Scan, tesserae_mods::ModError> {
    if options.trust != TrustMode::ThisRun {
        for outcome in migrate_legacy_games(&options.directory) {
            match outcome {
                tesserae_mods::Migration::Moved { id, from, to } => eprintln!(
                    "Moved Game `{id}` from {} to {}",
                    from.display(),
                    to.display()
                ),
                tesserae_mods::Migration::Refused { id, from, reason } => {
                    eprintln!("Left Game `{id}` in {}: {reason}", from.display());
                }
            }
        }
    }
    scan(&options.directory)
}

fn load_prompted(
    opening_world: (Option<&super::persistence::Opening>, &WorldSettings),
    directory: &Path,
    trust_file: &Path,
    mode: TrustMode,
    terminal: bool,
    reader: &mut impl BufRead,
    output: &mut impl Write,
) -> Result<LoadedMods, String> {
    let (opening, world) = opening_world;
    let selection = opening.map_or(Selection::Everything, |o| o.selection());
    load_with_opening(
        &selection,
        opening,
        directory,
        trust_file,
        world,
        |found, trust| {
            let id = &found.manifest.id;
            if mode == TrustMode::ThisRun {
                trust.grant_for_run(found).map_err(|e| e.to_string())?;
                writeln!(output, "Trusting in-repo terra Mod `{id}` for this run")
                    .map_err(|e| e.to_string())?;
                return Ok(true);
            }
            if matches!(
                trust.check(found).map_err(|e| e.to_string())?,
                Verdict::Trusted(_)
            ) {
                return Ok(true);
            }
            if mode != TrustMode::All && !terminal {
                writeln!(output, "Skipped Mod `{id}`: stdin is not a terminal; use --trust-all or TESSERAE_TRUST_MODS=1 to grant Trust")
                .map_err(|e| e.to_string())?;
                return Ok(false);
            }
            let hash = Trust::hash_of(found).map_err(|e| e.to_string())?;
            let accepted = if mode == TrustMode::All {
                writeln!(
                    output,
                    "Granting Trust to Mod `{id}` (--trust-all / TESSERAE_TRUST_MODS=1)"
                )
                .map_err(|e| e.to_string())?;
                true
            } else {
                write!(
                    output,
                    "{}",
                    tesserae_mods::trust_prompt(
                        &found.manifest,
                        tesserae_mods::ModLimits::HOST.lowered_by(&found.manifest.limits),
                        &hash,
                    )
                )
                .map_err(|e| e.to_string())?;
                output.flush().map_err(|e| e.to_string())?;
                tesserae_mods::confirm_trust(reader).map_err(|e| e.to_string())?
            };
            if accepted {
                trust.grant_exact(found, &hash).map_err(|e| e.to_string())?;
                writeln!(output, "Trusted Mod `{id}`").map_err(|e| e.to_string())?;
            } else {
                writeln!(output, "Skipped Mod `{id}`").map_err(|e| e.to_string())?;
            }
            Ok(accepted)
        },
    )
}

#[cfg(test)]
pub(crate) fn load(
    directory: &Path,
    trust_file: &Path,
    mode: TrustMode,
    world: &WorldSettings,
) -> Result<LoadedMods, String> {
    load_with(directory, trust_file, world, |found, trust| {
        if mode == TrustMode::All
            && matches!(
                trust.check(found).map_err(|e| e.to_string())?,
                Verdict::Untrusted(_)
            )
        {
            trust.grant(found).map_err(|e| e.to_string())?;
        }
        Ok(true)
    })
}

/// What a World made from `found` would declare about its Biomes, read by the
/// declaration pass alone: no instance starts and nothing is saved. Trust
/// applies as when opening; `check_trust` off trusts them for this read only.
pub(crate) fn preview(
    found: Vec<tesserae_mods::Found>,
    trust_file: &Path,
    check_trust: bool,
) -> Result<crate::launch::BiomePreview, String> {
    use tesserae_core::biome_edits::{BiomeChoice, GroundNames};
    let plan = plan(found).map_err(|e| e.to_string())?;
    let game = plan
        .iter()
        .find(|f| f.manifest.root)
        .map(|f| f.manifest.id.clone());
    let mut trust = Trust::load(trust_file);
    if !check_trust {
        for found in &plan {
            trust.grant_for_run(found).map_err(|e| e.to_string())?;
        }
    }
    let host = ModHost::new().map_err(|e| e.to_string())?;
    let compiled = host.load(plan, &trust).map_err(|e| e.to_string())?;
    let loaded = bevy::tasks::block_on(declare_all(&host, &compiled, &WorldSettings::default()))?;
    let params = super::worldgen_params(loaded.world);
    let name = |id: MaterialId| {
        loaded
            .registry
            .names(Kind::Material)
            .find(|(at, _)| *at == id as usize)
            .map_or_else(String::new, |(_, name)| name.to_owned())
    };
    let ground = |g: tesserae_core::GroundParams| GroundNames {
        rock: name(g.rock),
        soil: name(g.soil),
        surface: name(g.surface),
    };
    Ok(crate::launch::BiomePreview {
        biomes: params
            .biomes
            .as_slice()
            .iter()
            .map(|b| BiomeChoice {
                name: b.name.as_str().to_owned(),
                enabled: true,
                temperature: b.temperature,
                humidity: b.humidity,
                cave_scale: b.cave_scale,
                ground: b.ground.map(ground),
                sky_fog: b.sky_fog,
            })
            .collect(),
        climate: params.climate,
        sky: loaded.sky.is_some(),
        ground: params.ground.map(ground),
        materials: {
            let ground =
                ground_materials(&params, &loaded.tables, &loaded.registry, game.as_deref());
            loaded
                .registry
                .names(Kind::Material)
                .filter(|(id, _)| ground.contains(&(*id as MaterialId)))
                .map(|(_, name)| name.to_owned())
                .collect()
        },
        source: Some(std::sync::Arc::new(
            tesserae_core::terrain_preview::Source {
                params,
                materials: loaded
                    .registry
                    .names(Kind::Material)
                    .map(|(id, name)| (name.to_owned(), id as MaterialId))
                    .collect(),
                colours: loaded.appearance.clone(),
                templates: loaded.tables.templates.clone(),
                settlements: loaded.tables.settlements.clone(),
            },
        )),
    })
}

/// What a Biome's ground may be made of: every Biome's and the World's declared ground, as is,
/// and the full plain blocks the terrain is otherwise made of, its strata and cave Biomes'
/// rock and floor, plus every other full plain block of the Mods those come from. Ores are
/// veins, not ground, and the data names no Material family, so plants and lamps stay out;
/// the Game's own Mod is left out of the widening because it holds planks, bricks and glass.
fn ground_materials(
    params: &tesserae_core::WorldgenParams,
    tables: &tesserae_core::Tables,
    registry: &Registry,
    game: Option<&str>,
) -> HashSet<MaterialId> {
    use tesserae_core::{Occlusion, RenderClass};
    let layers = |g: tesserae_core::GroundParams| [g.surface, g.soil, g.rock];
    let declared = params
        .biomes
        .as_slice()
        .iter()
        .filter_map(|b| b.ground)
        .chain(params.ground)
        .flat_map(layers);
    let strata = params
        .biomes
        .strata()
        .iter()
        .flat_map(|s| s.as_slice().iter().map(|l| l.material));
    let caves = params
        .cave_biomes
        .as_slice()
        .iter()
        .flat_map(|c| c.rock.into_iter().chain(c.floor));
    let plain = |&id: &MaterialId| {
        let def = tables.materials.def(id);
        def.solid
            && def.emission == 0
            && def.occlusion == Occlusion::Opaque
            && def.render == RenderClass::Opaque
            && tables.uses.of(id).is_none()
            && tables.plants.of(id).is_none()
    };
    let offered: HashSet<MaterialId> = declared.chain(strata.chain(caves).filter(plain)).collect();
    let mod_of = |name: &str| name.split_once(':').map(|(m, _)| m.to_owned());
    let names = || {
        registry
            .names(Kind::Material)
            .map(|(id, name)| (id as MaterialId, name))
    };
    let sources: HashSet<String> = names()
        .filter(|(id, _)| offered.contains(id))
        .filter_map(|(_, name)| mod_of(name))
        .filter(|m| Some(m.as_str()) != game)
        .collect();
    let widened: Vec<MaterialId> = names()
        .filter(|(_, name)| mod_of(name).is_some_and(|m| sources.contains(&m)))
        .map(|(id, _)| id)
        .filter(plain)
        .collect();
    offered.into_iter().chain(widened).collect()
}

/// Saves `loaded` as a first commit at `path`, as a World created from it would be.
#[cfg(test)]
pub(crate) fn save_world(loaded: &LoadedMods, path: &Path) {
    use tesserae_core::save::{self, Commit, Generation, WorldId, Writer};
    let (content, mapping) = super::persistence::content(loaded);
    let id = WorldId::new();
    let commit = Commit {
        format: save::FORMAT_VERSION,
        generator: save::GENERATOR_VERSION,
        world: id.clone(),
        sequence: 1,
        seed: 123,
        voxel_size_m: 0.5,
        parameters: Generation::capture(
            loaded.world.unwrap(),
            &loaded.tables.templates,
            &loaded.tables.settlements,
            &mapping,
        )
        .unwrap()
        .with_biome_loot(&loaded.biome_loot),
        content: content.clone(),
        player: save::Player {
            eye_m: [1.0, 2.0, 3.0],
            extensions: Default::default(),
        },
        chunks: vec![],
        simulation: super::fluids::FluidSim::default()
            .checkpoint(&mapping)
            .unwrap()
            .0,
        paused: vec![],
        entities: Default::default(),
        containers: Vec::new(),
        looted: Vec::new(),
        map: Default::default(),
        game_mode: Default::default(),
        time_of_day: None,
        daylight_cycle: true,
    };
    Writer::acquire(path, &id, &content)
        .unwrap()
        .write(&commit)
        .unwrap();
}

/// Loads exactly the content the saved World at `path` names, the way reopening it does.
#[cfg(test)]
pub(crate) fn reopen_world(
    path: &Path,
    mods: &Path,
    trust_file: &Path,
) -> Result<LoadedMods, String> {
    let opening = super::persistence::Opening::from_folder(path).unwrap();
    let settings = opening.settings(WorldSettings::default());
    load_with_opening(
        &opening.selection(),
        Some(&opening),
        mods,
        trust_file,
        &settings,
        |found, trust| {
            trust.grant_for_run(found).map_err(|e| e.to_string())?;
            Ok(true)
        },
    )
}

#[cfg(test)]
fn load_with(
    directory: &Path,
    trust_file: &Path,
    world: &WorldSettings,
    authorize: impl FnMut(&tesserae_mods::Found, &mut Trust) -> Result<bool, String>,
) -> Result<LoadedMods, String> {
    load_with_opening(
        &Selection::Everything,
        None,
        directory,
        trust_file,
        world,
        authorize,
    )
}

/// Declares every Mod in load order and resolves their names, as opening a World does but
/// without starting any instance. Validation shares it so it accepts exactly what loading does.
pub(crate) async fn declare_all(
    host: &ModHost,
    compiled: &[tesserae_mods::Compiled],
    world: &WorldSettings,
) -> Result<LoadedMods, String> {
    let mut loaded = LoadedMods::default();
    let mut behaviours = Vec::new();
    let mut declared_looks = Vec::new();
    let mut character_from: Option<String> = None;
    for component in compiled {
        let id = &component.found.manifest.id;
        let manifest = &component.found.manifest;
        loaded.required.push(tesserae_core::save::RequiredMod {
            id: id.clone(),
            version: manifest.version.clone(),
            contract: manifest.api.clone(),
            game: manifest.root,
            build_sha256: component.build_sha256.clone(),
        });
        let fault = |e| format!("mod `{id}`: {e}");
        let (instance, declaration) = if let Some(declaration) = component.declaration() {
            (None, declaration.clone())
        } else {
            let instance = host
                .instantiate(component, world.seed)
                .await
                .map_err(fault)?;
            let (mut instance, declaration) = instance.declare().await.map_err(fault)?;
            for line in instance.drain_log().lines {
                eprintln!("Mod `{id}` {:?}: {}", line.level, line.message);
            }
            (Some(instance), declaration)
        };
        let root = component.found.manifest.root;
        let applied = apply(
            declaration,
            id,
            &mut loaded.tables,
            &mut loaded.registry,
            root,
        )
        .map_err(|e| e.to_string())?;
        loaded.remove_times.extend(applied.remove_times);
        loaded.contact_damage.extend(applied.contact_damage);
        behaviours.push(applied.behaviour);
        declared_looks.push((id.clone(), applied.water_looks));
        for row in applied.appearance {
            if let Some(index) = loaded
                .registry
                .id_of(Kind::Material, &format!("{id}:{}", row.material))
            {
                if let Some(pixels) = row.texture {
                    loaded.textures.push(MaterialTexture::new(
                        index as MaterialId,
                        pixels,
                        row.variation,
                    ));
                }
                let c = row.color;
                loaded
                    .appearance
                    .push((index as MaterialId, [c.r, c.g, c.b, c.a]));
                if row.sway == tesserae_mods::Sway::Rooted {
                    loaded.sway.push(index as MaterialId);
                }
            }
        }
        if root {
            loaded.world = applied.world;
            loaded.view = applied.view;
            loaded.game = true;
            loaded.movement = applied.movement;
            loaded.map = applied.map;
            loaded.sky = applied.sky;
            loaded.look = applied.look;
            loaded.tools = applied.tools;
            loaded.survival = applied.survival;
        }
        if let Some(character) = applied.character {
            if let Some(first) = &character_from {
                return Err(format!(
                    "`{first}` and `{id}` both supply the character; a World has one"
                ));
            }
            character_from = Some(id.clone());
            loaded.character = Some(character);
        }
        loaded.mods.extend(instance);
    }
    // Every name is registered now; what flows, reacts and burns is fixed
    // before any Mod starts and the World opens.
    loaded.items =
        resolve_items(&behaviours, &loaded.tables, &loaded.registry).map_err(|e| e.to_string())?;
    loaded.sounds = resolve_sounds(&behaviours, &loaded.registry).map_err(|e| e.to_string())?;
    loaded.tables.markers =
        tesserae_mods::resolve_markers(&behaviours).map_err(|e| e.to_string())?;
    let biome_rows = biome_rows(&behaviours);
    let recipes = tesserae_mods::DeclaredRecipes::take(&mut behaviours);
    let plants = tesserae_mods::DeclaredPlants::take(&mut behaviours);
    let templates = tesserae_mods::DeclaredTemplates::take(&mut behaviours);
    let settlements = tesserae_mods::DeclaredSettlements::take(&mut behaviours);
    let underground = tesserae_mods::DeclaredUnderground::take(&mut behaviours);
    let water: Vec<String> = behaviours
        .iter()
        .flat_map(|b| b.tagged(WATER_TAG))
        .map(str::to_owned)
        .collect();
    let (ground, lake) =
        resolve(behaviours, &mut loaded.tables, &loaded.registry).map_err(|e| e.to_string())?;
    loaded.water_looks = water_looks(&water, &loaded.registry, &loaded.tables);
    for (mod_id, looks) in declared_looks {
        for (row, look) in looks.into_iter().enumerate() {
            let (id, look) = declared_look(&mod_id, row, look, &loaded.registry, &loaded.tables)?;
            match loaded.water_looks.iter_mut().find(|(m, _)| *m == id) {
                Some(slot) => slot.1 = look,
                None => loaded.water_looks.push((id, look)),
            }
        }
    }
    loaded.water_looks.sort_by_key(|&(id, _)| id);
    // Grown Materials decide which implicit Items exist, so Plants resolve
    // before the Items and are checked against them after.
    loaded.tables.plants = plants
        .resolve(&loaded.registry, &loaded.tables)
        .map_err(|e| e.to_string())?;
    plants
        .check_items(
            &loaded.tables.plants,
            &loaded.every_item(world.voxel_size).0,
        )
        .map_err(|e| e.to_string())?;
    loaded.tables.templates = templates
        .resolve(&loaded.registry, &loaded.tables)
        .map_err(|e| e.to_string())?;
    loaded.tables.settlements = settlements
        .resolve(&loaded.registry, &loaded.tables)
        .map_err(|e| e.to_string())?;
    // After the Plant table, because a surface feature may name a Plant.
    let (biomes, ores) = resolve_biomes(
        &biome_rows,
        &loaded.tables,
        &loaded.registry,
        lake.map(|l| l.material),
    )
    .map_err(|e| e.to_string())?;
    if !biomes.is_empty() || !ores.is_empty() {
        // A Mod's Biomes need a World to live in even when the Game sets no terrain.
        loaded.world.get_or_insert_with(WorldgenParams::default);
    }
    loaded.recipes = recipes
        .resolve(
            &loaded.every_item(world.voxel_size).0,
            &loaded.tables.uses.station_tags().collect::<Vec<_>>(),
        )
        .map_err(|e| e.to_string())?;
    let (lava, cave_biomes) = underground
        .resolve(&loaded.registry, &loaded.tables)
        .map_err(|e| e.to_string())?;
    if let Some(world) = &mut loaded.world {
        world.water = lake;
        world.ground = ground;
        world.biomes = biomes;
        world.ores = ores;
        world.lava = lava;
        world.cave_biomes = cave_biomes;
    }
    let every_item = loaded.every_item(world.voxel_size);
    let obtainable = super::obtainable::obtainable(&loaded, &every_item);
    // A fluid cell is exempt: a well is meant to be a Settlement's water, even where nothing else is.
    let refuse = |m| {
        let planted = loaded.tables.plants.planted_as(m).unwrap_or(m);
        if obtainable.materials.contains(&planted) || loaded.tables.fluids.contains(m) {
            return None;
        }
        let stations = obtainable.missing_stations(&loaded.recipes, &every_item, planted);
        let reason = "is not Obtainable: no Biome lays it, no Plant yields it and no Recipe makes \
                      it from what is";
        Some(if stations.is_empty() {
            reason.to_owned()
        } else {
            format!(
                "{reason} at a Station a Player can get (needs `{}`)",
                stations.join("`, `")
            )
        })
    };
    templates
        .check(&loaded.registry, refuse)
        .map_err(|e| e.to_string())?;
    settlements
        .check(&loaded.registry, refuse)
        .map_err(|e| e.to_string())?;
    let items = every_item.0;
    settlements.check_loot(&items).map_err(|e| e.to_string())?;
    loaded.biome_loot =
        tesserae_mods::biome_loot(&biome_rows, &items).map_err(|e| e.to_string())?;
    Ok(loaded)
}

fn load_with_opening(
    selection: &Selection,
    opening: Option<&super::persistence::Opening>,
    directory: &Path,
    trust_file: &Path,
    world: &WorldSettings,
    mut authorize: impl FnMut(&tesserae_mods::Found, &mut Trust) -> Result<bool, String>,
) -> Result<LoadedMods, String> {
    let installed = scan(directory).map_err(|e| e.to_string())?;
    let plan = plan(selection.choose(installed)?).map_err(|e| e.to_string())?;
    if plan.is_empty() {
        return Ok(LoadedMods::default());
    }
    let mut trust = Trust::load(trust_file);
    let mut accepted = Vec::new();
    for found in plan {
        if authorize(&found, &mut trust)? {
            accepted.push(found);
        }
    }
    for found in &accepted {
        for dependency in &found.manifest.depends {
            if !accepted
                .iter()
                .any(|other| &other.manifest.id == dependency)
            {
                return Err(format!(
                    "mod `{}` depends on skipped Mod `{dependency}`",
                    found.manifest.id
                ));
            }
        }
    }
    if accepted.is_empty() {
        return Ok(LoadedMods::default());
    }
    let host = ModHost::new().map_err(|e| e.to_string())?;
    let compiled = host.load(accepted, &trust).map_err(|e| e.to_string())?;
    let loaded = bevy::tasks::block_on(async {
        let mut loaded = declare_all(&host, &compiled, world).await?;
        if let Some(recovered) = opening.and_then(|o| o.recovered.as_ref()) {
            let (content, _) = super::persistence::content(&loaded);
            recovered
                .commit
                .compatible(&content)
                .map_err(|e| e.to_string())?;
        }
        let info = opening.map_or_else(
            || WorldInfo {
                voxel_size_m: world.voxel_size,
                seed: world.seed,
                world_id: String::new(),
                reopened: false,
            },
            |o| o.info(world),
        );
        start_all(&mut loaded, info).await?;
        Ok::<_, String>(loaded)
    })?;
    for instance in &loaded.mods {
        eprintln!("Loaded Mod `{}`", instance.id());
    }
    Ok(loaded)
}

/// Runs every declared component's `start`, in load order, once all names are registered.
pub(crate) async fn start_all(loaded: &mut LoadedMods, info: WorldInfo) -> Result<(), String> {
    let listed = |kind| {
        loaded
            .registry
            .names(kind)
            .map(|(id, name)| tesserae_mods::RegisteredId {
                id: id as u32,
                name: name.to_owned(),
            })
            .collect()
    };
    let ids = Registered {
        materials: listed(Kind::Material),
        shapes: listed(Kind::Shape),
    };
    let instances = std::mem::take(&mut loaded.mods);
    for instance in instances {
        let id = instance.id().to_owned();
        let instance = instance
            .start(info.clone(), ids.clone())
            .await
            .map_err(|e| format!("mod `{id}`: {e}"))?;
        loaded.mods.push(instance);
    }
    Ok(())
}

/// Registers what every World shares; [`install`] then builds what this one
/// needs from its Mods.
pub(super) fn plugin(app: &mut App) {
    app.add_plugins(runtime::plugin)
        .add_session_message::<MaterialTextures>()
        .add_session_message::<CharacterModel>()
        .add_session_message::<MaterialPalette>()
        .add_session_message::<MaterialWaterLooks>()
        .add_session_message::<crate::content::WorldLook>()
        .add_session_message::<crate::content::MaterialSway>()
        .add_session_message::<crate::content::WorldWind>()
        .add_session_message::<ContentCatalogue>()
        .add_session_message::<crate::content::WorldFacts>()
        .add_session_message::<crate::content::SoundLibrary>()
        .add_session_message::<crate::content::MarkerKinds>()
        .add_session_message::<crate::content::MapPermitted>()
        .add_session_message::<crate::content::SoundscapeLibrary>()
        .add_session_message::<crate::content::RecipeBook>()
        .on_session_start(install)
        .add_session_systems(SessionTeardown, release_mods);
}

/// Mod instances drop first, so no guest call outlives the World it ran in.
fn release_mods(world: &mut World) {
    world.remove_non_send::<LoadedMods>();
    world.remove_resource::<runtime::ModJobs>();
}

fn install(world: &mut World) {
    let loaded = world.remove_non_send::<LoadedMods>().unwrap_or_default();
    let voxel_size = world
        .get_resource::<WorldSettings>()
        .map_or(WorldSettings::default().voxel_size, |w| w.voxel_size);
    let items = loaded.every_item(voxel_size);
    let templates = loaded
        .world_templates
        .unwrap_or_else(|| loaded.tables.templates.clone());
    let settlements = loaded
        .world_settlements
        .unwrap_or_else(|| loaded.tables.settlements.clone());
    let loot = loaded.world_biome_loot.unwrap_or(loaded.biome_loot);
    let markers = crate::content::MarkerKinds(loaded.tables.markers.clone());
    let tables = super::ContentTables::from_loaded(loaded.tables, loaded.game);
    let reopened = world
        .get_resource::<super::persistence::Persistence>()
        .is_some_and(|p| p.reopened_eye.is_some());
    let params = if reopened {
        loaded.world.unwrap_or_default()
    } else {
        super::worldgen_params(loaded.world)
    };
    let mut catalogue = catalogue(
        &loaded.registry,
        &tables.0,
        params.water.map(|lake| lake.material),
        params.ground.map(|ground| ground.rock),
    );
    let colours: HashMap<MaterialId, [u8; 4]> = loaded.appearance.iter().copied().collect();
    let colour = |m: MaterialId| colours.get(&m).copied().unwrap_or([128, 128, 128, 255]);
    let ground = params
        .ground
        .map_or([96, 128, 72, 255], |g| colour(g.surface));
    for (entry, template) in catalogue.templates.iter_mut().zip(&tables.0.templates) {
        entry.thumbnails = [0, 1, 2, 3]
            .map(|q| crate::content::template_thumbnail(template, Turn::new(q), colour, ground));
    }
    catalogue.tools = loaded
        .tools
        .iter()
        .enumerate()
        .map(|(i, tool)| CatalogueTool {
            id: super::tool::ToolId(i as u16),
            name: tool.name.clone(),
            kind: tool.kind,
        })
        .collect();
    catalogue.game = loaded
        .required
        .iter()
        .find(|m| m.game)
        .map(|m| m.id.clone());
    for (id, duration) in loaded.remove_times {
        if let Some(material) = catalogue.materials.iter_mut().find(|m| m.id == id) {
            material.remove_time = duration;
        }
    }
    if let Some(policy) = loaded.movement {
        world.insert_resource(super::player::MovementPolicy {
            flight: policy.allow_flight,
            physics: policy.allow_physics,
            initial: Some(if policy.start_in_flight {
                super::player::MovementMode::Flight
            } else {
                super::player::MovementMode::Physics
            }),
        });
    }
    let map_permitted = loaded.map.is_none_or(|policy| policy.enabled);
    world.insert_resource(super::map::MapPolicy {
        enabled: map_permitted,
    });
    world.write_message(crate::content::MapPermitted(map_permitted));
    let placing = super::items::PlacingItems::new(
        catalogue
            .materials
            .iter()
            .map(|m| (m.id, m.name.as_str(), placeable(&tables.0, m.id))),
        &items,
    );
    world.insert_resource(tables);
    world.insert_resource(super::tool::Tools(loaded.tools));
    world.insert_resource(super::sound::SoundTable::new(&loaded.sounds));
    world.insert_resource(super::soundscape::Soundscapes::new(&loaded.sounds));
    world.write_message(markers);
    world.write_message(crate::content::SoundscapeLibrary::new(&loaded.sounds));
    world.write_message(crate::content::SoundLibrary::new(loaded.sounds));
    world.insert_resource(
        super::survival::Survival::new(loaded.survival.unwrap_or_default(), loaded.contact_damage)
            .named(|id| {
                catalogue
                    .materials
                    .iter()
                    .find(|m| m.id == id)
                    .map(|m| m.name.clone())
            }),
    );
    world.write_message(crate::content::ItemLooks(
        items
            .0
            .iter()
            .map(|item| crate::content::ItemLook {
                name: item.name.clone(),
                size_m: item.size_m,
                color: item.color,
                material: item.material,
                max_stack: item.max_stack,
                texture: item.texture.as_deref().map(Into::into),
            })
            .collect(),
    ));
    world.write_message(crate::content::RecipeBook(loaded.recipes.clone()));
    world.insert_resource(super::craft::Recipes(loaded.recipes));
    world.insert_resource(placing);
    world.insert_resource(items);
    world.insert_resource(WorldParameters(params, templates, settlements, loot));
    let declared = super::streaming::declared_streaming(loaded.view);
    world.insert_resource(declared.low());
    world.insert_resource(declared);
    world.insert_resource(runtime::ModJobs::new(loaded.registry, loaded.mods));
    let (name, default_mode) = world
        .get_resource::<super::persistence::Persistence>()
        .map(|p| (p.name().map(str::to_owned), p.default_mode()))
        .unwrap_or_default();
    let settings = world
        .get_resource::<WorldSettings>()
        .copied()
        .unwrap_or_default();
    let generation = &world.resource::<WorldParameters>().0;
    let (generator, climate) = (generation.generator, generation.climate);
    world.write_message(crate::content::WorldFacts {
        name,
        game: loaded
            .required
            .iter()
            .find(|m| m.game)
            .map(|m| (m.id.clone(), m.version.clone())),
        voxel_size_m: settings.voxel_size,
        seed: settings.seed,
        biomes: world
            .resource::<WorldParameters>()
            .0
            .biomes
            .as_slice()
            .iter()
            .map(|b| b.name.as_str().to_owned())
            .collect(),
        cave_biomes: world
            .resource::<WorldParameters>()
            .0
            .cave_biomes
            .as_slice()
            .iter()
            .map(|b| b.name.as_str().to_owned())
            .collect(),
        default_mode,
        generator,
        temperature_size_m: climate.temperature_size_m,
        humidity_size_m: climate.humidity_size_m,
    });
    world.write_message(MaterialPalette(loaded.appearance));
    world.write_message(MaterialWaterLooks(loaded.water_looks));
    world.write_message(crate::content::MaterialSway(loaded.sway));
    world.write_message(crate::content::WorldLook(
        loaded.look.unwrap_or(tesserae_core::look::Look::NEUTRAL),
    ));
    world.write_message(crate::content::WorldWind(tesserae_core::wind::wind(
        settings.seed,
    )));
    world.write_message(MaterialTextures(loaded.textures));
    world.write_message(CharacterModel(loaded.character.map(std::sync::Arc::new)));
    world.write_message(catalogue);
}

/// The tag that makes a blended Fluid Material water.
const WATER_TAG: &str = "water";

/// A Mod's declared water look over pure water's, refused unless it names one of the Mod's own
/// blended Fluids.
fn declared_look(
    mod_id: &str,
    row: usize,
    declared: tesserae_mods::WaterLook,
    registry: &Registry,
    tables: &Tables,
) -> Result<(MaterialId, WaterLook), String> {
    let refuse = |why: &str| {
        format!(
            "mod `{mod_id}`: water-looks[{row}].material `{}` {why}",
            declared.material
        )
    };
    let id = registry
        .id_of(Kind::Material, &format!("{mod_id}:{}", declared.material))
        .ok_or_else(|| refuse("is not one of its Materials"))? as MaterialId;
    if tables.materials.def(id).render != tesserae_core::RenderClass::Blend
        || !tables.fluids.contains(id)
    {
        return Err(refuse("is not a blended Fluid"));
    }
    let linear = |r, g, b| {
        let l = Color::srgb_u8(r, g, b).to_linear();
        [l.red, l.green, l.blue]
    };
    let pure = WaterLook::PURE;
    Ok((
        id,
        WaterLook {
            absorption_per_m: declared
                .absorption_per_m
                .map_or(pure.absorption_per_m, |(r, g, b)| [r, g, b]),
            scatter: declared
                .scatter
                .map_or(pure.scatter, |c| linear(c.r, c.g, c.b)),
            roughness: declared.roughness.unwrap_or(pure.roughness),
            foam: declared.foam.map_or(pure.foam, |c| linear(c.r, c.g, c.b)),
        },
    ))
}

/// Pure water's look for each of `tagged` that is a blended Fluid; glass or a solid tagged `water`
/// draws as before.
fn water_looks(
    tagged: &[String],
    registry: &Registry,
    tables: &Tables,
) -> Vec<(MaterialId, WaterLook)> {
    let mut looks: Vec<_> = tagged
        .iter()
        .filter_map(|name| registry.id_of(Kind::Material, name))
        .map(|id| id as MaterialId)
        .filter(|&id| {
            tables.materials.def(id).render == tesserae_core::RenderClass::Blend
                && tables.fluids.contains(id)
        })
        .map(|id| (id, WaterLook::PURE))
        .collect();
    looks.sort_by_key(|&(id, _)| id);
    looks.dedup_by_key(|&mut (id, _)| id);
    looks
}

pub(in crate::server) fn catalogue(
    registry: &Registry,
    tables: &Tables,
    lake: Option<MaterialId>,
    rock: Option<MaterialId>,
) -> ContentCatalogue {
    let materials = registry
        .names(Kind::Material)
        .map(|(id, name)| {
            let id = id as MaterialId;
            CatalogueMaterial {
                remove_time: tesserae_mods::DEFAULT_REMOVE_TIME,
                id,
                name: name.to_owned(),
                solid: tables.materials.def(id).solid,
                fluid: tables.fluids.rank(id),
                burns: tables.combustion.contains(id),
                shape: tables
                    .uses
                    .shape(id)
                    .or_else(|| tables.plants.fixed_shape(id)),
                door: tables.uses.door(id),
            }
        })
        .collect();
    let shapes = (0..tables.shapes.len())
        .map(|id| {
            let id = id as ShapeId;
            CatalogueShape {
                id,
                name: registry
                    .names(Kind::Shape)
                    .find(|&(named, _)| named == id as usize)
                    .map(|(_, name)| name.to_owned())
                    .expect("registered Shape name"),
                geometry: tables.shapes.preview_geometry(id),
                turnable: id != SHAPE_FULL_CUBE && !tables.shapes.is_connected_shape(id),
                fixed: tables.uses.fixes(id),
                // Any non-air Material: air has no Shape.
                form: tables.shapes.form_of(tesserae_core::Voxel::shaped(
                    1,
                    id,
                    tesserae_core::Orientation::IDENTITY,
                )),
            }
        })
        .collect();
    ContentCatalogue {
        game: None,
        materials,
        shapes,
        lake,
        rock,
        tools: Vec::new(),
        templates: tables
            .templates
            .iter()
            .map(|t| CatalogueTemplate {
                name: t.name.clone(),
                size_m: t.size_m(),
                thumbnails: Default::default(),
            })
            .collect(),
    }
}

#[cfg(test)]
pub(super) fn terra_for_save(
    opening: &super::persistence::Opening,
    world: &WorldSettings,
) -> LoadedMods {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../games/terra/dist/mods");
    load_with_opening(
        &opening.selection(),
        Some(opening),
        &path,
        &path.join("unused-trust.json"),
        world,
        |found, trust| {
            trust.grant_for_run(found).map_err(|e| e.to_string())?;
            Ok(true)
        },
    )
    .expect("build terra with scripts/build-guests")
}

#[cfg(test)]
pub(in crate::server) mod demo_games;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terras_preview_is_drawn_around_the_spawn_the_server_finds() {
        use tesserae_core::terrain_preview::Frame;
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../games/terra/dist/mods");
        let scan = tesserae_mods::scan(&path).unwrap();
        // Terra and the Mods it requires, which are all the Mods its dist folder holds.
        let terra = scan.games.into_iter().filter(|g| g.manifest.id == "terra");
        let found = terra.chain(scan.mods).collect();
        let declared = preview(found, &path.join("unused-trust.json"), false).unwrap();
        let source = declared.source.expect("Terra draws a preview");
        let image = source.render(42, 1.0, None, &Frame::CREATE).unwrap();
        let loaded = terra_for_save(
            &super::super::persistence::Opening::ephemeral(),
            &WorldSettings::default(),
        );
        let server =
            tesserae_core::Worldgen::new(42, 1.0, super::super::worldgen_params(loaded.world))
                .with_templates(&loaded.tables.templates)
                .with_settlements(&loaded.tables.settlements);
        assert_eq!(image.centre_m, server.spawn_m());
        let colours: std::collections::BTreeSet<_> = image.rgba.chunks(4).collect();
        assert!(colours.len() > 16, "Terra's ground and water show");
    }

    #[test]
    fn a_declared_ground_stays_offered_though_it_is_no_plain_block() {
        let loaded = terra_for_save(
            &super::super::persistence::Opening::ephemeral(),
            &WorldSettings::default(),
        );
        let crystal = loaded
            .registry
            .names(Kind::Material)
            .find(|(_, name)| *name == "terra:crystal")
            .map(|(id, _)| id as MaterialId)
            .unwrap();
        let mut params = super::super::worldgen_params(loaded.world);
        assert!(
            !ground_materials(&params, &loaded.tables, &loaded.registry, Some("terra"))
                .contains(&crystal)
        );
        let ground = params.ground.as_mut().unwrap();
        ground.surface = crystal;
        assert!(
            ground_materials(&params, &loaded.tables, &loaded.registry, Some("terra"))
                .contains(&crystal)
        );
    }

    #[test]
    fn terras_ground_can_be_made_of_its_terrain_and_the_plain_blocks_of_mods_it_takes_ground_from()
    {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../games/terra/dist/mods");
        let scan = tesserae_mods::scan(&path).unwrap();
        let terra = scan.games.into_iter().filter(|g| g.manifest.id == "terra");
        let found = terra.chain(scan.mods).collect();
        let declared = preview(found, &path.join("unused-trust.json"), false).unwrap();
        assert_eq!(
            declared.materials,
            [
                "strata:stone",
                "strata:basalt",
                "strata:clay",
                "strata:sand",
                "strata:soil",
                "strata:turf",
                "terra:ash",
                "terra:stone",
                "terra:dirt",
                "terra:grass",
                "terra:sand",
                "terra:snow",
            ]
        );
    }
    use crate::render::chunk_material::ChunkMaterialExtension;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/phase7-runs");
            fs::create_dir_all(&base).unwrap();
            loop {
                let path = base.join(format!(
                    "t06-test-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("{e}"),
                }
            }
        }
        fn add(&self, id: &str, guest: &str, extra: &str) {
            self.add_on("0.1", id, guest, extra);
        }
        fn add_on(&self, api: &str, id: &str, guest: &str, extra: &str) {
            let folder = if extra.contains("root = true") {
                "games"
            } else {
                "mods"
            };
            let dir = self.0.join(folder).join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("mod.toml"), format!("id = \"{id}\"\nversion = \"0.1.0\"\napi = \"{api}\"\nwasm = \"mod.wasm\"\n{extra}\n")).unwrap();
            fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(format!("../../target/guests/{guest}.wasm")),
                dir.join("mod.wasm"),
            )
            .unwrap();
        }
        fn load(&self, mode: TrustMode) -> Result<LoadedMods, String> {
            load(
                &self.0.join("mods"),
                &self.0.join("trust.json"),
                mode,
                &WorldSettings {
                    seed: 123,
                    voxel_size: 0.5,
                },
            )
        }
        fn game(&self) {
            self.add("world", "world-loader", "root = true");
            self.add("zextra", "catalog", "");
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn data(s: &Scratch, id: &str, root: bool, extra: &str, content: &str) -> PathBuf {
        let dir = s.0.join(if root { "games" } else { "mods" }).join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("mod.toml"), format!("id = \"{id}\"\nversion = \"0.1.0\"\napi = \"0.3\"\nroot = {root}\ndeclaration = \"content.toml\"\n{extra}\n")).unwrap();
        fs::write(dir.join("content.toml"), content).unwrap();
        fs::write(dir.join("skin.png"), png(64, 64, 0)).unwrap();
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tesserae-mods/tests/fixtures/sounds");
        fs::create_dir_all(dir.join("sounds")).unwrap();
        fs::copy(fixtures.join("mono.ogg"), dir.join("sounds/crack.ogg")).unwrap();
        fs::copy(fixtures.join("stereo.ogg"), dir.join("sounds/wind.ogg")).unwrap();
        dir
    }

    const DATA_GAME: &str = r#"
[[materials]]
name = "rock"
emission = 0
dimming = 15
occlusion = "opaque"
render = "opaque"
solid = true
[[appearance]]
material = "rock"
color = [80, 90, 100, 255]
[world.ground]
rock = "plain:rock"
soil = "plain:rock"
surface = "plain:rock"
"#;

    #[test]
    fn data_game_registers_ground_and_colour_without_guest_callbacks() {
        let s = Scratch::new();
        data(&s, "plain", true, "", DATA_GAME);
        let loaded = s.load(TrustMode::All).unwrap();
        assert!(loaded.game);
        assert!(loaded.mods.is_empty());
        assert_eq!(loaded.registry.id_of(Kind::Material, "plain:rock"), Some(8));
        assert_eq!(loaded.world.unwrap().ground.unwrap().rock, 8);
        assert_eq!(loaded.appearance, [(8, [80, 90, 100, 255])]);
        let catalogue = catalogue(&loaded.registry, &loaded.tables, None, Some(8));
        assert!(
            catalogue
                .materials
                .iter()
                .any(|m| m.name == "plain:rock" && m.solid)
        );
    }

    #[test]
    fn only_blended_fluids_tagged_water_are_water() {
        let s = Scratch::new();
        let fluid = |name: &str| {
            format!(
                "[[fluids]]\nmaterial = \"plain:{name}\"\nreach-m = 7.0\nsideways-m-per-s = 4.0\n\
                 downward-m-per-s = 8.0\nrecession-m-per-s = 4.0\nreset-drop-m = 0.5\n\
                 waterlogs = false\nextinguishes = false\n"
            )
        };
        let material = |name: &str, render: &str, solid: bool, tags: &str| {
            format!(
                "[[materials]]\nname = \"{name}\"\nemission = 0\ndimming = 2\n\
                 occlusion = \"same-material\"\nrender = \"{render}\"\nsolid = {solid}\n\
                 tags = [{tags}]\n"
            )
        };
        let content = [
            DATA_GAME.to_owned(),
            material("water", "blend", false, "\"water\""),
            material("glass", "blend", true, "\"water\""),
            material("steam", "blend", false, ""),
            material("brine", "blend", false, "\"salt\", \"water\""),
            fluid("water"),
            fluid("steam"),
            fluid("brine"),
        ]
        .concat();
        data(&s, "plain", true, "", &content);
        let loaded = s.load(TrustMode::All).unwrap();
        let id = |name: &str| {
            loaded
                .registry
                .id_of(Kind::Material, &format!("plain:{name}"))
                .unwrap() as MaterialId
        };
        assert_eq!(
            loaded.water_looks,
            [
                (id("water"), WaterLook::PURE),
                (id("brine"), WaterLook::PURE)
            ]
        );
    }

    #[test]
    fn a_water_look_naming_a_material_that_is_not_a_blended_fluid_is_refused() {
        let s = Scratch::new();
        let content = format!("{DATA_GAME}\n[[water-looks]]\nmaterial = \"rock\"\n");
        data(&s, "plain", true, "", &content);
        let Err(error) = s.load(TrustMode::All) else {
            panic!("rock is no water");
        };
        assert!(
            error.contains("plain") && error.contains("water-looks[0]") && error.contains("rock"),
            "{error}"
        );
    }

    #[test]
    fn data_errors_use_shared_validation_and_name_the_mod_and_field() {
        for (content, root, field) in [
            ("[world]\nrelief-m = 10.0", false, "world.relief-m"),
            ("[world]\nrelief-m = -1.0", true, "relief"),
            ("[world]\nrelief-m = nan", true, "relief"),
            (
                "[world.ground]\nrock='missing:rock'\nsoil='missing:rock'\nsurface='missing:rock'",
                true,
                "ground.rock",
            ),
            (
                "[[materials]]\nname='rock'\nemission=16\ndimming=15\nocclusion='opaque'\nrender='opaque'\nsolid=true",
                false,
                "emission",
            ),
            ("[world]\nwater = {}", true, "water"),
            ("[[materials]]\nname='rock'\nextra=1", false, "extra"),
            (
                "[[appearance]]\nmaterial='rock'\ncolor=[256,0,0,255]",
                false,
                "color",
            ),
            ("[world.ground]\nrock = [", true, "declaration"),
        ] {
            let s = Scratch::new();
            data(&s, "plain", root, "", content);
            let error = s
                .load(TrustMode::All)
                .err()
                .expect("invalid data must fail");
            assert!(error.contains("plain") && error.contains(field), "{error}");
        }
    }

    #[test]
    fn mixed_data_dependencies_register_before_consumers_and_keep_guest_callbacks() {
        let s = Scratch::new();
        data(&s, "plain", true, "depends = ['middle']", DATA_GAME);
        data(
            &s,
            "base",
            false,
            "",
            &DATA_GAME
                .split("[world.ground]")
                .next()
                .unwrap()
                .replace("rock", "ore"),
        );
        s.add("middle", "catalog", "depends = ['base']");
        let loaded = s.load(TrustMode::All).unwrap();
        assert_eq!(required_ids(&loaded), ["base", "middle", "plain"]);
        assert_eq!(
            loaded.mods.iter().map(ModInstance::id).collect::<Vec<_>>(),
            ["middle"]
        );
        assert_eq!(loaded.registry.id_of(Kind::Material, "base:ore"), Some(8));
        assert_eq!(loaded.registry.id_of(Kind::Material, "middle:m0"), Some(9));
        assert_eq!(
            loaded.registry.id_of(Kind::Material, "plain:rock"),
            Some(17)
        );
        assert_eq!(
            loaded.tables.materials.def(8),
            loaded.tables.materials.def(17)
        );
        let pure = Scratch::new();
        data(
            &pure,
            "equivalent",
            false,
            "",
            "[[materials]]\nname='m0'\nemission=0\ndimming=0\nocclusion='never'\nrender='opaque'\nsolid=true",
        );
        assert_eq!(
            pure.load(TrustMode::All).unwrap().tables.materials.def(8),
            loaded.tables.materials.def(9)
        );
    }

    fn character_mod(world: &str) -> String {
        format!(
            "{world}\n[world.character]\nskin = \"skin.png\"\n{}",
            include_str!("../../../tesserae-mods/tests/fixtures/data/character.toml"),
        )
    }

    #[test]
    fn a_mod_can_supply_the_character_of_a_game_that_has_none() {
        let s = Scratch::new();
        data(&s, "plain", true, "depends = [\"wanderer\"]", DATA_GAME);
        data(&s, "wanderer", false, "", &character_mod(""));
        let loaded = s.load(TrustMode::All).unwrap();
        assert_eq!(loaded.character.as_ref().unwrap().bones.len(), 2);
        assert_eq!(
            loaded.world.unwrap().relief_m,
            WorldgenParams::default().relief_m
        );
    }

    #[test]
    fn two_character_sources_fail_naming_both() {
        let s = Scratch::new();
        data(
            &s,
            "plain",
            true,
            "depends = [\"wanderer\"]",
            &format!("{DATA_GAME}\n{}", character_mod("")),
        );
        data(&s, "wanderer", false, "", &character_mod(""));
        let error = s.load(TrustMode::All).err().unwrap();
        assert!(
            error.contains("`wanderer` and `plain` both supply the character"),
            "{error}"
        );

        let t = Scratch::new();
        data(&t, "plain", true, "depends = [\"a\", \"b\"]", DATA_GAME);
        data(&t, "a", false, "", &character_mod(""));
        data(&t, "b", false, "", &character_mod(""));
        let error = t.load(TrustMode::All).err().unwrap();
        assert!(error.contains("both supply the character"), "{error}");
    }

    #[test]
    fn a_mod_may_not_set_any_other_part_of_the_world() {
        for (world, field) in [
            ("[world]\nrelief-m = 10.0", "world.relief-m"),
            (
                "[world.movement]\nallow-flight = true\nallow-physics = true\nstart-in-flight = false",
                "world.movement",
            ),
            ("[world.smoothing]\nmin-rise-m = 0.5", "world.smoothing"),
            ("[world.map]\nenabled = false", "world.map"),
        ] {
            let s = Scratch::new();
            data(&s, "plain", true, "depends = [\"wanderer\"]", DATA_GAME);
            data(&s, "wanderer", false, "", &character_mod(world));
            let error = s.load(TrustMode::All).err().unwrap();
            assert!(
                error.contains("mod `wanderer`") && error.contains(field),
                "{field}: {error}"
            );
        }
    }

    fn full_game() -> String {
        format!(
            "{}\n[world.character]\nskin = \"skin.png\"\n{}",
            include_str!("../../../tesserae-mods/tests/fixtures/data/full.toml"),
            include_str!("../../../tesserae-mods/tests/fixtures/data/character.toml"),
        )
    }

    #[test]
    fn data_game_fluids_reactions_combustion_and_tool_reach_native_simulation() {
        let s = Scratch::new();
        data(&s, "full", true, "", &full_game());
        let loaded = s.load(TrustMode::All).unwrap();
        let id = |name| loaded.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
        let names: Vec<_> = loaded
            .sounds
            .sounds
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, ["full:crack", "full:wind", "full:tune"]);
        let scapes: Vec<_> = loaded
            .sounds
            .soundscapes
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(scapes, ["full:surface", "full:cave"]);
        assert_eq!(loaded.sounds.material_sounds[0].0, id("full:rock"));
        let (water, lava, wood, ash, rock) = (
            id("full:water"),
            id("full:lava"),
            id("full:wood"),
            id("full:ash"),
            id("full:rock"),
        );
        assert!(loaded.mods.is_empty() && loaded.game);
        assert!(loaded.tables.fluids.get(water).unwrap().extinguishes);
        assert!(loaded.tables.fluids.get(lava).unwrap().heat.is_some());
        let rules = loaded.tables.reactions.rules();
        assert_eq!((rules.len(), rules[0].product), (1, Some(rock)));
        assert!(loaded.tables.combustion.get(wood).is_some());
        assert!(loaded.tables.combustion.get(ash).is_some());
        assert_eq!(loaded.registry.id_of(Kind::Shape, "full:fence"), Some(5));
        assert!(loaded.tables.shapes.any_connected());
        assert_eq!(
            loaded.world.as_ref().unwrap().water.unwrap().material,
            water
        );
        assert_eq!(loaded.view.unwrap().view_distance_m, 160.0);
        assert_eq!(loaded.character.as_ref().unwrap().bones.len(), 2);
        assert!(loaded.movement.unwrap().allow_flight);
        let catalogue = published_catalogue(loaded);
        assert_eq!(catalogue.lake, Some(water));
        assert_eq!(
            catalogue.tools,
            vec![
                CatalogueTool {
                    id: crate::server::tool::ToolId(0),
                    name: "full:ruler".into(),
                    kind: tesserae_mods::ToolKind::Measure,
                },
                CatalogueTool {
                    id: crate::server::tool::ToolId(1),
                    name: "full:builder".into(),
                    kind: tesserae_mods::ToolKind::Place,
                },
            ]
        );
        let [cairn] = &catalogue.templates[..] else {
            panic!("one Template: {:?}", catalogue.templates.len());
        };
        assert_eq!(
            (cairn.name.as_str(), cairn.size_m),
            ("full:cairn", [1.0, 0.5, 1.0])
        );
        assert!(
            cairn
                .thumbnails
                .iter()
                .all(|t| t.len() == crate::content::THUMBNAIL_PX.pow(2) * 4),
            "a thumbnail at each turn"
        );
        let material = |m: MaterialId| catalogue.materials.iter().find(|c| c.id == m).unwrap();
        assert!(material(lava).fluid.is_some() && !material(lava).solid);
        assert!(material(wood).burns && material(wood).solid);
    }

    #[test]
    fn a_doors_open_material_has_no_item_of_its_own() {
        let s = Scratch::new();
        data(&s, "full", true, "", &full_game());
        let loaded = s.load(TrustMode::All).unwrap();
        let id = |name| loaded.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
        let (wood, ash) = (id("full:wood"), id("full:ash"));
        assert_eq!(loaded.tables.uses.door(ash).map(|d| d.closed), Some(wood));
        let mut app = App::new();
        app.insert_non_send(loaded).add_plugins(plugin);
        let items = app.world().resource::<super::super::items::Items>();
        assert!(items.0.iter().all(|item| item.material != Some(ash)));
        let placing = app.world().resource::<super::super::items::PlacingItems>();
        assert_eq!(placing.item(ash), None);
        assert_eq!(placing.material("full:log"), Some(wood));
    }

    const WET: &str = r#"
[[materials]]
name = "gem"
emission = 0
dimming = 15
occlusion = "opaque"
render = "opaque"
solid = true
[[biomes]]
name = "wet"
temperature = 0.3
humidity = 0.9
[[ores]]
material = "base:gem"
min-depth-m = 5.0
max-depth-m = 50.0
vein-size-m = 2.0
rarity = 0.1
biomes = ["plain:dry"]
"#;

    #[test]
    fn a_mod_adds_biomes_and_ores_after_the_games_in_dependency_order() {
        let s = Scratch::new();
        let game = format!(
            "{DATA_GAME}\n[world.climate]\ntemperature-size-m = 300.0\nhumidity-size-m = 700.0\n\
             [[biomes]]\nname = \"dry\"\ntemperature = 0.8\nhumidity = 0.1\n"
        );
        data(&s, "plain", true, "depends = ['base']", &game);
        data(&s, "base", false, "", WET);
        let world = s.load(TrustMode::All).unwrap().world.unwrap();
        let names: Vec<_> = world
            .biomes
            .as_slice()
            .iter()
            .map(|b| b.name.as_str())
            .collect();
        assert_eq!(names, ["base:wet", "plain:dry"]);
        assert_eq!(world.climate.temperature_size_m, 300.0);
        let ore = world.ores.as_slice();
        assert_eq!(ore.len(), 1);
        assert_eq!(
            ore[0].biomes.ids().map(|id| id.index()).collect::<Vec<_>>(),
            [1]
        );
        assert_eq!(world.generator, tesserae_core::save::GENERATOR_VERSION);
    }

    #[test]
    fn the_session_reports_the_world_s_facts_for_the_menu() {
        let s = Scratch::new();
        let game =
            format!("{DATA_GAME}\n[[biomes]]\nname = \"dry\"\ntemperature = 0.8\nhumidity = 0.1\n");
        data(&s, "plain", true, "depends = ['base']", &game);
        data(&s, "base", false, "", WET);
        let loaded = s.load(TrustMode::All).unwrap();
        let mut app = App::new();
        app.insert_non_send(loaded)
            .insert_resource(WorldSettings {
                seed: 123,
                voxel_size: 0.5,
            })
            .add_plugins(plugin)
            .add_systems(Startup, super::super::open_world);
        let facts = app
            .world_mut()
            .resource_mut::<Messages<crate::content::WorldFacts>>()
            .drain()
            .next()
            .expect("the facts are sent at session start");
        assert_eq!(
            facts,
            crate::content::WorldFacts {
                name: None,
                game: Some(("plain".into(), "0.1.0".into())),
                voxel_size_m: 0.5,
                seed: 123,
                biomes: vec!["base:wet".into(), "plain:dry".into()],
                cave_biomes: Vec::new(),
                default_mode: crate::server::game_mode::GameMode::Creative,
                generator: tesserae_core::save::GENERATOR_VERSION,
                temperature_size_m: tesserae_core::climate::ClimateParams::default()
                    .temperature_size_m,
                humidity_size_m: tesserae_core::climate::ClimateParams::default().humidity_size_m,
            }
        );
    }

    #[test]
    fn the_facts_carry_the_games_climate_sizes_and_the_worlds_generator() {
        let s = Scratch::new();
        let game = format!(
            "{DATA_GAME}\n[world.climate]\ntemperature-size-m = 300.0\nhumidity-size-m = 700.0\n\
             [[biomes]]\nname = \"dry\"\ntemperature = 0.8\nhumidity = 0.1\n"
        );
        data(&s, "plain", true, "depends = ['base']", &game);
        data(&s, "base", false, "", WET);
        let loaded = s.load(TrustMode::All).unwrap();
        let mut app = App::new();
        app.insert_non_send(loaded)
            .insert_resource(WorldSettings {
                seed: 1,
                voxel_size: 0.5,
            })
            .add_plugins(plugin)
            .add_systems(Startup, super::super::open_world);
        let facts = app
            .world_mut()
            .resource_mut::<Messages<crate::content::WorldFacts>>()
            .drain()
            .next()
            .expect("the facts are sent at session start");
        assert_eq!(
            (
                facts.generator,
                facts.temperature_size_m,
                facts.humidity_size_m
            ),
            (tesserae_core::save::GENERATOR_VERSION, 300.0, 700.0)
        );
    }

    #[test]
    fn a_mod_may_add_biomes_to_a_game_that_declares_no_world() {
        let s = Scratch::new();
        data(&s, "plain", true, "depends = ['base']", "");
        data(&s, "base", false, "", &WET.replace("plain:dry", "base:wet"));
        let world = s.load(TrustMode::All).unwrap().world.unwrap();
        assert_eq!(world.biomes.len(), 1);
        assert_eq!(world.ores.len(), 1);
        let bare = tesserae_core::WorldgenParams::default();
        assert_eq!(
            tesserae_core::WorldgenParams {
                biomes: bare.biomes,
                ores: bare.ores,
                ..world
            },
            bare
        );
    }

    #[test]
    fn a_game_with_no_biomes_loads_exactly_as_before() {
        let s = Scratch::new();
        data(&s, "plain", true, "", DATA_GAME);
        let world = s.load(TrustMode::All).unwrap().world.unwrap();
        assert!(world.biomes.is_empty() && world.ores.is_empty());
        assert_eq!(world.climate, tesserae_core::ClimateParams::default());
    }

    const HUT_BIOME: &str = r#"[[biomes]]
name = "huts"
temperature = 0.5
humidity = 0.5
structures = [{ template = "plain:hut", spacing-m = 64.0, chance = 0.5 }]
"#;

    /// A Game whose ground is all rock, with planks and gem nothing lays, and a Biome standing a
    /// hut of rock and planks.
    fn hut_game(extra: &str) -> String {
        format!(
            r#"{DATA_GAME}
{HUT_BIOME}
[[materials]]
name = "planks"
emission = 0
dimming = 15
occlusion = "opaque"
render = "opaque"
solid = true
[[materials]]
name = "gem"
emission = 0
dimming = 15
occlusion = "opaque"
render = "opaque"
solid = true
[[templates]]
name = "hut"
cell-m = 1.0
ground-layer = 0
layers = [["rp"]]
[templates.palette]
"r" = {{ material = "plain:rock" }}
"p" = {{ material = "plain:planks" }}
{extra}
"#
        )
    }

    /// The refusal of Create World, then of opening, for a Game in `s`.
    fn refusals(s: &Scratch) -> (Result<(), String>, Result<(), String>) {
        let scan = tesserae_mods::scan(&s.0.join("mods")).unwrap();
        let found = scan.games.into_iter().chain(scan.mods).collect();
        let created = preview(found, &s.0.join("trust.json"), false).map(|_| ());
        (created, s.load(TrustMode::All).map(|_| ()))
    }

    #[test]
    fn a_template_material_only_a_recipe_makes_needs_the_recipes_inputs_obtainable() {
        let from_rock = "[[recipes]]\ninputs = [{ item = \"plain:rock\", count = 1 }]\n\
                         output = { item = \"plain:planks\", count = 4 }\nstation = \"hand\"\n";
        let from_gem = from_rock.replace("plain:rock", "plain:gem");
        let s = Scratch::new();
        data(&s, "plain", true, "", &hut_game(from_rock));
        assert_eq!(refusals(&s), (Ok(()), Ok(())));
        for unmade in ["", from_gem.as_str()] {
            let s = Scratch::new();
            data(&s, "plain", true, "", &hut_game(unmade));
            let want = "mod `plain`: template 0 `hut`: palette `p`: Material `plain:planks` is \
                        not Obtainable: no Biome lays it, no Plant yields it and no Recipe makes \
                        it from what is";
            let (created, opened) = refusals(&s);
            assert_eq!(created.unwrap_err(), want);
            assert_eq!(opened.unwrap_err(), want);
        }
    }

    #[test]
    fn a_recipe_counts_only_at_a_station_a_player_can_get() {
        let recipe = |output: &str, input: &str, station: &str| {
            format!(
                "[[recipes]]\ninputs = [{{ item = \"{input}\", count = 1 }}]\n\
                 output = {{ item = \"{output}\", count = 1 }}\nstation = \"{station}\"\n"
            )
        };
        let station = |name: &str| {
            format!(
                "[[materials]]\nname = \"{name}\"\nemission = 0\ndimming = 15\n\
                 occlusion = \"opaque\"\nrender = \"opaque\"\nsolid = true\n\
                 [[voxel-uses]]\nkind = \"station\"\nmaterial = \"plain:{name}\"\ntag = \"{name}\"\n"
            )
        };
        let at_bench = format!(
            "{}{}{}",
            station("bench"),
            station("forge"),
            recipe("plain:planks", "plain:rock", "bench")
        );
        let s = Scratch::new();
        data(&s, "plain", true, "", &hut_game(&at_bench));
        let want = "mod `plain`: template 0 `hut`: palette `p`: Material `plain:planks` is not \
                    Obtainable: no Biome lays it, no Plant yields it and no Recipe makes it from \
                    what is at a Station a Player can get (needs `bench`)";
        let (created, opened) = refusals(&s);
        assert_eq!(created.unwrap_err(), want);
        assert_eq!(opened.unwrap_err(), want);
        for bench in [
            recipe("plain:bench", "plain:rock", "hand"),
            recipe("plain:bench", "plain:rock", "forge")
                + &recipe("plain:forge", "plain:rock", "hand"),
        ] {
            let s = Scratch::new();
            data(
                &s,
                "plain",
                true,
                "",
                &hut_game(&format!("{at_bench}{bench}")),
            );
            assert_eq!(refusals(&s), (Ok(()), Ok(())), "{bench}");
        }
    }

    #[test]
    fn every_template_and_settlement_path_must_be_obtainable_whether_or_not_a_biome_stands_it() {
        let hamlet = "[[settlements]]\nname = \"hamlet\"\nradius-m = 8.0\nplots = 1\n\
                      path = \"plain:gem\"\ntemplates = [{ template = \"plain:hut\" }]\n";
        let unlisted = |game: String| game.replace(HUT_BIOME, "");
        let from_rock = "[[recipes]]\ninputs = [{ item = \"plain:rock\", count = 1 }]\n\
                         output = { item = \"plain:planks\", count = 4 }\nstation = \"hand\"\n";
        for (game, material) in [
            (unlisted(hut_game("")), "plain:planks"),
            (
                unlisted(hut_game(&format!("{from_rock}{hamlet}"))),
                "plain:gem",
            ),
        ] {
            let s = Scratch::new();
            data(&s, "plain", true, "", &game);
            let (created, opened) = refusals(&s);
            for refusal in [created, opened] {
                assert!(refusal.unwrap_err().contains(material), "{game}");
            }
        }
        let s = Scratch::new();
        data(&s, "plain", true, "", &unlisted(hut_game(from_rock)));
        assert_eq!(refusals(&s), (Ok(()), Ok(())));
    }

    #[test]
    fn a_ground_cell_is_obtainable_by_definition() {
        let from_rock = "[[recipes]]\ninputs = [{ item = \"plain:rock\", count = 1 }]\n\
                         output = { item = \"plain:planks\", count = 4 }\nstation = \"hand\"\n";
        let plot = "[[templates]]\nname = \"plot\"\ncell-m = 1.0\nground-layer = 0\n\
                    layers = [[\"gg\"]]\n[templates.palette]\n\"g\" = \"ground\"\n";
        let s = Scratch::new();
        data(
            &s,
            "plain",
            true,
            "",
            &hut_game(&format!("{from_rock}{plot}")),
        );
        assert_eq!(refusals(&s), (Ok(()), Ok(())));
    }

    #[test]
    fn a_games_lava_and_cave_biomes_resolve_and_a_bad_one_is_refused_naming_it() {
        let magma = "[[materials]]\nname = \"magma\"\nemission = 15\ndimming = 2\n\
                     occlusion = \"same-material\"\nrender = \"blend\"\nsolid = false\n\
                     [[fluids]]\nmaterial = \"plain:magma\"\nreach-m = 3.0\n\
                     sideways-m-per-s = 1.0\ndownward-m-per-s = 2.0\n\
                     recession-m-per-s = 1.0\nreset-drop-m = 0.5\n\
                     waterlogs = false\nextinguishes = false\n";
        let cave = |name: &str| {
            format!(
                "[[world.cave-biomes]]\nname = \"{name}\"\ntemperature = 0.5\nhumidity = 0.5\n\
                 rock = \"plain:rock\"\nsky-fog = {{ sky = [1, 2, 3], fog = [4, 5, 6] }}\n\
                 features = [{{ material = \"plain:rock\", spacing-m = 4.0 }}]\n"
            )
        };
        let game = |lava: &str, caves: &str| {
            format!("{DATA_GAME}{magma}[world]\nlava = \"{lava}\"\n{caves}")
        };
        let s = Scratch::new();
        data(&s, "plain", true, "", &game("plain:magma", &cave("glow")));
        let loaded = s.load(TrustMode::All).unwrap();
        let world = loaded.world.unwrap();
        let id = |name| loaded.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
        assert_eq!(world.lava, Some(id("plain:magma")));
        let [glow] = world.cave_biomes.as_slice() else {
            panic!("one cave Biome");
        };
        assert_eq!(glow.name.as_str(), "plain:glow");
        assert_eq!(
            (glow.rock, glow.features()[0].spacing_m),
            (Some(id("plain:rock")), 4.0)
        );

        let seventeen: String = (0..17).map(|i| cave(&format!("cave{i}"))).collect();
        for (lava, caves, want) in [
            (
                "plain:rock",
                cave("glow"),
                "`plain:rock`: lava has no fluid row",
            ),
            (
                "plain:magma",
                seventeen,
                "`cave16`: cave_biomes holds at most 16",
            ),
            (
                "plain:magma",
                cave("glow").replace("spacing-m = 4.0", "spacing-m = 0.5"),
                "`glow`: cave_biomes.features.spacing_m",
            ),
        ] {
            let s = Scratch::new();
            data(&s, "plain", true, "", &game(lava, &caves));
            let err = s.load(TrustMode::All).map(|_| ()).unwrap_err();
            assert!(err.contains(want), "{err}");
        }
    }

    #[test]
    fn a_fluid_cell_need_not_be_obtainable() {
        let from_rock = "[[recipes]]\ninputs = [{ item = \"plain:rock\", count = 1 }]\n\
                         output = { item = \"plain:planks\", count = 4 }\nstation = \"hand\"\n";
        let water = "[[materials]]\nname = \"water\"\nemission = 0\ndimming = 2\n\
                     occlusion = \"same-material\"\nrender = \"blend\"\nsolid = false\n\
                     [[fluids]]\nmaterial = \"plain:water\"\nreach-m = 7.0\n\
                     sideways-m-per-s = 4.0\ndownward-m-per-s = 8.0\n\
                     recession-m-per-s = 4.0\nreset-drop-m = 0.5\n\
                     waterlogs = true\nextinguishes = true\n";
        let game = hut_game(&format!("{from_rock}{water}"))
            .replace("layers = [[\"rp\"]]", "layers = [[\"rpw\"]]")
            .replace(
                "\"p\" = { material = \"plain:planks\" }",
                "\"p\" = { material = \"plain:planks\" }\n\"w\" = { material = \"plain:water\" }",
            );
        let s = Scratch::new();
        data(&s, "plain", true, "", &game);
        assert_eq!(refusals(&s), (Ok(()), Ok(())));
    }

    #[test]
    fn what_biomes_lay_plants_yield_and_ores_hold_is_obtainable() {
        let moss = "[[materials]]\nname = \"moss\"\nemission = 0\ndimming = 15\n\
                    occlusion = \"opaque\"\nrender = \"opaque\"\nsolid = true\n\
                    [[items]]\nname = \"board\"\nsize-m = 0.25\ncolor = [1, 2, 3, 255]\n\
                    material = \"plain:planks\"\n\
                    [[plants]]\nname = \"moss\"\nkind = \"spreader\"\nseed = \"plain:moss\"\n\
                    material = \"plain:moss\"\nreach-m = 2.0\nmean-seconds = 60.0\ndensity = 5\n\
                    yields = [{ item = \"plain:board\", count = [1, 1] }]\n\
                    [plants.needs]\nsoil = [\"plain:rock\"]\n";
        let mossy = "[[biomes]]\nname = \"mossy\"\ntemperature = 0.5\nhumidity = 0.5\n\
                     surface-features = [{ material = \"plain:moss\", spacing-m = 8.0 }]\n";
        let gem = "[[biomes]]\nname = \"dry\"\ntemperature = 0.5\nhumidity = 0.5\n\
                   [[ores]]\nmaterial = \"plain:gem\"\nmin-depth-m = 5.0\nmax-depth-m = 50.0\n\
                   vein-size-m = 2.0\nrarity = 0.1\n\
                   [[recipes]]\ninputs = [{ item = \"plain:gem\", count = 1 }]\n\
                   output = { item = \"plain:planks\", count = 4 }\nstation = \"hand\"\n";
        for (extra, loads) in [
            (format!("{moss}{mossy}"), true),
            (moss.to_owned(), false),
            (gem.to_owned(), true),
        ] {
            let s = Scratch::new();
            data(&s, "plain", true, "", &hut_game(&extra));
            let (created, opened) = refusals(&s);
            assert_eq!(
                (created.is_ok(), opened.is_ok()),
                (loads, loads),
                "{extra}: {created:?}"
            );
        }
    }

    /// The shared building Mods' Materials, each Obtainable from the world Materials their Recipes
    /// name: a fixture Game lays strata's stone, clay and sand, and stands a flora tree and a wheat
    /// field, so nothing but the shared Mods makes the rest.
    #[test]
    fn the_shared_building_mods_make_every_material_from_world_materials() {
        let shared = [
            "strata",
            "flora",
            "crops",
            "workshop",
            "timber",
            "brickwork",
            "glassworks",
        ];
        let made = [
            "workshop:workbench",
            "workshop:forge",
            "workshop:anvil",
            "workshop:oven",
            "workshop:chest",
            "timber:planks",
            "timber:pine_planks",
            "timber:dark_planks",
            "timber:red_planks",
            "timber:frame",
            "timber:dark_frame",
            "timber:shingles",
            "timber:thatch",
            "timber:awning",
            "timber:door",
            "timber:gate",
            "brickwork:cobble",
            "brickwork:ashlar",
            "brickwork:slate",
            "brickwork:brick",
            "brickwork:tile",
            "brickwork:red_tile",
            "brickwork:whitewash",
            "glassworks:glass",
            "glassworks:lantern",
        ];
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods");
        let installed = || {
            let s = Scratch::new();
            for id in shared {
                super::demo_games::copy_tree(&checkout.join(id), &s.0.join("mods").join(id));
            }
            s
        };
        let symbols: Vec<char> = ('a'..='z').chain('A'..='Z').take(made.len()).collect();
        assert_eq!(
            symbols.len(),
            made.len(),
            "a palette symbol for each Material"
        );
        let palette: String = symbols
            .iter()
            .zip(made)
            .map(|(c, m)| format!("\"{c}\" = {{ material = \"{m}\" }}\n"))
            .collect();
        let row: String = symbols.iter().collect();
        let game = format!(
            r#"[world.ground]
rock = "strata:stone"
soil = "strata:clay"
surface = "strata:sand"
[[biomes]]
name = "shared"
temperature = 0.5
humidity = 0.5
surface-features = [{{ plant = "flora:oak", spacing-m = 8.0 }}]
crop-fields = [{{ crops = [["crops:wheat", 1.0]], plot-m = [8.0, 8.0], spacing-m = 72.0 }}]
[[templates]]
name = "everything"
cell-m = 1.0
ground-layer = 0
layers = [["{row}"]]
[templates.palette]
{palette}"#
        );
        let depends = format!("depends = {shared:?}");
        let s = installed();
        data(&s, "plain", true, &depends, &game);
        assert_eq!(refusals(&s), (Ok(()), Ok(())));
        let s = installed();
        let bare = game.replace(
            "surface-features = [{ plant = \"flora:oak\", spacing-m = 8.0 }]\n",
            "",
        );
        data(&s, "plain", true, &depends, &bare);
        let (created, _) = refusals(&s);
        assert!(
            created.unwrap_err().contains("workshop:workbench"),
            "no tree, no logs"
        );
    }

    const WHEAT: &str = "[[materials]]\nname = \"sprout\"\nemission = 0\ndimming = 0\n\
                         occlusion = \"never\"\nrender = \"cutout\"\nsolid = true\n\
                         [[materials]]\nname = \"ripe\"\nemission = 0\ndimming = 0\n\
                         occlusion = \"never\"\nrender = \"cutout\"\nsolid = true\n\
                         [[items]]\nname = \"seeds\"\nsize-m = 0.25\ncolor = [1, 2, 3, 255]\n\
                         material = \"plain:sprout\"\n\
                         [[plants]]\nname = \"wheat\"\nkind = \"crop\"\nseed = \"plain:seeds\"\n\
                         stages = [{ material = \"plain:sprout\", mean-seconds = 20.0 }, \
                         { material = \"plain:ripe\" }]\n\
                         [plants.needs]\nsoil = [\"plain:rock\"]\n";

    #[test]
    fn a_trees_grown_material_or_a_doors_open_material_in_a_template_is_refused() {
        let content = "\"g\" = { material = \"plain:log\" }\n\
                       \"d\" = { material = \"plain:open\" }\n\
                       [[materials]]\nname = \"sapling\"\nemission = 0\ndimming = 0\n\
                       occlusion = \"never\"\nrender = \"cutout\"\nsolid = true\n\
                       [[materials]]\nname = \"log\"\nemission = 0\ndimming = 15\n\
                       occlusion = \"opaque\"\nrender = \"opaque\"\nsolid = true\n\
                       [[materials]]\nname = \"leaf\"\nemission = 0\ndimming = 1\n\
                       occlusion = \"never\"\nrender = \"cutout\"\nsolid = true\n\
                       [[materials]]\nname = \"open\"\nemission = 0\ndimming = 15\n\
                       occlusion = \"opaque\"\nrender = \"opaque\"\nsolid = true\n\
                       [[plants]]\nname = \"oak\"\nkind = \"tree\"\nseed = \"plain:sapling\"\n\
                       sapling = \"plain:sapling\"\ntrunk = \"plain:log\"\n\
                       canopy = \"plain:leaf\"\ntrunk-height-m = [3.0, 5.0]\n\
                       canopy-radius-m = 2.5\nmean-seconds = 60.0\nsapling-yield = [1, 1]\n\
                       [plants.needs]\nsoil = [\"plain:rock\"]\n\
                       [[voxel-uses]]\nkind = \"door\"\nmaterial = \"plain:planks\"\n\
                       open = \"plain:open\"\nwidth-m = 1.0\n";
        for (drop, want) in [
            (
                "\"d\" = { material = \"plain:open\" }\n",
                "palette `g`: Material `plain:log` is a Grown Material, which only a Plant's \
                 growth makes",
            ),
            (
                "\"g\" = { material = \"plain:log\" }\n",
                "palette `d`: Material `plain:open` is a Door's open form; a Template holds the \
                 Door closed",
            ),
        ] {
            let s = Scratch::new();
            data(
                &s,
                "plain",
                true,
                "",
                &hut_game(&content.replacen(drop, "", 1)),
            );
            let (created, opened) = refusals(&s);
            for refusal in [created, opened] {
                let refusal = refusal.unwrap_err();
                assert!(
                    refusal.starts_with("mod `plain`: template 0 `hut`: ")
                        && refusal.ends_with(want),
                    "{refusal}"
                );
            }
        }
    }

    #[test]
    fn a_crops_later_stage_in_a_template_is_obtainable_when_its_seed_is() {
        let planks = "[[recipes]]\ninputs = [{ item = \"plain:rock\", count = 1 }]\n\
                      output = { item = \"plain:planks\", count = 4 }\nstation = \"hand\"\n";
        let ripe = format!("\"w\" = {{ material = \"plain:ripe\" }}\n{WHEAT}{planks}");
        let sown = "[[recipes]]\ninputs = [{ item = \"plain:rock\", count = 1 }]\n\
                    output = { item = \"plain:seeds\", count = 1 }\nstation = \"hand\"\n";
        let s = Scratch::new();
        data(&s, "plain", true, "", &hut_game(&format!("{ripe}{sown}")));
        assert_eq!(refusals(&s), (Ok(()), Ok(())));
        let s = Scratch::new();
        data(&s, "plain", true, "", &hut_game(&ripe));
        let refusal = refusals(&s).0.unwrap_err();
        assert!(
            refusal.contains("palette `w`: Material `plain:ripe` is not Obtainable"),
            "{refusal}"
        );
    }

    #[test]
    fn data_content_resolves_names_across_data_and_component_mods() {
        let s = Scratch::new();
        data(
            &s,
            "plain",
            true,
            "depends = ['middle']",
            &format!(
                "[[combustion]]\nfuel='middle:m0'\nignition-threshold=5\nignition-delay-s=1\nemission=3\nend={{ after = {{ seconds = 2, residue = 'base:ore' }} }}\n{}",
                DATA_GAME
            ),
        );
        data(
            &s,
            "base",
            false,
            "",
            "[[materials]]\nname='ore'\nemission=0\ndimming=15\nocclusion='opaque'\nrender='opaque'\nsolid=true",
        );
        s.add("middle", "catalog", "depends = ['base']");
        let loaded = s.load(TrustMode::All).unwrap();
        let fuel = loaded.registry.id_of(Kind::Material, "middle:m0").unwrap();
        let ore = loaded.registry.id_of(Kind::Material, "base:ore").unwrap();
        let row = loaded.tables.combustion.get(fuel as MaterialId).unwrap();
        assert_eq!(
            row.burn,
            tesserae_core::Burn::For {
                seconds: 2.0,
                residue: ore as MaterialId,
            }
        );
    }

    #[test]
    fn data_content_refusals_name_the_mod_and_field_at_the_server() {
        let game = full_game();
        for (from, to, field) in [
            ("kind = \"measure\"", "kind = \"dig\"", "dig"),
            (
                "material = \"full:water\"\nreach-m",
                "material = \"other:water\"\nreach-m",
                "other:water",
            ),
            (
                "fuel = \"full:wood\"",
                "fuel = \"full:rock\"\nextra = 1",
                "extra",
            ),
            ("octaves = 2", "octaves = 2\nspeed = 1", "speed"),
        ] {
            let s = Scratch::new();
            data(&s, "full", true, "", &game.replacen(from, to, 1));
            let error = s.load(TrustMode::All).err().expect(to);
            assert!(error.contains("full") && error.contains(field), "{error}");
        }
        let s = Scratch::new();
        data(
            &s,
            "full",
            false,
            "",
            "[[tools]]\nname='ruler'\nkind='measure'",
        );
        let error = s.load(TrustMode::All).err().unwrap();
        assert!(error.contains("full") && error.contains("tools"), "{error}");
    }

    #[test]
    fn data_game_uses_normal_explicit_trust() {
        let s = Scratch::new();
        data(&s, "plain", true, "", DATA_GAME);
        let (refused, prompt) = prompted(&s, TrustMode::None, true, "n\n");
        assert!(!refused.unwrap().game);
        assert!(prompt.contains("Trust this exact build?"));
        assert!(!s.0.join("trust.json").exists());
        assert!(prompted(&s, TrustMode::None, true, "y\n").0.unwrap().game);
        assert!(prompted(&s, TrustMode::None, false, "").0.unwrap().game);
    }

    #[test]
    fn data_and_mixed_worlds_reopen_exact_registry_and_refuse_changes_before_writes() {
        use super::super::persistence::Opening;
        use tesserae_core::save::{self, Commit, Generation, WorldId, Writer};
        for mixed in [false, true] {
            let s = Scratch::new();
            let data_content = if mixed {
                DATA_GAME.split("[world.ground]").next().unwrap()
            } else {
                DATA_GAME
            };
            let dir = data(&s, "plain", !mixed, "", data_content);
            data(&s, "extra", false, "", "");
            if mixed {
                s.add_on("0.3", "lake", "lake", "root = true");
            }
            let loaded = s.load(TrustMode::All).unwrap();
            let registry = loaded.registry.clone();
            let (content, mapping) = super::super::persistence::content(&loaded);
            let path = s.0.join("world");
            let id = WorldId::new();
            let commit = Commit {
                format: save::FORMAT_VERSION,
                generator: save::GENERATOR_VERSION,
                world: id.clone(),
                sequence: 1,
                seed: 123,
                voxel_size_m: 0.5,
                parameters: Generation::capture(
                    loaded.world.unwrap(),
                    &loaded.tables.templates,
                    &loaded.tables.settlements,
                    &mapping,
                )
                .unwrap()
                .with_biome_loot(&loaded.biome_loot),
                content: content.clone(),
                player: save::Player {
                    eye_m: [1.0, 2.0, 3.0],
                    extensions: Default::default(),
                },
                chunks: vec![],
                simulation: super::super::fluids::FluidSim::default()
                    .checkpoint(&mapping)
                    .unwrap()
                    .0,
                paused: vec![],
                entities: Default::default(),
                containers: Vec::new(),
                looted: Vec::new(),
                map: Default::default(),
                game_mode: Default::default(),
                time_of_day: None,
                daylight_cycle: true,
            };
            Writer::acquire(&path, &id, &content)
                .unwrap()
                .write(&commit)
                .unwrap();
            let reopen = || {
                let opening = Opening::from_folder(&path).unwrap();
                let settings = opening.settings(WorldSettings::default());
                load_with_opening(
                    &opening.selection(),
                    Some(&opening),
                    &s.0.join("mods"),
                    &s.0.join("trust.json"),
                    &settings,
                    |found, trust| {
                        trust.grant_for_run(found).map_err(|e| e.to_string())?;
                        Ok(true)
                    },
                )
            };
            assert_eq!(reopen().unwrap().registry, registry);
            let files = || {
                let mut files: Vec<_> = fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| {
                        let path = entry.unwrap().path();
                        let bytes = fs::read(&path).unwrap();
                        (path, bytes)
                    })
                    .collect();
                files.sort();
                files
            };
            let before = files();
            fs::write(
                dir.join("content.toml"),
                format!("{data_content}\n# changed"),
            )
            .unwrap();
            let error = reopen().err().unwrap();
            assert!(
                error.contains("plain") && error.contains("changed"),
                "{error}"
            );
            assert_eq!(files(), before);
            fs::write(dir.join("content.toml"), data_content).unwrap();
            fs::remove_dir_all(s.0.join("mods/extra")).unwrap();
            let error = reopen().err().unwrap();
            assert!(
                error.contains("extra") && error.contains("not installed"),
                "{error}"
            );
            assert_eq!(files(), before);
        }
    }

    fn png(width: u32, height: u32, seed: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let pixels: Vec<u8> = (0..width * height)
            .flat_map(|i| [(i % 251) as u8, seed, (i / 251) as u8, (i % 2 * 255) as u8])
            .collect();
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        out
    }

    const MOTION: &str = "{ swing-deg = 0.0, rate-hz = 0.0, arm-raise-deg = 0.0 }";

    fn art_game(s: &Scratch) -> (PathBuf, String) {
        let content = format!(
            r#"{}
[world.character]
pixel-m = 0.05625
skin = "skin.png"
idle = {MOTION}
walk = {MOTION}
sprint = {MOTION}
airborne = {MOTION}
crouch = {MOTION}

[[world.character.bones]]
name = "body"
role = "body"
pivot = [0.0, 12.0, 0.0]
cubes = [{{ origin = [-4.0, 12.0, -2.0], size = [8, 12, 4], uv = [16, 16] }}]
"#,
            DATA_GAME.replace(
                "color = [80, 90, 100, 255]",
                "color = [80, 90, 100, 255]\ntexture = \"rock.png\""
            )
        );
        let dir = data(s, "plain", true, "", &content);
        fs::write(dir.join("rock.png"), png(48, 16, 1)).unwrap();
        fs::write(dir.join("skin.png"), png(64, 64, 2)).unwrap();
        (dir, content)
    }

    #[test]
    fn png_artwork_reaches_registered_textures_and_the_client_character() {
        let s = Scratch::new();
        art_game(&s);
        let loaded = s.load(TrustMode::All).unwrap();
        let rock = loaded.registry.id_of(Kind::Material, "plain:rock").unwrap();
        let [texture] = &loaded.textures[..] else {
            panic!("one texture expected");
        };
        assert_eq!(texture.material as u32, rock as u32);
        assert_eq!(texture.pixels.len(), tesserae_mods::MATERIAL_TEXTURE_BYTES);
        assert_eq!(texture.pixels[..8], [0, 1, 0, 0, 1, 1, 0, 255]);
        let skin = &loaded.character.as_ref().unwrap().skin;
        assert_eq!(skin.len(), tesserae_mods::SKIN_BYTES);
        assert_eq!(skin[..8], [0, 2, 0, 0, 1, 2, 0, 255]);

        let mut app = App::new();
        app.insert_non_send(loaded).add_plugins(plugin);
        let textures = app
            .world_mut()
            .resource_mut::<Messages<MaterialTextures>>()
            .drain()
            .next()
            .unwrap();
        assert_eq!(textures.0.len(), 1);
        let model = app
            .world_mut()
            .resource_mut::<Messages<CharacterModel>>()
            .drain()
            .next()
            .unwrap();
        assert_eq!(model.0.unwrap().skin[4..8], [1, 2, 0, 255]);
    }

    #[test]
    fn bad_artwork_is_refused_before_any_world_opens_naming_the_field() {
        let s = Scratch::new();
        let (dir, _) = art_game(&s);
        for (file, bytes, field) in [
            ("rock.png", png(16, 16, 0), "appearance[0].texture"),
            ("skin.png", b"nope".to_vec(), "world.character.skin"),
        ] {
            let good = fs::read(dir.join(file)).unwrap();
            fs::write(dir.join(file), bytes).unwrap();
            let error = s.load(TrustMode::All).err().unwrap();
            assert!(
                error.contains("plain") && error.contains(field) && error.contains(file),
                "{error}"
            );
            fs::write(dir.join(file), good).unwrap();
        }
        fs::remove_file(dir.join("skin.png")).unwrap();
        let error = s.load(TrustMode::All).err().unwrap();
        assert!(error.contains("world.character.skin"), "{error}");
    }

    #[test]
    fn artwork_game_reopens_unchanged_and_refuses_changed_art_before_writes() {
        let s = Scratch::new();
        let (dir, _) = art_game(&s);
        let loaded = s.load(TrustMode::All).unwrap();
        let path = s.0.join("world");
        save_world(&loaded, &path);
        let reopen = || reopen_world(&path, &s.0.join("mods"), &s.0.join("trust.json"));
        assert!(reopen().is_ok());
        let files = || {
            let mut files: Vec<_> = fs::read_dir(&path)
                .unwrap()
                .map(|entry| {
                    let path = entry.unwrap().path();
                    let bytes = fs::read(&path).unwrap();
                    (path, bytes)
                })
                .collect();
            files.sort();
            files
        };
        let before = files();
        fs::write(dir.join("unrelated.png"), png(48, 16, 9)).unwrap();
        assert!(reopen().is_ok());
        fs::write(dir.join("skin.png"), png(64, 64, 3)).unwrap();
        let error = reopen().err().unwrap();
        assert!(
            error.contains("plain") && error.contains("changed"),
            "{error}"
        );
        assert_eq!(files(), before);
    }

    fn want(id: &str, version: &str, game: bool) -> Wanted {
        Wanted {
            id: id.into(),
            version: version.into(),
            game,
        }
    }

    fn load_selected(s: &Scratch, selection: &Selection) -> Result<LoadedMods, String> {
        let trust = s.0.join("trust.json");
        load_with_opening(
            selection,
            None,
            &s.0.join("mods"),
            &trust,
            &WorldSettings {
                seed: 123,
                voxel_size: 0.5,
            },
            |found, trust| {
                trust.grant_for_run(found).map_err(|e| e.to_string())?;
                Ok(true)
            },
        )
    }

    fn required_ids(loaded: &LoadedMods) -> Vec<&str> {
        loaded.required.iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn a_world_with_no_record_opens_the_default_game_whatever_the_ids_sort_to() {
        let s = Scratch::new();
        for id in ["aurora", "terra", "zephyr"] {
            s.add(id, "hello", "root = true");
        }
        let loaded = load_selected(&s, &Selection::Everything).unwrap();
        assert_eq!(required_ids(&loaded), ["terra"]);
    }

    #[test]
    fn a_world_with_no_record_falls_back_to_the_first_game_without_the_default() {
        let s = Scratch::new();
        for id in ["zephyr", "aurora"] {
            s.add(id, "hello", "root = true");
        }
        let loaded = load_selected(&s, &Selection::Everything).unwrap();
        assert_eq!(required_ids(&loaded), ["aurora"]);
    }

    #[test]
    fn a_world_loads_exactly_the_game_and_mods_it_names() {
        let s = Scratch::new();
        s.add("world", "world-loader", "root = true");
        s.add("zextra", "catalog", "");
        s.add("hello", "hello", "");
        let named = Selection::Named(vec![
            want("world", "0.1.0", true),
            want("zextra", "0.1.0", false),
        ]);
        let loaded = load_selected(&s, &named).unwrap();
        assert_eq!(required_ids(&loaded), ["world", "zextra"]);
        assert_eq!(
            loaded.registry.id_of(Kind::Material, "world:paint"),
            Some(8)
        );
    }

    #[test]
    fn installing_an_unrelated_mod_does_not_change_what_a_world_requires() {
        let s = Scratch::new();
        s.game();
        let named = Selection::Named(vec![
            want("world", "0.1.0", true),
            want("zextra", "0.1.0", false),
        ]);
        let before = load_selected(&s, &named).unwrap().required;
        s.add("hello", "hello", "");
        let after = load_selected(&s, &named).unwrap().required;
        assert_eq!(before, after);
    }

    #[test]
    fn two_installed_games_load_one_each_and_leave_the_other_unread() {
        let s = Scratch::new();
        s.game();
        s.add("other", "hello", "root = true");
        let first = load_selected(
            &s,
            &Selection::Named(vec![
                want("world", "0.1.0", true),
                want("zextra", "0.1.0", false),
            ]),
        )
        .unwrap();
        let second =
            load_selected(&s, &Selection::Named(vec![want("other", "0.1.0", true)])).unwrap();
        assert_eq!(required_ids(&first), ["world", "zextra"]);
        assert_eq!(required_ids(&second), ["other"]);
        assert!(
            second
                .registry
                .id_of(Kind::Material, "world:paint")
                .is_none()
        );
        assert!(second.registry.id_of(Kind::Material, "zextra:m0").is_none());
    }

    #[test]
    fn a_missing_or_reversioned_item_is_refused_naming_each() {
        let s = Scratch::new();
        s.add("world", "world-loader", "root = true");
        let named = Selection::Named(vec![
            want("world", "9.9.9", true),
            want("ghost", "1.2.3", false),
        ]);
        let error = load_selected(&s, &named).err().unwrap();
        assert!(
            error.contains("`world` 9.9.9") && error.contains("0.1.0"),
            "{error}"
        );
        assert!(
            error.contains("`ghost` 1.2.3") && error.contains("not installed"),
            "{error}"
        );
    }

    #[test]
    fn a_world_saved_without_a_game_loads_nothing() {
        let s = Scratch::new();
        s.game();
        assert!(
            load_selected(&s, &Selection::Nothing)
                .unwrap()
                .mods
                .is_empty()
        );
    }

    #[test]
    fn missing_and_empty_directories_keep_engine_defaults() {
        let s = Scratch::new();
        for empty in [false, true] {
            if empty {
                fs::create_dir(s.0.join("mods")).unwrap();
            }
            let loaded = s.load(TrustMode::None).unwrap();
            let builtin = Tables::builtin();
            assert_eq!(loaded.tables.materials.len(), builtin.materials.len());
            assert_eq!(loaded.tables.shapes.len(), builtin.shapes.len());
            for id in 0..8 {
                assert_eq!(loaded.tables.materials.def(id), builtin.materials.def(id));
            }
            for shape in 0..4 {
                for orientation in 0..24 {
                    let voxel = tesserae_core::Voxel::new(1, shape, orientation);
                    let connections = tesserae_core::shape::Connections::NONE;
                    assert_eq!(
                        loaded.tables.shapes.selection(voxel, connections),
                        builtin.shapes.selection(voxel, connections)
                    );
                }
            }
            assert_eq!(loaded.registry, Registry::builtin());
            assert_eq!(loaded.world.unwrap_or_default(), WorldgenParams::default());
            assert!(loaded.mods.is_empty());
            assert!(loaded.appearance.is_empty());
            let declared = super::super::streaming::declared_streaming(loaded.view);
            let settings = declared.low();
            assert_eq!(settings.view_distance_m, 192.0);
            assert_eq!(settings.lod_distance_m, 4096.0);
            assert_eq!(settings.vertical_distance_m, 96.0);
            assert_eq!(settings.hysteresis_m, 32.0);
            assert_eq!(declared.ceiling.lod_distance_m, 8192.0);
        }
    }

    #[test]
    fn game_content_parameters_reach_and_palette_reach_their_consumers() {
        let s = Scratch::new();
        s.game();
        let loaded = s.load(TrustMode::All).unwrap();
        assert_eq!(
            loaded.registry.id_of(Kind::Material, "world:paint"),
            Some(8)
        );
        assert_eq!(loaded.registry.id_of(Kind::Shape, "world:half"), Some(4));
        assert_eq!(loaded.mods.len(), 2);
        let mut app = App::new();
        app.insert_non_send(loaded)
            .insert_resource(WorldSettings {
                seed: 123,
                voxel_size: 0.5,
            })
            .add_plugins(plugin)
            .add_systems(Startup, super::super::open_world);
        let tables = app.world().resource::<super::super::ContentTables>();
        assert_eq!(tables.materials.len(), 17);
        assert_eq!(
            *tables.materials.def(8),
            tesserae_core::MaterialDef {
                emission: 0,
                dimming: 0,
                occlusion: tesserae_core::Occlusion::Never,
                render: tesserae_core::RenderClass::Opaque,
                solid: true,
            }
        );
        assert_eq!(tables.shapes.len(), 13);
        assert_eq!(
            tables.shapes.volume(tesserae_core::Voxel::new(8, 4, 0)),
            2048
        );
        let settings = app
            .world()
            .resource::<super::super::streaming::StreamingSettings>();
        assert_eq!(settings.view_distance_m, 160.0);
        assert_eq!(settings.lod_distance_m, 3000.0);
        let message = app
            .world_mut()
            .resource_mut::<Messages<MaterialPalette>>()
            .drain()
            .next()
            .unwrap();
        assert_eq!(message.0, vec![(8, [64, 128, 192, 128])]);
        let wind = app
            .world_mut()
            .resource_mut::<Messages<crate::content::WorldWind>>()
            .drain()
            .next()
            .expect("the Wind reaches the Client as the session starts");
        assert_eq!(wind.0, tesserae_core::wind::wind(123));
        let mut uniform = ChunkMaterialExtension::default();
        uniform.apply_palette(&message);
        let expected = Color::srgba(64.0 / 255.0, 128.0 / 255.0, 192.0 / 255.0, 128.0 / 255.0)
            .to_linear()
            .to_vec4();
        assert_eq!(uniform.palette[8], expected);
        assert_eq!(uniform.palette[9], Vec4::new(1.0, 0.0, 1.0, 1.0));
        assert_eq!(
            uniform.palette.len(),
            crate::render::chunk_material::PALETTE_LEN + 1,
            "the Materials' and the flames'"
        );
        app.update();
        let generator = app.world().resource::<super::super::WorldGenerator>();
        assert!(generator.params().caves.is_none());
        assert_eq!(generator.params().relief_m, 12.0);
    }

    /// The World a load opens, as `cargo run` opens it.
    fn opened(loaded: LoadedMods) -> App {
        let mut app = App::new();
        app.insert_non_send(loaded)
            .insert_resource(WorldSettings {
                seed: 123,
                voxel_size: 0.5,
            })
            .add_plugins(plugin)
            .add_systems(Startup, super::super::open_world);
        app.update();
        app
    }

    /// What generation puts in the open air above a valley floor, below
    /// `level_m`, within a kilometre of the origin.
    fn over_a_valley(generator: &tesserae_core::Worldgen, level_m: f32) -> tesserae_core::Voxel {
        let (x, z) = (-128..128)
            .flat_map(|x| (-128..128).map(move |z| (x as f32 * 8.0, z as f32 * 8.0)))
            .find(|&(x, z)| generator.surface_height_m(x, z) < level_m - 2.0)
            .expect("ground below the level near the origin");
        let y = (generator.surface_height_m(x, z) + level_m) / 2.0;
        let n = tesserae_core::CHUNK_SIZE as i32;
        let cell = |m: f32| (m / generator.voxel_size()).floor() as i32;
        let [x, y, z] = [cell(x), cell(y), cell(z)];
        let local = |c: i32| c.rem_euclid(n) as usize;
        generator
            .chunk(x.div_euclid(n), y.div_euclid(n), z.div_euclid(n))
            .get(local(x), local(y), local(z))
    }

    #[test]
    fn a_0_3_games_lakes_are_made_of_the_fluid_it_names() {
        let s = Scratch::new();
        s.add_on("0.3", "lake", "lake", "root = true");
        let loaded = s.load(TrustMode::All).unwrap();
        let brine = loaded.registry.id_of(Kind::Material, "lake:brine").unwrap() as MaterialId;
        let water = loaded.world.and_then(|w| w.water).expect("a lake");
        assert_eq!(water.material, brine);
        let app = opened(loaded);
        let generator = &app.world().resource::<super::super::WorldGenerator>().0;
        let water = generator.water().expect("the World keeps the lake");
        assert_eq!(water.material, brine);
        assert_eq!(
            over_a_valley(generator, water.level_m),
            tesserae_core::Voxel::cube(brine)
        );
    }

    /// The `pond` Game asks for water at the level the `lake` Game fills, on
    /// a line that cannot name its fluid.
    #[test]
    fn a_0_2_game_that_asks_for_standing_water_opens_a_dry_world() {
        let s = Scratch::new();
        s.add_on("0.2", "pond", "pond", "root = true");
        let loaded = s.load(TrustMode::All).unwrap();
        assert!(loaded.game);
        assert_eq!(loaded.world.expect("the Game's parameters").water, None);
        let app = opened(loaded);
        let generator = &app.world().resource::<super::super::WorldGenerator>().0;
        assert_eq!(generator.water(), None);
        let defaults = WorldgenParams::default();
        assert_eq!(
            over_a_valley(generator, defaults.sea_level_m + defaults.relief_m / 2.0),
            tesserae_core::Voxel::AIR
        );
    }

    fn published_catalogue(loaded: LoadedMods) -> ContentCatalogue {
        let mut app = App::new();
        app.insert_non_send(loaded).add_plugins(plugin);
        let mut sent: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<ContentCatalogue>>()
            .drain()
            .collect();
        assert_eq!(sent.len(), 1);
        sent.pop().unwrap()
    }

    #[test]
    fn the_games_survival_rules_and_harmful_materials_are_installed() {
        let installed = |loaded: LoadedMods| {
            let mut app = App::new();
            app.insert_non_send(loaded).add_plugins(plugin);
            app.world()
                .resource::<super::super::survival::Survival>()
                .clone()
        };
        let rules = tesserae_core::SurvivalRules {
            max_health: 40.0,
            keep_inventory: true,
            ..Default::default()
        };
        let survival = installed(LoadedMods {
            survival: Some(rules),
            contact_damage: vec![(9, 4.0)],
            ..LoadedMods::default()
        });
        assert_eq!(survival.rules, rules);
        assert_eq!(survival.contact_damage_per_s(9), 4.0);
        assert_eq!(survival.contact_damage_per_s(8), 0.0);
        assert_eq!(survival.contact_damage_per_s(200), 0.0);
        let defaults = installed(LoadedMods::default());
        assert_eq!(defaults.rules, tesserae_core::SurvivalRules::default());
    }

    #[test]
    fn the_worlds_sounds_reach_the_server_table_and_the_clients_library() {
        use tesserae_core::audio::{Cause, Falloff, SoundCategory, SoundDef, SoundSet, Span};
        let def = SoundDef {
            weights: vec![2, 1],
            volume: Span::at(1.0),
            pitch: Span::at(1.0),
            category: SoundCategory::Effects,
            falloff: Some(Falloff {
                reference_m: 1.0,
                max_m: 8.0,
            }),
        };
        let sounds = tesserae_mods::Sounds {
            biome_soundscapes: vec![],
            cause_sounds: vec![],
            sounds: vec![tesserae_mods::Sound {
                name: "t:crack".into(),
                def: def.clone(),
                recordings: vec![vec![1, 2], vec![3]],
            }],
            material_sounds: vec![(
                9,
                SoundSet {
                    r#break: Some(tesserae_core::audio::SoundId(0)),
                    ..SoundSet::default()
                },
            )],
            soundscapes: Vec::new(),
        };
        let mut app = App::new();
        app.insert_non_send(LoadedMods {
            sounds,
            ..LoadedMods::default()
        })
        .add_plugins(plugin);
        let table = app.world().resource::<super::super::sound::SoundTable>();
        let near = table.voxel(Cause::Break, 9, [0, 0, 0], 1.0, Vec3::new(0.5, 4.5, 0.5));
        assert_eq!(near.map(|e| e.pos_m), Some([0.5, 0.5, 0.5]));
        assert_eq!(
            table.voxel(Cause::Break, 8, [0, 0, 0], 1.0, Vec3::ZERO),
            None
        );
        assert_eq!(
            table.voxel(Cause::Step, 9, [0, 0, 0], 1.0, Vec3::ZERO),
            None
        );
        let library: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<crate::content::SoundLibrary>>()
            .drain()
            .collect();
        assert_eq!(library.len(), 1);
        assert_eq!(library[0].0[0].def, def);
        assert_eq!(*library[0].0[0].recordings[1], [3]);
    }

    #[test]
    fn a_games_map_policy_reaches_the_server_and_the_client_at_session_start() {
        for (map, permitted) in [
            (None, true),
            (Some(tesserae_mods::MapPolicy { enabled: true }), true),
            (Some(tesserae_mods::MapPolicy { enabled: false }), false),
        ] {
            let loaded = LoadedMods {
                map,
                ..LoadedMods::default()
            };
            let mut app = App::new();
            app.insert_non_send(loaded).add_plugins(plugin);
            let sent: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<crate::content::MapPermitted>>()
                .drain()
                .collect();
            assert_eq!(sent, [crate::content::MapPermitted(permitted)]);
            let policy = app.world().resource::<super::super::map::MapPolicy>();
            assert_eq!(policy.enabled, permitted);
        }
    }

    #[test]
    fn the_worlds_marker_kinds_reach_the_client_at_session_start() {
        use tesserae_core::marker::{Icon, MarkerKind, MarkerKinds};
        let markers = MarkerKinds {
            kinds: vec![MarkerKind {
                name: "t:grave".into(),
                icon: Icon::Death,
                color: [217, 100, 92, 255],
            }],
            death: Some(0),
        };
        let mut loaded = LoadedMods::default();
        loaded.tables.markers = markers.clone();
        let mut app = App::new();
        app.insert_non_send(loaded).add_plugins(plugin);
        let sent: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<crate::content::MarkerKinds>>()
            .drain()
            .collect();
        assert_eq!(sent, [crate::content::MarkerKinds(markers)]);
    }

    #[test]
    fn terras_workbench_is_always_a_table_and_the_player_is_offered_neither_fixed_shape() {
        let loaded = super::runtime::tests::terra_loaded(1.0);
        let id = |kind, name| loaded.registry.id_of(kind, name).unwrap();
        let table = id(Kind::Shape, "workshop:table") as u8;
        assert_eq!(
            loaded
                .tables
                .uses
                .shape(id(Kind::Material, "workshop:workbench") as MaterialId),
            Some(table)
        );
        let chest = id(Kind::Material, "workshop:chest") as MaterialId;
        assert_eq!(loaded.tables.uses.shape(chest), None);
        let catalogue = published_catalogue(loaded);
        let mut fixed: Vec<_> = catalogue
            .shapes
            .iter()
            .filter(|s| s.fixed)
            .map(|s| s.name.as_str())
            .collect();
        fixed.sort_unstable();
        assert_eq!(fixed, ["timber:leaf", "workshop:table"]);
    }

    #[test]
    fn the_catalogue_lists_the_games_tools_in_declared_order() {
        let catalogue = published_catalogue(super::runtime::tests::terra_loaded(1.0));
        assert_eq!(
            catalogue.tools,
            vec![
                CatalogueTool {
                    id: crate::server::tool::ToolId(0),
                    name: "terra:measure".into(),
                    kind: tesserae_mods::ToolKind::Measure,
                },
                CatalogueTool {
                    id: crate::server::tool::ToolId(1),
                    name: "terra:place".into(),
                    kind: tesserae_mods::ToolKind::Place,
                },
            ]
        );
        assert!(published_catalogue(LoadedMods::default()).tools.is_empty());
    }

    /// Every registered name, with what the Client may do with it, and the
    /// Game's lake.
    #[test]
    fn the_catalogue_names_the_terras_content_and_its_lake() {
        let catalogue = published_catalogue(super::runtime::tests::terra_loaded(1.0));
        assert_eq!(catalogue.game.as_deref(), Some("terra"));
        let material = |name: &str| {
            catalogue
                .materials
                .iter()
                .find(|m| m.name == name)
                .unwrap_or_else(|| panic!("{name}"))
        };
        assert_eq!(catalogue.lake, Some(material("terra:water").id));
        for fluid in ["terra:water", "terra:lava", "terra:mud"] {
            let fluid = material(fluid);
            assert!(fluid.fluid.is_some() && !fluid.solid && !fluid.burns);
        }
        assert!(material("terra:water").fluid < material("terra:lava").fluid);
        assert!(material("terra:wood").solid && material("terra:wood").burns);
        for solid in ["terra:stone", "brickwork:brick", "glassworks:lantern"] {
            let solid = material(solid);
            assert!(solid.solid && solid.fluid.is_none() && !solid.burns);
        }
        let turnable: Vec<_> = catalogue
            .shapes
            .iter()
            .map(|s| (s.name.as_str(), s.turnable))
            .collect();
        assert_eq!(
            turnable[..4],
            [
                ("core:cube", false),
                ("core:slab", true),
                ("core:stair", true),
                ("core:post", true)
            ]
        );
        assert!(
            turnable.contains(&("terra:fence", false)),
            "it is connected"
        );
        assert!(!turnable.iter().any(|(name, _)| name.starts_with("dev:")));
        let ids: Vec<_> = catalogue.materials.iter().map(|m| m.id).collect();
        let last = ids.len() as u16;
        assert_eq!(
            ids,
            std::iter::once(0).chain(8..7 + last).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_new_terra_world_crafts_a_workbench_from_four_wood_by_hand() {
        use bevy::ecs::system::RunSystemOnce;
        use tesserae_core::craft::{Count, Station};

        let loaded = super::runtime::tests::terra_loaded(1.0);
        let mut app = App::new();
        app.insert_non_send(loaded)
            .add_plugins((plugin, super::super::craft::plugin));
        let book = app
            .world_mut()
            .resource_mut::<Messages<crate::content::RecipeBook>>()
            .drain()
            .next()
            .unwrap();
        let at = book
            .0
            .iter()
            .position(|r| r.output.item == "workshop:workbench")
            .expect("workshop declares the Workbench Recipe");
        assert_eq!(book.0[at].station, Station::Hand);
        let mut inventory = super::super::inventory::Inventory::default();
        inventory.receive("flora:log", 4, 64);
        app.world_mut()
            .spawn((super::super::player::Player::at(Vec3::ZERO), inventory));
        app.world_mut().write_message(super::super::craft::Craft {
            recipe: at,
            count: Count::One,
        });
        app.world_mut()
            .run_system_once(super::super::craft::craft)
            .unwrap();
        let mut held = app
            .world_mut()
            .query::<&super::super::inventory::Inventory>();
        let held = held.single(app.world()).unwrap();
        assert_eq!(held.count("flora:log"), 0);
        assert_eq!(held.count("workshop:workbench"), 1);
    }

    #[test]
    fn terras_workbench_is_a_station_that_crafts_a_chest_a_door_and_a_gate_from_wood() {
        use super::super::craft::{Craft, CraftRefusal, CraftRefused, craft};
        use super::super::station::AtStation;
        use bevy::ecs::system::RunSystemOnce;
        use tesserae_core::craft::{Count, Station};

        let loaded = super::runtime::tests::terra_loaded(1.0);
        let workbench = loaded
            .registry
            .id_of(Kind::Material, "workshop:workbench")
            .unwrap() as MaterialId;
        assert_eq!(loaded.tables.uses.station(workbench), Some("workbench"));
        let mut app = App::new();
        app.insert_non_send(loaded)
            .add_plugins((plugin, super::super::craft::plugin));
        let book = app
            .world_mut()
            .resource_mut::<Messages<crate::content::RecipeBook>>()
            .drain()
            .next()
            .unwrap()
            .0;
        assert!((10..=40).contains(&book.len()), "{}", book.len());
        let at = |item: &str| {
            let at = book.iter().position(|r| r.output.item == item).unwrap();
            assert_eq!(book[at].station, Station::Tag("workbench".into()));
            at
        };
        let mut inventory = super::super::inventory::Inventory::default();
        inventory.receive("flora:log", 13, 64);
        let player = app
            .world_mut()
            .spawn((super::super::player::Player::at(Vec3::ZERO), inventory))
            .id();
        let ask = |app: &mut App, recipe| {
            app.world_mut().write_message(Craft {
                recipe,
                count: Count::One,
            });
            app.world_mut().run_system_once(craft).unwrap();
            app.world_mut().resource_mut::<Messages<Craft>>().clear();
            app.world_mut()
                .resource_mut::<Messages<CraftRefused>>()
                .drain()
                .map(|m| m.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ask(&mut app, at("workshop:chest")),
            [CraftRefusal::NeedsStation]
        );
        app.world_mut().entity_mut(player).insert(AtStation {
            at: [0; 3],
            voxel: tesserae_core::Voxel::cube(workbench),
            tag: "workbench".into(),
        });
        assert_eq!(ask(&mut app, at("workshop:chest")), []);
        assert_eq!(ask(&mut app, at("timber:door")), []);
        assert_eq!(ask(&mut app, at("timber:gate")), []);
        let mut held = app
            .world_mut()
            .query::<&super::super::inventory::Inventory>();
        let held = held.single(app.world()).unwrap();
        assert_eq!(held.count("flora:log"), 0);
        assert_eq!(held.count("workshop:chest"), 1);
        assert_eq!(held.count("timber:door"), 1);
        assert_eq!(held.count("timber:gate"), 1);
    }

    #[test]
    fn terras_gate_is_a_one_metre_panel_door_at_every_voxel_size() {
        for (size, cells) in [(1.0, [1, 1]), (0.25, [4, 4])] {
            let loaded = super::runtime::tests::terra_loaded(size);
            let id = |kind, name| loaded.registry.id_of(kind, name).unwrap();
            let gate = loaded
                .tables
                .uses
                .door(id(Kind::Material, "timber:gate") as MaterialId)
                .expect("the Gate is a Door");
            assert_eq!(
                gate.open,
                id(Kind::Material, "timber:gate_open") as MaterialId
            );
            assert_eq!(gate.shape, Some(id(Kind::Shape, "timber:leaf") as u8));
            assert_eq!(gate.cells(size), cells, "{size} m");
        }
    }

    #[test]
    fn terra_produce_carries_its_texture_to_the_client_and_its_seeds_name_a_flat_shape() {
        let loaded = super::runtime::tests::terra_loaded(1.0);
        let mut app = App::new();
        app.add_message::<crate::content::ItemLooks>()
            .insert_non_send(loaded)
            .add_plugins(plugin);
        let looks = app
            .world_mut()
            .resource_mut::<Messages<crate::content::ItemLooks>>()
            .drain()
            .next()
            .unwrap();
        let catalogue = app
            .world_mut()
            .resource_mut::<Messages<ContentCatalogue>>()
            .drain()
            .next()
            .unwrap();
        let look = |name: &str| looks.0.iter().find(|l| l.name == name).unwrap();
        for produce in [
            "crops:wheat",
            "crops:bread",
            "crops:berries",
            "crops:berry_pie",
            "flora:apple",
        ] {
            let item = look(produce);
            let pixels = item.texture.as_deref().expect(produce);
            assert_eq!(pixels.len(), tesserae_mods::ITEM_TEXTURE_BYTES);
            assert!(
                pixels.as_chunks::<4>().0.iter().any(|p| p[3] == 0),
                "{produce} has clear ground"
            );
            assert!(
                pixels.as_chunks::<4>().0.iter().any(|p| p[3] == 255),
                "{produce} is drawn"
            );
        }
        assert!(
            look("terra:rock").texture.is_none(),
            "solid Items stay cubes"
        );
        let seeds = look("crops:wheat_seeds");
        let sprout = catalogue.material(seeds.material.unwrap()).unwrap();
        let shape = catalogue
            .shape(sprout.shape.expect("a seed's fixed Shape"))
            .unwrap();
        assert!(shape.form.is_flat());
    }

    #[test]
    fn terra_preview_textures_reach_the_client_under_the_registered_material_ids() {
        let loaded = super::runtime::tests::terra_loaded(1.0);
        let mut app = App::new();
        app.insert_non_send(loaded).add_plugins(plugin);
        let catalogue = app
            .world_mut()
            .resource_mut::<Messages<ContentCatalogue>>()
            .drain()
            .next()
            .unwrap();
        let textures = app
            .world_mut()
            .resource_mut::<Messages<MaterialTextures>>()
            .drain()
            .next()
            .unwrap();
        assert!(textures.0.len() >= 22);
        for material in catalogue
            .materials
            .iter()
            .filter(|m| m.name.starts_with("terra:"))
        {
            let pixels = &textures
                .0
                .iter()
                .find(|t| t.material == material.id)
                .unwrap_or_else(|| panic!("{} needs a preview", material.name))
                .pixels;
            assert_eq!(pixels.len(), tesserae_mods::MATERIAL_TEXTURE_BYTES);
            assert!(pixels.as_chunks::<4>().0.iter().any(|p| p != &pixels[..4]));
            if matches!(material.name.as_str(), "terra:water" | "terra:mud") {
                assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[3] < 255));
            } else {
                assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            }
            assert_eq!(
                textures.0.iter().filter(|t| &t.pixels == pixels).count(),
                1,
                "{} has distinct artwork",
                material.name
            );
        }
    }

    /// The map and untextured draws show the appearance colour, so it must be what the textured
    /// surface averages to from afar: the linear mean of a block's drawn texels. A sprite's is its
    /// edge colour, the linear mean of its drawn texels with a clear one beside them (left, right,
    /// above or below on the same face), so a cutout's filtered rim shows no fringe.
    #[test]
    fn terras_declared_water_look_reaches_the_per_slot_table() {
        use crate::render::water::{ROWS_PER_SLOT, table};
        let loaded = super::runtime::tests::terra_loaded(1.0);
        let water = loaded
            .registry
            .id_of(Kind::Material, "terra:water")
            .expect("Terra's water");
        let rows = table(&loaded.water_looks);
        assert_eq!(
            rows[water * ROWS_PER_SLOT],
            Vec4::new(0.42, 0.07, 0.02, 1.0)
        );
        let scatter = Color::srgb_u8(20, 70, 105).to_linear();
        let row = rows[water * ROWS_PER_SLOT + 1];
        assert!((row.x - scatter.red).abs() < 1e-6 && (row.z - scatter.blue).abs() < 1e-6);
        assert_eq!(row.w, WaterLook::PURE.roughness, "left to the engine's");
        let waters = loaded
            .water_looks
            .iter()
            .filter(|(_, l)| *l != WaterLook::PURE);
        assert_eq!(
            waters.count(),
            1,
            "only Terra's own differs from pure water"
        );
    }

    #[test]
    fn terra_appearance_colours_are_a_blocks_tile_mean_and_a_sprites_edge_colour() {
        let loaded = super::runtime::tests::terra_loaded(1.0);
        let linear = |c: u8| {
            let c = c as f64 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let srgb = |l: f64| {
            255.0
                * if l <= 0.003_130_8 {
                    l * 12.92
                } else {
                    1.055 * l.powf(1.0 / 2.4) - 0.055
                }
        };
        let sprites = sprite_materials(&loaded.tables);
        let (mut blocks, mut drawn_sprites) = (0, 0);
        for (id, name) in loaded.registry.names(Kind::Material) {
            let sprite = sprites.contains(&(id as MaterialId));
            // The other Mods' blocks keep the colours they were declared with.
            let measured = [
                "terra:",
                "flora:",
                "strata:",
                "crops:",
                "timber:",
                "brickwork:",
                "workshop:",
            ]
            .iter()
            .any(|m| name.starts_with(m));
            if !sprite && !measured {
                continue;
            }
            let Some(texture) = loaded.textures.iter().find(|t| t.material as usize == id) else {
                continue;
            };
            let (_, colour) = loaded
                .appearance
                .iter()
                .find(|(m, _)| *m as usize == id)
                .unwrap();
            let texels = texture.pixels.as_chunks::<4>().0;
            let clear = |i: usize| texels[i][3] == 0;
            let edge = |i: usize| {
                let (x, y) = (i % 16, i / 48);
                (x > 0 && clear(i - 1))
                    || (x < 15 && clear(i + 1))
                    || (y > 0 && clear(i - 48))
                    || (y < 15 && clear(i + 48))
            };
            // Grass and turf are seen from above.
            let faces = if matches!(name, "terra:grass" | "strata:turf") {
                0..1
            } else {
                0..3
            };
            let measure: Vec<&[u8; 4]> = (0..texels.len())
                .filter(|&i| faces.contains(&(i / 16 % 3)) && !clear(i) && (!sprite || edge(i)))
                .map(|i| &texels[i])
                .collect();
            for c in 0..3 {
                let mean = measure.iter().map(|p| linear(p[c])).sum::<f64>() / measure.len() as f64;
                assert!(
                    (srgb(mean) - colour[c] as f64).abs() <= 1.0,
                    "{name} channel {c}: appearance {} against {} {:.1}",
                    colour[c],
                    if sprite {
                        "an edge colour of"
                    } else {
                        "a mean of"
                    },
                    srgb(mean)
                );
            }
            if sprite {
                drawn_sprites += 1;
            } else {
                blocks += 1;
            }
        }
        assert!(blocks >= 100, "only {blocks} blocks checked");
        assert!(drawn_sprites >= 40, "only {drawn_sprites} sprites checked");
    }

    /// The Materials a Plant places on a flat Shape, a cross or a plane: its sprites.
    fn sprite_materials(tables: &Tables) -> HashSet<MaterialId> {
        use tesserae_core::Voxel;
        use tesserae_core::plant::Kind as PlantKind;
        let flat = |shape: Option<ShapeId>| {
            shape.is_some_and(|s| tables.shapes.form_of(Voxel::new(1, s, 0)).is_flat())
        };
        let mut sprites = HashSet::new();
        for plant in tables.plants.plants() {
            match &plant.kind {
                PlantKind::Crop { stages, .. } => sprites.extend(
                    stages
                        .iter()
                        .filter(|s| flat(s.shape.or(plant.shape)))
                        .map(|s| s.material),
                ),
                _ if flat(plant.shape) => {
                    sprites.insert(plant.first);
                }
                _ => {}
            }
        }
        sprites
    }

    #[test]
    fn terra_and_the_mods_it_ships_vary_natural_tiles_and_keep_built_ones() {
        use tesserae_mods::TileVariation::{Fixed, Turned, TurnedAndPatched};
        let loaded = super::runtime::tests::terra_loaded(1.0);
        let variation = |name: &str| {
            let id = loaded.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
            let texture = loaded.textures.iter().find(|t| t.material == id).unwrap();
            texture.variation
        };
        for (name, expected) in [
            ("terra:leaves", TurnedAndPatched),
            ("terra:grass", TurnedAndPatched),
            ("terra:stone", Turned),
            ("terra:dirt", Turned),
            ("terra:sand", Turned),
            ("terra:wood", Fixed),
            ("brickwork:brick", Fixed),
            ("flora:jungle_leaves", TurnedAndPatched),
            ("flora:oak_log", Fixed),
            ("strata:stone", Turned),
            ("strata:sand", Turned),
            ("strata:turf", Fixed),
        ] {
            assert_eq!(variation(name), expected, "{name}");
        }
    }

    #[test]
    fn a_world_with_no_game_catalogues_the_builtins_and_nothing_that_flows_or_burns() {
        let catalogue = published_catalogue(LoadedMods::default());
        assert!(!catalogue.anything_burns());
        assert_eq!(catalogue.lake, None);
        let names: Vec<_> = catalogue
            .materials
            .iter()
            .map(|m| m.name.as_str())
            .collect();
        assert_eq!(names, ["core:air"]);
        assert_eq!(catalogue.rock, None);
        assert!(catalogue.materials.iter().all(|m| m.fluid.is_none()));
        let fence = catalogue
            .shapes
            .get(4)
            .map(|s| (s.name.as_str(), s.turnable));
        assert_eq!(fence, None);
    }

    #[test]
    fn refusal_precedes_compile_and_errors_name_the_mod() {
        let s = Scratch::new();
        s.add("broken", "hello", "");
        fs::write(s.0.join("mods/broken/mod.wasm"), b"invalid component").unwrap();
        let error = s.load(TrustMode::None).err().unwrap();
        assert!(
            error.contains("broken") && error.contains("not trusted"),
            "{error}"
        );
        let error = s.load(TrustMode::All).err().unwrap();
        assert!(
            error.contains("broken") && error.contains("cannot compile"),
            "{error}"
        );
    }

    #[test]
    fn none_accepts_recorded_trust_but_refuses_changed_bytes() {
        let s = Scratch::new();
        s.add("hello", "hello", "");
        assert_eq!(s.load(TrustMode::All).unwrap().mods.len(), 1);
        assert_eq!(s.load(TrustMode::None).unwrap().mods.len(), 1);
        fs::write(s.0.join("mods/hello/mod.wasm"), b"changed").unwrap();
        assert!(
            s.load(TrustMode::None)
                .err()
                .unwrap()
                .contains("changed since")
        );
    }

    #[test]
    fn fault_and_declaration_errors_include_the_mod() {
        let s = Scratch::new();
        s.game();
        let error = load(
            &s.0.join("mods"),
            &s.0.join("trust.json"),
            TrustMode::All,
            &WorldSettings::default(),
        )
        .err()
        .unwrap();
        assert!(
            error.contains("world") && error.contains("trapped"),
            "{error}"
        );
        fs::remove_dir_all(s.0.join("mods")).unwrap();
        fs::remove_dir_all(s.0.join("games")).unwrap();
        s.add("not_game", "world-loader", "");
        let error = s.load(TrustMode::All).err().unwrap();
        assert!(
            error.contains("not_game") && error.contains("only the Game"),
            "{error}"
        );
    }

    fn prompted(
        s: &Scratch,
        mode: TrustMode,
        tty: bool,
        input: &str,
    ) -> (Result<LoadedMods, String>, String) {
        let mut output = Vec::new();
        let result = load_prompted(
            (
                None,
                &WorldSettings {
                    seed: 123,
                    voxel_size: 0.5,
                },
            ),
            &s.0.join("mods"),
            &s.0.join("trust.json"),
            mode,
            tty,
            &mut input.as_bytes(),
            &mut output,
        );
        (result, String::from_utf8(output).unwrap())
    }

    #[test]
    fn prompt_skips_root_without_retaining_its_tables_or_creating_trust() {
        let s = Scratch::new();
        s.add("world", "world-loader", "root = true");
        let (result, output) = prompted(&s, TrustMode::None, true, "n\n");
        let loaded = result.unwrap();
        assert!(!loaded.game);
        assert!(loaded.world.is_none() && loaded.view.is_none());
        assert_eq!(loaded.registry, Registry::builtin());
        assert_eq!(loaded.tables.materials.len(), 8);
        assert_eq!(loaded.tables.shapes.len(), 4);
        assert!(output.contains("Game (root): yes") && output.contains("Skipped Mod `world`"));
        assert!(!s.0.join("trust.json").exists());
    }

    #[test]
    fn no_terminal_never_reads_or_grants_but_trust_all_logs_and_grants() {
        let s = Scratch::new();
        s.add("hello", "hello", "");
        let (result, output) = prompted(&s, TrustMode::None, false, "y\n");
        assert!(result.unwrap().mods.is_empty());
        assert!(output.contains("stdin is not a terminal"));
        assert!(!output.contains("Trust this exact build?"));
        assert!(!s.0.join("trust.json").exists());
        let (result, output) = prompted(&s, TrustMode::All, false, "");
        assert_eq!(result.unwrap().mods.len(), 1);
        assert!(
            output.contains("Granting Trust to Mod `hello` (--trust-all / TESSERAE_TRUST_MODS=1)")
        );
        assert!(s.0.join("trust.json").exists());
    }

    #[test]
    fn unchanged_build_does_not_prompt_and_changed_manifest_or_component_does() {
        let s = Scratch::new();
        s.add("hello", "hello", "");
        let (result, output) = prompted(&s, TrustMode::None, true, "Y\n");
        assert_eq!(result.unwrap().mods.len(), 1);
        assert!(output.contains("Trust this exact build?"));
        let (result, output) = prompted(&s, TrustMode::None, true, "");
        assert_eq!(result.unwrap().mods.len(), 1);
        assert!(output.is_empty());
        let manifest = s.0.join("mods/hello/mod.toml");
        fs::write(
            &manifest,
            fs::read_to_string(&manifest).unwrap() + "# new build\n",
        )
        .unwrap();
        let (result, output) = prompted(&s, TrustMode::None, true, "\n");
        assert!(result.unwrap().mods.is_empty());
        assert!(output.contains("Trust this exact build?"));
        assert_eq!(
            prompted(&s, TrustMode::None, true, "y\n")
                .0
                .unwrap()
                .mods
                .len(),
            1
        );
        fs::write(
            s.0.join("mods/hello/mod.wasm"),
            b"changed bytes must not compile",
        )
        .unwrap();
        let (result, output) = prompted(&s, TrustMode::None, true, "");
        assert!(result.unwrap().mods.is_empty());
        assert!(output.contains("Trust this exact build?"));
    }

    #[test]
    fn skipped_dependencies_error_for_accepted_and_previously_trusted_mods() {
        for recorded in [false, true] {
            let s = Scratch::new();
            s.add("dependency", "hello", "");
            s.add("consumer", "hello", "depends = [\"dependency\"]");
            if recorded {
                let found = scan(&s.0.join("mods"))
                    .unwrap()
                    .mods
                    .into_iter()
                    .find(|f| f.manifest.id == "consumer")
                    .unwrap();
                Trust::load(s.0.join("trust.json")).grant(&found).unwrap();
            }
            let error = prompted(&s, TrustMode::None, true, "n\ny\n")
                .0
                .err()
                .unwrap();
            assert!(
                error.contains("consumer") && error.contains("skipped Mod `dependency`"),
                "{error}"
            );
        }
    }

    #[test]
    fn skipped_mods_preserve_dependency_first_registration_order() {
        let s = Scratch::new();
        s.add("aaa", "catalog", "depends = [\"zzz\"]");
        s.add("middle", "world-loader", "root = true");
        s.add("zzz", "catalog", "");
        let loaded = prompted(&s, TrustMode::None, true, "n\ny\ny\n").0.unwrap();
        assert_eq!(
            loaded.mods.iter().map(ModInstance::id).collect::<Vec<_>>(),
            ["zzz", "aaa"]
        );
        assert!(!loaded.game);
        assert_eq!(loaded.registry.id_of(Kind::Material, "zzz:m0"), Some(8));
        assert_eq!(loaded.registry.id_of(Kind::Material, "aaa:m0"), Some(16));
    }

    #[test]
    fn prompted_missing_or_empty_directory_creates_nothing() {
        let s = Scratch::new();
        for empty in [false, true] {
            if empty {
                fs::create_dir(s.0.join("mods")).unwrap();
            }
            let (result, output) = prompted(&s, TrustMode::All, false, "");
            assert!(result.unwrap().mods.is_empty());
            assert!(output.is_empty());
            assert_eq!(s.0.join("mods").exists(), empty);
            assert!(!s.0.join("trust.json").exists());
        }
    }

    #[test]
    fn options_resolve_cli_then_environment_then_platform_default() {
        let options = |args: &[&str], env: Option<&str>, trust: Option<&str>| {
            LoadOptions::resolve(
                args.iter().map(OsString::from),
                env.map(OsString::from),
                trust.map(OsString::from),
                Some(PathBuf::from("data/tesserae/mods")),
                None,
            )
            .unwrap()
            .unwrap()
        };
        assert_eq!(
            options(&[], None, None).directory,
            PathBuf::from("data/tesserae/mods")
        );
        assert_eq!(
            options(&[], Some("env"), None).directory,
            PathBuf::from("env")
        );
        let cli = options(&["--mods", "cli", "--trust-all"], Some("env"), None);
        assert_eq!(cli.directory, PathBuf::from("cli"));
        assert_eq!(cli.trust_file, PathBuf::from("trust.json"));
        assert_eq!(cli.trust, TrustMode::All);
        assert_eq!(options(&[], None, Some("1")).trust, TrustMode::All);
        assert_eq!(options(&[], None, Some("yes")).trust, TrustMode::None);
        assert!(LoadOptions::resolve([OsString::from("--mods")], None, None, None, None).is_err());
    }

    #[test]
    fn a_built_dev_terra_is_the_default_trusted_for_the_run_and_an_explicit_directory_wins() {
        let s = Scratch::new();
        let terra = s.0.join("games/terra/dist/mods");
        let options =
            |args: &[&str], env: Option<&str>, trust: Option<&str>, terra: Option<&Path>| {
                LoadOptions::resolve(
                    args.iter().map(OsString::from),
                    env.map(OsString::from),
                    trust.map(OsString::from),
                    Some(PathBuf::from("data/tesserae/mods")),
                    terra.map(Path::to_path_buf),
                )
                .unwrap()
            };

        assert!(options(&[], None, None, Some(&terra)).is_none());
        assert!(options(&["--trust-all"], None, Some("1"), Some(&terra)).is_none());

        fs::create_dir_all(games_dir(&terra)).unwrap();
        for (args, trust) in [(&[][..], None), (&["--trust-all"][..], Some("1"))] {
            let chosen = options(args, None, trust, Some(&terra)).unwrap();
            assert_eq!(chosen.directory, terra);
            assert_eq!(chosen.trust, TrustMode::ThisRun);
        }
        let cli = options(&["--mods", "cli"], Some("env"), None, Some(&terra)).unwrap();
        assert_eq!(cli.directory, PathBuf::from("cli"));
        assert_eq!(cli.trust, TrustMode::None);
        let env = options(&[], Some("env"), Some("1"), Some(&terra)).unwrap();
        assert_eq!(env.directory, PathBuf::from("env"));
        assert_eq!(env.trust, TrustMode::All);
        let named = terra.to_str().unwrap();
        let explicit = options(&["--mods", named], None, None, Some(&terra)).unwrap();
        assert_eq!(explicit.directory, terra);
        assert_eq!(explicit.trust, TrustMode::None);

        let release = options(&[], None, None, None).unwrap();
        assert_eq!(release.directory, PathBuf::from("data/tesserae/mods"));
        assert_eq!(release.trust, TrustMode::None);
    }

    #[test]
    fn only_a_dev_build_offers_the_in_repo_terra() {
        #[cfg(feature = "dev")]
        assert!(dev_terra().unwrap().ends_with("games/terra/dist/mods"));
        #[cfg(not(feature = "dev"))]
        assert!(dev_terra().is_none());
    }

    #[test]
    fn trusted_for_the_run_loads_without_a_prompt_or_a_record_and_ignores_a_stale_one() {
        let s = Scratch::new();
        s.add("hello", "hello", "");
        let (result, output) = prompted(&s, TrustMode::ThisRun, false, "");
        assert_eq!(result.unwrap().mods.len(), 1);
        assert!(!output.contains("Trust this exact build?"), "{output}");
        assert!(!s.0.join("trust.json").exists());

        assert_eq!(s.load(TrustMode::All).unwrap().mods.len(), 1);
        let recorded = fs::read(s.0.join("trust.json")).unwrap();
        fs::write(
            s.0.join("mods/hello/mod.toml"),
            fs::read_to_string(s.0.join("mods/hello/mod.toml")).unwrap() + "# rebuilt\n",
        )
        .unwrap();
        let (result, _) = prompted(&s, TrustMode::ThisRun, false, "");
        assert_eq!(result.unwrap().mods.len(), 1);
        assert_eq!(fs::read(s.0.join("trust.json")).unwrap(), recorded);
    }
    #[test]
    fn catalogue_preserves_mod_removal_times_by_registered_material_id() {
        let mut loaded = super::runtime::tests::terra_loaded(1.0);
        let id = loaded
            .registry
            .id_of(Kind::Material, "terra:stone")
            .unwrap() as MaterialId;
        assert!(
            loaded
                .remove_times
                .iter()
                .any(|(material, _)| *material == id)
        );
        let duration = std::time::Duration::from_secs(2);
        loaded
            .remove_times
            .iter_mut()
            .find(|(material, _)| *material == id)
            .unwrap()
            .1 = duration;
        let catalogue = published_catalogue(loaded);
        assert_eq!(catalogue.material(id).unwrap().remove_time, duration);
        assert_eq!(
            catalogue.material(0).unwrap().remove_time,
            tesserae_mods::DEFAULT_REMOVE_TIME
        );
    }
}
