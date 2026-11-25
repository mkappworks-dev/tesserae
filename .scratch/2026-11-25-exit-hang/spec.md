Status: ready-for-agent

# The game can hang on exit on macOS

Found while measuring the colour, art and light branch. The exit path is the
same on `main` (0b03c594); the cause lies in Bevy 0.20.1 and winit, not in
Tesserae's own systems.

## Problem Statement

Rarely, after the window closes, the process never exits. About 1 in 55
confirmed runs on the colour branch, 2 in 8 in one series of 60 s `teleport`
runs; `main` went 0 in 19, which does not show it immune at that rate.

Two threads wait on each other:

- The main thread clears the World and, dropping `RenderAppChannels`, waits
  for the render thread to hand the render app back.
- The render thread is in that frame's extract. Removing the closed window's
  `(ExtractedWindow, RawHandleWrapper, SurfaceData)` drops the last winit
  `Window`, which on macOS must be destroyed on the main thread: winit queues
  it on the main dispatch queue and waits, and nothing services that queue.

It needs the exit to land while the render thread is extracting, so a heavier
render frame likely makes it likelier (inferred, not measured).

## Reproduction

`teleport` fixture, release `profiling`, offscreen 2560x1440,
`TESSERAE_SCREENSHOT_FLY_S=62`, under host load. Untracked evidence:
`/tmp/colour-exit-hang/` (`evidence/hang-sample-1.txt`,
`evidence/hang-sample-2.txt`, `evidence/hang-native.log`; runner `hang.py`).

## Possible fixes

- Close the window, and let a frame pass, before the app exits.
- Turn off pipelined rendering on the way out, or for capture runs.
- Report upstream to Bevy and winit.

## Acceptance

- [ ] The deadlock avoided on Tesserae's side or fixed upstream, with a test
      or a repeatable run that exits cleanly every time (e.g. 50 runs).
- [ ] Capture and benchmark runners no longer need a kill timeout.

## Comments
