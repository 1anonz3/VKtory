# jar: the glowing glass speckles (boat-intro jar, boat bottle, café gumball globe), 2026-11-29

Branch greenfield/jar (worktree VIctory-gf-jar, off greenfield/shore-jar c20b90789, main f258a8dc3 merged).
Runs, tools and kept evidence: <scratch>/jar/. Before: shore-jar.md (one draw makes them,
dual-source fix c3cffcdde).

## Current state

- **Cause found and fixed (f8a153045, victory-shader lower.rs `wqm_kill_branch`).** *Solid.* The glass pixel
  shaders (jar b37565055f2f7d3b, bottle 5277115a95efdb8d, the same code) start with a dithered discard: a threshold
  per pixel parity (2x2) from a cbuffer, and AMD's discard pattern at 4 places:
  `v_cmpx` / `s_and_saveexec` ; `s_andn2 live, live, exec` ; `s_cbranch_scc0 <exp null done; s_endpgm>` ;
  `s_wqm tmp, live` ; `s_and exec, saved, tmp`. On the console the wave ends only when NO lane is live; otherwise
  every lane goes on with EXEC = WQM(live), so a killed lane whose quad has a live lane stays in EXEC as a helper
  and computes everything after. Later the shader averages over its 2x2 quad (DPP `quad_perm [1,0,3,2]` and
  `[2,3,0,1]` with `bound_ctrl:1 fi:1`: sum(w*x) over the quad, then 1/sum(w)), which reads those helpers.
  Structurisation took the SCC of `s_andn2` as the lane's own bit, so every killed lane left the program at the
  branch (SPIR-V: branch to the end, demote, return); the live lane's `OpGroupNonUniformQuadSwap` then read a lane
  that had left: RADV's leftover registers (measured: the same 0x4588dbde = 4379 in several quads, and 0x81, an
  integer). 4379 / 0.012 = 7e5, squared 5e11, then 8.8e15 in source 0 (and NaN): the speckles, which bloom and
  DOF spread into discs. Dithered glass has killed lanes in every quad, so the speckles sit everywhere on the glass
  where the candies/label make the average's weights small.
- **The fix:** a pixel program's branch into its "no lane is live" ending (`kill_ending`: only EXEC moves and the
  null done export) is taken by a lane only when no lane of its host quad stays live (QuadReadAcross X/Y/Diagonal,
  helpers included). A killed lane of a quad with a live lane is demoted there (`dx.op.discard` ->
  `OpDemoteToHelperInvocation`: no side effects, still in quad operations) and runs on, like the console's helper.
  Its live-mask bit stays clear, so exact-mode sections (EXEC = live: stores, the export) keep it off, as on the
  console.
- **Measured after the fix** (bin4, the maintainer's bottle frame vplay-1129-135818, same spot as vplay-1129-134225):
  largest source 0 of 5277115a95ef 73.1 (was 8.8e15/NaN); the bottle's two glass draws write max 73 into the HDR
  target with nan/inf 0 (was 65504/NaN); all 52k quad-swap results at 497 texels finite. Screenshot: a clear
  plastic bottle with its label, no sparkle. Boat intro (j4, shots 40-100 s in the social worker's office): no red
  bloom discs anywhere (before: d1 shot-12). Shots: <scratch>/jar/shots/{bottle-ba,jar-ba,j4-sheet}.png.
- **Class:** 521 of the 4040 recorded shaders change with the fix (all pixel shaders: every one with this
  discard pattern), by comparing the shader-store databases of the two translators
  (<scratch>/jar/changed-shaders.txt).
- The jar's b37565055f2f also drew NaN in the bottle frame on the deck (largest source 0 NaN at 1281,1369, bin3):
  same mechanism, gameplay too.

## Reference and forks (rule 9, 30)

- **upstream 77053a0c5** (Marvis 11-24, structure.rs `kills`/`Structured::discards`): the same mechanism, built
  differently: no lane takes the ending and the killed lane stays IN the live mask (discarded at the kill point),
  so it also runs the exact-mode sections the console keeps it out of; it needs a `killing()` fallback for programs
  whose killed lanes then read values no live lane does. Not ported on purpose: here the live mask stays the
  console's and no fallback is needed; quads with no live lane leave like the console's empty-wave exit leaves
  them inactive.
- **trustno1 c4cc5453d** ("a quad read in divergent flow takes its own value where the lane it reads is not
  running"): treats the symptom; the console reads the helper's computed value. Not ported. Its revert history
  (4c1642207 / 31a46c486) says host quad ops are undefined for the whole quad in divergent code.
- upstream b51011aa6 (DPP16/DPP8/ds_swizzle inactive-lane rules, bound_ctrl/fi) is a separate question (fi:1
  reads of lanes EXEC has off but that exist); not needed for this cause, not looked into.
- VIctory-NVIDIA 1e9dcf6a0 (mirror ambient) and the "too bright lighting" hypothesis: not the cause.

## Ruled out (with the dump)

Lighting input too bright, an empty texture making roughness 0, the PerVertex barycentric attributes, an
un-premultiply: the exploding chain is the quad average's neighbour value, nothing else (valdump --trace).

## Tools (catalogued in docs/tools.md)

- **VKB_VALDUMP** (vkback valdump.rs) + greenfield/tools/valdump.py: every value of one pixel shader at 32x32
  texels in one probe frame; re-arms at the frame's largest-output texel. valdump-play.sh: the maintainer aims (F9).
- **isa-disasm** (greenfield/tools/isa-disasm): the console ISA of a container (`--words` for test programs).
- <scratch>/jar/xl/xl.sh: translate + dxil-probe + spirv-dis for old and new translate-dir side by side.

## Findings on the way

- The aimed square must be on the draw: bloom-disc centres in the presented picture were not on the glass draw
  (d1); the valdump re-arm at the largest-output texel fixes the aiming (after 26ae0d2fe: pixprobe deleted the
  re-armed request).
- In the bottle frame's dump, some float composite extracts read 1e14-1e21 (raw data read as float, not
  output-relevant); not looked into.
- The maintainer's hoodie/hair "violet" (bprobe-1129-140434) matches a PS5 Pro screenshot: correct, not a bug.

## Open

- Picture gates for the fix: see the merge check (<scratch>/coord/merge-checks/jar.md).
- The café gumball globe was not reached by a run (no automated start); same class, expected fixed.
- VKB_VALDUMP stays as a catalogued debug tool (rule 33); its removal condition is in valdump.rs.
