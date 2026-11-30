//! Keeps every window alive past `AppExit`.
//!
//! On exit Bevy 0.20.1 clears the ECS world without the extra frame its own
//! `despawn_windows` relies on, so the render thread can end up dropping the
//! last reference to a winit window. On macOS that drop waits for the main
//! thread, which is waiting for the render thread, and the process never
//! exits. A reference held in a `static` is never dropped, so the OS reclaims
//! the window when the process ends instead.
//!
//! This relies on the window still existing when `AppExit` is written; see
//! `close_when_requested` in `main.rs`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use bevy::app::OnAppExitSystems;
use bevy::prelude::*;
use bevy::window::{ExitSystems, RawHandleWrapper};

static KEPT: Mutex<Vec<RawHandleWrapper>> = Mutex::new(Vec::new());

fn kept_windows() -> MutexGuard<'static, Vec<RawHandleWrapper>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Last,
        keep_windows.in_set(OnAppExitSystems).after(ExitSystems),
    );
}

fn keep_windows(mut exit: MessageReader<AppExit>, windows: Query<&RawHandleWrapper>) {
    if exit.is_empty() {
        return;
    }
    exit.clear();
    kept_windows().extend(windows.iter().cloned());
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroIsize;

    use bevy::window::WindowWrapper;
    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
        Win32WindowHandle, WindowHandle,
    };

    use super::*;

    /// A window handle that is only ever compared, never used. Holds the number, not the
    /// `RawWindowHandle`, which is neither `Send` nor `Sync`.
    struct FakeWindow(NonZeroIsize);

    fn raw(id: NonZeroIsize) -> RawWindowHandle {
        RawWindowHandle::Win32(Win32WindowHandle::new(id))
    }

    impl HasWindowHandle for FakeWindow {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // SAFETY: nothing dereferences the handle.
            Ok(unsafe { WindowHandle::borrow_raw(raw(self.0)) })
        }
    }

    impl HasDisplayHandle for FakeWindow {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Ok(DisplayHandle::windows())
        }
    }

    fn kept(raw: RawWindowHandle) -> bool {
        kept_windows()
            .iter()
            .any(|window| window.get_window_handle() == raw)
    }

    #[test]
    fn the_window_is_kept_once_the_app_exits() {
        // Distinct from any other test's handle: `KEPT` is shared by the whole binary.
        let id = NonZeroIsize::new(0x5e1f_0001).unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, crate::window_plugin(), plugin));
        let wrapper = RawHandleWrapper::new(&WindowWrapper::new(FakeWindow(id))).unwrap();
        app.world_mut().spawn(wrapper);

        app.update();
        assert!(!kept(raw(id)), "kept before AppExit");

        app.world_mut().write_message(AppExit::Success);
        app.update();
        assert!(kept(raw(id)), "not kept after AppExit");
    }
}
