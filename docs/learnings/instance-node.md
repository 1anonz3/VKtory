# instance-node: the ray test's answer for maintainer nodes, and where walkers get a structure's address (2026-11-28)

Branch greenfield/instance-node (worktree VIctory-gf-inode), the roadmap, parity plan chapter 2.
Hand-off, runs, census and tools: <scratch>/instance-node/ (handoff.md, runs/, census-*.txt,
tools/src/bin/noderead.rs, disasm/).

## Current state

- **Ported (6fa63146): `image_bvh(64)_intersect_ray` answers all ones for node kinds 6 and 7**, as the hardware
  does. Source: AMD GPURT's software form of the instruction, GPUOpen-Drivers/gpurt
  `src/shaders/IntersectCommon.hlsl` `image_bvh64_intersect_ray_base` (7b226d48:867): "Maintainer defined node. HW
  returns -1", `uint4(-1, -1, -1, -1)`, the node is not fetched. AMD's ISA description
  (<scratch>/radv-research/amd-isa/amdgpu_isa_rdna2.xml, IMAGE_BVH64_INTERSECT_RAY) only names box and triangle
  nodes. One constant, `bvh::USER_NODE`; TRANSLATOR_VERSION 9. *Solid* (source; CPU tests; the on-card tests of
  both forms pass against the changed reference, <scratch>/instance-node/vstest.sh).
- **That answer does not reach anything the title computes.** Census below: no walker lets the answer for a kind
  6 or 7 pointer decide anything. The lead "rays never enter instances because we answer MISS" is refuted; the
  port is right by source and neutral for the picture. *Solid* for the walking loops (SSA analysis), with a
  residue the tool does not resolve (below).
- **The real gap was the other half of fxceless 9a9091d1: a ray-tracing structure's view had no address.**
  vkback's slot writer had no case for SRV dimension 11 (`RAYTRACING_ACCELERATION_STRUCTURE`: no resource,
  the structure's address in `Location`, description words 4-5). The view fell to the texture path with
  resource 0: a null image view, and `view_addr` stayed 0. The walkers take that address as maintainer words
  0x101/0x102 (`USER_VIEW_ADDRESS`; f22a76fc: table dwords 8, 24 and 48), so they walked title address 0.
  Evidence: rt32's vk.log "address 0 handed to the GPU: view address (maintainer word 0x101)" 1,570 times; with the fix
  the note is gone and "census: structure view, its Location is the view's address" counts the views (2,304 in
  run b1, e.g. words `[0, 0xb, 0x1688, 0, 0x605a9300, 0xd]` = 0xd605a9300). parity.md's "View-address table" row
  said "partly (RT-structure SRVs unchecked)": this was that gap.

## The node-kind table

| kind | node | the instruction's answer | source |
|---|---|---|---|
| 0-3 | triangle 0-3 of a triangle node | t numerator, denominator, I and J numerators (floats) | Mesa's software form, GPURT |
| 4 | box node, 16-bit floats | four child pointers, entered ones nearest first, 0xffffffff for the rest | same |
| 5 | box node, 32-bit floats | same | same |
| 6 | instance ("maintainer node") | 0xffffffff x 4, node not read | GPURT IntersectCommon.hlsl:867 |
| 7 | procedural primitive ("maintainer node"); also the pointer 0xffffffff ("no node") | 0xffffffff x 4, node not read | same |

All ones reads as "no child" where a box answer is expected, and as NaN where a triangle answer is expected.

## Census: how the title's programs use the answer for kinds 6 and 7

64 compute programs hold 716 node tests (shader store, all 19,112 containers disassembled): 78 of the 64-bit
form, 638 of the 32-bit form. Tool: `noderead` on the translator's SSA form (`victory_shader::ir`). Per test it
finds every instruction that reads one of the four result dwords (through phis and through later masked writes
of the same register), and evaluates the reader's EXEC three-valued for "a lane whose node pointer has kind k"
(compares, mask logic, saveexec, selects on SCC; kinds from `pointer & c` on values equal to the pointer modulo
8). Tables: <scratch>/instance-node/census-classes.txt, census-sites.txt.

| class | tests | kind 6 | kind 7 |
|---|---|---|---|
| 64-bit form, two-level walkers (f22a76fc, 3592426e ...) | 78 | no reader in the walking loop | no reader in the walking loop |
| 32-bit form on a wave-uniform pointer (packet walkers' top level) | 319 | the instruction is not run: the title tests `pointer & 7 != 6` first and presets the four result registers to -1 itself | runs; the results are compared with the node's child pointers |
| 32-bit form per lane (bottom-level loops) | 319 | read on the triangle path | left out by `kind != 7` at 293; unresolved at 26 |

- **Two-level walkers enter instances by the pointer's kind bits**, with their own instance-node layout (flags and
  mask at +48, bottom-level root pointer at +56, its address in 256-byte units at +60, translation at +64, 3x3
  matrix at +76) and their own transform code. The result registers are read only under `kind < 4` (triangle) and
  `(kind & 14) == 4` (box). f22a76fc first loop: disasm 0xb04-0x11f8.
- **Packet walkers preset -1 for an instance** (32ed072b 0x178-0x1c8: `v17..v20 = -1`, `s_cmp_lg_u32 kind, 6`,
  EXEC cut to nothing, the instruction skipped). That is the hardware's answer written by the title itself, so it
  agrees with GPURT. Their loop only goes on for a pointer >= 1 (signed), so "no node" never reaches the test.
- **Bottom-level loops treat kind 6 as a triangle** (it cannot occur in a valid bottom level). All 23 code shapes
  of that path gate the hit with ordered compares of `t = numerator * rcp(denominator)` (`v_cmp_ge/le_f32` and
  `v_cmp_lt_f32`): NaN (all ones) and +infinity (the old miss) both fail, no hit either way.
- **Not resolved by the tool:** readers far after the loop, where the compiler reuses the result registers as
  temporaries (18 tests of the 64-bit form, 171 of the 32-bit form), and 26 tests inside a large enclosing loop.
  Two were read by hand (f22a76fc 0x3824, 0x422c): loop-exit flags written under the loop's mask. *Inconclusive*
  for the rest; nothing points to a real read.

## What the runs showed

All with the structure builder on and console wave sizes (`VKB_WAVES=console`); no timing was read (PC load).

| run | binaries | prison gate, crops in stops against refs/proposed/main-3feb65cf |
|---|---|---|
| xlate-port rt32 | before both changes | FAIL: interior-wall-left -6.47, interior-right -5.38, shirt -2.94, window-sky -0.44 |
| g0-nodekind | 6fa63146 | FAIL: -6.48, -5.38, -2.53, -0.44 |
| g1-structview | 0a5e247b (branch head) | FAIL: -6.47, -5.38, -2.63, -0.44 |

- **The cell interior stays dark** (shot: <scratch>/instance-node/shots/g1-structview-cell.jpg: lit yard through
  the window, black walls, rim light on the hair). Neither change moves the gate. *Solid* (three runs, one point).
- **Café cutscene shots (runs c1-c4) do not separate the changes.** A figure at a window is lit in c1 (builder on,
  walkers at address 0) and a silhouette in c2 (builder off), c3b (builder on, real addresses) and c4 (builder on,
  old node-kind answer), but the shots are taken at wall seconds and the cutscene's timeline shifts with the frame
  rate: c4's first shot is another scene, c1's subtitles differ from the others'. *Inconclusive*; a first reading
  ("c1's light comes from rays that miss everything") was a guess and is withdrawn. Compare runs only at points
  keyed to the scene.
- Two prison runs under PC load (a1, b1) never reached the cell in time: a run that misses its evidence is a
  failed run (rule 23), not a result.

## Pages reached by address with no directory entry (the u253 notes)

- **The live trace reports them, and now per frame.** Touch `<run>/shot.trace`: the next frame is traced op by op
  and `fault_report` prints "u253 faults: N distinct pages", each with umem's committed state and the op that
  reached it first. Until ddddcc35 the notes buffer was never cleared in a live run, so the first probed op got
  every page since the run began (run t1: 1,927 pages under one label). `VKB_ALLFAULTS=1` prints all of them;
  <scratch>/instance-node/trace.sh and tools/faults.py do the run and the summary.
- **One frame at the prison cell, builder on (run t3): 8 pages, all from structure builder stages, none from a
  walker.** 35e51bb2 (320 threads) reaches 0xe1ddc0000 and 0xe1e1e0000, which umem has not committed and which
  are in none of its root views or constants; 5279ae36 reaches 0x30000-0x50000, 0x70000, 0x3a0000, 0x3d0000
  (offsets on a base of 0 that comes from data, its root addresses are not 0); 5062bc7a follows a pointer of all
  ones. Each is a silent zero read or a dropped store today (parity plan 2.3). *Inconclusive* as a cause of the
  dark interior: one frame, and what those addresses are is open.
- **"address 0 handed to the GPU: root address (maintainer word 0x104)" is benign where it was checked.** 0x104 is the
  builder's "title address of root view <slot>". The traced frame shows the title itself calling
  `ComputeView { slot: 3, address: 0 }` for 3df629ff with its flag constant 0, and the program touches root 3 only
  when the flag is set (same shape in f6eb6498 with root 1). *Solid* for 3df629ff (trace + disasm), inference for
  f6eb6498.

## Findings on the way

- `view_addr` (slot address -> view address) is only written by buffer and structure views; a texture view written
  over a buffer view leaves the old address behind (the stride table's entry is zeroed, the map is not).
  No case seen where a program takes the address of such a slot; listed, not changed.
- "address 0 handed to the GPU: root address (maintainer word 0x104)" stays (hundreds per 5 s window, pipelines
  0x2814640 slot 3 and 0x226cc30 slot 1 in rt32): a program takes the address of a root view the list did not set.
  Which programs these are is open.
- The translator counts neither a store dropped on a closed page nor a read of a page that is not there
  (parity plan 2.3): still open; the trace above is the only view of it.
- Adding a `return` to `write_slot` needs the exit census in slotwrite.rs's tests updated
  (`every_exit_of_write_slot_is_named`); run `cargo test -p vkback` before the game run, not after (2e91b00f).
