# VIctory-Zmeurica

A performance-focused fork of [VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)
(itself built on [VIctory](https://github.com/Marvisak/VIctory)), tuned and
measured on an **AMD Radeon RX 9070 XT (RDNA 4)** with a Ryzen 7 5800XT and
32 GB of RAM. The goal is more frames per second through logic and memory
work only: **no setting is lowered and no picture quality is traded away.**

## Install (tester build)

1. Download `victory.exe` from the
   [latest release](https://github.com/Zmeurica/victory-zmeurica/releases/latest).
2. Put it into **the game folder** (your own dump of the Xbox Series build
   v1.0.2.1), next to `game_scarlett_master.exe`.
3. Double-click it. If Windows says the publisher is unknown: "More info",
   then "Run anyway".

Settings, saves, caches and logs are kept under `%LOCALAPPDATA%\victory`.
This repository contains no game files.

## What this build changes

Measured on the same route each time (a house interior out to a street),
as milliseconds per frame at equal draw counts:

| | 7,500 draws | 9,000 draws |
| --- | --- | --- |
| Start of 29 November 2026 | ~87 ms | ~92 ms |
| Renderer ports 1+2 on | 63.7 ms | 68.8 ms |
| **This build** | **59.7 ms** | **65.1 ms** |

- **Unified memory in place.** The title's page pool is kept as committed
  sections the GPU opens as heaps, and windows of title memory are placed on
  them instead of being copied every frame (`VICTORY_INPLACE_POOL`,
  `VICTORY_INPLACE`; after MTrv0/VIctory-AMD-UM).
- **Renderer ports 1 and 2** (from Whiplash, with its authors' agreement):
  the title's 185 MB 32-bit graphics heap used by the GPU where it is, and
  the title's descriptor stores report the slots they write
  (`VICTORY_PORT_CONSTANTS`, `VICTORY_PORT_DESCRIPTORS`, on by default).
- **Memory leak fixed.** A section opened with
  `OpenExistingHeapFromFileMapping` was never freed, even after the process
  ended: every run left ~4 GB of commit behind until a restart, and after
  several runs the game died with "memory allocation failed". Sections are
  now opened through a mapped view (`VICTORY_SECTION_VIEW`).
- **GPU buffers reused.** Per-recording constant buffers are taken from a
  pool instead of being created (and waited for) every time
  (`VICTORY_UAV_POOL`).
- **Fewer hitches.** The video-memory eviction scan runs every 4 s instead
  of every second (`VICTORY_SLOT_EVICT_EVERY_MS`).
- **Diagnostics.** The sampling profiler of the diag build no longer crashes
  the title, and the log names the code lines that wait for GPU memory.
- Opt-in experiments, off by default: `VICTORY_PORT_CBV` (renderer port 5),
  `VICTORY_LANE_CORE`, `VICTORY_JOIN_BARRIERS`, `VICTORY_INPLACE=3`.

Working notes, every measurement and what did not help:
[docs/zmeurica-notes.md](docs/zmeurica-notes.md).

## Compatibility

Tested only on RDNA 4 (RX 9070 XT). It uses plain Direct3D 12 and should run
on any card with shader model 6.6 (RDNA 2 / RX 6000, RDNA 3 / RX 7000,
NVIDIA RTX), but speed and the memory fix are not confirmed there yet.
Reports from other cards are welcome.

## If something goes wrong

Run from a terminal with `victory.exe play <path to game_scarlett_master.exe>`
and turn the new parts off one at a time:

```
--set VICTORY_SECTION_VIEW=0
--set VICTORY_UAV_POOL=0
--set VICTORY_PORT_CONSTANTS=0
--set VICTORY_PORT_DESCRIPTORS=0
--set VICTORY_INPLACE_POOL=0
```

When reporting, attach the newest log from `%LOCALAPPDATA%\victory\logs`
(and any `*.crash.log` from `%LOCALAPPDATA%\victory\data\7952987A\temp`), and
say which GPU, CPU and Windows version you have.

## Building from source

```
cargo build --release -p victory
```

The executable is `target\release\victory.exe`. The diag build
(`cargo build --profile diag -p victory --features diagnostics`) adds the
debugging switches, including the sampling profiler `VICTORY_PROFILE`.

## Credits for this build

- **trustno1-coder** and the contributors of VIctory-NVIDIA, and
  **Marvisak** and the contributors of VIctory, and every project their
  READMEs and this repository's history credit (foxhound, DexNom, Belobug
  and others): everything this builds on.
- **Whiplash**'s authors: renderer ports 1, 2 and 5 and the joined barriers,
  shared with their agreement.
- **MTrv0/VIctory-AMD-UM** and **DonRobo**: the in-place unified memory design.
- **skornuta/victory-memory-stack**: slot eviction.

For the features this build inherits (F1 settings menu, frame generation,
controls, launcher options), see the upstream
[VIctory-NVIDIA README](https://github.com/trustno1-coder/VIctory-NVIDIA#readme);
those were tested by its authors on their hardware, not here.

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE); the one file that is
not covered is named in [docs/asset-policy.md](docs/asset-policy.md).
