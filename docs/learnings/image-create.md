# Placed image creation in the stream-in (image-create, row 6s3, 2026-11-29)

*Merged 2026-11-29 (merge-1129): `VKB_ARENA_SIZES`, `VKB_DESTROY_INDEX`, `VKB_SETUP_RECYCLE`, `VKB_FILL_TAPE`, `VKB_RUNTABLE_ARENA` removed, behaviours plain code (rule 28).*

Branch `greenfield/image-create` (worktree <checkout>) on greenfield/dstorage b7ef486e8.
Runs, tools and binaries: <scratch>/imgcreate. Scene and baseline: stream-spikes.md (boat cutscenes,
`START=boat SKIP_HOLD=0 SKIP_REPEAT=0`, placement switches on, stream-in = world 95..140 s). One PC with other load:
measurements, not claims.

## Current state

- **Placed image creation is ours, not the driver's**: ~44-57 us of renderer time per image before, of which vkCreateImage
  1 us. Five changes (74614e012, each an A/B switch, default on) cut it to ~31 us an image and the creation label by 62 %
  (686-826 against 2,093-2,163 ms per 45 s of stream-in, ABBA a1/b1/b2/a2). *Measured, one ABBA.*
- **The renderer's share of the long frames fell**: frames >= 100 ms in the stream-in had 60-74 ms renderer busy against
  94-97 (off), renderer-class long frames 14-34 against 69-79, slow batches (>= 30 ms) 7-19 (327-831 ms) against 54-55
  (2,545-2,631 ms). The long frames are now mostly the title waiting (66 ms of a 131-148 ms long frame). *Measured.*
- Frames: on 17.0 / 14.7 fps, p99 193 / 240, >100 ms 98 / 107; off 13.1 / 12.5 fps, p99 240 / 297, >100 ms 132 / 138
  (renderer side; the display side 14.8 / 13.2 against 11.7 / 11.4 fps). Same direction in both pairs; the scene's
  same-binary spread is 12-17 fps, so the frame numbers alone do not prove it; the per-mechanism numbers do.
- What remains on the renderer in slow batches (a2): `trim_pool` ~37 ms a call in the stream-in (vkTrimCommandPool once a
  second), a setup buffer reset/allocation up to 16 ms, refresh_dirty, slot passes' non-creation work (~1 s per 45 s:
  slot cache, resolve, write_view of known images). Open list below.

## What a placed image costs (measured, m1 = bin1, instrumentation only)

- **~44 us of renderer wall time per placed image, not 0.6 ms.** stream-spikes.md's "~0.6 ms per image" divided the
  slow batches' 896 ms by images per batch, not by the 18,746 images; its own numbers give 48 us. The "40-95 ms for
  700-1,250 images in one Execute" is right. *Superseded 2026-11-29* in stream-spikes.md's terms: the per-image figure.
- **The driver is not the cost.** vkCreateImage 1.0 us, vkGetImageMemoryRequirements 0.01 us,
  vkGetPhysicalDeviceFormatProperties 0.2 us per image. Moving vkCreateImage to helper threads would save ~1 us an image.
- Per image in m1 (61,908 images in 45 s, `imgbatch` lines): arena memory + bind 13.2 us (our `Arena::alloc`: a scan of
  every free range of every block for the largest, per image), the fill's submit into the setup job 6.3 us (the setup
  flushes, 3.2 ms each, up to 37 ms in one Execute), supersede_placed 5.0 us (destroy_object's scans), view_for 1.5 us a
  call (~3.6 calls an image), gpu_fill_prepare 1.4 us, watch/keys 1.1 us, the rest < 1 us each.
- The renderer was on the CPU 92 % of the image passes' wall time; the worst passes much less (41 of 69 ms, 15 of 44 ms):
  wchan (r2, 50 Hz) puts 3.2 % of the renderer's stream-in samples in `drm_exec_lock_contended` and `amdgpu_gem_create_ioctl`
  (calm part 0.3 %): kernel allocations (command-stream growth, buffers per shape) that wait for the VM's lock, which the
  bind sender holds through its sparse binds in the stream-in (stream-spikes.md).
- Measurement cost found on the way: the per-batch `slowbatch` split built two text-keyed BTreeMaps (`prof_map`); per slot
  pass that was ~30 % of the renderer's samples (m1 perf). `lat::prof_delta` compares plain copies now.

## Tools (<scratch>/imgcreate)

- `imgbatch` lat lines (lat.rs `split_line`, from `Live::slot_reads` at index slots): a slot pass that made >= 20 placed
  images, its wall and thread CPU time, voluntary/involuntary switches, faults, and every profile label that moved.
- `imgb.py <run> [from to] [-n N]`: the imgbatch lines summed, us per image per label, the N biggest passes.
- `sb.py <run> [from to]`: slowbatch lines summed per label. `cmp.py <runs>`: one table row per run (frames, slow
  batches, image passes, per-mechanism ms). `run.sh` takes `PERF="<after-world-s> <secs>"` (perfr.sh: user-space perf of
  the renderer, no call graph) and `WCHAN=1`.

## The changes (74614e012, ABBA on bin4)

Per 45 s of stream-in (world 95..140 s), renderer ms by label (`cmp.py`); a = all five switches on, b = all off:

| run | placed creation | us per image (pass wall) | arena + bind | take_setup | detile runs | supersede | setup cb alloc | slow batches n / ms | renderer busy per frame >= 100 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| a1 | 686 | 30.7 | 180 | 15 | 8 | 193 | 48 | 7 / 327 | 59.7 |
| b1 | 2,163 | 57.3 | 970 | 460 | 71 | 317 | 89 | 54 / 2,545 | 94.1 |
| b2 | 2,093 | 54.2 | 927 | 423 | 74 | 329 | 102 | 55 / 2,631 | 96.5 |
| a2 | 826 | 31.1 | 222 | 16 | 9 | 206 | 84 | 19 / 831 | 74.2 |

| switch | what | mechanism number (on vs off) |
| --- | --- | --- |
| `VKB_ARENA_SIZES` | each arena block counts its free ranges by length: the "next block" check reads the largest in O(log n), the first fit skips blocks too short. Placement unchanged (first fit by address, as victory-gpu pool.rs `Ranges::take`) | arena + bind 180-222 vs 927-970 ms (13 -> 3.5 us an image) |
| `VKB_DESTROY_INDEX` | `destroy_object` finds an object's attachment views and target addresses through indexes, not scans of `attach_cache` / `targets_at` | supersede_placed 193-206 vs 317-329 ms |
| `VKB_SETUP_RECYCLE` | setup command buffers the GPU is done with are reset and reused (8 kept), as vkd3d-proton's allocators reset pools | setup cb alloc+begin 48-84 vs 89-102 ms; no effect on take_setup (r2 alone: 360 vs 380 ms) |
| `VKB_FILL_TAPE` | a setup job's fills (detile dispatch + buffer-to-image copy each) are taped and replayed by the recording threads (tape.rs), in a command buffer after the setup buffer | take_setup 15-16 vs 423-460 ms |
| `VKB_RUNTABLE_ARENA` | detile tables per shape are cut from 4 MiB host-visible blocks, not a buffer + allocation each | detile runs 8-9 vs 71-74 ms |

- No device loss in any of the 9 runs of this session (m1, r1, r2, ABBA, gates). Outside the stream-in (world 0..95 s) the four ABBA runs are alike
  (23.5-23.8 fps, p99 127-137 ms): no new hitches there.
- Setup recycle measured little (rule 26): (a) heavier streaming means more setup jobs, (b) the reset is still a kernel
  call (old IB buffers freed) that waits for the VM lock; (c) it is the reference's pattern. Keep, behind its switch.
- Not done, on purpose: helper threads for vkCreateImage (1 us an image: nothing to win), a per-Execute creation budget
  (a picture decision, and not needed: creation is ~31 us an image now, 1,000 images ~31 ms; the remaining spikes are
  other work).

## Open (ranked)

1. **The title's waits** are now the larger part of a long stream-in frame (66 ms of 131-148). dstorage.md says DS lag is
   not it; what the title waits for in those frames is not named yet.
2. **trim_pool in the stream-in**: vkTrimCommandPool ~37 ms a call once a second on the renderer (a2: 149 ms in 4 slow
   batches). Freed command-stream buffers go back to the kernel there (VM lock, the bind sender). Options: recycle the
   lists' command buffers as the setup ones now are (vkd3d-proton's allocator reset) so a trim has little to free, or
   trim in smaller steps. The m2 device loss (dstorage.md) also points at the trim.
3. **Kernel allocations on the renderer wait for the VM lock** the bind sender holds (`drm_exec_lock_contended` 3.2 % of
   the renderer's stream-in samples, r2): command-stream growth, buffers made on the renderer. Fewer binds (stream-spikes
   open 3) or no allocations on the renderer.
4. **Slot passes' other work** (~1 s per 45 s in the image passes beyond creation: slot cache `holds`, view table
   `resolve`, `write_view` of known images, view_for 1.5 us a call).
5. Per image still: arena + bind 3.5 us (one `get_semaphore_counter_value` ioctl per image in `arena_memory`, another in
   `hold_new`; a cached "done" from the fence watcher would drop both), supersede 3.7 us (its provider call only for
   the texture's length).

## Gates (bin4 = 74614e012, placement switches on, image-create switches on)

prison PASS (runs/g-prison: cell present 8/8, SSIM mean 0.83), boat PASS (runs/g-boat: deck present 8/8, SSIM mean
0.81), GATE_REFS=<scratch>/cleanup/refs-before.
