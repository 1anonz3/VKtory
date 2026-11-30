# wave-scan: why the builder's structures had no headers (2026-11-28)

Branch greenfield/instance-node (worktree VIctory-gf-inode), the roadmap, continues struct-writer.md.
Hand-off, scripts, kept evidence: <scratch>/wave-scan/ (handoff.md, keep/, shots/, disasm/).
No timing was read.

## Current state

- **The prison cell is lit at console wave sizes with the builder on.** *Solid* (runs u1, g1, u2): the gate's
  interior crops against refs/proposed/main-3feb65cf went from -6.47 / -5.38 stops to -3.55 / -2.85 (interior-wall-left
  / interior-right), the same in three runs and at 30 s and 84 s into the world (within 0.07). The refs are the
  forced-64 picture (flat, bright); the new picture has directional warm bounce light from the window. Which one is
  the console's is the maintainer's call; nothing was tuned toward the refs.
- **Mechanism (fix f267950f).** *Solid* (code + run): the title hands its builder stages small per-dispatch tables
  in memory it takes from the list (method 0x4a0, victory-gpu `allocate_upload`). Live to vkback that memory came
  from record.rs's recording arena at 0xF0_0000_0000 (`taking()` is always true live): not umem, so the card never
  saw it, and above the 128 GiB the translated programs' directory of memory by address reaches
  (`MEMORY_PAGES` = 2^21 pages; `Lower::memory` clamps to the never-filled last entry: reads 0, stores dropped).
  Every stage that reads such a table read zeros.
- **What that broke.** The init stage 3cea4534 reads 40-byte records {+0 header address, +8 optional box address,
  +16 the header's +0, +20 -> +8, +24 -> +12, +28 -> +44, +32 -> +52, +36 -> +56} and stores a whole 64-byte header by
  address: format word at +0, box +FLT_MAX / -FLT_MAX, +40 0, root +48 = -1, +60 = 0x7f7f7f. With zeros it stored to
  address 0. So no runtime structure had a header before its build. The Morton stage 6f6a359d (0x268-0x2b4) takes
  the leaf stride from the header's +0: 0x40 if the top bit is set, else 0x80; with +0 = 0 it read every other of
  f6e47efa's 64-byte leaf records and zeros behind them (code 0xffffffff), and the chain of struct-writer.md
  followed (radix tree, tree writer never at the root, size 0x40, root pointer 0). The boxes were min/max'ed
  against 0 instead of FLT_MAX (unfinished headers with max = 0). 5062bc7a's "all-ones page" (gi-chain item 7) is
  the same clamp: its root view 5 is upload memory.
- **struct-writer's "f6e47efa stores 4 of 8 leaf records" is wrong.** *Solid*: keep-r8's dump has 8 records of
  64 bytes, prim pairs (0,1) .. (14,15), count 8. They were read at the 128-byte stride the broken Morton stage
  used. The encode stage, its wave prefix sum (DPP row_shr 1/2/4/8 + v_permlanex16 under EXEC = -1 ->
  `OpGroupNonUniformIAdd ExclusiveScan` over the lanes' `exec ? count : 0`) and its Reduce agree. No translation
  change was needed; TRANSLATOR_VERSION stays, and no scan census was made (there is no scan bug to count).
- **Checker (VKB_RTCHECK), run u2 (84 s of world, final binaries):** tree writes left without a header: 0 (r2: 144
  of 6,110). At the end both top levels are clean: 3,276 of 3,276 and 1,462 of 1,462 instances name a header
  (runtime region 0xd: 2,125 and 1,341; r2: 369 bad of 2,121). In the last 600 frames 6 of 1,200 top-level builds
  showed one non-header instance for one frame: a structure being rebuilt, read by the checker thread between the
  init stage and the tree writer (`80040006,0,0,<leaves>,box,0,0,ffffffff` = the init stage's own output).
  More transition frames at the first builds and at the scene switch (u1 frame 1375: 404 instances for one frame).

## Header format words (corrects struct-writer.md's "Header forms")

+0 is the format word the title's record gives: 0x80000006 (root kind 4 at n, some kind 5 at n - 1) and 0x80040006 (kind 5 at n - 1) for
runtime bottom-level builds, 6 for top levels (kind 4 at n or kind 5 at n - 1), 0x81020006 for streamed packed
(kind 4 at n - 1), 0x80020006 for streamed unpacked: kind 4 at n - 1 (644 seen at builder-known addresses) or at
n - 2 (2,001 instances in u1's `t` lines, all in regions 0x7, 0x8, 0xc). The n - 2 form is taken from its
regularity, not derived from a program; rtcheck.rs classify() accepts it since b9a8a007 (before, those were the
"O" counts in the streamed regions). A header with +0 = 0 on a runtime structure means the init stage did not run
on real data. +52/+56 come from the record too (gi-chain item 6).

## Headers "lost" after their build: the title's own reuse

In u1 1,156 region-0xd headers stopped being headers 6-360 frames after their build. *Solid* for what it is not:
not our memory. The first structures (0xd72678700, ..9700, ..ff00, built in frame 1040) were overwritten in frame
1052-1054 by a new build the title itself placed at 0xd72678700 (root constants, 418 groups, 0xeee00 bytes); the
top-level builds of those frames named at most 4 non-header structures while up to 43 headers a frame went, and 0
in the steady state. An upload block freed too early would show as a header that was never initialised (+0 = 0,
form 0,0,0,L): none among 1,976 runtime headers. *Not known*: how the title moves a structure out of its build
place (b0fc38d3 copies v0 -> v1 with src != dst for 426 of them; c42a3195 is always src == dst).

## The fix's lifetime rule

The D3D12 path frees a list's upload blocks at the list's reset (its submissions were waited for). vkback runs
lists behind the title's calls and holds a queue behind its waits, so blocks of a reset list wait for the first
signal recorded on the queue that ran the list after the reset (upload_wait.rs). Per queue, not global: a held
queue's work runs after another queue's later signal. 9-12 arenas of 4 MiB in a 60-90 s prison run.

## Findings on the way

- Before the fix a live run leaked the arena: ~28 KiB committed per frame in the prison (3 GiB an hour;
  `allocate_upload` null once the arena's 32 GiB half is used).
- A run recorded to a folder (VICTORY_RECORD) still takes the arena: its builder stages read zeros, live and in the
  replay. Fix would be an arena below 2^37 that is the card's memory.
- umem binds title pages at 0x200_xxxx_xxxx (above 2^40; struct-writer r2 binds.txt: 31,552 binds): no 40-bit GPU
  address, view address word or directory entry can name them. Not followed.
  *Answered 2026-11-29 (known-wrong.md):* they are the page pool's window, our own CPU-only view; not title pages.
- victory-gpu's lib tests do not build natively (windows-gated modules); they run under wine from a
  `cargo xwin test --no-run` build (<scratch>/wave-scan/xtest.sh).
- The picture gate has no accepted refs for prison/cell (`GATE=1` alone ends NO EVIDENCE); pass
  `GATE_REFS=.../refs/proposed/main-3feb65cf` or run `gate.py check` with it afterwards.
