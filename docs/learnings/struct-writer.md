# struct-writer: the first bad write of the title's structure builder (2026-11-28)

Branch greenfield/instance-node (worktree VIctory-gf-inode), the roadmap, continues gi-chain.md.
Hand-off, runs, tools: <scratch>/struct-writer/ (handoff.md, runs/, tools/, containers/ = the
builder programs with disassembly, spv/ = two of them as SPIR-V, native-waves.txt). No timing was read.
The prison cell is still dark; no gate run was made (nothing here changes the picture yet).

## Current state

*Superseded 2026-11-28 (wave-scan.md):* the first bullet's "only 4 leaf records are written" is a misread
(the dump has 8 records of 64 bytes; the 128-byte stride is what the Morton stage used because the header's +0 was
0), and its *Guess* is wrong. The cause is one stage earlier: the init stage 3cea4534 read its records from list
upload memory the card could not see, so no header was initialised. The chain after the Morton stage, the
"not the cause" list and the tools stand. "Header forms" is corrected in wave-scan.md (format words at +0).

- **The first bad write is in the first stage of a full bottom-level build, the primitive encode f6e47efa, in the
  first builder frame.** *Solid* for the first structure of every run (0xd72678700, 16 triangles, one group):
  its header gets leaf count 8, but only 4 leaf records are written (prim pairs (0,1), (4,5), (8,9), (12,13), at
  slots 0-3; slots 4-7 stay zero). Run r8, per-op mode, dumps before/after every stage (keep-r8/). Everything
  after follows from it: the Morton stage 6f6a359d gives the four empty leaves the code 0xffffffff, the radix
  stage f28a33a8 then ends the root's range at leaf 3 (its out-of-range prefix is 0, the same as "top bit
  differs"), node 0 gets node 3's child pair, the parent links of nodes 3 and 4 are never written, and the tree
  writer 5552dac6's climb never reaches the root: header +4 (nodes), +40 (size) and +48 (root) stay 0.
  *Why* f6e47efa writes 4 of 8 is **not known**. Its leaf slots come from a wave prefix sum (console: DPP
  `row_shr` 1/2/4/8 + `v_permlanex16` under EXEC = -1; host: `OpGroupNonUniformIAdd ExclusiveScan` inside a
  per-invocation branch) and its count from a wave sum (`Reduce`); count and slots disagree. *Guess*: lanes are
  missing from the scan (or do not store) that the sum counts.
- **It is deterministic per structure, not a race.** *Solid*: the same structures fail in batch mode (r2) and with
  every op submitted and waited for alone (r3, r5, r8); ten identical meshes all fail; the first structure fails
  in six runs.
- **Sizes of the problem** (r2, CU scope, prison, frame ~1860, main top level, 3,268 instances): streamed
  structures (regions 0x7, 0x8, 0xb, 0xc) all have sound headers; of 2,121 instances on runtime-built structures
  1,752 are sound, 132 name a header the tree writer computed from a garbage count, 237 a non-header. 144 of
  6,110 tree writes left `[0,0,0,leaves,box,0,0,0]`. By workgroups of the tree writer: 1 group 22 of 2,146,
  2 groups 28 of 132, more: 2-5 %.
- **Not the cause** (each measured): dispatches skipped for a pipeline being made (0 notes, same stage sequence
  for failed and finished structures); barriers and order between ops (per-op mode fails alike); the size
  read-back (the value is there one frame after the ask, 2,712 of 2,712; an unfinished structure gets size 0x40
  because its node count is 0); trustno1 e399f154 (`selects_on_mask_data`: applied to a scratch copy, the
  declared wave size of no builder stage changes); the wave size of the 209 console wave32 programs that run
  on 64 lanes without a declared size (all have groups of at most 32 threads: one host wave is one group).

## Header forms (corrects gi-chain.md's census)

A bottom-level header is 64 bytes: +4 node count `n` (the structure is `(n + 1) * 64` bytes, what the size program
162216b9 stores), +12 leaf count, +16..+39 box, +40 a byte size, +48 the root pointer `index << 3 | kind`.
Valid roots seen: `(n - 1) << 3 | 5` (most builds), `n << 3 | 4` (builds with flag 8, the root in the last 64
bytes), and for streamed structures (+0 = 0x81020006 packed / 0x80020006 unpacked) kind 4 at `n - 1` / `n - 2`.
gi-chain's "32 with extra bits above the count" and "floats as header" are headers the tree writer computed from a
garbage count (the root still matches the garbage `n`): damage, not a format, and not foreign data copied over.

## The build chain of one structure (r5/r8, layouts from the translator's user-data map)

`3cea4534` (one thread) -> `f6e47efa` per geometry (prim encode: leaf records of 128 B at its root 0, leaf count
added to header +12 by the wave's first lane) -> `3b90165a` (fill, 0xffffffff / 0) -> `6f6a359d` (Morton codes at
its root 2, index list at root 1; a leaf without data gets code -1) -> `4b5aedc0` (sort, groups of 1,024 threads)
-> `3df629ff` -> `f28a33a8` (radix tree: child pairs, parent links) -> `3b90165a` -> `5552dac6` (tree writer:
bottom-up climb with an atomic counter per node; header +40, +48, +4 last) -> `162216b9` (size: `(header[+4] + 1)
<< 6` to root view 0, reading +4 by address). In the first builder frame the stages run batched over all
structures, later one structure at a time.
For `5279ae36` and `5552dac6` table bytes 0-7 are root slot 0 = the structure itself (count at +12, offsets at
+52/+56): gi-chain's reading was right (tool tools/layout).

## Memory scope: a real divergence, and an experiment that made it worse

*Superseded 2026-11-29 (known-wrong.md):* "made it worse" was a misread of a first-frame instance count (two
structures instanced 750 and 522 times); the device scope is plain code since 4374ebde, with the stale CU-scope
load measured on the card (`vk-scopetest`). The reading of Mesa below stands.

- Console: the builder loads with GLC+DLC and stores with GLC where other waves must see the data = device scope
  (Mesa `ac_get_hw_cache_flags`, GFX10 table). Host: the translator marks those views globally coherent;
  dxil-spirv (Vulkan memory model) writes `MakePointerVisible/Available|NonPrivatePointer`; Mesa's spirv_to_nir
  makes a NIR barrier of that and no `ACCESS_COHERENT` (only the `Coherent` decoration sets it); on GFX12
  `ac_get_hw_cache_flags` then gives `gfx12_scope_cu` ("coherent within a workgroup in CU mode; no coherency
  between VMEM and SMEM"), and atomics get the CU scope too (aco `get_atomic_cache_flags`). *Solid* as a reading
  of Mesa main (fetched 2026-11-28; installed: 26.3.1).
- Marking exactly those loads and stores `Volatile` (-> `ACCESS_VOLATILE` -> device scope), `VKB_COHERENT_SCOPE=
  device`: batch mode r6: first build frame 635 of 2,035 runtime instances sound (r2: 1,909 of 2,020), 216
  unfinished tree writes (144). In per-op mode the first 32 builds are the same in both scopes (26 finished, 6
  not; r7/r8). So the marking hurts only where ops are not waited for one by one. *Why: not known.* The switch is
  off by default. Not a fix (rule 30), and "it should be coherent" was not one either.

## Tools (commits 4572ee50, bba7f17e on greenfield/instance-node)

- `VKB_RTCHECK=<file>`: per frame the builder's dispatches (D), header changes (H/h), tree writes without a
  header (N), bad instances per top-level build by region (T/t), sizes asked and landed (A/S); own thread.
  In per-op frames `[rtcheck] tree written: <addr> <class> <words>` right after each tree writer.
- `VKB_WATCH=` + `<shot>.watch` (`<addr>:<len>`, `frames <n>`, `clear`): ranges and per-op frames armed in the
  run; struct-writer/run.sh `ARM_AT=<presents> ARM="frames 400"`. The builder starts between present 980 and
  1,090, so arm at 900 for 400 frames; per-op frames before the builder cost little.
- `VKB_WATCH_SHADER=.. VKB_WATCH_SAVE=<dir> VKB_WATCH_ROOT_AT=<addr>[:<len>]`: before/after dumps of every op with
  a root view in the range. The first structure and its scratch are at the same addresses every run
  (0xd72678700, scratch 0x1012220000+0x3000). tools/treedump.py, stagedump.py read them.
- tools/layout (bins layout, waves): a program's root layout and native wave size.

## Findings on the way

- A run stopped with `wineserver -k` can leave log.txt's last line cut; `EXIT` then sits in mid-line and
  autorun.sh (`grep '^EXIT'`) waits for ever, holding the GPU lock. struct-writer/inner-rt.sh writes EXIT on its
  own line; the verify / gi-chain inner scripts have the old line.
- The builder's first frame differs by more than 100 presents between runs (980 .. 1,090): a fixed frame window
  misses it.
- The tree writer 5552dac6 also writes top-level trees (flag 0x10): its root view 0 is then a top-level
  structure, not a bottom-level header.
