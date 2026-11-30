# xlate-port: upstream translator fixes and 32-lane compute waves on vkback (2026-11-28)

Branch greenfield/xlate-port (worktree VIctory-gf-xlate), the roadmap. Hand-off and run data:
<scratch>/xlate-port/ (handoff.md, runs/, cs-classes.tsv, lists/, bisect-*.log).

## Current state

- **Ported** (one commit each): trustno1 c1d81790, feb90ade, a12e0ae2 (= fxceless 8ddcf358), 0745a5de, 0dd34bdb,
  5b6955c8; 64d4931b's translator parts in three commits (LDS bounds; ir::without_skips `stalls`; loop closing
  branches per host wave); AscilCH ecdb1463 (whole-wave Sym::Own keeps its lane). Skipped with reasons:
  64d4931b first_thread_init (f4090c80 fixes the same program), LdsOrder::looped (form not carried), 4e533e79
  (diagnostic for a refusal this branch lacks), fxceless 9e907466 (vkd3d/D3D12 driver sampler table; vkback has
  embedded immutable samplers).
- **The upstream wave fixes do not touch vkback.** vkback's translate-dir calls `set_host_max_wave(64)`: the
  translator never builds its "halves" form (console wave64 program as two host waves of 32), and every
  64d4931b/c1d81790 change except the LDS bounds only runs in that form. With host 64 the translator declares
  `[WaveSize(64)]` for every console wave64 program with cross-lane code (water, clouds, GenerateTiles,
  SortRayTiles all decl64), so those keep 64 lanes under VKB_WAVES=vkd3d anyway. Of the world set only the LDS
  bounds change DXIL (497 CS, 5 MS).
- **The dark interior under VKB_WAVES=vkd3d has one trigger: CS_VirtualTable_SortJobs (b1317a69).** Shader-set
  bisect (vkback diag `VKB_WAVES_ONLY`): the 445 console-wave32 `[WaveSize(32)]` programs at 32 lanes reproduce
  it, every other one of them at 32 does not (complement run PASS), b1317a69 alone at 32 FAILs (twice).
- **At 32 lanes SortJobs is right; at 64 lanes it is wrong.** It is a console wave32 counting sort in one group
  of 256 threads (8 console waves, Dispatch(1,1,1), 2.5 KiB LDS): histogram of key>>24, a whole-wave prefix sum per
  wave (DPP row_shr + permlanex16 + `v_mbcnt_lo == 31` writes the wave's sum to LDS), lane 0 scans the 8 sums,
  scatter with ds_add_rtn. Its translation (subgroupExclusiveAdd, lane 31 writes) and RADV's wave32 ISA are exact.
  Forced to 64 lanes (VKB_WAVES=64, against its declared WaveSize(32)), two console waves share a host wave: the
  exclusive sum spans both and only host lane 31 writes a sum, so the odd waves' sums stay stale LDS. Measured
  (runs i64/i32, buffers read at record time): at 32 the output is the input sorted by top byte, stable; at 64 it
  has duplicates and holes. **So VKB_WAVES=64 gets a lit prison from a corrupt job list, and the true fault is
  downstream of a correct one** (the jobs: top bytes 0xff/0xfe/0xfd/0xbe, the irradiance cache's virtual-table
  jobs; their consumers or the work they trigger). Not in the dxil-spirv version (Proton 114e664e+fix: same FAIL),
  not in the pipeline stage flags (vkd3d's FULL_SUBGROUPS/ALLOW_VARYING mirrored: same FAIL).
- Forced 64 corrupts every console wave32 program with groups over 32 threads and cross-lane code: here 3 of 4
  (SortJobs; CS_GenerateParticles 64x1 with v_mbcnt; CS_ComputeStickyLips 160x1 with ds_bpermute). The other 441
  decl32 programs have groups of <=32 threads and run the same at 32 and 64. Whole-wave/permlanex16 code is in
  925 of 2,734 compute programs; only SortJobs combines it with a group over 32 threads in console wave32.

## Compute classes (validate1/v1-prison cache, 1,247 with meta)
console wave32: decl32 445 (332 CS_RaytracingResolve variants; ray tracing, irradiance cache, screen probes,
primary shade, local lights; 441 with groups <= 32 threads), heuristic-32 207, none 87. console wave64: decl64 183,
heuristic-32 12 (e.g. LightMixOutputCS_Scene_Lights 32x1), none 313.

## vkback vs vkd3d-proton for the same DXIL (rule 9)
- dxil-spirv options: subgroup ones match (probe.cpp:175 SUBGROUP_PROPERTIES 32,64 = vkd3d dxil.c:1053-1055).
- dxil-spirv version: vkback's dxil-probe links b540c8a2, Proton 3.2 bundles 114e664e (52 commits, structurizer).
  A dxil-probe built on <scratch>/recursion/dxs-fix (114e664e + 694cc674) gave the same FAIL (run d1).
- Stage flags: vkd3d state.c:3196-3286 sets ALLOW_VARYING_SUBGROUP_SIZE unless a size is required and
  REQUIRE_FULL_SUBGROUPS when the group width is a multiple of the size; vkback sets neither. Mirrored in a test
  build: same FAIL (p3); not on the branch (<scratch>/xlate-port/stage-flags.patch).

## Tools
- `VKB_WAVES_ONLY=<file of hashes>` (vkback pipejob.rs, debug): with VKB_WAVES=vkd3d only the listed compute
  shaders get its choice. <scratch>/xlate-port/bisect.sh halves a list with GATE=1 runs (~2-3 min each).
- spirv-cross decompiles a cached .spv to GLSL (`spirv-cross X.spv --vulkan-semantics`); gpu3/tools radvstats
  (`REQ=32|64`) gives RADV's ISA at either size; gpu3/tools disasm gives the console program.
- Runs with a relative BIN dir start no renderer (white window, hang): run scripts must realpath the bin dir.

## Runs on the branch head (bin-x4) and the builder test
- Gate: prison 64 PASS (p2, p64h), boat deck 64 PASS (b64), boat deck vkd3d PASS (bvk; sunlit, no interior), prison
  vkd3d FAIL (p1). No GPU-time numbers (PC performance problems on 2026-11-28): 64 vs vkd3d not measured.
- Structure builder on (VKB_NO_RTBUILD unset, 0 builder skips) with SortJobs at 32 (rt32): still the dark interior,
  same numbers: the builder being off is not the downstream cause.
