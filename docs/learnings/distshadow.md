# distshadow: the distant-shadow walkers' wild pointers were lost lane writes (2026-11-29)

Agent distshadow, branch greenfield/distshadow (worktree <checkout>). Data:
<scratch>/distshadow (xl/ whole-store DXIL diff, runs via merge1129/run.sh as ds-*). Check file:
<scratch>/coord/merge-checks/distshadow.md (rule-21 ISA class table).

## Current state

- **Cause: `v_writelane_b32` / `v_readlane_b32` inside per-lane branches.** CS_RTDistantShadowTrace32 (a1b20bc4) and
  ...LeakPlug32 (e8c96235) keep the traversal's node stack in lanes of v23 (writelane lanes 0-7 and 12-14, readlane with
  constant and computed lanes, overflow to LDS; a1b2 disasm 0x82c-0xf30), inside the per-lane branches at 0x138 (pixel on
  screen) and 0x7a8 (pixel needs a shadow ray). The console's writelane/readlane ignore EXEC. Our lowering keeps EXEC as
  per-lane control flow: a lane outside the branch does not run it, so a write to it was lost and `WaveReadLaneAt` of it
  undefined. Popped node pointers were garbage. *Solid* (code + card tests; census result below).
- **Not the intersect answer.** The census's `(s3 << 8) | 52` is the walker's own instance read: s[0:3] =
  `s_load_dwordx4` at top-level node + 48 when the pointer's kind is 6 (instance-node.md layout: +56 bottom root pointer,
  +60 its base in 256-byte units). A garbage node pointer of kind 6 reads any 64 bytes as an instance: census sample
  0x3de03de030 is s3 = 0x3de03de0, two half floats of a box16 node. The other samples (low byte 0x30/0x40/0x70/0xf0) are
  node fetches under such bases.
- **Fix (b33b3d1cd):** `scalar_splits` names every per-lane branch whose region holds a lane write or read by number;
  `emit` takes it wave-wide; `v_writelane_b32` takes no EXEC guard (`Lower::valu`). Parked scalars (`ir::unspill`) are
  moves before this and do not count. Both walkers: 0 -> 11 and 13 wave-wide branches. TRANSLATOR_VERSION 10.
- **scalar_splits gathers its per-block facts once** (4ec057829): cross-block scalar reads, scalar joins whose values
  differ, lane-op blocks; each region test walks those lists. Same DXIL store-wide; all 2,734 store compute shaders
  translate in 510 s instead of main's 788 s (one translate-dir per shader, 1 thread, 6 at a time, under the build
  lock; `<scratch>/distshadow/timeall.py`). *Solid.*
- **Residue, loud at run time:** 22 store programs keep per-lane branches the console runs wave-wide because the
  wave-wide form is refused (descriptor read as data 10, mask elsewhere 5, descriptor neither loaded nor built 3,
  cbuffer descriptor as data 3, waterfall compares 1); 5 are wanted by the game (CS_RaytracingResolve 0ae69044 and
  52ab310c, already refused on main; CS_AlphTransmissionPrefilterMip 2da4beb3, CS_Alpha_Schedule aab1b3c7,
  CS_ProjDecalResolve_Scalarized e4a9f58e). Cause of the descriptor refusals: resource tracking prunes descriptor
  phis by the lanes that reach the access (`resource.rs` `descriptor`/`classify`); in a wave-wide region every lane
  reaches every block. The reason travels as `HostShader::kept_per_lane` -> meta `kept_per_lane` -> vkback, which
  counts each pipeline made with such a program (umem::loud::fail). Row wavewide-desc.
- **Why up-shader-2's scalar_splits missed it:** it counted only SGPR/SCC writes; writelane writes a VGPR lane. Rule 21
  now asks for the class from the ISA; the table is in the check file (DPP/swizzle inactive sources stay open).

## Tools

- `<scratch>/distshadow/tests-shwin.sh <worktree> "<filter> --nocapture"`: the Windows-only shader tests under Proton;
  `--nocapture` shows the "ran on the hardware device" lines (without it a card part that skipped looks like a pass).
  Note: `"<filter> -- --nocapture"` makes --nocapture a filter.
- `VICTORY_WAVE_WHY=1 translate-dir <dir> <out>` prints `SCALAR-SPLITS n branches taken wave-wide` per shader.

## Measurements

- Whole-store DXIL diff vs main eb14dacc8: 936 compute shaders change (465 wanted), 0 failures (679 hold
  v_writelane, 257 only v_readlane).
- ds-g1-prison (b33b3d1cd, merge1129/runs): gate PASS, past-the-window census 0 for the whole run (main: ~150-165k
  accesses per present in the cell).
- ds-g1-boat: census 0; gate FAIL as a failed run: the run never left the opening cutscene by the gate point.
- ds-g2-boat (bin2 = branch + main 9b931d518): gate PASS; census one report of 64 accesses from a1b20bc4 at
  0xff7fffff38 in 4,680 presents (a +60 base of -FLT_MAX read as an instance; cause open). The kept_per_lane count
  named the 5 wanted residue programs.
- Prison gpuprof pair (ds-p2-fix / ds-p2-base, two frames each): frame 40.1/40.2 vs 40.7/40.5 ms serialised; RT/GI
  11.42/11.48 vs 11.62/11.29; CS_RTDistantShadowTrace32_Tiled 0.58/0.65 vs 0.00 ms (main: its dispatches measure 0 us
  in those frames while the census reports 49k wild accesses per 150 presents); CS_RaytracingResolve 2.69/2.58 vs
  2.12/2.04 (wave-wide lane branches). *Solid* for the totals (two frames per arm, one run each).
- Tools caveat: perf_event_open is refused for agents (also outside the sandbox, also boat30's perf package), ptrace
  attach too (yama 1); time with one process per shader instead.
