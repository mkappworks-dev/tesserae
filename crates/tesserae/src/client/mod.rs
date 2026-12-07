//! The Client: rendering, input and camera. Never mutates World state, and has
//! no access to it — see `docs/adr/0002-client-server-from-day-one.md`.

mod accessibility;
mod actions;
mod aim;
mod ambient_occlusion;
pub(crate) mod anti_alias;
mod avatar;
mod blend_order;
mod buttons;
pub mod camera;
#[cfg(any(feature = "dev", feature = "profiling"))]
mod capture;
pub mod chunk_mesh;
pub mod chunk_view;
mod cinematic;
mod click;
mod compass;
mod death;
pub mod drawn_mask;
mod drops;
pub mod edit;
mod effects;
mod frame;
mod game_mode;
mod graphics;
mod hand_anim;
mod hand_fx;
mod held_item;
mod help;
mod history;
#[cfg(feature = "profiling")]
pub mod holes;
mod hotbar;
mod hotbar_store;
mod in_flight;
mod input;
mod inventory_window;
#[cfg(feature = "profiling")]
pub mod lag;
mod layout;
mod layout_menu;
pub(crate) mod loading;
mod look;
mod map_cache;
mod map_pop;
mod map_tools;
mod map_window;
mod material_textures;
mod menu;
mod menu_blur;
mod menu_ui;
mod minimap;
mod overlay;
mod pad;
mod palette;
mod pick;
mod pickup;
mod place_settle;
mod pose;
pub(crate) mod presentation;
mod preview;
pub(crate) mod profile;
mod quality;
mod removal;
pub(crate) mod render_scale;
mod save;
mod scenery;
mod settings;
mod shutdown;
#[cfg(feature = "profiling")]
pub mod sight;
pub(crate) mod sky;
#[cfg(feature = "dev")]
mod soak;
mod sound;
mod soundscape;
mod sprite;
mod structure;
mod structure_menu;
mod theme;
mod tile_preview;
mod time_dialog;
pub(crate) mod time_of_day;
mod tool;
mod tool_panel;
mod touch;
mod underwater;
mod use_prompt;
mod view;
mod viewmodel;
mod vitals;
mod waypoint_panel;
mod waypoints;
pub mod worlds;

use bevy::prelude::*;

use crate::session::SessionApp;

pub fn plugin(app: &mut App) {
    #[cfg(any(feature = "dev", feature = "profiling"))]
    app.add_plugins(capture::plugin);
    #[cfg(feature = "profiling")]
    app.add_plugins((holes::plugin, lag::plugin, sight::plugin));
    app.add_plugins((graphics::plugin, look::plugin, effects::plugin));
    app.add_plugins((
        save::plugin,
        quality::plugin,
        profile::plugin,
        presentation::plugin,
        anti_alias::plugin,
        ambient_occlusion::plugin,
        render_scale::plugin,
        settings::plugin,
        menu_ui::plugin,
        cinematic::plugin,
        accessibility::plugin,
        actions::plugin,
        input::plugin,
        pad::plugin,
        touch::plugin,
    ));
    app.add_plugins((
        camera::plugin,
        chunk_view::plugin,
        edit::plugin,
        hotbar_store::plugin,
        help::plugin,
        menu::plugin,
        aim::plugin,
        material_textures::plugin,
        preview::plugin,
        tile_preview::plugin,
        pose::plugin,
        pick::plugin,
        removal::plugin,
        history::plugin,
        avatar::plugin,
    ));
    app.add_plugins((
        hand_anim::plugin,
        hand_fx::plugin,
        place_settle::plugin,
        time_dialog::plugin,
    ));
    app.add_plugins((menu_blur::plugin, held_item::plugin, viewmodel::plugin));
    // In-game screens on the frame need it whether or not the launcher ran.
    frame::plugin(app);
    app.add_plugins((
        view::plugin,
        loading::plugin,
        tool::plugin,
        use_prompt::plugin,
        underwater::plugin,
        sky::plugin,
        layout::plugin,
        layout_menu::plugin,
        drops::plugin,
        pickup::plugin,
        inventory_window::plugin,
        hotbar::plugin,
        game_mode::plugin,
        vitals::plugin,
        death::plugin,
    ));
    app.add_plugins((
        sound::plugin,
        click::plugin,
        soundscape::plugin,
        map_cache::plugin,
        compass::plugin,
        time_of_day::plugin,
        shutdown::plugin,
    ));
    app.add_plugins((minimap::plugin, map_window::plugin));
    app.add_plugins((structure::plugin, structure_menu::plugin));
    app.add_plugins((waypoints::plugin, waypoint_panel::plugin));
    app.add_session_systems(
        Update,
        (|mut commands: Commands| commands.insert_resource(loading::TerrainArrived))
            .run_if(chunk_view::terrain_arrived)
            .run_if(not(resource_exists::<loading::TerrainArrived>)),
    );
    app.add_plugins((
        bevy::diagnostic::FrameTimeDiagnosticsPlugin::default(),
        overlay::plugin,
    ));
    #[cfg(feature = "dev")]
    app.add_plugins(soak::plugin);
}
