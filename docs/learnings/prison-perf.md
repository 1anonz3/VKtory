# prison-perf: the prison's frame attributed to what it renders (row 6p, 2026-11-29)

Branch greenfield/prison-perf 5998548cc (tool only), runs <scratch>/prison-perf/runs/{p1,b1}
(prison, boat deck; main b8ce2e9ce; other agents' load on the PC, so these are comparisons, not absolute numbers).

## Current state

- **The prison and the boat are both GPU-near-bound now.**
  - **Prison:** GPU busy 45.5 ms a present (81 %, sysfs 85 %).
  - **Boat:** 34.7 ms (83 %).
  - **CPU:** no thread is saturated. The renderer runs at 70 % of a core and the busiest title thread at 26-40 %.
- **Why the prison frame is ~14 ms longer than the boat's** (55.9 vs 42.0 ms):
  - ~11 ms more GPU work per present.
  - The title delivers its batches later: the renderer waits 11.8 vs 3.2 ms a present for the title's batch.
  - The title PE heap sync takes 28-31 vs 23-24 ms a frame (96k vs 80k records mirrored).
- **Characters cost ~16 % of GPU op time in the prison** (5.6-6.3 ms serialised in ~4.5k ops), against 8 % on the boat.
  With their BVH refit they come to ~23 %.
  - The biggest single item is the close-up's strand hair, ~2.8 ms (VS_HairStrandGeometry raster 0.89 ms in 35 draws,
    plus InterpolateStrands / SolvePerVertConstraint / VisHair sim ~1.9 ms in ~700 dispatches).
  - Skinning compute is 0.85 ms in 770 mostly sub-us dispatches. Ped gbuffer, prepass and shadow draws add ~2.2 ms
    together. Subsurface is negligible.
- **"No pass dominates" still holds.**
  - The largest pass is the BVH refit of skinned geometry (pass after the ped skinning: 64 BLAS refits, 16 at a time,
    3.75 ms serialised).
  - f22a76fc costs 1.09 ms. It is no longer the costliest dispatch: CS_RaytraceVBuffer_RayBinning takes 1.11 ms.
- **The title's BVH builder is translated ~5x larger than the console's code, with a waterfall loop per buffer
  access.** *Solid, ISA counts.*
  - Console RefitBVH4 / ReloadTriangles / ConstructBVH4: 0 waterfall loops, 2-4 s_loads.
  - Ours (main translate-dir, ACO): 241 / 391 / 257 loops, each with `s_wait_loadcnt 0`, ISA 4.8-5.1x.
  - The builder's buffers come from root descriptors (GPU addresses). The translation looks up a directory page per
    lane and per access. The builder also writes (SCOPE_DEV), so memflat's read-only shortcut does not apply.
  - Builder total: ~5 ms serialised in the prison, ~3.7 ms on the boat.
  - **What a fix would save is not measured** (next step: offline radvstats variant, then a gpuprof A/B).
- **vkback does not put a full barrier between consecutive dispatches.** Precise sync is the default (sync.rs
  `pre_op_precise`).
  - Prison: 999 barriers a present for 14,655 ops, 712 of them the title's own.
  - Boat: 1,064 for 8,678 ops.
  - Our own ~273 a present are the same in both scenes.
  - Of each 16-wide refit batch, one dispatch does the work and 15 take 0.2 us.

## The title's shader names are in the containers

Every console container carries its entry name as a NUL-terminated string. Examples: `MSNC_VS_TransformSkin_eb34a03f_Wrapped`,
`PS_DeferredPedTexturedNC_...`, `CSComputeSkinningPedBlendShapesSecMotionVelocity_...`, `CS_InterpolateStrands_...`.

The title's BVH builder (Microsoft XboxBvhBuilder) has no entry name, only its .pdb path: RefitBVH4, CopyForBVHUpdate,
ReloadTriangles, ConstructBVH4, FindTreelets, SplitInstances, Bitonic*/Radix* sorts. 19,115 of 19,118 containers get a
name this way (`greenfield/tools/gpuprof/names.py`).

Character classes:
- **mesh/vertex:** names with Skin / skinned / PreSkin / Ped.
- **pixel:** names with Ped / Hair.
- **compute:** CSComputeSkinning*, CS_PedStandardSkinning_*, and the strand sim (InterpolateStrands, SolvePer*,
  VisHair, PreSkinSim*, UpdatePosePosition).

## Prison minus boat (two profiled frames each, serialised)

| | prison | boat | difference |
|---|---|---|---|
| op time / ops | 37.5 ms / 14.7k | 30.6 ms / 10.5k | +6.9 ms / +4.2k |
| characters | 5.95 ms / 4.5k ops | 2.34 ms / 1.65k ops | +3.6 ms (hair/cloth sim +1.5, gbuffer +0.8, skinning +0.5, prepass +0.5, shadow +0.25) |
| RT / GI compute | 10.1 | 8.2 | +1.9 |
| BVH build (TLAS) | 2.0 | 1.2 | +0.8 |
| BVH refit | 3.0 (64 BLAS) | 2.5 (6 BLAS) | +0.4: cost goes with mesh size, not count |

## Tiers (maintainer's order 2026-11-29: our overhead, then translation quality, then hand-made replacements)

- **Tier 1, our overhead:**
  - Barriers are not the issue (above).
  - The title-side heap sync is: +5 ms a frame with the characters' extra table writes. Its fix, heapsync-loose.patch,
    waits on the refill bound (cpu-perf-1.md).
- **Tier 2, translation quality:**
  - The BVH builder's per-access directory waterfalls.
  - The by-address RT/GI walkers (gpu-time.md, memflat).
- **Console's own work:** strand hair, skinning, ped draws.
  - The sampled shaders do not blow up: InterpolateStrands is 1.5x the console's ISA with no waterfalls; PedBlendShapes
    skinning is 1.3x with fewer loops than the console.
  - No tier-3 replacement is warranted while tiers 1-2 are open.

## Open

1. BVH builder translation: one directory lookup per root-descriptor base (uniform), offsets per lane. Measure
   offline, then A/B pass 2012 in prison and boat.
2. Title GPU memory is all GTT (umem vram 0 MB). CopyForBVHUpdate takes 355 us for a 61-instruction shader. What the
   GPU's reads of title buffers over PCIe cost is unmeasured (gpu-time.md item 4).
3. Break down our own ~273 barriers a present by cause.
4. Title CPU by function needs symbols or an address map of the exe.
