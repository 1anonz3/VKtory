# vkback present: into the title's own window

*Merged 2026-11-29 (merge-1129): `VKB_PRESENT_BLIT` removed (its removal condition, the maintainer's look, met by the test-1129b play test); the blit stays only where the area filter does not apply.*

## Current state (2026-11-27)

- Done and in greenfield/main (c51a0cb4): vkback presents into the title's own Wine window
  through a child X window on its own xcb connection; input stays Wine's. One window, picture
  and keyboard proven (runs n1, n2, c1).
- Limits: winex11 only (no Wayland); shadow mode (`VICTORY_VKBACK=1`) shows nothing from vkback.
- Open: `present: window show` costs about 2 ms of renderer time per present (not looked into);
  window shots stalled the renderer (perf-spikes.md); *fixed 2026-11-29 (fastshot):* present/shot.rs, 12-37 us per shot.

Branch `greenfield/present-game-window` (2026-11-27). Code: `greenfield/vkback/src/present.rs`,
`present/xcb.rs`, victory-gpu `vklive.rs` (`send_window`), victory-hle `lifecycle.rs` (the hook
reports the title's top-level window).

## How it works

- **winex11 keeps each HWND's X window in the window property `__wine_x11_whole_window`.**
  *Solid* (Proton experimental_11.0 winex11 window.c `whole_window_prop`, set in
  `create_whole_window` and removed in `destroy_whole_window`; the string is in Proton
  Experimental 11's winex11.so). The PE side reads it with `GetPropW` and hands it over with
  `OP_LIVE_WINDOW` (30): at the first present, then once a second (winex11 makes the whole
  window again on some style changes). There is no client-window property in Wine 11.
- **We mirror winex11's Vulkan client window.** Wine's own Vulkan surface is a child X window
  of the whole window (init.c `x11drv_client_surface_create` -> window.c `create_client_window`:
  bit/win gravity NorthWest, backing store NotUseful, border 0, no input mask, placed at
  client - visible offset). vkback makes the same kind of child on a connection of its own
  (`xcb_connect(NULL)`, the process's DISPLAY), at (0,0) with the whole window's size, and
  puts the swapchain on it. It watches the whole window with StructureNotify (each client has
  its own event mask on a window) to follow its size, see minimise (unmap) and destroy.
- **Input stays Wine's.** The child selects no input, so the X server sends keys and the
  mouse on to the whole window, as for winex11's own client window.
- **xcb, not Xlib.** *Solid* (winex11 x11drv_main.c `error_handler`/`ignore_error`): Xlib's
  error handler is process-wide, winex11 installs its own, and it passes errors on displays it
  doesn't know to Xlib's default handler, which exits the process. One BadWindow on our own
  Xlib display (a resize racing a destroyed game window) would end the title. On an xcb
  connection errors are events we read; vkback counts them and logs each kind once. umem's
  instance enables `VK_KHR_xcb_surface` for this.
- **Whole window = client area here.** *Solid* (run n1): the title window's client was
  2560x1414 when created, the whole window 2552x1406 a moment later (mid-maximise), then the
  window manager set it to 1880x1052 and later 2520x1412; the presenter followed each change
  ("the game window is now WxH; swapchain made again"). With a decorated, managed window
  winex11's visible rect is the client rect, so a child at (0,0) covering the whole window covers
  the client area. A Wine-drawn frame (an undecorated window with WS_CAPTION) would be covered
  too: not seen with this title.
- **GetGeometry on a gone window gives BadDrawable (9), not BadWindow (3).** *Solid*
  (unit test `present::xcb::tests::real_events_decode`, against the X server).
- **A top-level window's resize goes to the window manager.** *Solid* (same test): a
  ConfigureWindow on a child of the root is redirected (SubstructureRedirect) and not applied.
  Our child sits one level down in Wine's window, so it is resized directly.

## Limits

- **Only winex11.** Under winewayland `__wine_x11_whole_window` is never set; the PE side logs
  once that nothing can be shown. Wayland support is out of scope.
- **Shadow mode (`VICTORY_VKBACK=1`) shows nothing from vkback**: the D3D12 path's DXGI swap
  chain owns the title's window there, and no window is sent. `VKB_LIVE_SHOT` needs a
  presenter, so it does not work in shadow mode either.
- In standalone there is no DXGI swap chain at all (`queue.rs` skips the host present when
  `standalone_present()`; no "presenting to a window" line in standalone logs), so nothing else
  presents into the window.
- A resize waits for the device to go idle (`recreate`): without
  `VK_EXT_swapchain_maintenance1` only that says the old swapchain's images are done. Rare
  (maintainer resizes), so not worth more yet.

## Measured (2026-11-27, intro and first cutscene, same driver, b1 = main-cpu, n1 = this branch)

| | b1 (own 1280x720 window) | n1 (game window, 1880x1052 then 2520x1412) |
| --- | --- | --- |
| presents per second, 40-100 s | 17.0 | 17.6 |
| present -> shown (renderer), median / p90 | 2.7 / 7.0 ms | 3.1 / 8.6 ms |
| present to present, median | 33.4 ms | 33.4 ms |

*Inconclusive* (one run each): the small rise in present cost fits the larger blit (3.9x the
pixels). The multi-second present spikes in both runs are `VKB_LIVE_SHOT` readbacks (the shot
waits for its fence and writes the PPM on the renderer thread), not the window.

## Proof runs (<scratch>/window/)

- **One window.** *Solid* (n1, n2): `_NET_CLIENT_LIST` holds only the title's Wine window
  ("Americas", 0x1e00001) at 42/75/100 s; on main-cpu (b1) there was a second one,
  "VIctory vkback (live) | frame ...". The maintainer watched n1 and confirmed the picture is in the
  game window.
- **The picture is in the game window.** *Solid*: `import -window 0x1e00001` (X GetImage of
  the Wine window) at 75 s shows the title's cutscene: `n1/xwin-75.png` (world draws, up to
  7358 draws/frame).
- **Keyboard through X reaches the title.** n2: no keys file; `tools/xkey.py` sent Return
  (XSendEvent, propagate) to our child window every 4 s from 30 to 70 s, with one synthetic
  FocusIn first; the game window was the active window throughout (`_NET_ACTIVE_WINDOW`
  0x1e00001). The title went from the intro (44 s) into the cutscenes (77 s, 100 s), as b1 did
  with the keys file. *Solid*: control run c1 (same build, no input at all) stayed on the
  account picker screen at 44, 77 and 100 s, so the X-sent keys moved the title on.

## Open

- Shadow mode has no vkback picture (see Limits); fine while standalone is the target.
- The Bink intro shows green (`n1/shot-1`), in b1 too: not a present issue (gf-bink's work).
- `present: window show` costs about 2 ms of renderer time per present in both builds
  (120-140 ms per 60 presents); not looked into.

## Downscale into the window: area filter (present-scale, 2026-11-29)

- The title presents 3840x2160 `R8G8B8A8_UNORM` (SDR, display-encoded values; the swapchain is `B8G8R8A8_UNORM`,
  `SRGB_NONLINEAR`). Window 1880x1052 in the runs (letterbox 1870x1052, shrink 2.05x); the old one-tap bilinear
  `vkCmdBlitImage` skips source pixels at any shrink above 2x (broken chain-link wires, shimmering foliage).
- Now (greenfield/present-scale, `present/scale.rs`, `shaders/present_scale.comp`): compute AREA (box) filter in linear
  light (sRGB decode, coverage-weighted average, encode) into an intermediate RGBA8 STORAGE image sized to the letterbox,
  then a 1:1 (NEAREST) blit into the swapchain image and the held copy. Same size, an enlargement, an unsampleable source
  or `VKB_PRESENT_BLIT=1` keep the bilinear blit. Float sources are averaged as already linear (none presented so far).
- Cost (timestamps around barrier wait, dispatch and copies, logged every 256 presents): filter 0.09-0.23 ms (GPU clock
  dependent), old blit 0.034 ms.
- Proof: the raw source dump (`shot-N.src.bin`; since fastshot 2026-11-29 only on request, `touch <run>/shot.src`) reproduces both pictures offline (<scratch>/pscale/offline.py): the
  game's shot equals the numpy area filter to 1 8-bit step (mean 0.000), the blit run equals the numpy bilinear (mean 0.02).
  So the A/B is on the exact same frame; crops in <scratch>/pscale/*.png.
- Overlay (compile line) frames did not occur in any present-scale run (stalls stay under the 200 ms threshold even with a
  cold RADV cache), so the overlay's compose over the filtered held copy was not seen on screen; the held copy itself is
  filled every frame (keep is on by default) and ran clean under VK_LAYER_KHRONOS_validation.
