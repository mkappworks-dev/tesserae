# Keep the window on exit

Status: ready-for-agent
Blocked by: none

The Client never hangs after `AppExit`, whichever path wrote it: the
window's close button, Quit from the menu, the World list, a capture or a
soak. On `AppExit`, a new Client shutdown plugin keeps one extra reference to
each window for the rest of the process, so the render thread never drops
the last one. See the spec's Implementation Decisions, including the
assumption that the window still exists when `AppExit` is written.

- [ ] A headless test at the save tests' seam: without `AppExit` the test's
      own dummy handle is not kept; after `AppExit` it is. The test never
      asserts the shared `static` is empty.
- [ ] A one-line comment at `close_when_requested: false` says the exit fix
      depends on it.
- [ ] With the temporary forced-hang patch (a render-world sleep before
      `extract_windows` once it sees a `WindowClosing`; not committed), every
      exit hangs without the fix and none hangs with it.
- [ ] 50 ordinary `teleport` runs with the fix; none hits its kill timeout.
