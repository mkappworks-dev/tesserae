# Keep the window on exit

Status: done
Blocked by: none

The Client never hangs after `AppExit`, whichever path wrote it: the
window's close button, Quit from the menu, the World list, a capture or a
soak. On `AppExit`, a new Client shutdown plugin keeps one extra reference to
each window for the rest of the process, so the render thread never drops
the last one. See the spec's Implementation Decisions, including the
assumption that the window still exists when `AppExit` is written.

- [x] A headless test at the save tests' seam: without `AppExit` the test's
      own dummy handle is not kept; after `AppExit` it is. The test never
      asserts the shared `static` is empty.
- [x] A one-line comment at `close_when_requested: false` says the exit fix
      depends on it.
- [x] With the temporary forced-hang patch (a render-thread sleep before
      `RenderSystems::ExtractCommands` once a `WindowClosing` is extracted;
      not committed), every exit hangs without the fix and none hangs with
      it.
- [x] 50 ordinary `teleport` runs with the fix; none hits its kill timeout.
