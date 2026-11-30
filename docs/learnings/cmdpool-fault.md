# The m2 device loss: a GPU read in RADV's 32-bit window (cmdpool-fault, 2026-11-29)

*Merged 2026-11-29 (merge-1129): `VKB_CB_RECYCLE` removed, recycling plain code (every buffer, at most SPARE_ALL); `VKB_POOL_TRIM_MS` and `VKB_DBUF0_SENTINEL` kept (debug, m2 still open).*

## Current state

- **cmdpool-2 (2026-11-29, branch greenfield/cmdpool-2, runs <scratch>/cmdpool2):** the trim stall is gone
  with `VKB_CB_RECYCLE` (every command buffer of `Dev::pool` recycled, at most 160 kept, trim only for
  overflow): in the boat stream-in (world 95..140 s) the renderer's pool time fell from ~1.4 s to < 0.2 s per
  45 s (ABBA below), 0 trims, command buffers capped at 157 over a 322 s run. *Measured, one ABBA.*
- **m2 device loss: still open, not reproduced.** The candidates got CPU checks (desccheck.rs) and a sentinel
  (`VKB_DBUF0_SENTINEL`): in 7 runs (~16 world minutes, incl. a 322 s sentinel run with the bind log) **no**
  stale-base bind, **no** title draw without a descriptor bind in its command buffer, **no** out-of-range
  descriptor slot, **no** canary write through the old base, no ledger note, no fault. A 52 s run under the
  Khronos validation layer (core + thread safety + GPU-AV descriptor checks, ~500k draws) logged **no** error.
  Evidence favours none of vkback's own candidates; see "The m2 test" below for what is left.
- The presenter's command buffer was legal on `Dev::pool` (recorded on the renderer, only submitted on the
  submission thread); it now has its own pool anyway.

## Earlier state (cmdpool-fault, 2026-11-29)


- **Open, not explained.** dstor/runs/m2 (spikes stack 01d40f413, boat, cold cache, world ~45 s): GCVM
  fault at 0x8000082f4000, client **SQC (data)** = a scalar load (descriptors, push-constant or
  descriptor-set pointers, s_buffer_load constants), MAPPING_ERROR, read. One page, four fault lines.
  It did not come back in 7 later dstor runs.
- **Ruled out (measured): the command-pool trim freeing memory the GPU still reads through vkback's own
  command buffers.** greenfield/cmdpool-fault 5679fe0c adds a ledger for every real command buffer of
  `Dev::pool` (cbpool.rs: submitted with its serial, freed only once the timeline passed it, counted
  otherwise) and `VKB_POOL_TRIM_MS=0` (trim at every retire instead of once a second). Boat, cold cache:
  s1 (greenfield/main) 56,090 trims and 135,131 command-buffer BOs destroyed in 120 world s, s2 (the m2
  stack and env) 65,236 trims / 159,026 BOs in 150 s: no fault, no ledger note in either.
- What the trim does change: before 26bb00e6 the pool's free list kept every command buffer's upload
  BO mapped, so RADV's 32-bit window (below) was densely mapped and a stray read there returned old
  bytes silently. With the trim the window has holes; a stray read into a hole faults. So 26bb00e6
  probably *exposed* the read, it did not cause it (not proven: the read never reproduced).

## Decoding the address

- RADV puts BOs made with RADEON_FLAG_32BIT in the first 4 GiB of its VA range (0xffff_8000_0000_0000 +
  <4 GiB): command-buffer upload BOs (radv_cmd_buffer.c `radv_cmd_buffer_resize_upload_buf`: 16 KiB,
  doubling; push constants, indirect descriptor-set tables, vertex-buffer descriptors), vkback's
  descriptor buffers, query pools. Shaders reach this window through 32-bit pointers (high half =
  0xffff8000), and ACO adds offsets in 32 bits, so a bad offset wraps *inside* the window.
- In m2 the page's history (VA report): first vkback's original resource descriptor buffer `dbuf0`
  (0xffff8000_0000_0000, 384 MiB, freed at startup by `use_direct_descriptors`, which moves it to BAR at
  0xffff8000_18e00000), then a run of upload BOs of renderer command buffers, the last unbound by a trim
  2.8 s before the fault. Nothing was mapped there at the fault. The GPU was current (done serial
  within ~50 ms of submitted), so no in-flight job had been recorded before that trim.
- **Read against the old `dbuf0` base** (layout: bindings 0-3 hold 2M slots of 32/32/16/16 B, bindings
  4-6 4M slots of 16 B, 384 MiB in all on RADV gfx12): offset 0x82f4000 is binding 2 (uniform texel
  buffer, read by s_load) at slot 193,536, a plausible title heap slot. So one candidate is a draw or
  dispatch whose descriptor-set base was the old `dbuf0` address (or RADV's zeroed default, which is the
  same low 32 bits): a fresh RADV command buffer has `descriptor_buffers[]` = 0, and RADV's reset clears
  only `valid`/`dirty`, not the addresses. No vkback path was found that binds a stale address: every
  bind reads `self.dbuf0.addr` at record time (lib.rs `bind_descriptors`, tape `Op::BindDescriptors`)
  and the bind cache resets at every new command buffer.
- Other candidates, not separable from m2's data: an out-of-range heap or sampler index (wraps to any
  address of the window); a torn descriptor while a slot is rewritten in place under a pending batch
  (m2's last window: 40,806 slot rewrites with a submission in flight; same class as device-loss.md H1).

## For the next occurrence

- Run with `UMEM_BINDLOG`: the ledger's `cbs <serial> [handles]` / `cbfree` / `pool trim` lines plus the
  VA report give, for a fault page in the window, which command buffer owned it, when it was submitted
  and freed. A fault on a page no upload BO held recently points at a stray offset, not a lifetime.
- A cheap discriminator still to build: keep the old `dbuf0` range reserved after the move (or create
  `dbuf0` in BAR from the start, so nothing is ever freed at the base of the window) and see whether the
  read then lands on live descriptors; or GPU-assisted validation on a short boat run.

## cmdpool-2: recycling the pool's command buffers (2026-11-29)

What the once-a-second trim destroyed: with the latency trace on (every measured run), two small buffers per
merged submission (the GPU start/end timestamps, `submit.rs`), ~650 a second, plus setup buffers past
image-create's 8 kept. Mesa's vkFreeCommandBuffers already recycles (vk_command_pool.c
vk_command_buffer_recycle_or_destroy -> radv_reset_cmd_buffer keeps the last IB and the first upload BO), so the
cost was the trim's destroy of the whole free list once a second (GEM close + VA unmap each, under the VM lock
the bind sender holds in the stream-in) and the fresh allocations after it.

`VKB_CB_RECYCLE` (cbpool.rs, default on): the ledger keeps done buffers in a spare list (reset at reuse), every
kind, at most `SPARE_ALL` = 160 (vkd3d-proton keeps 256 per allocator, command.c
d3d12_command_allocator_reset_command_pool, and never trims); only overflow goes to the pool and the trim runs
only when the ledger's estimate of the free list is non-zero. A `cbpool` lat line once a second gives the counts
(`cbp.py <run> [from to]`); renderer labels per window with `plab.py <run> [from to]` (profile lines placed by
their present).

ABBA on bin2 (= df268e8bd), boat, cold cache, placement switches on; a = `VKB_CB_RECYCLE=0` (image-create's
behaviour), b = default. Stream-in world 95..140 s:

| run | latency-pair alloc ms | trim ms (calls) | setup cb alloc ms | trims (s with a trim) | made fresh | freed into pool | peak buffers | slow batches n / ms | fps | >100 ms | p99 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| a1 | 1,091 | 238 (21) | 197 | 43 | 2,671 | 30,520 | 132 | 21 / 1,171 | 13.9 | 111 | 269 |
| b1 | 70* | under cut* | 4 | 0 | 27 | 0 | 143 | 9 / 364 | 14.3 | 106 | 258 |
| b2 | 107* | under cut* | 2 | 0 | 40 | 0 | 141 | 6 / 298 | 14.3 | 115 | 244 |
| a2 | 940 | 207 (22) | 109 | 43 | 2,622 | 31,276 | 130 | 12 / 515 | 14.1 | 113 | 252 |

\* The profile line lists only its biggest labels; in b runs the latency-pair label fell under the cut in most
lines (counted 4,412 / 6,443 allocations of ~15,000), and no trim ran (cbpool lines: 0 seconds with a trim).
The pair costs ~11 us an allocation outside the stream-in in a (1,042 ms / 46,082 pairs, world 0..95 s), ~36 us
in it: the fresh allocations after each trim wait for the kernel too. Frame numbers move little (same
direction, inside the scene's spread); the per-mechanism numbers carry the result. The trim averaged ~11 ms a call over the window (image-create's ~37 ms was the slow batches' calls, up to 74 ms).

Outside the stream-in (world 0..95 s) the four runs are alike: 23.1-23.3 fps, p99 137-142 ms, >100 ms 57-63:
no new hitches. Gates on bin2: prison PASS (SSIM mean 0.83), boat PASS (0.79); no device loss in any of the 9
runs of this session (dev1, ABBA, l1, v1, gates).

Command memory stays bounded: l1 (bin2, 322 world s, sentinel and bind log on): 0 trims after the start, 0-32
buffers made fresh a minute, buffers at most 157 (155 kept + pending), flat from minute 3 on. Each kept buffer
holds its last IB (80 KiB at first, at most ~4 MiB) and one upload BO; the kept ones are mostly the latency pair's
and setup buffers (a few commands each).

## The m2 test (cmdpool-2)

Decode, sharpened: the kernel reports the page, so the address is 0x82f4000..0x82f4fff in the window, binding 2
slots 193,536-193,791 against base 0 (one 4 KiB page of 16-byte descriptors; the round slot number is the
page, not a sign). A **scalar** (SQC) read there is a descriptor fetch (set pointer + binding offset + slot x
16). A torn descriptor (device-loss.md H1) would be *used* by a buffer/texture fetch and fault in TA/TCP at a
mixed address, so H1 does not fit this fault. Against the current BAR base (0x18e00000) the same address is
slot -25.9M of binding 2 (or ~230M with 32-bit wrap): not a heap index. So the set-0 pointer was 0 (or the old
base, the same low 32 bits).

How a set pointer can be 0 in RADV (radv_cmd_buffer.c): set pointers are emitted only for `dirty & valid` sets
(radv_emit_descriptors_per_stage); vkCmdSetDescriptorBufferOffsets marks them; a draw in a command buffer with
no bind for its bind point emits none, and the shader reads whatever the maintainer SGPR held (registers persist
across IBs). RADV meta save/restore of descriptor-buffer state looked correct (radv_meta.c restores
descriptor_buffers[0] and re-marks set 0 when it was valid).

Checks built (desccheck.rs, df268e8bd), each counted with its first example noted:
- stale base: every descriptor-buffer bind at replay against the current dbuf0/dbuf1. **0** in 7 runs.
- unbound set: Tape tracks binds per bind point of the command buffer being recorded, reset when a handle is
  handed out again (recycled handles repeat, now more often with VKB_CB_RECYCLE); bind_cached checks its cache
  against it and binds when they disagree. **0**.
- slot range: descriptor writes past their binding's count (renderer and helper), not written. **0**.
- `VKB_DBUF0_SENTINEL=1`: the old dbuf0 stays at the window base (0xffff800000000000, 384 MiB), storage bindings
  pointing at a 64 KiB canary checked once a second. l1 (322 s): **no canary write**, no fault.
- Validation layer v1 (`vvl.sh`: core, thread safety, GPU-AV descriptor checks; sanitizer, data race, vertex
  fetch, buffer-address OOB, buffer validation off), boat, 52 world s at 2.8 fps, ~500k draws: **0 errors**
  (report_flags=error). No positive control was run, so "0" assumes the layer reports on this device (its log
  line shows it loaded).

What the evidence says: vkback binds the right base into every command buffer it records title work into, and
writes no slot out of range; the m2 read did not come from those paths as far as 16 world minutes show. Left:
(1) a RADV-side set pointer of 0 (an emit path the CPU cannot see: GFX12 buffered SH writes, task/mesh gang
state, a meta op); (2) an out-of-range heap index computed by a title shader that lands exactly on base-0
arithmetic (needs the shader; GPU-AV saw none in 52 s); (3) something only the m2 stack had (dstorage timing
build, 01d40f413). Next occurrence: a devcoredump holds the hung IB and its maintainer SGPRs; it is root-only
(/sys/class/devcoredump) and was lost in m2 — a root step for the maintainer: copy
`/sys/class/drm/card1/device/devcoredump/data` right after a fault (udev rule or a root watcher).
