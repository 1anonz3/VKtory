# Streaming round 5: fork leads and row-factored detile runs (stream-5, 2026-11-27)

Branch `greenfield/stream-5` (worktree `<checkout>`) off `greenfield/streaming-4` 59bcc963.
Not merged with greenfield/main (no cold-cache / small / rec-par in it).

## The four fork commits against vkback (rule 9)

| Fork commit | What it does | vkback today | Verdict |
|---|---|---|---|
| fxceless 3461f52f `VICTORY_GPU_DETILE` | Staging holds the title's tiled bytes, a compute pass in the list's prelude detiles them (address math per element in HLSL), CPU fallback | vkback already detiles on the GPU from title memory (detile.comp + fill.rs), but from a **run table** built on the CPU per new shape | the idea is in; the run table is the remaining CPU cost (below) |
| dexnom 5f4c3df4 range lock | (a) new textures get a share of the per-pass upload budget next to retries (dark materials while slots waited); (b) staging takes a lock over the source address range instead of the global mapping lock (846 ms wait) | (a) vkback has no upload queue/budget (uploads recorded when a slot is written): does not map. (b) same class as streaming-3/4's umem lock work (memory_of, kinds_in lock-free; pool chunks and vkQueueBindSparse outside the state lock) | nothing new to port |
| belobug 7e82cf51 detile thread | its persistent texture store's detile, digest and disk write moved to the store's own thread | vkback has no texture store; the CPU detile it does have is the run-table build per shape | lesson taken: get per-shape CPU work off the renderer — done by making it O(width+height) instead of moving it |
| trustno1 dd330794 copy queue and pools | textures and staging cut from 64 MB blocks (310 µs per allocation on D3D12), page lists re-read until filled, shader results fetched over the copy queue (`VICTORY_RELAY_COPY`, off by default) | vkback has arenas (arena.rs placed images), fill/run/upload rings; readbacks are not on the streaming path | pools are in; copy queue is a readback change, low expected win for the dip |

## Row-factored detile runs (`VKB_DETILE_ROWS`, ab, default on; e8267548)

- *Measured before (streaming-4 hand-off):* `tex: detile runs (cached by shape)` 557 ms per 5 s in the cell's first
  streaming line (33 ms in p4's open-world dip). The flat table has one 12-byte entry per contiguous run; swizzled runs are
  8-32 bytes, so each new shape built a host-visible table about the texture's size, on the renderer, kept all session
  (also part of vram-2's "bound GTT run_cache").
- Every row of a mip repeats the same runs from its own bases (tiling.rs already relied on it for the CPU detile's
  fixed-length copies). `Layout::row_runs` returns that pattern plus the row bases; `walk` (CPU detile) and `row_runs`
  share one `plan`, so all three forms come from one place. `TextureInfo::detile_row_runs` builds per-subresource
  segments; `RowRuns::run(i)` is the shader's math (binary search over segments, row = local / runs, run = local % runs)
  and the frame test `row_runs_expand_to_the_flat_runs` checks it equals the flat list for 2D chains, arrays, 3D, linear
  and a held-from-level texture.
- `detile_rows.comp`: one invocation per run as before (same dispatch count, same copy loop), table read instead of a
  flat list. Same pipeline layout (32 bytes push constants). Fill dispatches now carry their pipeline.
- Falls back to the flat runs for textures over several umem pieces (runs split per piece) and for tables whose offsets
  do not fit 32 bits (note "texture row runs not usable (flat runs)").
- `detile_rows.spv` is untracked like the other shaders: `glslc --target-env=vulkan1.2 detile_rows.comp -o detile_rows.spv`
  in greenfield/vkback/shaders (copy it with the others into fresh worktrees).

- Table size (frame test, eprintln once): 1024x1024 RGBA8 or 2048x2048 BC7 full chain 4.19 MB of flat runs -> 21-23 KB;
  256x256x6 BC7 393 KB -> 16 KB; 512x256 BC1 66 KB -> 2.8 KB.

## Boat A/B (one pair, 2026-11-27 23:37-23:43, streaming-4 + e8267548, no cold-cache; bin <scratch>/stream4/bin-s5)

Runs `<scratch>/stream4/x5on` (VKB_DETILE_ROWS=1) and `x5off` (=0), START=boat SKIP_REPEAT=6, VKB_GTT_BUDGET_GB=14.3,
UMEM_BINDLOG, STABLE_STOP (settled at 37 / 32 world s). No device loss in either.

| | on | off |
|---|---|---|
| `tex: detile runs` whole run (lines.py, sum) | 554 ms | 1,609 ms |
| of that, world lines (13..) | 486 ms | 742 ms |
| mean fps of the world lines | 26.4 | 26.7 |
| worst 5-s line | 13.7 fps | 14.2 fps |
| settled (fps.txt) | 20.0 fps (24 s) | 21.0 fps (20 s) |

- *Measured:* the run-table CPU cost falls by about two thirds (the loading-screen line: 29 vs 753 ms per 5 s).
- *Measured:* **no frame-rate gain**: dip and settled fps are the same within one pair's noise (off even slightly ahead).
  The maintainer watched both live and saw no difference by eye. The detile-run cost was not what limits the dip on this base.
- What remains in the timer with rows on: shapes over several umem pieces (flat runs split per piece) and buffer
  creation per shape.
- The maintainer said both runs looked much better than the verify/cold-cache builds (no streaming lag, fewer glitches).
  streaming-4 = old greenfield/main 2d4f44a9 + 9 streaming commits; greenfield/cold-cache has 48 commits more. The
  ones that change streaming behaviour: 0af1f43a/a69e2d0f (draws **wait** for their pipelines, compile hold: on a
  streaming base pipelines arrive late and frames hold instead of dropping draws), fa298c1c (full barrier at every
  list start), 6af0dab3 (VKB_REC_THREADS), 67a5f02e/99de4b67 (texback, linear UAV in place), c277ade1
  (VKB_FILL_BYTE_RUNS), b747fd59 (VKB_XOR_DETILE), 14d9ea28 (memflat), translator v6. *Not measured which one;* the
  first suspect is the pipeline wait/hold (A/B with its switch on cold-cache), then fa298c1c.

## Merge note

*Done 2026-11-28:* merged as greenfield/int-merge 9d5f4a85 exactly this way (rows first, byte runs as the fall-through,
XOR modes refused by `row_runs`); see int-merge.md.

c277ade1 (tex-diff, VKB_FILL_BYTE_RUNS) changes the same fill path: runs not a multiple of 4 bytes go to a byte-run
pass instead of being refused. The row path here only takes 4-byte-aligned tables; on merge, keep the rows path first
and let unaligned shapes fall through to the byte runs (or give detile_rows.comp a byte variant).
