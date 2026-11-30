# DirectStorage throughput in the stream-in (dstorage, row 6s2, 2026-11-29)

*Merged 2026-11-29 (merge-1129): `VICTORY_DSTORAGE_SCRATCH`, `VICTORY_DSTORAGE_USER_COPY`, `VICTORY_LIVE_NOTE_SPLIT` removed, behaviours plain code (rule 28).*

Branch `greenfield/dstorage` (worktree <checkout>) on greenfield/stream-spikes 01d40f413:
bd363936f (stage log), b7ef486e8 (scratch buffers, maintainer copies, live notes off the live lock). Runs, tools and binaries
are in <scratch>/dstor. Scene and baseline: stream-spikes.md (boat cutscenes, `START=boat SKIP_HOLD=0
SKIP_REPEAT=0`, stream-in = world 95..140 s, placement switches on). One PC with other load, so these are measurements,
not claims.

## Current state

- **DirectStorage falling behind does not make the long frames.** o1 (cold cache, disk slow: 7.5 ms a read; batch submit
  -> complete 220 ms mean, p90 544, max 2.5 s; a batch older than 100 ms in flight 66-68 % of the time) had the *best*
  stream-in of the A/B (18.4 fps, p99 187 ms, 89 frames > 100 ms). The three runs with a fast disk (batches 20-21 ms mean)
  had 13.0-13.4 fps, p99 228-261, 125-132 frames > 100 ms. With DS fast, the title's long waits (>= 50 ms) fall 2-3x more
  often into moments with an old batch in flight than other moments (n1: 12 % against 4 % for > 100 ms), but no long wait
  ended within 5 ms of the title seeing a status (0 %, against 15 % of short waits), and in o1 long waits were not more
  likely during old batches (65.5 % against 67.8 %). Read: streaming *arriving* costs the frames (renderer busy 93 ms of
  a 150 ms long frame, stream-spikes.md), not streaming *waiting*. *Measured, four runs (n1, o1, o2, n2) + m1, m3.*
- **The stream-spikes numbers (190-310 ms queue wait, 3-5 ms a request, 42 % folio waits) are slow-disk periods**, not
  our scheduler's normal state. With the disk answering normally a request waits 20-40 ms (mean) and takes 1.2-1.6 ms.
  When the game disk gets slow (m2's load, m3's 130 s, all of o1) reads take 3-7 ms, queue waits 150-400 ms, p90 to 1.2 s.
- **When the disk is slow it is slow for everyone**: an outside probe (probe/dprobe.sh: QD1 16 KB O_DIRECT reads every 5 s)
  answered in 0.34-0.45 ms through most of m3 and in 4-6 ms at world 131-141 s; diskstats then show 3-7.5 ms a read at a
  queue depth of 10-17 and only 2,500 reads/s (126-163 MB/s), which is what this disk does at queue depth 1 (2,500-2,900
  IOPS). Replaying m2's slow 35 s of DirectStorage reads alone (probe/replay.py, same files/offsets/sizes, 16 threads,
  cold cache) took 5 s at 0.82 ms a read; outside the game the disk does 30k IOPS at QD16 (0.5 ms) and QD64 (2 ms).
  *Not resolved:* what throttles the disk in those periods. Candidates: the kyber I/O scheduler on nvme0n1 (target 2 ms
  read latency, it shrinks the dispatch depth; diskstats' time includes the scheduler's queue) and other processes'
  reads (m3: 68k system-wide major faults in 120..135 s, the game's threads had < 600). Needs root (debugfs kyber stats,
  or `echo none > /sys/block/nvme0n1/queue/scheduler` for an A/B; written down for the maintainer, not done).
- **Page-cache state is a big hidden variable across runs.** m1 ran warm (files cached from earlier runs): reads 0.3-0.6 ms
  from the load on. `<scratch>/dstor/run.sh` now drops the game files from the page cache before every run (`COLD=1`,
  coldcache.py, posix_fadvise DONTNEED, no root); the disk still varied (o1 slow, o2 not).

## Where a request's time goes (stage log, stream-in 95..140 s, disk normal)

Per request, microseconds (ds2.py; n = new switches on, o = off):

| run | requests | queue wait mean/p90 ms | request ms mean/p90 | read | decode | copy | notice | (guard wait) | (live wait) | other |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| o2 (old) | 146,811 | 21 / 56 | 1.32 / 3.2 | 440 | 309 | 50 | 469 | 322 | 132 | 54 |
| n1 (new) | 143,355 | 22 / 62 | 1.30 / 3.1 | 549 | 322 | 146 | 261 | 341 | 0 | 22 |
| n2 (new) | 139,906 | 20 / 56 | 1.24 / 2.9 | 527 | 317 | 135 | 237 | 299 | 0 | 21 |
| o1 (old, slow disk) | 115,775 | 267 / 685 | 5.23 / 13.7 | 4,393 | 277 | 29 | 481 | 393 | 72 | 54 |

- Requests are tiny: median source 3-6 KB (mean 30-80 KB), one file read each; zlib 80 %, zlib to pages 45 %, BCPack
  (to pages) 7 % of requests but 2.3-2.6 ms of decode each. Half of the next requests in a file are adjacent.
- All 17 queues have the same priority (2, clamped to the top class): priority ordering cannot help.
- Staging is not a limit (held ~1 MB of 32 MB, refusals ~0).
- **The notice is the biggest cost after the read**: telling the GPU side the bytes changed waited for victory-gpu's
  guards' lock (0.3-0.45 ms a request) and the live guards' lock (0.13-0.45 ms), which the renderer holds while it guards
  blocks again (a VirtualProtect per run of blocks in `live_take_written` / `live_guard`) and other workers hold while
  they open blocks. That serialises the 16 workers.

## What was changed (b7ef486e8), each A/B switch default on

| switch | what | measured |
| --- | --- | --- |
| `VICTORY_DSTORAGE_SCRATCH` | source / zlib-intermediate / decoded buffers kept per worker (upstream fbfe80ed2's WorkerScratch, plus the decoded buffer) | "other" 54 -> 21-22 us a request |
| `VICTORY_DSTORAGE_USER_COPY` | decoded bytes copied into an address skip `kernel_writing` (kernel writes only, raw reads keep it); guarded blocks opened ahead by `kernel_will_write` (lock-free look) | z requests: notice+copy 445 us (o2) -> 289 (n1, faults into the guard during the copy) -> 183 (g-boat with the open-ahead; another scene, whole run) |
| `VICTORY_LIVE_NOTE_SPLIT` (victory-gpu) | the written list has a leaf lock of its own; `live_note` no longer waits for `LIVE` | live wait 132 -> 0 us; the wait partly moved to the guards' lock (322 -> 299-341) |

Request time and batch latency did not move (1.24-1.30 vs 1.32 ms; batches 20-21 ms both) and frames did not either.
Kept under rule 26: real time off every request, more with a slower disk or heavier stream, clean (the reference's
reuse; kernel_writing only where the kernel writes; a leaf lock). The wait that remains is the guards' lock.

## Tools (<scratch>/dstor)

- `VICTORY_DSTORAGE_LOG=<run>/ds.txt` (run.sh `DSLOG=1`): R lines with stage columns, L (scheduler per second), D (drops).
  Written by its own thread now; before, the title's `is_complete` poll and submit could wait for the log's disk writes
  (rule 31). The old log's flush under the workers' line lock may have inflated stream-spikes' w1 numbers too.
- `ds2.py <run> [from to] [-b s] [-k]`: stages per bin / per request kind. `summ.sh <runs>`: frames, stages, disk, batch
  latency (S lines: status enqueued -> written; P: written -> title's first look). `corr.py`: title waits vs batches in
  flight. `disk.py`: game disk reads in a window (tsamp). `probe/rr.py`, `probe/replay.py`, `probe/dprobe.sh`:
  disk probes (read-only). run.sh: `COLD=1` (default), `DPROBE=1`, `WCHAN=1`.

## Found on the way

- **Device loss in m2** (cold cache, world ~45 s): GPUVM fault at 0x8000082f4000, SQC (data), MAPPING_ERROR. decode.py:
  the page belonged to a COMMAND_BUFFER BO whose last unbind ("internal", vkback-live) was 2.8 s before the fault; nothing
  bound there since. A submission read freed command-stream memory. Suspect: vkTrimCommandPool once a second (26bb00e61,
  residency.rs trim_pool) with a command buffer still in flight or replayed. Evidence kept: runs/m2 (binds.txt,
  kernel.txt). Not reproduced in the next 7 runs. *Unproven.*
- victory-hle's lib tests did not build before this branch (xmem.rs `umem_backs_gpu_allocations` calls the removed
  `umem::totals`); `xgamesave::a_kept_blob_past_the_link_limit_is_copied` fails. The dstorage tests pass (18/18).

## Open (ranked)

1. The frames' long part is the renderer (stream-spikes.md): placed image creation at the index slots, refresh, binds.
   DirectStorage throughput is not the lever for frame spikes in this scene.
2. The guards' lock: DS workers wait 0.3-0.45 ms a request for it behind the renderer's protect loops. Options: the renderer
   protects outside the lock (note PROTECTED first, as live_protect already does, then VirtualProtect unlocked), or page
   destinations written through our own view skip opening blocks the title still sees read-only (needs proof that vkback's
   live path only needs the note and what watch.rs's clean/absent bookkeeping still serves).
3. Disk slow periods (kyber or other processes): needs root to check; a scheduler A/B is the maintainer's call.
4. If DS should ever keep up with a slow disk: more reads in flight (readers apart from decoders), merged adjacent reads.
   Not done: o1 shows no frame benefit from DS keeping up.
