# 01: Keep the window on exit

**What to build:** the Client never hangs after `AppExit`, whichever path
wrote it: the window's close button, Quit from the menu, the World list, a
capture or a soak. On `AppExit`, a new Client shutdown plugin keeps one extra
reference to each window for the rest of the process, so the render thread
never drops the last one. See the spec's Implementation Decisions.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] A headless test at the save tests' seam: without `AppExit` no window
      is kept; after `AppExit` the window is kept.
- [ ] With the temporary forced-hang patch (render-world sleep before
      `extract_windows`, not committed), every exit hangs without the fix
      and none hangs with it.
- [ ] 50 ordinary `teleport` runs with the fix; none hits its kill timeout.
