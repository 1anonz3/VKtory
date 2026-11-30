# Renderer page faults are swap-ins (2026-11-28, solid)

- **Measured:** `sudo perf record -e major-faults -c 1 -g -t <vkback-live tid> -- sleep 13` on the boat, settled,
  cpu-perf-1 binaries (<scratch>/stream4/mf3, data majfaults.data, report majfaults.txt): 1,819 major faults in
  13 s (~140/s) on the renderer thread.
- **Where:** all in the renderer's own heap: `VulkanBackend::push_block` 15 %, drop of `frame::objects::PipelineInfo`
  10 %, libc `free` 8 %, `ObjectTable::get` 6 %, `run_job` 6 %, `draw_call_inner` 5 %, hash map removes, `TexWatch`.
  None in title memory (umem views) or files.
- **Why:** zram swap, `vm.swappiness` 150: 12.3 GB of 32 GB swap in use system-wide; the game process had
  VmSwap 1.7 GB against VmRSS 2.1 GB (GPU memory not in either). The renderer's long-lived tables look idle between
  frames and are moved to zram; each touch decompresses a page.
- **Fix to try (no root, no kernel parameter):** run the game in a user scope that may not swap:
  `systemd-run --user --scope -p MemorySwapMax=0 ...`; the rest of the system still swaps. Risk: under memory
  pressure the game is OOM-killed instead of swapping (RAM used ~22 of 31 GB). A/B per rule 26: fps, p99 frame
  time, faults per second, boat + prison.
- Kernel stacks are unresolved (kptr_restrict); not needed for this answer.

## A/B: no swap for the game (2026-11-28 11:40, <scratch>/swap, boat, cpu-perf-1 bin, ABBA, 80 s in the world)

| arm | fps | game VmSwap | major faults +20..+80 s | frames > 100 ms / 1,500 | p99 |
| --- | --- | --- | --- | --- | --- |
| s1 no swap | 20.44 | 0 | ~2,000 | 79 | 197 ms |
| n1 normal | 20.08 | 1.4-2.0 GB | ~31,200 | 87 | 241 ms |
| n2 normal | 20.16 | 0.4-1.5 GB | ~129,000 | 92 | 231 ms |
| s2 no swap | 21.27 | 0 | ~2,500 | 94 | 228 ms |

- No swap: faults 15-50x fewer, fps about +4 %, RSS ~1.5 GB higher. **The frame-time spikes stay** (~90 frames over
  100 ms either way): the worst frames are NOT swap-ins; their cause is open.
- Rule 26: kept (no code, matches the design, removes run-to-run noise). Default in <scratch>/verify/run2.sh since
  2026-11-28 ~11:55 (`NOSWAP=0` turns it off); dropped again if it causes OOM kills (maintainer).
