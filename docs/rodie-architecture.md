# Rodie: porting the title's platform layer instead of emulating it

`rodie` branches from `zmeurica` (30 November 2026). `zmeurica` keeps making
the emulation faster; `rodie` replaces, one subsystem at a time, the title's
own calls into the console's platform with PC implementations written here,
so that the layer stops guessing what the title did and the title asks for
what it needs. Every change still ships off by default until it is measured
and the pictures are checked, and this repository still holds no game code
or data: only our replacements and the addresses they are patched in at.

## The target

```
DEVELOPMENT (understand and replace)
  title executable -> reverse engineering (functions, data layouts, callers)
  -> the platform contracts it relies on (memory ownership, bindings,
     synchronization) -> PC replacements, verified against the original

RUNTIME (on the PC)
  loader (image mapping, imports, relocations, TLS)
  -> the title's gameplay code, unchanged
  -> its platform functions, replaced, calling our PC layer:
       platform services (input, audio, storage, saves, timing)
       CPU execution (threads, jobs, atomics, synchronization)
       MEMORY API (RAM and VRAM, placement, residency, uploads, readbacks)
       GPU API (resources, pipelines, draw, compute, ray tracing, submission)
       shader and asset adaptation (shaders, texture layouts, GPU data)
       shared coordination (ownership, barriers, fences)
       presentation (swapchain, display modes, frame pacing)
  -> Windows APIs and Direct3D 12 -> CPU + RAM, GPU + VRAM

VALIDATION all along: isolated contracts -> graphics tests -> live title
```

## Where this tree stands against it

| Box | In this tree today | What porting changes |
|---|---|---|
| Loader | `victory-loader`: mapping, imports, relocations, TLS | nothing |
| Gameplay code | the original executable, run natively | nothing |
| Replaced platform functions | a few: `victory-game` patches, renderer ports 1, 2 and 5 | most of the work |
| Platform services | `victory-hle` emulates the Xbox APIs | not a cost today; later |
| CPU execution | `victory-hle` threads and waits | works; later |
| **Memory API** | `xmem`, `shadow`, `watch`, `inplace`: the title writes memory as on the console and the layer finds afterwards what changed (write watch, page guards, hashes) and copies it to the card | **the first target** |
| GPU API | `victory-gpu` translates the console's command lists to D3D12 | stays; fed by the memory API |
| Shaders and assets | `victory-shader` (~25,700 shaders translated) | stays |
| Shared coordination | queues, flights, the relay, fences told to the title | follows the memory API |
| Presentation | swap chain, pacing | stays |
| Validation | unit tests, controlled in-game A/B (two places held still 60 s) | the same, per port |

## Why the memory API first

Measured on 30 November (RX 9070 XT, Ryzen 7 5800XT, ray tracing on, ~8,500
draws a frame): the thread that prepares submissions works ~70-80 ms of a
frame, and more than half of it exists only because the console's CPU and
GPU share one memory and the PC's do not:

- asking Windows which pages the title wrote: 12-28 ms;
- refreshing the card's copies of title buffers: ~24-26 ms;
- re-reading and hashing textures the title may have changed: 14-41 ms on
  all threads, 6-13 ms of each frame's critical path;
- the page guards' lock: up to ~25 ms waited across threads.

The card is busy ~45 % of the time. If the title allocated the memory it
gives the GPU from our memory API (card memory, or memory the card reads in
place, with the CPU's writes going there directly), none of the guessing
above would be needed for it.

## The first ports, in order of measured cost

1. **Dynamic GPU buffers** (constants, vertices, the per-frame rings): find
   the title's allocator(s) for GPU-visible memory and give them memory
   placed for the card. Port 1 already does this for the 185 MB 32-bit
   graphics heap (`XMemVirtualAlloc` at image +0x1e86440); the rest of the
   title buffers still go through copies.
   Risk known from level 3 in place: rings rewritten by the title before the
   card ran the frame (glass artefacts) — the port must also make the fences
   the title waits on follow the card's real completion for that memory.
2. **Texture uploads**: find where the title streams texture data into GPU
   memory and upload it there and then, instead of re-reading and hashing it.
3. **Descriptor writes**: port 2 already patches the title's descriptor
   stores; extend it to every writer so the fallback scan goes.
4. Then synchronization (fences, events) and presentation, where they cost.

Each port: a switch (`VICTORY_RODIE_<NAME>`, off), unit tests of the
contract, a controlled A/B in game, pictures compared, then on by default.

## What is needed from reverse engineering

For each port: the function(s) at their image offsets for build
`b99f876b…` (`victory-game` `KNOWN_BUILDS`), their arguments and results,
who calls them and what the callers do with the memory afterwards. Notes go
under `docs/rodie/` per subsystem; no disassembly or game data is committed.

## Replacing a title function (the mechanism, 1 December)

`victory_loader::hooks` replaces a function of the title's with ours at run time, once the
image is mapped and before its threads start: the function's first bytes are checked
against what the port expects (another build, or any byte changed, refuses it), moved to a
trampoline that still runs the title's own version, and replaced by an absolute jump to
our implementation. Tests run it on real machine code (`cargo test -p victory-loader
--lib hooks`).

To add a port, in `apps/victory/src/rodie.rs`:

1. From IDA: the function's offset in build `b99f876b…` and its first bytes — whole
   instructions, at least 14 bytes, none addressed relative to the instruction pointer,
   none a jump target from inside the function.
2. Our implementation: an `extern "system"` function with the same arguments and result
   (in `victory-hle` or `victory-gpu`, where the PC layer lives).
3. A static `AtomicUsize` for the original (the trampoline), to call the title's own
   function where ours does not take over.
4. A line in `ports()`, behind its switch `VICTORY_RODIE_<NAME>=1`.

Then a controlled A/B in game (two places held still 60 s, ray tracing on), pictures
compared, and only then on by default.
