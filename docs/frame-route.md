# Route to the first milestone: one frame on Vulkan

Milestone: render one frame of the title on Vulkan, with the new memory layer
(title memory = dma-buf BOs at the title's addresses) and our translated
shaders passed through dxil-spirv. Written 2026-11-26 from a read of
`linux/avatarmanz` (= `greenfield/base` minus one commit) with no game or GPU
runs. Paths are relative to `crates/victory-gpu/src` unless stated.

Decisions are made here so work can start; the reasoning is next to each.

## 0. Correction to the premise: there is no PM4 stream

The title is a D3D12.X (GDK) title and **no code in this repo decodes PM4 or
GFX10 command packets**. `list.rs:3-6`: the title's inlined code writes
packets into a list only while its put pointer is below a limit, "our lists
keep the pointer and every limit at zero, so every command reaches the table
as a call". The command stream is therefore the sequence of D3D12.X method
calls the title makes (Draw, SetPipeline, SetGraphicsRootDescriptorTable, ...),
with console-shaped arguments: GPU virtual addresses that are CPU addresses,
descriptor handles that are plain addresses into 32-byte console descriptors
(`descriptor.rs:1-9`), root parameters, GFX10 shaders in containers.

Consequences: (a) the "decoder" is the call-handler layer plus `draw.rs`
state; there is no packet parser to reuse or port; (b) GFX10 appears only in
`victory-shader` (shader ISA) and in `victory-formats` (tiling, descriptor
fields); (c) a "console-level capture" means a capture of those calls.

## 1. Capture formats that exist

### 1a. Console-API-level: VICREC02 (the one that matters), on `capture/step1-probes`

Not in this branch. It lives in `<capture checkout>` (branch
`capture/step1-probes`, 51 commits ahead of the merge base 2119b0e4):
`crates/victory-gpu/src/record.rs` (995 lines), `replay.rs` (1255),
`probe.rs` (387), design in `docs/frame-capture.md` there.

- Records, in a live run, **every call the title makes into victory-gpu**
  (list, queue, device methods) with its arguments and the title memory its
  pointer arguments name; plus every read of title memory the GPU layer makes
  (`MEMORY` events); plus object creations from process start (`CREATE`).
  So it is the decoder's *input*, exactly the console level (record.rs:1-24).
- Format: magic `VICREC02`, then events `kind u8, seq u64, len u32, payload`;
  kinds CALL, FRAME, START, END, CREATE, GONE, MEMORY, SAME (record.rs:36-55);
  ~85 entry numbers (record.rs:70-175: Draw=3, SetPipeline=15,
  GraphicsTable=19, CreatePlacedSrv=307, CreatePipeline=216, ...).
- A capture folder: `events.bin` (calls), `memory.bin` (base snapshot of
  title memory at the window start), `regions.txt` (43 reserved regions with
  addresses: 62 GiB xmem address space, title allocator, ours), `views.bin`
  (descriptor view table, 4 MB), `host.bin` (contents of host-only textures:
  render targets etc.), `same.bin` (slim variant, hash-deduped memory events).
- **On disk now** (`$VKTORY_DATA/captures/`, outside the repo, asset
  policy applies, never commit): `rec5` 20 GB (events 3.7, memory 14.7, host
  2.5), `rec5-slim` 3.5 GB events+same (hard-linked to the rest, 20 GB
  apparent), `rec5-v2` 7.8 GB real (events 1.9, same 1.8, memory 3.8, host 0.5).
  I scanned rec5-v2's `events.bin` (python, read-only): 1.60 M MEMORY events
  (1.2 GB), 206 k CALL events (9.9 MB: small), 97 k CREATE events (675 MB),
  37 k SAME, 3 FRAME events, so a **3-present window**. Hot entries: 307
  CreatePlacedSrv 25.9k, 24 ComputeView 24.9k, 19 GraphicsTable 20.9k, 5
  Dispatch 15.1k, 15 SetPipeline 14.8k, 22 ComputeConstants 13.8k, 31
  ExecuteIndirect 12.6k. Draw (3) / DrawIndexed (4) are 394 / 456 calls only, a
  compute-heavy frame: the title does GPU-driven rendering through
  ExecuteIndirect (`indirect.rs` 4018 lines clamps its arguments).
  Which scene the window shows is not recorded in the folder; the design doc
  says "first check: a menu frame, then a world window".
- Replay is Windows-only (`replay.rs` runs the events through the same
  victory-gpu entry points, under Proton, regions reserved at the same
  addresses first; docs/frame-capture.md "Replay").

### 1b. D3D12-boundary: VICFRAME (in this branch), no recordings exist

`replay/record.rs` (2782 lines), `snap.rs`, `wire.rs`, `play.rs` (3546). Hooks
the *host* D3D12 objects and writes one frame (magic `VICFRAME`, wire.rs:8):
host commands, root signatures, PSO descriptions with the translated DXIL, views,
host GPU memory (docs/replay.md: 9 GB per frame, 5.4 s stall). **No `capture-*`
folder or `frame.bin` exists on this machine** (`find / -xdev`). Replay is
Windows-only (`play.rs` uses `std::os::windows`). `capture.rs` (864) only
writes presented frames to PNG (`VICTORY_CAPTURE`): the reference image for
diffing. No register or indirect-buffer capture exists, because there are none.

## 2. Where the console to host translation happens

```
title code ──(D3D12.X vtable call)──► list.rs / list/thin.rs   handlers, per-list state
   (inlined packet writes disabled)   queue.rs                 Execute/Signal/Wait/Present
                                      descriptor.rs            view creation, copy: words in title memory
                                      resource.rs/heap         placed/committed resources, VA = CPU addr
        │                             pipeline.rs              title PSO objects (cheap, lazy)
        ▼
draw.rs  State per list (setters :960-1190: pipeline, heaps, tables, views,
        │ constants, VB/IB, targets, viewports...). Draw :3630, DrawIndexed
        │ :3738, Dispatch :2750, DispatchMesh :3145, ExecuteIndirect :3848.
        │ prepare/bind (:1373,:1475) bring the HOST list up to date:
        ▼
   pipeline/host.rs+make.rs   on first draw: victory-shader translates GFX10 to DXIL
        │                      (HostShader: dxil + root_cbvs/root_srvs + samplers +
        │                      user-data layout), then a D3D12 PSO (emit/host.rs 1469)
   descriptor/host.rs (5581)  console 32-byte descriptor words → host D3D12 views,
        │                      heap slot i mirrors title slot i
   shadow.rs 5904, watch.rs 4802, texture.rs 2297, tiles.rs 1587, memory.rs 1304,
   inplace.rs 2142, upload.rs 178   title memory ⇄ host copies (write watching,
        │                      detiling, arena for raw 40-bit address reads)
   host.rs 10777 (+host/ ~6k) device, queue, submit-and-wait, present, barriers
        ▼
   D3D12 (windows-rs, `list.list.DrawInstanced` etc., ~44 unsafe sites in draw.rs)
```

Shaders: `victory-shader` (30.7 k lines emit/, 3.6 k gfx10/, 11.8 k total other)
is **free of windows-rs except behind its optional `host` feature**
(`victory-shader/Cargo.toml:16,24`; only `emit/host.rs` and tests use it), so
GFX10 to DXIL SM 6.6 runs natively on Linux. `victory-formats` (5 k) has no
windows dependency. Translated shaders bind (emit/mod.rs:1-45): user data at
`b0`, descriptors by SM 6.6 `ResourceDescriptorHeap[i]` / `SamplerDescriptorHeap[i]`
at the title's descriptor index, immediate samplers as static samplers, root
CBV/SRV in `ROOT_CBV_SPACE`, vertex fetch as raw root-SRV loads, raw 40-bit
title-address loads through `SLOT_MEMORY`/`SLOT_FAULTS` (ray tracing builder).

### Seams for a Vulkan backend

| # | Seam | Receives | Reusable above it | Rewrite below |
|---|------|----------|-------------------|---------------|
| S1 | list/queue/device handlers (`list.rs` 2452, `thin.rs` 1683, `queue.rs` 1282, `descriptor.rs` 1862, `resource.rs` 4620) | Console-shaped calls, VAs, descriptor words | Only as a *call stream*; code is windows-rs/COM-object bound (`object.rs`, `This`) | n/a |
| S2 | `draw.rs` State setters (:960-1190) and draw/dispatch/indirect (:2750-3900) | **Decoded but console-shaped** draw state: title root params, handles, VAs, viewports, topology | The State struct and setters (~1.2 k lines of pure state) ported as a library after cutting `HostList`; `bind`/`tables` logic (~2.5 k) is the spec for what a backend must resolve | `list.list.*` calls, host pipeline/descriptor binding |
| S3 | Pipeline creation (`pipeline/host.rs` 1512, `make.rs` 944, `library.rs` 981, `known.rs` 480) | Title PSO desc + shader container bytes | Translation call (victory-shader) and the PSO state mapping (blend, raster, depth, topology) mostly as is | `emit/host.rs` D3D12 PSO creation (1469): replaced by dxil-spirv + vkCreate*Pipeline |
| S4 | `descriptor/host.rs` (5581) | Console image/buffer/sampler descriptor words | Field decoding (victory-formats) | The whole D3D12 view creation, replaced by Vulkan descriptor writes |
| S5 | Memory coherence (shadow, watch, memory, inplace, upload; ~14.5 k) | n/a | Deleted by the memory layer (title memory is GPU memory) | Texture detiling stays (tiled layouts are not sampleable), see §5 |
| S6 | `host.rs` + `host/` (~17 k) | device/queue/present/barriers | Policy knowledge only | New Vulkan device, sync, swapchain |

Estimate: of ~94 k lines in victory-gpu about 50 k are D3D12-coupled host
code that a Vulkan backend replaces; the reusable core is S2 state + S3
mapping (~4-5 k lines), plus all of victory-shader/formats unchanged.
**S2 is the right seam.** S1 is too console-shaped and Windows-bound to
reuse; S3/S4 sit below it and are where the Vulkan work is.

## 3. Routes compared

**A. VICREC02 console-level capture, replayed natively on Linux through a
new "decoder" (S2 state ported) + Vulkan backend.** Capture exists (rec5-v2,
7.8 GB).
- Effort: highest up front, but every step is incremental and runnable
  without the game. Reader ~300 lines (record.rs:600-900 is already one);
  S2 port + S4 rewrite are the bulk (~5-8 k new lines).
- Proves: memory layer at real scale (3.6 GB, 43 regions at fixed
  addresses), victory-shader natively on Linux, dxil-spirv on real
  title DXIL, Vulkan backend, descriptor model, ExecuteIndirect. Everything the
  new design contains except the live game's threading/lifetime.
- Does not prove: live-run behaviour (frame pacing, tdr/fault handling,
  streaming writes between frames, VICTORY_LATE_WAIT). It is a 3-present
  window, so only temporal state captured by `host.bin` is available.
- Risks: (1) rec5 is of unknown scene and depends on 51 unmerged commits
  (porting the reader means reading `capture/step1-probes`, not this branch);
  (2) a replay that needs the *call-handler semantics* (e.g. what
  `CreatePlacedSrv` word-writing means) means re-implementing descriptor.rs
  semantics, not just calling a trait; (3) MEMORY events must be applied in
  order against memory-layer BOs; 1.6 M of them, mostly small, fine.

**B. Replay a D3D12-boundary recording (VICFRAME) on our own Vulkan.**
- Needs a *new live Wine run* (no frame.bin exists), a Linux reader (~1 k lines)
  and a mini-vkd3d (root signatures, heaps, barriers, PSO descriptions).
- Proves dxil-spirv + Vulkan execution. Does **not** prove the memory layer
  (the capture holds 9 GB of host copies, not title memory) nor the console
  translation. It exercises a D3D12-shaped interface the new design deletes, so
  the code is thrown away. Rejected.

**C. Live game under Wine with a Vulkan backend.**
- The memory layer is Linux-native (dma-buf at fixed addresses); under Wine the
  address space is Wine-managed and would need a unix-side library and
  winevulkan cooperation. No deterministic repro; every iteration needs the GPU
  lock and a full title boot (~60 k pipelines). It is the end state, not the
  first milestone. Rejected as first.

**Recommendation: A**, staged so each step is independently verifiable and the
first two need no GPU at all. It is the only route that exercises the memory
layer, victory-shader and dxil-spirv together on real data that already exists.

## 4. Step list (route A)

0. **Reader + memory restore (no GPU).** Port the VICREC02 reader and the
   `regions.txt`/`memory.bin` format into a Linux crate (`greenfield/replay`).
   Restore memory.bin into the memory layer's BOs at the recorded addresses;
   check by hashing against the `SAME` hashes and MEMORY events. Proves the
   memory layer's address placement works for 43 regions / 62 GiB reservations.
   Expect the xmem 62 GiB range to be sparse: map only the regions listed.
1. **Shaders (no GPU).** Walk CREATE `CreatePipeline` (216) events; read the
   shader container bytes from the recorded memory; run victory-shader
   (built without the `host` feature) to get DXIL; feed dxil-spirv; run
   `spirv-val`. Report the pass rate over all ~thousands of shaders. This is
   the biggest technical unknown (see §6) and cheapest to learn: do it first,
   in parallel with step 0.
2. **Backend + one pass.** Implement the trait of §5 on ash/Vulkan 1.3; pick
   the first pass that is a plain graphics draw into a render target (the
   frame has 394+456 draws; choose one UI/full-screen draw by scanning for
   Draw calls following GraphicsTable); replay the calls up to it through the
   ported S2 State, write the target to PNG.
3. **Widen** pass by pass (compute dispatches, then ExecuteIndirect with the
   clamp from `indirect.rs`, then textures with detile, then Present). Compare
   with the live frame via `capture.rs` PNGs of the same frame number and
   with the live replay's `replay.png`.
4. **Frame done** = all 3 presents produce an image that matches the
   reference on the same GPU within a tolerance; one is the milestone.

## 5. Interface between decoder and backend

Sized to what S2 produces. All IDs are decoder-assigned handles; the backend
never sees console descriptor words, only decoded views. VAs are title VAs.

```rust
pub trait Backend {
    fn create_shader(&mut self, id: ShaderId, s: &TranslatedShader) -> Result<()>;
        // dxil + binding info from victory_shader::emit::HostShader
    fn create_pipeline(&mut self, id: PipelineId, d: &PipelineDesc) -> Result<()>;
    fn create_image(&mut self, id: ImageId, d: &ImageDesc) -> Result<()>;
    fn write_view(&mut self, heap: HeapId, slot: u32, v: &View);   // also samplers, copies
        // View = Buffer{va,size,stride,kind,format} | Image{id,range,format,swizzle} | Null

    fn begin_frame(&mut self, n: u64);
    fn begin_list(&mut self, list: ListId);
    fn end_list(&mut self, list: ListId);
    fn submit(&mut self, lists: &[ListId], wait: &[Sync], signal: &[Sync]);
    fn present(&mut self, image: ImageId, n: u64) -> Result<()>;

    fn set_pipeline(&mut self, p: PipelineId);
    fn set_heaps(&mut self, res: HeapId, samp: Option<HeapId>);
    fn set_root_constants(&mut self, stage: Stage, dword: u32, v: &[u32]); // user data
    fn set_root_table(&mut self, stage: Stage, param: u32, heap_offset: u32);
    fn set_root_view(&mut self, stage: Stage, param: u32, kind: RootKind, va: u64);
    fn set_vertex_buffers(&mut self, first: u32, v: &[VertexView]);   // VA,size,stride
    fn set_index_buffer(&mut self, v: Option<IndexView>);
    fn set_targets(&mut self, rt: &[TargetView], ds: Option<TargetView>);
    fn set_viewports(&mut self, v: &[Viewport]);
    fn set_scissors(&mut self, r: &[Rect]);
    fn set_topology(&mut self, t: Topology);
    fn set_blend_factor(&mut self, f: Option<[f32; 4]>);
    fn set_stencil_ref(&mut self, r: u32);
    fn set_depth_bounds(&mut self, min: f32, max: f32);

    fn draw(&mut self, a: DrawArgs);
    fn draw_indexed(&mut self, a: DrawIndexedArgs);
    fn dispatch(&mut self, x: u32, y: u32, z: u32);
    fn dispatch_mesh(&mut self, x: u32);
    fn execute_indirect(&mut self, sig: SignatureId, max: u32,
                        args: u64 /*VA*/, count: Option<u64 /*VA*/>);
    fn clear(&mut self, t: TargetView, c: ClearValue, rects: &[Rect]);
    fn copy_buffer(&mut self, dst_va: u64, src_va: u64, len: u64);
    fn copy_image(&mut self, dst: ImgLoc, src: ImgLoc, rect: Option<Box3>);
    fn resolve(&mut self, dst: ImageId, src: ImageId, fmt: Format);
    fn barrier(&mut self, b: &[Barrier]);       // decoder-visible states; backend maps to VkImageLayout
    fn write_value(&mut self, va: u64, v: u64, bits: u8);   // Write32/64
    fn wait_value(&mut self, va: u64, v: u64, cmp: Cmp);    // WaitValue
    fn query(&mut self, op: QueryOp);

    fn memory(&self) -> &dyn GpuMemory;
}

pub trait GpuMemory {
    fn resolve(&self, va: u64, len: u64) -> Option<(BoId, u64)>;
    /// Device address of a title VA (equal to it, see §6.1, ideally).
    fn device_address(&self, va: u64) -> Option<u64>;
    fn cpu_ptr(&self, va: u64) -> Option<*mut u8>;
}
```

The decoder-side crate (`greenfield/decode`) owns: the VICREC02 reader (a live
call shim later), the ported S2 State, descriptor-word decoding
(`victory-formats`), PSO mapping, texture layout decisions and barrier-state
tracking (`replay/states.rs`, host.rs 'twins'). The backend owns Vulkan
objects, descriptor heap mirroring, dxil-spirv and sync2. The trait is ~40
methods; draw.rs setters map almost 1:1 (14 `set_*`, 5 draw/dispatch kinds).

## 6. Risks

1. **GPU VA = title VA.** Translated shaders read raw 40-bit title addresses
   (memory.rs, `SLOT_MEMORY`) and root SRVs carry title VAs, so Vulkan device
   addresses should equal title VAs. Vulkan cannot choose them except with
   `bufferDeviceAddressCaptureReplay` (opaque capture address; RADV supports
   it). The memory-layer agent's call; `device_address()` keeps a translation
   table as the fallback.
2. **dxil-spirv on our DXIL**: SM 6.6 `ResourceDescriptorHeap[]` indexing,
   wave64, mesh shaders, raw VA loads. dxil-spirv expects vkd3d-proton's
   descriptor conventions. Step 1 measures it before any Vulkan code exists.
3. **Descriptor model (S4) is the biggest rewrite** (5.6 k lines). In replay it
   is easy (slot words precede the call in VICREC02); live it is not (139 of
   2.17 M slot reads changed before submission, docs/frame-capture.md). Do not
   design the live case in milestone 1.
4. **Console tiling.** Textures stay tiled in title memory; milestone 1 detiles
   on the CPU (`victory-formats`, as `texture.rs` does), the memory layer only
   removes buffer copies.
5. **Capture provenance.** The reader must be ported from `capture/step1-probes`.
   If it diverges, a fresh 3-frame capture needs a Proton run (out of scope now).
6. **GPU-driven frame** (12.6 k ExecuteIndirect, 15 k dispatches): first visible
   pixels may need many passes; diff per pass, not only per frame. Keep
   `indirect.rs`'s argument clamp as a Vulkan compute pass.
