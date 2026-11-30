# Memory timeline: what the holes in title memory are (memtimeline, 2026-11-29)

Agent memtimeline, branch greenfield/memtimeline (worktree <checkout>). Tool: umem
`timeline.rs` (`UMEM_TIMELINE=1`) and victory-hle `memoutside.rs` (always on). Runs: <scratch>/memtimeline/runs
(`tl.py <run>` reads them).

## Current state

- A **hole** is a 64 KiB title page with nothing mapped where a reader (texture fill, buffer view, vertex or index
  buffer) looks; `locate` returns None. The vkback counter is renamed "texture title memory partly unmapped
  (hole ...)"; the old name ("partly outside umem") was wrong (flatva.md). *Solid* (code).
- **Texture holes are the title's streaming, not an ordering bug of ours.** In t1-prison, 208.9k of the 209.4k
  holes are refills of textures whose pages the title unmapped earlier (stream-out, mostly 0.1 to 10 s before). They
  are the 30-present re-poll of partly resident textures (texwatch `PARTIAL_EVERY`, mirrored from victory-gpu
  texture.rs). The 488 first-fill holes are pages read before they were mapped; 284 of them were mapped <1 s later
  (stream-in). The play run's existing counters say the same over 45 min: 348,687 of 362,345 partial fills lack
  only their largest levels. *Solid* (t1-prison; boat below).
- **The strict-abort views (0xd00000002/7, 0xc00000004/9) are corrupted title words, not views over memory that
  comes or goes.** Every page was never mapped at any point in the run (86/86 "never mapped so far", none mapped
  later). They lie at round 0xd00000000/0xc00000000 in the 0x801 placeholder, whose real objects are 0xd0438xxxx.
  This is title-crash.md's in-place zeroing (low dword lost, high dword 0xd stays). Nulling them is right; the cause
  is the open title-crash lead. *Solid* (t1-prison).
- **Failed remaps** (xmem `XMemMapPhysicalPages` taking the old pages away before a page lookup fails; fixed on
  up-xmem-remap 223d8353b, not on main): own class, counted on both sides. 0 in t1-prison.
- **XMemAllocDefault's GPU memory types are umem's now** (greenfield/memtimeline a38e5551b): 6430dcaa7 had moved
  them off the host heap with plain PAGE_READWRITE, which umem reads as CPU memory; they now carry the GPU bits of
  their memory type (0x2404 write-combined types, 0x2004 the others). t4-prison: vkback's "memory umem does not
  back" upload/readback/query/label notes 0 in t4-prison and t4-boat (t2: hundreds per window), so vkback's CPU
  staging/landing path for memory umem does not back has no maintainer left in these scenes, and was removed
  (maintainer decision): readbacks, query results, label writes, texture uploads and texback destinations outside
  umem are rule-32 errors now, each with its timeline class. The memtype numbering is not proven (no xmem.h).
- **flatva's counters:** see Findings. Title-given bases are only placeholder splits; XMemAllocDefault's host heap
  lies below 4 GiB under Wine (not above 2^40), and GPU work on it goes through CPU staging/landing.

## Findings

- **t1-prison / t1-boat** (b1 = greenfield/memtimeline 71a172ad8, `UMEM_TIMELINE=1`, gates PASS both; `tl.py`):

  | kind | prison | boat |
  |---|---|---|
  | texture hole (refill) | 208.9k: after an unmap 208.8k, never mapped 74 | 415.4k: after an unmap 415.3k, never 112 |
  | texture hole (first fill) | 488: never 449 (284 mapped <1 s later), after an unmap 39 | 636: never 232 (mapped 1-6 ms later in the samples), after an unmap 404 |
  | buffer view not on 4 bytes over no title memory | 86, all never mapped | 81: never 68, after an unmap 13 |
  | buffer view over no title memory (aligned, made aside) | 971: null page 718, never 253 | 1,615: null page 740, after an unmap 651, never 224 |
  | vertex / index buffer over no title memory | 0 | 0 |
  | left by a failed remap | 0 | 0 |

  Refill holes "gone ago": mostly 0.1 to 10 s (boat <100 ms 84k, <1 s 151k, <10 s 161k); pages mapped again
  afterwards 30k in boat. *Solid* for these two scenes.
- **Refill holes are the partial re-poll.** A partly resident texture is read again every 30 presents
  (texwatch `PARTIAL_EVERY`, victory-gpu texture.rs `PARTIAL_EVERY`), and every such read of a texture whose
  largest levels the title streamed out meets the same holes; `partial_unchanged` then skips the fill (play run:
  922,563 skipped reads). So the 1.72M of the play session counts polls, not fills or missing pages. Nothing here
  is an ordering bug. *Solid.*
- **The strict-abort views are the title-crash corruption.** 0xd00000002/7/9 and 0xc00000004/6/9 sit at the first
  bytes of 4 GiB-aligned slices of the 0x801 placeholder (0x700200000 + 24 GiB). In prison those pages are never
  mapped; in boat the title maps them, but 55-91 s after the first such read, and 13 reads came after it had
  unmapped them again. The words' high dword is right (0xc/0xd, the title's objects there are 0xd0438xxxx) and the
  low dword is gone: the in-place zeroing of title-crash.md (12 bytes, an upload-chunk node read as a descriptor).
  Nulling them stays right (the D3D12 path nulls them too, loud-fail.md); the cause is that open lead. *Solid*
  (classes); the link to title-crash is *inferred* from the address shape.
- **flatva counters (both runs):** XMemVirtualAlloc with a title-given base: only 5 placeholder splits (185 MB,
  the 32-bit pool view; no change), no base-given commit. Physical pages: 3 allocations, 7,131 MB, all in umem's
  pool, none as Wine sections. CPU-attribute commits umem left: 2 (33 MB, protection 0x4, above 4 GiB). umem caps
  not hit (no "left ordinary" error). So nothing in these scenes is GPU title memory outside umem except the
  XMemAllocDefault host heap. *Solid* for these scenes.
- **XMemAllocDefault's host heap lies below 4 GiB under Wine**, not above 2^40 as xmem.rs said: 15 blocks, 96.4 MB,
  highest end 0x43f10000 (prison) / 0x59540000 (boat). vkback's "texture upload from / readback into / query
  results into memory umem does not back" samples (0x43e90000, 0x3dbb0000, 0x25d0000, 0x58a10000) fall in that
  range: GPU work on it is staged or landed by the CPU (correct, slower); no shader view points there (no "buffer
  view over memory umem does not back" note). *Solid* (counts); block match *solid* (t2-prison, b2: the first host heap blocks are logged; the samples 0x2690000,
  0x58930000+0x50, 0x593c0000 lie in blocks 0x2680000+0x20000, 0x58920000+0x20000, 0x593b0000+0x30000).
- **Resource holes:** "buffer view of an unknown buffer" and "view of a resource without an image" now say whether
  the id was destroyed lately or never seen (`slotwrite::gone_text`); neither fired in t1.

## Tool

- `UMEM_TIMELINE=1` (debug, umem `timeline.rs`): per 64 KiB page the time it entered and left umem's lookup (4 KiB
  sub-page mask), hooked at `insert_mapping` and `carve`. Readers call `umem::timeline::hole(kind, addr)` where
  `locate` finds nothing; it returns the class as text for the caller's own line and counts it. Classes: never mapped
  so far (if mapped later: the delay), after an unmap (how long ago; mapped again: the delay), mapped per the timeline
  (a race with a replacement), left by a failed remap (PE side through `OP_UNVIEW` a2 bit 0), null page, above 2^40.
  First 8 lines per kind and class in vk.log, then the "memory timeline" stats line (cumulative).
- `memoutside.rs` (victory-hle, always on): the "title memory outside umem (cumulative)" line in log.txt every 5 s.
- `<scratch>/memtimeline/tl.py <run>`: the last stats line per kind, samples, "mapped later" lines, outside line.
