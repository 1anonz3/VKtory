# XOR swizzle modes (`_X`, `_T`) on vkback (tex-xor, 2026-11-27)

## Current state

- **XOR textures are not the cause of the garbled in-game textures.** Every XOR texture the title makes
  (capture rec5) carries a render-target, depth or UAV flag: the host renders it. None is filled by the
  title's CPU, DMA or streaming. Expected on-screen effect of an XOR fill: 0 textures.
- vkback now has the `SW_64KB_R_X` address equation (DexNom 570a941e tables, victory-formats `xor.rs`)
  and fills R_X textures *without* a GPU-written flag from title memory (`VKB_XOR_DETILE`, default on).
  Branch `greenfield/tex-xor` (15a573a0, b747fd59, 5f0b971b) on top of greenfield/tex-fork ec05cb08.
- Not proven in play: the census comes from a 3-present capture (rec5, 2026-11-25); the live logs (n19,
  vram/m1, boat/b2) only count XOR textures (684-692, constant after load) and show 27-34 examples, all
  render-target or depth sized and formatted. The next run's summary line settles it (see "Verify").

## Census

`frame-textures <capture> --present 3 --xor-mem [--dump DIR]` (greenfield/frame, 5f0b971b), capture
`$VKTORY_DATA/captures/rec5` (the only one; 3 presents):

- 650 textures referenced; 137 in XOR modes: 121 `SW_64KB_R_X` (27), 16 `SW_64KB_Z_X` (24). No `_T`,
  `S_X`, `D_X`, no 4 KiB XOR.
- **0 of 137 not host-written.** Flags: 0x300001/0x300005/0xc00001/0xc00005 (RT, RT+UAV, plus console
  high bits) for R_X, 0x..02 (DS) for Z_X. All are resource objects with an address; no placed view
  (resource words without an object) is XOR, here or in the live logs' examples.
- Formats (DXGI): 2, 3, 10, 16, 17, 24, 26, 28, 29, 34, 35, 41, 42, 49, 51, 54, 56, 57, 61, 62, 86, 87,
  115 colour; 19, 39, 118 depth. Sizes: mostly 2560x1440 / 1280x720 / 640x360 / 320x180 (screen chain),
  3840x2160, 15360x180, 4096x3640, 4096x4096 R8 (4 mips), 2048x2048 RG8 (8 mips), 1024..64 squares.
  Some have mip chains (outside the equation's scope; all are RT+UAV, GPU-generated).
- 28 XOR textures have non-zero title memory under them at the window end (the host renders into its own
  image, so title memory there only changes by the title's CPU/copies or by reuse). Through the R_X
  equation none of it is a picture (PGMs in <scratch>/texxor/xormem): leftovers of reused memory, not
  title-authored contents.
- Live: `texture without contents (render target or depth in an XOR swizzle mode)` 671-675 notes in n19;
  the summary's `xor 692` is that count. No flags were logged, hence the new counters.

## The equation (victory-formats `xor.rs`)

- From dexnom/main 570a941e (`render_xor_pattern`, `render_xor_offset`): per x/y coordinate bit, the
  in-block byte offset it toggles, for Series X (32 pipes / 8 packers) and Series S (8 / 4), 2/4/8-byte
  elements. Address = block index * 64 KiB + ox[x mod 2^n] ^ oy[y mod 2^m]: the coordinate bits above the
  block also toggle in-block bits (pipe XOR). Low 4 address bits are x bits only: 16-byte runs.
- Block shape: 64 KiB of elements, the odd bit to the width (2 B 256x128, 4 B 128x128, 8 B 128x64). Derived
  here independently; the fork's addrlib hashes (FNV-1a of every address, 256x256 and 513x357, all six
  console/element pairs) match, so shape and pitch agree with the fork's Layout.
- Scope: 2D, one layer, one mip, one sample, uncompressed. Not covered: `Z_X` (depth), `S_X`/`D_X`, `_T`,
  4 KiB `R_X`, R_X mip chains, MSAA, 1- and 16-byte elements. The rec5 census has R8 (1 B) and RGBA32
  (16 B) R_X targets: a title-filled one of those would show the new note kind (below).
- No independent check against addrlib itself (no Mesa source on disk); the console's GB_ADDR_CONFIG is
  the fork's claim. Proof would be: an R_X texture the title fills, detiled to a correct picture.
- vkback assumes Series X (`SERIES_S` const in frame tiling.rs): the PE side picks the console.

## References

- origin victory-gpu texture.rs:796 `staging`: "texture contents in an XOR mode not uploaded" (every XOR
  mode; = `VKB_XOR_DETILE=0`).
- dexnom victory-gpu texture.rs:1560 `staging`: stages a single-sample, addressable layout ("some render-XOR
  layouts satisfy both"); resource.rs:3097 test: "host render targets never stage title data". vkback
  mirrors both guards (frame texture.rs, `GPU_WRITTEN`).
- No other fork has XOR addressing (`git grep render_xor|xor_pattern|pipe_xor` over crates/ on origin,
  fxceless, trustno1, avatarmanz, slaktarn, belobug main/a-publier/rx9070xt: none; belobug's remote no
  longer fetches, "Repository not found", so its refs are as of the last fetch). fxceless 3461f52f (GPU
  detile prelude) logs MB by swizzle mode, no XOR equation.

## Follow-ups (not done)

- **texback on XOR targets:** parity.md's texback row says "XOR-mode targets not covered (as on the D3D12
  path)". With this equation, texback (greenfield/boat 67a5f02e) can re-tile R_X targets the title's CPU
  reads back. Worth it only if a run shows an R_X target read by the CPU.
- `Z_X` and R_X mip chains need more of addrlib's equations (`Addr2ComputeSurfaceAddrFromCoord`); only if
  the new note kind fires.

## Verify (combined run, no own script)

Grep vk.log, last summary block:
- `tiling: ... xor N (from title memory M)`: M = XOR textures filled through the equation. Expected 0
  (census). N the old 684-692.
- issues list: `texture without contents (XOR swizzle mode without an address equation, not GPU-written)`:
  expected absent. Present = a title-filled XOR texture with no equation (format/size in the example).
- `CPU detile errors invalid A unsupported B too small C (first ...)`: the formerly silent `.ok()` drop in
  live.rs `provide`. Non-zero `too small` before ec05cb08 would have been the held-texture bug; with it, any
  count names a texture that fell back to the GPU fill.
- A/B: `VKB_XOR_DETILE=0` only matters if M > 0.
