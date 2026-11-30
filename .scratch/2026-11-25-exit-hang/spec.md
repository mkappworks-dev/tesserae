Status: ready-for-agent

# The game can hang on exit on macOS

Found while measuring the colour, art and light branch. The exit path is the
same on `main` (0b03c594); the cause lies in Bevy 0.20.1's shutdown, not in
Tesserae's own systems.

## Problem Statement

Rarely, after the Client writes `AppExit`, the window goes away but the
process never exits. About 1 in 55 confirmed runs on the colour branch, 2 in
8 in one series of 60 s `teleport` runs; `main` went 0 in 19, which does not
show it immune at that rate. A player who quits has to force-quit the game,
and capture and benchmark runners only finish because they kill the process
on a timeout.

Two threads wait on each other (stack samples, see Further Notes):

- The main thread is in winit's exit, clearing Bevy's ECS world. Dropping
  `RenderAppChannels` makes it wait for the render thread to hand the render
  app back.
- The render thread is in that frame's extract. Removing the closed window's
  `(ExtractedWindow, RawHandleWrapper, SurfaceData)` drops the last reference
  to the winit `Window`. On macOS a window must be destroyed on the main
  thread, so winit queues the drop on the main dispatch queue and waits.
  Nothing services that queue.

Bevy already guards against the render thread holding the last reference:
on `AppExit`, `bevy_winit` keeps the window for one more frame so that the
main thread drops it. On exit there is no next frame. Winit's `exiting`
clears its windows and clears the ECS world straight away, so whenever the
main thread lets go before the render thread has extracted the
`WindowClosing`, the render thread does the last drop. No upstream fix
exists, on Bevy `main` or in any release.

## Solution

When the Client writes `AppExit`, Tesserae keeps one extra reference to each
window for the rest of the process. The render thread then never holds the
last reference, never asks the main thread to destroy the window, and the
two threads cannot wait on each other. macOS reclaims the window when the
process ends, milliseconds later.

The deadlock is also reported to Bevy, so that the workaround can go once a
Bevy release fixes it.

## User Stories

1. As a player, I want the game to quit when I close its window, so that I
   never have to force-quit it.
2. As a player, I want "Quit" from the menu to end the process every time,
   so that the game does not linger in the Dock.
3. As a player on the World list, I want closing the window there to end the
   process, so that leaving before a World session behaves the same.
4. As a developer running a capture, I want the game to exit once the
   screenshot is written, so that the capture runner does not wait on a kill
   timeout.
5. As a developer running a soak, I want the soak's `AppExit` to end the
   process, so that soak results are not lost to a hang.
6. As a developer benchmarking a branch, I want every run to exit by itself,
   so that a hang is never mistaken for a slow run or retried by hand.
7. As a developer, I want the fix in one place, so that a new exit path is
   covered without remembering a ritual.
8. As a developer, I want a test that fails if the window is not kept on
   `AppExit`, so that a refactor cannot silently drop the workaround.
9. As a developer, I want the deadlock reproducible on every run, so that
   the fix is proven rather than inferred from a rare race.
10. As a developer upgrading Bevy, I want to know which Bevy issue tracks
    the root cause, so that I can tell when the workaround can be removed.
11. As a Bevy user elsewhere, I want the deadlock reported with its cause,
    so that the open hang reports upstream get a diagnosis.

## Implementation Decisions

- A new Client shutdown plugin owns the workaround. No existing module owns
  window shutdown; the ten places that write `AppExit` (capture, soak, the
  World list three times, launch, opening a World three times, the profiling
  monitor) stay unchanged.
- One system runs in `Last`, in Bevy's `OnAppExitSystems` set and after
  `ExitSystems`, so it runs after every `AppExit` writer, Bevy's own
  included, and before the app exits. When it sees `AppExit`, it clones each
  window's `RawHandleWrapper` into a `static`.
- The fix relies on the window entity still existing when `AppExit` is
  written. It holds today because the window plugin sets
  `close_when_requested: false`, Tesserae never despawns its window, and
  every writer runs in a schedule before `Last` (`PreUpdate`, `Update`, or
  the fixed schedules for Save & Quit). A future writer in `Last` must run
  before `OnAppExitSystems`. If a change ever lets Bevy
  close the window first, its exit check writes `AppExit` with no window left
  to keep, and the hang returns with no test failing. The code says so at the
  `close_when_requested` setting.
- A `static`, not a resource: a resource is dropped by the same ECS-world
  clear that races the render thread, and Rust never drops a `static`.
  A `static` also lets a test read what was kept, which `mem::forget`
  would not.
- All platforms, not only macOS: one code path, tested everywhere. Elsewhere
  the only effect is that the window is not destroyed a few milliseconds
  before the process ends. A one-line comment gives the macOS reason.
- Rejected: a two-phase quit (close the window, wait frames, then exit)
  touches every exit path, changes what the player sees, and still races if
  the render thread lags. Turning off pipelined rendering is a build-time,
  whole-session choice that slows every frame, or makes capture timings
  unrepresentative if done for capture only.
- Capture and benchmark runners keep their kill timeouts as a guard against
  other hangs.
- No change to the Server, the WIT contract or `tesserae-core`; no
  architectural invariant is touched.

## Testing Decisions

- One headless test at the existing Client seam used by the save tests:
  `MinimalPlugins`, the window plugin, write a message, update, assert. It
  spawns a window entity whose `RawHandleWrapper` is built from a dummy
  window handle. Without `AppExit` that handle is not kept; after `AppExit`
  the `static` holds it. The `static` is shared by every test in the binary,
  so the test looks for its own handle and never asserts the `static` is
  empty. It tests behaviour through messages, not the system's internals,
  and it cannot prove the deadlock is gone.
- The deadlock itself is proven on the real game binary with a temporary,
  uncommitted patch. Extract runs on the main thread and only queues the
  window removal; the render thread applies it in `ExtractCommands`. So an
  `ExtractSchedule` system flags a `WindowClosing` (the render world cannot
  see `AppExit`, but that message is extracted on exit), and a `Render`
  system before `RenderSystems::ExtractCommands` sleeps 500 ms when the flag
  is set. The main thread then always reaches the ECS-world clear first.
  Without the fix every exit hangs; with it none does.
- Then 50 ordinary `teleport` runs, none of which may hit its kill timeout.

## Out of Scope

- Fixing Bevy or winit. The fix belongs upstream; Tesserae reports it.
- Removing the kill timeouts from the capture and benchmark runners.
- Other shutdown hangs, such as a non-send resource in the render app (Bevy
  #12912), unless they show up in the 50 runs.

## Further Notes

- Reproduction: `teleport` fixture, release `profiling`, offscreen
  2560x1440, `TESSERAE_SCREENSHOT_FLY_S=62`, under host load.
- Untracked evidence: `/tmp/colour-exit-hang/` (`evidence/hang-sample-1.txt`,
  `evidence/hang-sample-2.txt`, `evidence/hang-native.log`; runner `hang.py`,
  which samples the game if it outlives its screenshot by 40 s; `caffeinate
  -i` forks, so sample the child pid).
- Upstream: no Bevy issue covers this path. Bevy #23838 (0.19) added the
  one-frame guard that exit skips; #25722 (0.20) pumps Bevy's main-thread
  executor while `RenderAppChannels` drops, but not the macOS main queue.
  #24035 (open, "App hang on AppExit", 0.18.1, macOS Metal) is possibly
  the same deadlock without a diagnosis.

## Comments

### 2026-11-25 — upstream report draft (for Bevy, posted by the maintainer)

Post at <https://github.com/bevyengine/bevy/issues/new/choose> as a Bug
Report. The forced repro below is confirmed (2026-11-29 entry).

Title: `macOS: hang on AppExit when the render thread drops the last winit
Window (pipelined rendering)`

````markdown
## Bevy version

0.20.1 (also checked: `main` has the same code in `bevy_winit`
`despawn_windows` and `WinitAppRunnerState::exiting`). winit 0.30.13.

## System

macOS 27.2, Apple M5, Metal. `DefaultPlugins` with
`PipelinedRenderingPlugin`.

## What you did

Wrote `AppExit::Success` while a window was open.

## What went wrong

Rarely (about 1 in 55 runs here), the process never exits. Stack samples
show two threads waiting for each other:

- Main thread: `winit_runner` → `ApplicationDelegate::internal_exit` →
  `World::clear_all` → `<RenderAppChannels as Drop>::drop`, parked waiting
  for the render app to come back.
- Render thread: `ExtractSchedule` → `extract_windows` → `apply_deferred` →
  `remove::<(ExtractedWindow, RawHandleWrapper, SurfaceData)>` →
  `winit::Window::drop` → `run_on_main` → `dispatch_sync` to the main queue,
  which nothing services.

## Additional information

`despawn_windows` already guards against this: on `AppExit` it moves the
`WindowWrapper`s into a `Local` so the last `Arc` drops on the main thread
next frame (#23838). On exit there is no next frame: `exiting()` clears
`WINIT_WINDOWS` and calls `world.clear_all()`. If the main thread drops its
references before the render thread runs that frame's `WindowClosing`
extract, `RawHandleWrapper::_window` in the render world holds the last
`Arc`, and the drop happens on the render thread.

#25722 keeps the `MainThreadExecutor` running during
`RenderAppChannels::drop`, but not the GCD main queue, so it does not cover
this.

Forced repro: extract runs on the main thread and only queues the window
removal, which the render thread applies in `RenderSystems::ExtractCommands`.
Flag a `WindowClosing` from an `ExtractSchedule` system, and in a `Render`
system ordered before `RenderSystems::ExtractCommands` sleep ~500 ms when
the flag is set. The main thread then always reaches `clear_all` first, and
the app hangs on every exit (5 of 5 here; 0 of 5 with our workaround).

Possible fixes: drop `windows_to_drop` only after the render app has been
received back in `RenderAppChannels::drop`, or keep the window `Arc`s alive
until after `clear_all`.

Workaround we ship: on `AppExit`, clone the window's `RawHandleWrapper` into
a `static` so the render thread never holds the last reference.

Possibly the same as #24035.
````

### 2026-11-29 — ticket 01 verified

On `bce1c88a`, release `profiling`, `teleport` fixture:

- Forced repro, 3 s fly: without the fix 5 of 5 exits hung, each sample the
  original deadlock (main thread in `RenderAppChannels::drop`, render thread
  in winit's `run_on_main`); with the fix 0 of 5. A first attempt slept in
  `ExtractSchedule` and hung 0 of 5 without the fix: that schedule runs on
  the main thread, so the delay must sit before `ExtractCommands`.
- 50 runs with the fix, 62 s fly, 12 busy loops for host load (load 20-22,
  above the 12-18 of the original hangs): 50 exited by themselves, none hit
  the 40 s kill timeout.
