# victory-zmeurica: working notes (handoff, 28 November 2026)

Read this first in a new session. It is what was found and decided while porting
the Xbox Series build to an AMD PC, and where the work stands.

## One branch now (29 November 2026, later)

The only working branch is `zmeurica`: it is what was `try-perf-prs` (below), plus upstream's
native mouse aiming / vehicle controls (`2f0b541b`) and keyboard prompts (`fea7bb3c`), both on by
default (`VICTORY_NATIVE_MOUSE=0` / `VICTORY_PROMPTS=gamepad` turn them off). `main` stays the
untouched upstream copy. The other branches were deleted; kept as tags: `backup/zmeurica-upstream-rebuild`
(the old `zmeurica`, rebuilt on new upstream: slower, commit-limit OOM on this PC), `backup/pr-1556`,
`backup/pr-1853` (already ported). `merge-nvidia-main` is an ancestor of `zmeurica`. Where the notes
below say `try-perf-prs`, read `zmeurica`.

Same-save measurement (Jason's House, RT off): this branch 6-9k draws 11.9 fps (84 ms), ≥9k 10.0 fps;
ReVIctory 11.0 / 9.2 fps. Guard counters on heavy frames: ~250 askings 64-82 ms, the guards' lock
taken 600-800 times with 51-99 ms waited for it, VirtualProtect only ~2 ms, alias views ~6.5 ms.
Next target: the guards' lock (take it once per asking, keep checks that need no lock outside it).

## Next big ports (sized on 29 November night; sources cloned under the session scratchpad r/ve, r/br)

1. Shared guards lock (vesper/XEN `PORT_GUARD`, vesper `crates/vesper-gpu/src/watch.rs` ~1680-3100):
   GUARDS as RwLock, the sets as atomic words (our `Blocks` already mirrors clean/held into `Bits`:
   aa4121f4), per-block claims (`BUSY`, `Claims`: faults wait in block order, a refresh only
   try-claims and leaves what it cannot claim written), `guard_shared` + `protect_claimed`, `VIEWS`
   bits so view memory is never asked of the kernel. Vesper's watch.rs differs from ours by ~4,700
   diff lines: it has no `GUARD_PARTS` (`parted`), no unlocked faults' `OPENING`/`TOLD`/`settle`,
   no soft views. So it is a re-implementation in ours, not a merge. Our remaining cost: askings
   wait 30-56 ms a frame for the lock (site `guard_parts_in`, ~80-180 takes) with unlocked faults on.
   Expected: a few ms of the submitting thread (XEN: 2.5-4.5 ms), risk: stale textures if a claim
   rule is wrong. Needs its own tests (copy vesper's PORT_GUARD_IN_TEST cases).
2. Descriptor marks (`PORT_DESCRIPTORS`, vesper `port_descriptors.rs` 798 lines + loader
   `descriptor_sites.rs` 318 lines that patch six stores in the title at +0x4d9efd0 / +0x4eec8e0,
   + `descriptor.rs` sync_heaps changes ~200 lines): removes the heap-sync thread's 15-16 ms a frame
   page scan; the submitting thread waits for heap records only 0.2-3 ms, so mostly CPU freed.
   Check first that our dump's bytes at those sites match vesper's (same build?).
   DONE 84002613 (opt-in): all six sites patched on this dump; ~38k-113k slots a frame told by
   marks, taking ~0.4-1.2 ms; the fallback finds ~30 view records a frame no store told of (vesper's
   memcpy hook, not ported, catches some). Run 22:59 at 9k draws: 90.6 ms against 90.7 for the
   control: no FPS gain (the heap sync is off the critical path). Kept off by default.
   `VICTORY_PORT_CONSTANTS=1` (renderer port #1, already in our tree, used by MTrv0/VIctory-AMD-UM):
   run 00:31 on 30 November: 116 ms at 9k draws (worse than 90.7) AND objects changing colours
   (the card reads constants the title is still writing). Rejected; keep off.
   **Again on 30 November 12:15**, after the pool in place and the copies in place: with the pool
   the 185 MB heap came in 64 MB sections and port 1 refused it ("not one stretch of a section",
   run 11:09 = port 2 alone: 68.6 ms at 7,500 draws, no change). With a call of <=256 MB made one
   section under port 1 (54095929): the heap in place (185 MB, 2,390 fills a frame read out of
   it), **63.7 ms at 7,500 draws** (68.8 at 9k) against 67.3-70.5 for the runs before, median of
   medians 59 ms; colours right this time, the player found it a little smoother. (Whiplash, same
   code, measured ports 1+2: 57-75 -> 53 ms on a 7900 XTX.) **Ports 1 and 2 on by default since
   2fbec212.**
   Port 5 (`VICTORY_PORT_CBV=1`, ported from Whiplash in 8ed89a65, off by default): run 12:29 the
   title itself crashed (its Breakpad report, no reason given) after 59 s, while a safehouse
   scene prestreamed; the only title crash in the last 40 runs. Whiplash keeps it off too (~30 ms
   slower in the city on their 7900 XTX). Left off; cause not looked for.
3. Persistent list views across frames (vesper f8fa30f: 32768 slots, free list, idle sweep).

## Tuning results, 29 November night (test route, ms a frame per 1,000 draws on frames > 5k draws)

Launch: `play --series-s --dlss off --set VICTORY_BVH_BUILDER=0 --set VICTORY_GUARD_PARTS=4`
(now WITHOUT `VICTORY_FAULT_UNLOCKED=0`: unlocked faults are the code default and measured fine).
- afternoon build fe0b7373: 10.8 | one-page fault ask (Neo 0fb1e38): 10.2 | lock-free publish: 10.6
- 6 list threads (default now): 9.7-10.0 (8: 10.2-10.6, 4: 9.9)
- + 8 refresh helpers (default now, n/2): 9.26 | + pinning widened: 9.05 (the title asks 0xffff
  already on this PC: the hook changes nothing here)
- `VICTORY_CARD_AWAKE=0`: 10.61, worse on this AMD card (Neo gained on NVIDIA): keep it on.
- `VICTORY_FAULT_UNLOCKED=1`: 9.31 on a long run, 12.8 fps at 6-9k, 10.9 at >=9k (best fps).
- `cargo build --profile fast` + `target-cpu=native` (12 min): thin -4 % a call, frame 10.15: no
  clear gain in one run; not adopted yet.
- `VICTORY_INDIRECT_BATCH=2`: 11.64, worse: keep 1.
- `VICTORY_TABLE_BATCH=1` (our port of vesper's table batch, bdfcc2ac): 11.69, thin 5.96 ms per
  1,000 calls: no gain in one run, opt-in now.
- `VICTORY_STAGING_BAR=1` (texture staging in ReBAR, bc668139): 13.29, worse: off.
- FOUND (21:29): the title AUTOSAVES into a new `SARC0015~...` slot and loads the newest save, so
  every run started later in the game, not at Jason's House: that was the "slowing PC". Move
  `SARC0015*` out of the save folder (to `data\save-backups\SARC0015-autosave-<time>`) before
  EVERY test run. Compare runs by a linear fit of ms/frame against draws, read at 9,000 draws
  (ms per 1,000 draws favours heavier scenes).
- Clean-save results at 9k draws: control 90.7 ms (11.0 fps); TABLE_BATCH=1 88.6; fast build
  (`--profile fast`, target-cpu=native) 88.5. Both within noise (11-12 s of heavy frames each):
  keep TABLE_BATCH off, release profile. Tuning by switches is exhausted around 11 fps at 9k.
- CONTROL run at 21:24 with the plain defaults (aged autosave!): 11.54 (it was 9.05-9.31 at 20:40-20:50): the PC
  got slower over the evening (heat?). So INDIRECT_BATCH=2 (11.64), TABLE_BATCH (11.69) and the
  fast build (10.15) were measured on a slower PC: RETEST them on a cool PC, with a control run
  right before each.
- Run-to-run noise on this route is about ±1 ms per 1,000 draws: one run per variant is not
  enough for changes under ~10 %. Next time: two runs each, or a fixed standing spot.
- To port next (from monte-alt/vesper, tuned on 5800X3D + 9070 XT, same code base renamed VESPER_*):
  `VESPER_TABLE_BATCH` (descriptor/host.rs: one CopyDescriptors per table from a staging heap),
  persistent LIST_VIEWS (32768 slots, free list), `INDIRECT_BATCH=2`, `VESPER_REBAR_STAGING`.

## Lesson of 29 November, late evening: timers in hot paths cost ~30 ms a frame

Per-call `Instant::now` timers in list translation, `readable`, descriptor tables, make_listed,
etc. (hundreds of thousands a frame) slowed the 6-9k draws from 11.2 to ~8.5 fps (A/B against the
afternoon build fe0b7373 in `target-baseline`, same route). They were reverted (356133e3). Any new
profiling must sample (1 call in N) or be behind a switch that is off in normal runs.
After the revert, with the retire queues per thread and `VICTORY_LIST_VIEWS_FRAME` (both kept):
6-9k 10.3 fps, >=9k 9.6, thin translation 392 ms (was ~440): within noise of the baseline.
Test route: veranda, through the house to the other side, back out on the veranda, look at the street.

## Where the CPU goes (29 November, evening) — NEXT SESSION STARTS HERE

Frame lines added today pin it down (Jason's House, heavy frames, all threads summed):
- List translation (`VICTORY_THIN` threads) ~440 ms/frame; ExecuteIndirect ~220-280 ms of it
  (~6,400-8,100 a frame, mostly mesh); of those, binding the state ~200-260 ms.
- Binding = descriptor tables ~290 ms/frame (`draw.rs` `State::tables`): tables made fresh
  ~14,400 a frame (96k slots) ~215 ms; direct entries ~228k ~55 ms; found made in list ~12k ~22 ms;
  `readable` ~65 ms; `make_at` ~3 ms; title slots mirrored ~12 ms. ~140 ms of "made" still
  unexplained: last run (log after 16:57) splits it into slots taken (`host.dynamic`), title slots
  booked, listed views (`make_listed`), constant buffers. Read that line first.
- Fix idea: remember made tables across lists (XEN 9712f03 / 032732a: TemplateTable, 128-bit key,
  batched CopyDescriptors: -55-78 %); tables with constant buffers are per list.
- Guards: ~240 guard askings/frame ~110 ms (lock contention). `VICTORY_GUARD_BATCH=1` (opt-in)
  cuts waits but no FPS. XEN `VICTORY_PORT_GUARD` (RW lock + per-block claims) is the full fix;
  its code is on an older guards design: a rewrite of `watch.rs`, ~2.5-4.5 ms on the submit thread.
- No-op refreshes are cheap (~14 ms). Refreshes that copy: askings ~94 ms (the guards path), copy 25 ms.

## Measured later on 29 November, and what was read

- Guard lock by taker (frame line "the guards' lock per frame, by taker"): title write faults
  (`on_write`) ~1,400 a frame wait 130-150 ms in all and hold ~10 ms; askings wait ~30 ms and
  `publish` ~15-25 ms on the submitting side. Holds are ~7 µs: faults queue behind bursts of faults.
  `VICTORY_GUARD_ONE_TAKE` (on) and `VICTORY_GUARD_SPIN_US` (off by default) did not move FPS.
- `VICTORY_INPLACE_PROBE=1`: this driver opens private memory and a SEC_COMMIT section as heaps
  (reads/writes fine, also with views read-only or unmapped); a SEC_RESERVE section is refused.
  Census: 736 MB of title buffers = 218 private, 135 one-run view, 382 scattered view pages.
- `VICTORY_INPLACE=2`: slower (6-9k 10.4, >=9k 7.8 fps) and black eyes indoors. Cause (AMD LLVM
  memory model, gpuopen RDNA guide): GPU access to system memory is uncached in L2 and not in
  Infinity Cache on dGPU, every read is a PCIe trip (~32 GB/s on PCIe 4.0). In-place system memory
  is only for small, CPU-written-every-frame buffers, if at all.
- GPU upload heaps / ReBAR (VRAM the CPU writes, write-combined, never read by the CPU) would
  take the staging + card copy out, not the write detection. CPU reads of it are very slow.
- Emulators (shadPS4, yuzu, Ryujinx, Xenia) use the same page-protection tracking; their wins:
  re-protect only pages the GPU consumes, merge runs, small writes inline, separate CPU/GPU dirty.
- DexNom/VIctory: RT on a 7900 XTX at 1.1-1.3 fps. Ported its sampler-choice shader fix
  (f6822f5c), no FPS change. TaynanGT/Vice-Tay: its AMD gain is `VICTORY_PLACED_ORDER`, on here
  by default; its read-through is our `VICTORY_PLACED_READS` (~0 refused submissions at Jason's).
- Next cheap A/B still not done: `VICTORY_FAULT_UNLOCKED=1` alone (faults then skip the lock).

## Update, 29 November 2026 (on the AMD PC itself)

Repo now at `C:\CHESTII\GTA 6\github-zmeurica`, game at `C:\CHESTII\GTA 6\GTA.6.Recomp-InsaneRamZes\Game`
(`victory.toml` points there). Branches, all local (nothing pushed):
- `merge-nvidia-main`: VIctory-NVIDIA main merged (262 commits). Conflict choices in the merge commit message:
  upstream's pool rewrite taken (this fork's block gate off), upstream's thin.rs taken (descriptor-slot gate
  dropped), NAN_SCRUB/F9 upstream's copies.
- `try-perf-prs` (on top): ports of upstream PRs #1556 (batched no-op refreshes, one journal read lock,
  binary-searched `ahead`) and #1853 (`VICTORY_GUARD_PARTS`), plus a test fix.

Last driver crash (28 Nov, 0x887A0006) was a run with `VICTORY_BVH_BUILDER=1` from a separate `Game\victory.exe`.
Always play from `target\release\victory.exe` with `--series-s --dlss off --set VICTORY_BVH_BUILDER=0`.

**Since the merge `VICTORY_FAULT_UNLOCKED` is ON by default** (upstream reads it with `toggled!`; our old main had
`asked_for!`). Our old main + `=1` gave Jason's shirt black spots; `=0` restores the locked faults.

Measured (route: Lucia police car → Jason boat at a dock; compare at equal draws, heavy = 4-6k draws):

| run | 4-6k fps | submitting thread | refreshes | heap pass |
|---|---|---|---|---|
| old main, RT off (baseline) | 13.7 | 64.9 ms | 26.7 | 28.5 |
| merge | 14.1 | 64.7 | 26.8 | 29.8 |
| merge + RYUKI/IHLAMUR123 switch set | ~13.8 | 63.7 | 26.3 | - |
| merge + `VICTORY_WIDE_CHUNK=16` | 14.1 | 65.2 | 27.6 | - |
| merge + `VICTORY_GUARD_REST=33000` | worse (12.6 at fewer draws): copies doubled to 93 MB | | | |
| try-perf-prs + `FAULT_UNLOCKED=0 GUARD_PARTS=4` | 14.5 | 64.1 | 28.2 | **25.3** |

None of the switch sets moved FPS. Frame time ≈ submitting thread time (the card is idle ~60% of a frame).

Where the refreshes go (heavy frames, release counters added temporarily, in `git stash` "refresh counters"):
~1,160 updates a frame copy ~50 MB; **inside them 52.9 ms (summed over threads) is asking the write watch /
guards** (`watch::writes` → `guard()` for GUARDED view memory, which `ask_ahead` leaves out), only 23 ms copying.
`guard()` holds the guards' lock across `VirtualProtect` calls: the same lock the title's threads wait for.
So the next real gain is in `watch::guard` / the guards' lock (batching protections, protecting outside the
lock, or sharding it), or the unified-memory redesign. `stellarr-studio/kelvaroq` has published its source
(`src`, `native`) with a new memory system: read it first.

Quality notes from today (not yet worked on): white faces for a second (upstream's neutral stand-in while
textures load, e.g. the café at the start), square dust when the plane takes off (particle texture late),
Jason's beard gone for a second, distant trees flicker, plasticine faces (upstream leaves out the
face-relocation pass; `PLAY_FACES_FIX.cmd` turns it on). Leads: MTrv0 `VICTORY_LIST_TWINS_MOVE` (trees at
10-20 m), RAZDA4A-XEN `dev` branch "raw twin fix for foliage/trees/props".

The owner's rule: FPS first, but never by lowering image quality. AMD first, NVIDIA later.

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

Profile of 30 November (diag build, `target\profiles\route.txt`, ~8,000-9,000 draws, ~85 ms):

- Card 37% busy, idle 55 ms a frame behind the submitting thread. That thread: 83 ms preparing,
  refreshes 36 ms (9,600 a frame, 8,500 known to copy nothing), copies/fills 14, card copies 10.
- Guards: ~200 askings a frame, 80 ms waited for the guards' lock (all threads) against 17 ms
  held: refresh helpers queue on it (`guard_parts_in`), the submitting thread waits for them in
  `shadow::wide` (16% of its samples). Also: GetWriteWatch ~6%, `nothing_new_in_journal` 4.6%,
  `soft_read` memcpy 4%, texture hash 2%.
- A/B in one run (`VICTORY_AB=10,VICTORY_GUARD_SPIN,VICTORY_GUARD_HOT`, `GUARD_HOT=200`):
  spinning 30 us for the lock ~1 ms better at most (noise); `GUARD_HOT=200` much worse
  (~145 ms against ~79 ms): leaving hot blocks open copies them at every refresh, and that costs
  far more than guarding them. So copying more is not the way: in place (no copy, no guard) is.
- Symbolizer for profiles: scratchpad `sym` (dbghelp, prints function and line per rva).
- **In place (unified memory step 2, c9ab48ed):** `VICTORY_INPLACE_POOL=1 VICTORY_INPLACE=1`
  (port of AMD-UM: the page pool as committed sections of 64 MB the card opens as heaps, windows
  placed on them whole or in part). Run of 30 November 01:39 (release): **73.5 ms at 9,000 draws**
  against 89-92 (mean 69.7 ms at 7,884 draws against 86.7 at 7,859), median 69 / p95 90 against
  79 / 122; guard askings 187 -> 86 a frame, guard time 78 -> 29 ms; 3,100 windows (1.1 GB) in
  place, 63 sections opened, none refused, no lost device. Pictures: as before at first, then
  stretched triangles across Jason's kitchen (a later run: windows placed in part for asks
  without a length reach the cell's end over the section's bytes, wrong once the title maps a
  page there). `VICTORY_INPLACE=2` placed no title buffers at all (same as 1).
  With `VICTORY_INPLACE_UNSIZED` off (such asks stay copies): no triangles, 76.1 ms at 7,883
  draws (median 70, p95 87; guards 93 askings, 30 ms). **On by default since then**
  (`VICTORY_INPLACE_POOL=0` / `VICTORY_INPLACE=0`: as before; `VICTORY_INPLACE_UNSIZED=1`:
  AMD-UM's way, with the triangles).
- Title buffers in place: level 2 placed none (`CARD_BUFFERS_MIN_KB=64` makes every buffer over
  64 KiB "big", which skipped in place). `VICTORY_INPLACE=3` places big ones too: 3,391 buffers
  (319 MB), only 28 turned down (scattered pool pages); **68.4 ms at 7,933 draws** (median 62),
  but glass objects get a white aura on and around them. With `VICTORY_LATE_WAIT=0` as well:
  111.5 ms and the glass still wrong, so not the late wait. Level 3 stays off; cause unknown
  (suspects: buffers shaders write, or what reads them through the card copies' paths).
- Ruled out since: the kind filter (`VICTORY_INPLACE_KINDS`, wc by default) changes nothing,
  all 3,364 placed buffers were write-combined already; letting go placed buffers shaders write
  (`VICTORY_INPLACE_WRITTEN_OUT`) let go none: shaders declare no writes into them. 68.7 ms at
  7,780 draws, glass (clock, microwave, aquarium) with blocky white reflections, **worse when
  the camera moves**. Likely: per-frame data (view matrices, frame constants) in a ring the
  title rewrites once our fences tell it the frame is done, while the card has not run that
  frame yet (translation and the submitting thread lag behind); a copy froze the bytes at
  submission, in place does not. Fix needs fences the title waits on to follow the card's
  real completion for memory in place, or rings detected and kept as copies.
- Copies in place for in-place destinations (`VICTORY_INPLACE_COPIES`, f13b63e2): glass the
  same, at most a little better. Only ~29 such copies a frame (108 KB), too few to be the cause.
  70.5 ms at 7,500 draws (fit), against 66.8-68.4 in earlier level 3 runs and 68.4-74.1 in
  level 1 runs: run-to-run spread (~4 ms) is as large as level 3's gain, so the gain itself
  is not shown. Meanwhile the submitting thread still spends ~58 ms a frame, ~27 ms of the
  guards' lock waited at watch.rs:2675 and ~22 ms of texture refreshes asking the watch.

This is the unified-memory cost: the layer keeps title memory in sync between RAM and VRAM.
The large fix is to keep title memory on the card and copy back only pages the CPU touches.

### Profile of the submitting thread (30 November, afternoon)

- `VICTORY_PROFILE` exists only in the diag build (`cargo build --profile diag -p victory
  --features diagnostics`, `target\diag`); the release build ignores it. It writes its file
  only at its end time, so keep the window short (`45,150,10,<file>`). Unwinding every
  sampled thread crashed the title twice (`RtlVirtualUnwind`, access at address 5, while
  `SFH_HRT_IG5_REPLACE_STEPS` prestreamed): it now walks only victory.exe, ntdll, kernel32,
  kernelbase and win32u frames. Symbolize with the exe/pdb of that run (scratchpad `sym`),
  not a rebuilt one.
- Submitting thread, ~6,900 samples: 13 % idle in `Lane::serve` (nothing submitted),
  58 % in `Host::submit` (of it ~10 % waiting for the `wide` helpers, 5 % `NtGetWriteWatch`,
  4 % the sweep), ~20 % in amdxc64/D3D12Core (callers not walked). No single hot function.
- The sweep's slot eviction looked over every slot of every heap each second
  (`evictable_slots`, ~26 ms): now once every 4 s (`VICTORY_SLOT_EVICT_EVERY_MS`). Not measured.
- `MakeResident` + mapped waits during play: ~110 a second, ~0.65 ms each (~70 ms a
  second over the threads that make memory). The "new memory waited for" line now names
  the lines that waited, to pick what to pool or enqueue (`EnqueueMakeResident`) next.
- `VICTORY_LANE_CORE=1` + `VICTORY_JOIN_BARRIERS=1`: 66.4 ms at 7,500 draws (63.7 before),
  barrier calls only 268 -> 237 a frame: no gain, both stay off. `VICTORY_WAIT_SPIN=300`:
  67.5 (14 points): no gain.
- The three title crashes of the day (port 5 run and two profile runs) all had
  `SFH_HRT_IG5_REPLACE_STEPS` prestreaming; port 5 may not have been the cause.
- After ~10 runs the PC's commit stood at 108.7 GB of 131 with every game closed and no
  process holding it (a graphics driver restart freed nothing); the next run died with
  "memory allocation failed" (error 1455). Check commit before and after one run after a
  restart: if each run leaves gigabytes behind, that is a bug of ours to fix first.
  **Found and fixed (157c6c0a):** after a restart each run left ~4 GB of commit (other than
  processes) behind. A probe (16 SEC_COMMIT sections of 64 MiB, process ended) showed
  `OpenExistingHeapFromFileMapping` leaks the whole section's commit, released heap or not;
  opening the same section through a mapped view by address (`OpenExistingHeapFromAddress1`)
  leaks nothing. The pool's ~63 sections are now opened that way (`VICTORY_SECTION_VIEW=0`:
  as before). Run after it: commit other than processes 17,039 MB before, 17,036 after.
- Card buffers of one recording pooled (c112013f, `VICTORY_UAV_POOL`): placed constants
  ~4 a frame taken again, none made new. The ~12,000 other `uav_buffer` waits a run are
  `victory-ahead` making 64 KiB buffers ahead on its own low-priority thread (by design).
- **Run of 30 November 15:00 (evict every 4 s + UAV pool + section view): 59.7 ms at 7,500
  draws, 65.1 at 9,000 (48 points)**, against 63.7 / 68.8 for ports 1+2 alone; no crash.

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

### 30 November, evening: lights and foxhound's submission split

- **Shadow rays without structures occluded** (593531c0, port of VIctory-NVIDIA 8e53c2c5,
  stasadance; on): with RT off, `CS_RaytraceShadows*` rays that missed counted as lit, a grid of
  white dots in the shade ("puricei"). The owner: "the game looks better".
- **RT on:** 94.8 ms at 7,500 draws, ~94 at 9,000 (19 points, ~11 fps), against 59.7 / 65.1
  off; fine outdoors, indoors a white haze with star glare and rainbow streaks. The air bound
  now holds with the builder (c63cfaed, `VICTORY_RT_AIR`); not run yet.
- **`VICTORY_SUBMIT_SPLIT=1` + `VICTORY_OFF_LINE=1`** (Biskwit's, via VIctory-NVIDIA, the reason
  foxhound v0.8.2 is called fastest; picked as 7c0c2090..de437fb8, off by default), with
  `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1`: 68.0 ms at 7,500 draws (14 points) against 59.7.
  The sender took ~19.6 submissions a frame but worked only 0.5 ms of them; the submitting
  thread stayed at 52-57 ms. No gain here: stays off.
- VIctory-NVIDIA main is 1,953 commits ahead of this tree's base.
- **ReBAR on the RX 9070 XT** (`VICTORY_WC_BAR=1 VICTORY_WINDOWS_BAR_MB=1024`, RT off, run of
  30 November 17:47): GPU upload heaps supported, write-combined buffers placed there, but the
  picture flashed white, then went black, and the title ended; copies stayed ~17 ms a frame
  (57-75 ms frames). Not usable here: stays off.
- **RT, all fixes on** (Whiplash's three, `VICTORY_RT_FLOOR`, dust knee; 69e6736b defaults):
  indoors right, no haze or specks, ~76-96 ms a frame at 6,500-8,000 draws; some RT grain.

### 30 November, night: RAM, other forks, the safehouse crash

- **The PC's RAM ran at 2133 MHz** (G.Skill F4-3600C18, XMP off; eikkapine's panel showed it).
  At 3200 (set by the owner in the BIOS): ray tracing on, porch toward the street ~8,500
  draws, median 77.5 -> 64.2 / 58.9 / 63.1 ms in three runs (~13 -> ~16 fps). The biggest gain
  of the day, no code. The kit is rated 3600.
- **Forks compared with ray tracing at 3200** (porch, same ~8,500 draws, still 60 s):
  zmeurica ~59-64 ms; eikkapine/victory-amd (its launcher's settings without its 1024 px
  texture cap, the title's own upscaler) ~68 ms with 190-340 ms stalls while it still built
  pipelines; VIctory-NVIDIA main (c71899d9) 6.5 s a frame while it built ~960 pipelines on an
  empty cache (not measurable without `victory warm`); foxhound crashed at 40 s.
- `VICTORY_TEXTURE_WIDE` (big textures hashed/read on several threads): slower in a
  controlled A/B (kitchen 75.4 vs 73.1, porch 83.7 vs 77.5 ms), off.
- **The safehouse crash** (`SFH_HRT_IG5_REPLACE_STEPS` streaming in, first minute after the
  save loads; here three times, eikkapine once, foxhound once elsewhere): the title stops
  drawing for ~30 s, then ends itself on purpose at title+0x23cf683, `mov dword [0],
  0x4d8bd421` (its fatal path, a watchdog). `stalls.log` (47844e12) now records every
  thread's stack after 8 s without a frame; not caught yet (two clean runs at 3200).

## Profile of the porch (2 December, diagnostics build, Series S, RT on, ~8,400 draws, ~75-80 ms)

`VICTORY_PROFILE`, two 30 s windows on the porch (`target/prof/p150.txt`, `p180.txt`, frames
named with the PDB):

- The process is CPU-bound as a whole: its threads used ~250 s of CPU in 30 s, ~8 cores busy all
  the time on an 8-core Ryzen 7 5800XT. No single thread is the limit any more: the submitting
  thread is 23 % of its samples waiting for work, the list-translating threads ~half of theirs.
- The six list-translating threads take ~49 % of all CPU (~20 s each of 30). Half of theirs is one
  call: `State::bind` → `State::tables` (draw.rs:2391), the descriptor tables of each draw
  (8,653 tables, 72,452 slots made a frame; 7,368 found already made in the list); inside it
  `readable` (16.7 %), `make_listed` (14.4 %), the dynamic slots.
- The submitting thread: write-watch askings (`ask_rest`, `ask_run`) ~13 % of it, waits for the
  helper threads of wide refreshes ~10 %.
- A title thread spends ~20 % of its time in our audio: `XApuEnqueueCommand` decoding Opus
  (17.6 %) and the DSP convolver (4.2 %), inline.

Biggest lever: the descriptor tables, made anew every frame for a scene that hardly changes.
A table whose records are the same as last frame's could keep its slots and be reused.

### The two fixes from the porch profile, measured (2 December 01:00, release, Series S, RT on)

The buffer map's remembered answers kept until a buffer goes (`VICTORY_FOUND_ON_GONE`) and the
placed-texture map under a readers' lock, against the run of 00:38 (same build otherwise):
kitchen 61.3 -> 58.6 ms (prep 45.7 -> 44.3), porch 71.2 -> 69.9 ms (prep 47.5 -> 48.3), medians
of 9-13 seconds. A small gain at most, inside what two runs differ by.

### Port 5 tried again (2 December 01:04): much worse

`VICTORY_PORT_CBV=1`: 1,499 tables' constant buffers a frame read in place (553 KB not copied),
98 copied as before; the player found it so slow at once that the run was stopped in the loading
(frames of 318 ms at 10,600 draws while shaders were translated again for it). Stays off, as
Whiplash measured (~30 ms slower in the city).

## Second porch profile and what came of it (2 December, 01:30-01:52 UTC)

Diagnostics build (`target/diag`), `VICTORY_PROFILE` 30 s windows, `target/prof2/p90.txt`
(kitchen) and `p120.txt` (porch). The frame is the submitting thread's: the title waits for it at
the present (~20 ms a frame), it worked ~58 ms of a ~68 ms porch frame and stood ~8 ms waiting
for lists not translated yet. The card was idle ~30 ms a frame behind it.

The submitting thread on the porch, share of its samples:
- 10.7 % `let_go_idle` -> `slot_evict` (`VICTORY_SLOT_EVICT=1`, the card over its line): the look
  over the view heap's two million slots, a lock each and SipHash, ~100 ms once a second. Fixed
  (e4ef04c0): the look in parts on the kept threads, `AddressHash`. "Heaps' records and what is
  swept" 5.6 -> 2.8-3.7 ms a frame.
- 12.8 % `GetWriteWatch` (`ask_rest`, `ask_run`): the kernel resetting the pages the title wrote.
- 8.1 % waiting in `shadow::wide` for the kept threads (refreshes, textures, fills); the eight
  `victory-wide-*` threads themselves were idle 94.7 % of the time.
- 12.5 % idle in `Lane::serve` (lists not translated yet).
- 1.3 % the guards' lock (`guards`, watch.rs:2285). The 15-24 ms a frame "waited for the guards'
  lock" are summed over all threads; it is held ~4 ms a frame.

The six list threads (`victory-list-*`): ~87 % busy, 378-396 ms of translation a frame on six
threads. `shadow::lookup` 8.8 %, `keep_ref` 5 % (cold slot lines), `make_twinned` 4.5 %,
`memory::ready` 3.4 % (its mutex), the dynamic slots' lock 0.8 %, D3D12/driver ~24 %. The
placed-texture write lock (2.2 %) is a diagnostics-build effect: release builds read first and
remember per thread (4606fe71).

Tried and dropped: `VICTORY_ASK_FIRST=1` with `VICTORY_WAIT_SPIN=300` made the submitting
thread slower (write watch 9.4 -> 12.3 ms, refreshes 16.5 -> 19.1 ms, worked 58.4 -> 67.8 ms a
frame). Both stay off.

Measured, release, Series S, RT on, medians by draw band, against the run of 00:59 UTC:

| run | kitchen | porch |
|---|---|---|
| 00:59 (before) | 58.6 ms | 70.0 ms |
| 01:22, list-thread fixes (4606fe71) | 57.3 (3 s) | 68.25 |
| 01:39, + slot eviction fix, `ASK_FIRST` + `WAIT_SPIN` | 57.6 | 67.7 |
| 01:46, both fixes, no switches | 54.65 | 67.0 |

What is left on the submitting thread (porch, 01:46): 9.8 ms write watch, 16.5 ms refreshes
(15,037 a frame, 14,113 known to copy nothing), 6.2 copies and fills, 4.1 copies in the card's
memory, 2.8 heaps' records and sweep; and 5.2 ms waiting for the list threads.

### Refresh flushes on the submitting thread, buffer answers per copy, two foxhound ports (2 December)

- 02:03 UTC, `VICTORY_REFRESH_HERE` + `VICTORY_FOUND_PER_COPY` (d2cb3aaa): kitchen 54.35 ms, porch
  68.45 ms (preparing 46.95 -> 52.15): doing the flushes on the submitting thread was slower;
  `VICTORY_REFRESH_HERE` is off unless `1` since (21a18f40).
- 12:22 UTC, `VICTORY_FOUND_PER_COPY` on, plus from foxhound (00cf9baa) `VICTORY_LOCK_TRIM` and the
  refreshes ahead of a write sifted on the calling thread: kitchen **50.5 ms** (preparing 37.85),
  porch **60.5 ms** (preparing 41.2). Against the morning's 58.6 / 70.0 ms: +16 % fps in both.
  On the porch the submitting thread worked 49.6 ms a frame (was 59.3), refreshes 14.1 ms (16.5),
  write watch 9.0 ms; the list threads 336 ms a frame on six (was 378), and the submitting thread
  waited 7.8 ms for lists not translated yet; the card idle behind us 21.5 ms (28.8).

Other repositories looked at the same day: VIctory-RDNA (XaviFortes) has ports 6 and 7 and table
sharing, but its sources are far from ours (watch.rs ~4,700 lines apart), its numbers are from a
24-thread CPU, and its default launcher runs frame generation; not used. VIctory-xmem (lobomfz)
reaches ~44 fps (Series X, 1080p, ray tracing off, Ryzen 9 5950X) on Linux with a patched RADV that
maps title memory straight into the card: no copies, refreshes or write watch; not possible with
the closed Windows driver (the Windows equivalent is a Vulkan backend with
VK_EXT_external_memory_host, docs/rodie/vkprobe).

### KeptSlot tried and reverted; how much runs differ (2 December, 12:36 and 12:43 UTC)

The view heap's slots holding their resource as one atomic pointer (8455c32f, reverted in
6fb20a65): two runs, kitchen 54.8 / 53.2 ms, porch 65.75 / 61.8 ms, list threads 6.23 / 5.97 us a
call, against one run without it at 50.5 / 60.5 ms and 5.76 us. No gain shown.

The same build twice differed by ~4 ms on the porch, and the submitting thread's refreshes moved
by ~2.7 ms between runs although nothing on that path changed: a change worth 1-2 % cannot be
judged from one run each way. Such changes go behind `crate::toggled!` switches and are compared
inside one run of a diagnostics build with `VICTORY_AB` (the switch flipped by phase, same scene).
