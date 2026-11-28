# VIctory fork

**As of 27 November 2026 this repository is based on
[VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA) by
[trustno1-coder](https://github.com/trustno1-coder).** Its tree at commit
`959dcaf` replaces this fork's own line of work.

**Why.** On the PC this fork was developed on (GeForce RTX 4070, 32 GB of
RAM), VIctory-NVIDIA runs the title clearly better. In a 25-minute play
session at 2560x1440 it averaged about 17 frames a second in the open world
and took about half the frame time of this fork's last code in the busiest
scenes, which averaged about 10 frames a second at a lower render size. The
two sessions did not cover the same scenes, so these are not a controlled
comparison; the gap was large enough to settle the choice. This fork
therefore stops its own line and builds on VIctory-NVIDIA from now on.

**Credit.** Everything below this section, and the code in this repository,
is the work of trustno1-coder and the contributors to VIctory-NVIDIA (see that
repository's history and the Credits section further down), built on
[VIctory](https://github.com/Marvisak/VIctory) by Marvisak and its
contributors. Thank you.

**What differs here from VIctory-NVIDIA.**

- *Wording.* This repository does not name the title, so a handful of comments
  and launcher texts say "the title", one launcher script is named
  `scripts/play-framegen.ps1`, and its two optional environment names start
  with `TITLE_`.
- *Ray-tracing fixes* (in `crates/victory-gpu/src/pipeline/make.rs` and
  `memory.rs`). They only act while the title's ray tracing runs:
  - The per-material ray-tracing resolve programs are no longer waited for
    while the driver builds them, and they queue in a line of their own behind
    the pipelines that draws ask for. Before, a session with ray tracing on
    ran at about 280 ms a frame for as long as any of them was being built.
  - Memory pages made for the ray programs are no longer limited for the
    whole run (2,048 pages in VIctory-NVIDIA: they ran out within a minute
    and the ray programs read zeros from then on). They are now a budget of
    512 MB held at a time; at the budget the oldest page is given back, and a
    page that is still read is made again in the next frame. The log line
    `title memory by address: ... from faults ...` shows pages held, given
    back and wanted again.
  - A log line names the pipeline whenever a frame waited 50 ms or more for
    one.
- *The water's light on 32-lane cards.* Three changes in the shader
  translator (`crates/victory-shader/src/emit`), and the water's tiled volume
  light is switched on (`VICTORY_WATER_LIGHT=1` in the launcher's settings):
  - From VIctory-NVIDIA's newer commit `854f57f` (trustno1-coder; a port of
    Vice-Tay `c125c0c`), with its test: console lanes in groups of several
    host waves take their threads from a group counter. On NVIDIA cards some
    threads of a group ran twice and others never, which left block-shaped
    holes in the water's transmission pass.
  - A skip around a loop on a scalar test is kept for the wave to take, and a
    group's shared memory starts as the program's first store leaves it.
  - `water_shading:CS_TransmissionVolumetrics_VolumePortalsOnly` takes the
    wave-wide form (it did not translate before).
  - The water light's tile lists take a slot a lane
    (`emit/water_tile_slots.rs`, `VICTORY_WATER_TILE_SLOTS=0`: as before).
    Run as two host waves, the program that lists the water tiles to light
    let the second wave's tiles overwrite slots of the first; those tiles got
    no light and the sea had dark patches around boats, piers and lamp posts.
    The idea is xss3009's "Fix transmission tile allocation on wave32 hosts"
    (seen in the SmXme fork of VIctory-NVIDIA), written again for this tree.
    With it the open water has its colour, its light and no dark patches on
    a GeForce RTX 4070.
- *The card stays under its memory budget* (`crates/victory-gpu`: `pool.rs`,
  `resource.rs`, `shadow.rs`). Textures live in 64 MB blocks that only go
  back to the card when wholly empty, and the gate that admits new textures
  weighed the card's use minus the free part of those blocks: in long
  sessions the card went 0.8 to 1.0 GB over its budget and frames went from
  about 90 ms to about 160 ms with stalls of a second. Now a new block is
  made only if the card's real use, the block and the render targets still
  to come stay under the texture line; the sweep keeps some room free inside
  the blocks; the ray programs' arenas leave the render targets' room too. A
  texture with no room waits and shows its older view. A line
  `texture blocks: ...` says how full the blocks are and how many were not
  made. Nothing is moved or given back (`VICTORY_POOL_GATE=0`: as before).
- *Ray walkers* (`emit/lower.rs`, `emit/intersect.rs`): a load by address of a
  page that an earlier load of the same turn looked up goes through that
  look's view, and the second half of a 128-byte node through the first
  half's. A triangle step does one directory look instead of two, entering an
  instance one instead of nine. `VICTORY_MEMORY_NEAR=0` gives the old code.
- *Dynamic descriptor slots* (`crates/victory-gpu`): a list's translation
  pauses while slots are short (`VICTORY_THIN_GATE`), so draws no longer go
  without in busy scenes; one copy of a table for every length a list reads
  it to; slots go back at the start of a landing; a counter line says how
  many a frame takes and who holds them.
- *Instruments* (diagnostics builds): the card's time of draws by what was
  recorded with them and by whether they read a copy in the PC's memory, a
  census of windows of title memory, and F9 to save one frame with every
  texture its passes wrote.
- *A stall at one lock* (`crates/victory-gpu/src/host.rs`, `wait_for_slots`).
  A draw that finds no free dynamic descriptor slot used to settle everything
  in flight while holding the submission lock; the submitting thread stood at
  that lock about 13 ms a frame in busy scenes, and about 48 ms with ray
  tracing on. With `VICTORY_DYNAMIC_WAIT=1` the draw waits only for the next
  landing and does not hold the lock. It is **on** by default
  (`play --set VICTORY_DYNAMIC_WAIT=0` turns it off); the log line
  `dynamic descriptor slots: ...` shows what it did.

**Ray tracing is on by default.** Since 27 November 2026 the launcher
(`victory play`) starts the title with its own ray tracing running
(`VICTORY_BVH_BUILDER=1` in the launcher's settings), with the fixes above.
VIctory-NVIDIA has it off by default. To play without it, start with
`play --set VICTORY_BVH_BUILDER=0`: the light estimate takes its place again
and the frame rate is higher. The `raytracing` branch is the same code as
`main`.

Ray tracing is work in progress. Measured on a GeForce RTX 4070 with the
scene at 1920x1080, in one play session with the memory gate: about 12.6
frames a second at 5,000 to 7,000 draws a frame and about 10 at 7,000 to
12,000, with the card 1.3 GB under its budget throughout. The card's time is
the limit: about 30 ms a frame go to five ray-walking programs, about 40 ms
to ordinary drawing, and the water's light costs more again in sea views.
The first visit to a place is slower while the driver builds that place's
ray-tracing programs; they are saved for the next start. Known to be wrong
still: some vehicles' paint comes out a flat lime green, and while
travelling fast the ray programs' pages can lag behind.

**Status, 27 November 2026, night.** By default the frame rate is where the
session above left it (about 10 to 12.6 frames a second with ray tracing
on). The new hardware guide (below, off unless switched on) ran on a card
for the first time; it still leaves objects out of the rays' scene, so its
frame rate is not counted as a gain.
What the day's work found and what is in hand:

- *Slow first minutes after a start: fixed* (`crates/victory-gpu/src/pipeline/sampler_order.rs`,
  `VICTORY_SAMPLER_ORDER=0`: as before). Since the afternoon every start had
  the driver compiling several hundred compute pipelines again, about 8
  minutes in which the world ran at 2 to 9 frames a second. The driver gives
  each static sampler a place in a table in the order root signatures are
  first made, a compiled pipeline carries the places, and the order differed
  from start to start, so the driver's cache on disk did not answer. Now
  every static sampler a pipeline has had is listed in a file beside the
  pipeline library and made in that order before the first root signature
  that holds one. Measured on a GeForce RTX 4070: compute pipelines that took
  over a second, 406 in a start before, 211 in the one start that compiled
  them in the kept order, 0 of 1,314 in the next; all pipelines made 34
  seconds after that start. VIctory-NVIDIA's commit `64d4931` describes the
  same cause, measured on another card (`pipeline/samplers.rs` there).
- *The card's ray-tracing hardware: first session on a card* (`VICTORY_RAY_GUIDE`, off unless set;
  `crates/victory-gpu/src/guide.rs`, `guide/core.rs`, `crates/victory-shader/src/rays.rs`). The title's
  ray walkers are loops over its own structures. With the guide the layer builds the host's own
  ray-tracing structures from the title's (bottom levels decoded from title memory into a pool, a top
  level before each walk), the card's hardware finds the candidates, and the title's own triangle
  test still decides. Start with `play --set VICTORY_RAY_GUIDE=3 --set VICTORY_MEMORY_TARGETS_MB=2688`
  (the translator's sources changed, so shaders translate once more).
  **It is not right yet and its frame rate is not a gain yet.** In its first session on a GeForce RTX
  4070 it read 12.3 to 13.2 frames a second at 7,600 to 8,300 draws a frame (75 to 81 ms), against
  10.3 (97 ms) at 7,000 to 9,000 draws in the session above, BUT about 590 of some 2,000 instances a
  frame were left out of the host's top level, so rays missed those objects: their ray-traced light
  and shadows were gone on screen, and rays that find less cost less. The number says nothing until
  the picture is whole. The cause in hand: the check that a decoded structure is sound turned down
  most bottom levels (3,598 of 4,007 in that session), and an instance of a turned-down one is left
  out. Every static structure of the title turned out to be stored scaled and moved in a space of
  its own, which the decoder brings back; the check's tolerance for that is the next thing to fix.
  Leave the switch off to play.
  One fault found on the way: the guided node test kept a word a thread in the group's shared memory
  and nothing stored it before the first load. The software adapter zeroes that memory and every test
  passed; on the card the first walking dispatch never came back (device hung). The program now
  stores it where it starts.
- *Lime-green vehicles.* Read in the title's paint programs: the green is a
  data value (a decal layer's paint colour picked through a mask texture),
  not a lighting fault. Which input is wrong on the PC is not known yet; a
  test that runs the title's program and its translation side by side on the
  same inputs is being written.
- Every change is now tried alone, one a session, against the session above
  at equal draw counts, and published with the measured result.

**This fork's earlier work** (up to commit `9a9091d1`) stays in this
repository's history, with its own credits in the README of that commit.

---

# VIctory on NVIDIA

> **Reporting a problem?** Please attach **both** logs from the run that went
> wrong. Without them we can only guess. Paste `%LOCALAPPDATA%` into the address
> bar of File Explorer to get there.
>
> 1. **The play log**, in `%LOCALAPPDATA%\victory\logs\`: the newest
>    `victory-nvidia-play-<date>-<time>-<number>.log` (from `victory.exe`) or
>    `victory-nvidia-<date>-<time>.log` (from the script launcher). The window
>    shows its path at the start, on the line `Log: ...`.
> 2. **The crash log**: `%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log`, and,
>    if there is one from that run, the newest `victory-<date>-<time>-<number>.crash.log`
>    in `%LOCALAPPDATA%\VIctory\data\7952987A\temp\`.
>
> Also say which GPU, Windows version (10 or 11) and release you used.
>
> **Labels.** Please label your issue or pull request so it reaches the right
> list. If GitHub doesn't let you set labels, put the label in your title instead,
> for example `[crash] Stops after the first cutscene`: a bot turns the
> tags into labels and takes them out of the title.
>
> - **What it is:** `bug`, `crash`, `performance`, `enhancement`, `question`,
>   `documentation` or `report` (a test report or results, nothing to fix).
> - **Where it shows:** `rendering`, `lighting`, `shaders`, `dlss`,
>   `frame-generation`, `memory`, `startup`, `audio`, `input` or `cutscene`.
> - **Your setup:** `NVIDIA`, `AMD` or `INTEL`, plus `RAYTRACING` if ray tracing
>   was on, `series-s` for the Series S profile and `linux-proton` on Linux.
>
> **Opening a pull request?** Label it with what it does: `pr-fix`,
> `pr-feature`, `pr-performance`, `pr-diagnostics`, `pr-refactor`, `pr-docs` or
> `pr-tests`. Add the area labels above too, and link the issue it fixes
> (`Fixes #123`). Say how you tested it: your GPU, and what you saw before and
> after.
>
> **Before you start on a fix,** search the open pull requests (and #1138) for
> the issue number and the files you plan to change, and comment `/claim` on the
> issue so others know you're on it. Opening a draft pull request early works too.

## Frame generation: what your card supports

| Your card | Frame generation | Limits |
| --- | --- | --- |
| GeForce RTX 40 and RTX 50 | **DLSS frame generation** | 2x on RTX 40; more than 2x (up to 6x) needs an RTX 50 |
| GeForce RTX 20 and RTX 30 | **AMD FSR 3 frame generation**, or **DLSS multi frame generation (MFG) through the [MFG Unlocker](https://github.com/dashdogy/MFG-Unlocker) mod** (F1, MFG UNLOCKER; see [below](#mfg-unlocker)) | FSR 3: **2x at most**. MFG Unlocker: a third-party mod, not made or supported by NVIDIA or by this fork; NVIDIA itself offers DLSS frame generation only on RTX 40 and later. DLSS upscaling works on these cards either way, so the Series X profile is fine |
| Other cards (no DLSS) | **AMD FSR 3 frame generation** | **2x at most, Series S profile only** (F1 menu, CONSOLE): without DLSS the game's own upscaler, which FSR 3 needs, only takes the Series S sizes. Not tested here |

- **At every start the game tells you** which one your card runs, and why
  not if it can't, at the top of the picture for the first 30 seconds (and
  in the console window).
- **F1 menu, FRAME GEN TYPE**: AUTO (DLSS where the card has it, else FSR 3),
  DLSS, or FSR 3 (also on an RTX 40/50, if you prefer it). FRAME GENERATION
  switches it off or on.
- FSR 3 needs AMD's FidelityFX DLLs (`amd_fidelityfx_loader_dx12.dll` and
  `amd_fidelityfx_framegeneration_dx12.dll`, about 30 MB). They are AMD's and
  not part of this program. On a card without DLSS frame generation (or with
  FSR 3 chosen in F1) the first start of `victory.exe` asks once whether to
  download them from AMD's own GitHub (the FidelityFX SDK);
  `victory.exe get-fsr` does it later, and `Get-AMD-FSR.cmd` does it for the
  script launcher. Each file is checked against the copy this fork was tested
  with, and only loaded with AMD's valid signature. A `fidelityfx` folder next
  to `victory.exe`, or `VICTORY_FIDELITYFX_DIR`, works too.

## Quick start: how to run it

**The easy way: one file, nothing to build**

1. Download `victory.exe` from the
   [latest release](https://github.com/trustno1-coder/VIctory-NVIDIA/releases/latest).
2. Put it into the folder of **your own dump** of the title's Xbox Series
   build v1.0.2.1, next to `game_scarlett_master.exe`.
3. Double-click it. Windows may say the publisher is unknown (the file is not
   signed): "More info", then "Run anyway".

The supported Xbox Series build shows the stock Victory keyboard prompts by
default. Animated hold prompts retain their original icons.
Use `--set VICTORY_PROMPTS=gamepad` with `victory play` to show Xbox prompts.
The optional custom mouse-and-keyboard profile continues to use gamepad prompts.

- The first start asks once whether to download NVIDIA's DLSS and frame
  generation files (about 70 MB) from NVIDIA's own GitHub. They are NVIDIA's
  and are not part of this program; say no and the game still runs, with its
  own upscaling and no frame generation.
- Settings, saves, caches, logs and NVIDIA's and AMD's files are kept under
  `%LOCALAPPDATA%\victory`. The one exception is on Windows 10. Its own Direct3D 12
  stops at shader model 6.5, and the game's translated shaders need 6.6. Without
  6.6 the game shows a black screen and closes within seconds. So the first start
  there offers to fetch Microsoft's newer Direct3D 12 runtime (the D3D12 Agility
  SDK, `D3D12Core.dll`, about 22 MB from nuget.org). It goes into a `D3D12`
  folder beside `victory.exe`. `victory.exe get-d3d12` does the same by hand.
  The file is checked against Microsoft's signature and the tested SHA-256.
  Windows 11 keeps using its own runtime. A `D3D12` folder that is already
  there, for example from a repack or another guide (1.618, 1.620), is used
  at the version of its `D3D12Core.dll`. Before v2026.11.27.6 that version
  had to be 1.614, or Windows refused Direct3D 12 with `0x887E0003` (the
  fix in .4 and .5 did not take effect).
- C: drive full? Set `VICTORY_HOME` to another folder, once, in a command
  prompt: `setx VICTORY_HOME D:\victory`. Then start victory.exe from a new
  window. Settings, saves, caches, logs and the downloads all go there
  instead of `%LOCALAPPDATA%\victory`. To keep what you have, move that
  folder's contents there first.
- You need Windows 10 or 11, 32 GB of RAM or more, an SSD and an NVIDIA
  GeForce RTX card with a recent driver. This repository and its releases
  contain no game files.
- **The first start of each new version restarts by itself once.** A new
  `victory.exe` runs at about 14 fps on its first start, and normally from then
  on. So the first start plays about 20 seconds, says so at the top of the
  picture, and starts the game again. It doesn't happen again for that version
  (a mark is kept in `%LOCALAPPDATA%\victory\warmed`).
- <a id="mfg-unlocker"></a>**RTX 20 and 30 cards: DLSS multi frame generation
  (MFG) works through the [MFG Unlocker](https://github.com/dashdogy/MFG-Unlocker)
  mod.** The fork supports loading it, but the mod is someone else's: it is not
  made or supported by NVIDIA (whose DLSS frame generation is for RTX 40 and
  later) or by this fork, and we have not tested it on an RTX 20 or 30
  ourselves. It is an option, off by default: **F1, MFG UNLOCKER, ON**, then
  restart. On, the next start
  downloads it by itself from the mod's own GitHub release (v1.7.2, about 5 MB,
  checked against the SHA-256 its author published) into
  `%LOCALAPPDATA%\victory\mfg-unlocker`, and every start loads it. Nothing is
  renamed or copied. On an RTX 20 or 30 the first start also asks once (No unless
  you type y). `victory.exe get-mfg` downloads it by hand. The mod writes its own
  `RTXMFG-...` logs and settings beside `victory.exe`, and Backspace opens its
  menu. The start's notice says "UNLOCKED BY A MOD" and the log says it was
  loaded. If the game crashes or frame generation fails, turn it off in F1 (or
  add `VICTORY_MFG_UNLOCKER=` to `%LOCALAPPDATA%\victory\victory-settings.txt`).
  FSR 3 frame generation (2x) is the fully supported way on those cards. A
  `winmm.dll` copy of the mod beside `victory.exe` still works too.

**In the game**

- **F1** brings up the settings menu (arrow keys pick and change, Enter does
  it): DLSS, frame generation, frame rate cap, `VEHICLE AUTO-CENTER`, and more.
- **F3** shows the stats panel (frame rate, frame generation, draws, GPU and
  memory numbers).
- **F8** toggles vehicle camera auto-center bypass live (bypassed by default;
  `VICTORY_VEHICLE_AUTO_CENTER=1` or **F1 > VEHICLE AUTO-CENTER** re-enables it).
- **F9** manually toggles mouse cursor capture; **`[`** / **`]`** step mouse
  sensitivity down/up by 15%.
- **Native 1:1 mouse aiming & keyboard controls** (`VICTORY_NATIVE_MOUSE=1` by
  default; `=0` falls back to `VICTORY_MOUSE_CAPTURE`):
  - **Camera & menus**: raw mouse deltas drive 1:1 camera radians with native
    ADS/zoom scaling, and automatically release/restore the cursor on the Pause
    menu, Map, Shop/Modal UI, and the **F1** overlay (click back in to re-lock
    without firing).
  - **On foot / aircraft**: `WASD` move/pitch, `LMB` = RT (fire), `RMB` = LT
    (aim), `MMB` / `H` / `Ctrl` = R3, `Shift` / `F` = L3, `Space` / `Enter` = A,
    `R` / `Backspace` = B, `X` / `Y`, `Q` = LB, `E` = RB, `Esc` = Menu,
    `Tab` = View, Arrow keys = D-pad (when no controller is attached, `IJKL` and
    `Z`/`C` also drive the stand-in right stick and triggers).
  - **Radial wheel (`Q`)**: moving the mouse selects sectors; scrolling the
    mouse wheel cycles sub-slot items via `RT` / `LT` (`VICTORY_WHEEL_SCROLL_INVERT=1`
    inverts wheel direction).
  - **Driving (non-aircraft vehicles)**: `W` = RT (throttle), `S` = LT
    (brake/reverse), `A`/`D` steer, `LShift`/`LCtrl` pitch forward/back
    (bikes/boats), `Space` = A, `E` = RB (handbrake), `F` = L3 (horn), `MMB` = R3
    (look behind), and when the radial wheel is closed `RMB` = LB / `LMB` = RB.
  - **Tuning env vars**: `VICTORY_MOUSE_SENS` (default `0.0015`),
    `VICTORY_MOUSE_INVERT_Y=1`, `VICTORY_WHEEL_SENS` (default `0.008`),
    `VICTORY_WHEEL_SCROLL_INVERT=1`, `VICTORY_VEHICLE_AUTO_CENTER=1`,
    `VICTORY_NATIVE_MOUSE=0`. With native aiming disabled, the existing
    **F1 > MOUSE AND KEYBOARD** mode uses the custom keys and sensitivity in
    `bindings.ini`.

**Building it yourself instead**

Install [Rust](https://rustup.rs) and the
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
with "Desktop development with C++", then in PowerShell:

```powershell
git clone https://github.com/trustno1-coder/VIctory-NVIDIA
cd VIctory-NVIDIA
.\Get-NVIDIA-DLSS.cmd
powershell -ExecutionPolicy Bypass -File scripts\play-nvidia.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe'
```

Put the path to **your** `game_scarlett_master.exe` in the last line. The
first start builds the layer, which takes a few minutes.

Options, requirements in full and the details are under
[How to run it](#how-to-run-it).

A fork of [VIctory](https://github.com/Marvisak/VIctory), a compatibility layer
that runs an Xbox Series title natively on Windows from files **you** supply,
tuned for **NVIDIA RTX** cards.

> **This repository contains no game files, code or assets.** You need your
> own legally obtained copy of the title. It is not affiliated with or endorsed
> by the title's developer or publisher, nor by NVIDIA. See
> [docs/asset-policy.md](docs/asset-policy.md).

## Built from many projects, and from running every one of them

This repository did not come from one place, and the base it stands on today
is the end of a long comparison, not the start of the work. Over several weeks
we built, ran and measured many projects on the same NVIDIA PC: an earlier layer project,
[Marvisak's VIctory](https://github.com/Marvisak/VIctory),
[fxceless's fork](https://github.com/fxceless/victory-fork),
[the 7900 XTX fork](https://github.com/avatarmanz/VIctory-7900XTX),
[Belobug's](https://github.com/Belobug/VIctory-Belobug-AMD),
[DexNom's](https://github.com/DexNom/VIctory),
[CGBJ's cool_fox](https://github.com/codec-d/cool_fox), Kelvaroq's, Neptune,
xcl (another layer for the same title) and then
[foxhound](https://github.com/readmet3xt-lab/foxhound). On each we found what
stopped it on an RTX card, fixed or worked around it, measured the result, and
carried what we learned to the next. Every pull request sent here was built
and run on the same card before it was merged. No single project got here
alone, and choosing the base that runs best was only one result of that work.

### What this fork brings

Not one fix but a long line of them: days of work, much of it around the clock,
across every one of those codebases, more than 300 measured runs on the same
RTX PC, and each fault chased towards its cause before the next build. In rendering, in
speed, in the picture and in simply being able to play it:

**Rendering fixes**

- **Draws no longer skipped on NVIDIA.** NVIDIA caps the view heap below what
  the title asks for; thousands of draws a frame were dropped, the screen
  rarely updated and the character jumped from place to place. The pool of
  descriptor slots was reworked until almost none were.
- **Menus, loading screens and subtitles on Series S**, black until then (the
  interface plane laid over the game), and **faces that move** (their network
  carried through as integers): ported from fxceless's pull requests 1189 and
  927 and made to work on this card.
- **The intro video without flicker**: its frames came out of order.
- **Black blobs gone**: a single bad number from a shader, spread by blur and
  the upscaler into patches on faces and in the air, is caught where it is
  written.
- **White, hazy rooms explained and tamed**: the title's ray tracing was
  running with its structure builder off, so every ray missed. Which passes
  can be left out without filling the picture with rainbow glitter was worked
  out pass by pass.
- **The ray-tracing structure builder running on NVIDIA**, on CGBJ's renderer:
  the draws dropped for it went from thousands a frame to one.
- **White-outs with black holes further into the game** followed up in frames
  captured in play: thousands of draws a frame were being dropped there for
  that same missing structure.

**Speed**

- **Memory compares moved to the card**: 11 to about 22 frames a second on the
  base of the time.
- **Settings measured, not guessed**: one switch at a time, on the same scene,
  run after run.
- **The base itself chosen by measurement**: the same rooms went from 15-17
  frames a second to 26-30, at a higher resolution.
- **The 30 frames a second were the title's own frame interval**, not the
  layer's limit: found, and lifted.

**Picture and frames**

- **DLSS in place of the title's upscaler**, with its model and mode to choose.
- **DLSS frame generation with up to six frames shown for each one rendered**,
  switched and changed while playing, without a restart, once it was on at the
  start or made ready with `-FrameGenReady` (foxhound's is 2x, set at the start). By Streamline's own count it shows exactly 2, 4 and 6.
- **Why frame generation showed nothing on a full 12 GB card**, found and
  fixed: the card's memory is now shared out so that it has room.
- **The frame rate at the top left of the picture**: frames rendered a second
  and, with frame generation, frames shown (`FPS: 28.4  FG: 170.4`).

**Playing it**

- **The F1 settings menu**, in every build: DLSS, frame generation, frame rate
  cap, console profile, picture size, the light estimates and the main speed
  switches, saved to `victory-settings.txt` and applied at the next start
  ("SAVE AND RESTART NOW" does that for you; lines marked LIVE change at once).
- **The F3 stats panel**, in every build: frame rate and frame time, frames
  shown with frame generation, draws, how busy the GPU and the submitting
  thread are, copies, RAM and VRAM. The menu switches it too.
- **Open water without dark blocks.** Two of the title's water light programs
  run on 32-lane cards only in a form that left whole tiles of the sea dark
  (around boats, along shores, under bridges) and cost about 15 ms of the
  card a frame. They are left out there: no blocks and 30 fps instead of 25
  on the first boat ride (RTX 5070), with water that is darker and bluer.
  WATER LIGHT in the menu (`VICTORY_WATER_LIGHT=1`) runs them again.
  `--set VICTORY_WATER_VOLUME_PORTALS=1` separately enables an experimental
  lowering for the volume-portals compute shader on 32-lane hosts. An explicit
  `VICTORY_WAVE_WIDE` setting takes precedence.
- **One command to play**: the launcher builds the layer the first time and
  applies what the menu saved.
- **`Get-NVIDIA-DLSS.cmd`**: the eight NVIDIA files that are loaded, about
  70 MB, taken out of NVIDIA's 263 MB release without downloading the rest.
  NVIDIA's licence does not let a repository carry them, so they come from
  NVIDIA.

**Tested, not assumed**

- Every pull request sent here was read line by line and, where it touched the
  game, built and run on this card before it was merged: ten so far.

Where each of these is today: this fork's own code in this tree is the F1
menu, the stats panel in every build, the water light switch, frame
generation from 2x to 6x with its live switching and memory handling, the
lifted frame rate cap, the frame rate line, the launcher and the NVIDIA file
fetcher. The foxhound line carries the descriptor slots, the
compares on the card, the interface plane and the face network in its own
form. The black-blob scrub, the graphics card picker and the ray-tracing
builder path are in this repository's history, and come over as this base
turns out to need them.

### The base since 2026-11-26: foxhound

On 2026-11-26 this fork moved onto
[readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound)
(`02fc18a`, GPL-3.0-or-later). On the same PC it ran the same rooms at close to
twice the frame rate of what this fork had, at a higher resolution, so its
tree is now this one's, with its history kept, and this fork's own additions
are on top. What foxhound is and how it got there is in its own README, kept as
[docs/README-foxhound.md](docs/README-foxhound.md); its measurements are in
[docs/findings.md](docs/findings.md).

What foxhound brings:

- the Series X profile at a native 2560x1440;
- DLSS Super Resolution and DLSS Frame Generation through NVIDIA Streamline,
  loaded when the game runs (nothing of NVIDIA's is needed to build);
- an estimate of indirect light and of reflections in place of the title's ray
  tracing, and fewer stalls at scene cuts.

What this fork has on top of it is under
[What this fork brings](#what-this-fork-brings) above.

## Where it stands

Tested on one PC: Windows 11, Ryzen 7 9800X3D, 64 GB RAM, **GeForce RTX 5070
12 GB**; the title's Xbox Series build v1.0.2.1, Series X profile, 2560x1440
output, DLSS Quality. Frame rates are the layer's own count, in the opening
rooms.

| | |
|---|---|
| Opening rooms | mostly 26-30 frames a second rendered (33-38 ms a frame) |
| Frame generation | 2x to 6x on top of that: by Streamline's own count, exactly 2, 4 and 6 frames shown for each one rendered |
| Device losses, crashes | none in the measured runs |
| Before this base (Series S, 720p to 1080p by DLSS) | 15-17 frames a second in the same rooms |

foxhound's own measurements, on an RTX 4070 SUPER, are in its README.

What is known to be wrong:

- **Ray tracing is slow and not complete.** In this fork the title's own is
  on by default (see the first section: what it costs and what is still
  wrong). `play --set VICTORY_BVH_BUILDER=0` turns it off; an estimate then
  stands in for indirect light and reflections.
- **Frame generation needs room in the card's memory.** The layer fills the
  card with textures up to its budget; with frame generation on from the start
  the launcher holds a fifth of the budget back (a little less while it is only
  ready), so a few more textures can come late. Switched on from the menu on a
  full 12 GB card it can still say that memory is past the budget; it then
  runs, perhaps unevenly.
- **Frames are only generated while the game's window has the focus**, and
  about a second passes after a change before they come.
- **The first run of every new build stutters** while the driver compiles
  pipelines (foxhound's README, *Warming up*, says how to make them ahead).
- "SAVE AND RESTART NOW" can leave the old game's process behind without a
  window; it goes when the PC restarts.
- What foxhound lists as wrong (the heat-haze pass left out, hitches in
  cutscenes) applies here too.

## How to run it

You need Windows 10 or 11 (x64), a CPU with AVX2, 32 GB of RAM or more, an
SSD, an NVIDIA GeForce RTX card with a recent driver (RTX 40 or later for frame
generation, with hardware-accelerated GPU scheduling on; more than 2x needs an
RTX 50), [Rust](https://rustup.rs) (the toolchain is pinned), the Visual Studio
Build Tools with "Desktop development with C++", and **your own dump** of the
title's Xbox Series build v1.0.2.1 (the folder with
`game_scarlett_master.exe`).

```powershell
git clone https://github.com/trustno1-coder/VIctory-NVIDIA
cd VIctory-NVIDIA
copy victory.example.toml victory.toml      # then set game_dir to your dump's folder, outside this one
.\Get-NVIDIA-DLSS.cmd                        # once: NVIDIA's DLSS and frame generation files, about 70 MB
scripts\play-nvidia.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe'
```

The first start builds the layer (a few minutes). `Get-NVIDIA-DLSS.cmd` gets
NVIDIA's files from
[NVIDIA-RTX/Streamline](https://github.com/NVIDIA-RTX/Streamline) into
`nvidia-sdk\` (git-ignored). They are NVIDIA's, under NVIDIA's licences, which
are saved beside them; this repository does not carry them and may not. Nothing
is downloaded unless you run that file; `VICTORY_STREAMLINE_DIR` names another
folder if you have the Streamline SDK already.

`scripts\play-nvidia.ps1` is `scripts\play-foxhound.ps1` under the name this
fork has always had; its options:

| Option | What |
|---|---|
| *(none)* | Series X profile, 2560x1440, DLSS Quality, no frame rate cap, frame generation ready but off |
| `-FrameGen`, `-FrameGenX 4` | frame generation on from the start, 2 to 6 frames shown for each one rendered |
| `-Dlss off` / `dlaa` / `balanced` / `performance` | the title's own upscaling, or another DLSS mode |
| `-Fps 60` | a frame rate cap (30 is the title's own) |
| `-SeriesS` | the Series S profile: 1280x720 inside, faster, softer |
| `-Res 1080to1440` / `4k` | scene at 1080p upscaled by the title / the stock 3840x2160 output |
| `-FrameGenReady` | frame generation made ready but off, so the F1 menu can switch it while playing (costs frame rate: ready, frames go through Streamline's swap chain; without it, a change in F1 takes effect at the next start) |
| `-FgType auto` / `dlss` / `fsr` | which frame generation (see the top of this page); FSR 3's DLLs from `VICTORY_FIDELITYFX_DIR`, else `amd-sdk\FidelityFX\bin` here |
| `-Build diag` | the diagnostics build (slower; captures, timelines, recording time in the F3 panel) |
| `-More @{VICTORY_X='1'}` | add or override any switch |

What the F1 menu saved (`victory-settings.txt`) goes over these at every start;
delete that file to go back to them. Full screen: start the game, then run
`.\scripts\fullscreen.ps1` in another window. Logs go to
`%LOCALAPPDATA%\victory\logs`, saves to `%LOCALAPPDATA%\victory\data`.

If the menu works but loading a scene closes the game, see the
[Windows memory troubleshooting guide](docs/windows-memory.md). It shows how
to check memory on systems with 32 GB of RAM or GPUs with 8 GB of VRAM.

## How it works, and the findings

- [docs/README-foxhound.md](docs/README-foxhound.md): foxhound's own README
  (set-up by hand, warming up, its switches).
- [docs/architecture.md](docs/architecture.md): the layer's parts.
- [docs/findings.md](docs/findings.md): measurements behind the choices.
- [docs/dlss.md](docs/dlss.md): DLSS and Frame Generation.
- [docs/linux-proton.md](docs/linux-proton.md): building on Linux and first
  runs under Proton (experimental).
- [docs/fork-ray-tracing.md](docs/fork-ray-tracing.md): the title's ray tracing
  and the light estimate.
- [docs/asset-policy.md](docs/asset-policy.md): what may and may not be in this
  repository.

## Credits

A tree of other people's work with a little on top; the history is kept.

- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by
  readmet3xt-lab: the base of this fork since 2026-11-26, and through it:
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors: the loader, the runtime services, the Direct3D 12 back end and
  the shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**,
  **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**,
  **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**,
  **[DexNom/VIctory](https://github.com/DexNom/VIctory)**,
  **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**
  and the others foxhound's README names.
- Everyone who sent pull requests to this fork before the move; that work is
  in the history, on the branch that was `main` until then.
- Testing save sharing (F1 > EXPORT SAVE / IMPORT SAVE) with their own saves, in
  [discussion #520](https://github.com/trustno1-coder/VIctory-NVIDIA/discussions/520):
  [DueTonight](https://github.com/DueTonight) and
  [mikan123pro](https://github.com/mikan123pro).
- NVIDIA Streamline, DLSS and Reflex are NVIDIA's; they are loaded at run time
  from a folder you supply.
- Much of this fork's code was written with
  [Claude Code](https://claude.com/claude-code).

## License

GPL-3.0-or-later, as VIctory and foxhound. See [LICENSE](LICENSE); the one file
that is not covered is named in [docs/asset-policy.md](docs/asset-policy.md).
