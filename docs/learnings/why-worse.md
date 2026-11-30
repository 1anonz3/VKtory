# Why cold-cache/verify streamed worse than stream-5 on the boat (why-worse agent, 2026-11-27)

Question: the maintainer called the stream-5 boat runs (<scratch>/stream4/x5on, x5off: streaming-4 59bcc963 + e8267548)
"suuper good, no streaming lag"; verify and greenfield/cold-cache (0af1f43a, 48 commits more) looked much worse.
Which change costs that? Scripts: <scratch>/whyworse/ (stalls.py, run.sh).

## Answer: no commit. Cache state

The two sets of runs did not have the same caches. Every bad boat run is a pipeline wait. None is a streaming
stall.

| run | Mesa cache (XDG_CACHE_HOME) | pipelines in vkback's warm-up | draw-time pipeline build | pipeline wait | compile hold | 5 s lines < 10 fps | worst line |
|---|---|---|---|---|---|---|---|
| stream4/x5on | ~/.cache (warm, 1.1 GB) | 6,443 (perf/pre3's vk dir, many earlier runs) | 8 ms | 0 | 0 | 0 | 13.7 |
| stream4/x5off | ~/.cache | 6,443 | 13 ms | 0 | 0 | 0 | 14.2 |
| cold/a1 | fresh cold/xdg1 | 0 (store: 0 recorded) | 190.0 s (112 ms per pipeline) | 177.8 s | - | 3 | 0.1 |
| cold/a2 | fresh cold/xdg2 | store 1,693 (warm-up took 48.7 s) | 27.6 s (18.9 ms each) | 22.3 s | - | 5 | 0.9 |
| verify/r1 | fresh verify/cache-r1 | 0 | 6.6 s | - | 171.9 s | 7 | 1.2 |
| verify/f1 | verify/cache-r1 (2nd use) | 2,442 | 0.5 s | - | 3.7 s | 1 | 1.4 |
| verify/s2-default | verify/cache-r1 | 2,253 | 1.2 s | - | 9.7 s | 1 | 6.2 |

(Sums of the per-5 s profile entries over the run. The near-zero lines are 5 s windows with 4-16 s of
`wait: pipeline being made` / `present: compile hold`, not texture or umem work. x5on's worst line, 13.7 fps, is
slot reads and descriptor work at world entry with no pipeline waits.)

So "it was just a cold cache" is right, with two parts:
1. **Driver cache.** The verify/cold runs set XDG_CACHE_HOME to a fresh directory, so RADV/ACO compiled every
   pipeline from scratch (19-112 ms each, against <1 ms with ~/.cache). x5on/x5off ran with the default ~/.cache.
2. **Pipeline list.** x5 copied perf/pre3/vk: 6,443 pipelines known, all made during the load screen. The cold-cache
   store had 1,693-2,475 recorded, mostly from prison runs, and the boat needs about 3,480.
On a cold cache the no-drops wait (0af1f43a) and the compile hold (a69e2d0f) turn compiles into visible freezes. That
is by design (no drops is a maintainer rule). They cost nothing when the pipelines are warm (see the A/B below).

## A/B on the boat (same recipe as x5on)

One run, `<scratch>/whyworse/w1` (23:47-23:50, `whyworse/run.sh w1`). Binary: cold/bin (PE, translate-dir and
rect-gs from verify/bin-small 583cef4a; .so from the cold-cache tree at 22:28 = 0af1f43a's content). Recipe from
stream4/run.sh: START=boat SKIP_REPEAT=6, VKB_GTT_BUDGET_GB=14.3 (budget 14,643 MB, the same as x5), STABLE_STOP.
The store warm step ran first (3,715 shaders already translated, 2,475 recorded pipelines). Default XDG_CACHE_HOME
(~/.cache). Every default switch is on: no-drops wait, compile hold, fa298c1c barrier, REC_THREADS, texback,
FILL_BYTE_RUNS, XOR_DETILE, memflat, translator v6.

| run | warm-up | draw-time build / pipeline wait / compile hold | world fps (fps.sh) | 5 s lines from #20: mean / min / last 6 |
|---|---|---|---|---|
| whyworse/w1 (cold-cache) | 2,475 made in 5.5 s | 21 ms / 0 / 0 | 22.3 (35 s) | 24.6 / 15.4 / 24.7 |
| stream4/x5on (stream-5) | 6,443 | 8 ms / 0 / 0 | 20.0 (24 s) | 24.0 / 13.7 / 21.1 |
| stream4/x5off (stream-5) | 6,443 | 13 ms / 0 / 0 | 21.0 (20 s) | 25.5 / 21.7 / 23.6 |

So with warm caches cold-cache streams as well as stream-5 on the boat, or a little better: settled 24-25 fps
against 20-23, and a worst line of 15.4 against 13.7. There is no streaming regression in the 48 commits. No run was
spent on fa298c1c or REC_THREADS: nothing is left for them to explain (cold-cache = streaming-4 within noise; one
run, not ABBA). The maintainer, watching w1: "framerate fairly stable, similar to the good streaming results". The picture
flickered: that is the exposure-pair bug (exposure-pair.md: warm store → one copy stays zero), not streaming.

Note: the store warm-up made 2,475 pipelines in 5.5 s with the warm Mesa cache (w1). With a fresh one it took 48.7 s
(a2): about 20 ms per pipeline, which is the driver compile.

## Recommendations

- Streaming/perf A/B runs: use the default (or one persistent) XDG_CACHE_HOME. A fresh XDG dir is a cold-driver-cache
  test, and its 5 s lines are pipeline compiles, not streaming. Before judging a run, read three totals: `warm-up: N
  pipelines known` / `shader store: ... warm-up`, `wait: pipeline being made`, and `present: compile hold`
  (whyworse/stalls.py prints them per slow line).
- Grow the shader store with a boat run or two (it holds 2,489 pipelines, the boat uses ~3,480; x5's list had 6,443),
  so a cold-Mesa start pays its compiles in the load-screen warm-up instead of in play.
- Real cold-start cost (fresh Mesa cache) stays: ~20-110 ms per pipeline, seconds of "Compiling shaders" in play. That
  is the cold-cache agent's topic (warm-up before the world, more workers), not a regression.

## Hand-off

Done. Open: none from this question. The flicker in w1 belongs to the exposure-pair work.

