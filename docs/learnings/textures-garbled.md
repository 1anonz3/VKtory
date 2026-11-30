# Garbled textures in the world (vkback, sparse mode), 2026-11-27

## Current state (regress, branch `greenfield/play-fix`, 2026-11-27)

- **greenfield/play (bbfaade8) garbled the cell; fixed** (2d4f44a9 on play-fix). int/p1: noise blocks on the
  walls, window glass missing, a wrong red shirt texture; main f2631181 (int/n19) correct. regress/f1 (play +
  fix, START=prison, shot at 40 s): matches n19, no device loss.
  regress/m1 (build lock held, settled): 17.9-18.6 fps, as p1 (17.1-18.5), GTT budget 15658 vs 15685 MB.
- **Cause (code reading, confirmed by f1):** devlost-3's port of victory-gpu `show_new_later` (b299105a,
  `hold_new`), not the perf-9 merge (the slot write moved to slotwrite.rs unchanged). Two faults:
  1. The held slot kept its old descriptor bytes, but `write_slot` had already let go of what the slot showed
     (`slot_reset` at its top: `show_image(None)`, twin, unaligned copy) before the image is known. Without
     that keep, a retired image the old bytes name is freed and its arena memory goes to another texture:
     the noise the slot keep (4781a9be, t10/t11) had fixed.
  2. live's slot cache takes the words for written *before* `write_view`; `hold_new` did not uncache them,
     although every other path that does not write what the words name does. The retry
     (`take_retry_slots`) was then a cache hit and the slot never showed the new image. p1: ~59k holds in 60 s
     (the stats line counts them in "slots retried after a refusal").
- Fix: `hold_new` writes the null descriptor (vkback's neutral; victory-gpu `neutral_for` where it does not
  keep the old view) and uncaches the words; `take_retry_slots` no longer uncaches. Deviation from
  victory-gpu (descriptor/host.rs:3216-3248): it keeps the old view when `kin` says same, its `keep` still
  standing; vkback cannot, since `slot_reset` runs before the image is made. Cost: one Execute of null per
  fresh image's slot.
- Lesson (rule 14 proposal): a port that skips or defers a write must leave the slot consistent with the
  caller's bookkeeping: what the bytes name is still kept, and the cache does not mark the words written.
  b299105a's commit says "old content stays" without checking either; and no run of devlost-3 took a shot.

## Current state (round 5, branch `greenfield/textures-5`, 2026-11-27)

- **Hair: fixed** (h5, `<scratch>/textures5/h5/shot-1.png`; pair with the maintainer's n12:
  `<scratch>/textures5/pair-n12-h5.png`). the main character's ponytail draws; the hair visibility buffer has 785,806
  non-zero texels at 40 s (h2: 45). *Solid* for the cause (dumps before/after, one shot after).
- **Cause (measured, h1-h5):** not the positions. h1 saved the strand draw's bindless views
  (`VKB_WATCH_SAVE`, dump.rs `watch_save`): positions (94 MB raw view, slot word8/32+15), headers (+21, 141 x 336 B)
  and transforms (+18, 74 x 176 B) are all valid (strands of 30 vertices, 0.05-0.29 extents, transform word 39
  ~0.98). The vertex shader also reads a **64x320 R32_FLOAT width table** (texture slot +29, texelFetch by
  header word 33 and the vertex's segment). h2 dumped it: **all zero**. The shader's coverage output
  TEXCOORD_6 = clamp(table width x transform scale / clamped width) was then 0, and the pixel shader (2d0cace6)
  kills a fragment when TEXCOORD_6 < a per-pixel noise value (stochastic transparency; header word 35 >> 24 is a
  2x2 dither mask, all bits set here), so only pixels whose noise was exactly 0 survived: the scattered single
  pixels of rounds 3-4. The strands themselves were never collapsed.
- The table is filled every frame by CopyTextureRegion from a CPU-written upload buffer (81,920 B per frame,
  245,760 B ring). Two bugs dropped it:
  1. **Nested creation records** (PE, record.rs): `create_committed3` forwards to `create_committed`, each with a
     `Creation`; the inner wrote the record with the address, the outer a second record with none, and readers
     keep the last. All 7 "buffer resources without an address" were CreateCommitted3 (h3). Fixed: only the
     outermost creation on a thread records (fb6a3882). Same class: queue `create_x` -> `create`.
  2. **Upload memory umem does not back** (h4): with an address, the upload met "texture upload from memory that is
     not committed": the title allocator's CPU-attribute allocations stay ordinary memory (victory-hle umem.rs
     `commit_range`). Fixed as victory-gpu's footprint uploads (`upload` + `defer_fill_buffer`): staged by the CPU
     into the upload ring when the list is recorded (325337d2, fill.rs `stage_title_bytes`).
- This also explains round 3's "dropped 64x128 R8G8B8A8 upload per frame": its siblings 64x150 and 64x320 were
  dropped too (one note line counts all). h5: those tables fill (1,536 and 5,888 non-zero words). The window
  glass looks different in h5 (clearer fence): likely one of these tables; not checked against the console.
- *Superseded 2026-11-27 (parity-4, parity.md hand-off): readbacks into memory umem does not back now land after
  the list (046b8caa; they are the exposure meter's 5x1 and 1x1 float targets), query results and labels too
  (f831818e); the uncommitted buffer views of r1 are stale descriptors (nulled, as victory-gpu).* Was:
- **Open, same class (rule 21):** texture readbacks *into* memory umem does not back (h5: "texture readback into
  memory that is not committed: 0x68d10000", ~200 per window). victory-gpu defers them (`defer_read_back`: copy to
  a host buffer, write the title's bytes after the list ran). Not ported. Also open: "buffer view over memory that
  is not committed: 0xc9b2e0000 len 71896" (13-195 per window), not looked at.
- **h6** (branch at 5649320c = fixes merged with greenfield/main 4fd2fc72): hair draws (`<scratch>/textures5/pair-n12-h6.png`),
  visibility buffer 794,646 texels, width table 5,696 non-zero words, 15.2-15.3 fps late in a 40 s window (not settled; n13
  settled 15.7), GTT 12,543/15,903 MB, no device loss. Branch commits: 1db4450e (diagnostics), fb6a3882 (record),
  325337d2 (staged uploads), 68e5faa5 (merge), 5649320c (lib.rs size: code moved, no change).
- Tools: `VKB_WATCH_SAVE=<dir>` with `VKB_WATCH_SHADER=<hash>` and a trace frame (run6.sh `TRACE=1`): every slot
  near the push words, buffers whole, committed and evictable textures' mip 0. `<shot>.dump` lines by image
  description found the table (`64x320 R32_SFLOAT`). Runs: `<scratch>/textures5/h1`-`h5`.
- Lesson (rule 14 proposal): a note that prints one example per kind hid that three uploads, not one, were
  dropped. When a note's count is a multiple of the frame count, list the distinct examples.

## Current state (round 4, branch `greenfield/textures-4`, 2026-11-27)

- **Flat blocks: fixed** (t19, two shots, `<scratch>/textures/t19/shot-1.ppm`, `shot-2.ppm`; before:
  `t17/shot-2.ppm`). Head, shirt and "INMATE" are clean. Cause (*measured* in the t13 trace): the title's
  lighting compute in list 115 (compute f0c91b4d / 570f1473, 257 groups) writes a 2560x1440 D16S8 texture
  through two UAVs, R16_UNORM of the depth plane and **R8_UINT of plane 1** (UAV words `[62, 4, 0, 1, ...]`).
  vkback gave every UAV of a depth texture the depth-plane twin in that twin's format, so the stencil masks
  went as R16_UNORM into the depth twin (and from there into the depth plane at list close) and the stencil
  plane was never written: it kept old values for many frames, which is the "stale tiles" of round 3.
  Ported victory-gpu's per-plane twin (83072053, parity.md rank 3). t18/t19 log "colour twin made: stencil
  plane: 2560x1440 D16_UNORM_S8_UINT as R8_UINT" once per run. *Solid:* t20 (stencil twin alone, no
  read-only DSV port) is clean too, and t22 (all commits on main 23a212bd, b0dca7c2) as well
  (`t22/shot-2.ppm`).
- **Read-only DSVs ported** (de464c96): t18 counted 17,755 binds of a DSV with both planes read-only per
  ~60 world s, and vkback kept the pipelines' depth writes. Now depth write enable and the stencil write mask
  are dynamic and turned off per read-only plane, as vkd3d-proton (command.c:15350, 8481-8493). t19: 12,128
  such draws in the last five seconds window that reported.
- **Lead (b) ruled out:** no ExecuteIndirect with max != 1, no unknown signature, no unsupported argument
  type in t17 (each would be a note).
- **Hair: not fixed; narrowed.** The main character's hair strands are missing (scalp only). The hair
  is strand geometry, not cards: list 74 draws 8,862 / 2,398 / ... instances of 4-100-vertex triangle strips
  (vertex 1df91ec8, pixel 2d0cace6, no vertex buffers, topology 5) into a 2560x1440 **R32G32_UINT
  visibility buffer** with the main D32S8 depth (stencil ref 69). Then a tile classification compute
  (bfad8c67, 320x180 groups), an argument builder (9854c48c, 1 group) and eight ExecuteIndirect resolves by
  class (args at buffer 0x68001bf0 offsets 0x0-0xe0; t13: class 0 18 groups, the rest 0).
  t19's dump (`<shot>.dump`, effb7645) of that visibility buffer at 20 s: **70 non-zero texels**, single
  scattered pixels over the head (x 475-946, y 389-1345). So the strands rasterize to almost nothing: single
  pixels, not lines, which points at strands collapsed in length (positions) more than at width or depth.
  The strand vertex shader reads a 94 MB raw buffer written in list 36 by compute 0e45e59e (289 groups, among
  ~900 skinning/simulation dispatches) and two small placed buffers. Not checked yet: whether those inputs
  hold valid strand positions (next: dump the raw buffer's strand range, or skip 0e45e59e and see if the 70
  pixels move), and the hair pipeline's conservative raster / forced sample count (parsed in
  frame/src/gfx.rs, applied nowhere and not counted: a rule 5 gap).
- **Conservative rasterization ported** (c25ad370, as vkd3d-proton state.c:3757-3770): t21 made 9
  pipelines with it. The hair visibility buffer stayed sparse (t21: 52 texels, t22: 33), so it is not the
  hair cause; kept as correct parity. ForcedSampleCount is ignored and noted, as vkd3d-proton does.
- **Hair strand vertex shader** (1df91ec8, read with spirv-cross from the shader cache): per instance a
  strand of a group; group header in a structured buffer of 336-byte records (84 words, group = root
  constant word 3, e.g. 107), positions as 16-bit unorm in the low halves of 16-byte records of a raw view
  (offset from header words 21/27/31/32), scaled and biased by half floats in header words 24-26, then a
  176-byte transform record; half width = half(root word 2 >> 16) / 256 x the transform's scale, clamped to
  0.000001-0.01, offset by +-0.5 across the strand. If the position records are zero, every vertex of a
  strand lands on its group's bias point: single pixels, which is what the dumps show. The 94,371,840-byte
  raw buffer (t22 dump `t22/shot.dump-6aad5a70-buffer.raw`) has 12.2 M of 23.6 M words non-zero, so it is
  not empty as a whole; whether the strand ranges are is open (needs the header records to find them).
  Next: dump the 47,376-byte header buffer (141 x 336) with the raw buffer in one shot and decode the strand
  ranges offline, or find which of the ~38 dispatches of compute 0e45e59e in list 36 write them and whether
  vkback drops those writes (correctness's dropped-store counter on main 23a212bd may already show it).
- **Hair buffer mapping (t23-t26):** the 84-word group headers are the 47,376-byte placed view (141 x 336 B,
  indexed by root word 3), the transforms the 13,024-byte placed view (74 x 176 B), positions most likely the
  94,371,840-byte raw view (its first words are packed vertex data, not headers). Placed views have no buffer
  resource, so `addr <hex> <bytes>` dumps were added (58ba1545); the address comes from the same run's trace
  (`<scratch>/textures4/mkdump24.py`), because it moves between runs (t13 0x10dd1070, t24 0xfbbb380, t25
  0xfbc2a40). t24 lost the race (the 20 s trace frame outlasted the 40 s dump slot); t25/t26 missed the header
  view because the trace prints a draw's slots only when they change. **Not decoded yet.**

### Hand-off (round 4, about 3 h)

- Merged: the stencil twin and the rest of greenfield/textures-4 up to b0dca7c2 are in main (a62748af, verified
  n10: clean, 15.3 fps). After that on the branch: 58ba1545 (address dumps), merges of main 8343c77c.
- Hair, next steps (cheapest first):
  1. One run with a `<shot>.dump` of `addr <header> 47376`, `addr <transforms> 13024`, `buffer 94371840` in the
     same present as the hair draw, the header address taken from that run's own trace by scanning the whole
     trace for the 47,376-byte view *bound to the hair draw's table* (handle 0xaf77700 + 0x1a0 in t13/t24), not
     the first match. Then `<scratch>/textures4/strands.py <header> <positions> 107 18 ...`: if a group's position
     records are zero or past the buffer, the strands collapse (what the visibility buffer shows).
  2. If the records are zero: find which of compute 0e45e59e's ~38 dispatches in list 36 (or another list) write
     them, and check the dropped-store counter (correctness, main) and whether those writes go through a view the
     strand shader's table names differently (raw twin vs structured view).
  3. If the records are valid: the vertex shader's descriptor offsets (root words 8/9 plus 480/576/672/928 bytes)
     against vkback's table layout, per the translator's user_data entries.
- Ruled out for the hair: alpha to coverage, sample mask, strip restart, interlock (parity-pipe census: none
  in the cell), conservative rasterization (ported, 9 pipelines, no change), refused textures (7 per run).
- Tools: `<shot>.dump` (lines `<w>x<h> <vk format>`, raw files per aspect), `<scratch>/textures4/run6.sh`
  (run5 = run4 + `DUMPDIR`; run6 makes the run dir absolute: t18 lost its shots because `VKB_LIVE_SHOT` was
  relative and the game resolves it from its own cwd), `<scratch>/textures4/dumpstat.py`.

## Current state (round 3, branch `greenfield/textures-3`, 2026-11-27)

- **Flat blocks: still there.** In-run pass bisection (t14-t16) has ruled out every pass from the
  lighting compute on, plus the forward/glass and post passes (details below). They are *not* a
  sync race (`VKB_SYNC=global`, t13), *not* ROV/interlock (no ROV pixel program in the scene), *not*
  placed buffer views' FirstElement (no placed view has one, t12), and *not* retired images (keep
  fix in, t13+). Open: lists before the lighting compute (see t16 below).
- **Glyph boxes in the control hints: fixed** by f8436891 (A8_UNORM viewed as R8 with (0,0,0,R), parity.md
  #4). Before (t14/t15): M, d, t and h drew right, and every x-height lowercase glyph was a solid box
  (`<scratch>/textures3/glyph-crop.png`). t17: "Move around / Move the camera" reads right. *Solid*
  (two shots in one run).
- **The blocks are stale tiles of a buffer kept from frame to frame** (t17, *measured*): after shot
  6 (compute of lists 46-82 skipped: a dark frame), shot 7 with no skip shows **dark** blocks where
  shots 3-5 showed bright ones, while the rest of the screen updated. Some tiles of a temporally kept
  screen buffer are not written for many frames. Lead: a tiled pass whose tile list or indirect
  dispatch leaves tiles out (classification compute -> ExecuteIndirect dispatches over tiles; vkback's
  ExecuteIndirect takes a single argument (parity.md), and indirect dispatches go through
  `clamp.comp`). Also suspect parity #3 (no stencil R8_UINT twin: victory-gpu says the tiled lighting
  writes masks into stencil and draws each class with depth "equal").
- **Residency:** with bec2a103 (BC image size in blocks) refusals went from 156,367 (t11) to **0**
  (t12-t15); let go idle 37-39k per run. VRAM 10.8-11.0 / 15.1 GB, GTT 12.4 / 14.6 GB.
- **Dropped uploads are not from heaps:** heap-umem.patch ran in t15 and changed nothing: still 7
  buffers without an address, and dropped uploads/readbacks per present stayed as in t14 (1,377 / 918
  at 1,822 presents vs 1,350 / 900 at 1,748). Reverted (082f5cef). Each frame drops one of three
  small uploads: 64x128 R8G8B8A8 (fmt 28) from buffer 0x68002050. Its siblings 64x150 fmt 29 and
  64x320 fmt 41 have addresses. The 7 buffers come from some creation path that notes no address.
  Candidates: `Memory::new` (resource.rs:1079: `alloc_zeroed`, never `record::noted`), hit when the
  title allocator is not registered yet, or `create_at_address`. Next: log the creation entry of
  those ids on the PE side.

### What round 3 changed

1. **Placed buffer views decode FirstElement** (7b1d6752): words 0-9 through `viewdesc::buffer`,
   as victory-gpu `buffer_range`/`unordered_range`. The old "holds other bits" note was about word
   3 (SRV padding). A note counts placed views with first != 0: none in t12.
2. **MipLevels 0 = full chain everywhere** (929b33e6): `ResourceDesc::mip_levels` (frame/d3d.rs),
   as victory-gpu `mip_count`. It replaces `desc.mips.max(1)` in make_image, alias_at, the
   linear-in-place check and texture_estimate. A note counts textures made with MipLevels 0.
3. **Retired images live while slots show them** (4781a9be): every retirement goes through
   `retire_image`. An image a slot still shows is kept (`kept_shown`) until the last such slot is
   written (`show_image`), as victory-gpu's host slots keep a reference to their resource
   (descriptor/host.rs:2836 `keep`). t13: 63 events (81 slots in the first). No regression.
4. **bufview.rs** (db2f6143): buffer-view writes moved out of lib.rs unchanged. The lib.rs
   allowlist is down to 6163.
5. **Pass bisection tool** (28ad6024, 7540e484): `<VKB_LIVE_SHOT>.skip` replaces the skip list
   mid-run. Entries are pipeline ids or **shader hashes**. Ids are title handles and differ between
   runs, which is why t14's id lists matched nothing. `<scratch>/textures3/run4.sh` (SKIPDIR=<dir
   of files named by shot second>), `ops.py` (pipelines of a `shot.trace.txt` with list order,
   kinds, targets), `mkskip.py` (skip hashes by list range and kind).

### Pass bisection of the blocks (t13 trace, t15/t16 shots)

t13's frame trace: 1,366 pipelines (`<scratch>/textures3/t13-pipes.tsv`, column 2 = list order).
t15, each shot skipping one group (by shader hash). **Blocks remained in every shot:**
- list 123 graphics (180 pixel programs; targets RGBA16F + R32_UINT + D16): window glass changed
- lists 124-138 graphics (34): glass gone, view through the window clear
- lists 115-122 compute (385, the lighting compute)
- lists 141-151 (75, post: bloom/DOF chain): ghosted second head
- lists 123-140 compute (103)

t16 (by shader hash): skipping **compute in lists <= 44 lost the device** at the next present (1505). Those
programs likely write indirect arguments that later ExecuteIndirects read, so a skip there turns into
garbage dispatch sizes. Skip lists must stay off producers of indirect arguments. `run4.sh` now ends the
shot loop when the game has exited; t16's loop held the GPU lock ~9 min after the loss.

6. **Texture view components and the stencil aspect** (f8436891, parity.md #2 and #4). `ViewKey.comps`
   comes from `viewdesc::components`: vkd3d's `vkd3d_set_view_swizzle_for_format` (resource.c:5590)
   composed with the SRV's `Shader4ComponentMapping` (resource.c:5646-5730, 5799). Stencil SRVs of
   depth images (22/47/120) view the STENCIL aspect as (0,R,0,0), A8 as (0,0,0,R), and X8 with alpha 1.
   UAVs get no swizzle. Before this, stencil SRVs read the depth plane, and A8 coverage landed in red with
   alpha 1. Unit test `components_follow_vkd3d`. t17: glyphs fixed, blocks unchanged.

t17 (f8436891, shot by shot): 20 s none: blocks. 26 s lists >= 152 skipped (8): no head block in this
shot, shirt partly. 32 s lists 84-113 graphics (117): blocks, now bright solid on the bunk and poster.
38 s none: same. 44 s lists 84-113 compute (19): same. 50 s lists 46-82 compute (90): the frame goes
nearly black. 56 s none: **dark** blocks where they were bright. Refused 7 per run, fps 13-15 in the world.

### Hand-off (round 3, about 3.5 h)

- Commits on greenfield/textures-3 after 6e6fe9fe (6e6fe9fe is in main as 9fa32428): 7540e484 (skip
  lists by shader hash), a2413b40 + revert 082f5cef (heap-umem, no effect), d406ad92 (main merged),
  **f8436891 (view components and stencil aspect: fixes the glyphs)**.
- Next for the blocks:
  1. Find the temporally kept buffer. Its tiles freeze, so skipping its writer changes nothing new and
     skipping its tile-list producer freezes more. In the t13 trace, look at lists 69-82 for compute
     that writes a 2560x1440 (or half-res) UAV through ExecuteIndirect. Read their indirect argument
     buffers at a shot (`VKB_TRACE` prints `[indirect]` words) and compare the group counts with the
     tile count.
  2. Check vkback's ExecuteIndirect for command signatures with max > 1 or a count buffer
     (parity.md: "single-argument ExecuteIndirect").
  3. Port parity #3 (stencil R8_UINT twin for UAVs of the stencil plane, victory-gpu resource.rs:362-456,
     descriptor/host.rs:4126-4150). Not started.
- Bisection rules learned: skip by shader hash; never skip indirect-argument producers (t16 device
  loss); judge stale tiles by changing the frame and looking for frozen regions (t17 shots 6-7).
- Dropped 64x128 R8G8B8A8 upload per frame (buffer without an address): open, see Current state.

## Current state (round 2, branch `greenfield/textures-2` at fb98b02c, 2026-11-27)

- **Posters and walls are clean; the head's and posters' noise is gone** in t11
  (`<scratch>/textures/t11/shot-1-small.png`, PE and unix side both from the branch). *Solid* (one shot).
- Still wrong: the **flat screen-aligned blocks** (head, shirt, posters, bunk). Not texture contents (texcheck
  equal); a screen-space pass. Not started this round.
- Residency is still the limit: 156k "texture refused (VRAM budget)" per run in t11 (t10: 435k). GTT sits at its
  line (12.4 of 14.6 GB, title memory in GTT), so that line refuses, not VRAM (10.7 of 15.2 GB).
- Dropped uploads ("texture upload of unknown resources", ~5.8k per run): the source buffers are placed in
  D3D12 heaps whose memory victory-gpu takes from its own allocator in vklive mode (`create_heap` ->
  `Memory::new`, never noted), so vkback has no address for them. Fix prepared, **not run**:
  `<scratch>/textures/heap-umem.patch` (heaps from the title allocator when `vklive::on()`, like committed
  resources; `for_resource` notes the address). Needs a PE build plus one run.

### What round 2 found and changed

1. **Stale placed textures by the start rule** (12574d74). vkback retired every placed texture that overlapped a new
   one at full size, so streamed neighbours retired each other at every view write. t5: 131,415 supersedes and
   ~8,000 refills per 5 s in a still room. victory-gpu's default `Rule::Start` (descriptor/host.rs:600-720) makes
   only those starting within the 4 KiB head block stale, and at the same address only those with another length.
   Mirrored. `placed_at` is now keyed by (address, id): two descriptions of one span used to overwrite each other's entry.
2. **Levels held** (12574d74, 0c92e3da). Placed textures are filled and watched from `read_from(first_mip(view))`
   on, over `bytes_from` of their memory (frame tiling, ported from victory-formats texture.rs:607 and victory-gpu
   resource.rs:1324). "title memory unreadable" went from 30,486 to 2-373 per run, and refill bytes per refill
   rose (no neighbours' pages). The detile-run cache must be keyed by the first level as well (0c92e3da). Without
   that, held fills used runs of another level range.
3. **Base-level images** (fb98b02c). As victory-gpu's host copies (`base_level`, `Made::base`): a held texture's
   image has only its held levels (`Img::base`). A view that starts lower replaces the image (`REPLACED`).
   This is what made t11 clean. With heap-sync every slot reaches vkback (perf-5), so full-chain images filled
   the card and the textures that mattered were refused (t10: arena 15 GB in 3,800 images, room black).
4. **Address 0** (966a6d68). 12574d74 read placed shader views at address 0 as null views. t7/t8 then showed a
   **culled world** (no room, buildings or character, the same view each run). Back to one image per
   description there, as victory-gpu `texture_at`, but address 0 makes nothing stale. t10 counts: 51,584 views
   at 0, **no target registered at 0** and none answered by one, so the shared address-0 key in `targets_at`
   is unused. *Open:* why zeros from a null view cull the world when a cleared image of the same
   description does not (component defaults for missing channels? a view type mismatch?).
5. **Candidate (a), retired images still shown**: a diagnostic now notes every image retired while a descriptor
   names it. t10/t11: 19-47 events (66-126 slots, e.g. slot 98 and a stride-4096 run 368374, 372470 ...),
   none from the idle sweep. Small, but it exists: those slots read freed arena memory. *Next:* find what
   writes those slots and why vkback's slot tracking misses them (they are not in `img_slots`).
6. Bisect lesson: run both sides from the same tree. t7/t8 used port2/vk50's exe (85a6021f) with a new .so. That
   happened to work here, but the maintainer flagged the untested mix. `run.sh` now takes `EXE=`, copied as victory.exe.

### Numbers (round 2)

| run | build | fps (world, late) | supersedes | refused | picture |
|---|---|---|---|---|---|
| t5 | round 1 (vk50 exe) | 11-15 | 131,415 | 152 | posters noise, head blocks |
| t7 | + start rule, held, address-0 null (vk50 exe) | 15-17 | 3,724 | 0 | culled world (address-0 null) |
| t8 | t7 + run-cache fix + main 920daca7 unix | (texcheck) | 4,867 | 0 | culled; texcheck 174 same, 6 differ (video frames) |
| t9 | branch PE + .so, address-0 null + alias | 1-5 | 30,328 | 277,732 | no shot (timeout) |
| t10 | branch PE, address 0 as before | 15 | 14,241 | 434,781 | room back, interior black (refused) |
| t11 | + base-level images | 13.6-14.5 | 26,149 | 156,367 | **walls, posters and character clean**; flat blocks remain |

### Next

1. The flat blocks (task 2 of round 2, not started): find the screen-space pass. Pass-level shots or a RenderDoc
   capture, per running-the-game.md.
2. Run heap-umem.patch (PE) for the dropped uploads and readbacks.
3. Residency against the GTT line: what holds GTT (title umem ~11.7 GB, plus arena spill?), and whether the
   room line should count the arena placement. perf-5 owns the broader residency question.
4. Candidate (a) slots (point 5 above).
5. Possible bug seen in passing: `make_image` takes `desc.mips.max(1)`, so a description with MipLevels 0 (the
   whole chain in D3D12) gets one level, while frame's `TextureInfo` counts the whole chain. Not checked whether
   the title uses 0.

## Round 1 (below)
Textures agent, branch `greenfield/textures` (from greenfield/geometry 85a6021f, merged with greenfield/main
fa6d7eac, then a6c845c9). Runs: `<scratch>/textures/t1` .. `t6`, the vk50 env without its debug switches,
shots 150 s after world entry in the same room as `port2/vk50/shot-1.png`.

## 1. Writes through the pool window never matched in sparse mode (fixed, 40f51217)

- texwatch matched a write through another view of a texture's pages (DirectStorage into physical pages,
  reported at the pool window's address) by umem's device address (`locate`). In sparse-window mode that
  address is the view's place in the window (bias + title address), **one per view**, so such writes never
  matched and the texture kept the old bytes of the recycled pages. *Solid.*
- Fix: `umem::Memory::backing_of` (chunk device address + chunk offset: the same for every view of the
  same pages, in both modes); `TitleMemory::backing`/`backing_ranges`; `FillWork.pieces` are backing
  ranges. The 5 s line counts "through another view": t1 210,419 of 391,788 marks, every one of them
  missed before. *Solid.*
- Picture: the yard outside the window (noise blocks in vk50) is clean from t1 on. *Solid* (t1, t4, t5).
- Rule 21 search (sparse mode, device address as identity): only texwatch used it. Other device address
  uses in vkback are GPU access (buffer views, fills, exact copies' write-back, indirect sources) and
  stay right in sparse mode. Title-address keyed maps (`placed_at`, `targets_at`, `mem_watch`) never see
  aliasing through another VA; that is the D3D12 path's model too.

## 2. The texture contents equal a fresh detile of title memory (measured, t4)

- `<VKB_LIVE_SHOT>.texcheck` (c99f1696, 4a0537ff): for every GPU-filled texture some slot shows, the detile
  runs again into one readback buffer, the image is copied into another with the same regions, compared per
  subresource. t4 at 150 s: **6,457 of 6,462 equal**, 5 differ (three 1920x1088/960x544 linear video-like
  frames 17-45 %, two by a few bytes), none marked dirty. 367 not checked (fill refused). *Solid.*
- So after fix 1 the remaining garbage is not stale contents. It is either the wrong memory/description for
  some textures, images used after vkback retired them, or not texture contents at all.
- Pitfalls of the diagnostic itself: no `device_wait_idle` (t2 hung: submissions behind title waits);
  no fill-ring pieces (tagged with the next timeline serial, which no texcheck submission reaches: t3
  hung in the ring-full loop of `gpu_fill_prepare`).

## 3. ResourceMinLODClamp: correct, but not the cause (f66cb986)

- vkback ignored a texture SRV's `ResourceMinLODClamp`; it now mirrors vkd3d-proton
  `vkd3d_setup_texture_view` (resource.c:5806-5830) with VK_EXT_image_view_min_lod. t5: **0 views with a
  clamp**: this title does not set it. *Solid.* The change stays as D3D12 semantics; it fixes nothing here.

## 4. Still open (t5, maintainer's n1 on a6c845c9)

*Superseded 2026-11-27:* the noise was candidates 2 and 3 plus residency; see Current state (round 2) at the top.

- **Flat blocks**: screen-aligned rectangles over the character and walls (the "grey squares on the head" of
  vk50). Screen-aligned, so most likely a screen-space pass (a tiled compute or a render target region), not a
  texture's contents. Next: RenderDoc, find the pass that writes them.
- **Noise on the head and posters**, varying run to run (t4 posters mostly clean, t5 noisy). The D3D12 path
  shows clean character textures (port2/d12a/cap/frame-3101.png) with the same detiler and the same bytes,
  so vkback samples something else for these textures. Candidates, by order:
  1. a view still names an image vkback retired (supersede by overlap, let-go idle), whose arena memory now
     holds another texture: t6 A/B with `VKB_KEEP_DESTROYED=1 VKB_TEXTURE_SWEEP=0`;
  2. superseding by the **whole** layout: the D3D12 path supersedes and reads by the held bytes
     (`resource::placed_bytes_from(desc, first_mip(view))`, descriptor/host.rs:2640; resource.rs:1311-1385).
     A texture whose unloaded large levels lie under the next texture is retired by that texture's
     placement in vkback, and vkback's watch ranges cover its neighbours (8,000 refills per 5 s in a still
     room, about 1.2 GB);
  3. fills refused when part of the layout is not committed (27-30k notes "title memory unreadable"): the
     image stays cleared, while the D3D12 path uploads the held levels only (texture.rs:1648-1663,1877).
- The 64x128 upload copies from a buffer resource without an address are dropped ("texture upload of unknown
  resources", 1,761 per frame in the vk50 trace, lib.rs `copy_texture_region`). Small, but a silent gap.

## Numbers

| run | build | fps (median, world) | picture |
|---|---|---|---|
| vk50 | 85a6021f + debug switches | (not compared) | yard, walls and posters full of noise blocks |
| t1 | + backing match | 13-15 | yard clean; head, posters and shirt still wrong |
| t4 | + merged fa6d7eac, texcheck | (stalled by texcheck) | yard and walls clean; head noise, a few posters |
| t5 | + min LOD clamp | 11-15 | posters noisy again, flat blocks |
| t6 | a6c845c9 merged, `VKB_KEEP_DESTROYED=1 VKB_TEXTURE_SWEEP=0` | 22-35 before the world | device lost at present 1302 (memory, 5 GB left), no world: inconclusive |

vk50 ran at about 4 fps with its debug switches and is no baseline. The maintainer's n1 (a6c845c9, without
these commits) had 15.7 fps median. CPU cost of the refills in t5: "tex: refresh dirty" 18 ms + "title
memory written" 13 ms per 5 s (8,000 refills, about 1.2 GB of GPU fills per 5 s in a still room; their GPU
time is not measured).

## Hand-off (2026-11-27, about 3 h)

- Merge: greenfield/textures (fix 1, texcheck, min LOD clamp, merged with a6c845c9).
- Next: (a) RenderDoc frame of this room (rule 19): the pass that draws the screen-aligned flat blocks, and the
  head's texture: its address and description against the D3D12 path's for the same address. (b) A narrower
  A/B for candidate 1 than t6: keep only superseded images (not idle ones), or log a retired image's
  views still written in any slot. (c) Candidate 2: supersede and watch by held bytes, as the D3D12 path.
