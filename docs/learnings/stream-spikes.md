# Stream-in spikes: the boat cutscenes (stream-spikes, 2026-11-29)

*Merged 2026-11-29 (merge-1129, greenfield/main): `UMEM_BIND_SENDER` and `VKB_FILL_DEFER` removed, both behaviours plain code (rule 28). The placement switches these runs set are the code default now (memory-placement.md "Placement by attribute is the default").*

Branch `greenfield/stream-spikes` (worktree <checkout>) on greenfield/placement a7dd87cc8.
Runs, scripts and tools: <scratch>/spikes (runs/, run.sh, ft.py, frames.py, subdelay.py, tsamp.py,
wchan.py, ustime.sh). All numbers are one PC under load (other agents' work), so they are measurements, not claims.

## The scene

`START=boat SKIP_HOLD=0 SKIP_REPEAT=0`: the boat save's intro cutscenes play through instead of being skipped. Repeatable
as is. Phases on the world clock (autorun's "in the world"):

| world s | what | character |
| --- | --- | --- |
| 0..35 | first cutscene | slow, not spiky: 16.8 fps, renderer ~40-50 ms and GPU ~45-54 ms busy a frame |
| 35..95 | calm cutscene part | ~27-30 fps |
| 95..140 | **stream-in** | the spikes: 11-13 fps, p99 300-340 ms, 120-170 frames over 100 ms in 45 s |
| 140.. | the boat drive | 20-22 fps (placement on), steady, p99 100-125 ms |

Two big one-off frames are not streaming: a 1.4-2.6 s frame at ~120-132 s in some placement-on runs is the renderer
waiting for 3-4 shaders the store had never seen ("wait: shaders translating" + "wait: pipeline being made"); each run
added a few new ones to the store (a1 translated 4, a2 3, n1 0). It converges as the store learns them.

## Tools (<scratch>/spikes)

- `ft.py <run> [from to] [-t] [-w N]`: frame times from the lat trace (renderer's `present`; `Q=1`: the display side,
  `qpresent`, new in f70ed41ac), p50/p90/p99/max, >50/>100/>250 ms counts, per-5-s table.
- `frames.py <run> [from to] [-m ms] [-n N]`: per frame, renderer busy / waiting for the title's events / list stage /
  GPU busy, classes, the N worst frames with slowbatch text and per-thread CPU; `WIN=1` adds a per-5-s table joined
  with the vk.log profile (umem lock waits of all threads, vkQueueBindSparse, submit thread, image creation, pipeline
  and fill-ring waits, IO stall, mmaps).
- `subdelay.py <run> a b ...`: Execute end -> the vkQueueSubmit that carried it returned, per window.
- `tsamp.py` (in run.sh): per-thread CPU and faults every 0.5 s, the game disk's reads. `wchan.py`: where threads sleep
  (wchan + state, 50 Hz, counts per second). `ustime.sh`: maintainer vs system CPU per thread group.

## Baseline (bin-p3 = placement d91acc07b; frame times = renderer `present` intervals)

| run | switches | stream-in 95..140 s: fps / p50 / p99 / max, >100 ms, >250 ms | boat drive 140..240 s: fps / p99 | first cutscene 0..35: fps / p99 |
| --- | --- | --- | --- | --- |
| a1 | placement on | 11.8 / 61.7 / 325 / 2151 (shader wait), 119, 11 | 20.1 / 114 | 16.8 / 168 |
| a2 | placement on | 13.0 / 54.8 / 307 / 2625 (shader wait), 129, 11 | 20.1 / 123 | 16.8 / 169 |
| n1 | placement off | 11.2 / 73.0 / 325 / 547, 170, 13 | 17.4 / 126 | 13.8 / 238 |

- **Placement does not change the stream-in spikes** (p99 307-325 ms in all three, >100 ms 119-170); it lifts the
  steady parts (boat drive 20.1 against 17.4 fps, first cutscene 16.8 against 13.8).
- The display side (`qpresent`, from bin1 on) has slightly more and longer gaps than the renderer side (w36 stream-in:
  >100 ms 145 against 126, max 461 against 391): presents queue behind the submission thread.

## Attribution of the long frames (stream-in)

Per frame (frames.py), frames >= 100 ms in a1: mean 157 ms = renderer busy 92 + waiting for the title's events 60 +
list stage 5; GPU busy 68. Classes: renderer 95, mixed 66, title 63, gpu 12. In the calm part the same split is
23 / 7 / 1, GPU 28. Per 5 s of the worst stream-in window against a calm one (vk.log profile lines):

| what | calm (world ~60 s) | stream-in peak (110-130 s) | evidence |
| --- | --- | --- | --- |
| vkQueueBindSparse, all threads | 22-80 ms | 1,300-2,200 ms | umem span `bind flush: vkQueueBindSparse` |
| submission thread in "vkQueueSubmit (with umem's bind flush)" | 260-290 ms | 1,300-2,000 ms | vkback profile |
| Execute end -> submitted | p90 3, p99 6 ms | p90 17-37, p99 104-140, max 250-400 ms | subdelay.py |
| title threads' waits on umem's state lock (mapping.rs:109/213/256/372) | 100-190 ms | 1,000-3,100 ms | lock waits of all threads |
| title mmaps (pool views) | 1-6k | 30-50k | umem ops |
| renderer: slot_reads at Execute (index slots) | 540-590 ms | ~1,480 ms | of it placed image creation 350-450 ms, 10k images |
| renderer: refresh dirty | 80-100 ms | 445 ms | incl. "wait: fill ring full" 80-190 ms in some windows |
| DirectStorage: queue wait in our scheduler (submitted -> started) | 10-20 ms mean | 190-310 ms mean, p90 550-930 ms | ds.py on VICTORY_DSTORAGE_LOG |

- **The sparse binds stall the submission thread** (and every present queued behind it). Each long submission delay
  ends ~1-2 ms after a bind flush returned (743 delays > 20 ms in a1, median submit - flush return 1.8 ms). RADV 26.3.1
  does the VA updates inside vkQueueBindSparse (`radv_queue_submit` -> `radv_queue_submit_bind_sparse_memory` on the
  calling thread; the waits only go on an empty submission after it; the bind log's `va` lines carry
  `thread=vkback-submit`). Cost ~56 us per bind and per unbind alike (least-squares fit over 10.9k flushes of a1), almost
  all inside the VA ops (first..last `va` line 12.1 s, last `va` -> return 0.4 s over the run). **Mostly off the CPU:**
  the submission thread ran 1 % maintainer and 10-12 % system through the stream-in (ustime.sh, a2), its samples split
  futex 74 %, runnable 16 %, D in `dma_fence_wait_any_timeout` (ioctl) 7 % (wchan.py, w1). *Not resolved:* what the
  kernel waits for inside the VA ioctls.
- **Not per buffer in the game.** The probe shows RADV/amdgpu unbinds getting expensive with a fragmented buffer, per
  buffer (umem tests/sparse_cost_probe.rs `bind_cost_is_per_buffer`: 64 unbinds 81 ms in a 64 GiB buffer with 131k
  ranges, 2.5 ms in an empty one beside it), but 1 GiB windows instead of 64 GiB (UMEM_WIN_SHIFT=30, runs w36/w30) left
  vkQueueBindSparse at 1.3-2.2 s per 5 s. Dropped (rule 26: no gain, no plausible case), not committed.
- **Correctness note on RADV:** since the VA updates happen at the call, a flush's wait on the reader timeline does not
  delay the VA change on the CPU side; in 64-71 % of flushes the first `va` line comes before the renderer saw the
  awaited reader value reached. umem's ordering test (`an_unbind_waits_for_reads_in_flight`) still passes, so amdgpu
  orders the page-table update behind the VM's work in flight. For device-loss analyses: a bind log `va` timestamp is
  the call, not the moment the GPU sees the change.
- **DirectStorage falls behind in the stream-in, and the disk is not what limits it.** Requests wait 190-310 ms (mean,
  p90 550-930) between the title's submit and a worker starting them; 12-13 of the 16 workers are busy and each request
  takes 3-5 ms to execute (ds.py). The workers are mostly off the CPU (~1.9 cores in all, ustime a2) and spend 42 % of
  their samples in `folio_wait_bit_common` under pread (wchan.py w1), but the game disk (<data disk>/, Crucial P3 Plus 2 TB,
  btrfs) answers a read in 0.7-0.9 ms at an average queue depth of only 1-4.6, 26-47 % busy, 150-317 MB/s (tsamp
  diskstats, f0). So the time goes in the buffered read path (page-cache folio waits) or between the reads (decode,
  the copy into title memory), not in the device. With `VICTORY_DSTORAGE_IO=direct` (d1, one run) the disk read the
  same 130-175 MB/s; that run's stream-in was better (16.3 fps, p99 223, >100 ms 100) but is not repeated, not judged.
  This is the main candidate for the "title" class frames (the title waits ~60 ms of a long frame, not ended by a fence:
  it waits for assets). *Next:* time a request's stages (read / decode / copy) inside the worker, then decide (more
  reads in flight, io_uring, or fewer, larger reads).
- **Renderer, second cause:** in slow batches (> 30 ms) of the stream-in, placed image creation at the index slots is
  54 % (s1b: 896 of 1,655 ms; ~0.3 ms per image for vkCreateImage + memory and ~0.3 ms for the upload's provider, fill
  prepare and record; 700-1,250 new images in one Execute = 40-95 ms). Not changed here (texture creation is the
  texture rows' area); options: create images on helper threads, or a per-Execute creation budget (a picture decision:
  slots stay null for a frame).
- Pipelines: the 1.4-2.6 s frames were shaders new to the store (see above); compile hold is a correctness decision
  (draws wait), left as is.
- Ruled out as causes of the spikes: page faults and swap (majflt 0-10 a second in the game, swap-ins < 50 pages per 5 s,
  NOSWAP scope), present-thread work itself (present calls 2-3 ms per 5 s), the renderer's own lock waits (< 7 ms per 5 s).

## What was changed (branch greenfield/stream-spikes)

| commit | what | measured |
| --- | --- | --- |
| f70ed41ac | lat trace `qpresent`: the submission thread's present (display side) | measurement only |
| 4bcd999a2 | umem probe `bind_cost_is_per_buffer` | table above |
| f6f24c9a4 | **umem bind sender** (`UMEM_BIND_SENDER`, default on): thread `umem-binds` sends queued binds as they come; bind_wait waits only for what is in flight; the title's mapping threads no longer make the call | ABBA below |
| 01d40f413 | **refills put off on a full fill ring** (`VKB_FILL_DEFER`, default on); first fills still wait | ABBA below |

Dropped (not committed): 1 GiB sparse windows (`UMEM_WIN_SHIFT`), no gain (w36 / w30).

Sender ABBA (bin2, placement on, stream-in 95..140 s; s1/s1b on, s0/s0b off):

| run | sender | fps | p50 | p99 | max | >100 ms | >250 ms | display p99 | Execute end -> submitted p90 / p99 | boat drive fps |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| s1 | on | 13.8 | 57.2 | 275 | 386 | 117 | 10 | 300 | 6.8 / 84 ms | 22.7 |
| s0 | off | 12.2 | 65.1 | 300 | 1268 (shader wait) | 117 | 10 | 274 | 17.5 / 108 ms | 22.0 |
| s0b | off | 13.5 | 60.0 | 289 | 324 | 117 | 13 | 348 | 10.0 / 104 ms | 23.1 |
| s1b | on | 16.6 | 50.2 | 197 | 308 | 87 | 2 | 208 | 2.7 / 58 ms | 21.3 |

- *Solid:* the submissions wait less (p90 2.7-6.8 against 10-17.5 ms, p99 58-84 against 104-108). *Likely, not
  separated:* the frames (on 13.8/16.6 fps, p99 275/197; off 12.2/13.5, p99 300/289; the first pair overlaps).
- What remains on the submission thread: it waits on the sender's call in flight (`binds.rs` `sending`, 1.7 s per 5 s
  at the peak in s1): the binds arrive faster than RADV makes them (sender busy ~60 % at the peak), and every submission
  must follow the binds queued before it. Total bind time is the same per bind (31-33 us per queued bind), spread over
  more, smaller calls (3,049 against 271 per 5 s).
- Cost seen: the title's mapping threads wait longer on umem's state lock (all threads 1.6-3.9 s against 1.0-3.1 s per
  5 s at the peak): the sender prepares under it often.

Fill-defer ABBA (bin3 = sender + defer; f1/f1b on, f0/f0b off): ring waits in 90..140 s 171 / 0 ms on, 291 / 276 ms off
(f1's 171 ms were first fills, one batch 105 ms); stream-in 13.9 / 13.3 fps on, 13.7 / 17.2 off; p99 280 / 279 on,
245 / 208 off. No frame gain in this scene; kept under rule 26 (real time removed, much higher refill pressure in other
scenes, the per-pass budget pattern).

Run-to-run spread is large in the stream-in (same binary and switches: 12.2-17.2 fps, p99 197-300 ms across s0, s0b,
f0, f0b), so single pairs do not separate frame numbers; the per-mechanism numbers (submission delay, ring waits) do.

## Open (ranked by the attribution above)

1. **DirectStorage throughput in the stream-in** (title-class frames): requests wait 190-310 ms in our scheduler while
   the disk runs at queue depth 1-4.6. Time a request's stages in the worker (read, decode, copy), then raise reads in
   flight or change the read path.
2. **Placed image creation at the index slots** (renderer-class frames): 40-95 ms for 700-1,250 new images in one
   Execute, ~0.6 ms an image. Helper threads for vkCreateImage + memory + fill prepare, or a creation budget (picture
   decision).
3. **The bind cost itself** (~56 us per bind or unbind inside RADV's VA ioctls, off the CPU): find what the kernel waits
   for (needs a kernel stack: root perf or bpftrace, ask the maintainer), and whether binds can be fewer (the title views 64 KiB
   pages one by one; merging only joins chunk-contiguous neighbours).
4. **First fills still wait for a full fill ring** (one batch 105 ms in f1): needs a staging decision (a larger or
   growing ring, or temporary buffers; each allocation costs every submission while it lives, cpu-perf-1).
5. Shaders new to the store stall a frame 1.4-2.6 s (compile hold); they converge as the store learns them.
6. The first cutscene (0..35 s) is slow without spikes: renderer ~40-50 and GPU ~45-54 ms busy a frame (16.8 fps).

## Gates (bin3 = 01d40f413, placement switches on, sender and fill defer on)

prison PASS (runs/g-prison: cell present 8/8, SSIM mean 0.83), boat PASS (runs/g-boat: deck present 8/8, SSIM mean
0.79), GATE_REFS=<scratch>/cleanup/refs-before.
