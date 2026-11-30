# Known gaps and workarounds in the D3D12 path

## Current state (2026-11-27)

- Settled: buffer views that don't start on 4 or 16 bytes. The D3D12 path nulls them or reads
  zeros; the console reads the exact bytes, so vkback copies them to a home (acf148c1, in
  greenfield/main). This is the one place for that fact; older live-bridge.md entries that
  say otherwise are marked superseded.
- Open: indirect mesh dispatches dropped on both paths; dead pipeline workers from Proton's
  dxil-spirv stack overflow (details in shaders-dxil-spirv.md).

The D3D12 path (crates/victory-gpu with vkd3d-proton) is vkback's main reference, but not
ground truth (AGENTS.md rule 9). This file lists behaviour there that is a D3D12 limitation,
a workaround or a known gap, so vkback does not copy it blindly. One entry each: what the D3D12
path does (file:line), why, what the console does, what vkback does.

## Settled

- **Raw twins of buffer views that don't start on 16 bytes: the D3D12 path reads zeros there; the
  console reads the bytes from the exact address.** Settled 2026-11-27 (greenfield/geometry
  acf148c1).
  - *D3D12 path:* `buffer_srv`/`buffer_uav` (`descriptor/host.rs`) put the raw twin on a 16-byte
    boundary and try to move its descriptor by the remaining bytes (`move_raw`, which edits an AMD
    V# in place). That never works on vkd3d-proton's descriptors. d12a logs "raw twins of buffer
    views made per frame ...: N, of them M that do not begin on 16 bytes (M null)": M = 345-511
    every world frame, all of them null. Views not on 4 bytes that miss an element of their host
    copy are nulled anyway (`view_home` → `shadow::exact`, which refuses `address % 4 != 0`,
    `shadow.rs:5888`). A typed R16 view at 2 mod 4 keeps its typed view, but loses its raw twin.
  - *Console:* a buffer descriptor's base is a byte address (RDNA V# `base_address`, 48 bits). The
    world's mesh shaders (f607be37) do a 16-bit load at byte 4k from a view at 0x...d2. The
    translator lowers that to a dword load at index k through the raw twin (slot | 2^21) and keeps
    the low 16 bits (SPIR-V of f607be37: `OpBitwiseAnd %uint_65535`), so it needs the twin's base
    to be the exact byte.
  - *vkback:* each such view gets a copy ("home") of its bytes from the exact address. The copy is
    made before every op that reads the slot, and the slot's descriptors and raw twin point at it
    (`vkback/src/exact.rs`). An unordered view's home is written back byte-wise where it changed.
    Mesh b7a81f5b got real positions with the copies (vk25), against index 0 everywhere without
    them.
  - Wrong earlier: the commit messages of 165ba67b, 4d1684e0 and 42404287 call the copies "as
    victory-gpu's `shadow::exact`". The D3D12 path doesn't copy views that start off 4 bytes; it
    nulls them. The copies are right because the console reads those bytes, not because the
    reference does.

## Open questions

- **Indirect mesh dispatches (DispatchMeshX indirect)** are dropped on both paths
  (`victory-gpu list.rs:1928`, vkback lib.rs). This is a gap, not console behaviour.
- **Dead pipeline workers:** a stack overflow in vkd3d-proton's dxil-spirv (Proton 3.2,
  114e664e) kills a `victory-pipelines` worker. `catch_unwind` can't catch it, and the
  pipeline stays "being made" forever (`pipeline/make.rs:82-93`).


## Compute wave size: vkd3d-proton's heuristic vs the console (maintainer, 2026-11-28)
vkd3d-proton (vkd3d-shader dxil.c:1713-1765 `promote_wave_size_heuristics`) gives 32 lanes to
shaders without a `[WaveSize]` whose groups have <=32 threads and use subgroup operations. That is
a PC guess; the console decides per shader, and our DXIL carries it: `[WaveSize(32)]` where the
console ran 32 lanes, none for its 64-lane programs. Copied in 84ccf3e7, it put 166 console 64-lane
programs on 32-lane waves: prison interior near-black (maintainer bisect3). Upstream trustno1 64d4931b
patched the translator for that case instead. vkback: 64 by default (3feb65cf); the console-accurate
choice is 32 only for a declared `[WaveSize(32)]`, 64 otherwise, no heuristic.
