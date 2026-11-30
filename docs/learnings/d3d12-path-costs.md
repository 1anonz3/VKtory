# Where frame time goes in the D3D12 path (the baseline)

## Current state (2026-11-27)

- The baseline to beat: 62-68 ms per world frame (about 15 fps) standing still, about 80-85 %
  of it memory sync (copies and copy-back). Measured 2026-11-26; no work goes into this path's
  costs any more (Decision below).
- vkback's world frame for comparison (16.0 fps, 62.5 ms median in vk34; 16.27 fps in vk51):
  geometry.md; renderer CPU and spikes: perf-spikes.md.
- Rule kept from here: measure only after the world has settled (3-5 min in), and check RAM,
  pressure and other heavy processes first (running-the-game.md, "Reading a run").

Read from the per-frame line `victory_gpu::host: X fps, Y ms/frame (Z preparing:
copies ..., textures ...; ... on the GPU; ... copying back ...)`. The Vulkan path
must log the same line, so the two compare directly.

## In the world, standing still (2026-11-26, 3 runs, 36 samples each, medians)

| Per frame | Time |
| --- | --- |
| Whole frame | 62-68 ms (about 15 fps) |
| Preparing | 52-60 ms |
| Copies, title memory to GPU | 24-37 ms, 88-96 MB |
| Copying back | 25-35 ms, 40 MB |
| Textures | about 1 ms, 22 MB |

**About 80-85% of the frame is memory sync.** That's the work the in-place design
removes. GPU rendering time barely shows up. This is the case for the greenfield
path, not proof that Vulkan will be fast: per-op submit, GPU time and shader
compiling can still eat the gain.

Moving around (maintainer play, umem + avatarmanz build): 10-12 fps, copies 40-60 ms
for about 100 MB, copy-back 45-55 ms.

## The first minutes of the world are not representative (2026-11-26)

- In the first 3 minutes it ran at 0.4-5 fps. Copies took 200-300 ms per frame,
  about 12,500 textures were waiting to upload, wineserver sat at 100% CPU, and
  RAM was tight. Then it jumped to 12 fps within a minute.
- **Correction:** first blamed on shader compiling. The overlay showed all
  shaders compiled. The approximately 500 dropped draws per frame belong to the
  ray-tracing structure builder, which is off by design. The "(6 being made)"
  count stayed at 6 in every line, which points to 6 stuck vkd3d pipeline
  builds, but they cost only 3-7 draws per frame.
- Three causes coincided, and they weren't separated: world streaming finishing,
  9 GB of RAM freed (agent temp files in tmpfs /tmp, see running-the-game.md), and
  a restic backup finishing. *Inconclusive.*
- Measure only after the world has settled (at least 3-5 min in), and check
  `free`, `/proc/pressure/*` and other heavy processes before blaming the code.

## Decision

Since 2026-11-26 no more effort goes into the D3D12 path's copy costs or stuck
vkd3d pipelines. The Vulkan build makes them moot.
