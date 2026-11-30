# Shader-written textures the title's CPU reads (texback, the boat)

## Current state (2026-11-27, agent "boat", branch greenfield/boat)

- **Symptom:** first boat mission (START=boat): the boat sinks "like quicksand", the mission fails
  at once (maintainer play test). **Cause** (D3D12 path 895c0b8f / PR #999, README 9c184b35): the ocean's
  compute passes write height (256x256 R32_FLOAT) and displacement maps (R32G32_FLOAT) that the
  title's CPU buoyancy code samples; vkback's images are its own memory, so the CPU read stale bytes.
- **Fix, step 1 (67a5f02e, ran):** `texback.rs`: a list that reads an unordered-view slot of a
  texture of the D3D12 path's kinds (256x256 f41/f16, 64x64 f16, 128x128 f36) re-tiles it into
  its title memory at `end_list` (after `twins_to_depth`): image -> linear buffer -> detile.comp
  run backwards (runs' tiled/linear offsets swapped) into umem. GPU only, inside the list, done
  before the fences behind it. Run b2: boat floats, mission dialogue runs on at 100-220 world s.
- **Fix, step 2 (99de4b67, NOT run yet):** linear UAV textures bound in place
  (`make_linear_in_place` now takes flags & 4): no pass for the linear maps at all.
- **Open:** no baseline run on this branch's base yet (b0 was dropped when the maintainer took the GPU),
  so "fixed" rests on the maintainer's report of the base plus b2; run b3 (step 2 + main merge b089a536).

## What the console's maps are (run b2, `texback: texture written back` note)

| Kind | Console tiling | Bytes | Runs (detile) |
|---|---|---|---|
| 256x256 R32G32_FLOAT (16) | Swizzled(2) | 0x80000 | 32,768 (16 B each) |
| 256x256 R32_FLOAT (41) | Linear | 0x40000 | 256 (rows) |
| 64x64 R32G32_FLOAT | Linear | 0x8000 | 64 |
| 128x128 R16G16_UINT (36) | Linear | 0x10000 | 128 |

*Solid* (one run, but the tiling comes from the title's descriptions, not timing). So the maintainer's
"why copy, shouldn't that be in GTT?" holds for the linear ones: they can be the title's memory
(step 2). The swizzled 256x256 f16 maps can't (RADV's GFX12 optimal tiling is not the console's
GFX10 swizzle), hence the backwards detile for those.

One more 256x256 f41 texture is a **render target in an XOR mode** with unordered access, written
every frame (~120 per 5 s, counted as "texback: shader-written texture without title memory"):
no addressable layout (frame tiling `Xor`), and victory-gpu's `title_texture`/`Layout` cannot tile
it either, so the D3D12 path skips it too. Not proven the CPU never reads it; the boat floats
without it.

## Costs (b2)

~220 write-backs per 5 s window (7 textures, every frame), CPU time under 1 ms per window
(`tex: shader-written textures into title memory (texback)`); GPU time not measured (4 copies
of 256-512 KB plus a dispatch per list; small). Fps in b2 was not compared against a baseline.

## Pitfalls found

- **`tex_keys` forgets textures a copy wrote** (`gpu_wrote`): the height map gets a
  CopyTextureRegion, so its key was gone and b1 skipped it (4,800 notes). Keys now come from
  `tex_key_of` (placed key, else the object), shared with residency.rs.
- **Slot reads behind `read_hooks`** (main 2d4f44a9 era): a slot reaches `slot_read_at`'s hooks
  only if its bit is set, so `texback_slot` sets it; registration happens before `hold_new` so a
  slot shown later still counts.
- The kinds are the D3D12 path's read-watch result (run rw1). A kind the title reads that isn't
  listed would sink something else silently; VICTORY_READ_WATCH on a longer play-through would
  prove the list.

Runs: <scratch>/boat/b1 (before the key fix), b2 (fix). Run script:
<scratch>/boat/run.sh (SHOTS="<world s> ..." takes several shots).
