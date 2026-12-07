use std::fmt;
use std::path::PathBuf;

use tesserae_core::{
    CombustionError, FluidError, MaterialError, ParamError, ReactionError, ShapeError, UseError,
};

use tesserae_core::sky::SkyError;

use crate::registry::Kind;
use crate::trust::Untrusted;

/// Every variant names the Mod (or, before a Manifest parses, its directory).
#[derive(Debug)]
pub enum ModError {
    Io {
        who: String,
        path: PathBuf,
        source: std::io::Error,
    },
    Manifest {
        who: String,
        reason: String,
    },
    Data {
        id: String,
        reason: String,
    },
    Api {
        id: String,
        api: String,
        supported: Vec<&'static str>,
    },
    DuplicateId {
        id: String,
        dirs: [PathBuf; 2],
    },
    SecondRoot {
        first: String,
        second: String,
    },
    UnknownDependency {
        id: String,
        depends: String,
    },
    Cycle {
        ids: Vec<String>,
    },
    Untrusted {
        id: String,
        reason: Untrusted,
    },
    Compile {
        id: String,
        source: wasmtime::Error,
    },
    Engine(wasmtime::Error),
    ReservedId {
        id: String,
    },
    NotAGame {
        id: String,
        field: &'static str,
    },
    TooMany {
        id: String,
        kind: Kind,
        count: usize,
        max: usize,
        scope: &'static str,
    },
    PaletteFull {
        id: String,
        count: usize,
        max: usize,
    },
    BadName {
        id: String,
        kind: Kind,
        row: usize,
        name: String,
        reason: &'static str,
    },
    DuplicateName {
        id: String,
        kind: Kind,
        row: usize,
        name: String,
    },
    Params {
        id: String,
        what: &'static str,
        source: ParamError,
    },
    Sky {
        id: String,
        source: SkyError,
    },
    Look {
        id: String,
        source: tesserae_core::ParamError,
    },
    Material {
        id: String,
        row: usize,
        name: String,
        source: MaterialError,
    },
    Shape {
        id: String,
        row: usize,
        name: String,
        source: ShapeError,
    },
    /// A component whose exported contract line is not its Manifest's `api`.
    LineMismatch {
        id: String,
        api: String,
        exported: &'static str,
    },
    RemoveTime {
        id: String,
        row: usize,
        name: String,
        seconds: f32,
    },
    MaterialTexture {
        id: String,
        row: usize,
        name: String,
        bytes: usize,
    },
    ItemTexture {
        id: String,
        row: usize,
        name: String,
        bytes: usize,
    },
    TooManyRows {
        id: String,
        what: &'static str,
        count: usize,
        max: usize,
    },
    /// A Biome row with more surface features than the engine stands.
    TooManyFeatures {
        id: String,
        biome: String,
        count: usize,
        max: usize,
    },
    /// A surface feature's clump is out of range; names the Biome, since a Biome holds up to 16
    /// features.
    BadClump {
        id: String,
        biome: String,
        feature: usize,
        field: &'static str,
        rule: &'static str,
    },
    /// A surface feature's field is out of range or disagrees with its group; names the Biome.
    BadField {
        id: String,
        biome: String,
        feature: usize,
        field: &'static str,
        rule: &'static str,
    },
    /// A Biome's planted field names a Plant that is no plain crop, or is out of range.
    BadCropField {
        id: String,
        biome: String,
        index: usize,
        rule: String,
    },
    /// A Biome's Structure row names no Template, is one too many, or is out of range.
    BadStructure {
        id: String,
        biome: String,
        index: usize,
        rule: String,
    },
    /// A Biome's Settlement row names no Settlement, is one too many, or is out of range.
    BadSettlement {
        id: String,
        biome: String,
        index: usize,
        rule: String,
    },
    /// A Biome's loot names no Item or is out of range.
    BadLoot {
        id: String,
        biome: String,
        rule: String,
    },
    /// A fluid, reaction or fire row names a Material no loaded Mod registered.
    UnknownName {
        id: String,
        what: &'static str,
        row: usize,
        name: String,
    },
    Fluid {
        id: String,
        row: usize,
        name: String,
        source: FluidError,
    },
    Reaction {
        id: String,
        row: usize,
        source: ReactionError,
    },
    Combustion {
        id: String,
        row: usize,
        name: String,
        source: CombustionError,
    },
    VoxelUse {
        id: String,
        row: usize,
        name: String,
        source: UseError,
    },
    /// The Game's lake names a fluid that cannot fill one.
    Lake {
        id: String,
        name: String,
        source: ParamError,
    },
    /// The Game's lava or one of its cave Biomes, by name.
    Underground {
        id: String,
        name: String,
        source: ParamError,
    },
    /// A row of `sounds`, `sound-sets` or `material-sounds`, named by its full name or, for a
    /// `material-sounds` row, its Material.
    Sound {
        id: String,
        list: &'static str,
        row: usize,
        name: String,
        field: &'static str,
        reason: String,
    },
    /// A `plants` row, named by its name.
    Plant {
        id: String,
        row: usize,
        name: String,
        reason: String,
    },
    /// A `settlements` row, named by its name.
    Settlement {
        id: String,
        row: usize,
        name: String,
        reason: String,
    },
    /// A `templates` row, named by its name.
    Template {
        id: String,
        row: usize,
        name: String,
        reason: String,
    },
    /// A `marker-kinds` row, named by its name.
    Marker {
        id: String,
        row: usize,
        name: String,
        reason: String,
    },
    /// The Game's `death-marker-kind` names no declared Marker kind.
    DeathMarker {
        id: String,
        name: String,
    },
    /// A `recipes` row, named by its output Item.
    Recipe {
        id: String,
        row: usize,
        output: String,
        reason: String,
    },
    /// A second Sound set for one Material; `other` gave it the first.
    SecondSoundSet {
        id: String,
        other: String,
        material: String,
    },
}

impl fmt::Display for ModError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModError::RemoveTime {
                id,
                row,
                name,
                seconds,
            } => write!(
                f,
                "Mod `{id}` Material row {row} `{name}` removal time {seconds} must be finite and from 0.05 to 60 seconds"
            ),
            ModError::Io { who, path, source } => {
                write!(f, "mod `{who}`: {}: {source}", path.display())
            }
            ModError::Manifest { who, reason } => write!(f, "mod `{who}`: mod.toml: {reason}"),
            ModError::Data { id, reason } => write!(f, "mod `{id}`: declaration: {reason}"),
            ModError::Api { id, api, supported } => write!(
                f,
                "mod `{id}` was built against api {api}, but this build of Tesserae supports {}",
                supported.join(", ")
            ),
            ModError::DuplicateId { id, dirs } => write!(
                f,
                "mod id `{id}` is declared by both {} and {}",
                dirs[0].display(),
                dirs[1].display()
            ),
            ModError::SecondRoot { first, second } => write!(
                f,
                "mods `{first}` and `{second}` are both Games (`root = true`); at most one is allowed"
            ),
            ModError::UnknownDependency { id, depends } => {
                write!(
                    f,
                    "mod `{id}` depends on `{depends}`, which is not installed"
                )
            }
            ModError::Cycle { ids } => {
                write!(
                    f,
                    "mods depend on each other in a cycle: {}",
                    ids.join(", ")
                )
            }
            ModError::Untrusted { id, reason } => match reason {
                Untrusted::New => write!(f, "mod `{id}` is not trusted"),
                Untrusted::Changed => write!(f, "mod `{id}` changed since it was trusted"),
            },
            ModError::Compile { id, source } => write!(f, "mod `{id}`: cannot compile: {source}"),
            ModError::Engine(source) => write!(f, "cannot build the WASM engine: {source}"),
            ModError::ReservedId { id } => {
                write!(f, "mod id `{id}` is reserved for the engine's built-ins")
            }
            ModError::NotAGame { id, field } => write!(
                f,
                "mod `{id}` sets `{field}`, but only the Game (`root = true`) may"
            ),
            ModError::TooMany {
                id,
                kind,
                count,
                max,
                scope,
            } => write!(
                f,
                "mod `{id}` brings the {kind}s to {count}, but at most {max} are allowed {scope}"
            ),
            ModError::PaletteFull { id, count, max } => write!(
                f,
                "mod `{id}` brings the Materials to {count}, but the palette holds {max} beyond the built-ins"
            ),
            ModError::BadName {
                id,
                kind,
                row,
                name,
                reason,
            } => write!(
                f,
                "mod `{id}`: {kind} {row} is named `{name}`, which {reason}"
            ),
            ModError::DuplicateName {
                id,
                kind,
                row,
                name,
            } => write!(
                f,
                "mod `{id}`: {kind} {row} is named `{name}`, which is already registered"
            ),
            ModError::Params { id, what, source } => {
                write!(f, "mod `{id}`: {what}: {source}")
            }
            ModError::Sky { id, source } => write!(f, "mod `{id}`: world: {source}"),
            ModError::Look { id, source } => write!(f, "mod `{id}`: {source}"),
            ModError::Material {
                id,
                row,
                name,
                source,
            } => write!(f, "mod `{id}`: Material {row} `{name}`: {source}"),
            ModError::Shape {
                id,
                row,
                name,
                source,
            } => write!(f, "mod `{id}`: Shape {row} `{name}`: {source}"),
            ModError::LineMismatch { id, api, exported } => write!(
                f,
                "mod `{id}`: its Manifest says api {api}, but its component is built against {exported}"
            ),
            ModError::MaterialTexture {
                id,
                row,
                name,
                bytes,
            } => write!(
                f,
                "mod `{id}`: appearance {row} `{name}`: texture has {bytes} bytes; expected {} RGBA bytes (top, side, bottom)",
                crate::declare::MATERIAL_TEXTURE_BYTES,
            ),
            ModError::ItemTexture {
                id,
                row,
                name,
                bytes,
            } => write!(
                f,
                "mod `{id}`: item {row} `{name}`: texture has {bytes} bytes; expected {} RGBA bytes",
                crate::declare::ITEM_TEXTURE_BYTES,
            ),
            ModError::TooManyRows {
                id,
                what,
                count,
                max,
            } => write!(
                f,
                "mod `{id}` declares {count} {what} rows, but at most {max} are allowed"
            ),
            ModError::BadClump {
                id,
                biome,
                feature,
                field,
                rule,
            } => write!(
                f,
                "mod `{id}`: biome `{biome}` surface feature {feature}: {field} {rule}"
            ),
            ModError::BadField {
                id,
                biome,
                feature,
                field,
                rule,
            } => write!(
                f,
                "mod `{id}`: biome `{biome}` surface feature {feature}: {field} {rule}"
            ),
            ModError::BadCropField {
                id,
                biome,
                index,
                rule,
            } => write!(f, "mod `{id}`: biome `{biome}` crop field {index}: {rule}"),
            ModError::BadStructure {
                id,
                biome,
                index,
                rule,
            } => write!(f, "mod `{id}`: biome `{biome}` structure {index}: {rule}"),
            ModError::BadSettlement {
                id,
                biome,
                index,
                rule,
            } => write!(f, "mod `{id}`: biome `{biome}` settlement {index}: {rule}"),
            ModError::BadLoot { id, biome, rule } => {
                write!(f, "mod `{id}`: biome `{biome}` loot: {rule}")
            }
            ModError::TooManyFeatures {
                id,
                biome,
                count,
                max,
            } => write!(
                f,
                "mod `{id}`: biome `{biome}` declares {count} surface features, but at most {max} are allowed"
            ),
            ModError::UnknownName {
                id,
                what,
                row,
                name,
            } => write!(
                f,
                "mod `{id}`: {what} {row} names Material `{name}`, which no loaded Mod registers"
            ),
            ModError::Fluid {
                id,
                row,
                name,
                source,
            } => write!(f, "mod `{id}`: fluid {row} `{name}`: {source}"),
            ModError::Reaction { id, row, source } => {
                write!(f, "mod `{id}`: reaction {row}: {source}")
            }
            ModError::Combustion {
                id,
                row,
                name,
                source,
            } => write!(f, "mod `{id}`: combustion {row} `{name}`: {source}"),
            ModError::VoxelUse {
                id,
                row,
                name,
                source,
            } => write!(f, "mod `{id}`: voxel-uses {row} `{name}`: {source}"),
            ModError::Lake { id, name, source } => write!(
                f,
                "mod `{id}`: world: {} `{name}` {}",
                source.field, source.rule
            ),
            ModError::Underground { id, name, source } => write!(
                f,
                "mod `{id}`: world: `{name}`: {} {}",
                source.field, source.rule
            ),
            ModError::Sound {
                id,
                list,
                row,
                name,
                field,
                reason,
            } => write!(f, "mod `{id}`: {list} {row} `{name}`: {field}: {reason}"),
            ModError::Plant {
                id,
                row,
                name,
                reason,
            } => write!(f, "mod `{id}`: plant {row} `{name}`: {reason}"),
            ModError::Template {
                id,
                row,
                name,
                reason,
            } => write!(f, "mod `{id}`: template {row} `{name}`: {reason}"),
            ModError::Settlement {
                id,
                row,
                name,
                reason,
            } => write!(f, "mod `{id}`: settlement {row} `{name}`: {reason}"),
            ModError::Marker {
                id,
                row,
                name,
                reason,
            } => write!(f, "mod `{id}`: marker kind {row} `{name}`: {reason}"),
            ModError::DeathMarker { id, name } => write!(
                f,
                "mod `{id}`: death-marker-kind names `{name}`, which is no declared Marker kind"
            ),
            ModError::Recipe {
                id,
                row,
                output,
                reason,
            } => write!(f, "mod `{id}`: recipe {row} `{output}`: {reason}"),
            ModError::SecondSoundSet {
                id,
                other,
                material,
            } => write!(
                f,
                "mod `{id}`: material-sounds gives `{material}` a Sound set, but mod `{other}` \
                 already gave it one; a Material has at most one"
            ),
        }
    }
}

impl std::error::Error for ModError {}
