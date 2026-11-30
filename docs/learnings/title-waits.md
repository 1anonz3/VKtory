# What the title waits for in the stream-in (title-waits, row 6s4, 2026-11-29)

*Merged 2026-11-29 (merge-1129): `VICTORY_LIVE_SEND_SPLIT`, `VICTORY_LIVE_PRUNE_GROW`, `VICTORY_LIVE_REGUARD_AT_SUBMIT`, `VICTORY_REMAP_SAME` removed, behaviours plain code (rule 28); `UMEM_LAZY_UNBIND(_MS)` (kept maintainer option, off) and `UMEM_STRICT` kept.*

Branch `greenfield/title-waits` (worktree <checkout>) on greenfield/cmdpool-2 198da4087.
Runs, tools and binaries: <scratch>/twait. Scene and baseline: stream-spikes.md (boat cutscenes,
`START=boat SKIP_HOLD=0 SKIP_REPEAT=0`, placement switches on, stream-in = world 95..140 s, calm = 40..90 s).
One PC with other load: measurements, not claims.

## Current state

- **A big part of the "title wait" was our own lock, not the title.** The title records its lists on five job threads
  (plus its submitting thread); every list call goes through vklive's event buffer (`vklive::write`, one global
  `BUF` mutex). The thread that crossed 256 KiB, or made a queue call, did the whole hand-over to the unix side under
  that lock: the guards' unix call and `live_guard`, `live_take_written` with its `VirtualProtect` calls, and the
  OP_LIVE_EVENTS copy. Everyone else waited. In live_guard, the cover map was pruned (`BTreeMap::retain` over 65k+
  entries) at *every* batch once it held more than 65,536 entries: a threshold without hysteresis.
  *Measured* (timeline t2, plain runs a1/a2): threads waited 52-55 s per 45 s of stream-in for `BUF` (summed over
  threads, ~4.5 M waits), prunings took 7.5-7.9 s per 45 s under it.
- **Fixed in bafeae48c** (`VICTORY_LIVE_SEND_SPLIT`, `VICTORY_LIVE_PRUNE_GROW`, ab, default on). ABBA a1 b1 b2 a2:
  buffer waits 7.8-8.0 s (-85 %), prunings 0; title wait per frame >= 100 ms 75 / 72 -> 58 / 59 ms; title-class long
  frames 38 / 51 -> 24 / 26; renderer-side stream-in 14.5 / 13.8 -> 17.0 / 16.8 fps. Calm part p90 46.8 / 45.2 ->
  34.8 / 34.8 ms (renderer and display side alike). *Measured, one ABBA.*
- **Page remaps (bin4, one run each):** no remap of a page to itself (0 of 508k ops skipped); deferred unbind
  (`UMEM_LAZY_UNBIND=1`, j1) cut RADV unbind VA ops 57k -> 31k per 45 s, vkQueueBindSparse 31.3 -> 26.2 s per run,
  Execute end -> submitted p90 22 -> 13 ms; frames within the spread; detector 5,554 checks, no change seen. A bind
  replaced 30 % of left-bound ranges in the 1 s window (matches the bind log: 29 % rebound within 1 s).
- **The display side of the stream-in barely moved** (13.1 / 12.3 -> 13.3 / 13.7 fps, `qpresent`): the submission
  thread is now the limit there (Execute end -> submitted p90 8 -> 23 ms, p99 89 -> 110 ms; "vkQueueSubmit (with umem's
  bind flush)"): presents queue behind submissions, which wait for the bind sender's calls (stream-spikes.md).

- **Re-guarding per queue call** (1b637a316, `VICTORY_LIVE_REGUARD_AT_SUBMIT`, default on): write faults that open a
  guarded block 227k -> 197k per 45 s of stream-in (calm 256k -> 186k), blocks guarded again 677k -> 513k; frames not
  separated (one pair c1/d1). Kept (rule 26): matches the D3D12 path's per-submission asking. Most faults remain:
  ~200k per 45 s (~260 a frame) are not from batch re-guarding; their source is open (heap pages re-guarded at each
  Execute by the heap sync, textures written every submission).
- **What still holds title threads (timeline t3, bin1):** the guards' lock (`watch::guards`, GUARDS) ~2.2 ms a frame
  per job thread; ~16 ms a frame of title-thread waits in all, released by other title threads' fault handlers and by
  the heap sync's "asking" on the submitting thread (1.9 ms). DirectStorage workers end title waits *only* through
  this lock (their notice takes it): 3.5-7.7 ms a frame. The submitting thread: its own job threads 11-16 ms, heap sync
  spans 17-21 ms ("spread over threads"), SentSlots::send 3.8-4.3 ms and record::slot 2.3-3.3 ms of lock waits.

## Binds in the stream-in (b1, binds.txt + umem op counters)

- **All sparse binds come from the title's page remaps**: CopyPageMappings / XMemMapPhysicalPages put 64 KiB physical
  pool pages at virtual addresses (umem `pool_view`) and take them away (`unview`). Stream-in 95..140 s: 239,748 binds
  and 247,976 unbinds queued, all 64 KiB; after merging RADV made 130,446 bind and 55,084 unbind VA operations. Whole
  run: 632,865 pool views, 493,032 unviews, 15 commits, no placement migrations. Not commit/decommit churn: a
  "keep the backing through decommit" mode has nothing to act on.
- 55 % of unbound addresses are bound again later at the same address (median 0.8 s, 10 % within 17 ms).
- vkback's submission thread waited 10.6-13.3 s per run for the sender's call in flight (binds.rs `send`, the
  `sending` lock) inside `bind_wait`, holding the device queue lock: presents queued behind it.
- amdgpu: VA ioctls and command submission both reserve the VM's root BO, so binds serialise against submissions in the
  kernel whatever queue they are made on (per ioctl). umem already binds on its own (compute-family) queue.
- RADV 26.3 (Mesa vk_queue.c:1066, vk_device.c:236): timelines are "assisted"; a submission that waits on a timeline
  value not yet submitted moves its queue to Mesa's submit thread for good (THREADED_ON_DEMAND).

## Submission thread: what was tried

- **UMEM_BIND_NOWAIT, dropped** (built, measured, code removed; rule 26): `bind_wait` returned the prepared flush
  number at once and let the GPU wait on the bind timeline (wait-before-signal) instead of the CPU waiting for the
  sender's vkQueueBindSparse. One pair e1 (off) / f1 (on), stream-in: the vkQueueSubmit stall went (10.4 s per 45 s ->
  not in the profile's top), but "present calls" grew 0.5 -> 8.2 s per 45 s and the display side fell 16.7 -> 10.1 fps
  (title wait per long frame 66 -> 83 ms). RADV moves a queue that waits before a signal to Mesa's submit thread for
  good (THREADED_ON_DEMAND), and the present path then waits for that thread. Do not retry without a plan for the
  present (e.g. a present queue of its own that waits on the frame's own timeline value only).
- e1 (bin3, defaults as bin2) was the best stream-in of the day on the renderer side (20.4 fps, display 16.7): the
  scene's spread is wide; single runs prove nothing about frames.

## Page remaps: redundant work (bin4)

- xmem's `change` (CopyPageMappings and XMemMapPhysicalPagesScatter, 64-page groups) unmapped and mapped again a page
  that was already shown at its address (a GPU unbind and bind of the same page in umem). `VICTORY_MAP_SAME_SKIP`
  (ab, default on) skips those ops; counters on the stats line ("page remaps"). Numbers: see the AB4 table.
- CopyPageMappings range kinds: 0 a run of pool pages, 1 one pool page at many addresses (per-page binds, needed: real
  aliasing), 2 unmap, 3 leave as is (no work, honoured). Each title page is mapped twice (XMemMapPhysicalPages into the
  pool, then CopyPageMappings into the tiled heap; xmem.rs `lean` says so too); both views bind on the GPU. Whether
  the GPU ever reads the pool addresses is not proven (a GPU copy or decompression into the pool would): open.

## Deferred unbind (UMEM_LAZY_UNBIND, kept maintainer option, default off)

- Unview leaves the GPU binding in place for up to `UMEM_LAZY_UNBIND_MS` (1000); a bind of the range in that time
  replaces it (one VA op instead of two); else the sender unbinds it when the window ends (merged in its normal
  flushes, off the title's and the submission's paths), and always before the chunk range is freed or handed to
  another allocation. `UMEM_STRICT=1` forces it off.
- Stray-write detector: one left-bound range in 64 is hashed at the unview (the CPU view is still mapped then) and
  again when it is unbound (through a temporary CPU mapping of its chunk). A change while the bytes are shown nowhere
  is logged ("stray-write detector") and counted; a change while shown at another address is counted apart (fine).
  It catches writes in sampled ranges only, never reads through a stale binding.

## How it was found (tools)

- `VICTORY_TIMELINE=<s>[+<s>..],<frames>,Z:\...\tl.json` (victory-gpu timeline, existed; works in the vkback build):
  wraps the title's wait imports (WaitForSingleObject(Ex), WaitForMultipleObjects, Sleep, EnterCriticalSection,
  AcquireSRWLockExclusive, ...) and our own import table (every contended std lock of ours is a `WaitOnAddress`), with
  the waker of each wait and a stack for waits >= 50 us; spans of ours; and samples of the title's submitting thread at
  4 kHz (stack words). Writes a Chrome trace and a text summary with the chain each present came out of. Times are
  seconds since the PE read the variable (~38 s before "in the world" in the boat scene). Max 60 frames a recording,
  1 M events. The 4 kHz suspend of the submitting thread inflates lock waits of locks it holds: compare timelines with
  timelines, judge with plain runs.
- **`VICTORY_PROFILE` (the loader's stack sampler) ended the game** (EXIT 1, no message) the moment its window began
  (t1). Do not use it in vkback runs; the timeline's sampler is safe.
- twait tools: `tthread.py <tl.json> <tid>` (one thread's waits by site and spans per frame), `tsample.py <tl.json>
  <victory.exe>` (submitting thread samples by leaf and our caller; symbolizes with the build's PDB via llvm-symbolizer
  `--adjust-vma=0x140000000`), `lw.py <run> [from to]` (the new once-a-second counters: buffer waits, sending waits,
  prunings). Wine's ntdll/kernelbase addresses resolve through the exports of Proton's
  `files/lib/wine/x86_64-windows/*.dll` (`llvm-objdump -p`).
- A rebuilt victory.exe of the same source is byte-identical but for 17 header bytes, so a later build's PDB
  symbolizes an older binary of the same code.

## What the title's threads do in a stream-in frame (timeline t2, base binary, 60-frame windows)

Submitting thread (500), 61.5 ms a frame (perturbed): waits 35.5 ms, of which for its own job threads 17 ms
(`WaitForSingleObject` at title+0x56a0d, woken by the job threads), our locks ~15 ms (vklive::write 3.6,
SentSlots::send 3.0, watch::guards 2.7, record::slot 2.0, short waits 4.1), frame pacing 1.2; heap sync spans
("spread over threads" 17 ms, "made" 15 ms). Samples: 70 % in ntdll (NtWaitForSingleObject 34 %,
NtWaitForAlertByThreadId 25 %, NtProtectVirtualMemory 5 %), 25 % in our PE code (live_guard's retain 10-14 %),
~0 % in the title's own code.

Job threads (564-580): waits 46 ms a frame each, of which `vklive::write` 9-10.5 ms (calm 4-5 ms), watch::guards
1-2 ms; "a fault looked at" 2.5 ms.

Long waits (>= 5 ms) of title threads are almost all ended by other title threads (its job system); DirectStorage
workers end short waits on `watch::guards` (the GUARDS lock their notice holds): 336 ms per 60 frames in t2's 135-s
window. The chain report's "streaming: a request" parts in long frames are mostly an artefact: after a wake by a DS
worker the chain walks back through that worker's earlier requests.

- Gates on bin5 (bc20e8652): prison PASS, boat PASS, no device loss.

## Run table (boat, stream-in world 95..140 s; renderer / display fps, frames >= 100 ms title wait)

| run | binary, arm | fps renderer / display | title wait per long frame | notes |
| --- | --- | --- | --- | --- |
| a1, a2 | bin1, send split + prune grow off | 14.5 / 13.1, 13.8 / 12.3 | 75.0, 71.8 ms | BUF waits 52-55 s, prunings 7.5-7.9 s per 45 s |
| b1, b2 | bin1, default | 17.0 / 13.3, 16.8 / 13.7 | 58.2, 59.4 ms | BUF waits 7.8-8.0 s, prunings 0 |
| c1 / d1 | bin2, reguard per batch / per queue call | 17.2 / 13.7, 17.0 / 13.4 | 60.1, 67.7 ms | faults opened 227k / 197k |
| e1 / f1 | bin3, NOWAIT off / on | 20.4 / 16.7, 14.4 / 10.1 | 65.6, 83.1 ms | present calls 0.5 / 8.2 s; NOWAIT dropped |
| h1 / i1 / j1 | bin4, remap skip off / on / + lazy unbind | 16.9 / 13.6, 16.8 / 13.2, 17.4 / 14.0 | | skipped 0; unbind VA ops 56k / 57k / 31k |

## Open (ranked)

1. **The submission thread limits the display side in the stream-in** (presents behind submissions behind the bind
   sender's calls). Fewer binds: the pool-address binds (each title page is bound twice, pool + tiled heap) may be
   unneeded if the GPU never touches pool addresses: prove it first (vkback flags any GPU access in pool ranges), then
   skip them behind a switch (roughly a third of the binds). A present path that does not wait for bind flushes
   (its own queue waiting only on the frame's value) is the other lever; NOWAIT showed the naive form fails.
2. **The guards' lock** (watch::guards): title threads ~16 ms a frame in all, held by fault handlers (~200k faults per
   45 s, source of most not named: heap pages re-guarded per Execute, textures written each submission) and by DS
   notices; `title_memory_written` could skip the lock when no block in the range is guarded (PROTECTED check, as
   `writing` does).
3. **Heap sync on the submitting thread** 17-21 ms a frame ("spread over threads", LOOSE / SentSlots locks): cpu-perf-1's
   refill-loop warning applies before cutting it.
4. Remaining event-buffer contention: ~4.5 M short waits per 45 s (8 s summed): every list call takes `BUF`.
5. Scheduler latency on title threads ("woken, not running yet" 4-7 ms per long frame): CPU oversubscription
   (16 DS workers, 10 pipeline threads, records threads).
6. victory-gpu without `diagnostics` does not build (draw.rs, descriptor/sync.rs use `crate::record`), pre-existing.
