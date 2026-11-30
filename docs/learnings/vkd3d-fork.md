# A vkd3d-proton fork over umem memory?

## Current state (2026-11-27)

- Closed: the maintainer chose direct Vulkan (vkback); no more work on this fork. Kept for the facts.
- Settled (*solid*): GPU memory crosses between umem and winevulkan in both directions at
  4 KiB granularity, coherent: export through a D3DKMT object's dma-buf, import through a
  hand-made D3DKMT resource (KMT global). wineserver request numbers differ per build.
- The one game run (run2) was *inconclusive*: 7.5 fps against about 15 on the copy path, with
  RAM pressure and most copies still outside umem.
- Fork and build setup: `<vkd3d-proton checkout>` (branch `victory/inplace`),
  `<scratch>/vkd3d-fork/`.

The question (2026-11-26): could a fork of vkd3d-proton put D3D12 heaps on umem
memory, so the old D3D12 path reads title memory in place instead of copying?
vkd3d-proton is a PE DLL on winevulkan, and winevulkan's VkDevice is not umem's
device. So the GPU memory has to cross from one device to the other.

- Probe: branch `greenfield/vkd3d-probe`, crates `greenfield/wine/vkd3d-probe-pe`
  (test exe, ash on winevulkan) and `vkd3d-probe-unix` (unix library).
- Runner and outputs: `<scratch>/vkd3d-probe/`
  (`scripts/run.sh [all|placed]`, `result-all.txt`, `out-placed.txt`).
- Sources read: ValveSoftware/wine experimental_11.0 (`dlls/win32u/vulkan.c`,
  `d3dkmt.c`, `server/d3dkmt.c`) and vkd3d-proton 2576c0b (the 3.2 build that
  Proton ships). Copies are in `<scratch>/vkd3d-probe/src-ext/`.

## Verdict (2026-11-26, solid, one run each, all checks OK)

**The memory crosses in both directions, at 4 KiB granularity, with CPU and GPU
coherent.** The earlier "no dma-buf from vkd3d" result was a dead end in
vkd3d-proton 3.2's code, not in winevulkan.

### A. winevulkan memory to umem (export)

1. **What winevulkan exposes to PE code** (240 device extensions):
   - Exposed: `VK_KHR_map_memory2`, `VK_KHR_external_memory_win32`,
     `VK_EXT_external_memory_host`.
   - Absent: `VK_EXT_map_memory_placed`, `VK_KHR_external_memory_fd`,
     `VK_EXT_external_memory_dma_buf`. They are in the `UNEXPOSED_EXTENSIONS` list
     in `make_vulkan`. Asking for map_memory_placed fails with
     `VK_ERROR_EXTENSION_NOT_PRESENT`.
2. **A placed map works anyway, without the extension.**
   - What happens: in win64, `win32u_vkMapMemory2KHR` passes the client's pNext
     straight to RADV. It only uses placed maps itself under WOW64 (`zero_bits`).
   - The test: `vkMapMemory2KHR` with `VK_MEMORY_MAP_PLACED_BIT_EXT` and an
     address reserved with `VirtualAlloc(MEM_RESERVE)`.
   - Result: SUCCESS, and the pointer is the requested address, in both ReBAR and
     GTT cached. A compute write shows up there.
   - The catch: this is undefined behaviour (the feature was never enabled), and
     it gives only one whole-allocation view.
3. **Underneath, winevulkan's Map is an mmap of `/dev/dri/renderD128`** at the
   BO's fake offset. That is why heap-alias could add a second whole view but no
   windows: DRM GEM offsets only map whole objects.
4. **Export gives a real dma-buf.**
   - The steps: allocate with `VkExportMemoryAllocateInfo(OPAQUE_WIN32)`, then
     `vkGetMemoryWin32HandleKHR` gives an NT handle.
   - `wine_server_handle_to_fd` on that handle fails with
     `STATUS_OBJECT_TYPE_MISMATCH` (0xc0000024). The handle names a
     `dxgk_shared_resource` wrapper.
   - On the unix side, the wineserver request `d3dkmt_object_open(type
     RESOURCE, handle)` returns the D3DKMT object handle. `wine_server_handle_to_fd`
     on that gives `/dmabuf:`, 16 MiB.
   - Mapped with `mmap(MAP_FIXED)`: a whole view, plus a 1 MiB window at file
     offset 0x3000 over VirtualAlloc reservations.
   - Coherent in all three directions, in ReBAR and GTT cached:
     - vkMapMemory pointer to window;
     - window to whole view;
     - compute write to both views, and a CPU write through the window kept next
       to a GPU write.

### B. umem memory to winevulkan (import)

The fd here is a raw amdgpu BO exported as dma-buf (umem-unix `OP_CREATE_BO`). It
is the same kind of fd umem maps, mapped umem-style at a reserved address.

- **A plain Wine file handle** (`wine_server_fd_to_handle`) is refused for every
  handle type:
  - OPAQUE_WIN32, D3D12_HEAP and D3D12_RESOURCE: `d3dkmt_object_query` fails with
    `OBJECT_TYPE_MISMATCH`;
  - KMT: `INVALID_PARAMETER`.

  In both cases vkAllocateMemory returns `VK_ERROR_OUT_OF_HOST_MEMORY`.
  winevulkan only imports D3DKMT objects: `win32u_vkAllocateMemory` →
  `d3dkmt_open_resource` → `d3dkmt_object_get_fd`.
- **Raw `VkImportMemoryFdInfoKHR` in the chain does not work.** The thunk drops it
  (`convert_VkMemoryAllocateInfo_win64_to_host Unhandled sType 1000074000`). The
  allocation "succeeds" as fresh memory, not shared (both checks FAIL).
- **A hand-made D3DKMT resource works.**
  - The steps: the unix side sends the fd (`wine_server_send_fd`), then issues
    `d3dkmt_object_create(type 6 RESOURCE, fd)` with `wine_server_call`. This is
    what win32u's unexported `d3dkmt_create_resource` does.
  - It returns a KMT global (0x400000xx). Importing it as `OPAQUE_WIN32_KMT` gives
    SUCCESS in VRAM and GTT cached.
  - The GPU write through the import is seen at umem's CPU mapping, and a umem CPU
    write is seen through vkMapMemory of the import.
  - The object handle as OPAQUE_WIN32 or D3D12_HEAP is refused: an NT handle would
    need one more request, `d3dkmt_share_objects`. KMT is enough.

## Pitfall: request numbers are per build (solid)

**The `enum request` index differs between the source and the binary.** In the
installed experimental-11.0-20261112, `d3dkmt_object_create` = 301 and
`d3dkmt_object_open` = 304. The fetched experimental_11.0 `server_protocol.h` says
298/301, and the order of names in `strings wineserver` is not the enum order.

The wrong numbers silently ran `resume_process` and `set_keyboard_repeat`.
Calibrate with `WINEDEBUG=+server`, which traces requests by name. A real
integration should check at init, or carry a tiny Wine patch that exports
`d3dkmt_create_resource`.

## What the fork would change (from source, not built)

These come from a read of vkd3d-proton 2576c0b. Line numbers are in that tree.

- **Heaps over umem memory** (umem stays the owner; route B):
  - Add a pNext to `vkd3d_allocate_heap_memory_info` (vkd3d_private.h:820). Set it
    in `d3d12_heap_init` (heap.c:~330) with `VkImportMemoryWin32HandleInfoKHR(KMT
    global)` and pass it on in `vkd3d_allocate_heap_memory` (memory.c:2331).
  - A pNext already turns off suballocation (memory.c:2214), BDA padding and
    zero-init (`vkd3d_is_imported_allocation`).
  - Add `VkExternalMemoryBufferCreateInfo(KMT)` for the heap's global buffer in
    `vkd3d_create_buffer` (resource.c:188).
  - Entry point: a private `CreateHeapFromKmt(global, size, kind)` on the device,
    or `OpenSharedHandle` for heaps. Today that only handles resources and
    fences (device.c:6859/7010). The import template is resource.c:4463-4479.
  - One heap per umem chunk.
- **Placed buffers at 4 KiB offsets: easy.**
  - A placed buffer is a slice of the heap's single global VkBuffer
    (`vkd3d_memory_allocation_slice`), so Vulkan imposes no alignment.
  - Only the check at resource.c:4704 (64 KiB default) needs relaxing for buffers.
    `USE_TIGHT_ALIGNMENT` already allows 256 B.
- **Placed textures at 4 KiB offsets: hard.**
  - 4 KiB is allowed only for small, non-RT/DS textures. After the check, the
    offset is silently rounded up to `vkGetImageMemoryRequirements().alignment`
    (resource.c:4735).
  - True in-place textures would need an image alignment of 4 KiB or less (via
    `VK_MESA_image_alignment_control`) **and** a RADV image layout byte-identical
    to the title's console tiling, which is unknown.
  - Expect textures to stay copied or detiled.
- **Aliases** (one page at several title addresses): every alias maps to the same
  (heap, offset), so the D3D12 path needs one placed resource per (chunk, offset).
  It does not need a heap per view.
- **Building the fork:** no mingw cross compiler is installed
  (`x86_64-w64-mingw32-gcc` is missing). vkd3d-proton builds with meson + mingw,
  or with its Docker build.

### Effort, rough

| Item | Effort |
| --- | --- |
| Unix side: KMT resource per umem chunk, request calibration | 0.5-1 day |
| vkd3d fork: heap import + private entry point + buffer 4 KiB placement + build setup | 2-4 days |
| VIctory D3D12 path: create placed buffers over title memory instead of copying, keep the copy-back for what the CPU reads | 3-5 days |
| Textures in place | open-ended; probably not worth it |

## Recommendation

**Memory is no longer a reason to drop vkd3d.** Route B (umem allocates, vkd3d
imports through a KMT global) works on stock Proton with no Wine patch. That's
enough to test the main cost directly: copies are 80-85% of the D3D12 path's frame
(d3d12-path-costs.md).

What the fork does not remove:

- the per-call D3D12 translation overhead;
- the vkd3d pipeline stalls;
- texture copies.

It also adds a fragile wineserver ABI dependency. vkback avoids all of that, but it
still has to finish rendering.

**Suggested next step:** a 1-2 day spike that imports umem chunks as heaps in a
vkd3d fork, placing buffers only, and measures fps against linux/avatarmanz. It
decides with a number, instead of a rewrite. *Inconclusive* until it is measured.

## The fork spike (2026-11-26, cancelled before any run)

Cancelled by the maintainer: vkback makes the victory-gpu side throwaway. Nothing was
measured. What exists, for whoever picks it up:

- **Fork:** `<vkd3d-proton checkout>`, branch `victory/inplace` (fa4d61c1 on
  2576c0b4, local only). Export `VICTORY_CreateHeapFromKmt(device, kmt, size,
  kind, iid, heap)` in d3d12core.dll: a buffer-only heap whose memory is imported
  as OPAQUE_WIN32_KMT (field `victory_kmt` through heap init and the memory
  allocation; it counts as imported, so there's no zero-init, suballocation or BDA
  padding). Its global buffer carries `VkExternalMemoryBufferCreateInfo(KMT)` via
  an internal resource flag 0x80000000. Buffers can be placed at 4 KiB offsets.
  It compiles; it was never run.
- **Building it is quick and needs no mingw on the host:**
  `<scratch>/vkd3d-fork/docker/Dockerfile` (archlinux:base-devel plus meson,
  mingw-w64-gcc, glslang, wine for widl, ninja) and `<scratch>/vkd3d-fork/build.sh`
  (64-bit only, meson cross file `build-win64.txt`). Docker image build: about
  1 min. Full build: about 1 min. It strips to 6.9 MB, the same size as Proton's,
  and imports only UCRT api-ms-win-crt-* (no libgcc or winpthread DLLs).
- **Loading it without touching the prefix (untested):** proton-run.sh runs
  wine directly with `d3d12,d3d12core=n,b`, so DLLs next to victory.exe should
  win over the prefix's system32.
- **umem side** (VIctory branch `greenfield/vkd3d-inplace`, WIP commit
  e4bd728a, never compiled for Windows):
  - `Memory::chunk_at(cpu)` gives the chunk id, a dup'd dma-buf fd, the offset
    and the bytes left in the mapping.
  - umem-unix `OP_CHUNK_KMT` (25) makes one wineserver D3DKMT resource per
    chunk, using request 301 only when `<proton>/version` (found via the
    ntdll.so path in /proc/self/maps) says experimental-11.0-20261112, or when
    `VICTORY_KMT_REQ_CREATE` is set. A reply that isn't 0x4xxxxxxx turns it off.
- **victory-gpu:** the existing in-place machinery already does almost
  everything. `Shadow::placed` (shadow.rs) skips copies, the watch and the
  copy-back for any `inplace::Placed`. `port.rs` is the template for "a region
  heap plus a placed buffer". The new provider `umemheap::place_for` only has to
  go first at the two `place_for` sites in shadow.rs. It also must call
  `inplace::counted`, and use `shadow::in_place_let_go` when umem unmaps a range
  (hooked in `watch::title_umem_mapped(.., false)`).
- **Open risks, not checked:**
  - Textures stay copied, and their uploads CPU-read title memory. With 0x801
    in VRAM that's 0.02 GB/s, so the first run must use `UMEM_PLACE=gtt`. Then
    the GPU reads about 680 MB/frame over PCIe, which may be run 7's GPU-time
    rise again.
  - Heaps over freed chunks are never released (GPU memory leaks).
  - Pool buffers that span 4 MB pool chunks stay copied (raise
    `VICTORY_UMEM_POOL_CHUNK_MB`).
- **Tooling pitfall:** the worktree-isolation hook refuses `git clone` or
  heredocs that mention git outside the worktree. Plain
  `git clone URL /abs/path` and `git -C /abs/path ...` from the worktree cwd
  work. Write Dockerfiles with the Write tool.

## The fork spike, measured (2026-11-26, one run, *inconclusive*)

The maintainer approved one measurement. The branch `greenfield/vkd3d-inplace`
(e4bd728a plus a merge of the umem-pool cap, c96225e8) compiled as it was.

**The mechanism works in the game (solid):**
- The fork's DLLs placed next to victory.exe are picked up (log line "umem heaps:
  on").
- The hand-issued `d3dkmt_object_create` (request 301) gives KMT globals
  0x400000xx.
- `VICTORY_CreateHeapFromKmt` made 14 heaps over 3.9 GB of umem chunks, with 0
  failures.
- 4151 title buffers and windows were placed in them (903 MB), with 0 placement
  failures.
- The GPU spot checks read the title's bytes through the heaps (6 OK, 0 bad).
- No device loss, and the picture looked right in 5 screenshots over 3-9 min
  (prison interior and corridor, lit, people and textures as usual).
  Screenshots: `<scratch>/vkd3d-fork/run2/game-shot-*.png`.

**Numbers:** run2, 3-7 min in the world, 42 frame-line samples with at least
1000 draws:

| Per frame (median) | Baseline (copy path) | Fork + umem heaps |
| --- | --- | --- |
| fps | about 15 | 7.5 (p10 3.2, p90 14.6) |
| Frame | 62-68 ms | 133 ms |
| Copies | 24-37 ms, 88-96 MB | 60 ms, 63 MB |
| Copy-back | 25-35 ms, 40 MB | 9.5 ms, 19 MB |
| Textures | about 1 ms, 22 MB | 13 ms, 31 MB |
| GPU | (barely shows) | 4 ms (p90 11) |

**Why it's not a clean result:**
1. **RAM:**
   - The run sat at 3-5 GB of MemAvailable, and the run's own guard ended it at
     7.3 min (MemAvailable 3.1 GB).
   - In run1, without the pool cap, the umem pool backed 7.1 GB of GTT. That
     left 0.1-0.4 fps and swapping, and the run was stopped.
   - GTT buffer objects are resident RAM, and with `UMEM_PLACE=gtt` all of
     umem (4.6 GB of commits plus the pool) is RAM.
2. **Most of the copies are still memory umem doesn't own:**
   - With `VICTORY_UMEM_POOL_MAX_MB=4096` only 960 MB of the page pool is
     umem; the title's big page allocation stays on sections. 2470 ranges
     were "not umem".
   - Crossings fell from 436 to 84 with `VICTORY_UMEM_POOL_CHUNK_MB=64`
     instead of 4 (the 4 MB pool chunks split the 10 MB pool buffers).
   - The biggest copy left is 0xc020000+0xae00000 (174 MB, the "host copy in
     the card's memory"). It isn't umem in this run: not examined.
3. **Frame times swing 3-15 fps** within the same window. Streaming and RAM
   pressure aren't separated from the change.

**What it does show:**
- The copy-back drops from 25-35 ms to about 10 ms for what is in place.
- The GPU time stays low (4 ms median) with everything umem in GTT. Run 7's
  54-233 ms didn't repeat at this coverage.

**The deciding run would need:**
- the whole page pool on umem with enough RAM; or VRAM for 0x801, which needs
  the texture uploads not to CPU-read title memory first;
- the 174 MB buffer on umem;
- no other heavy RAM users.

Launch: `tools/lock.sh gpu vkd3d-fork-spike-run2 <scratch>/vkd3d-fork/run2/inner.sh`
plus `autorun.sh <run2> 540` and `run2/watch.sh` (screenshots cropped to the
game monitor, and the MemAvailable < 3 GB guard).

- **Pitfall:** `spectacle -f` captures every monitor, including private apps.
  Crop to the game's monitor (`magick -crop 2560x1440+1920+0`) and delete the
  original.
