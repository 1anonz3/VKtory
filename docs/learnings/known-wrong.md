# known-wrong: memory scope, pages above 2^40, heaps, upstream ports (2026-11-29)

Branch greenfield/known-wrong (worktree VIctory-gf-known), the roadmap, 0y, 0z. Runs, tools, shader
set and kept evidence: <scratch>/known-wrong/ (runs/, tools/sum.py, xl/, bin2 = all five
binaries of c4d424ba). No timing was read.

## Current state

- **Globally coherent accesses run in the device scope** (4374ebde, plain code, `VKB_COHERENT_SCOPE` removed).
  *Solid*: the mechanism is measured on the card (below). It moves no symptom looked at: the jar's speckles and
  the cell's light are as before.
- **"Device scope made the builder worse" (struct-writer r6) was a misread**, not a race. *Solid* (its own data).
- **Title pages above 2^40 are ours and CPU-only** (the page pool's window). *Solid* (code + counts).
- **The title makes no `CreateHeap` call live**; `create_heap` -> `Memory::new` stays wrong in principle.
  *Solid* for the prison start (one run), not looked at on the boat.
- **No upstream port changes the translation of any of the game's 19,112 containers.** *Solid* (byte compare).

## Memory scope

### What the card does (probe `vk-scopetest`)

`greenfield/vkback/src/bin/vk-scopetest.rs` + `shaders/scopetest.comp`: the tree writer's climb over a complete
binary tree of 2^20 leaves (store the node, atomic add on the parent's counter, the second arrival loads its
sibling and goes on). The buffer is bound twice, plain (CU scope) and `volatile` (Mesa: `ACCESS_VOLATILE` ->
`gfx12_scope_device`, the same flag vkback's Volatile memory-access bit gives). Host memory the card reads in
place, 8 rounds a mode, RX 9070 XT, RADV 26.3.1:

| loads | stores | stale sibling loads | rounds with a wrong root | same, threads read the lines first |
|---|---|---|---|---|
| CU | CU | 181 | 7 of 8 | 1,187, 8 of 8 |
| CU | device | 186 | 8 of 8 | 1,312, 8 of 8 |
| device | CU | 0 | 0 | 0, 0 |
| device | device | 0 | 0 | 0, 0 |

- **The loads decide.** A CU-scope load may be answered by the compute unit's own cache with the line as it was
  before another unit's store. Source for the model: LLVM `docs/AMDGPUUsage.rst`, "Memory Model GFX12" ("when a
  memory operation with a given SCOPE reaches a cache with a SCOPE value greater than or equal to its own, the
  operation can proceed: reads can hit into the cache"); kept at <scratch>/known-wrong/ref/llvm/.
- **Atomics are exact in every mode** (every counter 2), although ACO gives them the CU scope
  (`get_atomic_cache_flags` passes no access flags). Nothing to change there, and nothing could be without Mesa.
- A first run of the probe in card memory (BAR) with `coherent volatile` gave the same picture (123 / 75 / 0 / 0).
- The stale values are a node's bytes from before its store (0, or half the expected sum): for the builder that
  is a box or a link computed from old bytes inside a tree that still finishes.

### What the game asks for (census of all 19,112 containers)

The only GLC/DLC memory accesses in the game: 120 `buffer_load_dword` with GLC+DLC and 27 `buffer_store_dword`
with GLC, all in the structure builder's programs (the ones with a spilled user-data table). No GLC load in any
other program, none on an image, no `buffer_gl0_inv` / `buffer_gl1_inv` at all (the lowering makes those no-ops:
"the host has no console buffer cache to invalidate" is not true on GFX12, but no program has one). The other
1,238 GLC bits are on atomics, where GLC means "return the old value". So the class is closed: the builder is the
only code the device scope touches, and all its by-address accesses carry the mark.

### Why r6 looked worse (struct-writer.md, before f267950f)

- The number compared was instances on a sound runtime structure in the **first build frame**: 1,909 of 2,020
  (r2, CU) against 635 of 2,035 (r6, device). The whole gap, 1,274 instances, is two structures instanced 750 and
  522 times (0xd6aaca900, 0xd6aacb500) that did not finish in r6. By structures r6 had 186 bad of 593, r2 197
  of 588; over the run 303 against 284 structures with a tree write that left no header.
- That first-frame count is a snapshot of builds in flight. With one and the same default scope on the fixed
  build it read 1,340 of 1,340 (u1), 1,342 of 1,344 (u2) and 277 of 1,340 (a1).
- Before f267950f no header was initialised, so which builds "finished" depended on what the memory held.
  One run each is no A/B (rule 10).

### A/B on sound structures (bin0 = 2696602c, batch mode, prison, 50 s of world, one run each)

| run | scope | tree writes | without a header after 8 frames | end state |
|---|---|---|---|---|
| a1 | default (CU) | 6,432 | 0 | 3,263 + 1,465 instances, all on headers |
| a2 | device | 5,886 | 0 | 3,263 + 1,460, all |
| a3 | loads only | 6,069 | 0 | 3,267 + 1,465, all |
| a4 | stores only | 4,871 | 0 | 3,270 + 1,461, all |

Boat intro scenes (c1 default, c2 device): 0 of 18,374 and 0 of 20,400. Per-op runs were not made: batch mode
shows nothing to separate. The checker reads headers only; it cannot see a wrong box.

### What it moved

- Jar next to the face (boat save, intro scenes kept: `START=boat SKIP_HOLD=0`, shots every 5 s, compared by
  scene, not by second): the glowing violet speckles are there in both. **Not moved.**
- Prison gate against refs/proposed/main-3feb65cf (crops in stops: interior-wall-left, interior-right, shirt,
  window-sky, window-yard): g1 before (wave-scan) -3.56 / -2.85 / -1.41 / -0.22 / -0.19; d1 device scope
  -3.64 / -2.87 / -1.51 / -0.26 / -0.27; f1 final binaries (device scope + ports) -3.55 / -2.84 / -1.43 / -0.24 /
  -0.26. Those refs are the old forced-64 picture, so the absolute -3.5 stops is the known difference to it, not
  an effect of this branch. Against a burst of main 2696602c itself (<scratch>/cleanup/refs-before, same shot
  point) f1 PASSES: +0.11 / +0.03 / +0.07 / +0.02 / -0.02, histogram distance 0.008, tiles SSIM 0.87.
  **Not moved** (two runs of one setting differ by up to 0.1).
- Boat gate (deck, same refs; the boat picture is not part of the old-interior difference: b1 before the fix
  passed with sky +0.01, water -0.03, boat -0.28): f3 on the final binaries PASSES with +0.00 / -0.07 / -0.32,
  tiles SSIM 0.74. **Not moved.** Two boat runs before it were void, not results: d2 lost its burst to a
  whole-game translation I ran beside it, and f2's camera stood beside the boat instead of behind it (steered or
  another start; water -1.27, SSIM 0.09 is that other view; picture in <scratch>/known-wrong/shots/).
- Not looked at: the café globe and the mangrove bank (they need someone driving).

## Pages above 2^40

They are the page pool's window: `victory-hle` umem.rs `reserve_window` asks for address space at or above 2^41
on purpose ("above the title's 40 bits"), and pool offset `o` shows at `window + o`. Only our own CPU writes go
there: DirectStorage through xmem.rs `write_physical` / `page_window`; what the GPU side is told are the title's
addresses (`shown_at`). Run a1: "window pages 63333" = 34,243 binds = 3,958 MiB, exactly the binds at
0x2003c000000..0x201c1c00000. No address the title holds can name them.
*Finding, not fixed (speed, not picture):* umem `pool_view` enters the window alias like a title view
(mapping.rs `map_pieces` -> `insert_mapping(.., true)`), so each window page also gets a sparse bind and a lookup
record nothing can use: 9 % of all binds in a1.

## Heaps

Run e1 (prison, 20 s of world, `VICTORY_LOG=victory_gpu::resource=debug,info`): no `heap` line (no `CreateHeap`),
14 committed resources (9 readback buffers of 64 KiB, 3 upload buffers, 2 textures), 9,747 resources placed at an
address. The committed buffers lie in ordinary memory; they are reached by texture uploads, readbacks and query
resolves, which vkback stages or lands by CPU and counts ("... umem does not back"). No view names them: the
samples of "buffer view over no memory (null)" are 0x8, 0xa, 0xd00000000, 0xd0000000b and the like (a small
number, sometimes under a region's high dword), not heap memory. What those views are is open.
`create_heap` -> `Memory::new` would still give a heap ordinary memory (the arena above 2^37 while recording).
The fix prepared on 11-27 (<scratch>/textures/heap-umem.patch: heaps from the title allocator when vklive is
on) is in resource.rs, which another agent owns now: proposed to the maintainer, not applied.

## Upstream ports (rule 30 each; "changes" = containers of 19,112 whose DXIL differs, xl/ab.sh)

| change | kind | here | changes |
|---|---|---|---|
| trustno1 e399f154, select on a mask held as a number | correctness, mechanism named | ported ad16b1cc | 0 |
| trustno1 a30a2281, calculateLOD on arrays | correctness (DXIL operation) | ported 45cab15d | 0 |
| trustno1 9b1cb458, wave64 mask parked in two lanes | correctness | already here (90a492507) | - |
| trustno1 5ed7ae5c, one interpolation mode per row | DXIL form | not ported | - |
| trustno1 d8026075, XOR swizzle tables | texture layout | not ported | - |
| trustno1 ce149902, null-event fence wait | sync | n/a for vklive | - |
| trustno1 1f6fa783, volatile load not hoisted | correctness (their optimiser) | n/a | - |
| Texbirds #1473, per-lane export state | correctness, silent | not ported | 0 |
| Texbirds #2444, XMA silent block | correctness (audio) | ported f3dc4001 | - |
| Texbirds #2445, crash handler page end | stability | ported c4d424ba | - |
| Texbirds #1540, #3403, #3377 | refusals | not needed | - |

- 5ed7ae5c: 21 rows in the game declare two modes. 20 are outputs of non-pixel stages (an integer and a float
  element in one row), where SPIR-V takes no interpolation from; 1 is a pixel input row nothing reads. No pixel
  input row with two modes in use. The rule is the D3D12 validator's.
- d8026075: live runs count 685-690 XOR textures and 0 filled from title memory (all are host-rendered, as
  xor-swizzle.md found on a capture). It also edits resource.rs.
- ce149902: the 250 ms give-up is on the D3D12 path's branch (`host::late`). Standalone has its own loop
  (fence.rs: 200 µs polls, warning and E_NOTIMPL after 20 s), and the fence line shows 0 blocking and 0 event
  waits in a whole run: the title polls.
- 1f6fa783: our optimiser has no hoisting pass. Its `LOADS` pass reuses a read only within a block and not across
  a store, atomic, barrier or other call with an effect.
- #1473: the mechanism is real (an exporting and a killed path joining at `s_endpgm` discarded every pixel), but
  0 of 8,526 pixel programs have such a join (counted with the port applied). The port, resolved on 45cab15d, is
  kept at <scratch>/known-wrong/xl/resolved/1473-on-45cab15d.patch; its test needs helpers this tree lacks.
- Two more Texbirds branches read: a16 image address packing is already here in another form; the `konst` guard
  has nothing to apply to (no `Lower::konst` here).
- None of 19,112 containers is refused, before or after. TRANSLATOR_VERSION stays 9.

## Tools

- `vk-scopetest [log2 leaves] [rounds]` (greenfield target/release): the scope probe, 25 s.
- <scratch>/known-wrong/xl/ab.sh `<name> <base out dir>`: builds translate-dir, translates all 19,112 store
  containers (xl/all, dumped from source.sqlite) and lists the ones whose DXIL differs. It runs through the
  build lock with 6 threads (`RAYON_NUM_THREADS=6`; AGENTS.md rule of 2026-11-29): the runs here used every
  core (2 min), and d2's boat gate lost its burst to one of them. Two runs of one translator give identical
  bytes.
- xtest.sh `<crate> [filter]` / vstest.sh: Windows-only lib tests of a crate under wine.
- tools/sum.py, nbygroups.py: VKB_RTCHECK summaries (first frame, whole run, last 300 frames; by group count).

## Findings on the way

- The boat save's intro (no skip) shows, in order: police car, the mangrove bank in a fade, the face with the jar
  (about 60-95 s after "in the world"), the chapter card, the boat. The timeline differs by tens of seconds
  between runs.
- victory-shader's `emit` tests are Windows-only: `cargo test -p victory-shader --lib` natively runs 232 others
  and none of the lowering tests.
- trustno1's test helper `lowered_with_wave` does not exist here; e399f154's test calls the lowering in place.

## Open

- What makes the jar's speckles (glass, long-standing): not the memory scope. Untested here.
- The views "over no memory" with addresses like 0xd0000000b: which programs read them.
- A structure check that looks at boxes and child pointers (parity plan 3.2): only that would show what the
  device scope changes in the builder's output.
- `create_heap` live (above); the window alias in umem's book (above).
