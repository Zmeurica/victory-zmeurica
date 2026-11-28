# victory-zmeurica: working notes (handoff, 28 November 2026)

Read this first in a new session. It is what was found and decided while porting
the Xbox Series build to an AMD PC, and where the work stands.

## The test PC

- Ryzen 7 5800XT (8 cores / 16 threads), Radeon RX 9070 XT 16 GB (RDNA4), 32 GB RAM, Windows 11.
- Page file: Windows' own (`?:\pagefile.sys`, system managed). The owner does not want system
  settings changed; the layer copes with it in code (see "Memory pressure" below).
- Was driven over AnyDesk. AnyDesk captures and encodes on the same GPU: it takes VRAM and may be
  why Windows lowered the card's budget (15.4 -> 13.1 GB) in every run. Test without it when possible.
- Earlier work happened on another PC (Intel Iris Xe, no game): 7 shader tests fail there only
  because of that GPU (`intersect_tests` x4, `ds_min_max_f32`, `v_permlane16`, `whole_wave_f64`).

## Branches and remotes

- `main` on github.com/Zmeurica/victory-zmeurica (private) = local branch `fork-on-nvidia`.
- History: fxceless/victory-fork `6b3ce6c` re-based as one commit on VIctory-NVIDIA `959dcaf`
  (fxceless had taken that tree without its history), then VIctory-NVIDIA main merged (82 commits),
  then this fork's own commits. So VIctory-NVIDIA updates merge with git normally:
  `git remote add nvidia https://github.com/trustno1-coder/VIctory-NVIDIA.git; git fetch nvidia; git merge nvidia/main`.
- foxhound (readmet3xt-lab/foxhound) shares no history with this tree: port its changes by hand
  (`git diff <old> <new> -- <files>` then `git apply --3way`).

## How to build and run

```powershell
cargo build --release --locked -p victory          # target\release\victory.exe
# once per translator change (after building), with the SAME options as play:
.\victory.exe warm --series-s --dlss off --set VICTORY_BVH_BUILDER=0
.\victory.exe play --series-s --dlss off --set VICTORY_BVH_BUILDER=0
```

- `warm` now takes play's options (it used to compile with none of play's settings, so the
  pipelines it made were not the ones the game asked for).
- The diagnostics build (`--profile diag --features diagnostics`) needs its own `warm`.
- Logs: `%LOCALAPPDATA%\victory\logs\victory-nvidia-play-*.log`.
- Test route used for every comparison: from the cutscene of Lucia in the police car to Jason
  on the boat reaching a dock. Compare FPS at equal draw counts (2,000-5,000 and >= 5,000 draws).

## Settings that matter on this PC

- Series S profile, DLSS off (no DLSS on Radeon), no frame generation (the owner wants real frames).
- Ray tracing OFF (`VICTORY_BVH_BUILDER=0`): with it on, 28 pipelines failed in warm, cutscenes
  jumped around and the GPU hung (driver did not recover).
- Series S without DLSS uses the title's own TAA by default now (`VICTORY_RENDERER_TEMPORAL=1`,
  VIctory-NVIDIA PR #1299): the translated FSR4 left hair/foliage as noise; TAA +16% fps.
- Tried and rejected: `VICTORY_FAULT_UNLOCKED=1` + `VICTORY_GUARD_HOT=50` together (slower,
  12.2 vs 14.4 fps, black textures in cutscenes). FAULT_UNLOCKED alone was NOT tested yet.
- Tried: `VICTORY_WINDOWS_LATE=1` + `VICTORY_CARD_WINDOWS_MB=4096` (no gain, more artifacts).
- "Quality" set (`RELAY=1 CARD_STEPS=0 TEXTURE_NO_WAIT=0`): slower, did not fix the tree flicker.

## What this fork changed (on top of VIctory-NVIDIA)

- AMD compiler crash `amdxc64.dll+0x861b9f`: a buffer's size asked through a non-uniform handle
  (fxceless PR #1213, adapted to this tree's raw twins).
- Pipelines that crash or hang the driver in `warm` (`warm-bad.txt`) are not made in the game
  (`VICTORY_WARM_BAD=0` makes them).
- `VICTORY_NAN_SCRUB=1` by default: NaN/inf colours and float image stores written as 0 (black/white blobs).
- Shader cache key: the four missing translator switches (fxceless #1504) and NAN_SCRUB.
- Scratch spares: 256 MB kept under memory pressure (`VICTORY_SPARE_FLOOR_MB`).
- Memory pressure: with a page file Windows grows, commit is left out while >= 5 GiB of RAM is free
  (6 to leave); before, the layer sat "pressured" all session and held new textures to 64 MB/frame.
- Card budget: the highest of the last 2 s is used, a lower one only after it held 2 s
  (`VICTORY_BUDGET_HOLD_MS`); Windows' answer swung 15.4 <-> 13.1 GB up to 145 times a session.
- Static samplers: VIctory-NVIDIA's `samplers.rs` by default; this fork's `sampler_order.rs` only
  with `VICTORY_SAMPLER_ORDER=fork` (two of them would fight).
- From foxhound 0.2.0-pre.5: card steps read adjacent places in one copy, textures with no room
  made in PC memory, Series S render-target reserve 1,536 MB, first start holds the last picture.

## Where the time goes (measured on this PC)

World, ~4,000-5,000 draws, ~13-14 fps (70-80 ms a frame):

- The GPU is busy only ~35-45%; it waits for the CPU. The CPU never waits for the GPU (0.7 ms).
- One thread (the submitting thread) works ~93-103 ms a frame in heavy scenes:
  refreshes ~51 ms (about 10,900 a frame, 87% "known to copy nothing"), lists' steps ~66 ms,
  copies in the card's memory ~12 ms, write watch ~8 ms.
- Fault book (`VICTORY_FAULT_BOOK`, `scripts/faultbook.py`): 5 game threads wait 12-15 ms a
  frame each for the guards' lock (68-73 ms in all); the faults' own work is 6-7 ms.
- Timeline (`VICTORY_TIMELINE`): no single culprit; game code ~13 ms, faults 6.4, landing 4.9,
  threads woken but not running 3.7, refreshes 3.5, GPU ~4 (light scene, 54 ms frames).
- No harmful sleeps: the ones in the code are in tests or background threads; frame.rs is the
  console's frame clock.

This is the unified-memory cost: the layer keeps title memory in sync between RAM and VRAM.
The large fix is to keep title memory on the card and copy back only pages the CPU touches.

## Open problems

1. Distant trees and foliage flicker (appear/disappear). Not sync (Quality set did not help),
   not empty indirect draws, probably not textures. Unknown; RT off is a suspect but RT on is
   unstable. Described by the owner as flicker in the distance; ask which kind (whole trees,
   black/white flashes, or LOD switching) if continuing.
2. "Plasticine" faces in some cutscenes (also before these changes).
3. FPS: the submitting thread and the guards' lock (above).

## Next steps (in order)

1. A/B `VICTORY_FAULT_UNLOCKED=1` alone on the test route.
2. Profile the refresh flushes in a heavy scene (diag build, `VICTORY_TIMELINE`) and cut their cost.
3. Compare with RAZDA4A-XEN (crossducking/RAZDA4A-XEN, `dev` branch: an RDNA fork on the
   Marvisak base claiming 15-18 real fps on a Ryzen 5 5600 + RX 9060 XT). Build it from source
   (`$env:RUSTFLAGS="-C target-cpu=x86-64-v3"; cargo build --release --locked -p victory`),
   run it with its own scripts, frame generation off, Balanced profile, its own `warm` of all
   pipelines, same route; compare its log with ours at equal draws.
4. Candidates to port, unmeasured upstream: VIctory-NVIDIA PR #809 (addresses with two
   computed terms, ~900 refused shaders); AnyXboxX lazy GPU readback (`VICTORY_LAZY_BACK`) and
   GPU detiling (`VICTORY_GPU_DETILE`), on a Vice-Tay base.
5. The large unified-memory change, as a separate planned project.

## Repositories looked at

- trustno1-coder/VIctory-NVIDIA: base; merge it regularly.
- readmet3xt-lab/foxhound: ancestor; pre.4 had nothing new, pre.5 partly taken.
- LooperSalty/AnyXboxX: lazy readback, GPU detile (both off and unmeasured there).
- JMAN730/project-flamingo PR #802: the original lazy readback (~11,800 lines).
- stellarr-studio/kelvaroq: claims a unified-memory layer, not public yet; public build ~10 fps.
- skornuta/victory-memory-stack: already in VIctory-NVIDIA; its licence file was removed since.
- TyuTheSavage/VIctory-Launcher: a launcher around an older VIctory-NVIDIA build; prebuilt exes
  that cannot be checked against its source; not needed.
- Belobug/VIctory-Belobug-AMD and avatarmanz/VIctory-7900XTX: no longer on GitHub.
