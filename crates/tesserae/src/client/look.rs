//! The Look the World is graded by: the Game's, as the Server published it, or under `dev` a
//! `TESSERAE_LOOK=<file>` holding a `[look]` table, read again whenever it changes, which stands in
//! for a Look pack and lets a guest-code Game's Look be tuned without a rebuild.

use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use tesserae_core::look::{Look, Section};

use super::camera::FlyCamera;
use crate::content::WorldLook;
use crate::render::tonemap::Tonemapper;
use crate::session::SessionApp;

/// The Look drawn now; effects read their strengths from it.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Default)]
pub(crate) struct CurrentLook(pub Look);

/// The Game's, as published, under whatever the tuning file says.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Default)]
struct GameLook(Look);

/// A file to read the Look from instead of the Game's, and when it was last read.
#[derive(Resource)]
struct LookFile {
    path: std::path::PathBuf,
    read: Option<std::time::SystemTime>,
    look: Option<Look>,
}

pub(super) fn plugin(app: &mut App) {
    app.init_session_resource::<CurrentLook>()
        .init_session_resource::<GameLook>()
        .add_session_systems(Update, (receive, read_file, choose, grade).chain());
    #[cfg(feature = "dev")]
    if let Some(path) = std::env::var_os("TESSERAE_LOOK") {
        app.insert_resource(LookFile {
            path: path.into(),
            read: None,
            look: None,
        });
    }
}

fn receive(mut messages: MessageReader<WorldLook>, mut game: ResMut<GameLook>) {
    if let Some(message) = messages.read().last() {
        game.0 = message.0;
    }
}

/// Polled, not watched: a stat a frame is nothing, and a watcher is one more thread for a tool.
fn read_file(file: Option<ResMut<LookFile>>) {
    let Some(mut file) = file else {
        return;
    };
    let Ok(modified) = std::fs::metadata(&file.path).and_then(|m| m.modified()) else {
        return;
    };
    if file.read == Some(modified) {
        return;
    }
    file.read = Some(modified);
    let text = std::fs::read_to_string(&file.path).unwrap_or_default();
    match tesserae_mods::look_from_toml(&text) {
        Ok(look) => {
            info!("TESSERAE_LOOK: applied {}", file.path.display());
            file.look = Some(look);
        }
        Err(e) => warn!(
            "TESSERAE_LOOK {}: {e}; keeping the last",
            file.path.display()
        ),
    }
}

fn choose(game: Res<GameLook>, file: Option<Res<LookFile>>, mut current: ResMut<CurrentLook>) {
    #[allow(unused_mut)]
    let mut look = file.and_then(|f| f.look).unwrap_or(game.0);
    // `TESSERAE_DIAG_NEUTRAL_GRADE` in a `profiling` build grades nothing and keeps the effects'
    // strengths, to measure what the grade costs alone.
    #[cfg(feature = "profiling")]
    if crate::profiling::switch("TESSERAE_DIAG_NEUTRAL_GRADE") {
        look = Look {
            bloom: look.bloom,
            sway: look.sway,
            shafts: look.shafts,
            ..Look::NEUTRAL
        };
    }
    current.set_if_neq(CurrentLook(look));
}

/// The World camera's grade, with the death screen's greying on top, and the CPU tonemapper's
/// global part kept the same so the sky's pre-compensation follows the grade.
fn grade(
    mut commands: Commands,
    current: Res<CurrentLook>,
    dead: Option<Res<super::death::Dead>>,
    tonemapper: Option<ResMut<Tonemapper>>,
    cameras: Query<(Entity, Option<&ColorGrading>), With<FlyCamera>>,
) {
    let saturation = if dead.as_ref().is_some_and(|d| d.0.is_some()) {
        super::death::DEAD_SATURATION
    } else {
        1.0
    };
    let wanted = grading(&current.0, saturation);
    for (camera, now) in &cameras {
        if now != Some(&wanted) {
            commands.entity(camera).insert(wanted.clone());
        }
    }
    if let Some(mut tonemapper) = tonemapper
        && (tonemapper.exposure, tonemapper.post_saturation)
            != (current.0.exposure, current.0.post_saturation)
    {
        tonemapper.exposure = current.0.exposure;
        tonemapper.post_saturation = current.0.post_saturation;
    }
}

/// Bevy's grade for `look`, its post-saturation scaled by `saturation`.
pub(crate) fn grading(look: &Look, saturation: f32) -> ColorGrading {
    let section = |s: &Section| ColorGradingSection {
        saturation: s.saturation,
        contrast: s.contrast,
        gamma: s.gamma,
        gain: s.gain,
        lift: s.lift,
    };
    ColorGrading {
        global: ColorGradingGlobal {
            exposure: look.exposure,
            temperature: look.temperature,
            tint: look.tint,
            hue: look.hue_deg.to_radians(),
            post_saturation: look.post_saturation * saturation,
            ..default()
        },
        shadows: section(&look.shadows),
        midtones: section(&look.midtones),
        highlights: section(&look.highlights),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn the_neutral_look_grades_as_bevys_default() {
        assert_eq!(grading(&Look::NEUTRAL, 1.0), ColorGrading::default());
    }

    #[test]
    fn editing_the_look_file_changes_the_applied_look_without_a_restart() {
        let dir = std::env::temp_dir().join(format!("tesserae-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("look.toml");
        let mut app = App::new();
        app.insert_resource(GameLook(Look::NEUTRAL))
            .insert_resource(CurrentLook::default())
            .insert_resource(LookFile {
                path: path.clone(),
                read: None,
                look: None,
            });
        let applied = |app: &mut App| {
            app.world_mut().run_system_once(read_file).unwrap();
            app.world_mut().run_system_once(choose).unwrap();
            app.world().resource::<CurrentLook>().0
        };
        assert_eq!(applied(&mut app), Look::NEUTRAL, "no file yet: the Game's");
        std::fs::write(&path, "[look]\nexposure = 0.5\n").unwrap();
        assert_eq!(applied(&mut app).exposure, 0.5);
        // A later write is seen by its time; file systems keep at least a second.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&path, "[look]\nexposure = -0.25\nbloom = 0.3\n").unwrap();
        let now = applied(&mut app);
        assert_eq!((now.exposure, now.bloom), (-0.25, 0.3));
        std::fs::write(&path, "[look]\nexposure = 9\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&path, "[look]\nexposure = 9\n").unwrap();
        assert_eq!(
            applied(&mut app).exposure,
            -0.25,
            "an invalid file keeps the last"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
