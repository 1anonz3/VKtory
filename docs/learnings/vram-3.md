# vram-3: textures never refused, copies live as long as their source, no garbage while pages arrive (row 5)

*Merged 2026-11-29 (merge-1129): `VKB_TEXTURE_SPILL` and `VKB_GONE_FREE` removed, behaviours plain code (rule 28). `VKB_FILL_PARTIAL` kept as a switch (default on) until the parity counter answers the maintainer's question below.*

Agent vram-3, 2026-11-29, branch greenfield/vram-3 (off greenfield/title-waits bc20e8652), worktree
<checkout>, runs in <scratch>/vram3.

## Current state (2026-11-29 ~12:15, greenfield/vram-3 c852f0aa6 + unmap-ahead counter)

- **Partial fills (VKB_FILL_PARTIAL, on):** a texture fill reads the mapped pages and zeros for the rest (victory-gpu's
  rule), so no texture shows uninitialized arena memory. In the boat stream-in, texture-seconds with no contents went
  6,032 -> 0, and first fills still without contents at a retry 4,524 -> 0. Texture-seconds showing an older fill went
  779k -> 232-249k, plus 97-114k partial (right where mapped). The older-fill time left is refills with *none* of the
  memory mapped (363-399k put off per run): streamed-out textures. Those copies go after 6 s (below).
- **Source lifetime (VKB_GONE_FREE, on):** copies whose first page has been unmapped for 6 s go, named or not.
  21-26k copies (4.0-5.0 GB over a run) went in boat runs. Copies with a gone source still alive at the end:
  1,392 MB -> 108-619 MB. Let-go-idle churn 40.8k -> 10.9-29.8k. Almost all were unnamed (0-3 named per run).
- **GTT spill (VKB_TEXTURE_SPILL, on):** budget refusals happened in neither of today's arms in a1/b1/b2 (VRAM budget
  15.4 GB vs 14.9 in twait's runs). In b3 the line was reached: 637 textures went to GTT (25 MB live at the end) and 1
  was refused, against 12-18k refusals in the twait baseline. A hard A/B under pressure needs a VRAM hog run inside
  the GPU lock (not done: the probe must run under the lock).
- Gates on bin2 (fe5fc8ff0 + refill change): prison PASS, boat PASS, no device loss in any run.

## Parity question (maintainer, 11-29): are the zeros console parity?

b3 counters (boat, 142 world s):
- 38,469 partial fills. 35,072 (91 %) lack only levels larger than every present level (streaming small levels
  first). 113 have a hole. 2,550 lack the tail too. 795 have no layout.
- Only 6,556 of these textures later had all their memory: <50 ms 11, <250 ms 240, <1 s 881, <5 s 3,248, later 2,176.
  137 completed at a time-only retry, the rest after a write or page-map report. 5,658 went while still partial
  (2,190 named). Gaps last seconds, far longer than our event lag, so they are the title's mapping, not a fill that
  ran too early.
- Copies read from a partly filled texture: 0. UAV reads cannot happen (no RT/DS/UAV flags). Compute sampling cannot
  be counted (bindless).
- Where the title wants readable memory, it maps one constant page at many addresses (CopyPageMappings kind 1: 290k
  of 555k pages in b2). Truly unmapped ranges are left unmapped on purpose. On the console a read there hits an
  invalid page entry. RDNA PRT / D3D12 reserved resources read 0, and our own in-place reads of unmapped title memory
  read 0 (RADV residencyNonResidentStrict = true). Not proven from title code.
- Caveat (code): `copy_page_mappings` (victory-gpu queue.rs) applies a mapping when the title calls it, not in GPU
  queue order, and fills read umem's current table. An unmap can therefore reach a fill that runs for work queued
  before it. Counted from bin4 on ("gap pages reported later: still unmapped").

## Baseline (title-waits runs b1, b2: bin1 = bafeae48c, boat stream-in, 142 world s, placement switches on)

| | b1 | b2 |
|---|---|---|
| texture refused (VRAM budget) | 17,267 | 12,461 |
| refill refused for now (stale until all there) | 532,818 | 589,856 |
| of them put off although written again | 134,728 | 142,911 |
| refilled later | 37,081 | 41,964 |
| first fills still without contents at a retry | 8,352 | 8,036 |
| card VRAM start / peak (MB) | 1,309 / 12,613 | 1,309 / 12,598 |
| VRAM / GTT at the end (MB, use of budget) | 11,171/14,861, 11,487/15,562 | 11,157/14,865, 11,487/15,554 |

Samples of "texture title memory partly outside umem" (b1, last window): the first unmapped byte is mostly at
+0x10000 (the first 64 KiB page mapped, the rest not) or at +0x0 (nothing mapped: streamed out). The layout puts
the smallest levels nearest the start (frame tiling.rs `bytes_from`), so +0x10000 is "the small levels are there,
the large ones not yet".

"views with a min LOD clamp" is 0 in b1: the title does not clamp its views with ResourceMinLODClamp.

## What the code did (before vram-3)

- `gpu_fill_prepare` (fill.rs) refused a fill whole when any byte of the texture's memory was not umem's
  (`Prepared::NotNow`). A refill kept the last contents (an older texture at the same address and description has
  the same id: the old copy); a first fill left the image as the arena memory's last tenant (uninitialized for
  the title): the corruption the maintainer saw, fixed "after a while" when every page was there.
- Past the VRAM line (`over_line`, 74 %) a placed texture's slot was refused (null) until room came back.
- Copies went only by the idle sweep (`let_go_idle`), which passes over any copy a slot names; the title's
  bindless heap names nearly all streamed copies (tex-letgo.md).

## Reference read (rule 9)

- victory-gpu texture.rs (trustno1/main): a partly mapped texture is filled "with the pages that are there,
  zeros for the others" (`Staging::fill`), zeros from one shared buffer in card memory (a36df7d2a,
  VICTORY_SHARED_ZEROS), read again every `PARTIAL_EVERY` = 30 frames, or the frame after a guard sees a write
  (dbba4ad7b `VICTORY_PARTIAL_WRITTEN`, always on on its author's branch).
- trustno1 5b6d24c76 (resource.rs, descriptor/host.rs): "streamed out" = first page unmapped; such copies held
  by nothing and unused for 6 s (`STREAMED_OUT_IDLE_MS`) go first whatever the card's use (2.0 GB average of
  them in their census); 3 s made 17k copies again against 9k. A slot given up as streamed out shows a neutral
  1x1 gray texture, not null, and goes first when its memory comes back.

### Unmaps ahead of stream order (b4, bin4)

Each fill's first gap page is kept until a remap report for it comes in stream order. In b4 (boat): **14,317** were
still unmapped when the report came, so the fill had seen an unmap from its future (an upper bound: the report may
belong to a later change). **33,588** were mapped by then (the page came later), and 8,044 were still waiting at the
end. So the timing gap the maintainer asked about is real but the smaller share: for about 30 % of the gaps that were later
reported, the console's earlier queued work would still have seen data. Fix: apply CopyPageMappings / XMem unmaps in
GPU queue order (victory-gpu queue.rs, victory-hle xmem.rs, umem bind order). Proposed as its own row: it goes beyond
vkback's textures (in-place buffer reads see the same gap).

## Runs (<scratch>/vram3/runs; boat stream-in 142 world s unless named)

| run | bin | arm | notes |
|---|---|---|---|
| a1 | bin1 fe5fc8ff0 | three switches off | baseline with counters |
| b1 | bin1 | default | |
| b2 | bin2 (+refill with any page mapped) | default | |
| g-prison, g-boat | bin2 | gates | PASS, PASS |
| b3 | bin3 c852f0aa6 | default | parity counters; spill exercised (637) |
| b4 | bin4 (+unmap-ahead counter) | default | |

## Open

1. Queue-ordered page mapping (above): its own row.
2. Spill under real pressure: an A/B with a VRAM hog inside the GPU lock (<scratch>/vram3/probe/vramhog), and promotion
   of GTT copies back to VRAM by measured use (spill by use, not yet: new textures go to GTT, nothing comes back).
3. One shared VRAM budget with placement (row 5a): not touched; the line is still `over_line`'s 74 %.
4. Named copies of gone sources: almost none were named (0-3 per run), so the slot-null path is barely exercised.
   It shows null (black), not victory-gpu's gray neutral.
5. Older-fill texture-seconds (212-249k per run) come from refills with none of their memory mapped (streamed out).
   Whether any of them is sampled meanwhile is not measured.
