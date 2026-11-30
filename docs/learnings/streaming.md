# Streaming after world entry (vkback live, the cell after the cutscene skip)

## Current state (2026-11-27 20:15, streaming-4, branch `greenfield/streaming-4` 59bcc963, main 2d4f44a9 merged)

- **No game run since the merge** (the maintainer held the GPU): everything below from this round is code plus analysis of
  existing runs (stream4 m1-old, int/p4 = 10-min boat run on the play build, the maintainer's play session 1127-174359).
- **The open-world dip is renderer CPU, and texture streaming is about a quarter of it.** p4 in the 15-17 fps
  stretches: renderer on CPU ~3.1 s per 60 presents (~3.6 s), of which Execute 2.8 s (run_list 1.1, slot reads at
  Execute 0.9, draw recording 0.5) and texture work ~0.9 s (refresh dirty 477, placed image creation 233, uploads
  126, vkCreateImage 85 ms). *Measured* (one run, one line shown; the other dip lines look alike).
- **The renderer's major faults track the worst frames:** p4 600-10,146 major per line in the 14-18 fps stretches,
  ~0 at a settled 30; the maintainer's session 494k in all, 1,300-3,100 per line where it fell to 1.6-12 fps.
  *Guess, unproven:* zram swap-ins (vm.swappiness 150, ~13 GB of unreclaimable GTT, the title's RssAnon fell
  2.7 -> 1.7 GB mid-run in p4). fc209635 adds a stall line (run-queue wait, PSI memory/IO, swap-ins/outs, VmSwap)
  that proves or rules it out in the next run.
- **umem's state lock serialises the title's 16 mapping threads**: waits 0.3-5.4 s per line against 0.1-0.8 s of
  holds. Two holds moved out of it (umem-binds.md "Locks the title's mapping threads wait for"): pool chunk
  allocation (cfdbb5cf) and the vkQueueBindSparse calls (59bcc963). Effect unmeasured.
- Bind merging (0c704c54, in main): 25,903 binds -> 1,977 sent, calls 370 ms per 5 s vs ~1.7 s before (one run).
- Throughput (assets arriving late) is not measured yet: `VICTORY_DSTORAGE_LOG` + `<scratch>/stream4/ds.py` split
  each request into the title's submit, our scheduler, execution and the title's first look (see hand-off 4).

## State after round 3 (2026-11-27 17:00, streaming-3, branch `greenfield/streaming-3`)

- **The dip window (world 17..30 s) is renderer-CPU-bound, not lock-bound** (int-next cf6c589a): renderer busy 88-91 %,
  on CPU ~4.1 s per 5 s, its own lock waits 33-190 ms per 5 s; 13.8-14.3 fps against 16.6-17.0 settled, the extra
  ~5-9 ms a frame is texture work (refresh, placed images, uploads, let-go). *Solid* (8 runs).
- **umem's mmap/munmap now run outside the state lock** (48b23d6f, mapping.rs): no frame change (ABBA 1), title-thread
  waits unchanged within the noise. The hold was never mostly the system calls: in-game a pool_view held the lock
  28 us of which the mmap 7.7 us; **queue_bind's sparse flushes** were the rest (h1: 744 ms per 5 s, 13.5 us a call).
- **Bind coalescing** (54ec571d, `UMEM_BIND_COALESCE`, default on): a pending bind of exactly the same range is replaced
  instead of flushed first. Flushes per run ~7,000 -> ~2,750, queue_bind -20 %; frames unchanged (ABBA 2, 4 runs).
- **The hold is vkQueueBindSparse** (q1): 6.7 ms a call, ~40 us per bind on RADV, 1.7 s per 5 s of the state lock in
  the streaming phase; ~227 of 258 flushes come from bind_wait on vkback-submit, which stalls the submissions too.
  Next: (c) merge adjacent binds into one SparseMemoryBind (streaming-4), then (b) the bind call outside the lock.
- **The renderer's major faults are taken in the kernel**, not in user mode (perf: none of them) and not in the
  own-memory reads (selfread.rs: none); placed by label at descriptor writes, detile runs, fill-prepare lookups and
  create_object (t1). Naming the call needs a kernel stack (root perf / bpftrace).

## State after round 2 (2026-11-27 16:00, streaming-2, branch `greenfield/streaming-2`)

- **The present runs on the submission thread now** (bdef1adb, port of vkd3d-proton's present callback): the
  renderer neither waits for that thread at every present nor submits and presents under the queue lock. Settled
  +0.5 fps (ABBA, 4 runs: p50 64.0/64.6 -> 61.2/62.1 ms), dip p90 106/107 -> 83/91 ms. Renderer present cost
  settled 422 -> ~100 ms per 5 s. *Solid* for settled, *likely* for the dip (its phase moves between runs).
- **The dip's lock waits have names now** (84141710, `umem::lockwait`, every Mutex in umem and vkback timed by
  call site; the profile line prints the renderer's and all threads' waits). In the dip the renderer waited ~450 ms
  per 5 s on locks: umem's state lock in `budget()` 177-193 (it read two counters there), the queue lock 134-158
  (the present, gone with bdef1adb), `close_stores`/`open_stores` 110-125. Title threads (unnamed) wait **14-16 s
  per 5 s summed** on the same state lock in `pool_view` and `unview`: the mapping thread holds it through its
  mmap/munmap. Settled: the renderer waits 3 ms per 5 s.
- `budget()` lock-free (78cf4de9, held/used as atomics): the renderer's waits in the dip 312 -> 82-91 ms per
  5 s; frame times unchanged within the noise.
- What is left of the renderer's off-CPU time in the dip is not locks: sleeps 500-1300 and page faults
  13-26k minor, 200-550 major per 5 s (getrusage), i.e. system calls (ioctls) and faults.

## State after round 1 (2026-11-27 12:00, streaming agent, branch `greenfield/streaming` 5b351a62)

- **The cell after the skip is now renderer-bound when settled** (on int-next c8448e5a, after gpu-perf's clamp
  prologue): GPU 35.5-36.5 ms per present, renderer 99 % busy, 14.7 fps (c7) / 15.5 fps (s7). Before that
  prologue it was GPU-bound at 13.5-14 fps (59-62 ms GPU per present). The "30 fps settled" of the brief was the
  hold/transition stretch (8 ms GPU per present), not the cell.
- **The dip** (5-11 fps for ~10 s while textures stream, ending ~30 s after world entry by the phases cut) was
  mostly the renderer waiting off the CPU: on umem's state lock, which the title's `mapping` thread holds through
  its mmap/munmap system calls, and on setup-job submits on the renderer. Fixed on the branch: `backing_of`,
  `memory_of`, `kinds_in` lock-free from the lookup records; setup jobs through the submission thread.
- **A/B on int-next c8448e5a with the GTT cap (one run a side, ab3):** whole run 0..47 s 13.6 -> 16.2 fps,
  p90 137 -> 80 ms, p99 556 -> 277 ms; streaming phase (phases cut) p50/p90/p99 35.5/161/647 -> 43.2/90.5/338 ms;
  settled p50 66.2 -> 63.8 ms (14.7 -> 15.5 fps). Renderer per 5 s of streaming: 4035 -> 3610 ms (title_written
  677 -> 48, refresh 1065 -> 368, placed images 310 -> 98, setup submits 300 -> 0). *Inconclusive for frame
  times* (one run a side; the second pair, s8/c8, was cancelled at the hand-off), *solid for the per-label costs*
  (same direction in s1, s2, s5 on the older base).
- Texture fills are 2-4 ms of GPU per present while streaming (`gpu: texture fills`): not a GPU lever.
- The GTT line follows the driver's moving GTT budget (14.30 vs 15.55 GiB between runs today) and with it the
  let-go sweep; `VKB_GTT_BUDGET_GB` caps it for A/Bs (value in GiB: 14.64 = 14,991 MB, which is above the
  morning's 14,643 MB, so ab3 ran with no let-go in both arms; use 14.3 to match the morning).

## How to measure (scripts in `<scratch>/stream/`)

- `run.sh <run> [prev]`: perf5/run-gf.sh with STABLE_STOP=1, WORLD_SECS cap 150, binaries `EXE=`/`SO=`,
  `PERF="<after-world-s> <secs>"` (fp stacks; `PERF_HZ`, `PERF_EXTRA=--switch-events` for off-CPU). Uses the
  fp-built .so (`CARGO_TARGET_DIR=<scratch>/stream/target-fp RUSTFLAGS="-C force-frame-pointers=yes"`).
- `stream.py <run> [--rows] [--cut MS]`: each 60-present profile line placed at world seconds (lat.txt time of its
  last present), the streaming end (last line with create_object + img upload >= cut, default 50 ms), frame
  p50/p90/p99 per phase, renderer busy, gpu_busy_percent, and per 5 s of each phase the ms of every texture and
  submit label plus the counters (supersedes, let-go, refused, GPU fills, marks, refills).
- `gpu.py <run> <from> <to>`: union GPU busy and GPU ms per present from the VKB_LAT timestamps.
- `overlap.py <run> <from> <to>`: renderer busy, GPU busy, both, neither (GPU ticks mapped onto CPU time).
- `split.py` + `perf5/incl.py`: perf samples of a world window; `offcpu.py`: off-CPU time by blocking stack.
- Profile labels added (VKB_LAT only, fillgpu.rs): `gpu: texture fills (detile + copies, GPU time)`; the line
  `renderer thread on CPU N ms since the last line` (CLOCK_THREAD_CPUTIME_ID) next to `live: all events`;
  `wait: setup flush drains the submission thread`; `tex:  of which backing lookups (umem state lock)`.
- **Perf here is user-space task-clock only** (perf_event_paranoid 2): it does not see time blocked in locks or
  the kernel. Compare a label's profile ms with its perf share before you call it CPU work; b2's
  `title_written` was 11 % of the renderer by its timer and 0.9 % of perf samples.

## Measurements

Phase split by `stream.py` (cut 50 ms). Per 5 s of the streaming phase, renderer ms:

| Label | b2 (main 9fa32428) | s1 (8b2088f5) |
| --- | --- | --- |
| live: all events | 3934 | 3430 |
| on CPU | 2389 | 2293 |
| slot_reads (incl. placed image creation) | 1341 (479) | 1537 (481) |
| ev title memory written (of which backing lookups) | 565 (539) | 37 (5) |
| tex: refresh dirty (of which fill prepare) | 648 (366) | 189 (25) |
| img: upload | 357 | 252 |
| rec: vkQueueSubmit (setup) | 241 | 0 |
| present: wait for the submission thread | 123 | 224 |
| gpu: texture fills (GPU ms) | 139 | 128 |

Fill prepare fell with the lock too: gpu_fill_prepare's backing_ranges asked backing_of per piece.

A/B frame times: (filled in below once b3/s2 are in).

### The renderer's remaining off-CPU time in the dip (s3, s1's binaries, perf at 1 kHz with --switch-events)

- World +17..+30 s: the renderer was off the CPU 4.77 s of 13 s (37 %). Involuntary (preempted) only 156 ms:
  **not CPU contention**. Voluntary blocks 4.6 s, of which 3.3 s in blocks of 10 ms or more, the largest 100-256 ms,
  all around +20..+26 s (the worst frames).
- The last user-space sample before the long blocks is plain user code: `pf_add`, `clock_gettime` (vDSO),
  hash-map probes, `_int_malloc`, RADV command emission. Code that makes no system call sleeping for 100+ ms
  means a **page fault that waits**. MemAvailable stayed at 11 GB (no swap, no reclaim), so the likely wait is
  the mmap lock, which title threads hold for writing while they map and unmap (umem views and pool views
  are mmaps, the guards are mprotects). *Guess, to be measured:* s4 samples the renderer's state (D vs S) and
  minflt/majflt every 1 ms (`tstate.py`, `run2.sh TSTATE=...`).
- *Superseded 2026-11-27 (s4):* the page-fault guess was mostly wrong. `tstate.py` (renderer state every ~2 ms,
  world +14..+30 s, s1's binaries): inside batches (bstart..bend) the renderer is R 65 %, **S 29 %** (sleeping in
  a futex, condvar or ioctl wait), D 6 % (uninterruptible: page faults or I/O). 40k minor faults in 14 s, 165 major.
  So the blocks are mostly lock and wait sleeps, not faults. The sample-before-block stacks of s3 are not precise
  enough at 1 kHz to name the call (a syscall can follow within the millisecond). Threads seen in D: `dstorage`
  (file reads, expected) and `mapping` (the title's mapping thread, inside mmap/munmap), which **holds umem's
  state lock while it is in the kernel**: every renderer path that takes that lock waits for the mapping
  thread's system calls. That is the class behind both fixed waits and the next two: `memory_of` ("img: linear
  in place (try)", 262 ms per 5 s in the worst dip line, 98 µs a call) and `kinds_in` (texture provider and every
  `cpu_read_ok`, so every `read_self`). Both lock-free in 61621d67. s5 (one run): placed-image creation
  481 -> 119 ms per 5 s, the provider 152 -> 2, slot_reads 1537 -> 964; off the CPU inside events 1545 (b2) ->
  1137 (s1) -> 789 ms (s5) per 5 s. Dip frames 8.6 fps (no change); s6 was cancelled for the clean A/B below.

### The GTT line moves with the driver's budget (2026-11-27, measured)

- The GTT heap budget vkback reads (VK_EXT_memory_budget) was 14.63-14.65 GB in b1-b3, s1-s3 (09:42-10:45) and
  15.92 GB in s4/s5 (11:02 on), with GTT use 12.40 GB in both. On the higher budget the let-go sweep never ran
  (38-41k let go per run -> 0), the arena held 55.6k images (7.7 GB) instead of 18.7k (5.8 GB), watched textures
  went 17k -> 54k and settled refills 6k -> 22k per 5 s. Settled frames unchanged. So texture-churn numbers are
  only comparable at the same budget; read the memory line (`GTT use/budget`) of every run.
- `VKB_GTT_BUDGET_GB=<GB>` (bdeb2938, residency::gtt_budget) caps the budget the line reads, for A/Bs. ab3 uses 14.64.

### A/B frame times (fixed windows, `win.py`; one control pair, one fix pair, 2026-11-27 10:00-10:55)

| Run | Build | dip +15..+30 s: fps, p50/p90/p99 ms | settled +35..+50 s: fps, p50/p90/p99 ms |
| --- | --- | --- | --- |
| b2 | main 9fa32428 + diag | 8.1, 88.6 / 200.9 / 357.4 | 13.7, 71.8 / 83.6 / 90.9 |
| b3 | main 9fa32428 + diag | 7.8, 86.7 / 220.4 / 421.2 | 13.5, 73.5 / 85.5 / 120.4 |
| s1 | + backing lock-free, setup via submit thread | 8.8, 110.7 / 184.5 / 439.5 | 13.4, 73.2 / 87.9 / 107.0 |
| s2 | same | 7.9, 115.3 / 183.7 / 475.9 | 13.7, 72.4 / 86.5 / 98.2 |

Streaming-phase length by the phases cut (last line with >= 50 ms texture work): b2 23.6 s, b3 23.1 s, s1 30.0 s,
s2 29.1 s; the cut is line-grained (5 s) and moves with the scene, so read the fixed windows. **The frame rate in
the dip did not change** (*solid* for "no gain", two runs a side): the renderer saved ~0.5 s per 5 s, but the dip
is bounded by other waits (S state, the present path) and by 68-71 ms of GPU per present. Settled is unchanged
(GPU-bound).

## Hand-off 1 (2026-11-27, streaming agent, ~3 h)

Branch `greenfield/streaming` (worktree `<checkout>`), on greenfield/main 9fa32428
(merge 69069150). Commits, all signed:

- 51cfd9ee: diagnostics (VKB_LAT only): fill GPU time (fillgpu.rs), renderer on-CPU time per profile line, timers on
  the setup flush's drain and on title_written's backing lookups. Submission code moved unchanged from lib.rs
  to submit.rs (take_setup, flush_setup, flush_held, start_submitter, drain_submits; Submitter/SubState).
- 8b2088f5: umem `backing_of` lock-free (RecordData::backing); setup jobs through the submission thread.
- 61621d67: umem `memory_of` and `kinds_in` lock-free (RecordData::memory/memory_off/memory_size/kind,
  Lookup::get_or_gap).
- d43da36b, 5b351a62: oversize.txt counts (lib.rs 5751 after the merges, under int-next's 6113; live.rs 1642).
- bdeb2938: `VKB_GTT_BUDGET_GB` (residency::gtt_budget, toggles.txt), maintainer's request.
- Merges: 69069150 (main 9fa32428), 087fb2e2 (int-next 87b5fa6c), 6e69aa13 (int-next c8448e5a).
- Control arm for ab3: branch `greenfield/streaming-ctl` (worktree VIctory-gf-stream-ctl): int-next c8448e5a +
  the diag commit + the cap, no fixes. Not for merging.

Merged main 547acaf6 (f2631181; vkback + umem tests pass). The ABBA binaries were built on cf6c589a.

Ready to merge (all built, unit tests of umem and vkback incl. policy pass, ran in the game, no device loss in 12 of 13
runs; c0's loss was on the control build):
- 48b23d6f syscalls outside the lock: correct on its own, no frame change (ABBA 1), the base for (b). Merge.
- 54ec571d coalescing: flushes -60 %, no frame change (ABBA 2); toggle stays for devlost-3. Merge.
- 7542e73f per-image release semaphores: a correctness port (no fps claim). Merge.
- Diag a847d172, 809fd13a, 55972efb (span timers, cheap, atomics) and 6572c5d3, 2aadee0e (VKB_FAULT_SITES, off by
  default, halves the frame rate when on): merge for streaming-4, which needs the timers.

Shared-file changes for the merge: umem `RecordData` has five new fields (every constructor sets them);
`Memory::backing_of`'s byte count now ends at the record (a mapping's part in one window in sparse mode);
`kinds_in` and `memory_of` keep their signatures. lib.rs lost the submission code to submit.rs (conflicts
there with anyone touching flush_setup/flush_held: take submit.rs's copy). No placed.rs, residency.rs or
fill.rs semantics changed.

Device losses of 11:02 (devlost/README.md): neither change hands the GPU a new address. `backing_of`'s
value only marks textures dirty (texwatch) and goes into `FillWork.pieces` for the same matching; the fill
dispatches take their device addresses from `locate`, unchanged. A stale backing can only miss or add a refill,
never point a read at freed memory. Setup jobs through the submission thread keep their order (one channel,
in order, the same merge as batches), and their temporaries and ring pieces are freed only when the timeline
passes their serial (`retire`), as before. The fill-ring wait now may wait on a serial the submission thread
has not submitted yet: a host wait on a timeline value not yet signalled is allowed and ends once it is. The
same holds for `memory_of` (61621d67): the same TOCTOU as before (the lock was released before the caller
bound the image), and the result is still cut at the chunk's end.

### ab3 (int-next c8448e5a, VKB_GTT_BUDGET_GB=14.64 and UMEM_BINDLOG in both arms, no device loss)

| Run | Build | 0..47 s fps, p50/p90/p99 | streaming phase (cut), p50/p90/p99 | settled p50, fps | GPU ms/present settled |
| --- | --- | --- | --- | --- | --- |
| c7 | control (bin-c7) | 13.6, 58.6 / 137.2 / 555.6 | 0..33.0 s, 35.5 / 161.3 / 646.8 | 66.2, 14.7 | 35.5 |
| s7 | streaming (bin-s7) | 16.2, 61.4 / 80.4 / 276.5 | 0..31.8 s, 43.2 / 90.5 / 338.3 | 63.8, 15.5 | 36.5 |

The dip sits at different world times in the two runs (c7 +27..+37 s, s7 +15..+27 s), so compare whole runs or
phases, not one fixed window. Repeat with a second pair (`ab3.sh` runs s8 and c8 next).

### Open / next steps

1. **The present path waits for the submission thread every frame** (`present: wait for the submission thread`
   200-400 ms per 5 s; `window show` another 250-350, which includes its own vkQueueSubmit + vkQueuePresent under
   the queue lock). Proposal: hand the blit and the present to the submission thread as a job (acquire stays on the
   renderer, which never waits), as vkd3d-proton's swapchain presents on a worker
   (`dxgi_vk_swap_chain_present_task`). Present.rs, no texture semantics.
2. The rest of the S-state time inside batches (29 %): instrument the remaining waits (queue_lock takers,
   `peek_small`'s pipe mutex, `held_failed`'s submitter lock, the fill-ring and upload-ring waits) or get a
   wall-clock sampler that sees blocked stacks (eu-stack needs ptrace, which yama scope 1 refuses for the game;
   perf can't sample kernel stacks at paranoid 2).
3. The dip's GPU time per present (68-71 ms against 59-62 settled) and the settled 60 ms belong to the
   GPU-perf agent; fills are 2 ms of it while streaming.
4. Per-present renderer cost in the dip: slot_reads doubles per present for the same number of slot reads
   (42-50 ms against 23-25 settled), placed-image creation explains ~10 ms of it, the lock waits fixed here most
   of the rest; re-measure on s5/s6.

## Hand-off 2 (2026-11-27, streaming-2, ~3 h)

Branch `greenfield/streaming-2` (worktree `<checkout>`), off int-next 8378c949, main
4fd2fc72 merged (c503eeca). Commits, signed:

- 84141710 (diag): `umem::lockwait` (umem/src/lockwait.rs): `lock(&m)` with `#[track_caller]` tries first and times
  only the waits, into a per-thread table and an all-threads table (thread name, file:line). Every `Mutex::lock`
  in umem and vkback goes through it (mechanical: `x.lock()` -> `lockwait::lock(&x)`, each site keeps its own
  unwrap or poison handling). The renderer's on-CPU line moved to `lat::thread_lines` (live.rs 1657 -> 1652) and
  gained getrusage switches and faults; two new lines `lock waits of the renderer/all threads since the last line`.
- bdef1adb: present's blit submit + vkQueuePresent through the submission thread (submit.rs `Job::Call`,
  `queue_call`; present.rs `Queued`, `Presenter::settle`). Reference: vkd3d-proton swapchain.c
  `dxgi_vk_swap_chain_Present` -> `d3d12_command_queue_enqueue_callback` (command.c:26432), run at
  `VKD3D_SUBMISSION_QUEUE_USING_CALLBACK` (command.c:26653). Deviation: acquire (timeout 0) and recording stay on
  the renderer (they keep the existing reuse guard: the blit fence must be signalled or the frame is skipped).
- 78cf4de9: umem `held`/`used` per kind as atomics on `Memory` (written under the state lock as
  before, read without it by `budget()`); `can_grow` lost its unused `st`.

Shared-file changes for the merge: every `.lock()` in umem/vkback is now `lockwait::lock(&..)` (conflicts with
anyone adding or moving lock sites: keep theirs and wrap). submit.rs: the channel carries `Job` instead of
`(Vec<cb>, u64)`. present.rs `Window::show` takes a `run` callback. umem `State` lost `held`/`used`.

Tools: `<scratch>/stream2/stream.py` (stream.py plus `lk_mine`/`lk_all` per phase, renderer sleeps/faults, a fixed
17..30 s window, `pres_calls`), `ab.sh <runs>` (c = control bin-ctl, f = bin-fix, g = bin-fix2, b = bin-bud).

### ABBA 1 (int-next 8378c949 + diag; c = control, f = present on the submission thread; VKB_GTT_BUDGET_GB=14.3, all at 14,643 MB, no device loss)

| Run | dip phase (cut): end s, p50/p90/p99, fps | window 17..30 s fps, p50/p90/p99 | settled p50, fps | renderer present ms per 5 s settled (wait + show) |
| --- | --- | --- | --- | --- |
| c1 | 19.4, 37.3 / 106.2 / 288.2, 17.8 | 14.5, 66.8 / 76.1 / 89.3 | 64.0, 15.4 | 177 + 211 |
| f1 | 34.1, 33.4 / 83.2 / 215.5, 19.2 | 20.5, 33.4 / 86.8 / 215.5 | 61.2, 15.9 | 0 + 74 (213 on the submission thread) |
| f2 | 19.4, 37.3 / 91.3 / 333.3, 18.1 | 15.4, 63.4 / 71.3 / 84.7 | 62.1, 15.9 | 0 + 75 (211) |
| c2 | 21.6, 33.5 / 106.9 / 330.9, 18.0 | 13.2, 69.0 / 97.0 / 212.8 | 64.6, 15.3 | 177-310 + 211-499 |

The dip's position and length change between runs (f1's phase ran to 34 s with 846 ms per 5 s of pipeline builds
at present), so the 17..30 s window is only a rough guide; settled is the solid number.

### ABBA 2 (main 4fd2fc72 merged; g = present only, b = + budget lock-free; same cap)

| Run | dip phase: end s, p50/p90/p99, fps | window 17..30 s fps, p50/p90/p99 | settled p50, fps | renderer lock waits in the dip, ms per 5 s |
| --- | --- | --- | --- | --- |
| g1 | 18.9, 35.2 / 99.9 / 287.1, 19.0 | 15.2, 63.2 / 75.7 / 108.6 | 60.8, 16.1 | 312 (budget 251) |
| b1 | 21.9, 37.8 / 95.6 / 280.1, 18.2 | 14.8, 63.9 / 73.7 / 184.3 | 60.8, 16.3 | 91 |
| b2 | 29.5, 33.4 / 74.0 / 256.7, 21.0 | 13.8, 64.3 / 111.3 / 414.0 | 60.9, 16.2 | 82 |
| g2 | 20.2, 34.7 / 115.9 / 324.0, 17.9 | 14.4, 65.2 / 83.8 / 156.0 | 60.9, 16.1 | 437 (budget 288) |

The budget change removes ~220 ms per 5 s of renderer waits in the dip; frame times do not show it beyond the
noise (*inconclusive* for frames, *solid* for the wait).

### Open / next steps

1. **umem's state lock is held through system calls** (`pool_view` at lib.rs ~984 and `unview` ~926 on the title's
   threads, 14-16 s of waits per 5 s summed over threads in the dip; the renderer's remaining 80-125 ms are
   `close_stores`/`open_stores`). Structural fix: do the mmap/munmap outside the lock (reserve the range under the
   lock, map, then publish), as the lookup reads already are. umem's owner's call; it may help the title's
   streaming threads more than the renderer.
2. The renderer's off-CPU time that is left in the dip is mostly system calls and faults (sleeps 500-1300 per 5 s,
   13-26k minor and 200-550 major faults per 5 s against ~2-5k / 5-10 settled). Next instrument: time the Vulkan
   calls that ioctl (vkCreateImage, vkAllocateMemory, vkBindImageMemory: `img: vkCreateImage` and placed-image
   creation are labelled already) against the faults (`peek_small` reads title memory through a pipe: a fault
   there waits on the mmap lock).
3. Present, full vkd3d port: acquire and recording on the submission thread too (`window show` still 74 ms per
   5 s settled on the renderer: X events (`follow`), acquire and recording, not split yet); per-image release semaphores as vkd3d
   (`vk_release_semaphores[swapchain_index]`), since `done` is reused while a present may still wait on it.
4. Pipelines at present (`present: pipelines`) reach 846 ms per 5 s in some dips (f1): pipeline builds at present are
   a dip cost of their own (GPU-perf/pipeline owners).

## Hand-off 3 (2026-11-27, streaming-3, ~3.5 h)

Branch `greenfield/streaming-3` (worktree `<checkout>`), off int-next cf6c589a (= main
since n16). Commits, signed:

- a847d172 (diag): umem span timers (`lockwait::span`), profile line `umem ops and system calls since the last line
  (all threads)`: the time each mapping op holds the state lock, and the time in mmap / map_none / mprotect / new_chunk.
- 48b23d6f: **umem mapping ops with their system calls outside the state lock** (umem/src/mapping.rs; commit_prot,
  view, unview, decommit, protect, create_pool, pool_view, pool_chunk_kind, pool_release, destroy_pool moved from
  lib.rs). Claim (State::busy ranges, State::busy_chunks), call, publish; Memory::idle condvar. Same per-op order of
  bookkeeping and system call, same bind points (binds.rs untouched). Test concurrent_views_keep_cpu_and_lookup_in_agreement.
- 809fd13a (diag): spans lock-free per site (`umem::span!`); bookkeeping spans (insert_mapping, carve, queue_bind,
  lookup insert/remove, set_runs_before, refresh_directory); ignored probe probe_pool_view_bookkeeping.
- 6572c5d3 (diag): read_self / peek_small moved to vkback/src/selfread.rs (live.rs 1644 -> 1599); `VKB_FAULT_SITES=1`
  times them and counts their faults.
- 7542e73f: **present: a release semaphore per swapchain image** (vkd3d-proton `vk_release_semaphores[swapchain_index]`,
  swapchain.c:2635/2688/3028). Ran in h1, s1, t1 (no present errors).
- 54ec571d: **bind coalescing** (`UMEM_BIND_COALESCE`, ab, default on; maintainer-approved for binds.rs; only
  queue_bind's flush rule + drop_pending). Test rebinding_the_same_range_coalesces (old rule: 200 flushes for 201
  binds of one range; now <= 2). UMEM_BINDLOG writes `coalesced start len`.
- 2aadee0e (diag): `VKB_FAULT_SITES` also gives each profile label the faults since the previous one ended
  (pf_add -> selfread::attribute). Halves the frame rate: placement only.
- 55972efb (diag): timers inside the flush (reason, reap, vkQueueBindSparse, bind log write).

Shared-file changes for the merge: umem lib.rs lost the mapping ops to mapping.rs (anyone editing commit/view/unview/
pool_* must re-apply there; carve/insert_mapping stay in lib.rs). State has `busy`, `busy_chunks`; Memory has `idle`.
`lockwait::span(..)` is the `umem::span!` macro now. binds.rs: queue_bind's overlap rule (coalesce) and diag spans in
flush; devlost-3's reap change should merge beside it. vkback lat::thread_lines returns Vec<String>. live.rs re-exports
read_self/peek_small from selfread.rs. pf_add calls selfread::attribute. toggles.txt: UMEM_BIND_COALESCE,
VKB_FAULT_SITES. oversize.txt: live.rs 1599.

Tools (`<scratch>/stream3/`): run.sh/perf.sh (stream copies; `PERF_EV` replaces the perf event list), ab.sh (c control
bin-ctl, f fix bin-fix, h/s/t diag builds), ab2.sh (k coalescing off, j on, q on + flush timers; one binary), stream.py
(stream2's + the umem ops line per phase and a fixed 17..30 s phase), table.sh (summary per run).

### Where the state lock's hold goes (in-game spans, streaming phase, per 5 s)

| run | build | held pool_view | of it mmap | held unview | of it munmap | queue_bind | other bookkeeping |
| --- | --- | --- | --- | --- | --- | --- | --- |
| c1 | control | 957 ms (32k) | 257 | 515 ms (29k) | 174 | (not split) | |
| h1 | fix + spans | 723 (two phases) | 354 outside | 299 | 285 outside | 744 (55k, 13.5 us) | lookup 87, runs 25, directory 14 |
| k1 | fix + spans, coalescing off | 747 | 348 outside | 339 | 234 outside | 837 | |
| j1 | fix + spans, coalescing on | 503 | 377 outside | 388 | 255 outside | 621 | |

Offline (probe, one thread, release): view 4.9 us (mmap 2.1, bookkeeping 2.6), queue_bind 0.25 us. In-game queue_bind
is dominated by flushes forced under the lock: c0 7,800 flushes for ~600k binds (one per ~75, not per 1,024).

### ABBA 1 (c = int-next cf6c589a + span diag, f = + mapping ops outside the lock; VKB_GTT_BUDGET_GB=14.3, all GTT budget 14,643 MB, UMEM_BINDLOG, no device loss)

| run | streaming phase: end s, p50/p90/p99, fps | window 17..30 s: fps, p50/p90/p99 | settled p50, fps | title lock waits per 5 s (streaming) | renderer lock waits |
| --- | --- | --- | --- | --- | --- |
| c1 | 20.7, 34.2 / 100.8 / 416.3, 18.1 | 13.9, 61.1 / 95.4 / 225.2 | 58.0, 16.6 | 18.5 s | 107 ms |
| f1 | 23.6, 34.6 / 106.6 / 336.1, 17.6 | 13.8, 63.2 / 104.2 / 221.0 | 56.8, 16.9 | 16.4 s | 193 ms |
| f2 | 25.0, 38.9 / 107.9 / 311.8, 17.3 | 14.1, 60.2 / 104.2 / 266.9 | 56.4, 16.8 | 15.9 s | 192 ms |
| c2 | 23.4, 35.2 / 98.6 / 268.4, 18.1 | 13.9, 61.3 / 97.0 / 268.4 | 57.5, 16.8 | 16.3 s | 143 ms |

*Solid* for "no frame gain" in the dip and settled. The renderer's close_stores/open_stores waits went up a little (the
mapping ops take the lock twice now). c0 (control, with fault perf) lost the device at world +15.7 s (GCVM TCP read
fault at 0x8006a06a1000, normal VA, thread vkback-submit; evidence in <scratch>/stream3/c0, passed to devlost-3).

### ABBA 2 (one binary bin-co: k = UMEM_BIND_COALESCE=0, j = default on; same cap)

| run | arm | streaming phase: end s, p50/p90/p99, fps | window 17..30 s: fps, p50/p90/p99 | settled p50, fps | flushes per run | queue_bind ms per 5 s (streaming) | title waits / renderer waits per 5 s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| k1 | off | 21.9, 33.8 / 96.0 / 286.2, 18.9 | 14.1, 61.1 / 96.1 / 254.3 | 57.3, 17.0 | 6,722 | 837 | 16.0 s / 150 ms |
| j1 | on | 20.4, 36.5 / 101.3 / 343.2, 17.4 | 14.3, 62.3 / 100.5 / 196.1 | 57.2, 16.6 | 2,747 (7,469 coalesced) | 621 | 18.0 s / 165 ms |
| j3 | on | 20.7, 34.4 / 100.4 / 340.8, 18.5 | 13.5, 62.3 / 100.2 / 261.8 | 58.9, 16.4 | 2,757 (7,752 coalesced) | 599 | 17.6 s / 209 ms |
| k2 | off | 19.9, 34.5 / 103.9 / 265.7, 18.8 | 14.8, 60.0 / 84.9 / 263.9 | 58.1, 16.6 | 7,198 | 716 | 16.0 s / 246 ms |

j2 (on) is left out: the cutscene skip did not take and the stable stop fired on the cutscene's 30 fps at 32 world s;
j3 replaces it. All arms GTT budget 14,643 MB, no device loss. *Solid*: flushes -60 %, queue_bind -20 %; *no frame
change* (window and settled within the noise; settled on 16.4-16.6 vs 16.6-17.0 is not above the run-to-run spread).

### What the flushes cost (q1: bin-co2 = coalescing on + flush timers 55972efb, streaming phase, per 5 s)

- **vkQueueBindSparse: 1,727 ms in 258 calls, 6.7 ms a call, all under the state lock.** A full 1,024-bind batch
  ("batch full") takes 40 ms: RADV costs about **40 us per bind** (the VM updates look synchronous).
- Flush reasons: batch full 14 (560 ms), range changed twice 17 (21 ms); the other **~227 of 258 come from bind_wait
  at each submission, on vkback-submit**: the submission thread holds the state lock through the bind call and the
  GPU work behind it waits. Same window 17..30 s: 419 ms per 5 s in 174 calls.
- reap ~0, the bind log's file write 7 ms.
- So the state lock's hold in the dip is the sparse bind call, not the mmaps and not the bookkeeping; and the cost is
  per bind, so fewer flushes (coalescing) helped less than fewer binds would.

### The renderer's page faults in the dip

- getrusage: 13-26k minor, 100-540 major per 5 s in the dip against ~4k / 15-60 settled.
- perf `major-faults/period=1/u` + `minor-faults/period=20/u` on the renderer, +17..+30 s (h1): **no major fault
  sampled** (913 samples, all minor). A fault through get_user_pages has no maintainer registers and raises no perf event; a
  fault inside a system call's copy is kernel-mode (excluded at paranoid 2); and the kernel counts a fault as major
  when it had to retry (FAULT_FLAG_TRIED, e.g. after waiting for the mmap lock or a lock in the fault handler).
- Not the own-memory reads: read_self and peek_small took 0-4 majors per line against 100-1,400 for the thread (s1).
- Placed by the profile label ending next (t1, with VKB_FAULT_SITES' halved frame rate): write_view (descriptor
  writes) 1,995, detile runs 1,989, fill prepare's backing lookups 1,364, create_object 616, setup work 383 of 7,412.
- Minor faults in user mode (h1 perf): first touches of freshly grown buffers: `cut_parts` closure#3 memmove 25 %,
  `run_job`'s `Vec<(Vec<ValueWait>, Vec<Rec>)>` growing 22 %, an ImageView Vec in call_inner 9 %, the hash map in
  `pipelines_at_present` rehashing 9 %. Big allocations come from mmap and go back with munmap, which take the mmap
  lock for writing against the title's mapping threads. t1 places most minors at detile runs (274k) and the one-shot
  submit+idle (120k).

### Open / next steps

1. **(c) Merge adjacent binds into one SparseMemoryBind** (streaming-4, maintainer's decision): same window,
   contiguous title range and contiguous memory offset (pool views in rising order are; 64 KiB views over 4 MiB chunks:
   up to 64 binds -> 1). RADV pays ~40 us per bind, so this cuts the 6.7 ms calls directly; the ordering argument is
   untouched. Measure with q1's timers (`bind flush: vkQueueBindSparse`) and the dip window, ABBA through ab2.sh-style
   one-binary toggles. Then **(b)**: vkQueueBindSparse outside the state lock (take the pending list and a number under
   it, submit in number order, publish `queued` after the call returns); it changes bind_wait's no-cycle argument, so
   coordinate with devlost-3 (its reap change via reader_reserve is unmerged). Also worth asking: bind_wait flushes on
   vkback-submit before every submission; once binds are cheap that is fine, until then it delays GPU work.
2. **Major faults:** a kernel stack per fault names the call. Ready commands for the maintainer (root):
   `sudo perf record -e major-faults -c 1 -g -t <vkback-live tid> -- sleep 13` or
   `sudo bpftrace -e 'software:major-faults:1 /tid == <tid>/ { @[kstack, ustack] = count(); }'`.
   Candidates from t1: descriptor writes into mapped descriptor buffers (VRAM BAR), detile into staging, TTM faults that
   wait for a BO's reservation (a retried fault counts as major).
3. **Minor faults:** reuse the buffers that grow per event (cut_parts' output, run_job's queue, call_inner's view Vec,
   the pipelines_at_present map: keep their capacity) so they stop coming from fresh mmaps; measure with VKB_FAULT_SITES
   or getrusage on the renderer.
4. **Present, rest of vkd3d's port:** acquire and recording on the submission thread (window show ~66-96 ms per 5 s on
   the renderer), an acquire-semaphore ring, per-image blit command buffers. Not started: the gain is at most ~1.5 % of
   the renderer.
5. The dip itself is renderer CPU: texture work per frame (refresh 176, placed images 92, create_object 69, uploads
   61, let-go 44 ms per 5 s in the window) on top of the settled cost. That is the lever for the dip's frame rate, not
   umem's lock.

## Hand-off 4 (2026-11-27, streaming-4)

Branch `greenfield/streaming-4` (worktree `<checkout>`), off int-next f2631181 (= main
since n19). Commits, signed:

- 0c704c54: **adjacent binds merged into one SparseMemoryBind** (`UMEM_BIND_MERGE`, ab, default on; binds.rs
  `merge_adjacent`, port of vkd3d-proton `vkd3d_compact_sparse_bind_ranges`, command.c:25969; umem-binds.md
  "Merging adjacent binds"). Probe tests/sparse_cost_probe.rs: RADV's cost is per range and grows with the ranges
  bound, so an unbind that splits a range costs O(ranges): 73 ms for 64 small unbinds against 0.05 ms for one.
- a88955da: **race fix, binds.rs publish order.** A flush cleared `dirty` before its vkQueueBindSparse and stored
  `queued` after it, so a reader's `bind_wait` on another thread could skip a flush in its call and submit work
  that the flush's unbinds did not wait for (device-loss class). Now `Order::publish` (number, then flag, after
  the call, under the state lock). Staged by main after n20.
- 68cd4a8e: held list parts are indices into the shared recording (`closed: Arc<Vec<Rec>>`, `Cut`,
  vkback/src/live/listcut.rs), no Rec copies. live.rs 1,599 -> 1,524.
- a6839159: `retire` lists (lib.rs, exact.rs) drained in place with `extract_if` (they kept capacity).
- ab1a67e7: refresh_dirty shares the kept TextureInfo (Arc) instead of cloning it, plus labels
  `tex:  of which watch upkeep (set_dev)` and `tex:  of which record (setup work, its flushes)`.

### Invariant for (b), vkQueueBindSparse outside the state lock

A reader (`bind_wait`) may skip the lock only when no flush is queued or in its call: it must wait for the
number a flush has *taken*, not only for one *published*. With the call outside the lock, `dirty` can no longer
be "held by the lock". Either readers wait on the taken number (a timeline wait before its signal is
submitted, legal for timeline semaphores, needs a check on RADV), or `published` stays None until the call
returned and readers block on a flush condvar instead of the state lock. Submission order on the sparse queue
must follow the numbers (each flush waits for `tl` at n-1, so the GPU orders them; the CPU calls need a queue
mutex taken before the state lock is released, in number order).

### Round 4, second part (2026-11-27 19:59-20:15, after the usage pause; no GPU runs: the maintainer held the GPU)

- The planned ABBAs (m/n merge, b/h later commits) never ran: they waited in the lock queue when the session paused.
- main 2d4f44a9 merged (9fd54197): binds.rs from main (holds 0c704c54/a88955da + devlost-3 reader_reserve); live.rs
  keeps the cut-list `run_list(picks)` and main's move of slot_reads into live/slots.rs.
- New commits: cfdbb5cf (pool chunks made outside the umem lock), fc209635 (stall line, diag), 59bcc963
  (vkQueueBindSparse outside the state lock). Details in umem-binds.md.
- Fork leads (maintainer, rule 9): dexnom 5f4c3df4 (BENCHMARK.md): a fixed-camera waterfront showed dark materials
  while thousands of slots waited for upload, fixed by giving new textures a share of the per-pass upload budget next
  to retries; and a texture staging sample waited 846 ms on the global mapping lock, fixed with a lock over the source
  range. vkback has no upload queue or per-pass budget (uploads are recorded when a slot is written), so the first
  does not map; the second is the class of the two umem lock commits. belobug 7e82cf51 (texture store: detile, digest
  and write on its own thread): vkback's CPU-side counterpart is `tex: detile runs (cached by shape)`, run lists per
  new shape plus a buffer per shape on the renderer: 557 ms per 5 s in the cell's first streaming line, 33 ms in p4's
  open-world dip, so a candidate for the world-entry dip only. 921d8d3b ("recover sparse textures") and 5d6bd841
  (uploads in the submission prelude, frame order/flicker) are texture correctness, not throughput; not read deeper.
- Tools: `<scratch>/stream4/lines.py <vk.log>` (per profile line: fps, run-queue wait, memory stalls, swap-ins,
  mappings, pool_view/new_chunk/commit_prot holds, sparse calls, lock waits, texture work); `ds.py <run>` (DirectStorage
  stages per 5 s from `VICTORY_DSTORAGE_LOG=<run>/ds.txt`); ab.sh arms q/p/r (below), inner4.sh takes `START=`.

### Verifying runs needed (<scratch>/stream4/ab.sh; all with VKB_GTT_BUDGET_GB=14.3, UMEM_BINDLOG, DSTORAGE log, STABLE_STOP)

1. `START=prison ./ab.sh q1 p1 p2 q2`: pool chunks outside the lock (q = bin-q control, p = bin-p). Read: frames in the
   streaming window, `held pool_view`, lock waits at mapping.rs (lines.py).
2. `START=prison ./ab.sh p3 r1 r2 p4`: sparse calls outside the lock (r = bin-r). Read the same plus device losses
   (rule: UMEM_BINDLOG on, journalctl for faults).
3. `START=boat SKIP_REPEAT=6 SHOT_AT=60 ./ab.sh r3` (one run, ~2 min world): stall line during the dip (swap-ins and
   PSI memory against the major faults), and ds.py for where DirectStorage requests wait.
4. For the regress agent if still wanted: `START=prison SHOT_AT=40 ./ab.sh m1 n1` (bin-p, UMEM_BIND_MERGE on/off, shot
   each).

### Next steps

- If the stall line shows swap-ins with the major faults: keep the renderer's memory out of swap without kernel
  parameters, e.g. run the title in a user scope with `MemorySwapMax=0` (`systemd-run --user --scope`, works here
  without root: the maintainer slice has the memory controller), A/B in the boat dip. Needs the maintainer's OK (it
  changes how the maintainer's PC treats the game's memory).
- commit_prot's chunk allocation under the lock (umem-binds.md).
- Detile runs per new shape off the renderer or from a ring instead of a buffer per shape (world-entry dip).
- The rest of the open-world dip is the renderer's Execute path (perf-10's area).
