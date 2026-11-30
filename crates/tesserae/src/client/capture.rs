//! Writes a PNG of the running app and exits. Available with `dev` or
//! `profiling`, and inert unless
//! `TESSERAE_SCREENSHOT` names a path. `TESSERAE_SCREENSHOT_OFFSCREEN` renders
//! into an image instead of the window, which is what to use when nobody is
//! looking at the screen. `TESSERAE_SCREENSHOT_MENU` opens the picker menu, so
//! the picture shows it.
//!
//! Through Bevy's own screenshot path rather than an OS screen grab, because a
//! screen grab needs macOS Screen Recording permission that a build machine, or
//! an agent, does not have — and because flying the camera for a fixed distance
//! first makes the result the same picture every time.

use super::chunk_mesh::{ChunkQuads, Placeholders};
use bevy::camera::RenderTarget;
use bevy::prelude::*;

use crate::session::SessionApp;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::tasks::AsyncComputeTaskPool;
use bevy::window::PresentMode;

use crate::cost::{FrameCost, MainThreadCost};
use crate::world::WorldSettings;

use crate::client::camera::{FlyCamera, MainCamera};
use crate::server::player::FLY_SPEED_CEILING_MPS;
use crate::server::streaming::stats::{LevelStats, StreamingStats};

/// Seconds of simulated flight before the shutter, so the picture shows Chunks
/// that streamed in around a camera that moved rather than the initial fill.
/// The flight starts once the initial fill has finished, so the two are
/// measured apart.
const FLY_FOR_S: f32 = 6.0;
/// How long the initial fill is given before the flight starts regardless, so a
/// fill that never settles fails a run instead of hanging it.
const FILL_TIMEOUT_S: f32 = 30.0;
/// The same for a fill that waits for the coarse levels, which take several
/// times level 0's.
const COARSE_FILL_TIMEOUT_S: f32 = 120.0;
/// And then long enough for the Chunks ahead to arrive and mesh.
const SETTLE_FOR_S: f32 = 4.0;

#[derive(Resource)]
struct Capture {
    origin: Option<std::time::Instant>,
    path: String,
    fly_for_s: f32,
    settle_for_s: f32,
    /// Metres per second, when the player's own speed is not the one wanted: a
    /// sprint asks streaming for several times what a walk does.
    speed_m_s: Option<f32>,
    /// Degrees above the horizon, set on the first frame. The default view looks
    /// down at the ground and shows nothing of the distance.
    pitch_deg: Option<f32>,
    /// Degrees of heading, set on the first frame. The default flies along an
    /// axis from x = z = 0, which stays on a lattice line of every level; any
    /// other heading leaves it.
    yaw_deg: Option<f32>,
    lift_m: f32,
    /// Metres to climb and dive back; replaces the horizontal flight.
    dive_m: Option<f32>,
    /// Degrees to turn the heading through over the flight, from where it is.
    turn_deg: Option<f32>,
    /// Earliest time the flight may start, so two builds whose fills end at
    /// different times fly at the same time since launch.
    fly_after_s: f32,
    /// Render to an image instead of the window; see [`render_offscreen`].
    offscreen: bool,
    /// `TESSERAE_SCREENSHOT_WAIT_COARSE`: the fill ends when the coarse
    /// levels have filled too, for a picture of the distance.
    wait_coarse: bool,
    taken: bool,
    /// Whether the screenshot entity has actually been observed in the World.
    pending_seen: bool,
    frames: FrameLog,
    recording: Option<Recording>,
}

/// `TESSERAE_SCREENSHOT_RECORD_S` turns the picture into that many seconds of
/// frames at `TESSERAE_SCREENSHOT_RECORD_FPS`, from when the picture would
/// have been taken, written as `<stem>-0000.png` on beside the path.
#[derive(Clone, Copy, Debug)]
struct Recording {
    for_s: f32,
    fps: f32,
    written: u32,
    /// Frames written later than their time, because the app drew fewer
    /// frames a second than the recording asks for.
    late: u32,
}

impl Recording {
    fn frames(&self) -> u32 {
        ((self.for_s * self.fps).round() as u32).max(1)
    }

    /// Whether the next frame is due `since_s` after the recording started.
    fn due(&self, since_s: f32) -> bool {
        self.written < self.frames() && since_s * self.fps >= self.written as f32
    }

    /// Notes a frame written `since_s` after the start, and returns its path.
    fn write(&mut self, path: &str, since_s: f32) -> String {
        if since_s * self.fps >= self.written as f32 + 1.0 {
            self.late += 1;
        }
        let path = std::path::Path::new(path);
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("frame");
        let frame = path.with_file_name(format!("{stem}-{:04}.png", self.written));
        self.written += 1;
        frame.to_string_lossy().into_owned()
    }
}

/// Every frame after `SETTLES_AFTER_S`, sorted into the two situations the
/// streaming budget is judged by. The initial fill and flight want different
/// answers: one is a burst of work with nothing yet to draw, the other is a
/// steady trickle behind a moving camera.
#[derive(Default)]
struct FrameLog {
    /// When the initial fill ended and the flight began.
    fill_ended_s: Option<f32>,
    /// Whether it ended because the Server settled and not on the timeout.
    settled: bool,
    /// When the Server first reported nothing left to do, which the flight may
    /// start later than.
    settled_s: Option<f32>,
    /// When every Chunk in the mesh extent had first been sent a mesh.
    shown_s: Option<f32>,
    /// Per level, when it first held the Chunks it holds once filled, and when
    /// every Chunk of its mesh shell had first been sent a mesh.
    level_filled_s: Vec<Option<f32>>,
    level_shown_s: Vec<Option<f32>>,
    /// Worst frame before that.
    worst_fill_s: f32,
    /// Every frame of the flight, in seconds.
    flight: Vec<f32>,
    /// The longest single tick-system run, in seconds.
    worst_tick_s: f32,
    /// The most the main thread spent on streaming in one frame (ticks plus
    /// mesh uploads), before the fill ended and after.
    worst_cost_fill_s: f32,
    worst_cost_flight_s: f32,
    uploads: u32,
    upload_total_s: f32,
    /// The longest a frame spent re-sorting blended meshes, and how many it did.
    worst_sort_s: f32,
    sorts: u32,
}

impl FrameLog {
    fn record(
        &mut self,
        elapsed_s: f32,
        delta_s: f32,
        settled: bool,
        fly_for_s: f32,
        timeout_s: f32,
    ) {
        // Classified before the fill is allowed to end, so the frame that
        // finished it still counts as part of it.
        if elapsed_s >= SETTLES_AFTER_S {
            match self.fill_ended_s {
                None => self.worst_fill_s = self.worst_fill_s.max(delta_s),
                Some(end) if elapsed_s <= end + fly_for_s => self.flight.push(delta_s),
                Some(_) => {}
            }
        }
        if self.fill_ended_s.is_none() && (settled || elapsed_s >= timeout_s) {
            self.fill_ended_s = Some(elapsed_s);
            self.settled = settled;
        }
    }

    fn note_settled(&mut self, elapsed_s: f32, settled: bool) {
        if self.settled_s.is_none() && settled {
            self.settled_s = Some(elapsed_s);
        }
    }

    fn note_shown(&mut self, elapsed_s: f32, shown: bool) {
        if self.shown_s.is_none() && shown {
            self.shown_s = Some(elapsed_s);
        }
    }

    fn note_levels(&mut self, elapsed_s: f32, levels: &[LevelStats]) {
        let latch = |times: &mut Vec<Option<f32>>, level: usize, reached: bool| {
            times.resize(times.len().max(level + 1), None);
            if reached && times[level].is_none() {
                times[level] = Some(elapsed_s);
            }
        };
        for (level, s) in levels.iter().enumerate() {
            latch(
                &mut self.level_filled_s,
                level,
                s.steady > 0 && s.held >= s.steady,
            );
            latch(
                &mut self.level_shown_s,
                level,
                s.shell > 0 && s.meshed >= s.shell,
            );
        }
    }

    fn note_cost(&mut self, elapsed_s: f32, cost: FrameCost, fly_for_s: f32) {
        self.worst_tick_s = self.worst_tick_s.max(cost.longest_tick_s);
        self.uploads += cost.uploads;
        self.upload_total_s += cost.upload_s;
        self.worst_sort_s = self.worst_sort_s.max(cost.sort_s);
        self.sorts += cost.sorts;
        let spent = cost.tick_s + cost.upload_s + cost.sort_s;
        match self.fill_ended_s {
            None => self.worst_cost_fill_s = self.worst_cost_fill_s.max(spent),
            Some(end) if elapsed_s <= end + fly_for_s => {
                self.worst_cost_flight_s = self.worst_cost_flight_s.max(spent);
            }
            Some(_) => {}
        }
    }

    /// Whether the camera should be moving at this time.
    fn flying(&self, elapsed_s: f32, fly_for_s: f32) -> bool {
        self.fill_ended_s
            .is_some_and(|end| elapsed_s > end && elapsed_s <= end + fly_for_s)
    }

    fn flight_summary(&self) -> Option<FlightSummary> {
        let mut sorted = self.flight.clone();
        sorted.sort_unstable_by(f32::total_cmp);
        Some(FlightSummary {
            frames: sorted.len(),
            median_s: percentile(&sorted, 0.5)?,
            p99_s: percentile(&sorted, 0.99)?,
            worst_s: *sorted.last()?,
        })
    }
}

struct FlightSummary {
    frames: usize,
    median_s: f32,
    p99_s: f32,
    worst_s: f32,
}

/// Nearest-rank percentile of an ascending slice; `None` when it is empty.
fn percentile(sorted: &[f32], p: f32) -> Option<f32> {
    let rank = (p * sorted.len() as f32).ceil() as usize;
    sorted.get(rank.max(1) - 1).copied()
}

impl Capture {
    /// Whether the shutter is at most `lead_s` away.
    fn before_shutter(&self, elapsed_s: f32, lead_s: f32) -> bool {
        self.frames
            .fill_ended_s
            .is_some_and(|start| elapsed_s >= start + self.fly_for_s + self.settle_for_s - lead_s)
    }
    fn elapsed_s(&self, time: &Time<Real>) -> f32 {
        self.origin.map_or_else(
            || time.elapsed_secs(),
            |origin| origin.elapsed().as_secs_f32(),
        )
    }
    /// When the picture is due: after the flight, and long enough past it for
    /// the Chunks ahead to arrive.
    fn shutter_s(&self) -> Option<f32> {
        self.frames
            .fill_ended_s
            .map(|end| end + self.fly_for_s + self.settle_for_s)
    }
    fn due(&self, elapsed_s: f32) -> bool {
        !self.taken && self.shutter_s().is_some_and(|at| elapsed_s >= at)
    }
}

fn seconds(var: &str, fallback: f32) -> f32 {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(fallback)
}

pub(super) fn plugin(app: &mut App) {
    let Ok(path) = std::env::var("TESSERAE_SCREENSHOT") else {
        return;
    };
    // Not the sky's grey, so a crack showing the clear colour can be counted.
    if std::env::var_os("TESSERAE_SCREENSHOT_MAGENTA_SKY").is_some() {
        app.insert_resource(ClearColor(Color::srgb(1.0, 0.0, 1.0)));
    }
    #[cfg(feature = "profiling")]
    let origin = std::env::var_os("TESSERAE_PROFILE_FIXTURE").and_then(|_| {
        app.world()
            .get_resource::<crate::profiling::ProcessStart>()
            .map(|start| start.0)
    });
    #[cfg(not(feature = "profiling"))]
    let origin = None;
    app.insert_resource(Capture {
        origin,
        path,
        fly_for_s: seconds("TESSERAE_SCREENSHOT_FLY_S", FLY_FOR_S),
        settle_for_s: seconds("TESSERAE_SCREENSHOT_SETTLE_S", SETTLE_FOR_S),
        fly_after_s: seconds("TESSERAE_SCREENSHOT_FLY_AFTER_S", 0.0),
        speed_m_s: std::env::var("TESSERAE_SCREENSHOT_SPEED_M_S")
            .ok()
            .and_then(|v| v.parse().ok()),
        pitch_deg: std::env::var("TESSERAE_SCREENSHOT_PITCH_DEG")
            .ok()
            .and_then(|v| v.parse().ok()),
        yaw_deg: std::env::var("TESSERAE_SCREENSHOT_YAW_DEG")
            .ok()
            .and_then(|v| v.parse().ok()),
        lift_m: seconds("TESSERAE_SCREENSHOT_LIFT_M", 0.0),
        dive_m: std::env::var("TESSERAE_SCREENSHOT_DIVE_M")
            .ok()
            .and_then(|v| v.parse().ok()),
        turn_deg: std::env::var("TESSERAE_SCREENSHOT_TURN_DEG")
            .ok()
            .and_then(|v| v.parse().ok()),
        offscreen: std::env::var_os("TESSERAE_SCREENSHOT_OFFSCREEN").is_some(),
        wait_coarse: std::env::var_os("TESSERAE_SCREENSHOT_WAIT_COARSE").is_some(),
        taken: false,
        pending_seen: false,
        frames: FrameLog::default(),
        recording: std::env::var("TESSERAE_SCREENSHOT_RECORD_S")
            .ok()
            .and_then(|v| v.parse().ok())
            .map(|for_s| Recording {
                for_s,
                fps: seconds("TESSERAE_SCREENSHOT_RECORD_FPS", 30.0),
                written: 0,
                late: 0,
            }),
    });
    // `TESSERAE_SCREENSHOT_MENU=details` shows World details over it.
    if let Some(menu) = std::env::var_os("TESSERAE_SCREENSHOT_MENU") {
        app.insert_resource(super::menu::Menu::opened(menu == "details"));
    }
    // `TESSERAE_SCREENSHOT_LAYOUT` opens the Layout menu with the mode on; `=ready` turns the
    // mode on with the panel compact.
    if let Some(layout) = std::env::var_os("TESSERAE_SCREENSHOT_LAYOUT") {
        app.insert_resource(super::layout::LayoutMode::turned_on());
        if layout != "ready" {
            app.insert_resource(super::layout_menu::LayoutMenu::opened());
        }
    }
    // `TESSERAE_SCREENSHOT_INVENTORY` opens the Inventory window; `=crafting`
    // brings the Crafting tab to the front, `=station` the Workbench's pane,
    // and `=container` a Chest's slots holding Wood.
    if let Some(inventory) = std::env::var_os("TESSERAE_SCREENSHOT_INVENTORY") {
        app.insert_resource(super::inventory_window::InventoryWindow::opened());
        if inventory == "crafting" {
            super::inventory_window::crafting_in_front(app);
        } else if inventory == "station" {
            super::inventory_window::station_in_front(app);
        } else if inventory == "container" {
            super::inventory_window::container_in_front(app);
        }
    }
    // `TESSERAE_SCREENSHOT_MAP` opens the Map window; with it, `_COMPASS` or `_MINIMAP` the
    // Waypoints are added too, from where the Player has flown.
    if std::env::var_os("TESSERAE_SCREENSHOT_MAP").is_some() {
        app.insert_resource(super::map_window::MapWindow::opened());
    }
    app.insert_resource(super::help::Panels {
        debug: std::env::var_os("TESSERAE_SCREENSHOT_DEBUG").is_some(),
    });
    app.add_session_systems(
        Update,
        super::removal::capture_progress
            .after(super::removal::hold)
            .before(super::removal::bar),
    );
    app.add_session_systems(PreUpdate, save_preview)
        .add_session_systems(
            Update,
            (
                hud_fixture,
                action_fixture,
                drops_fixture,
                waypoint_fixture,
                map_state_fixture,
            ),
        );
    if let Ok(size) = std::env::var("TESSERAE_SCREENSHOT_TOUCH") {
        app.insert_resource(TouchCapture(match size.as_str() {
            "small" => super::profile::TouchSize::Small,
            "enlarged" => super::profile::TouchSize::Enlarged,
            _ => super::profile::TouchSize::Normal,
        }))
        .add_session_systems(
            PreUpdate,
            show_touch_overlay
                .after(super::touch::read)
                .run_if(resource_exists::<TouchCapture>),
        );
    }
    app.add_session_systems(Startup, (uncap_frame_rate, view_fixture))
        .add_session_systems(
            Update,
            (
                render_offscreen.after(super::preview::camera).run_if(
                    |capture: Res<Capture>, target: Option<Res<Offscreen>>| {
                        capture.offscreen && target.is_none()
                    },
                ),
                capture_holding,
                watch_frames,
                aim,
                turn.before(fly_forward),
                fly_forward,
                pillar,
                report,
                shutter,
                exit_when_written,
            )
                .chain(),
        );
}

/// `TESSERAE_SCREENSHOT_ACTION=place|swing|eat` starts that hand motion shortly
/// before the shutter, so the picture catches it midway: `place` is a Place
/// the Server confirmed one Voxel ahead of the Eye (which also starts the
/// placed block's settle), `swing` a bare swing and `eat` a bite.
fn action_fixture(
    time: Res<Time<Real>>,
    capture: Res<Capture>,
    (world, hotbar): (Res<WorldSettings>, Res<super::edit::Hotbar>),
    camera: Single<(&FlyCamera, &Transform), With<MainCamera>>,
    mut anim: ResMut<super::hand_anim::HandAnim>,
    mut applied: MessageWriter<crate::server::edit::EditApplied>,
    mut sent: Local<bool>,
) {
    let Ok(action) = std::env::var("TESSERAE_SCREENSHOT_ACTION") else {
        return;
    };
    let lead_s = if action == "eat" { 0.4 } else { 0.1 };
    if *sent || !capture.before_shutter(capture.elapsed_s(&time), lead_s) {
        return;
    }
    *sent = true;
    match action.as_str() {
        "place" => {
            let (fly, transform) = *camera;
            let ahead = fly.eye + transform.forward() * 1.5;
            if let Some(material) = hotbar.held().material() {
                applied.write(crate::server::edit::EditApplied {
                    at: ahead
                        .to_array()
                        .map(|c| (c / world.voxel_size).floor() as i32),
                    kind: crate::server::edit::AppliedKind::Placed(material),
                });
            }
        }
        "swing" => anim.swing(),
        "eat" => anim.bite(),
        other => panic!("Unknown fixture action: {other}"),
    }
}

/// `TESSERAE_SCREENSHOT_DROPS=<item name>[,<item name>...]` tells the Client
/// of a resting drop of each, in a row ahead of the Eye, as the Server would
/// once they were broken: messages only, the World is untouched.
fn drops_fixture(
    time: Res<Time<Real>>,
    capture: Res<Capture>,
    looks: Res<super::drops::Looks>,
    camera: Single<(&FlyCamera, &Transform), With<MainCamera>>,
    mut deltas: MessageWriter<crate::server::entities::EntityDelta>,
    mut sent: Local<bool>,
) {
    let Ok(items) = std::env::var("TESSERAE_SCREENSHOT_DROPS") else {
        return;
    };
    if *sent || looks.0.is_empty() || !capture.before_shutter(capture.elapsed_s(&time), 1.0) {
        return;
    }
    *sent = true;
    let (fly, transform) = *camera;
    let ahead = (transform.forward().as_vec3() * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
    let right = ahead.cross(Vec3::Y);
    let names: Vec<&str> = items.split(',').collect();
    for (at, name) in names.iter().enumerate() {
        let Some(item) = looks.0.iter().position(|look| look.name == *name) else {
            panic!("Unknown fixture drop: {name}");
        };
        let across = at as f32 - (names.len() - 1) as f32 * 0.5;
        let pos = fly.eye + ahead * 1.6 + right * across * 0.6 - Vec3::Y * 0.9;
        deltas.write(crate::server::entities::EntityDelta::Spawned(
            crate::server::entities::EntityView {
                id: tesserae_core::entity::EntityId(u64::MAX - at as u64),
                item: item as u32,
                count: 1,
                size_m: looks.0[item].size_m,
                pos_m: pos.to_array(),
                resting: true,
            },
        ));
    }
}

/// `TESSERAE_SCREENSHOT_MAP_STATE` drives the Map window into one state before the shutter:
/// `default`, `add` (add mode), `add-popover`, `edit`, `death` or `explore`.
/// `TESSERAE_SCREENSHOT_MAP_FIELD=<text>` types into the popover's name field.
/// The Waypoints come from `waypoint_fixture`; `death` adds a death marker to the list shown.
#[allow(clippy::too_many_arguments)]
fn map_state_fixture(
    time: Res<Time<Real>>,
    capture: Res<Capture>,
    spot: Res<super::minimap::Spot>,
    mut window: ResMut<super::map_window::MapWindow>,
    (mut marks, mut draft): (
        ResMut<super::waypoints::Marks>,
        ResMut<super::waypoints::Draft>,
    ),
    mut lists: MessageWriter<crate::server::waypoint::WaypointsChanged>,
    mut fields: Query<&mut bevy::text::EditableText, With<super::map_pop::NameField>>,
    mut step: Local<u8>,
) {
    let Ok(state) = std::env::var("TESSERAE_SCREENSHOT_MAP_STATE") else {
        return;
    };
    let eye = spot.0.map(|(eye, _)| eye);
    if let (Ok(text), Ok(mut field)) = (
        std::env::var("TESSERAE_SCREENSHOT_MAP_FIELD"),
        fields.single_mut(),
    ) && *step == 3
        && !text.is_empty()
    {
        field.queue_edit(bevy::text::TextEdit::Insert(text.into()));
        *step = 4;
    }
    if *step >= 3 || !capture.before_shutter(capture.elapsed_s(&time), 1.0) {
        return;
    }
    let first = marks.list().iter().find(|w| !w.death).cloned();
    let Some(first) = first else {
        return;
    };
    let point = Vec2::new(first.x_m + 24.0, first.z_m + 16.0);
    match (state.as_str(), *step) {
        ("add", 0) => window.adding = true,
        ("add-popover", 0) => {
            window.adding = true;
            window.pop = Some(super::map_pop::Pop::Add(point));
        }
        ("edit", 0) => {
            super::map_pop::open_edit(&mut window, &mut marks, &mut draft, first.id, eye)
        }
        ("explore", 0) => window.tab = super::waypoint_panel::PanelTab::Explore,
        ("death", 0) => {
            let kinds = marks.kinds();
            let Some(kind) = kinds
                .death
                .and_then(|i| kinds.kinds.get(i))
                .map(|k| k.name.clone())
            else {
                return;
            };
            let mut list = marks.list_clone();
            let at = eye.map_or(Vec2::ZERO, |e| Vec2::new(e.x, e.z));
            list.push("Where you died", &kind, at.x, at.y, true);
            lists.write(crate::server::waypoint::WaypointsChanged(list));
            *step = 1;
            return;
        }
        ("death", 1) => {
            if let Some(death) = marks.list().iter().find(|w| w.death).map(|w| w.id) {
                super::map_pop::open_edit(&mut window, &mut marks, &mut draft, death, eye);
            }
        }
        _ => {}
    }
    *step = 3;
}

/// Waypoints for a picture of the Map, the Compass or the minimap: one of each kind the Player may
/// choose, where the Player stood during the flight so the Server holds that ground as explored,
/// sent as the intents a Player's own clicks would be.
fn waypoint_fixture(
    time: Res<Time<Real>>,
    capture: Res<Capture>,
    spot: Res<super::minimap::Spot>,
    marks: Res<super::waypoints::Marks>,
    mut intents: MessageWriter<crate::server::waypoint::WaypointIntent>,
    (mut stood, mut last, mut sent): (Local<Vec<Vec2>>, Local<f32>, Local<bool>),
) {
    const NAMES: [&str; 5] = ["Home", "Hazel camp", "Iron seam", "Orchard", "Old cairn"];
    const EVERY_S: f32 = 3.0;
    let wanted = ["MAP", "COMPASS", "MINIMAP"]
        .iter()
        .any(|knob| std::env::var_os(format!("TESSERAE_SCREENSHOT_{knob}")).is_some());
    let Some((eye, _)) = spot.0 else {
        return;
    };
    let elapsed_s = capture.elapsed_s(&time);
    if *sent || !wanted || capture.frames.fill_ended_s.is_none() {
        return;
    }
    if elapsed_s - *last >= EVERY_S && !capture.before_shutter(elapsed_s, 2.0) {
        *last = elapsed_s;
        stood.push(Vec2::new(eye.x, eye.z));
    }
    if !capture.before_shutter(elapsed_s, 2.0) {
        return;
    }
    *sent = true;
    let step = (stood.len() / NAMES.len()).max(1);
    for ((name, at), (_, kind)) in NAMES
        .into_iter()
        .zip(stood.iter().step_by(step))
        .zip(marks.choosable())
    {
        intents.write(crate::server::waypoint::WaypointIntent::Add {
            x_m: at.x,
            z_m: at.y,
            name: name.into(),
            kind: kind.name.clone(),
        });
    }
}

/// `TESSERAE_SCREENSHOT_VIEW=third` and `TESSERAE_SCREENSHOT_ZOOM_M` choose the
/// view for this run only: nothing is written to the user profile.
fn view_fixture(mut preferences: ResMut<super::profile::Preferences>) {
    use super::view::{View, ZOOM_M};
    preferences.compass |= std::env::var_os("TESSERAE_SCREENSHOT_COMPASS").is_some();
    preferences.minimap |= std::env::var_os("TESSERAE_SCREENSHOT_MINIMAP").is_some();
    if let Ok(size) = std::env::var("TESSERAE_SCREENSHOT_MINIMAP_SIZE") {
        preferences.minimap_size = super::minimap::MinimapSize::ALL
            .into_iter()
            .find(|s| s.label().eq_ignore_ascii_case(&size))
            .unwrap_or_else(|| panic!("Unknown minimap size: {size}"));
    }
    preferences.view = match std::env::var("TESSERAE_SCREENSHOT_VIEW").as_deref() {
        Ok("third") => View::ThirdPerson,
        Ok("first") | Err(_) => View::FirstPerson,
        Ok(other) => panic!("Unknown fixture view: {other}"),
    };
    if let Some(zoom) = std::env::var("TESSERAE_SCREENSHOT_ZOOM_M")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        preferences.zoom_m = zoom.clamp(*ZOOM_M.start(), *ZOOM_M.end());
    }
}

fn save_preview(
    capture: Res<Capture>,
    mut status: ResMut<crate::server::persistence::SaveStatus>,
    mut shown: Local<bool>,
) {
    if *shown || capture.frames.fill_ended_s.is_none() {
        return;
    }
    let Ok(state) = std::env::var("TESSERAE_SCREENSHOT_SAVE_STATE") else {
        return;
    };
    match state.as_str() {
        "saving" => {
            status.quitting = true;
            status.saving = true;
        }
        "error" | "confirm" => {
            status.quitting = true;
            status.saving = false;
            status.error = Some("Disk full (visual fixture)".into());
            status.confirm_unsafe = state == "confirm";
        }
        _ => return,
    }
    *shown = true;
}

type HudWriters<'w> = (
    MessageWriter<'w, crate::server::game_mode::GameModeChanged>,
    MessageWriter<'w, crate::server::inventory::InventoryChanged>,
    MessageWriter<'w, crate::server::vitals::VitalsChanged>,
    MessageWriter<'w, crate::server::death::DeathChanged>,
    MessageWriter<'w, crate::server::entities::Pickup>,
);

/// Tells the Client what the Server would in a Survival state that is slow to
/// play into, shortly before the shutter so the pickup feed has not faded:
/// `TESSERAE_SCREENSHOT_SURVIVAL` (with sample stacks),
/// `TESSERAE_SCREENSHOT_HELD=<item name>[,<item name>...]` (those Items
/// alone, the first selected),
/// `TESSERAE_SCREENSHOT_VITALS=<health>,<hunger>,<air s>`,
/// `TESSERAE_SCREENSHOT_DEATH=fall|drowning|lava|starvation[,kept]`,
/// `TESSERAE_SCREENSHOT_PICKUP=<taken>[,<left>]` and
/// `TESSERAE_SCREENSHOT_NOTICE=[info:|alert:|error:]<text>[|...]`, one toast each. Messages
/// only; the World is untouched.
/// Each `|`-separated notice as a toast, toned by an `info:`, `alert:` or `error:` prefix.
pub(super) fn notify_each(commands: &mut Commands, notices: &str) {
    use super::menu_ui::Tone;
    for notice in notices.split('|') {
        let (tone, text) = match notice.split_once(':') {
            Some(("info", text)) => (Tone::Info, text),
            Some(("alert", text)) => (Tone::Alert, text),
            Some(("error", text)) => (Tone::Error, text),
            _ => (Tone::Change, notice),
        };
        super::menu_ui::notify_for(commands, text, tone, 10.0);
    }
}

fn hud_fixture(
    mut commands: Commands,
    time: Res<Time<Real>>,
    capture: Res<Capture>,
    looks: Res<super::drops::Looks>,
    mut sent: Local<bool>,
    (mut mode, mut inventory, mut vitals, mut death, mut pickup): HudWriters,
) {
    use crate::server::death::{Death, DeathChanged, DeathReport};
    use crate::server::vitals::{Vitals, VitalsChanged};
    use tesserae_core::save::DeathCause;

    let var = |name| std::env::var(name).ok();
    let (vitals_at, death_as, pickup_of, notice) = (
        var("TESSERAE_SCREENSHOT_VITALS"),
        var("TESSERAE_SCREENSHOT_DEATH"),
        var("TESSERAE_SCREENSHOT_PICKUP"),
        var("TESSERAE_SCREENSHOT_NOTICE"),
    );
    let held_item = var("TESSERAE_SCREENSHOT_HELD");
    let survival = std::env::var_os("TESSERAE_SCREENSHOT_SURVIVAL").is_some()
        || held_item.is_some()
        || vitals_at.is_some()
        || death_as.is_some();
    if *sent
        || !capture.before_shutter(capture.elapsed_s(&time), 1.5)
        || !(survival || pickup_of.is_some() || notice.is_some())
    {
        return;
    }
    *sent = true;
    let names: Vec<&str> = looks.0.iter().map(|l| l.name.as_str()).collect();
    let sample = |at: usize| {
        names
            .get(at % names.len().max(1))
            .copied()
            .unwrap_or("rock")
    };
    if survival {
        mode.write(crate::server::game_mode::GameModeChanged(
            crate::server::game_mode::GameMode::Survival,
        ));
        let mut held = tesserae_core::inventory::Inventory::default();
        for (at, count) in [64, 37, 12, 5, 64, 1, 20, 8, 3, 16, 9]
            .into_iter()
            .enumerate()
        {
            held.receive(sample(at), count, 64);
        }
        let _ = held.select(2);
        // A stack of each named Item, the first selected, for the hand's picture.
        if let Some(items) = &held_item {
            held = tesserae_core::inventory::Inventory::default();
            for item in items.split(',') {
                held.receive(item, 5, 64);
            }
            let _ = held.select(0);
        }
        inventory.write(crate::server::inventory::InventoryChanged(held));
    }
    let full = Vitals {
        health: 20.0,
        hunger: 20.0,
        air_s: 10.0,
    };
    let mut now = Vitals {
        health: if death_as.is_some() { 0.0 } else { full.health },
        ..full
    };
    if let Some(at) = vitals_at {
        let parts: Vec<f32> = at.split(',').filter_map(|p| p.parse().ok()).collect();
        now.health = parts.first().copied().unwrap_or(full.health);
        now.hunger = parts.get(1).copied().unwrap_or(full.hunger);
        now.air_s = parts.get(2).copied().unwrap_or(full.air_s);
    }
    if survival {
        vitals.write(VitalsChanged {
            vitals: now,
            full,
            cause: None,
        });
    }
    if let Some(how) = death_as {
        let kept = how.ends_with(",kept");
        let cause = match how.trim_end_matches(",kept") {
            "drowning" => DeathCause::Drowning,
            "lava" => DeathCause::Contact {
                material: "terra:lava".into(),
            },
            "starvation" => DeathCause::Starvation,
            _ => DeathCause::Fall { height_m: 14.0 },
        };
        let dropped = if kept {
            Vec::new()
        } else {
            (0..4)
                .map(|at| tesserae_core::inventory::Stack {
                    item: sample(at).into(),
                    count: 12,
                })
                .collect()
        };
        death.write(DeathChanged(Some(DeathReport {
            death: Death {
                cause: Some(cause),
                at_m: Vec3::ZERO,
                dropped,
                drops: Vec::new(),
                kept_inventory: kept,
            },
            from_spawn_m: 182.0,
            safe_fall_m: 3.0,
            despawns_in_s: (!kept).then_some(287),
        })));
    }
    if let Some(counts) = pickup_of {
        let counts: Vec<u32> = counts.split(',').filter_map(|p| p.parse().ok()).collect();
        for at in 0..3 {
            pickup.write(crate::server::entities::Pickup {
                item: sample(at).into(),
                taken: counts.first().copied().unwrap_or(4) + at as u32,
                left: if at == 0 {
                    counts.get(1).copied().unwrap_or(0)
                } else {
                    0
                },
            });
        }
    }
    if let Some(notices) = notice {
        notify_each(&mut commands, &notices);
    }
}

/// Presents without waiting for the display, unless `TESSERAE_SCREENSHOT_VSYNC`
/// is set. Under vsync a frame is as long as the refresh interval, which the
/// display changes from run to run (60, 120, 144 Hz on the same commit), so the
/// worst frame would measure the monitor. Unthrottled, a frame costs what its
/// work costs, and a frame that runs a streaming tick shows it.
fn uncap_frame_rate(mut windows: Query<&mut Window>) {
    if std::env::var_os("TESSERAE_SCREENSHOT_VSYNC").is_some() {
        return;
    }
    for mut window in &mut windows {
        window.present_mode = PresentMode::AutoNoVsync;
    }
}

/// What an offscreen capture renders into.
#[derive(Resource)]
struct Offscreen(Handle<Image>);

/// Renders the cameras into an image instead of the window, for a capture.
/// `TESSERAE_SCREENSHOT_OFFSCREEN` turns it on.
///
/// A window that is not being presented is never drawn, and a capture of one is
/// pure black: a locked screen does it, and so does a window on another Space or
/// under a full-screen app. An image target does not depend on the display at
/// all, so the picture is the same whoever is at the machine. Off by default
/// because it leaves the window blank, and the frame figures want the real
/// presentation path.
fn render_offscreen(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    cameras: Query<Entity, (With<Camera3d>, Without<super::tile_preview::AtlasCamera>)>,
    main: Single<Entity, With<MainCamera>>,
    menu: Res<super::menu::Menu>,
    settings: Option<Res<super::settings::Settings>>,
) {
    let dimension = |name, fallback| {
        std::env::var(name)
            .ok()
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|&n| n > 0)
            .unwrap_or(fallback)
    };
    let image = Image::new_target_texture(
        dimension("TESSERAE_SCREENSHOT_WIDTH", 1920),
        dimension("TESSERAE_SCREENSHOT_HEIGHT", 1080),
        TextureFormat::Rgba8UnormSrgb,
        None,
    );
    let handle = images.add(image);
    // Every window camera must draw into the capture; the icon atlas stays separate.
    for camera in &cameras {
        commands
            .entity(camera)
            .insert(RenderTarget::Image(handle.clone().into()));
    }
    // The UI follows a window camera by default, and none is left.
    if menu.open || settings.is_some_and(|s| s.open) {
        commands.entity(*main).insert(IsDefaultUiCamera);
    }
    commands.insert_resource(super::render_scale::Output(RenderTarget::Image(
        handle.clone().into(),
    )));
    commands.insert_resource(Offscreen(handle));
}

/// The overlay's size for a capture; touch is faked as the device in use.
#[derive(Resource)]
struct TouchCapture(super::profile::TouchSize);

fn show_touch_overlay(
    capture: Res<TouchCapture>,
    mut frame: ResMut<super::touch::TouchFrame>,
    mut preferences: ResMut<super::profile::Preferences>,
    window: Single<
        (&mut Window, &mut bevy::window::CursorOptions),
        With<bevy::window::PrimaryWindow>,
    >,
) {
    let (mut window, mut cursor) = window.into_inner();
    // An offscreen capture window is never focused, which would hide the overlay.
    window.focused = true;
    cursor.grab_mode = bevy::window::CursorGrabMode::Locked;
    frame.active = true;
    if preferences.touch.size != capture.0 {
        preferences.touch.size = capture.0;
    }
}

/// Ignores the first second and a half: window creation, pipeline
/// specialisation and the first shader compile all land there and say nothing
/// about what streaming costs.
const SETTLES_AFTER_S: f32 = 1.5;

fn watch_frames(
    time: Res<Time<Real>>,
    stats: Res<StreamingStats>,
    mut capture: ResMut<Capture>,
    mut cost: ResMut<MainThreadCost>,
) {
    let elapsed_s = capture.elapsed_s(&time);
    let fly_for_s = capture.fly_for_s;
    let frame_cost =
        if cfg!(feature = "profiling") && std::env::var_os("TESSERAE_PROFILE_CSV").is_some() {
            cost.frame()
        } else {
            cost.take_frame()
        };
    capture.frames.note_cost(elapsed_s, frame_cost, fly_for_s);
    capture.frames.note_shown(elapsed_s, stats.shown);
    capture.frames.note_levels(elapsed_s, &stats.levels);
    capture.frames.note_settled(elapsed_s, stats.settled);
    let may_fly = elapsed_s >= capture.fly_after_s;
    // A later earliest flight waits out a coarse fill longer than the timeout.
    let mut timeout_s = FILL_TIMEOUT_S.max(capture.fly_after_s);
    let mut settled = stats.settled;
    if capture.wait_coarse {
        timeout_s = timeout_s.max(COARSE_FILL_TIMEOUT_S);
        settled &= coarse_filled(&stats);
    }
    capture.frames.record(
        elapsed_s,
        time.delta_secs(),
        settled && may_fly,
        fly_for_s,
        timeout_s,
    );
}

/// Every coarse level holds its load extent and has no work left. No work
/// alone is not enough: it holds too before the levels have queued any.
fn coarse_filled(stats: &StreamingStats) -> bool {
    !stats.levels.is_empty()
        && stats.coarse_settled
        && stats.levels[1..]
            .iter()
            .all(|level| level.held >= level.steady)
}

/// Stands in for the player holding W, so the screenshot exercises streaming
/// rather than only the Startup fill.
///
/// Horizontally, not along `forward`: the camera looks down, so following its
/// own forward vector for a few seconds flies it into the ground and the
/// picture comes out black.
fn fly_forward(
    time: Res<Time<Real>>,
    (mut switched, mut jumped): (Local<bool>, Local<bool>),
    mut intents: MessageWriter<crate::server::player::MovementIntent>,
    capture: Res<Capture>,
    camera: Single<(&Transform, &FlyCamera), With<MainCamera>>,
) {
    let elapsed_s = capture.elapsed_s(&time);
    let crouch = std::env::var_os("TESSERAE_SCREENSHOT_CROUCH").is_some();
    let switch_mode = !*switched
        && std::env::var_os("TESSERAE_SCREENSHOT_SWITCH_MODE").is_some()
        && capture.before_shutter(elapsed_s, 0.7);
    *switched |= switch_mode;
    // Timed so the shutter falls near the top of the jump.
    let jump = !*jumped
        && std::env::var_os("TESSERAE_SCREENSHOT_JUMP").is_some()
        && capture.before_shutter(elapsed_s, 0.3);
    *jumped |= jump;
    let sprint = std::env::var_os("TESSERAE_SCREENSHOT_SPRINT").is_some();
    // A walking or sprinting pose needs the body still moving at the shutter.
    let keep_moving = std::env::var_os("TESSERAE_SCREENSHOT_KEEP_MOVING").is_some()
        && capture
            .frames
            .fill_ended_s
            .is_some_and(|start| elapsed_s >= start);
    if !capture.frames.flying(elapsed_s, capture.fly_for_s) && !keep_moving {
        intents.write(crate::server::player::MovementIntent {
            crouch,
            switch_mode,
            jump,
            yaw: camera.1.yaw,
            pitch: camera.1.pitch,
            ..default()
        });
        return;
    }
    let (transform, fly) = camera.into_inner();
    let velocity = match (capture.dive_m, capture.frames.fill_ended_s) {
        (Some(dive_m), Some(start)) => dive_velocity(dive_m, capture.fly_for_s, elapsed_s - start),
        _ => {
            let heading = transform.forward().with_y(0.0).normalize_or_zero();
            let speed = capture.speed_m_s.unwrap_or(fly.speed);
            let climb = climb_m_s(capture.lift_m, capture.fly_for_s, speed);
            heading * speed + Vec3::Y * climb
        }
    };
    intents.write(crate::server::player::MovementIntent {
        crouch,
        switch_mode,
        jump,
        speed: if sprint {
            crate::server::player::SpeedLevel::One
        } else {
            default()
        },
        direction: velocity,
        speed_mps: velocity.length(),
        yaw: fly.yaw,
        pitch: fly.pitch,
        ..default()
    });
}

/// `TESSERAE_SCREENSHOT_PILLAR=1` stacks stone 1.1 m ahead of the Eye and 0.1 m
/// right of it, through ordinary Place intents from the Eye, one per 0.2 s; a
/// material name instead of `1`, such as `terra:leaves`, stacks that. With
/// 0.25 m Voxels it hides the ground ahead from the Eye while the shoulder
/// camera's crosshair line passes it, so the shutter shows a Blocked target.
fn pillar(
    time: Res<Time<Real>>,
    capture: Res<Capture>,
    catalogue: Res<super::edit::Catalogue>,
    world: Res<WorldSettings>,
    camera: Single<&FlyCamera, With<MainCamera>>,
    mut intents: MessageWriter<crate::server::edit::EditIntent>,
    mut placed: Local<(u32, f32, Option<Vec3>)>,
) {
    const BLOCKS: u32 = 7;
    let elapsed_s = capture.elapsed_s(&time);
    let Some(pillar) = std::env::var_os("TESSERAE_SCREENSHOT_PILLAR") else {
        return;
    };
    if placed.0 >= BLOCKS
        || capture
            .frames
            .fill_ended_s
            .is_none_or(|start| elapsed_s < start + 0.5)
        || elapsed_s < placed.1 + 0.2
    {
        return;
    }
    let name = match pillar.to_str() {
        Some(name) if name.contains(':') => name,
        _ => "terra:stone",
    };
    let Some(material) = catalogue
        .0
        .materials
        .iter()
        .find(|material| material.name == name)
    else {
        return;
    };
    let eye = camera.eye;
    let size = world.voxel_size;
    let base = *placed.2.get_or_insert_with(|| {
        let at = ((eye + Vec3::new(0.1, -crate::server::player::EYE_HEIGHT, -1.1)) / size).floor();
        at * size + Vec3::new(size / 2.0, 0.0, size / 2.0)
    });
    // Each Place strikes the top of the column so far and lands on it.
    let top = base + Vec3::Y * size * placed.0 as f32;
    intents.write(crate::server::edit::EditIntent {
        action: crate::server::edit::EditAction::Place(tesserae_core::Voxel::cube(material.id)),
        origin: eye,
        direction: top - eye,
    });
    placed.0 += 1;
    placed.1 = elapsed_s;
}

/// `TESSERAE_SCREENSHOT_TURN_DEG`: the heading turns at a steady rate through
/// that many degrees over the flight, and holds after it.
fn turn(
    time: Res<Time<Real>>,
    capture: Res<Capture>,
    camera: Single<(&mut Transform, &mut FlyCamera), With<MainCamera>>,
    mut from: Local<Option<f32>>,
) {
    let (Some(turn_deg), Some(start)) = (capture.turn_deg, capture.frames.fill_ended_s) else {
        return;
    };
    let flown_s = capture.elapsed_s(&time) - start;
    let (mut transform, mut fly) = camera.into_inner();
    let from = *from.get_or_insert(fly.yaw);
    fly.yaw = from + turned_rad(turn_deg, capture.fly_for_s, flown_s);
    transform.rotation = Quat::from_euler(EulerRot::YXZ, fly.yaw, fly.pitch, 0.0);
}

fn turned_rad(turn_deg: f32, fly_for_s: f32, flown_s: f32) -> f32 {
    let done = (flown_s / fly_for_s.max(f32::EPSILON)).clamp(0.0, 1.0);
    (turn_deg * done).to_radians()
}

/// `TESSERAE_SCREENSHOT_DIVE_M`: straight up `dive_m` over the first half of the
/// flight and straight back down over the second, so both directions of a fast
/// vertical move are measured from the same ground.
fn dive_velocity(dive_m: f32, fly_for_s: f32, flown_s: f32) -> Vec3 {
    let half_s = (fly_for_s / 2.0).max(f32::EPSILON);
    let speed = (dive_m / half_s).min(FLY_SPEED_CEILING_MPS);
    Vec3::Y * if flown_s < half_s { speed } else { -speed }
}

/// The climb that adds `lift_m` over the flight, held to what the Server's speed
/// ceiling leaves after the horizontal speed: faster and the Server clamps the
/// Player back, so the picture is not from where it is said to be.
fn climb_m_s(lift_m: f32, fly_for_s: f32, horizontal_m_s: f32) -> f32 {
    let wanted = lift_m / fly_for_s.max(f32::EPSILON);
    let room = (FLY_SPEED_CEILING_MPS.powi(2) - horizontal_m_s.powi(2))
        .max(0.0)
        .sqrt();
    wanted.clamp(-room, room)
}

/// `TESSERAE_SCREENSHOT_PLACE` holds the Game's place Tool, and `=list` opens
/// its panel full too.
fn capture_holding(
    catalogue: Res<super::edit::Catalogue>,
    mut hotbar: ResMut<super::edit::Hotbar>,
    mut list: ResMut<super::structure_menu::StructureList>,
    mut configured: Local<bool>,
) {
    if *configured {
        return;
    }
    if let Some(place) = std::env::var_os("TESSERAE_SCREENSHOT_PLACE") {
        let tool = catalogue
            .0
            .tools
            .iter()
            .find(|t| t.kind == crate::server::tool::ToolKind::Place);
        if let Some(tool) = tool {
            hotbar.outside = Some(super::edit::Holding::Tool(tool.id));
            if place == "list" {
                list.show();
            }
            *configured = true;
        }
        return;
    }
    let Ok(name) = std::env::var("TESSERAE_SCREENSHOT_MATERIAL") else {
        return;
    };
    if name == "empty" {
        hotbar.outside = Some(super::edit::Holding::Empty);
        *configured = true;
        return;
    }
    let Some(material) = catalogue
        .0
        .materials
        .iter()
        .find(|material| material.name == name)
    else {
        return;
    };
    let shape_name =
        std::env::var("TESSERAE_SCREENSHOT_SHAPE").unwrap_or_else(|_| "core:cube".into());
    let Some(shape) = catalogue
        .0
        .shapes
        .iter()
        .find(|shape| shape.name == shape_name)
    else {
        return;
    };
    let orientation = std::env::var("TESSERAE_SCREENSHOT_ORIENTATION")
        .ok()
        .and_then(|value| value.parse().ok())
        .and_then(tesserae_core::Orientation::from_bits)
        .unwrap_or(tesserae_core::Orientation::IDENTITY);
    hotbar.outside = Some(super::edit::Holding::Solid {
        material: material.id,
        shape: shape.id,
        orientation,
    });
    *configured = true;
}

fn aim(
    capture: Res<Capture>,
    camera: Single<(&mut Transform, &mut FlyCamera), With<MainCamera>>,
    mut aimed: Local<bool>,
) {
    if capture.pitch_deg.is_none() && capture.yaw_deg.is_none() {
        return;
    }
    if std::mem::replace(&mut *aimed, true) {
        return;
    }
    let (mut transform, mut fly) = camera.into_inner();
    if let Some(pitch_deg) = capture.pitch_deg {
        fly.pitch = pitch_deg.to_radians();
    }
    if let Some(yaw_deg) = capture.yaw_deg {
        fly.yaw = yaw_deg.to_radians();
    }
    transform.rotation = Quat::from_euler(EulerRot::YXZ, fly.yaw, fly.pitch, 0.0);
}

/// Logs what the picture is of, and the frame times behind it, as one line of
/// `key=value` pairs so `scripts/frame-runs` can aggregate several runs.
/// Runs before `shutter` rather than inside it, so neither function carries the
/// other's system parameters.
fn report(
    (time, capture, target): (Res<Time<Real>>, Res<Capture>, Res<super::aim::Target>),
    stats: Res<StreamingStats>,
    camera: Single<(&Transform, &FlyCamera), With<MainCamera>>,
    preferences: Res<super::profile::Preferences>,
    drawn: Query<(&ChunkQuads, &Transform)>,
    (world, placeholders): (Res<WorldSettings>, Res<Placeholders>),
) {
    let (camera, movement) = camera.into_inner();
    let elapsed_s = capture.elapsed_s(&time);
    if !capture.due(elapsed_s) {
        return;
    }
    info!(
        "capture movement_mode={:?}, authority=Server fixed64, view={:?}, zoom_m={}, \
         eye={:?}, camera={:?}, aim_blocked={}, quality=unchanged",
        movement.movement_mode,
        preferences.view,
        preferences.zoom_m,
        movement.eye,
        camera.translation,
        target.0.blocked,
    );
    let ms = |s: f32| format!("{:.1}", s * 1000.0);
    let fill = capture
        .frames
        .settled_s
        .map_or("never".to_string(), |s| format!("{s:.2}"));
    let shown = capture
        .frames
        .shown_s
        .map_or("never".to_string(), |s| format!("{s:.2}"));
    let flight = capture.frames.flight_summary();
    let or_na =
        |f: fn(&FlightSummary) -> f32| flight.as_ref().map_or("na".to_string(), |s| ms(f(s)));
    let f = &capture.frames;
    info!(
        "capture_cost worst_tick_ms={} worst_cost_fill_ms={} worst_cost_flight_ms={} \
         mean_upload_us={:.0} uploads={} worst_sort_us={:.0} sorts={}",
        ms(f.worst_tick_s),
        ms(f.worst_cost_fill_s),
        ms(f.worst_cost_flight_s),
        f.upload_total_s * 1e6 / f.uploads.max(1) as f32,
        f.uploads,
        f.worst_sort_s * 1e6,
        f.sorts,
    );
    info!(
        "capture shown_s={shown} fill_s={fill} worst_fill_ms={} worst_flight_ms={} \
         median_flight_ms={} p99_flight_ms={} flight_frames={} \
         loaded={} meshed={} drawn={} relight_landed={} relight_stale={} mesh_landed={} \
         mesh_stale={} chunk={} camera={:?}",
        ms(capture.frames.worst_fill_s),
        or_na(|s| s.worst_s),
        or_na(|s| s.median_s),
        or_na(|s| s.p99_s),
        flight.as_ref().map_or(0, |s| s.frames),
        stats.loaded,
        stats.meshed,
        drawn.iter().count(),
        stats.landed.relight,
        stats.stale.relight,
        stats.landed.mesh,
        stats.stale.mesh,
        stats.anchor,
        camera.translation,
    );
    // Measured from what is drawn, not from what the rings say.
    let eye = camera.translation;
    let mut reach_m: Vec<(f32, f32)> = Vec::new();
    let mut held_bytes: Vec<usize> = Vec::new();
    for (quads, at) in &drawn {
        let level = quads.level() as usize;
        held_bytes.resize(held_bytes.len().max(level + 1), 0);
        held_bytes[level] += quads.gpu_bytes();
        let cell = world.cell_size_at(quads.level());
        let corners = [(0.0, 0.0), (cell, 0.0), (0.0, cell), (cell, cell)].map(|(dx, dz)| {
            Vec2::new(at.translation.x + dx - eye.x, at.translation.z + dz - eye.z).length()
        });
        reach_m.resize(reach_m.len().max(level + 1), (0.0, 0.0));
        let (near, far) = &mut reach_m[level];
        *near = near.max(corners.into_iter().fold(f32::MAX, f32::min));
        *far = far.max(corners.into_iter().fold(0.0, f32::max));
    }
    let reach: Vec<String> = reach_m
        .iter()
        .enumerate()
        .map(|(level, (near, far))| format!("{level}:{near:.0}-{far:.0}"))
        .collect();
    info!("capture_reach_m {}", reach.join(","));
    // A line of its own, so `scripts/frame-runs` keeps aggregating the one above.
    let per_level: Vec<String> = stats
        .levels
        .iter()
        .enumerate()
        .map(|(level, s)| format!("{level}:{}/{}", s.held, s.meshed))
        .collect();
    info!("capture_lod held/meshed={}", per_level.join(","));
    log_levels(
        &capture.frames,
        &stats.levels,
        &held_bytes,
        placeholders.gpu_bytes(),
    );
}

/// One line per level and kind, so `scripts/frame-runs` still sees only the lines
/// it reads.
///
/// `held_bytes` is what the Client's own meshes add up to, level 0 included,
/// and `placeholder_bytes` the buckets they share; the per-level `bytes` is what
/// the Server delivered, for levels above 0.
fn log_levels(
    frames: &FrameLog,
    levels: &[LevelStats],
    held_bytes: &[usize],
    placeholder_bytes: usize,
) {
    let at = |times: &[Option<f32>], level: usize| {
        times
            .get(level)
            .copied()
            .flatten()
            .map_or("never".to_string(), |s| format!("{s:.2}"))
    };
    for (level, s) in levels.iter().enumerate() {
        info!(
            "capture_lod_fill level={level} held={} steady={} filled_s={} meshed={} shell={} \
             shown_s={}",
            s.held,
            s.steady,
            at(&frames.level_filled_s, level),
            s.meshed,
            s.shell,
            at(&frames.level_shown_s, level),
        );
        if level > 0 {
            info!(
                "capture_lod_cost level={level} non_uniform={} meshes={} non_empty={} quads={} \
                 bytes={} gen_us={:.0} gen_max_us={:.0} gen_jobs={} gen_uniform_us={:.0} \
                 gen_uniform_jobs={} mesh_us={:.0} mesh_max_us={:.0} mesh_jobs={}",
                s.non_uniform,
                s.mesh.meshes,
                s.mesh.non_empty,
                s.mesh.quads,
                s.mesh.bytes,
                s.generate.mean_us,
                s.generate.longest_us,
                s.generate.jobs,
                s.generate_uniform.mean_us,
                s.generate_uniform.jobs,
                s.mesh_job.mean_us,
                s.mesh_job.longest_us,
                s.mesh_job.jobs,
            );
        }
    }
    info!(
        "capture_lod_pool async_threads={}",
        AsyncComputeTaskPool::get().thread_num()
    );
    let per_level: Vec<String> = held_bytes
        .iter()
        .enumerate()
        .map(|(level, bytes)| format!("{level}:{bytes}"))
        .collect();
    info!(
        "capture_lod_memory total_bytes={} placeholder_bytes={placeholder_bytes} levels={}",
        held_bytes.iter().sum::<usize>() + placeholder_bytes,
        per_level.join(",")
    );
}

fn shutter(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut capture: ResMut<Capture>,
    offscreen: Option<Res<Offscreen>>,
) {
    let elapsed_s = capture.elapsed_s(&time);
    if !capture.due(elapsed_s) {
        return;
    }
    let since_s = elapsed_s - capture.shutter_s().unwrap_or(elapsed_s);
    let path = match capture.recording {
        None => {
            capture.taken = true;
            capture.path.clone()
        }
        Some(mut recording) => {
            if !recording.due(since_s) {
                return;
            }
            let path = recording.write(&capture.path, since_s);
            capture.taken = recording.written == recording.frames();
            if capture.taken {
                info!(
                    "capture_recording frames={} fps={} late={}",
                    recording.written, recording.fps, recording.late
                );
            }
            capture.recording = Some(recording);
            path
        }
    };
    // Each frame of a recording is pending anew, so the exit waits for the last.
    capture.pending_seen = false;
    let screenshot = match offscreen {
        Some(target) => Screenshot::image(target.0.clone()),
        None => Screenshot::primary_window(),
    };
    commands.spawn(screenshot).observe(save_to_disk(path));
}

/// Quits once the screenshot entity has been captured and despawned, which is
/// how `bevy_render` signals the file is written.
///
/// The `pending_seen` latch is the whole point: `shutter` spawns through
/// `Commands`, so on that frame the entity does not exist yet and an
/// `is_empty()` test alone reads as "already finished". Exiting there writes
/// `AppExit` before the frame is presented, and the capture comes out pure
/// black — a picture of an unwritten drawable, with no sky and no UI in it.
fn exit_when_written(
    mut capture: ResMut<Capture>,
    pending: Query<(), With<Screenshot>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !capture.taken {
        return;
    }
    if pending.is_empty() {
        if capture.pending_seen {
            exit.write(AppExit::Success);
        }
    } else {
        capture.pending_seen = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_coarse_fill_waits_for_every_level_to_hold_its_extent_and_settle() {
        let level = |held, steady| LevelStats {
            held,
            steady,
            ..default()
        };
        let mut stats = StreamingStats {
            coarse_settled: true,
            ..default()
        };
        assert!(!coarse_filled(&stats), "no levels yet");
        stats.levels = vec![level(10, 10), level(0, 40)];
        assert!(
            !coarse_filled(&stats),
            "settled before level 1 queued anything"
        );
        stats.levels[1].held = 40;
        assert!(coarse_filled(&stats));
        stats.coarse_settled = false;
        assert!(!coarse_filled(&stats), "held but still meshing");
    }

    #[test]
    fn a_recording_writes_its_frames_on_time_and_numbers_them_beside_the_path() {
        let mut recording = Recording {
            for_s: 0.1,
            fps: 30.0,
            written: 0,
            late: 0,
        };
        assert_eq!(recording.frames(), 3);
        assert!(recording.due(0.0));
        assert_eq!(
            recording.write("/tmp/x/sway.png", 0.0),
            "/tmp/x/sway-0000.png"
        );
        assert!(!recording.due(0.02));
        assert!(recording.due(0.034));
        assert_eq!(
            recording.write("/tmp/x/sway.png", 0.034),
            "/tmp/x/sway-0001.png"
        );
        assert_eq!(recording.late, 0);
        recording.write("/tmp/x/sway.png", 0.1);
        assert_eq!(recording.late, 1, "frame 2 was due at 0.067 s");
        assert!(!recording.due(5.0), "all three are written");
    }

    #[test]
    fn percentiles_are_nearest_rank() {
        let v: Vec<f32> = (1..=100).map(|i| i as f32).collect();
        assert_eq!(percentile(&v, 0.5), Some(50.0));
        assert_eq!(percentile(&v, 0.99), Some(99.0));
        assert_eq!(percentile(&[7.0], 0.99), Some(7.0));
        assert_eq!(percentile(&[], 0.5), None);
    }

    #[test]
    fn frames_before_the_fill_and_during_flight_are_kept_apart() {
        let mut log = FrameLog::default();
        // Startup is ignored, then the fill's worst frame, then the fill ends.
        log.record(0.5, 0.200, false, 6.0, FILL_TIMEOUT_S);
        log.record(1.6, 0.040, false, 6.0, FILL_TIMEOUT_S);
        log.record(1.7, 0.010, false, 6.0, FILL_TIMEOUT_S);
        log.record(2.0, 0.009, true, 6.0, FILL_TIMEOUT_S);
        // The Server unsettling again during flight does not reopen the fill.
        log.record(3.0, 0.020, false, 6.0, FILL_TIMEOUT_S);
        log.record(4.0, 0.010, true, 6.0, FILL_TIMEOUT_S);
        // After the flight, frames are not flight.
        log.record(8.5, 0.500, true, 6.0, FILL_TIMEOUT_S);

        assert_eq!(log.fill_ended_s, Some(2.0));
        assert!(log.settled);
        assert_eq!(log.worst_fill_s, 0.040);
        assert_eq!(log.flight.len(), 2);
        let flight = log.flight_summary().expect("frames were recorded");
        assert_eq!(flight.worst_s, 0.020);
    }

    #[test]
    fn a_turn_sweeps_its_angle_steadily_over_the_flight_and_holds_after() {
        assert_eq!(turned_rad(360.0, 10.0, -1.0), 0.0);
        assert_eq!(turned_rad(360.0, 10.0, 2.5), 90f32.to_radians());
        assert_eq!(turned_rad(360.0, 10.0, 10.0), 360f32.to_radians());
        assert_eq!(turned_rad(360.0, 10.0, 15.0), 360f32.to_radians());
    }

    #[test]
    fn a_dive_climbs_for_the_first_half_and_comes_back_down_for_the_second() {
        assert_eq!(dive_velocity(320.0, 10.0, 0.0), Vec3::Y * 64.0);
        assert_eq!(dive_velocity(320.0, 10.0, 4.99), Vec3::Y * 64.0);
        assert_eq!(dive_velocity(320.0, 10.0, 5.0), Vec3::Y * -64.0);
        assert_eq!(
            dive_velocity(1000.0, 10.0, 0.0),
            Vec3::Y * FLY_SPEED_CEILING_MPS
        );
    }

    #[test]
    fn a_climb_is_held_to_what_the_speed_ceiling_leaves_after_the_horizontal() {
        assert_eq!(climb_m_s(60.0, 6.0, 12.0), 10.0);
        assert_eq!(climb_m_s(-60.0, 6.0, 12.0), -10.0);
        let climb = climb_m_s(6000.0, 6.0, 12.0);
        assert!(12.0f32.hypot(climb) <= FLY_SPEED_CEILING_MPS + 1e-3);
        assert_eq!(climb_m_s(100.0, 6.0, FLY_SPEED_CEILING_MPS), 0.0);
        assert_eq!(climb_m_s(0.0, 6.0, 12.0), 0.0);
    }

    #[test]
    fn shown_is_latched_at_the_first_time_it_is_true() {
        let mut log = FrameLog::default();
        log.note_shown(1.0, false);
        log.note_shown(2.0, true);
        log.note_shown(3.0, true);
        assert_eq!(log.shown_s, Some(2.0));
    }

    #[test]
    fn a_level_is_filled_and_shown_at_the_first_time_it_holds_what_it_will_keep() {
        let level = |held, meshed| LevelStats {
            held,
            meshed,
            steady: 10,
            shell: 4,
            ..default()
        };
        let mut log = FrameLog::default();
        log.note_levels(1.0, &[level(9, 3), level(0, 0)]);
        log.note_levels(2.0, &[level(10, 4), level(3, 0)]);
        // A level that drops below its count again keeps the time it first got there.
        log.note_levels(3.0, &[level(7, 2), level(10, 4)]);
        assert_eq!(log.level_filled_s, [Some(2.0), Some(3.0)]);
        assert_eq!(log.level_shown_s, [Some(2.0), Some(3.0)]);
    }

    #[test]
    fn a_level_with_nothing_to_hold_is_never_filled() {
        let mut log = FrameLog::default();
        log.note_levels(1.0, &[LevelStats::default()]);
        assert_eq!(log.level_filled_s, [None]);
        assert_eq!(log.level_shown_s, [None]);
    }

    #[test]
    fn the_camera_flies_only_between_the_fill_and_the_end_of_the_flight() {
        let mut log = FrameLog::default();
        assert!(!log.flying(1.0, 6.0));
        log.record(2.0, 0.01, true, 6.0, FILL_TIMEOUT_S);
        assert!(!log.flying(2.0, 6.0));
        assert!(log.flying(2.1, 6.0));
        assert!(log.flying(8.0, 6.0));
        assert!(!log.flying(8.1, 6.0));
    }

    #[test]
    fn a_fill_that_never_settles_times_out_and_is_not_reported_as_settled() {
        let mut log = FrameLog::default();
        log.record(2.0, 0.030, false, 6.0, FILL_TIMEOUT_S);
        assert_eq!(log.fill_ended_s, None);
        assert!(log.flight_summary().is_none());

        log.record(FILL_TIMEOUT_S, 0.030, false, 6.0, FILL_TIMEOUT_S);
        assert_eq!(log.fill_ended_s, Some(FILL_TIMEOUT_S));
        assert!(!log.settled);
    }
}
