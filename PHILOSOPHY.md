# Philosophy

Why VKtory's rules ([docs/AGENTS.md](docs/AGENTS.md)) are what they are. When a rule doesn't cover a case, these
principles decide it.

## The console is the reference

The goal is to run the title the way the console runs it: same results, same timing model, same picture. When we
have to choose, the question is never "what looks good?" or "what makes the symptom go away?", but "what does the
console do?". A change names the console behaviour it reproduces.

## Correct beats good-looking

A technically correct fix stays, even if it makes something look or play worse for now. Correct code that shows a
flicker is better than wrong code that happens to look right: the flicker points at the next real bug, while the
accidental fix hides it and breaks somewhere else later. Workarounds, hacks and special cases that only hide a
symptom are not merged.

That includes the comfortable shortcuts: no lower render resolution to gain speed, no replacement shaders for the
title's own (only as a last resort, with a numerically identical result), no skipping work the console does.

## Fail loudly

A silent fallback is a hidden bug. Every clamp, default, zero, skip or "treat it as done" applied to title data is
either documented console behaviour or a counted, logged error. A crash or a loud error that tells you where to
look beats a quietly wrong picture.

## Measure, don't guess

No cause is named without a measurement, and no performance claim without numbers: frame times, per-thread CPU
time, GPU time, interleaved runs of both builds. Single runs vary a lot. A theory is labelled a guess until it is
measured. A change that measures no gain is kept or dropped on purpose, not by default.

## Fix the cause, and the whole class

A bug is fixed where it starts, not where it shows. And it is fixed as a class: define the class from its source of
truth (for hardware behaviour, the ISA), find every member, cover or exclude each with a test. Don't add a guard or
a check layer around a problem that can be made impossible instead; a crutch for a crutch is worse than either.

## Cleaner over more

The cleaner design wins, even when old code has to go: legacy modes, fallback paths, duplicate implementations,
paths for systems we don't target, toggles whose question has been answered. One way to do a thing. Fixes from other
forks or upstream are hints: we understand them and re-implement them in our own structure instead of keeping code
shaped for cheap ports.

## One target system, optimised to the end

VKtory targets one system: Linux, AMD RDNA4 with RADV. That focus is what lets us use everything this hardware and
driver offer. Work for other GPUs or operating systems is welcome only when it doesn't limit optimising for the
target and doesn't make the code worse.

## Performance is correctness

The console runs the title at 30 fps; a frame that takes 200 ms is a bug like a wrong pixel. Performance work
follows the same rules as correctness work: measured, aimed at the slowest frame first, never paid for with
parity. Our own instrumentation stays off the game's critical threads, so measuring never changes what is measured.

## Write it down

Every finding, including the ruled-out ones, goes into the learnings, so nobody has to find it twice. Every bug that
slipped through becomes a rule or a test.
