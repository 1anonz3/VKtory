# vkback-fix-2: audit part 1b's top items (U1, U2, A24-A27; counters for U3, A28), 2026-11-28

Branch `greenfield/vkback-fix-2` (worktree <checkout>, tip 5a5cfd99) on `greenfield/vkback-fix-1`
0b79e3ee, which is not merged yet. Runs and logs: <scratch>/vkback-fix-2/ (HANDOFF.md there). The audit:
<scratch>/audit/umem.md (U1-U3) and vkback.md part 1b (A24-A28).

## Current state

- **Eight commits, one per finding and one follow-up; not merged.** Tests: `cargo test -p vkback` 104 unit and 5 policy, `-p umem --lib` 14,
  the umem device tests `gpu` (13) and `sparse_mode` (12), victory-shader's new fingerprint test.
- **Every shader cache folder moved once** (A24): folders are `tr-<key>` now, no `loop-*` folder is read. The first warm
  step of a tool build and switch set translates all of the store again: 52.6 s for 3,737 shaders (p1). Old `loop-*`
  folders under `<store>/cache`, `~/.cache` and old run dirs are derived data and can go.
- **translate-dir must be rebuilt together with libvkback_unix.so**: an older one has no `--fingerprint` and the
  renderer then refuses to start, saying so in vk.log.
- **Runs** (<scratch>/vkback-fix-2/, all through the GPU lock, no device loss; gate against main's *proposed*
  references, which are not approved):

| run | what | presents / world s | gate (proposed) | copy numbers (peak, buried, refused) | pipeline waits |
|---|---|---|---|---|---|
| p1-prison | cell, 9d0c68a8, first run of the new tool build | 429 / 36 (11.9 fps) | PASS, SSIM 0.91, crops within 0.05 st | 1,782 of 4,095 (1,782, 0, 0) | 41 stalls, 9.9 s; one of 8.62 s for 893 pipelines |
| b1-boat | deck, 9d0c68a8 | 2,684 / 137 (19.6 fps) | PASS, SSIM 0.81, crops within 0.06 st | 1,782 of 4,095 (1,782, 0, 0) | 5 stalls, 0.8 s |
| p2-prison | cell again, 9d0c68a8 | 493 / 36 (13.7 fps) | PASS, SSIM 0.90, crops within 0.03 st | 1,782 of 4,095 (1,782, 0, 0) | 2 stalls, 0.0 s |
| p3-prison | cell, tip 5a5cfd99 | 560 / 36 (15.6 fps) | PASS, SSIM 0.97, crops within 0.04 st | 1,782 of 4,095 (1,782, 0, 0) | 3 stalls, 0.0 s |
| b2-boat | deck, tip 5a5cfd99 | 2,648 / 135 (19.6 fps) | PASS, SSIM 0.73, sky +0.02 water -0.03 boat -0.15 st | 1,782 of 4,095 (1,782, 0, 0) | 17 stalls, 0.4 s |
| s1-stuck | cell, 9d0c68a8, a translate-dir that hangs on three vertex shaders (A26 check) | 836 / 50 (16.7 fps) | not judged (180 pipelines' draws left out) | 1,782 of 4,095 (1,782, 0, 0) | one of 28.71 s (867 of 1,047 made, 180 given up), then none over 0.9 s |

  In all of them: lookups answered "not mapped" for a mapping caught in a change 0; cache entries unusable 0;
  background jobs panicked 0; uploads with a source box corner other than (0, 0, 0) 0, with an empty box 0; resolves of
  a typeless image 0. The bind log agrees with the count (1,782 `chunk new` lines, b1). fix-1's runs of the same scenes: prison 334-407 presents in 34-36 s, boat 2,672-2,928 in 137 s.
  b2's boat crop is further from the reference than b1's (-0.15 against -0.06 st) although the two builds differ only
  in the cache lookup: the figures on the boat stand differently in the two shots (both looked at: same scene, same
  light). The deck shot's spread between runs is that large; "translate lookup" on the boat: 2,597 ms (b1), 1,070 ms (b2).
- **A regression made and removed in this round (p1's 8.62 s wait):** the A25 commit checked a cache entry's SPIR-V by
  its first word in the renderer's interface lookup. That read cost 0.8 ms a lookup in the game: "translate lookup
  (cache read)" 8,063 ms for 8,627 lookups in p1 and 8,191 ms in p2, against 1,060-1,336 ms in fix-1's runs. Outside
  the game the same read is 3.7 us with the page cached and 0.3 ms without (both measured over the 3,737 files).
  *Guess, not measured:* the uncached cost is btrfs decompressing the file's first extent (the mount has
  compress=zstd), and the pages are evicted while the title loads; the code comment and the commit message of
  5a5cfd99 state this as the cause, read them as this guess. The follow-up 5a5cfd99 looks at
  the file's size only there (one stat) and leaves the content to whoever reads the file: p3 has 721 ms for 8,905
  lookups (0.081 ms each). **Lesson:** a check added to a path that was made read-free on purpose (the maker reads
  the SPIR-V, not the renderer: main-cpu g5) is measured by the profile line that path already has, in the first
  run, not found by a wait that looks odd.
- **Finding outside the task:** the pipeline warm-up list (`warm-<key>.txt`, warm.rs) is keyed by the tool binaries'
  hash, so a rebuilt translate-dir starts with "0 pipelines known from earlier runs" (p1 and s1; 3,080 in fix-1's
  runs, 3,030 in p2 and p3) and the world's first frame makes every pipeline it draws, one after the other: with the
  lookup regression that was p1's 8.62 s; what it costs without the regression is not measured (p1's "wait: pipeline
  being made" was 3.3 s over the run). The list's keys are shader hashes and render state, nothing a translator build
  changes. Not changed here.
- **Second finding outside the task:** every run makes its rectangle geometry stages anew: 259 of them in p1 and in p2
  (`<run>/vk/shader-cache/<folder>/rectgs-<tool>/`, a rect-gs and a dxil-probe process each). The store's warm step
  links translations into the run's cache but not these. They are made on the translation threads while the title
  loads (started by the store's warm-up and the warm-up list).

## U1: the copy numbers run out at 4,095 live chunks

- A chunk past the last number got number 0 and read as nothing by address (memflat, the structure builder), with no
  log line. Now it is refused (`Error::CopyNumbers`, -28 at the PE boundary; HLE logs "umem: pool view failed" and the
  title's mapping fails), counted, logged once; a line is logged once when 7/8 of the numbers (3,577) are in use. The
  periodic "umem so far" line shows numbers in use, the peak and refusals. `copies.rs` holds the bookkeeping, tested
  without a device; the device test makes 4,095 pool chunks and has the next view refused.
- **How close runs come:** 1,782 of 4,095 in the prison and on the boat (p1, b1, p2; n3 had the same number): 44 %.
  The count follows the 4 MiB slices of the title's physical allocations that have a
  page shown: the prison's allocations are few and large (6,236, 900, 712, 712, 188 MB; HLE log "physical pages in the
  pool"), so chunks = touched slices.
- **Can the pool reach the limit: yes, by one.** The run scripts cap the pool at `VICTORY_UMEM_POOL_MAX_MB=16384`, which
  is 4,096 chunks of 4 MiB, beside the handful of chunks commits make (8 in n3); there are 4,095 numbers. The pool
  spans 64 GiB of offsets (16,384 possible chunks, HLE umem.rs `POOL_SPACE`), so only the cap keeps it near the limit.
  A title that stays inside the console's memory (16 GB in all, about 13.5 GB for the title) needs at most ~3,450
  chunks; the 7/8 line is at 13.97 GB. *Not proven* that a long session stays below: no long run was made here.
- **The structural answer, in three sizes** (none built here; the first two are HLE/PE or run-script changes):
  1. *One fact, derived:* the pool's cap comes from the numbers: `(MAX_COPIES - reserve for commits) * chunk size`
     instead of a separate 16,384 MB in the run scripts (rule 3). Past the cap HLE already has a logged fallback
     ("physical pages left on a section"). Then the pool cannot reach the limit at all, and the refusal built here is
     only the check behind it.
  2. *Fewer, larger chunks:* `VICTORY_UMEM_POOL_CHUNK_MB=8` halves every count (2,048 at the cap). The allocations are
     few and large, so rounding them up to 8 MiB costs little; what it costs in backing for slices touched by one page
     is not measured (memory-placement.md says lazy backing saved little). Needs one A/B of `held` MB.
  3. *No numbers at all:* in sparse-window mode a title address already is a GPU address (window + offset). A read by
     address could go through views of the windows (4 GiB each: 32 for the directory's 128 GiB) with the number taken
     from the address's high bits, and the directory would keep only the closed-page bit. That removes U1, U2 and the
     two-dword entry race (vkback.md A33) together. It rests on unbound sparse pages reading 0 (RADV reports
     `residencyNonResidentStrict = true` on the RX 9070 XT, vulkaninfo 2026-11-28), on memflat taking the view index
     from the address, and on stores to closed pages still being dropped. *A proposal, not proven.*

## U2: a dead chunk's number was given out again at once

- The memory of a dead chunk waits in the graveyard until the unbinding flush ran and the reader's timeline passed
  `reader_reserved`; its number went back on the free list at once and the next chunk took it (last in, first out).
  vkback then rewrote that number's two views in place while batches recorded earlier were not submitted: their
  shaders' (number, offset) pairs pointed into the new chunk.
- Now `binds::Dead` carries the number and `reap` returns it with the memory. **A name the GPU reaches memory by
  lives as long as the memory** (proposed as rule P13 by the audit; the same sentence covers vkback's `kept_shown`).
- Numbers of buried chunks count as in use; `enter_chunk` reaps before it refuses. **Not exercised by the game runs:**
  no chunk died in the prison or on the boat (0 `chunk dead` lines in binds.txt), so the periodic line showed 0 buried
  throughout. The device test `a_dead_chunk_waits_for_recorded_reader_work` is what shows the number held back and
  returned.
- The bind log has a new line `chunk freed n=.. mem=..` beside `chunk new` and `chunk dead`.

## A24: the shader cache key

- The folder was `loop-<limit><-memflat0><-early1>-<build>`; the translator reads about twenty `VICTORY_*` switches in
  non-test code (its build.rs collects 31 names, the debug ones included) and translate-dir inherits the game's environment. A run with one of the others set
  filled the shared folder with its shaders and read the default arm's: void A/Bs, stale shaders afterwards.
- Now `translate-dir --fingerprint` prints victory-shader's `emit::translation_fingerprint()` (source hash, every
  switch's value, the host's settings) and the folder is `tr-<BLAKE3 of that and of both tool binaries>`.
  `translation_fingerprint()` gained the three settings a host sets by a call (`memory_runs`, `memory_read_views`,
  `early_depth`), which were not in it.
- **No key, no start**: the old fallback folder ("unknown") is gone.
- The switch list is every `"VICTORY_*"` string in victory-shader's source, so debug and dump switches
  (`VICTORY_EMIT_DUMP`, `VICTORY_PROBE`, ...) move the folder too. Too wide is safe.
- Checked on the built tool: stable between calls; differs with each of `VICTORY_WAVE_LOCAL=1`, `VKB_MEMFLAT=0`,
  `VKB_EARLY_DEPTH=1`, `VICTORY_SHADER_LOOP_LIMIT=4096`, `VICTORY_F16_NEAREST=1`.

## A25: cache files written in place

- Both cache files are written under `<name>.<pid>.<n>.tmp` and renamed, the SPIR-V first, the meta last
  (one-shader path and the warm step); dxil-probe gets the temporary path.
- An entry that is there and cannot be read (meta not JSON or of another shape, SPIR-V not whole words; with the magic
  number where the file is read) is removed, counted and made again once. The warm step checks the same way (`usable`), so a bad entry in the
  store's shared cache is remade there instead of being linked into every run. Unusable files are unlinked, never
  rewritten: a run folder's hard link to a store file keeps its bytes.
- In the runs: 0 unusable entries, in the warm steps (3,737 entries checked each) and in the game. (The audit found no empty meta among 3.1 million files; a meta cut later in the file would
  only show now.)
- The warm step's check (meta parsed, SPIR-V's size and first word) costs about a second: 3,737 entries in 1.6 s (p2)
  against 0.5 s before. In the game the interface lookup looks at the meta and the SPIR-V's size only (see the
  regression above); a file of a plausible size that is not SPIR-V is removed and counted by the maker that reads it.
- A killed process leaves its `.tmp` file (and now its `in-*.tmp`/`out-*.tmp` folders) behind: derived data, nothing
  reads them; nothing cleans them up either.

## A26: panics and hangs in translation and pipeline waits

- **The translation pool** (now xlate.rs) runs keyed jobs under `catch_unwind`: a panic fails the key ("translation
  job panicked: ..."), counted, and the thread lives. Live's container-writer thread has the same guard. Before, a
  panicked job's key stayed "running" for the run and four panics ended all translation.
- **A job has a deadline**: a job found running past 60 s is stuck; pipelines that need it are not waited for.
- **A pipeline whose draw gave up after 60 s is stuck**, a state of its own: later draws do not wait (they waited 60 s
  each before, a hang by instalments), they are left out like a failed pipeline's draws, counted, and the making is
  pushed on every 250 ms without waiting. Made after all, it draws again.
- **Decided on purpose, to be confirmed by the maintainer:** the frames of those later draws are shown. The "no
  drops" rule holds a frame back when a draw was given up; applied to every frame of a stuck pipeline it would freeze
  the window for the rest of the run. So the rule's one exception is now permanent per pipeline instead of per draw.
- **Typed state**: `pipewait::NotMade::{Being(Translating | RectStage | AgainWithoutRect | OnWorker | Stuck),
  Failed(String)}` replaces `starts_with("being made")` at four sites; a test keeps message text out of control flow.
- **Shown in the game (s1-stuck, script <scratch>/vkback-fix-2/stuck/run-stuck.sh):** a stand-in translate-dir never
  returned from the translation of three vertex shaders that 180 recorded pipelines share (rectangle pipelines: the
  run made 79 rectangle geometry stages where p1 made 259). The in-run store warm-up queued the three jobs at renderer
  start. The world's first frame drew those pipelines before the jobs were 60 s old and waited for them ("wait:
  shaders translating" 27.4 s, the frame's 28.71 s wait with the line on screen) until the jobs' deadline passed;
  then all 180 were stuck at once: "translation jobs found running past 60 s 3", "pipelines stuck now 180", 180 draws
  given up in that one frame (not shown), and from there 157,320 draws left out without a wait over 50 world seconds,
  1,940 of 1,991 presents shown, 15.7-19.1 fps, no later wait over 0.9 s. Before this change each of those draws
  waited 60 s: the run would not have reached the cell. "Stuck pipelines made after all" stayed 0 (the stand-in never
  returns). **Not shown by a run:** a wait ended by the draw's own 60 s (`wait_stuck`; here the job's deadline came
  first, so "given up" stayed 0), and a stuck pipeline being made after all.
- Open: a translation that failed stays failed for the run, also for causes that pass (full disk, a failed fork).
  The submission thread has no panic guard (audit A8).

## A27: the source box of an upload

- The copy read the footprint's top-left texels whatever the box named. It now adds the box's corner as an offset into
  the footprint, as vkd3d-proton (command.c:9551-9557, vkd3d_private.h:6691-6698); `copysub::footprint_corner` is the
  one function for the upload's source corner and the readback's destination corner.
- An empty source box copies nothing in every direction (the reference returns, command.c:11151-11155); a box that
  leaves its footprint is not copied. Both counted.
- **Is it reached:** not in these runs. The boat run made 5,115 staged uploads (and more in place); none had a source
  box with a corner other than (0, 0, 0), none an empty box. The fix is right by the reference and unproven by a run.

## Counters only: U3, A28

- U3: lookups that answered "not mapped" for a mapping caught in a change: 0 in the prison and on the boat (371,171
  mappings entered in p1). The typed Busy answer with retries is not needed by what these runs show; heavier streaming
  (a drive through the city) is not measured.
- A28: resolves of an integer-mapped (typeless) image in a non-integer format: 0 in both scenes. Whether the title
  resolves at all there is not counted (no resolve note of any kind appeared).

## What to do differently

- A limit written in a learning is a check in the code in the same commit (the 4,095 was in memory-placement.md for
  two days and nowhere in umem).
- Before keying a cache by hand, look for the key the producer already exports (`translation_fingerprint` existed and
  nothing called it), and add to it rather than beside it.
- A state other code branches on is a type from its first use. The message prefix was matched at four sites within
  two days of the first one.
- A fix that cannot be reached by a normal run (a hung translator) still gets one run with a stand-in that provokes
  it: the script is <scratch>/vkback-fix-2/stuck/run-stuck.sh.
