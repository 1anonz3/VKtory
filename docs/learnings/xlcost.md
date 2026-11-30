# xlcost: where our translation does much more work than the console; the wave-anchor experiment (row bvh-xl, 2026-11-29)

Branch greenfield/xlcost (worktree <checkout>). Data in <scratch>/xlcost:
`base/` (anchor off = today's translator), `on/` (anchor on), `hot/` (anchor hot path only, offline), each with `tr/`
(whole-store translation), `host.tsv` and `isa/`. Ranking `rank.md`, offline A/B `offline-ab.txt`, GPU A/B
`ab-prison.md` (runs prison-perf/runs/xl2-p1..p4, xl2-b1..b3). The anchor was built (756ee4dbf) and dropped
(5b02f02ad).
Tool: tools.md "Translation cost ranking (vk-xlcost + rank.py)".

## Current state

- **The ranking tool works for all 2,734 compute shaders of the store** (0 compile failures, ~3 min translation and
  ~4 min RADV compiles at 6 jobs, no game run).
  - *Bug fixed on the way:* vk-xlcost first made pipelines with sets 0+1 only. Shaders with static samplers declare them
    in set 2, and RADV crashed on the missing set layout (SIGSEGV in `radv_nir_lower_immediate_samplers`, any job count).
  - The renderer's per-pipeline set 2 (nine embedded immutable samplers) now lives in vkback `layout.rs`
    (`with_samplers`, `sampler`), so the tool and the renderer make the same layout from one place.
- **Top of the ranking (score = gpuprof ms x (1 - 1/ratio), runs prison-perf p1/b1):**
  1. RaytraceVBuffer_RayBinning 6d7fe774: 3.1x, 339 waterfall loops.
  2. BVH_RefitBVH4 5279ae36: 4.9x, 241 loops.
  3. RTDistantShadowTrace32 a1b20bc4: 3.4x, 122 spilled registers.
  4. BVH_CopyForBVHUpdate c42a3195: 6.9x.
  5. ScreenProbes TraceRays f22a76fc: 3.5x, 140 loops.
  6. GatherAlphaVBuffer 36f04a4e.
  7. Primary_GatherVBuffer 3592426e.
  8. BVH_ReloadTriangles 5062bc7a: 5.1x, 391 loops.
  9. BVH_FindTreelets.
  10. BVH_ConstructBVH4 5552dac6.
  - Then the FinalGather and Gather_Classified programs: ratio 1.5-2, but 143-160 spilled registers.
  - Two classes stand out: waterfall loops on title memory by address (the builder and the BVH/VBuffer walkers), and
    register spills in large RT programs.
- **The wave anchor (victory-shader `anchor.rs`, `VKB_MEMANCHOR`, now dropped) removed almost all of the builder's loops
  from the hot path, and the GPU time did not move.** *Solid, RADV statistics and gpuprof A/B.*
  - Over the 52 builder programs, waterfall loops go 6003 -> 401 and `s_wait_loadcnt 0` waits 5527 -> 2031.
  - RefitBVH4: 241 -> 9 loops. ReloadTriangles: 391 -> 11. ConstructBVH4: 257 -> 1. The big builders keep the same
    VGPR count.
  - Cost: static code roughly doubles, because the per-lane path stays in a branch that served waves skip. VGPRs go up
    in 29 small builder programs, usually from 12/24 to 48.
- **For the 64 `global_*` walkers the anchor helps less and costs registers.** *Solid, RADV statistics.*
  - Their hot-path loops only drop 9022 -> 6103 (f22a76fc 140 -> 74): the lanes of a ray walk reach many pages, so the
    two-page anchor serves only part of the wave.
  - 36 walkers spill more, for example a1b20bc4 122 -> 146 and ffd9788b 2951 -> 3869.
  - The GPU A/B decides whether to keep them anchored (below).
- **GPU A/B (gpuprof, serialised ms, two profiled frames a run, loaded PC): no gain, so the anchor was dropped (rule 26).**
  - **Prison off/on/on/off:** BVH refit class 2.90 vs 3.00 ms (means of 4 frames each). RefitBVH4 alone 1.28 vs 1.28 ms,
    ReloadTriangles about 0.62 either way. Frame totals within noise (42-50 ms both arms).
  - **Boat b1 off / b2 on:** no gain either. RTDistantShadowTrace (a1b20bc4, a walker that spills more with the anchor)
    took 8.8 / 2.8 ms in b2 and did not show at all in b1. It is scene-dependent (1.44 ms in the old b1), so two runs do
    not prove a slowdown.
  - **Reading:** the refit is 65 small dispatches of ~20 us. They are bound by latency and dependency, not by the
    instruction count the waterfall loops add. *Likely; per-wave serve rates were not measured.*
- **The limit the anchor worked around is not there.** umem's sparse window is always on (victory-hle umem.rs:166,
  `SPARSE_BIAS`; umem lib.rs:949 `window`): every title byte is bound at device address = title + bias.
  - So the structural fix for all 116 programs with title memory by address is a direct address path (base + address)
    instead of the per-lane t254 directory lookup. That lookup is today's waterfall source (6003 + 9022 loops
    store-wide, plus registers). Row for the maintainer.
  - *Lesson (rule 16 sharpened):* check that a limit is real in today's code before designing around it. The hand-off
    believed the sparse mode was test-only.
- **The black house in the maintainer's long session (2026-11-29 16:39) was not the anchor.** The same save reloaded with the
  anchor on and off looked the same. It is state that goes bad over a long session (row blackworld).

## How the anchor worked (dropped 5b02f02ad; kept as a record of AnyPS5's BDA anchors, rule 9)

- **The reference:** AnyPS5 core/shader/recompiler/SpirvBackend/src/SpirvBdaRead.cpp:440-495. One lane's range lookup is
  shared by broadcast, each lane checks that it is inside the range, and the others look up on their own.
- **Ours:**
  - anchor = wave minimum of the running lanes' 64 KiB page. One uniform load reads the directory entries of
    [anchor, anchor+1].
  - A lane is served when its page is the anchor page, or the next page and that page continues the same copy (same
    number, start + 64 KiB). The copy must not be 0, and for a store it must not be read-only.
  - Served lanes get a heap handle with a uniform copy number, at the byte the per-lane lookup would give them.
  - The other lanes get byte 0xFFFF0000. robustBufferAccess2 drops their stores and atomics and reads them as 0. The
    whole instruction is then lowered again in a branch for exactly those lanes, with the per-lane lookup, and the
    results are merged with phis.
- **What the translated code looks like:** after dxil-spirv and spirv-opt (GLSL of 32ed072b, glsldiff), the access
  becomes `if (!served) { per-lane lookup and load } else { load through _14[base + copy] }`. The view index carries no
  `nonuniformEXT`, and the wave minimum is `subgroupMin` (UMin).
- **Only compute programs, and only the first lookup of an instruction.** In a run of loads, later parts that leave the
  first page still do their own lookup (memory_flat.rs `memory_loads`).
- **Static counts do not drop**, because the per-lane path stays in the skipped branch. Compare against the `hot` arm
  (`VKB_MEMANCHOR=hot`: no second pass, wrong results for unserved lanes; translate-dir refused it for a run's cache).
  Both switches went with the drop.

## Open

- **Direct result equality of the refit outputs (anchor off vs on): not built, and moot since the drop.** Kept for the
  direct-address path, which needs the same check:
  - Runs cannot be compared: skinned vertex positions differ between runs.
  - A check inside one run is possible because a refit is idempotent. Run the anchored refit, snapshot its node
    buffer, run the per-lane variant again over the same leaves, and compare. That needs the output range of the
    dispatch and two pipelines per hash.
  - Indirect checks so far: identity by construction (same copy, so same view and byte; unserved lanes take the old
    path), the picture gates, and the maintainer's same-save on/off look.
