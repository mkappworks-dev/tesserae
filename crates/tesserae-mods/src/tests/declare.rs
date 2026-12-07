//! Declarations become table rows in load order, and the limits hold.

use tesserae_core::shape::examples;
use tesserae_core::{
    Arm, BiomeId, BiomeSet, BiomeTable, ConnectDef, Connections, GroundParams, MaterialError,
    MaterialId, OreTable, Orientation, ShapeDef, ShapeError, SkyFog, SurfaceFeature, Tables, Voxel,
    WorldgenParams,
};

use crate::bindings::tesserae::mods::content::{self, Declaration};
use crate::bindings::tesserae::mods::types;
use crate::{
    Applied, Kind, MAX_ITEMS, MAX_ITEMS_PER_MOD, MAX_TOOLS_PER_MOD, MAX_VOXEL_USES_PER_MOD,
    ModError, Registry, RegistryMismatch, ToolDef, ToolKind, ViewParams, apply, resolve,
    resolve_biomes, resolve_items,
};
use tesserae_core::SurvivalRules;

fn material(name: &str) -> content::MaterialDef {
    content::MaterialDef {
        name: name.into(),
        emission: 0,
        dimming: 15,
        occlusion: content::Occlusion::Opaque,
        render: content::RenderClass::Opaque,
        remove_time_s: None,
        solid: true,
        contact_damage_per_s: None,
        tags: Vec::new(),
    }
}

fn slab(name: &str) -> content::ShapeDef {
    content::ShapeDef {
        form: Default::default(),
        name: name.into(),
        boxes: vec![types::NodeBox {
            min: (0, 0, 0),
            max: (16, 8, 16),
        }],
        collision: None,
        connect: None,
    }
}

pub(super) fn declaring(materials: &[&str], shapes: &[&str]) -> Declaration {
    Declaration {
        water_looks: Vec::new(),
        look: None,
        materials: materials.iter().map(|n| material(n)).collect(),
        shapes: shapes.iter().map(|n| slab(n)).collect(),
        appearance: Vec::new(),
        world: None,
        view: None,
        fluids: Vec::new(),
        reactions: Vec::new(),
        combustion: Vec::new(),
        tools: Vec::new(),
        items: Vec::new(),
        biomes: Vec::new(),
        ores: Vec::new(),
        survival: None,
        sounds: Vec::new(),
        sound_sets: Vec::new(),
        material_sounds: Vec::new(),
        soundscapes: Vec::new(),
        cause_sounds: Vec::new(),
        recipes: Vec::new(),
        plants: Vec::new(),
        marker_kinds: Vec::new(),
        death_marker_kind: None,
        templates: Vec::new(),
        settlements: Vec::new(),
        voxel_uses: Vec::new(),
    }
}

struct Load {
    tables: Tables,
    registry: Registry,
}

impl Load {
    fn new() -> Self {
        Load {
            tables: Tables::builtin(),
            registry: Registry::builtin(),
        }
    }

    fn apply(&mut self, id: &str, d: Declaration) -> Result<Applied, ModError> {
        apply(d, id, &mut self.tables, &mut self.registry, false)
    }
}

fn names(registry: &Registry, kind: Kind) -> Vec<&str> {
    registry.names(kind).map(|(_, name)| name).collect()
}

#[test]
fn two_mods_register_in_load_order_after_the_built_ins() {
    let mut load = Load::new();
    load.apply("a", declaring(&["x", "y"], &["s", "t"]))
        .unwrap();
    load.apply("b", declaring(&["z"], &["u"])).unwrap();

    assert_eq!(load.registry.id_of(Kind::Material, "a:x"), Some(8));
    assert_eq!(load.registry.id_of(Kind::Material, "a:y"), Some(9));
    assert_eq!(load.registry.id_of(Kind::Material, "b:z"), Some(10));
    assert_eq!(load.registry.id_of(Kind::Shape, "a:s"), Some(4));
    assert_eq!(load.registry.id_of(Kind::Shape, "a:t"), Some(5));
    assert_eq!(load.registry.id_of(Kind::Shape, "b:u"), Some(6));
    assert_eq!(load.registry.id_of(Kind::Material, "core:leaves"), None);
    assert_eq!(load.registry.id_of(Kind::Material, "core:water"), None);
    assert_eq!(load.registry.id_of(Kind::Shape, "core:post"), Some(3));
    assert_eq!(load.tables.materials.len(), 11);
    assert_eq!(load.tables.shapes.len(), 7);
}

#[test]
fn swapping_load_order_swaps_ids_and_replay_restores_the_first() {
    let mut first = Load::new();
    first.apply("a", declaring(&["x"], &["s"])).unwrap();
    first.apply("b", declaring(&["z"], &["u"])).unwrap();
    let mut second = Load::new();
    second.apply("b", declaring(&["z"], &["u"])).unwrap();
    second.apply("a", declaring(&["x"], &["s"])).unwrap();

    assert_eq!(second.registry.id_of(Kind::Material, "b:z"), Some(8));
    assert_eq!(second.registry.id_of(Kind::Material, "a:x"), Some(9));
    assert_eq!(second.registry.id_of(Kind::Shape, "b:u"), Some(4));
    assert_ne!(first.registry, second.registry);

    let replayed = second.registry.replay(&first.registry).unwrap();
    assert_eq!(replayed, first.registry);
}

#[test]
fn replay_fails_for_a_name_no_loaded_mod_provides() {
    let mut saved = Load::new();
    saved.apply("a", declaring(&["x"], &["s"])).unwrap();
    saved.apply("gone", declaring(&["m"], &[])).unwrap();
    let mut now = Load::new();
    now.apply("a", declaring(&["x"], &["s"])).unwrap();

    assert_eq!(
        now.registry.replay(&saved.registry),
        Err(RegistryMismatch::Missing {
            kind: Kind::Material,
            name: "gone:m".into()
        })
    );
}

#[test]
fn replay_fails_when_a_built_in_is_not_where_it_belongs() {
    let mut saved = Registry::builtin();
    saved.shapes.swap(1, 2);
    assert_eq!(
        Registry::builtin().replay(&saved),
        Err(RegistryMismatch::BuiltinMoved {
            kind: Kind::Shape,
            id: 1
        })
    );
}

#[test]
fn the_built_ins_are_ids_0_to_6_and_7_is_never_listed() {
    let builtin = Registry::builtin();
    assert_eq!(
        builtin.names(Kind::Material).collect::<Vec<_>>(),
        [(0, "core:air"),]
    );
    assert_eq!(builtin.len(Kind::Material), 8);
    assert_eq!(builtin.id_of(Kind::Material, ""), None);

    let mut saved = Registry::builtin();
    saved.materials[7] = Some("a:x".into());
    assert_eq!(
        Registry::builtin().replay(&saved),
        Err(RegistryMismatch::BuiltinMoved {
            kind: Kind::Material,
            id: 7
        })
    );
}

#[test]
fn a_bad_material_names_the_mod_and_the_row() {
    for (bad, expected) in [
        (
            content::MaterialDef {
                dimming: 14,
                ..material("glow")
            },
            MaterialError::OpaqueNotOpaque,
        ),
        (
            content::MaterialDef {
                emission: 16,
                ..material("glow")
            },
            MaterialError::LightOutOfRange,
        ),
    ] {
        let mut load = Load::new();
        let mut d = declaring(&["fine"], &[]);
        d.materials.push(bad);
        let err = load.apply("mymod", d).unwrap_err();
        match &err {
            ModError::Material {
                id,
                row,
                name,
                source,
            } => {
                assert_eq!(
                    (id.as_str(), *row, name.as_str()),
                    ("mymod", 1, "mymod:glow")
                );
                assert_eq!(*source, expected);
            }
            other => panic!("{other:?}"),
        }
        assert!(err.to_string().contains("mymod") && err.to_string().contains("Material 1"));
    }
}

#[test]
fn a_bad_shape_names_the_mod_and_the_row() {
    let no_boxes = content::ShapeDef {
        form: Default::default(),
        boxes: Vec::new(),
        ..slab("flat")
    };
    let no_arms = content::ShapeDef {
        form: Default::default(),
        connect: Some(types::ConnectDef {
            group: 1,
            connects_to: 1,
            to_sealed: false,
            arms: Vec::new(),
        }),
        ..slab("armless")
    };
    let seals = {
        let mut wit = shape_to_wit("sealing", examples::pipe());
        wit.boxes = vec![types::NodeBox {
            min: (0, 0, 0),
            max: (16, 16, 16),
        }];
        wit
    };
    for (bad, expected) in [
        (no_boxes, ShapeError::NoBoxes),
        (no_arms, ShapeError::BadArm),
        (seals, ShapeError::ConnectedSeals),
    ] {
        let mut load = Load::new();
        let mut d = declaring(&[], &["fine", "fine2"]);
        d.shapes.push(bad);
        match load.apply("mymod", d).unwrap_err() {
            ModError::Shape {
                id, row, source, ..
            } => {
                assert_eq!((id.as_str(), row), ("mymod", 2));
                assert_eq!(source, expected);
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn the_palette_holds_248_materials_in_total_across_mods() {
    let many =
        |from: usize, to: usize| -> Vec<String> { (from..to).map(|i| format!("m{i}")).collect() };
    let decl =
        |names: &[String]| declaring(&names.iter().map(String::as_str).collect::<Vec<_>>(), &[]);

    let mut load = Load::new();
    load.apply("a", decl(&many(0, 128))).unwrap();
    load.apply("b", decl(&many(0, 120))).unwrap();
    assert_eq!(load.tables.materials.len(), 8 + 248);

    let mut load = Load::new();
    load.apply("a", decl(&many(0, 128))).unwrap();
    match load.apply("b", decl(&many(0, 121))).unwrap_err() {
        ModError::PaletteFull { id, count, max } => {
            assert_eq!((id.as_str(), count, max), ("b", 249, 248))
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn no_mod_brings_more_than_128_of_either_and_shapes_stop_at_252() {
    let shapes = |n: usize| -> Vec<String> { (0..n).map(|i| format!("s{i}")).collect() };
    let decl =
        |names: &[String]| declaring(&[], &names.iter().map(String::as_str).collect::<Vec<_>>());

    let mut load = Load::new();
    assert!(matches!(
        load.apply("big", decl(&shapes(129))).unwrap_err(),
        ModError::TooMany {
            kind: Kind::Shape,
            max: 128,
            ..
        }
    ));
    let mut load = Load::new();
    load.apply("a", decl(&shapes(128))).unwrap();
    load.apply("b", decl(&shapes(124))).unwrap();
    assert_eq!(load.tables.shapes.len(), 256);
    assert!(matches!(
        load.apply("e", decl(&shapes(1))).unwrap_err(),
        ModError::TooMany {
            kind: Kind::Shape,
            max: 252,
            ..
        }
    ));
}

#[test]
fn a_name_is_local_to_its_mod_and_may_not_repeat() {
    let mut load = Load::new();
    for bad in [
        "other:thing",
        "",
        "Upper",
        "9lives",
        "has-dash",
        &"x".repeat(33),
    ] {
        match load.apply("mymod", declaring(&[bad], &[])).unwrap_err() {
            ModError::BadName { id, row, .. } => assert_eq!((id.as_str(), row), ("mymod", 0)),
            other => panic!("{bad:?}: {other:?}"),
        }
    }
    assert!(
        load.apply("mymod", declaring(&[&"x".repeat(32), "a_1"], &[]))
            .is_ok()
    );

    let err = load
        .apply("mymod", declaring(&["fresh", "a_1"], &[]))
        .unwrap_err();
    assert!(
        matches!(&err, ModError::DuplicateName { row: 1, name, .. } if name == "mymod:a_1"),
        "{err:?}"
    );
    let err = load
        .apply("twice", declaring(&["n", "n"], &[]))
        .unwrap_err();
    assert!(
        matches!(&err, ModError::DuplicateName { row: 1, .. }),
        "{err:?}"
    );
    let err = load
        .apply("twice", declaring(&[], &["n", "n"]))
        .unwrap_err();
    assert!(
        matches!(
            &err,
            ModError::DuplicateName {
                kind: Kind::Shape,
                row: 1,
                ..
            }
        ),
        "{err:?}"
    );
}

#[test]
fn a_bad_row_after_a_good_one_registers_nothing_of_its_names() {
    let mut load = Load::new();
    load.apply("a", declaring(&["ok", "Bad"], &[])).unwrap_err();
    assert_eq!(load.tables.materials.len(), 8);
    assert_eq!(names(&load.registry, Kind::Material).len(), 1);
}

#[test]
fn the_built_in_namespace_is_not_a_mods() {
    let mut load = Load::new();
    for local in ["air", "cube", "newthing"] {
        let err = load.apply("core", declaring(&[local], &[])).unwrap_err();
        assert!(
            matches!(err, ModError::ReservedId { .. }),
            "{local}: {err:?}"
        );
    }
    assert_eq!(load.registry, Registry::builtin());
}

fn world(caves: bool) -> content::WorldParams {
    let mut params = crate::convert::engine_world_params();
    if !caves {
        params.caves = None;
    }
    params
}

#[test]
fn only_the_game_sets_world_or_view() {
    let mut d = declaring(&[], &[]);
    d.world = Some(world(true));
    let mut load = Load::new();
    match load.apply("content", d).unwrap_err() {
        ModError::NotAGame { id, field } => {
            assert_eq!((id.as_str(), field), ("content", "world.caves"))
        }
        other => panic!("{other:?}"),
    }
    let mut d = declaring(&[], &[]);
    d.view = Some(content::ViewParams {
        view_distance_m: 160.0,
        lod_distance_m: 3000.0,
        low_lod_distance_m: None,
    });
    assert!(matches!(
        load.apply("content", d).unwrap_err(),
        ModError::NotAGame { field: "view", .. }
    ));
}

#[test]
fn a_game_with_no_caves_gets_no_caves_and_its_reach() {
    let mut d = declaring(&["lamp"], &[]);
    d.world = Some(world(false));
    d.view = Some(content::ViewParams {
        view_distance_m: 160.0,
        lod_distance_m: 3000.0,
        low_lod_distance_m: None,
    });
    let mut load = Load::new();
    let applied = apply(d, "game", &mut load.tables, &mut load.registry, true).unwrap();

    assert_eq!(
        applied.world,
        Some(WorldgenParams {
            caves: None,
            ..WorldgenParams::default()
        })
    );
    assert_eq!(
        applied.view,
        Some(ViewParams {
            view_distance_m: 160.0,
            lod_distance_m: 3000.0,
            low_lod_distance_m: None,
        })
    );
    assert_eq!(load.registry.id_of(Kind::Material, "game:lamp"), Some(8));
}

#[test]
fn a_game_that_sets_nothing_keeps_the_engines_defaults() {
    let mut load = Load::new();
    let applied = apply(
        declaring(&[], &[]),
        "game",
        &mut load.tables,
        &mut load.registry,
        true,
    )
    .unwrap();
    assert_eq!((applied.world, applied.view), (None, None));
}

#[test]
fn invalid_world_parameters_are_a_load_error_naming_the_field() {
    type Edit = fn(&mut content::WorldParams);
    let cases: [(Edit, &str); 7] = [
        (|p| p.relief_m = f32::NAN, "relief_m"),
        (|p| p.feature_size_m = f32::INFINITY, "feature_size_m"),
        (|p| p.relief_m = -1.0, "relief_m"),
        (|p| p.octaves = 0, "octaves"),
        (|p| p.soil_depth_m = f32::NEG_INFINITY, "soil_depth_m"),
        (
            |p| {
                p.caves = Some(content::CaveParams {
                    feature_size_m: 64.0,
                    radius_m: 0.0,
                    floor_m: -24.0,
                    octaves: 2,
                })
            },
            "caves.radius_m",
        ),
        (
            |p| {
                p.water = Some(content::WaterParams {
                    level_m: f32::NAN,
                    material: "game:brine".into(),
                })
            },
            "water.level_m",
        ),
    ];
    for (edit, field) in cases {
        let mut p = world(true);
        edit(&mut p);
        let mut d = declaring(&[], &[]);
        d.world = Some(p);
        let mut load = Load::new();
        match apply(d, "game", &mut load.tables, &mut load.registry, true).unwrap_err() {
            ModError::Params { id, what, source } => {
                assert_eq!((id.as_str(), what, source.field), ("game", "world", field));
            }
            other => panic!("{field}: {other:?}"),
        }
    }
}

#[test]
fn the_reach_is_checked_in_metres() {
    let ok = |view, lod| {
        ViewParams {
            view_distance_m: view,
            lod_distance_m: lod,
            low_lod_distance_m: None,
        }
        .validate()
    };
    assert_eq!(ok(32.0, 32.0), Ok(()));
    assert_eq!(ok(512.0, 8192.0), Ok(()));
    assert_eq!(ok(192.0, 4096.0), Ok(()));
    for (view, lod, field) in [
        (31.9, 4096.0, "view_distance_m"),
        (512.1, 4096.0, "view_distance_m"),
        (f32::NAN, 4096.0, "view_distance_m"),
        (192.0, 191.0, "lod_distance_m"),
        (192.0, 8192.5, "lod_distance_m"),
        (192.0, f32::INFINITY, "lod_distance_m"),
        (192.0, f32::NAN, "lod_distance_m"),
    ] {
        assert_eq!(ok(view, lod).unwrap_err().field, field, "{view} {lod}");
    }
    let low = |low| {
        ViewParams {
            view_distance_m: 160.0,
            lod_distance_m: 8192.0,
            low_lod_distance_m: Some(low),
        }
        .validate()
    };
    assert_eq!(low(160.0), Ok(()));
    assert_eq!(low(3000.0), Ok(()));
    assert_eq!(low(8192.0), Ok(()));
    for bad in [159.9, 8192.5, f32::NAN, f32::INFINITY] {
        assert_eq!(low(bad).unwrap_err().field, "low_lod_distance_m", "{bad}");
    }
    let mut d = declaring(&[], &[]);
    d.view = Some(content::ViewParams {
        view_distance_m: 10.0,
        lod_distance_m: 20.0,
        low_lod_distance_m: None,
    });
    let mut load = Load::new();
    let err = apply(d, "game", &mut load.tables, &mut load.registry, true).unwrap_err();
    assert!(
        matches!(&err, ModError::Params { what: "view", .. }),
        "{err:?}"
    );
}

#[test]
fn the_engines_default_world_converts_and_validates() {
    let (back, lake) = crate::convert::world_params(crate::convert::engine_world_params());
    assert_eq!(
        (back, lake),
        (
            WorldgenParams {
                ground: None,
                ..WorldgenParams::default()
            },
            None
        )
    );
    assert_eq!(back.validate(), Ok(()));
}

fn arm_to_wit(arm: Arm) -> types::Arm {
    types::Arm {
        face: arm.face as u8,
        boxes: arm.boxes.into_iter().map(Into::into).collect(),
        collision: arm
            .collision
            .map(|c| c.into_iter().map(Into::into).collect()),
    }
}

fn connect_to_wit(c: ConnectDef) -> types::ConnectDef {
    types::ConnectDef {
        group: c.group,
        connects_to: c.connects_to,
        to_sealed: c.to_sealed,
        arms: c.arms.into_iter().map(arm_to_wit).collect(),
    }
}

fn shape_to_wit(name: &str, def: ShapeDef) -> content::ShapeDef {
    content::ShapeDef {
        form: Default::default(),
        name: name.into(),
        boxes: def.boxes.into_iter().map(Into::into).collect(),
        collision: def
            .collision
            .map(|c| c.into_iter().map(Into::into).collect()),
        connect: def.connect.map(connect_to_wit),
    }
}

/// Every answer the table gives for the Shape at `id`, over all 24
/// orientations and every set of arms.
fn derived(tables: &Tables, id: u8) -> Vec<String> {
    let t = &tables.shapes;
    let mut out = vec![format!("{} {}", t.len(), t.any_connected())];
    for orientation in Orientation::all() {
        let v = Voxel::shaped(1, id, orientation);
        out.push(format!(
            "{:?} {} {} {} {} {}",
            orientation.bits(),
            t.volume(v),
            t.light_mask(v),
            t.joint_id(v) != 0,
            t.cap_units(v),
            t.is_connected(v)
        ));
        for face in 0..6 {
            out.push(format!("{:?} {:?}", t.coverage(v, face), t.seals(v, face)));
        }
        for mask in 0..64u8 {
            let c = (0..6)
                .filter(|f| mask >> f & 1 != 0)
                .fold(Connections::NONE, |c, f| c.with(f));
            out.push(format!(
                "{:?} {:?} {:?}",
                t.quads(v, c),
                t.collision(v, c),
                t.selection(v, c)
            ));
        }
    }
    out
}

#[test]
fn the_terra_fence_and_pipe_declared_as_data_register_as_the_core_examples_do() {
    let mut load = Load::new();
    let d = Declaration {
        shapes: vec![
            shape_to_wit("fence", examples::fence()),
            shape_to_wit("pipe", examples::pipe()),
        ],
        ..declaring(&[], &[])
    };
    load.apply("terra", d).unwrap();

    let mut native = Tables::builtin();
    assert_eq!(
        native.shapes.register(examples::fence()),
        Ok(examples::FENCE_ID)
    );
    native.shapes.register(examples::pipe()).unwrap();

    assert_eq!(
        load.registry.id_of(Kind::Shape, "terra:fence"),
        Some(examples::FENCE_ID as usize)
    );
    for id in [examples::FENCE_ID, examples::FENCE_ID + 1] {
        assert_eq!(
            derived(&load.tables, id),
            derived(&native, id),
            "shape {id}"
        );
    }
}

#[test]
fn preview_texture_payloads_are_bounded_and_name_the_invalid_appearance_row() {
    let row = |texture| content::Appearance {
        material: "rock".into(),
        color: types::Srgba {
            r: 120,
            g: 100,
            b: 80,
            a: 255,
        },
        texture,
        variation: content::TileVariation::Fixed,
        sway: content::Sway::None,
    };
    for len in [
        0,
        1024,
        crate::MATERIAL_TEXTURE_BYTES - 1,
        crate::MATERIAL_TEXTURE_BYTES + 1,
    ] {
        let mut d = declaring(&["rock"], &[]);
        d.appearance.push(row(Some(vec![0; len])));
        let error = Load::new().apply("skin", d).unwrap_err();
        assert!(matches!(error,ModError::MaterialTexture { row:0,bytes,.. } if bytes==len));
        let message = error.to_string();
        assert!(message.contains("appearance 0 `rock`"), "{message}");
        assert!(message.contains("3072"), "{message}");
    }
    for preview in [None, Some(vec![255; crate::MATERIAL_TEXTURE_BYTES])] {
        let mut d = declaring(&["rock"], &[]);
        d.appearance.push(row(preview));
        assert!(Load::new().apply("skin", d).is_ok());
    }
    let mut d = declaring(&["rock"], &[]);
    d.appearance = (0..129).map(|_| row(None)).collect();
    assert!(matches!(
        Load::new().apply("skin", d),
        Err(ModError::TooManyRows {
            what: "appearance",
            max: 128,
            ..
        })
    ));
}

#[test]
fn material_removal_time_is_validated_and_defaults_for_absent_metadata() {
    use std::time::Duration;
    for (seconds, expected) in [
        (None, Duration::from_millis(350)),
        (Some(0.05), Duration::from_secs_f32(0.05)),
        (Some(60.0), Duration::from_secs(60)),
    ] {
        let mut load = Load::new();
        let mut declaration = declaring(&["stone"], &[]);
        declaration.materials[0].remove_time_s = seconds;
        let applied = load.apply("game", declaration).unwrap();
        let id =
            load.registry.id_of(Kind::Material, "game:stone").unwrap() as tesserae_core::MaterialId;
        assert_eq!(applied.remove_times, vec![(id, expected)]);
    }
    for seconds in [0.0, -1.0, 0.049, 60.1, f32::NAN, f32::INFINITY] {
        let mut declaration = declaring(&["stone"], &[]);
        declaration.materials[0].remove_time_s = Some(seconds);
        let error = Load::new().apply("game", declaration).unwrap_err();
        assert!(matches!(error, ModError::RemoveTime { .. }));
        let text = error.to_string();
        assert!(text.contains("game:stone") && text.contains("0.05 to 60"));
    }
}

#[test]
fn game_movement_policy_requires_an_allowed_initial_mode() {
    for (flight, physics, start, valid) in [
        (true, true, false, true),
        (false, true, false, true),
        (true, false, true, true),
        (false, true, true, false),
        (true, false, false, false),
        (false, false, false, false),
    ] {
        let mut d = declaring(&[], &[]);
        let mut world = crate::convert::engine_world_params();
        world.movement = Some(content::MovementPolicy {
            allow_flight: flight,
            allow_physics: physics,
            start_in_flight: start,
        });
        d.world = Some(world);
        let mut load = Load::new();
        let result = apply(d, "game", &mut load.tables, &mut load.registry, true);
        assert_eq!(result.is_ok(), valid);
        if valid {
            assert_eq!(result.unwrap().movement.unwrap().allow_flight, flight);
        }
    }
}

#[test]
fn a_game_may_forbid_the_map_and_absent_permits_it() {
    let apply_world = |map: Option<bool>, root: bool| {
        let mut d = declaring(&[], &[]);
        let mut world = crate::convert::engine_world_params();
        world.map_policy = map.map(|enabled| content::MapPolicy { enabled });
        d.world = Some(world);
        let mut load = Load::new();
        apply(d, "game", &mut load.tables, &mut load.registry, root)
    };
    assert!(!apply_world(Some(false), true).unwrap().map.unwrap().enabled);
    assert!(apply_world(Some(true), true).unwrap().map.unwrap().enabled);
    assert!(apply_world(None, true).unwrap().map.is_none());
    assert!(matches!(
        apply_world(Some(false), false),
        Err(ModError::NotAGame {
            field: "world.map",
            ..
        })
    ));
}

#[test]
fn a_v02_declaration_carries_no_map_policy() {
    assert!(crate::convert::engine_world_params().map_policy.is_none());
}

fn figure() -> content::CharacterDef {
    let still = content::LimbMotion {
        swing_deg: 0.0,
        rate_hz: 0.0,
        arm_raise_deg: 0.0,
    };
    let cube = |origin, size, uv| content::CharacterCube { origin, size, uv };
    content::CharacterDef {
        bones: vec![
            content::CharacterBone {
                name: "body".into(),
                parent: None,
                role: content::BoneRole::Body,
                pivot: (0.0, 12.0, 0.0),
                cubes: vec![cube((-4.0, 12.0, -2.0), (8, 12, 4), (16, 16))],
            },
            content::CharacterBone {
                name: "head".into(),
                parent: Some("body".into()),
                role: content::BoneRole::Head,
                pivot: (0.0, 24.0, 0.0),
                cubes: vec![cube((-4.0, 24.0, -4.0), (8, 8, 8), (0, 0))],
            },
        ],
        pixel_m: 1.8 / 32.0,
        skin: vec![0; crate::SKIN_BYTES],
        idle: still,
        walk: still,
        sprint: still,
        airborne: still,
        crouch: still,
    }
}

fn declare_figure(figure: content::CharacterDef, is_root: bool) -> Result<Applied, ModError> {
    let mut d = declaring(&[], &[]);
    let mut world = crate::convert::engine_world_params();
    world.character = Some(figure);
    d.world = Some(world);
    let mut load = Load::new();
    apply(d, "game", &mut load.tables, &mut load.registry, is_root)
}

#[test]
fn a_game_character_is_validated_into_bones_that_name_earlier_parents() {
    let character = declare_figure(figure(), true).unwrap().character.unwrap();
    assert_eq!(character.bones.len(), 2);
    assert_eq!(character.bones[0].parent, None);
    assert_eq!(character.bones[1].parent, Some(0));
    assert_eq!(character.bones[1].role, crate::Role::Head);
    assert_eq!(character.bones[1].cubes[0].size, [8, 8, 8]);
    assert!(
        declare_figure(figure(), false).is_err(),
        "only the Game declares World parameters"
    );
    let mut d = declaring(&[], &[]);
    d.world = Some(crate::convert::engine_world_params());
    let mut load = Load::new();
    let none = apply(d, "game", &mut load.tables, &mut load.registry, true).unwrap();
    assert_eq!(none.character, None);
}

#[test]
fn character_bounds_are_refused_at_load() {
    type Break = fn(&mut content::CharacterDef);
    let cases: [(&str, Break); 14] = [
        ("no bones", |f| f.bones.clear()),
        ("seventeen bones", |f| {
            for n in 0..15 {
                let mut bone = f.bones[1].clone();
                bone.name = format!("extra{n}");
                bone.cubes.clear();
                f.bones.push(bone);
            }
        }),
        ("seventeen cubes", |f| {
            let cube = f.bones[0].cubes[0];
            f.bones[0].cubes.extend(std::iter::repeat_n(cube, 15));
        }),
        ("short skin", |f| f.skin.truncate(16383)),
        ("tiny pixels", |f| f.pixel_m = 0.0),
        ("nan pixels", |f| f.pixel_m = f32::NAN),
        ("bad name", |f| f.bones[1].name = "Head".into()),
        ("duplicate name", |f| f.bones[1].name = "body".into()),
        ("unknown parent", |f| {
            f.bones[1].parent = Some("neck".into())
        }),
        ("two roots", |f| f.bones[1].parent = None),
        ("empty cube", |f| f.bones[0].cubes[0].size.1 = 0),
        ("uv past the skin", |f| f.bones[0].cubes[0].uv = (41, 16)),
        ("far pivot", |f| f.bones[0].pivot.0 = 65.0),
        ("wild swing", |f| f.walk.swing_deg = 91.0),
    ];
    for (what, break_it) in cases {
        let mut f = figure();
        break_it(&mut f);
        let error = declare_figure(f, true).unwrap_err();
        assert!(
            matches!(
                error,
                ModError::Params {
                    what: "character",
                    ..
                }
            ),
            "{what}: {error}"
        );
    }
}

fn measure(name: &str) -> content::ToolDef {
    content::ToolDef {
        name: name.into(),
        kind: content::ToolKind::Measure,
    }
}

fn as_the_game(id: &str, d: Declaration) -> Result<Applied, ModError> {
    apply(
        d,
        id,
        &mut Tables::builtin(),
        &mut Registry::builtin(),
        true,
    )
}

#[test]
fn the_game_declares_tools_named_by_its_mod() {
    let mut d = declaring(&[], &[]);
    d.tools = vec![
        measure("ruler"),
        content::ToolDef {
            name: "builder".into(),
            kind: content::ToolKind::Place,
        },
    ];
    let applied = as_the_game("terra", d).unwrap();
    assert_eq!(
        applied.tools,
        vec![
            ToolDef {
                name: "terra:ruler".into(),
                kind: ToolKind::Measure
            },
            ToolDef {
                name: "terra:builder".into(),
                kind: ToolKind::Place
            },
        ]
    );
}

#[test]
fn a_mod_that_is_not_the_game_declares_no_tools() {
    let mut d = declaring(&[], &[]);
    d.tools = vec![measure("ruler")];
    let mut load = Load::new();
    assert!(matches!(
        load.apply("content", d).unwrap_err(),
        ModError::NotAGame { field: "tools", .. }
    ));
}

#[test]
fn tool_names_are_local_unique_and_bounded() {
    for bad in ["", "Ruler", "terra:ruler", "9lives", &"x".repeat(33)] {
        let mut d = declaring(&[], &[]);
        d.tools = vec![measure(bad)];
        assert!(
            matches!(
                as_the_game("terra", d).unwrap_err(),
                ModError::Params { what: "tool", .. }
            ),
            "{bad:?}"
        );
    }
    let mut d = declaring(&[], &[]);
    d.tools = vec![measure("ruler"), measure("ruler")];
    assert!(matches!(
        as_the_game("terra", d).unwrap_err(),
        ModError::Params { what: "tool", .. }
    ));
    let mut d = declaring(&[], &[]);
    d.tools = (0..=MAX_TOOLS_PER_MOD)
        .map(|i| measure(&format!("t{i}")))
        .collect();
    assert!(matches!(
        as_the_game("terra", d).unwrap_err(),
        ModError::TooManyRows {
            what: "tool",
            count: 9,
            max: 8,
            ..
        }
    ));
}

fn item(name: &str, material: Option<&str>) -> content::ItemDef {
    content::ItemDef {
        name: name.into(),
        size_m: 0.25,
        color: types::Srgba {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        },
        material: material.map(Into::into),
        max_stack: None,
        food: None,
        texture: None,
    }
}

#[test]
fn an_item_texture_is_exactly_one_tile_and_an_item_may_have_none() {
    for len in [
        0,
        1,
        crate::ITEM_TEXTURE_BYTES - 1,
        crate::MATERIAL_TEXTURE_BYTES,
    ] {
        let mut wheat = item("wheat", None);
        wheat.texture = Some(vec![0; len]);
        let error = Load::new()
            .apply("farm", with_items(&[], vec![wheat]))
            .unwrap_err();
        assert!(matches!(error, ModError::ItemTexture { row: 0, bytes, .. } if bytes == len));
        let message = error.to_string();
        assert!(message.contains("item 0 `wheat`"), "{message}");
        assert!(message.contains("1024"), "{message}");
    }
    let mut wheat = item("wheat", None);
    wheat.texture = Some(vec![255; crate::ITEM_TEXTURE_BYTES]);
    let items = resolved(
        &mut Load::new(),
        &[("farm", with_items(&[], vec![wheat, item("bread", None)]))],
    )
    .unwrap();
    assert_eq!(items[0].texture.as_deref().map(<[u8]>::len), Some(1024));
    assert_eq!(items[1].texture, None);
}

fn with_items(materials: &[&str], items: Vec<content::ItemDef>) -> Declaration {
    let mut d = declaring(materials, &[]);
    d.items = items;
    d
}

fn resolved(
    load: &mut Load,
    mods: &[(&str, Declaration)],
) -> Result<Vec<crate::ItemDef>, ModError> {
    let behaviours: Vec<_> = mods
        .iter()
        .map(|(id, d)| load.apply(id, d.clone()).unwrap().behaviour)
        .collect();
    resolve_items(&behaviours, &load.tables, &load.registry)
}

#[test]
fn items_register_in_load_order_with_full_names_and_resolved_materials() {
    let mut load = Load::new();
    let items = resolved(
        &mut load,
        &[
            (
                "a",
                with_items(
                    &["rock"],
                    vec![item("chunk", Some("a:rock")), item("dust", None)],
                ),
            ),
            ("b", with_items(&[], vec![item("seed", None)])),
        ],
    )
    .unwrap();
    let names: Vec<_> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["a:chunk", "a:dust", "b:seed"]);
    assert_eq!(
        items[0].material,
        load.registry
            .id_of(Kind::Material, "a:rock")
            .map(|i| i as u16)
    );
    assert_eq!(items[1].material, None);
    assert_eq!(items[0].color, [1, 2, 3, 255]);
}

#[test]
fn an_item_may_come_from_a_mod_that_is_not_the_game() {
    let mut load = Load::new();
    assert!(
        load.apply("content", with_items(&[], vec![item("dust", None)]))
            .is_ok()
    );
}

#[test]
fn a_bad_item_names_the_mod_and_the_field() {
    for (bad, field) in [
        (item("", None), "name"),
        (item("Dust", None), "name"),
        (item("a:dust", None), "name"),
        (
            content::ItemDef {
                size_m: 0.04,
                ..item("dust", None)
            },
            "size-m",
        ),
        (
            content::ItemDef {
                size_m: 0.51,
                ..item("dust", None)
            },
            "size-m",
        ),
        (
            content::ItemDef {
                size_m: f32::NAN,
                ..item("dust", None)
            },
            "size-m",
        ),
    ] {
        let error = Load::new()
            .apply("m", with_items(&[], vec![bad]))
            .unwrap_err();
        assert!(
            matches!(&error, ModError::Params { what: "item", source, .. } if source.field == field),
            "{error}"
        );
        assert!(error.to_string().contains("`m`"), "{error}");
    }
    let error = Load::new()
        .apply(
            "m",
            with_items(&[], vec![item("dust", None), item("dust", None)]),
        )
        .unwrap_err();
    assert!(matches!(error, ModError::Params { what: "item", .. }));
}

#[test]
fn an_item_material_must_exist_be_solid_and_belong_to_one_item() {
    let unknown = resolved(
        &mut Load::new(),
        &[("m", with_items(&[], vec![item("a", Some("m:nope"))]))],
    );
    assert!(matches!(
        unknown,
        Err(ModError::UnknownName { what: "item", .. })
    ));

    let mut d = with_items(&["glass"], vec![item("shard", Some("m:glass"))]);
    d.materials[0].solid = false;
    let not_solid = resolved(&mut Load::new(), &[("m", d)]);
    assert!(
        matches!(not_solid, Err(ModError::Params { what: "item", ref source, .. }) if source.field == "material"),
        "{not_solid:?}"
    );

    let twice = resolved(
        &mut Load::new(),
        &[
            ("m", with_items(&["rock"], vec![item("a", Some("m:rock"))])),
            ("n", with_items(&[], vec![item("b", Some("m:rock"))])),
        ],
    );
    assert!(
        matches!(twice, Err(ModError::Params { what: "item", ref source, .. }) if source.field == "material"),
        "{twice:?}"
    );
}

#[test]
fn items_are_bounded_per_mod_and_per_world() {
    let many = |prefix: &str, n: usize| {
        (0..n)
            .map(|i| item(&format!("{prefix}{i}"), None))
            .collect::<Vec<_>>()
    };
    assert!(matches!(
        Load::new()
            .apply("m", with_items(&[], many("i", MAX_ITEMS_PER_MOD + 1)))
            .unwrap_err(),
        ModError::TooManyRows {
            what: "item",
            count: 65,
            max: 64,
            ..
        }
    ));
    let mods: Vec<_> = ["a", "b", "c", "d", "e"]
        .iter()
        .map(|id| (*id, with_items(&[], many("i", MAX_ITEMS_PER_MOD))))
        .collect();
    assert!(matches!(
        resolved(&mut Load::new(), &mods),
        Err(ModError::TooManyRows {
            what: "item",
            max: MAX_ITEMS,
            ..
        })
    ));
}

#[test]
fn an_items_stack_limit_and_food_resolve_and_omitted_ones_take_the_defaults() {
    let items = resolved(
        &mut Load::new(),
        &[(
            "m",
            with_items(
                &[],
                vec![
                    item("dust", None),
                    content::ItemDef {
                        max_stack: Some(1),
                        food: Some(4.5),
                        ..item("bread", None)
                    },
                    content::ItemDef {
                        max_stack: Some(64),
                        ..item("seed", None)
                    },
                ],
            ),
        )],
    )
    .unwrap();
    let survival: Vec<_> = items.iter().map(|i| (i.max_stack, i.food)).collect();
    assert_eq!(survival, [(64, None), (1, Some(4.5)), (64, None)]);
}

#[test]
fn a_bad_stack_limit_or_food_value_names_the_mod_and_the_field() {
    for (bad, field) in [
        (Some(0), None, "max-stack"),
        (Some(65), None, "max-stack"),
        (None, Some(0.0), "food"),
        (None, Some(-1.0), "food"),
        (None, Some(1000.5), "food"),
        (None, Some(f32::NAN), "food"),
    ]
    .map(|(max_stack, food, field)| {
        (
            content::ItemDef {
                max_stack,
                food,
                ..item("dust", None)
            },
            field,
        )
    }) {
        let error = Load::new()
            .apply("m", with_items(&[], vec![bad]))
            .unwrap_err();
        assert!(
            matches!(&error, ModError::Params { what: "item", source, .. } if source.field == field),
            "{error}"
        );
        assert!(error.to_string().contains("`m`"), "{error}");
    }
}

#[test]
fn a_materials_contact_damage_is_kept_by_id_and_an_omitted_one_is_none() {
    let mut load = Load::new();
    let mut d = declaring(&["stone", "lava", "nettle"], &[]);
    d.materials[1].contact_damage_per_s = Some(4.0);
    d.materials[2].contact_damage_per_s = Some(0.0);
    let applied = load.apply("m", d).unwrap();
    let id = |name| load.registry.id_of(Kind::Material, name).unwrap() as tesserae_core::MaterialId;
    assert_eq!(
        applied.contact_damage,
        vec![(id("m:lava"), 4.0), (id("m:nettle"), 0.0)]
    );
}

#[test]
fn a_bad_contact_damage_names_the_mod_and_the_material() {
    for bad in [-0.1, 1000.5, f32::NAN, f32::INFINITY] {
        let mut d = declaring(&["lava"], &[]);
        d.materials[0].contact_damage_per_s = Some(bad);
        let error = Load::new().apply("m", d).unwrap_err();
        assert!(
            matches!(&error, ModError::Params { what: "material", source, .. }
                if source.field == "contact-damage-per-s"),
            "{error}"
        );
        assert!(error.to_string().contains("`m`"), "{error}");
    }
}

fn survival() -> content::SurvivalParams {
    content::SurvivalParams {
        max_health: None,
        max_hunger: None,
        max_air_s: None,
        safe_fall_m: None,
        fall_damage_per_m: None,
        drowning_damage_per_s: None,
        hunger_per_min: None,
        sprinting_hunger_per_min: None,
        regeneration_hunger: None,
        regeneration_per_s: None,
        starvation_damage_per_s: None,
        keep_inventory: None,
    }
}

fn game_survival(params: content::SurvivalParams) -> Result<Applied, ModError> {
    let mut d = declaring(&[], &[]);
    d.survival = Some(params);
    as_the_game("game", d)
}

#[test]
fn a_game_with_no_survival_record_keeps_the_engines_rules() {
    assert_eq!(
        as_the_game("game", declaring(&[], &[])).unwrap().survival,
        None
    );
    let rules = SurvivalRules::default();
    assert_eq!(
        (
            rules.max_health,
            rules.max_hunger,
            rules.max_air_s,
            rules.safe_fall_m,
            rules.fall_damage_per_m,
            rules.drowning_damage_per_s,
        ),
        (20.0, 20.0, 10.0, 3.0, 1.0, 2.0)
    );
    assert_eq!(
        (
            rules.hunger_per_min,
            rules.sprinting_hunger_per_min,
            rules.regeneration_hunger,
            rules.regeneration_per_s,
            rules.starvation_damage_per_s,
            rules.keep_inventory,
        ),
        (1.0, 2.0, 18.0, 0.25, 0.25, false)
    );
}

#[test]
fn a_games_survival_record_overrides_only_the_fields_it_sets() {
    let rules = game_survival(content::SurvivalParams {
        max_health: Some(40.0),
        safe_fall_m: Some(5.5),
        regeneration_per_s: Some(1.5),
        keep_inventory: Some(true),
        ..survival()
    })
    .unwrap()
    .survival
    .unwrap();
    assert_eq!(
        rules,
        SurvivalRules {
            max_health: 40.0,
            safe_fall_m: 5.5,
            regeneration_per_s: 1.5,
            keep_inventory: true,
            ..SurvivalRules::default()
        }
    );
    assert_eq!(
        game_survival(survival()).unwrap().survival,
        Some(SurvivalRules::default())
    );
}

#[test]
fn a_bad_survival_value_names_the_game_and_the_field() {
    let some = Some;
    for (params, field) in [
        (
            content::SurvivalParams {
                max_health: some(0.5),
                ..survival()
            },
            "max-health",
        ),
        (
            content::SurvivalParams {
                max_hunger: some(1001.0),
                ..survival()
            },
            "max-hunger",
        ),
        (
            content::SurvivalParams {
                max_air_s: some(601.0),
                ..survival()
            },
            "max-air-s",
        ),
        (
            content::SurvivalParams {
                safe_fall_m: some(-1.0),
                ..survival()
            },
            "safe-fall-m",
        ),
        (
            content::SurvivalParams {
                fall_damage_per_m: some(f32::NAN),
                ..survival()
            },
            "fall-damage-per-m",
        ),
        (
            content::SurvivalParams {
                drowning_damage_per_s: some(f32::INFINITY),
                ..survival()
            },
            "drowning-damage-per-s",
        ),
        (
            content::SurvivalParams {
                hunger_per_min: some(-0.1),
                ..survival()
            },
            "hunger-per-min",
        ),
        (
            content::SurvivalParams {
                sprinting_hunger_per_min: some(1e4),
                ..survival()
            },
            "sprinting-hunger-per-min",
        ),
        (
            content::SurvivalParams {
                max_hunger: some(10.0),
                regeneration_hunger: some(18.0),
                ..survival()
            },
            "regeneration-hunger",
        ),
        (
            content::SurvivalParams {
                regeneration_per_s: some(-0.5),
                ..survival()
            },
            "regeneration-per-s",
        ),
        (
            content::SurvivalParams {
                regeneration_per_s: some(f32::NAN),
                ..survival()
            },
            "regeneration-per-s",
        ),
        (
            content::SurvivalParams {
                regeneration_per_s: some(1001.0),
                ..survival()
            },
            "regeneration-per-s",
        ),
        (
            content::SurvivalParams {
                starvation_damage_per_s: some(-1.0),
                ..survival()
            },
            "starvation-damage-per-s",
        ),
    ] {
        let error = game_survival(params).unwrap_err();
        assert!(
            matches!(&error, ModError::Params { what: "survival", source, .. } if source.field == field),
            "{field}: {error}"
        );
        assert!(error.to_string().contains("`game`"), "{error}");
    }
}

#[test]
fn a_mod_that_is_not_the_game_may_not_declare_survival() {
    let mut d = declaring(&[], &[]);
    d.survival = Some(survival());
    let error = Load::new().apply("content", d).unwrap_err();
    assert!(
        matches!(
            error,
            ModError::NotAGame {
                field: "survival",
                ..
            }
        ),
        "{error}"
    );
    assert_eq!(
        error.to_string(),
        "mod `content` sets `survival`, but only the Game (`root = true`) may"
    );
}

fn biome(name: &str, temperature: f32, humidity: f32) -> content::BiomeDef {
    content::BiomeDef {
        soundscape: None,
        selectors: None,
        strata: None,
        name: name.into(),
        temperature,
        humidity,
        ground: None,
        sky_fog: None,
        cave_scale: None,
        cloud_cover: None,
        surface_features: Vec::new(),
        crop_fields: Vec::new(),
        structures: Vec::new(),
        settlements: Vec::new(),
        loot: None,
    }
}

fn ground(rock: &str, soil: &str, surface: &str) -> Option<content::GroundParams> {
    Some(content::GroundParams {
        rock: rock.into(),
        soil: soil.into(),
        surface: surface.into(),
    })
}

fn ore(material: &str, biomes: &[&str]) -> content::OreDef {
    content::OreDef {
        material: material.into(),
        min_depth_m: 4.0,
        max_depth_m: 30.0,
        vein_size_m: 2.0,
        rarity: 0.1,
        biomes: biomes.iter().map(|b| (*b).into()).collect(),
    }
}

fn with_biomes(
    materials: &[&str],
    biomes: Vec<content::BiomeDef>,
    ores: Vec<content::OreDef>,
) -> Declaration {
    let mut d = declaring(materials, &[]);
    d.biomes = biomes;
    d.ores = ores;
    d
}

fn resolved_biomes(
    load: &mut Load,
    mods: &[(&str, Declaration)],
) -> Result<(BiomeTable, OreTable), ModError> {
    let behaviours: Vec<_> = mods
        .iter()
        .map(|(id, d)| load.apply(id, d.clone()).unwrap().behaviour)
        .collect();
    resolve_biomes(&behaviours, &load.tables, &load.registry, None)
}

#[test]
fn biomes_and_ores_append_in_load_order_with_ores_naming_any_mods_biome() {
    let mut load = Load::new();
    let (biomes, ores) = resolved_biomes(
        &mut load,
        &[
            (
                "a",
                with_biomes(
                    &["rock"],
                    vec![biome("dry", 0.8, 0.1), biome("wet", 0.2, 0.9)],
                    vec![ore("a:rock", &["b:cold"])],
                ),
            ),
            (
                "b",
                with_biomes(
                    &["gem"],
                    vec![biome("cold", 0.1, 0.4)],
                    vec![ore("b:gem", &[])],
                ),
            ),
        ],
    )
    .unwrap();
    let names: Vec<_> = biomes.as_slice().iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["a:dry", "a:wet", "b:cold"]);
    assert_eq!(
        (
            biomes.as_slice()[1].temperature,
            biomes.as_slice()[1].humidity
        ),
        (0.2, 0.9)
    );
    let rock = load.registry.id_of(Kind::Material, "a:rock").unwrap() as u16;
    let gem = load.registry.id_of(Kind::Material, "b:gem").unwrap() as u16;
    let ores = ores.as_slice();
    assert_eq!((ores[0].material, ores[1].material), (rock, gem));
    assert_eq!(ores[0].biomes, BiomeSet::new(&[BiomeId::new(2)]).unwrap());
    assert!(ores[1].biomes.is_unrestricted());
    assert_eq!((ores[0].min_depth_m, ores[0].max_depth_m), (4.0, 30.0));
    assert_eq!((ores[0].vein_size_m, ores[0].rarity), (2.0, 0.1));
}

#[test]
fn a_biomes_selectors_resolve_in_order_and_a_bad_range_is_refused_naming_the_mod() {
    let selected = |relief: Option<f32>, altitude: Option<(f32, f32)>| {
        let mut b = biome("alpine", 0.2, 0.3);
        b.selectors = Some(content::BiomeSelectors {
            altitude: altitude.map(|(min, max)| content::SelectorRange { min, max }),
            coast: None,
            erosion: None,
            river: None,
            relief,
        });
        b
    };
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[(
            "a",
            with_biomes(
                &[],
                vec![
                    selected(Some(1.5), Some((60.0, 900.0))),
                    biome("plain", 0.5, 0.5),
                ],
                vec![],
            ),
        )],
    )
    .unwrap();
    let [alpine, plain] = biomes.selectors() else {
        panic!("two Biomes");
    };
    assert_eq!(
        (alpine.altitude_m, alpine.relief),
        (Some([60.0, 900.0]), Some(1.5))
    );
    assert_eq!(*plain, tesserae_core::BiomeSelectors::default());

    for bad in [selected(None, Some((9.0, 1.0))), selected(Some(7.0), None)] {
        let err = resolved_biomes(
            &mut Load::new(),
            &[("a", with_biomes(&[], vec![bad], vec![]))],
        )
        .unwrap_err();
        assert!(err.to_string().contains("selectors"), "{err}");
    }
}

#[test]
fn a_biomes_strata_resolve_to_material_ids_and_a_bad_stratum_is_refused() {
    let bedded = |material: &str, depth_min_m: f32, depth_max_m: f32| content::BiomeDef {
        strata: Some(vec![content::BiomeStratum {
            material: material.into(),
            depth_min_m,
            depth_max_m,
        }]),
        ..biome("dry", 0.8, 0.1)
    };
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[(
            "a",
            with_biomes(
                &["clay"],
                vec![bedded("a:clay", 4.0, 9.0), biome("wet", 0.2, 0.9)],
                vec![],
            ),
        )],
    )
    .unwrap();
    let clay = load.registry.id_of(Kind::Material, "a:clay").unwrap() as u16;
    let [dry, wet] = biomes.strata() else {
        panic!("two Biomes");
    };
    assert_eq!(
        dry.as_slice(),
        [tesserae_core::Stratum {
            material: clay,
            depth_m: [4.0, 9.0],
        }]
    );
    assert!(wet.as_slice().is_empty());
    for (bad, want) in [
        (bedded("a:clay", 9.0, 4.0), "strata"),
        (bedded("a:clay", 4.0, 120.0), "strata"),
        (bedded("a:none", 4.0, 9.0), "a:none"),
    ] {
        let err = resolved_biomes(
            &mut Load::new(),
            &[("a", with_biomes(&["clay"], vec![bad], vec![]))],
        )
        .unwrap_err();
        assert!(err.to_string().contains(want), "{err}");
    }
}

#[test]
fn a_biomes_ground_resolves_to_material_ids_and_an_omitted_ground_stays_none() {
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[
            (
                "a",
                with_biomes(
                    &["sand", "clay", "dust"],
                    vec![
                        content::BiomeDef {
                            soundscape: None,
                            selectors: None,
                            strata: None,
                            ground: ground("a:sand", "a:clay", "a:dust"),
                            ..biome("dry", 0.8, 0.1)
                        },
                        biome("wet", 0.2, 0.9),
                    ],
                    vec![],
                ),
            ),
            (
                "b",
                // Another Mod's Materials, as an ore may name them.
                with_biomes(
                    &[],
                    vec![content::BiomeDef {
                        soundscape: None,
                        selectors: None,
                        strata: None,
                        ground: ground("a:dust", "a:dust", "a:sand"),
                        ..biome("cold", 0.1, 0.4)
                    }],
                    vec![],
                ),
            ),
        ],
    )
    .unwrap();
    let id = |name| load.registry.id_of(Kind::Material, name).unwrap() as u16;
    let at = biomes.as_slice();
    assert_eq!(
        at[0].ground,
        Some(GroundParams {
            rock: id("a:sand"),
            soil: id("a:clay"),
            surface: id("a:dust")
        })
    );
    assert_eq!(at[1].ground, None);
    assert_eq!(
        at[2].ground,
        Some(GroundParams {
            rock: id("a:dust"),
            soil: id("a:dust"),
            surface: id("a:sand")
        })
    );
}

#[test]
fn a_biomes_sky_and_fog_resolve_as_a_pair_and_an_omitted_pair_stays_none() {
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[(
            "a",
            with_biomes(
                &[],
                vec![
                    content::BiomeDef {
                        soundscape: None,
                        selectors: None,
                        strata: None,
                        sky_fog: Some(content::SkyFog {
                            sky: (126, 146, 168),
                            fog: (136, 160, 190),
                        }),
                        ..biome("dry", 0.8, 0.1)
                    },
                    biome("wet", 0.2, 0.9),
                ],
                vec![],
            ),
        )],
    )
    .unwrap();
    assert_eq!(
        biomes.as_slice()[0].sky_fog,
        Some(SkyFog {
            sky: [126, 146, 168],
            fog: [136, 160, 190]
        })
    );
    assert_eq!(biomes.as_slice()[1].sky_fog, None);
}

#[test]
fn a_biomes_cave_scale_resolves_and_an_omitted_one_stays_none() {
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[(
            "a",
            with_biomes(
                &[],
                vec![
                    content::BiomeDef {
                        soundscape: None,
                        selectors: None,
                        strata: None,
                        cave_scale: Some(0.0),
                        ..biome("flat", 0.8, 0.1)
                    },
                    biome("plain", 0.5, 0.5),
                    content::BiomeDef {
                        soundscape: None,
                        selectors: None,
                        strata: None,
                        cave_scale: Some(2.5),
                        ..biome("holey", 0.2, 0.9)
                    },
                ],
                vec![],
            ),
        )],
    )
    .unwrap();
    let scales: Vec<_> = biomes.as_slice().iter().map(|b| b.cave_scale).collect();
    assert_eq!(scales, [Some(0.0), None, Some(2.5)]);
}

#[test]
fn a_bad_cave_scale_names_the_mod_that_declared_it() {
    for scale in [-1.0, 4.5, f32::NAN, f32::INFINITY] {
        let mut load = Load::new();
        let bad = load
            .apply(
                "m",
                with_biomes(
                    &[],
                    vec![content::BiomeDef {
                        soundscape: None,
                        selectors: None,
                        strata: None,
                        cave_scale: Some(scale),
                        ..biome("odd", 0.5, 0.5)
                    }],
                    vec![],
                ),
            )
            .unwrap()
            .behaviour;
        // A later Mod, so a table-wide check would blame it and not `m`.
        let later = load
            .apply("n", with_biomes(&[], vec![biome("fine", 0.1, 0.1)], vec![]))
            .unwrap()
            .behaviour;
        match resolve_biomes(&[bad, later], &load.tables, &load.registry, None).unwrap_err() {
            ModError::Params { id, what, source } => {
                assert_eq!((id.as_str(), what), ("m", "biome"), "{scale}");
                assert_eq!(source.field, "biomes.cave_scale", "{scale}");
            }
            other => panic!("{scale}: {other:?}"),
        }
    }
}

#[test]
fn a_biomes_cloud_cover_resolves_and_a_bad_one_names_the_mod_that_declared_it() {
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[(
            "a",
            with_biomes(
                &[],
                vec![
                    content::BiomeDef {
                        soundscape: None,
                        selectors: None,
                        strata: None,
                        cloud_cover: Some(0.25),
                        ..biome("dry", 0.8, 0.1)
                    },
                    biome("plain", 0.5, 0.5),
                ],
                vec![],
            ),
        )],
    )
    .unwrap();
    let scales: Vec<_> = biomes.as_slice().iter().map(|b| b.cloud_cover).collect();
    assert_eq!(scales, [Some(0.25), None]);

    for scale in [-0.5, 4.5, f32::NAN] {
        let bad = Load::new().apply(
            "m",
            with_biomes(
                &[],
                vec![content::BiomeDef {
                    soundscape: None,
                    selectors: None,
                    strata: None,
                    cloud_cover: Some(scale),
                    ..biome("odd", 0.5, 0.5)
                }],
                vec![],
            ),
        );
        match bad.err().unwrap() {
            ModError::Params { id, what, source } => {
                assert_eq!((id.as_str(), what), ("m", "biome"), "{scale}");
                assert_eq!(source.field, "biomes.cloud_cover", "{scale}");
            }
            other => panic!("{scale}: {other:?}"),
        }
    }
}

fn feature(material: &str, spacing_m: f32) -> content::SurfaceFeature {
    content::SurfaceFeature {
        material: Some(material.into()),
        plant: None,
        shape: None,
        spacing_m,
        clump: None,
        field: None,
    }
}

#[test]
fn a_biomes_surface_features_resolve_to_any_mods_solid_in_order() {
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[
            ("a", declaring(&["melon"], &[])),
            (
                "b",
                with_biomes(
                    &["gourd"],
                    vec![
                        content::BiomeDef {
                            soundscape: None,
                            selectors: None,
                            strata: None,
                            surface_features: vec![
                                feature("b:gourd", 24.0),
                                feature("a:melon", 16.0),
                            ],
                            ..biome("field", 0.5, 0.5)
                        },
                        biome("bare", 0.2, 0.2),
                    ],
                    vec![],
                ),
            ),
        ],
    )
    .unwrap();
    let id = |name| load.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
    assert_eq!(
        biomes.as_slice()[0].surface_features.as_slice(),
        [
            SurfaceFeature::cube(id("b:gourd"), 24.0),
            SurfaceFeature::cube(id("a:melon"), 16.0),
        ]
    );
    assert!(biomes.as_slice()[1].surface_features.is_empty());
}

#[test]
fn a_bad_surface_feature_names_the_mod_and_the_field() {
    let refused = |features: Vec<content::SurfaceFeature>| {
        let mut d = with_biomes(
            &["melon"],
            vec![content::BiomeDef {
                soundscape: None,
                selectors: None,
                strata: None,
                surface_features: features,
                ..biome("field", 0.5, 0.5)
            }],
            vec![],
        );
        d.materials.push(content::MaterialDef {
            name: "mist".into(),
            solid: false,
            ..material("mist")
        });
        let mut load = Load::new();
        let applied = load.apply("m", d).unwrap();
        resolve_biomes(&[applied.behaviour], &load.tables, &load.registry, None).unwrap_err()
    };
    for (bad, field) in [
        (
            vec![feature("m:melon", 0.5)],
            "biomes.surface_features.spacing_m",
        ),
        (
            vec![feature("m:melon", 2048.0)],
            "biomes.surface_features.spacing_m",
        ),
        (
            vec![feature("m:melon", f32::NAN)],
            "biomes.surface_features.spacing_m",
        ),
        (
            vec![feature("m:mist", 16.0)],
            "biomes.surface_features.material",
        ),
        (
            vec![feature("core:air", 16.0)],
            "biomes.surface_features.material",
        ),
    ] {
        match refused(bad) {
            ModError::Params { id, what, source } => {
                assert_eq!((id.as_str(), what), ("m", "biome"), "{field}");
                assert_eq!(source.field, field);
            }
            other => panic!("{field}: {other:?}"),
        }
    }
    match refused(vec![feature("m:melon", 16.0); 17]) {
        ModError::TooManyFeatures {
            id,
            biome,
            count,
            max,
        } => assert_eq!(
            (id.as_str(), biome.as_str(), count, max),
            ("m", "field", 17, 16)
        ),
        other => panic!("{other:?}"),
    }
    for (scale_m, strength) in [
        (3.0, 0.5),
        (2048.0, 0.5),
        (32.0, -0.1),
        (32.0, 1.5),
        (32.0, f32::NAN),
    ] {
        let mut f = feature("m:melon", 16.0);
        f.clump = Some(content::Clump { scale_m, strength });
        match refused(vec![feature("m:melon", 16.0), f]) {
            ModError::BadClump {
                id,
                biome,
                feature,
                field,
                ..
            } => {
                assert_eq!((id.as_str(), biome.as_str(), feature), ("m", "field", 1));
                assert!(
                    field.starts_with("biomes.surface_features.clump"),
                    "{field}"
                );
            }
            other => panic!("{scale_m} {strength}: {other:?}"),
        }
    }
    let mut ok = feature("m:melon", 16.0);
    ok.clump = Some(content::Clump {
        scale_m: 32.0,
        strength: 1.0,
    });
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[(
            "m",
            with_biomes(
                &["melon"],
                vec![content::BiomeDef {
                    soundscape: None,
                    selectors: None,
                    strata: None,
                    surface_features: vec![ok],
                    ..biome("field", 0.5, 0.5)
                }],
                vec![],
            ),
        )],
    )
    .unwrap();
    assert_eq!(
        biomes.as_slice()[0].surface_features.as_slice()[0].clump,
        Some(tesserae_core::Clump {
            scale_m: 32.0,
            strength: 1.0
        })
    );
    match refused(vec![feature("m:nothing", 16.0)]) {
        ModError::UnknownName { id, what, name, .. } => assert_eq!(
            (id.as_str(), what, name.as_str()),
            ("m", "biome", "m:nothing")
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_bad_biome_ground_names_the_mod_and_the_field() {
    let refused = |ground| {
        let mut d = with_biomes(
            &["rock"],
            vec![content::BiomeDef {
                soundscape: None,
                selectors: None,
                strata: None,
                ground,
                ..biome("dry", 0.5, 0.5)
            }],
            vec![],
        );
        d.materials.push(content::MaterialDef {
            name: "glass".into(),
            solid: false,
            ..material("glass")
        });
        let mut load = Load::new();
        let applied = load.apply("m", d).unwrap();
        resolve_biomes(&[applied.behaviour], &load.tables, &load.registry, None).unwrap_err()
    };
    for (bad, field) in [
        (ground("m:rock", "m:rock", "m:glass"), "ground.surface"),
        (ground("core:air", "m:rock", "m:rock"), "ground.rock"),
        (ground("m:rock", "m:glass", "m:rock"), "ground.soil"),
    ] {
        match refused(bad) {
            ModError::Params { id, what, source } => {
                assert_eq!((id.as_str(), what), ("m", "biome"));
                assert_eq!(source.field, field);
            }
            other => panic!("{field}: {other:?}"),
        }
    }
    match refused(ground("m:rock", "m:rock", "m:nothing")) {
        ModError::UnknownName { id, what, name, .. } => assert_eq!(
            (id.as_str(), what, name.as_str()),
            ("m", "biome", "m:nothing")
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn no_biomes_and_no_ores_resolve_to_empty_tables() {
    let mut load = Load::new();
    let (biomes, ores) = resolved_biomes(&mut load, &[("a", declaring(&["rock"], &[]))]).unwrap();
    assert!(biomes.is_empty() && ores.is_empty());
}

#[test]
fn a_mod_that_is_not_the_game_may_add_biomes_and_ores() {
    let mut load = Load::new();
    let d = with_biomes(
        &["rock"],
        vec![biome("dry", 0.5, 0.5)],
        vec![ore("content:rock", &[])],
    );
    assert!(load.apply("content", d).is_ok());
}

fn refused_biome_rows(d: Declaration, field: &str) {
    let mut load = Load::new();
    let error = match load.apply("m", d.clone()) {
        Err(e) => e,
        Ok(applied) => {
            resolve_biomes(&[applied.behaviour], &load.tables, &load.registry, None).unwrap_err()
        }
    };
    match error {
        ModError::Params { id, source, .. } => {
            assert_eq!(id, "m");
            assert!(source.field.contains(field), "{field}: {source}");
        }
        ModError::UnknownName { id, what, .. } => {
            assert_eq!((id.as_str(), what, field), ("m", "ore", "material"));
        }
        other => panic!("{field}: {other:?}"),
    }
}

#[test]
fn a_bad_biome_names_the_mod_and_the_field() {
    for (bad, field) in [
        (biome("", 0.5, 0.5), "name"),
        (biome("Dry", 0.5, 0.5), "name"),
        (biome("m:dry", 0.5, 0.5), "name"),
        (biome("dry", -0.1, 0.5), "temperature"),
        (biome("dry", 0.5, 1.1), "humidity"),
        (biome("dry", f32::NAN, 0.5), "temperature"),
        (biome("dry", 0.5, f32::INFINITY), "humidity"),
    ] {
        refused_biome_rows(with_biomes(&[], vec![bad], vec![]), field);
    }
    refused_biome_rows(
        with_biomes(
            &[],
            vec![biome("dry", 0.1, 0.1), biome("dry", 0.9, 0.9)],
            vec![],
        ),
        "name",
    );
}

#[test]
fn a_biome_whose_full_name_outgrows_the_table_is_refused() {
    let long_mod = "m".repeat(20);
    let mut load = Load::new();
    let d = with_biomes(&[], vec![biome("a_rather_long_biome", 0.5, 0.5)], vec![]);
    let applied = load.apply(&long_mod, d).unwrap();
    let error =
        resolve_biomes(&[applied.behaviour], &load.tables, &load.registry, None).unwrap_err();
    assert!(error.to_string().contains(&long_mod), "{error}");
}

#[test]
fn a_bad_ore_names_the_mod_and_the_field() {
    let edit = |f: fn(&mut content::OreDef)| {
        let mut o = ore("m:rock", &[]);
        f(&mut o);
        o
    };
    for (bad, field) in [
        (ore("m:nothing", &[]), "material"),
        (ore("core:air", &[]), "material"),
        (ore("m:glass", &[]), "material"),
        (ore("m:rock", &["m:nowhere"]), "biomes"),
        (edit(|o| o.min_depth_m = -1.0), "depth"),
        (edit(|o| o.min_depth_m = 31.0), "depth"),
        (edit(|o| o.max_depth_m = f32::NAN), "depth"),
        (edit(|o| o.vein_size_m = 0.0), "vein_size_m"),
        (edit(|o| o.rarity = 0.0), "rarity"),
        (edit(|o| o.rarity = 1.5), "rarity"),
    ] {
        let mut d = with_biomes(&["rock"], vec![biome("dry", 0.5, 0.5)], vec![bad]);
        // A Material that is not solid.
        d.materials.push(content::MaterialDef {
            name: "glass".into(),
            solid: false,
            ..material("glass")
        });
        refused_biome_rows(d, field);
    }
}

#[test]
fn the_world_holds_at_most_the_tables_cap_across_mods() {
    let rows = |prefix: &str, n: usize| -> Vec<content::BiomeDef> {
        (0..n)
            .map(|i| biome(&format!("{prefix}{i}"), 0.5, 0.5))
            .collect()
    };
    let mut load = Load::new();
    let error = resolved_biomes(
        &mut load,
        &[
            ("a", with_biomes(&[], rows("x", 10), vec![])),
            ("b", with_biomes(&[], rows("y", 7), vec![])),
        ],
    )
    .unwrap_err();
    assert!(
        matches!(&error, ModError::Params { id, .. } if id == "b"),
        "{error:?}"
    );
    let mut load = Load::new();
    let (biomes, _) = resolved_biomes(
        &mut load,
        &[
            ("a", with_biomes(&[], rows("x", 10), vec![])),
            ("b", with_biomes(&[], rows("y", 6), vec![])),
        ],
    )
    .unwrap();
    assert_eq!(biomes.len(), 16);

    let ores: Vec<_> = (0..16).map(|_| ore("a:rock", &[])).collect();
    let mut load = Load::new();
    let (_, table) = resolved_biomes(
        &mut load,
        &[
            ("a", with_biomes(&["rock"], vec![], ores.clone())),
            ("b", with_biomes(&[], vec![], ores.clone())),
        ],
    )
    .unwrap();
    assert_eq!(table.len(), 32);
    let mut load = Load::new();
    assert!(
        resolved_biomes(
            &mut load,
            &[
                ("a", with_biomes(&["rock"], vec![], ores.clone())),
                ("b", with_biomes(&[], vec![], ores.clone())),
                ("c", with_biomes(&[], vec![], vec![ore("a:rock", &[])])),
            ],
        )
        .is_err()
    );
}

#[test]
fn a_climate_that_is_not_finite_and_positive_is_a_load_error() {
    for (t, h, field) in [
        (0.0, 100.0, "climate.temperature_size_m"),
        (100.0, f32::NAN, "climate.humidity_size_m"),
        (f32::INFINITY, 100.0, "climate.temperature_size_m"),
    ] {
        let mut p = world(true);
        p.climate = Some(content::ClimateParams {
            temperature_size_m: t,
            humidity_size_m: h,
        });
        let mut d = declaring(&[], &[]);
        d.world = Some(p);
        let mut load = Load::new();
        match apply(d, "game", &mut load.tables, &mut load.registry, true).unwrap_err() {
            ModError::Params { what, source, .. } => {
                assert_eq!((what, source.field), ("world", field));
            }
            other => panic!("{field}: {other:?}"),
        }
    }
}

#[test]
fn only_the_game_declares_climate() {
    let mut p = crate::convert::engine_world_params();
    p.caves = None;
    p.smoothing = None;
    p.climate = Some(content::ClimateParams {
        temperature_size_m: 100.0,
        humidity_size_m: 100.0,
    });
    let mut d = declaring(&[], &[]);
    d.world = Some(p);
    let mut load = Load::new();
    assert!(matches!(
        load.apply("content", d.clone()).unwrap_err(),
        ModError::NotAGame {
            field: "world.climate",
            ..
        }
    ));
    let applied = apply(d, "game", &mut load.tables, &mut load.registry, true).unwrap();
    assert_eq!(
        applied.world.unwrap().climate,
        tesserae_core::ClimateParams {
            temperature_size_m: 100.0,
            humidity_size_m: 100.0
        }
    );
}

fn door(material: &str, open: &str) -> content::VoxelUse {
    sized_door(material, open, None, None)
}

fn sized_door(
    material: &str,
    open: &str,
    width_m: Option<f32>,
    height_m: Option<f32>,
) -> content::VoxelUse {
    content::VoxelUse {
        material: material.into(),
        kind: content::VoxelUseKind::Door(content::DoorDef {
            open: open.into(),
            width_m,
            height_m,
        }),
        shape: None,
    }
}

fn station(material: &str, tag: &str) -> content::VoxelUse {
    content::VoxelUse {
        material: material.into(),
        kind: content::VoxelUseKind::Station(tag.into()),
        shape: None,
    }
}

fn resolved_uses(mods: &[(&str, Declaration)]) -> Result<Load, ModError> {
    let mut load = Load::new();
    let behaviours: Vec<_> = mods
        .iter()
        .map(|(id, d)| load.apply(id, d.clone()).unwrap().behaviour)
        .collect();
    resolve(behaviours, &mut load.tables, &load.registry)?;
    Ok(load)
}

#[test]
fn a_mod_may_make_another_mods_materials_a_door() {
    let mut uses = declaring(&[], &[]);
    uses.voxel_uses = vec![door("a:door", "a:door_open")];
    let load =
        resolved_uses(&[("a", declaring(&["door", "door_open"], &[])), ("b", uses)]).unwrap();
    let id = |name| load.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
    let found = load.tables.uses.door(id("a:door_open")).unwrap();
    assert_eq!(
        (found.closed, found.open),
        (id("a:door"), id("a:door_open"))
    );
    assert_eq!(
        (found.width_m, found.height_m),
        (1.0, 2.0),
        "absent is 1 m by 2 m"
    );
}

#[test]
fn a_door_declares_its_size_in_metres() {
    let mut d = declaring(&["door", "door_open"], &[]);
    d.voxel_uses = vec![sized_door("m:door", "m:door_open", Some(1.5), Some(3.0))];
    let load = resolved_uses(&[("m", d)]).unwrap();
    let id = load.registry.id_of(Kind::Material, "m:door").unwrap() as MaterialId;
    let found = load.tables.uses.door(id).unwrap();
    assert_eq!((found.width_m, found.height_m), (1.5, 3.0));
}

#[test]
fn any_voxel_use_may_fix_a_shape_by_full_name() {
    let mut d = declaring(&["door", "door_open", "bench"], &[]);
    d.voxel_uses = vec![
        content::VoxelUse {
            shape: Some("core:slab".into()),
            ..door("m:door", "m:door_open")
        },
        content::VoxelUse {
            shape: Some("core:post".into()),
            ..station("m:bench", "bench")
        },
    ];
    let load = resolved_uses(&[("m", d.clone())]).unwrap();
    let id = |name| load.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
    assert_eq!(
        load.tables.uses.shape(id("m:door_open")),
        Some(tesserae_core::SHAPE_SLAB)
    );
    assert_eq!(
        load.tables.uses.shape(id("m:bench")),
        Some(tesserae_core::SHAPE_POST)
    );
    d.voxel_uses[1].shape = Some("m:table".into());
    let refused = resolved_uses(&[("m", d)]).err().unwrap();
    assert!(
        matches!(&refused, ModError::UnknownName { what: "voxel-uses", row: 1, name, .. } if name == "m:table"),
        "{refused}"
    );
}

#[test]
fn two_materials_may_be_stations_of_one_tag() {
    let mut d = declaring(&["bench", "oak_bench"], &[]);
    d.voxel_uses = vec![station("m:bench", "bench"), station("m:oak_bench", "bench")];
    let load = resolved_uses(&[("m", d)]).unwrap();
    let id = |name| load.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
    assert_eq!(load.tables.uses.station(id("m:bench")), Some("bench"));
    assert_eq!(load.tables.uses.station(id("m:oak_bench")), Some("bench"));
}

#[test]
fn a_bad_voxel_use_is_a_load_error_naming_the_row() {
    let mut water = material("water");
    water.solid = false;
    let mut base = declaring(&["door", "door_open", "gate"], &[]);
    base.materials.push(water);
    for (rows, expected) in [
        (
            vec![door("m:door", "m:nowhere")],
            "names Material `m:nowhere`",
        ),
        (vec![door("m:door", "m:water")], "must be solid"),
        (vec![door("m:door", "m:door")], "must not be its closed one"),
        (
            vec![door("m:door", "m:door_open"), door("m:door", "m:gate")],
            "voxel-uses 1 `m:door`",
        ),
        (
            vec![door("m:door", "m:door_open"), door("m:gate", "m:door_open")],
            "another Door's state",
        ),
        (vec![station("m:gate", "hand")], "`hand` is reserved"),
        (
            vec![sized_door("m:door", "m:door_open", Some(0.25), None)],
            "from 0.5 to 4 m wide",
        ),
        (
            vec![sized_door("m:door", "m:door_open", None, Some(5.0))],
            "from 1 to 4 m tall",
        ),
        (vec![station("m:water", "bench")], "must be solid"),
    ] {
        let mut d = base.clone();
        d.voxel_uses = rows;
        let error = resolved_uses(&[("m", d)]).err().unwrap().to_string();
        assert!(error.contains(expected), "{error}");
        assert!(error.contains("`m`"), "{error}");
    }
}

#[test]
fn no_mod_declares_more_than_64_voxel_uses() {
    let mut d = declaring(&[], &[]);
    d.voxel_uses = vec![door("m:a", "m:b"); MAX_VOXEL_USES_PER_MOD + 1];
    assert!(matches!(
        Load::new().apply("m", d).unwrap_err(),
        ModError::TooManyRows {
            what: "voxel-use",
            max: 64,
            ..
        }
    ));
}

fn container(material: &str, slots: Option<u8>) -> content::VoxelUse {
    content::VoxelUse {
        material: material.into(),
        kind: content::VoxelUseKind::Container(slots),
        shape: None,
    }
}

#[test]
fn a_container_holds_27_slots_unless_it_declares_from_1_to_54() {
    let mut d = declaring(&["chest", "pouch", "vault"], &[]);
    d.voxel_uses = vec![
        container("m:chest", None),
        container("m:pouch", Some(1)),
        container("m:vault", Some(54)),
    ];
    let load = resolved_uses(&[("m", d)]).unwrap();
    let id = |name| load.registry.id_of(Kind::Material, name).unwrap() as MaterialId;
    let slots = |name| load.tables.uses.container(id(name));
    assert_eq!(
        [slots("m:chest"), slots("m:pouch"), slots("m:vault")],
        [Some(27), Some(1), Some(54)]
    );
    for bad in [0, 55] {
        let mut d = declaring(&["chest"], &[]);
        d.voxel_uses = vec![container("m:chest", Some(bad))];
        let error = resolved_uses(&[("m", d)]).err().unwrap().to_string();
        assert!(error.contains("voxel-uses 0 `m:chest`"), "{error}");
        assert!(error.contains("from 1 to 54 slots"), "{error}");
    }
}

#[test]
fn a_material_is_not_both_a_door_and_a_container() {
    let mut d = declaring(&["door", "door_open"], &[]);
    d.voxel_uses = vec![
        door("m:door", "m:door_open"),
        container("m:door_open", None),
    ];
    let error = resolved_uses(&[("m", d)]).err().unwrap().to_string();
    assert!(error.contains("already a Usable Voxel"), "{error}");
}

#[test]
fn a_materials_tags_are_kebab_case_labels_and_at_most_eight() {
    let with = |tags: &[&str]| {
        let mut d = declaring(&["rock"], &[]);
        d.materials[0].tags = tags.iter().map(|t| (*t).into()).collect();
        Load::new().apply("m", d)
    };
    assert!(with(&["soil", "tall-grass", "a1"]).is_ok());
    assert!(with(&["a", "b", "c", "d", "e", "f", "g", "h"]).is_ok());
    assert!(with(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]).is_err());
    for bad in ["", "Soil", "1soil", "so_il", "#soil", &"x".repeat(33)] {
        assert!(with(&[bad]).is_err(), "{bad:?}");
    }
}

fn sky() -> content::SkyParams {
    content::SkyParams {
        day_length_s: 1200.0,
        start_hour: 7.0,
        day_share: 0.7,
        tilt_deg: 25.0,
        day_curve: None,
        clouds: None,
    }
}

fn declare_sky(sky: Option<content::SkyParams>, is_root: bool) -> Result<Applied, ModError> {
    let mut d = declaring(&[], &[]);
    let mut world = crate::convert::engine_world_params();
    world.sky = sky;
    d.world = Some(world);
    let mut load = Load::new();
    apply(d, "game", &mut load.tables, &mut load.registry, is_root)
}

#[test]
fn a_games_sky_is_kept_and_a_world_without_one_has_none() {
    let applied = declare_sky(Some(sky()), true).unwrap();
    assert_eq!(
        applied.sky,
        Some(tesserae_core::sky::SkyParams {
            day_length_s: 1200.0,
            start_hour: 7.0,
            day_share: 0.7,
            tilt_deg: 25.0,
            day_curve: None,
            clouds: None,
        })
    );
    assert_eq!(declare_sky(None, true).unwrap().sky, None);
}

#[test]
fn only_the_game_sets_the_sky() {
    // Without the engine's caves and smoothing, which a Mod may not set either and come first.
    let mut d = declaring(&[], &[]);
    let mut world = crate::convert::engine_world_params();
    world.caves = None;
    world.smoothing = None;
    world.sky = Some(sky());
    d.world = Some(world);
    let mut load = Load::new();
    assert!(matches!(
        apply(d, "mod", &mut load.tables, &mut load.registry, false),
        Err(ModError::NotAGame {
            field: "world.sky",
            ..
        })
    ));
}

#[test]
fn a_bad_sky_is_a_load_error_naming_the_field() {
    type Edit = fn(&mut content::SkyParams);
    let cases: [(Edit, &str); 9] = [
        (|s| s.day_length_s = 59.0, "sky.day_length_s"),
        (|s| s.day_length_s = f32::NAN, "sky.day_length_s"),
        (|s| s.start_hour = 24.0, "sky.start_hour"),
        (|s| s.start_hour = -1.0, "sky.start_hour"),
        (|s| s.day_share = 0.0, "sky.day_share"),
        (|s| s.day_share = 1.0, "sky.day_share"),
        (|s| s.tilt_deg = -1.0, "sky.tilt_deg"),
        (|s| s.tilt_deg = 61.0, "sky.tilt_deg"),
        (|s| s.tilt_deg = f32::NAN, "sky.tilt_deg"),
    ];
    for (edit, field) in cases {
        let mut s = sky();
        edit(&mut s);
        match declare_sky(Some(s), true).unwrap_err() {
            ModError::Sky { id, source } => {
                assert_eq!((id.as_str(), source.field().as_str()), ("game", field));
            }
            other => panic!("{field}: {other:?}"),
        }
    }
}

fn day_key(hour: f32) -> content::DayKey {
    let light = |colour, strength| content::CurveLight { colour, strength };
    let tint = |colour, amount| content::CurveTint { colour, amount };
    content::DayKey {
        hour,
        sun: light((1.0, 0.55, 0.28), 1.0),
        moon: light((0.62, 0.72, 1.0), 0.15),
        ambient: light((0.6, 0.7, 1.0), 0.25),
        sky_tint: tint((0.005, 0.007, 0.02), 0.92),
        fog_tint: tint((0.008, 0.012, 0.027), 0.0),
        stars: 1.0,
    }
}

#[test]
fn a_games_day_curve_is_kept_and_a_sky_without_one_reads_the_default() {
    let curve = vec![day_key(5.0), day_key(19.0)];
    let applied = declare_sky(
        Some(content::SkyParams {
            day_curve: Some(curve),
            ..sky()
        }),
        true,
    )
    .unwrap();
    let kept = applied.sky.unwrap();
    let keys = kept.day_curve();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[1].hour, 19.0);
    assert_eq!(keys[0].moon.colour, [0.62, 0.72, 1.0]);
    assert_eq!(keys[0].ambient.strength, 0.25);
    assert_eq!(keys[0].sky_tint.colour, [0.005, 0.007, 0.02]);
    assert_eq!(keys[0].fog_tint.amount, 0.0);
    let without = declare_sky(Some(sky()), true).unwrap().sky.unwrap();
    assert_eq!(
        without.day_curve(),
        &tesserae_core::sky::DEFAULT_DAY_CURVE[..]
    );
}

#[test]
fn a_bad_day_curve_is_a_load_error_naming_the_key_and_field() {
    type Edit = fn(&mut Vec<content::DayKey>);
    let cases: [(Edit, &str); 6] = [
        (|c| c.clear(), "sky.day_curve"),
        (
            |c| c.extend((0..15).map(|h| day_key(h as f32))),
            "sky.day_curve",
        ),
        (|c| c[1].hour = 24.0, "sky.day_curve[1].hour"),
        (|c| c[1].hour = 5.0, "sky.day_curve[1].hour"),
        (|c| c[0].sun.colour.1 = 1.2, "sky.day_curve[0].sun.colour"),
        (|c| c[1].ambient.strength = 0.05, "sky.day_curve[1].ambient"),
    ];
    for (edit, field) in cases {
        let mut curve = vec![day_key(5.0), day_key(19.0)];
        edit(&mut curve);
        let s = content::SkyParams {
            day_curve: Some(curve),
            ..sky()
        };
        match declare_sky(Some(s), true).unwrap_err() {
            ModError::Sky { id, source } => {
                assert_eq!((id.as_str(), source.field().as_str()), ("game", field));
            }
            other => panic!("{field}: {other:?}"),
        }
    }
}

fn clouds() -> content::CloudLayer {
    content::CloudLayer {
        altitude_m: 300.0,
        thickness_m: 30.0,
        cover: 0.4,
        wind_direction_deg: 70.0,
        wind_speed_m_per_s: 3.0,
    }
}

/// The top of the engine's own terrain band, which `declare_sky` declares under.
fn terrain_top_m() -> f32 {
    let (world, _) = crate::convert::world_params(crate::convert::engine_world_params());
    world.terrain_band_m().1
}

#[test]
fn a_games_cloud_layer_is_kept_and_a_sky_without_one_has_no_clouds() {
    let applied = declare_sky(
        Some(content::SkyParams {
            clouds: Some(clouds()),
            ..sky()
        }),
        true,
    )
    .unwrap();
    assert_eq!(
        applied.sky.unwrap().clouds,
        Some(tesserae_core::sky::CloudLayer {
            altitude_m: 300.0,
            thickness_m: 30.0,
            cover: 0.4,
            wind_direction_deg: 70.0,
            wind_speed_m_per_s: 3.0,
        })
    );
    let without = declare_sky(Some(sky()), true).unwrap().sky.unwrap();
    assert_eq!(without.clouds, None);
}

#[test]
fn a_bad_cloud_layer_is_a_load_error_naming_the_field() {
    let top = terrain_top_m();
    let cases: [(content::CloudLayer, &str); 10] = [
        (
            content::CloudLayer {
                altitude_m: top,
                ..clouds()
            },
            "sky.clouds.altitude_m",
        ),
        (
            content::CloudLayer {
                altitude_m: top - 50.0,
                ..clouds()
            },
            "sky.clouds.altitude_m",
        ),
        (
            content::CloudLayer {
                altitude_m: f32::NAN,
                ..clouds()
            },
            "sky.clouds.altitude_m",
        ),
        (
            content::CloudLayer {
                thickness_m: 0.5,
                ..clouds()
            },
            "sky.clouds.thickness_m",
        ),
        (
            content::CloudLayer {
                thickness_m: 201.0,
                ..clouds()
            },
            "sky.clouds.thickness_m",
        ),
        (
            content::CloudLayer {
                cover: -0.1,
                ..clouds()
            },
            "sky.clouds.cover",
        ),
        (
            content::CloudLayer {
                cover: 1.1,
                ..clouds()
            },
            "sky.clouds.cover",
        ),
        (
            content::CloudLayer {
                wind_speed_m_per_s: 51.0,
                ..clouds()
            },
            "sky.clouds.wind_speed_m_per_s",
        ),
        (
            content::CloudLayer {
                wind_speed_m_per_s: -1.0,
                ..clouds()
            },
            "sky.clouds.wind_speed_m_per_s",
        ),
        (
            content::CloudLayer {
                wind_direction_deg: f32::INFINITY,
                ..clouds()
            },
            "sky.clouds.wind_direction_deg",
        ),
    ];
    for (layer, field) in cases {
        let s = content::SkyParams {
            clouds: Some(layer),
            ..sky()
        };
        match declare_sky(Some(s), true).unwrap_err() {
            ModError::Sky { id, source } => {
                assert_eq!((id.as_str(), source.field().as_str()), ("game", field));
            }
            other => panic!("{field}: {other:?}"),
        }
    }
    let edges = [
        content::CloudLayer {
            altitude_m: top + 1.0,
            thickness_m: 1.0,
            cover: 0.0,
            wind_direction_deg: -90.0,
            wind_speed_m_per_s: 0.0,
        },
        content::CloudLayer {
            altitude_m: top + 1.0,
            thickness_m: 200.0,
            cover: 1.0,
            wind_direction_deg: 400.0,
            wind_speed_m_per_s: 50.0,
        },
    ];
    for layer in edges {
        let s = content::SkyParams {
            clouds: Some(layer),
            ..sky()
        };
        assert!(declare_sky(Some(s), true).is_ok(), "{layer:?}");
    }
}

fn declare_look(look: Option<content::LookDef>, is_root: bool) -> Result<Applied, ModError> {
    let mut d = declaring(&[], &[]);
    d.look = look;
    let mut load = Load::new();
    apply(d, "game", &mut load.tables, &mut load.registry, is_root)
}

fn look_def() -> content::LookDef {
    content::LookDef {
        exposure: None,
        temperature: None,
        tint: None,
        hue_deg: None,
        post_saturation: None,
        shadows: None,
        midtones: None,
        highlights: None,
        bloom: None,
        sway: None,
        shafts: None,
    }
}

#[test]
fn a_look_is_the_games_alone_and_none_is_none() {
    assert_eq!(declare_look(None, true).unwrap().look, None);
    match declare_look(Some(look_def()), false).unwrap_err() {
        ModError::NotAGame { id, field } => assert_eq!((id.as_str(), field), ("game", "look")),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        declare_look(Some(look_def()), true).unwrap().look,
        Some(tesserae_core::look::Look::NEUTRAL),
        "every field left out is the neutral one"
    );
}

#[test]
fn a_look_out_of_bounds_is_refused_naming_the_mod_and_the_field() {
    let bad = content::LookDef {
        midtones: Some(content::GradeSection {
            saturation: None,
            contrast: Some(3.0),
            gamma: None,
            gain: None,
            lift: None,
        }),
        ..look_def()
    };
    let error = declare_look(Some(bad), true).unwrap_err();
    assert!(
        matches!(&error, ModError::Look { id, source } if id == "game"
        && source.field == "look.midtones.contrast")
    );
    assert!(
        error
            .to_string()
            .contains("mod `game`: look.midtones.contrast")
    );
}

#[test]
fn a_data_look_decodes_to_what_a_component_declares() {
    let component = content::LookDef {
        exposure: Some(0.25),
        temperature: Some(0.1),
        hue_deg: Some(-5.0),
        shadows: Some(content::GradeSection {
            saturation: None,
            contrast: None,
            gamma: None,
            gain: None,
            lift: Some(-0.02),
        }),
        bloom: Some(0.12),
        ..look_def()
    };
    let data = crate::look_from_toml(
        "[look]\nexposure = 0.25\ntemperature = 0.1\nhue-deg = -5\nbloom = 0.12\n\n\
         [look.shadows]\nlift = -0.02\n",
    )
    .unwrap();
    assert_eq!(data, crate::convert::look(&component));
    assert!(crate::look_from_toml("[look]\nsparkle = 1\n").is_err());
}
