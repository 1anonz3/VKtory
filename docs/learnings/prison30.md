# prison30: the prison cell toward 30 fps (2026-11-29)

Agent prison30, branch greenfield/prison30 (worktree <checkout>), runs and scripts in
<scratch>/prison30 (`run.sh`, `ab.sh`, `sum.sh`, `gates.sh`, `prof.sh`). Goal: <= 33.3 ms a
present in the steady state of the prison save after its cutscenes (the cell the gate shoots).

## Current state

- **Two levers landed, both measured on interleaved runs of one build each** (prison, MEASURE=1, WORLD_SECS=75, the
  last 240-300 presents = world ~55-75 s, in the cell):

  | step | GPU busy ms / present | frame mean ms (p90) | fps | runs |
  |---|---|---|---|---|
  | main e72fb7772 | 44.8 / 43.9 / 43.5 | 54.3 (91.1) / 53.8 (85.2) / 52.6 (86.3) | 18.4 / 18.6 / 19.0 | a0 a1 a2 |
  | + TITLE_VRAM_MAX 3 GiB (f5aba8e2c) | 38.3 / 38.3 / 38.0 | 50.7 (87.4) / 49.0 (79.5) / 50.5 (89.0) | 19.7 / 20.4 / 19.8 | c1 c2 c3 |
  | + heapsync-loose (4ec37eed0) | 35.0 / 35.2 / 35.1 | 42.7 (58.7) / 42.9 (56.9) / - | 23.4 / 23.3 / - | d1 d2 d3 (d3 profiled) |

  GPU busy: `cpu-perf-1/tools/gpuidle.py <run> 300`; frame: `units.py <run> -n 4`. PC load 4-13 during the runs.
  *Solid* (repeated, interleaved). Re-measured on main adaa22bf0: see "After the merge of main" below.
- **What limits now: both the GPU and the renderer sit at ~34-35 ms a present.** GPU busy 35 ms (82 %), idle 7.9 ms
  (recording 2.7, handed over 1.7, not begun by the renderer 2.8). Renderer on CPU 33.4-34.0 ms a present: index slots
  12.7-13.2, run_list 16 (recording 7.5, in-list slot reads 3.5). 30 fps needs both lower.
- **The GPU's remaining work** (gpuprof d3, serialised op spans 35.5 ms): RT/GI compute 11.4, other compute 7.5,
  geometry/screen 5.4, characters 5.2, BVH build 2.1, BVH refit 0.9, shadows 1.9. Biggest families:
  CS_RaytracingResolve 2.0 ms in 1,262 dispatches, RayBinning 1.7, ScreenProbes TraceRays 1.2, Gather/FinalGather
  ~0.7-0.9 each. The by-address walkers are the flat-address row (flatimpl), not placement.
- **The renderer has no single hot spot** (perf of vkback-live, d3, 10 s, self time): `Live::slot_reads` 6.9 %, slot
  cache `holds` 6.0 %, malloc 5.1 %, `decode_call` 4.0 %, umem `get_or_gap` 3.8 %, `ViewTable::resolve` 3.6 %,
  `write_view` 3.3 %, `run_job` 3.2 %, `push_block` 3.1 %. Per present (d2 events line, ~110 presents a line): ~129k
  slot reads, ~84k slot-cache hits, ~33k writes, ~11.5k "not a view" (index slots, resolved again every time).

## Placement: the title's write-combined heaps belong in VRAM (TITLE_VRAM_MAX 1 -> 3 GiB)

- At 1 GiB the 0x2404 heaps (2,199 MB, committed at boot) spilled to GTT write-combined (`gtt-wc 1 blocks 2199 MB`),
  so every GPU read of them crossed PCIe; only the 768 MB write-combined pool allocation was in VRAM. With 3 GiB both
  are in VRAM (`vram 2 blocks 2199 MB`, umem chunk vram 2,967 MB): -5.6 to -6.5 ms GPU a present (table above).
- VRAM: card peak 12.1-12.2 -> 12.7-12.9 GB (vguard 13.8 never hit); vkback's line spilled 4,650 textures (~250 MB)
  to GTT (vram-3 spill), 0 refused.
- **Every pool chunk in VRAM is not possible by the contract and was measured so** (b1, `VICTORY_POOL_GPUONLY_VRAM=all`
  A/B switch, removed): the boot ran at 0.6 fps and never reached the world in 7 min. The 6,272 MB pool allocation is
  shown mostly through the cached 0x2004 space ("both" 3.5-5.8 GB), and the title and our HLE read it at load. Only
  ~950 MB is shown GPU-only; a first-view rule on GPU-only alone would barely fire (pool chunks are first shown
  through the cached spaces). Placement design step 4 (GTT master + VRAM replica) is the way for those pages.

## VRAM breakdown in the cell (a0 / c1, `UMEM_MEMREPORT=1` owner line + the new arena split)

| | MB |
|---|---|
| vkback arena blocks (31-32) | 6,912-7,936 |
| .. of it images: GPU-written (targets, depth, UAV) | ~4,006 (1,189 images) |
| .. of it images: texture copies (duplicate title bytes) | ~1,763 (20,482 images) |
| .. of it FREE inside blocks (slack, largest free range 138-256 MB) | 1,731-2,234 |
| umem title chunks in VRAM | 768 (a0) / 2,967 (c1) |
| depth twins | 611 in 632 allocations |
| vkback buffers (BAR 408, exact 256, fill 256, rest) | ~1,000 |
| not ours (card total minus our heap: desktop ~1.3 GB at start + driver) | ~1,800 |

- GTT: umem title chunks GTT cached 8,923 MB (pool 7.2 GB + 0x22004 heaps 1.7 GB) and GTT-WC 2,199 (a0), vkback host
  buffers ~550 MB.
- So title memory is ~11.1 GB and our own VRAM ~9.5 GB. Duplicate texture copies are ~1.8 GB; the arena's free slack
  (1.7-2.2 GB that no image uses but no other allocation can have) is the larger waste. *Solid* (counters, two runs).

## Heap sync: heapsync-loose landed

- cpu-perf-1's patch (<scratch>/cpu-perf-1/heapsync-loose.patch), ported by hand: a job gathers its loose slots in a
  thread-local buffer and appends them under one lock; the take sorts by (handle, read number), last read wins.
- Title heap sync 25.2 -> 11.9 ms a frame. Frame mean 49-50.5 -> 42.7-42.9 ms, GPU busy 38 -> 35 ms (the GPU gets its
  work earlier and idles less: idle 11.5-12.8 -> 7.9 ms a present).
- The refill loop cpu-perf-1 named is there (texture refills 4.4-5.1 -> 10.5-13.0 MB a present, same ~150 textures a
  present), but with the WC heaps in VRAM it no longer outweighs the gain. *Superseded 2026-11-29:* cpu-perf-1.md's
  "frames got slower" (ABBA 4) held on the all-GTT placement; on the 3 GiB cap the same patch is a clear gain.

## After the merge of main (adaa22bf0)

Merged build bin5 (a13cc09e6) against main binM (adaa22bf0), interleaved:

| run | build | frame mean ms (p90) | fps | GPU busy ms | renderer on CPU ms |
|---|---|---|---|---|---|
| m1 | main | 56.8 (93.9) | 17.6 | 46.2 | 39.1 |
| f1 | prison30 | 42.7 (58.0) | 23.4 | 34.8 | 32.8 |
| f2 | prison30 | 51.5 (77.5) | 19.4 | 37.8 | 36.4 |
| m2 | main | 55.2 (92.3) | 18.1 | 45.1 | 38.7 |
| m3 | main | 54.3 (92.2) | 18.4 | 44.1 | 37.0 |
| a3 | e72fb7772 | 53.0 (87.1) | 18.9 | 43.6 | 39.9 |
| f3 | prison30 | 45.1 (61.1) | 22.2 | 36.7 | 34.4 |

- Main adaa22bf0 against e72fb7772 (maintainer's question): 54.3-56.8 against 52.6-54.3 ms over all runs of the day,
  m3/a3 back to back 54.3/53.0: no regression beyond the run spread.
- f2 was a slow run throughout (live lines 16-23 fps against 21-24 in f1, load not higher); on the merged build the three runs
  are 42.7 / 51.5 / 45.1 ms (GPU 34.8 / 37.8 / 36.7): the gain against main holds in each pair, its size varies by run.
- Boat with its cutscenes (START=boat SKIP_HOLD=0 SKIP_REPEAT=0 MEASURE=1, one run each): prison30 25.71 fps over
  140 world s against main 21.75; the deck (last 240 presents) 38.0 (p90 47.5) against 45.8 (63.7) ms; GPU busy 30.4
  against 40.1 ms a present; card VRAM peak 12.9 against 12.6 GB; no device loss.
- Gates on bin5: cell PASS (SSIM 0.86), boat PASS (0.77), refs cleanup/refs-before, prison late points.
- The merged main places XMemAllocDefault's write-combined memory types in umem too (a38e5551b): umem's VRAM title
  memory is 2,294 MB in heaps (17 blocks), with the pool allocation 3,031 MB (umem chunk vram 3031/16, spills 0), 41 MB
  under the 3 GiB cap. Raised to 3.5 GiB (1f1034fed) so the set can grow; nothing placed differently in these runs.

## Open

1. GPU 35 ms: the RT/GI walkers (flat address path, flatimpl) are the largest item left.
2. Renderer ~34 ms: index slots (~13 ms) and run_list (~16 ms); cpu-perf-1 "Next" 3 (send early heap-sync rounds
   when found) still open.
3. Arena slack 1.7-2.2 GB free inside blocks: room for title pages or textures that now spill.
4. Pool pages shown through the cached spaces: GTT master + VRAM replica (placement design step 4).
