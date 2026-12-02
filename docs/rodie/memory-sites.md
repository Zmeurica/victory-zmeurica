# Rodie: where the copied title memory comes from

Run of 30 November 2026 23:00 (`VICTORY_RODIE_TRACE=1`, RX 9070 XT, ray tracing on,
Jason's house, the kitchen and the porch). Title memory the layer copied to the card,
by the title's code that made the buffer (the title image's first two return addresses
past the shared helper every buffer is made through), mean over 128 lines:

| Site (title image offsets, build `b99f876b…`) | MB a frame | Buffers made | MB made | Notes |
|---|---|---|---|---|
| no buffer: windows of title memory | **11.3** | – | – | memory the title hands the GPU by address; attribute to its `XMem*` allocation next |
| `+0x6dd8b <- +0x131a2ab` | **4.9** | 128 | 344 | big buffers (~2.7 MB each), few refreshes (~17 a frame) |
| `+0x6dd8b <- +0x6ebb35` | **2.9** | 450 | 214 | ~330 refreshes a frame: rewritten every frame (ring-like) |
| `+0x6dd8b <- +0xad0b5c` | **1.9** | 2,903 | 21 | many small buffers |
| `+0x6dd8b <- +0xb694cf` | 0.0 | 24 | 2 | |
| `+0x1e86853 <- +0x5c5ffc6` | 0.0 | 1 | 174 | the 32-bit graphics heap: renderer port 1 already uses it in place |

`+0x6dd8b` is the title's common buffer-creation helper (every buffer passes through it);
the callers behind it are the allocators.

## Next, for reverse engineering

For `+0x131a2ab`, `+0x6ebb35` and `+0xad0b5c` (return addresses: the call is just before):
which allocator each belongs to, the memory it takes (heap, attributes, size classes),
how the title writes the buffers afterwards (CPU every frame, once, or by the GPU), and
which fence or event the title waits on before rewriting them. A port gives that
allocator memory the card uses in place and makes those waits follow the card's real
completion.

## The windows: the title's 16 GB GPU address space (run of 30 November 23:17)

Copied windows by the allocation they lie in (mean over 123 lines):

| Allocation (title sites) | Region | MB a frame |
|---|---|---|
| `+0x1e1d03e <- +0x1e0a375` | `0x500000000 + 0x400000000` (16 GB, protection 0x801, kind 0x42000, flags 0x3) | **26.0** |
| `+0x1e1d4db <- +0x1e0a375` | `0x948a00000 + 0x4fd00000` (1,277 MB) | 0.2 |
| `+0x1e1d186 <- +0x1e0a375` | `0x900000000 + 0x48a00000` (1,162 MB) | 0.07 |

The 16 GB region is a reservation; its pages come from the physical pool through the
title's page-mapping copies (`CopyPageMappings`: ~2,300 a second noted, none through
`XMemMapPhysicalPages`), each page where the title's GPU page table puts it. The in-place
pool cannot place windows there (8,172 turned down: "view memory or not one run of a
section"), so they are copied, refreshed and watched: most of the frame's copying.

What a port needs, from reverse engineering around `+0x1e0a375` / `+0x1e1d03e`: the
title's GPU virtual-memory manager — how it picks pages for a range of the 16 GB space
and when it issues the page-mapping copies. If it took physical pages that follow one
another in one section for each range (as `xmem` already does for calls of up to 256 MB
under port 1), the in-place pool could open those ranges as they are and the copies would
go. Tile mappings into heaps opened from memory remove the device, so mirroring the title's
page table with D3D12 tiled resources over those heaps is not an option.

## How the 16 GB space gets its pages (run of 30 November 23:35)

`CopyPageMappingsBatchX` per frame while walking and driving: 3-30 batches, **no ranges of
pool pages (kind 0)**; every page comes alone (kind 1, one page) — 12 to 102 pages a frame
— or is unmapped (kind 2, 1-75 pages). Consecutive single pages are mostly not consecutive
in the pool: e.g. 102 pages with 61 breaks (runs of ~1.7 pages). The title manages this
space as a tile pool (64 KiB pages picked from a free list), as a virtual texture or sparse
resource system does.

So no in-layer trick makes these windows "one run of a section", and the copies of them
(~26 MB a frame) stay as long as the layer mirrors title memory.

## The port this calls for (port 6, design)

Map the title's 16 GB GPU space the PC way: one D3D12 reserved (tiled) buffer over
`0x500000000 + 16 GB`, its tiles in heaps of the card's own memory (normal heaps, which may
take tile mappings). The title's page-mapping copies become `UpdateTileMappings` of that
buffer; a pool page is uploaded into its tile when it is mapped (the moment the console's
GPU starts to see it), ~60-100 pages = 4-6 MB a frame on this route, against ~26 MB of
refreshes now. Views and windows in that space become views of the reserved buffer.
Open questions before coding:
- does the title's CPU write pool pages after mapping them (then those writes need the
  page uploaded again, which the guards can tell), or only before;
- what the GPU writes there (render targets, compute outputs) and who reads it back;
- D3D12 limits: a 16 GB reserved buffer and the tile-mapping call rate.

## Are the pages written after they are mapped? Yes (run of 30 November 23:46)

Window copies per frame by how long ago their page was mapped (walking and driving):

| Page mapped | MB copied a frame |
|---|---|
| this frame or the last | 0.0-0.1 |
| 2-30 frames ago | 0.0-0.6 |
| **longer ago** | **4.9-16.9** (71-174 refreshes) |
| never by a page-mapping copy | 0.8-1.7 |

The copies are not of pages arriving: they are of pages the title keeps writing long after
it mapped them — per-frame data living in the tile pool. So port 6 as designed (upload a
page once, when it is mapped) would not remove them. What removes them is the writers
writing where the card reads: the next step is to name the title code that writes these
pages (the guards' write faults carry the writer's address).

## Who writes the 16 GB space's pages (run of 1 December 00:01)

Guard write faults by the writing instruction showed none in the 16 GB space: the CPU does
not write those addresses (they are an alias of the pool's pages); it writes the pool's own
mapping, which the write watch follows (no faulting instruction to name). Naming the
writers needs the pool's pages guarded, or the title's code read in IDA around its
streaming (`title+0xf2c470`) and per-frame upload paths.

## The functions behind the sites, from the executable's unwind table (1 December)

Without IDA: the image's exception directory (`.pdata`, one entry per function with its
start, end and unwind data, chained parts followed to the function's first) maps every
return address the trace logged to the function it lies in, and a scan of the code for
`call rel32` gives each function's direct callers. Offsets for build `b99f876b…`.

| What | Function | Notes |
|---|---|---|
| buffer sites +0x131a2ab, +0x6ebb35, +0xad0b5c, (+0xb694cf) | +0x131a270 (71 bytes), +0x6ebaa0, +0xad0ad0, +0xb69420 | the four allocators; each calls +0x4ec54f0 |
| +0x4ec54f0 | a 5-byte jump (`e9 rel32`) to +0x6dc20 | 7 direct callers: +0x6ebb30 +0xad0b57 +0xb694ca +0x131a2a6 +0x131a2b0 +0x2478058 +0x4ec5491 |
| +0x6dc20 (574 bytes) | **the title's buffer creation** | holds the common path +0x6dd8b every copied buffer was made through; starts `push r15; push r14; push rsi; push rdi; push rbp; push rbx; sub rsp, 0x98` (15 bytes, nothing relative: hookable) |
| +0x5f3fcc0 | an import thunk (`jmp [rip+…]`) | the allocators' call into the platform's allocation |
| the 16 GB tile pool's reservation (+0x1e1d03e) | +0x1e1cf60 (1,677 bytes) | called from +0x1e0a320 |
| port 1's heap (`XMemVirtualAlloc`, +0x1e86440) | +0x1e86440 (1,200 bytes) | one caller, +0x5c5ffc1 |

So all the buffers the layer copies each frame are made by one function, +0x6dc20, which
makes it the first hook target of the dynamic-buffers port. Before replacing it, its
contract is watched: `VICTORY_RODIE_SPY_BUFFERS=<n>` (`apps/victory/src/rodie.rs`) hooks it
with a spy that logs its first `n` calls (the register arguments, 64 bytes at each pointer,
what it returned and the 64 bytes there) and runs the title's own function unchanged. The
spy passes eight arguments through (four registers, four stack slots), which covers the
function if it takes eight or fewer.

### What the spy saw (run of 1 December 11:48, `VICTORY_RODIE_SPY_BUFFERS=200`)

The hook installed and the title ran through it unchanged. The 200 calls watched all came
in the first 5 seconds (85 MB of buffers), and the contract they show is:

- `rcx`: the buffer object. `+0x00` its class's table (three classes seen); `+0x08` what it
  describes, `count: u32, stride: u16, kind: u16`; `+0x10` flags, bit 2 set once it is
  made; after the call `+0x18` its GPU address and `+0x38` its CPU address.
- `rdx`: the initial contents, `{ pointer, bytes }` (`bytes = count * stride` every time it
  is given; zero when the buffer starts empty, 115 of the 200).
- `r8`: the alignment (the stride, 198 of 200).
- `r9b`: one flag (the rest of `r9` is whatever was there).
- Returns `al` = 1 (made).

Where the memory goes: GPU addresses 0x948a00000-0x9666xxxxx, handed out in order (a bump
pool of the title's own: each next buffer starts where the last ended, aligned). The CPU
address is the same, except for small buffers of kinds `0x0004` and `0x0104`, whose CPU
copy lies at 0x1d2dxxxx, in port 1's 32-bit heap (already in place).

By kind: `0x0088` 46 buffers 63 MB (one of 45 MB, one of 5.4 MB of 36-byte records),
`0x0008` 50 buffers 18.8 MB (3.3 MB given contents, 2.5 MB rings of 16-byte records), the
rest small (constants, index and vertex lists of a few KB).

So the buffers copied every frame are made once, at the start, and rewritten afterwards:
the port does not have to replace their making, only learn of it. Next: the spy's buffers
joined with the trace's per-frame copies (`VICTORY_RODIE_TRACE=1`, by address), to name
the kinds that are rewritten each frame, then the port gives those kinds memory the card
reads in place, as port 1 does for its heap.

### The copies by the kind the title gave the buffer (run of 1 December 14:47)

`VICTORY_RODIE_SPY_BUFFERS=20 VICTORY_RODIE_TRACE=1`: every buffer the title's creation
makes is told to the trace with its kind, and each copy counted to the kind it lies in. In
the house (camera moved, a walk outside), per frame:

| Kind | Copied per frame | Buffers made | Made in all |
|---|---|---|---|
| `0x0009` | 14-33 MB (46 at a streaming spike) | ~1,000 a second, all the time | 5.2 GB by 3 minutes |
| `0x0088` | 9.5-11.5 MB | 476, at the start | 489 MB |
| `0x0008` | 2.2-3.5 MB | ~240,000 | 1.1 GB |
| `0x0108` | 1.8-2.2 MB | ~3,000 | 22 MB |
| `0x0080` | 0.9-1.3 MB | 3 | 40 MB |
| none of the creation's | 1-2.5 MB | | |

`0x0009` is the "windows": the copies of the 16 GB tile pool (0x500000000) that no buffer
of the layer's covers (20.9 MB in the same lines) are this kind's buffers. The title makes
them all the time, short-lived, in the pool's pages, through the same function: so the
creation function is where a port learns of them as they are made. `0x0088` is the two
big sites of the earlier ranking (+0x131a2ab, +0x6ebb35): long-lived, rewritten every frame.

Next: who asks for `0x0009` buffers and whether they come with contents (the spy now keeps
per kind its callers, contents given and address range: a line every 50,000 calls).

### Who asks for them (run of 1 December 14:52, the spy's tallies after 400,000 calls)

| Kind | Calls | Made | Given contents | Asked by |
|---|---|---|---|---|
| `0x0009` | 159,809 | 5.2 GB | 23 | +0x4ec5496 (159,758), +0xb694cf (51) |
| `0x0008` | 213,697 | 1.2 GB | 5,921 | +0x4ec5496 (161,999), +0xad0b5c (51,698) |
| `0x0088` | 498 | 483 MB | 104 | +0x6ebb35 (373), +0x131a2ab (125) |
| `0x0108` | 4,049 | 22 MB | 4,031 | +0xad0b5c |

+0x4ec5496 lies in +0x4ec5430 (185 bytes: `push rsi; push rdi; sub rsp, 0x48; mov rsi, rcx;
call …; lea rax, [rip+…]; mov [rsi], rax; …` — an object's constructor: it sets the class
table, then makes the buffer). Nearly all `0x0009` buffers are made empty (23 of 160,000
given contents): the title writes them after making them, in the tile pool, and the layer
then finds the writes and copies them. That is the port: a `0x0009` buffer made by the
creation function gets memory the card reads where it is, so its writes need no copy.

## The pool port (`VICTORY_RODIE_POOL=1`, off; 1 December)

Port 1's way, for the 16 GB tile pool space: title memory there (windows and title buffers)
is used in place instead of copied. The heaps are opened on the pool's section (its
physical pages, 64 MB parts through views of ours), not on the space's addresses: a
window in one or more pages that follow one another in the section is a buffer placed at
their offset in that part's heap, so the card reads the bytes the title's CPU writes, where
it writes them. A page the title maps elsewhere lets go of what was in place over the old
address (`title_memory_freeing`, as for port 1); the heap stays, the same memory.

What to watch in game: whether windows there are placed (port 1's line counts regions and
buffers, and why any were refused: "pool space not one stretch of a section" is a window
over scattered pages), what the frame and the submitting thread gain, and the risk known
from level 3 in place — memory the title rewrites before the card has read the frame
(flickering or wrong geometry, glass).

The constructor +0x4ec5430 has 4 direct callers: +0x213e622, +0x2477f58, +0x4ec5398,
+0x4ec59e8.

## Lengths from the title (`VICTORY_RODIE_LENGTHS=1`, off; 1 December)

Run of 15:09 with the pool port: windows of the pool space are 6 MB asks over scattered
pages (4,600 refused whole); the layer's own placing in part already put 4,132 of them
in place (857 MB). What stays copied is mostly asks with no length (root views): placing
those in part is off since the stretched triangles of 30 November, because the layer
could only guess how far such a view reads.

The title knows: every buffer it makes goes through its creation function, which rodie's
hook watches. With the switch, the hook tells every buffer made (start, length, kind) to
a table (`crate::rodie`; a buffer made over older ones takes their place, as the title
reuses its pools), and an ask with no length inside such a buffer is given that buffer's
end (`shadow::loose_sized`, buffers up to 4 MiB): a sized ask like any other, placed in
part where its pages allow. The frame-rate line says how many asks were given a length
and how many found no buffer.

## Can the card tile-map the pool? Tested on the RX 9070 XT (1 December)

`VICTORY_TEST_CARD=1 cargo test -p victory-gpu --lib card_tile -- --nocapture --test-threads=1`
(skipped without the switch). A reserved buffer of 16 tiles, tiles mapped to pages 5, 2,
7, 5 of a heap (scattered, out of order, one page twice), then a remap:

| Heap | Tile mappings | Card reads the pages | CPU write seen by the card | Card write seen by the CPU |
|---|---|---|---|---|
| opened on a committed section (`OpenExistingHeapFromFileMapping`) | **refused, device removed** (`DXGI_ERROR_INVALID_CALL`) | | | |
| opened on a view of a reserved section (`OpenExistingHeapFromAddress1`, how the pool is made) | **refused, device removed** | | | |
| default heap, card memory (control) | taken | right | | |
| custom heap in the PC's memory, write-back, L0, made by the card | taken | right | yes | yes |

So the inherited note holds on AMD too: heaps opened on the PC's memory (shared, cross-adapter)
cannot be tile-mapped; it is the runtime refusing the call, not the driver failing. But a heap
the card makes in the PC's memory can be, and the CPU and the card see each other's writes
through it. The way to a pool port with no copies is then the other way round: the title's
pool lives in such a heap from the start (its CPU address the heap's mapping), and each
`CopyPageMappings` becomes `UpdateTileMappings` on one reserved buffer over the 16 GB space.

What that needs, to be checked before building it:
1. how the pool's own CPU mapping is placed: a D3D12 heap's mapping is at an address the
   driver chooses, so the title must take the address it is given (or xmem must be able to
   hand it that one);
2. that the title's CPU never touches the 16 GB space itself (a D3D12 heap cannot be mapped a
   second time at other addresses): the guard faults found no writes there; reads are not
   known yet.

### The two conditions, checked (1 December)

2. **The title's CPU never touches the 16 GB space: holds.** xmem keeps the space's
   page aliases in its books alone (`VICTORY_SOFT_VIEWS`) and makes a real view only when
   something touches one. Over three runs (14:52, 15:09, 15:19; 23-55 lines of 10 s each):
   0 touches by the title's code; 1-3 a run by other code, all at 0x55b9f0000 from code
   at 0x7ffbff1bdafb (not the title image: to be named; a port would serve those few
   touches another way). All the reading there is ours: ~650 MB a second "of the GPU side
   served from the pages", the copies themselves.
1. **The pool's CPU address: not settled.** Allocations with no address of the title's
   are placed by xmem (`VirtualAlloc2` within the range the title's flags allow, 40 bits
   for its GPU heaps), so the title does take what it is given; a D3D12 heap's mapping
   would also have to be under 1 TiB. But which memory the pool is was never logged: the
   regions it could be are the placeholders of physical pages (3,977 MB at 0xa7e000000,
   1,795 MB at 0xb8a420000) or the committed 1,277 MB at 0x948a00000. If it is physical
   pages, each page must be mapped by the title at one CPU address only, in order (a
   D3D12 heap page has one). `CopyPageMappings` now logs its pool once per pool; one short
   run says which it is.

### The pool, counted (run of 1 December 15:43, `VICTORY_RODIE_CENSUS=1`)

The pool is the 3,977 MB of physical pages at 0xa7e000000 (63,632 pages of 64 KiB, flags
0x23, placed by xmem; the same address every run). Over three minutes, every minute:
63,632 pages mapped (all of it), from 63 sections, in order inside each; **0** physical
pages shown twice in it; **0** of its pages mapped by the CPU anywhere else; the only other
mappings of them are the GPU's aliases in the 16 GB spaces (11,000-67,000), which tile
mappings replace. So the pool can be one heap, page `i` of the heap at the pool's page `i`.

### One heap the size of the pool, on the card (`card_one_heap_the_size_of_the_title_page_pool`)

A custom heap of 0xf8900000 bytes in the PC's memory (write-back, L0): made in 0.25 s, one
buffer over all of it mapped for the CPU, a reserved buffer of 16 GB tile-mapped from its
last pages (to the 16 GB buffer's last tile too): the card reads them right. **But the CPU
mapping is at 0x186fff10000, above 1 TiB**, and xmem gives the title's GPU memory 40 bits
(its ray tracing loads through raw 40-bit addresses). The card never reads the pool at its
own addresses (no window there in the traces: it reads the 16 GB aliases), so the pool
above 1 TiB may be fine; whether the title itself takes it there is tried with
`VICTORY_RODIE_POOL_HIGH=1` (xmem places only the pool above 1 TiB).

### The title takes its pool above 1 TiB (run of 1 December 15:50, `VICTORY_RODIE_POOL_HIGH=1`)

The pool at 0x1eabb1d0000 (~2 TiB): the title used it for its page mappings, played five
minutes and closed by itself, no crash, ray tracing on; the census the same as at
0xa7e000000 (all 63,632 pages mapped, none twice, none mapped elsewhere by the CPU).
Frame times as before (52.3 ms at 5,000-5,700 draws, 65.9 ms at 7,800-8,800): the switch
changes only where the pool is. Every condition of the tile-pool port holds.

## The tile-pool port, the plan

1. **The pool is one D3D12 heap.** A custom heap of the pool's size in the PC's memory
   (write-back, L0), one buffer over it mapped once: xmem gives that mapping to the title as
   its pool (the allocation of 0xf8900000 bytes, flags 0x23). The title's
   `XMemMapPhysicalPages` into the pool are kept in the books only: page `i` of the pool is
   page `i` of the heap (the census: each pool page its own, nowhere else).
2. **The 16 GB spaces are reserved buffers.** Each `CopyPageMappings` range becomes
   `UpdateTileMappings` on the queue, pool page index for pool page index (kind 0 runs, kind
   1 one page repeated, kind 2 unmapped as NULL tiles), ordered with the submissions as the
   remaps are now (`land_before_remap`).
3. **Addresses there are the reserved buffer's.** A title GPU address in a 16 GB space is
   the reserved buffer's address plus its offset: no window, no copy, no write watch, no
   page aliases (xmem's soft views of those pages never made).
4. The few touches of other code there (1-3 a run) are served from the heap through the books.

Behind `VICTORY_RODIE_TILEPOOL=1`, off, then a controlled A/B and the pictures.

## The tile-pool port, built (`VICTORY_RODIE_TILEPOOL=1`, off; 1 December)

- `crate::tilepool` (victory-gpu): the pool's heap (custom, write-back, L0) and one buffer
  over it mapped once; a reserved buffer of 16 GB per tiled space (0x100000000, 0x500000000),
  made at its first use; `map` turns a `CopyPageMappings` batch into `UpdateTileMappings`
  (kind 0 a run of pool pages, kind 1 one page repeated, kind 2 NULL tiles), on the queue
  submissions go to (`Host::on_queue`), after the line of ours is drained (`before_sync`).
- xmem: the pool's allocation (0xf8900000 bytes, flags 0x23, no address asked) returns the
  heap's mapping; `XMemMapPhysicalPages` into it maps nothing: the books say which physical
  page each pool page is, and each section gets a redirect (`Section::redirect`): its pages
  that are in the pool have their bytes in the heap (`Section::window` answers there), so
  DirectStorage's writes, the GPU side's reads of textures through the 16 GB aliases and
  everything else that reaches physical pages meet the bytes the title writes. Bytes a page
  had before it was mapped into the pool are moved into the heap first.
- shadow: any ask or title buffer in a tiled space is that space's one in-place shadow
  (the reserved buffer, bias 0); never let go by a remap.
- Lines: the frame-rate line (tiles mapped, asks served) and xmem's 10-second line (pages
  mapped into the pool, pages that did not fit their section's place).

What can go wrong in the first run: the title freeing, splitting or protecting parts of its
pool (it is a heap's mapping now, not a reservation); CPU steps of ours that read title
memory through a 16 GB alias by faulting it in (they would read the section, not the heap:
1-3 a run before); queues other than the one tiles are mapped on reading the spaces before
the mapping lands.

### First run of the tile-pool port (1 December 17:06): broken

- The pool became the heap (at 0x260bfc90000), all 63,632 pages mapped into it, none out of
  place; 4,604 tile ranges mapped (4,169 tiles, 435 unmapped).
- **0 asks of title memory served by a space's reserved buffer**: the draws never reached
  `shadow::loose_sized` / the buffer entries for the 16 GB spaces; they find title memory
  there another way, still to be named.
- The intro movie **green**, the loading screen **black** with shapes only: the movie gate saw
  0 plane uploads (a run without the port: 1,406 in its first seconds). Bytes the title's
  CPU writes into the pool do not reach what the card shows.
- Then **device removed** (`DXGI_ERROR_INVALID_CALL`) after a submission of one list.
- Ruled out on the card since (`card_tilepool_map_calls_one_kind_at_a_time`,
  `card_heap_mapping_takes_page_protection`): every kind of tile mapping the port makes is
  taken (a run, one page repeated, NULL tiles, NULL with an offset past the heap); the heap's
  mapping is private memory that takes page protection and gives it back (the guards' way of
  seeing the title's writes can work there; write watch cannot, it is not watched memory).
- To name the invalid call: the D3D12 debug layer, which this system lacks (the Windows
  optional feature "Graphics Tools").

### Second run (1 December 16:17)

- The GPU side's reads of the 16 GB spaces all went through the books, from the heap (70 GB
  over the run, 14 MB asked of the books that they did not hold); one real fault into a
  host view, as in runs without the port. (The "faults made into host views" count of that
  build counts `materialize_for` calls in the spaces, most of which make nothing.)
- Why the movie was green: the guards watch views only (`watch::is_view`, `readable_view`:
  `MEM_MAPPED`), and the pool is now a heap's mapping, private memory: the title's writes to
  it were never seen, the movie's planes never uploaded again after the first. The pool's
  range now counts as a view for the guards (`tilepool::in_pool`); its pages take page
  protection (tested on the card).
- Device removed again (an invalid call), this time while textures picked by index were made
  ready. The D3D12 debug layer was still not on the system (`d3d12SDKLayers.dll` missing).

### Runs 4-8 (1 December 16:25-16:40): what removes the device, narrowed

- DRED (`VICTORY_D3D12_DRED=1`, diagnostics build): breadcrumbs empty: no list was running
  on the card when it went; the runtime refused a submission as invalid. The refused list held
  texture uploads from staging buffers that look ordinary.
- With the movie's planes now uploaded (1,508 noted in the first second, after the guards
  were told the pool is to be watched), the device still goes ~30-40 s in.
- **Not the tile mappings**: the same with `VICTORY_RODIE_TILEPOOL_NOMAP=1` (no tile mapped,
  no reserved buffer made). The cause is in the pool-as-heap part (xmem's books and section
  redirects, the guards on the heap's mapping, or something of the layer that still reaches
  the pool's pages through their sections).
- Not memory pressure: no eviction, the budgets far from their lines.
- The D3D12 debug layer could not be had: Graphics Tools left only `d3d10sdklayers.dll`;
  `d3d12SDKLayers.dll` from Microsoft's NuGet package (1.621.0 with its Agility runtime,
  and 1.616.1 against Windows' own runtime, whose `D3D12SDKVersion` is 616) both refused
  with "SDK component missing or mismatched" (0x887A002D) on this Windows build
  (26100.9818 runtime). The files were removed from `target/release` afterwards.
- The "POOL: the card reads a pooled texture's first level past the end of its piece" errors
  come from a diagnostics-only check; the runs without the port were release builds, so
  they are not yet known to be the port's.

### The device removal, named (run of 1 December 16:47, with the D3D12 debug layer)

Graphics Tools was not installed after all (`Get-WindowsCapability`: `NotPresent`); with it
installed (`Add-WindowsCapability`), `d3d12SDKLayers.dll` 10.0.26100.9818 matches Windows'
runtime and `VICTORY_D3D12_DEBUG=1` works. What it said, 9 ms after the first ask reached a
16 GB space's reserved buffer: `CreateShaderResourceView` of a raw view, FirstElement
127,139,840, NumElements 4,167,827,456: (127,139,840 + 4,167,827,456) × 4 bytes = 16 GB, a view
with no length of its own reaching to the end of the one shadow of the whole space; refused,
and the device removed for it. So the space's shadows are now 64 MiB parts of the reserved
buffer (asks over several parts get one shadow of all of them, 1 GiB at most).

Also said, earlier, and not what removed the device: two transition barriers whose "before"
state (COPY_SOURCE) was not the resource's (RENDER_TARGET); to be checked without the port.

### Run of 1 December 16:51 (64 MiB shadows, debug layer on)

- The movie: its planes uploaded (~1,800 a second) and read through the books from the heap
  (86 GB over the run), and still green; the loading screen black. The bytes the title writes
  for them are not in the heap: a guess to check, the title maps pool pages at another
  address too for a moment (the census looked once a minute), where xmem shows the section,
  not the heap. Counted now (xmem's 10-second line, and said the first times).
- The device went again for a raw view, now at an offset of ~8.4 GB into a space's reserved
  buffer (FirstElement 2,111,592,088, NumElements 5,888): every limit it names is met, and it
  is refused all the same. So the reserved buffers are now of 4 GiB each (four to a 16 GB
  space); a tile range crossing from one to the next is cut there.

### The premise does not hold (run of 1 December 16:55)

The title maps its pool's pages at a second CPU address too: **62,860 of the 63,632 pages
also at 0x100000000 onwards** (the first 16 GB space, flags 0x21, protection read-write),
one page at a time with its own `XMemMapPhysicalPages`, in the pool's order. The census
counted every mapping in 0x100000000-0x900000000 as the GPU's aliases and so missed it: the
space at 0x500000000 is the GPU's (`CopyPageMappings`, books only, never touched by the CPU);
the one at 0x100000000 is the title's own second view of the pool, real host views of the
sections, and what the movie's decoder writes through (its planes then never reach the heap:
the green movie, the black loading screen).

A D3D12 heap has one CPU mapping, at the driver's address; the pool needs two (0xa7e000000 or
wherever it is placed, and 0x100000000), plus the GPU's tile mappings. A heap that can be
mapped at several CPU addresses (one opened on a section) cannot take tile mappings (removed
the device, tested). So the pool as one D3D12 heap cannot show the title's memory as the
title has it: **the tile-pool port, as designed, is shelved** (`VICTORY_RODIE_TILEPOOL`, off,
stays in the tree with its findings). What would still work is a sync of the second view into
the heap by write tracking, which brings back the copies the port was to remove.

Also learned on the way, of use elsewhere: with Graphics Tools installed the debug layer works
(`VICTORY_D3D12_DEBUG=1`, diagnostics build); views of reserved buffers must stay under 4 GiB of
offset; tile mappings into a heap the card makes in the PC's memory work, and its mapping
takes page protection.

## Vulkan can (tested on the RX 9070 XT, 1 December)

`docs/rodie/vkprobe` (its own crate: `cargo run --release` there): on Windows, AMD's Vulkan
driver (Vulkan 1.4) takes what D3D12 refused:

- a view of a section (as xmem makes the title's physical pages) imported as device memory
  (`VK_EXT_external_memory_host`, alignment 4 KiB; memory type HOST_VISIBLE | HOST_COHERENT);
- a 16 GB sparse buffer (sparse residency, 64 KiB pages) bound over it, pages scattered and
  one 8 GB in (`vkQueueBindSparse`);
- the card reads the pages right; a CPU write through a second view of the section is seen
  by the card; a card write is seen through both CPU views.

So with Vulkan the title's pool can stay xmem's sections (all the CPU views the title makes
keep working) and the 16 GB spaces be sparse buffers bound over imported views of them: the
tile-pool port without its premise. The layer's backend is D3D12, though; the ways to get
there:

1. vkd3d-proton (D3D12 on Vulkan) under the layer, on Windows, taught to take tile mappings
   into heaps opened from an address (it opens those with this same host import, and makes
   reserved resources sparse): what lobomfz/VIctory-xmem does on Linux with a patched RADV.
2. The layer's backend rewritten for Vulkan.

## vkd3d-proton on Windows (1 December)

Built from source in WSL (Ubuntu 24.04; MinGW-w64 GCC 13, meson 1.3.2; vkd3d-proton master
55a2e43, version 3.2.0, with `-Dc_args=-DPATHCCH_NONE=0` for Ubuntu's older MinGW headers;
DXVK master c5a1e63 for `dxgi.dll`, which presents for vkd3d-proton's queues). Its
`d3d12.dll` and `d3d12core.dll` beside a program make it the program's Direct3D 12: a D3D12
device over Vulkan on the RX 9070 XT (DXR 1.1, shader model up to 6.8).

The layer's tests on it (the DLLs beside the test program): 614 pass, 3 fail. **Every card
tile test passes, the one D3D12 refused included**: tile mappings of a reserved buffer into a
heap opened on a committed section and on a view of a reserved section (as xmem makes the
pool) are taken; the card reads the scattered pages; writes go both ways; a remap holds. The
three that fail read host descriptors' bytes as AMD's (vkd3d-proton's are its own), and one
expects a texture in the PC's memory to be refused (vkd3d-proton makes it).

So under vkd3d-proton the tile-pool port can be what it was first: the pool stays xmem's
sections, heaps opened on views of them, the 16 GB spaces reserved buffers tile-mapped onto
them, every CPU view of the title's left as it is. Next: the title on it (`target/vkd3d`:
victory.exe with the three DLLs beside it).

### The title on vkd3d-proton, first run (1 December 23:32)

`target/vkd3d/victory.exe play …` (the three DLLs beside it): the layer runs on vkd3d-proton.
The title reached its menu and its loading screen (DXVK's `dxgi.dll` presenting). Then, in the
safehouse's prestream (`SFH_HRT_IG5_REPLACE_STEPS`), 34 s with no frame, and the title's own
watchdog ended it: the submitting thread was in AMD's Vulkan driver (`amdvlk64.dll`) the whole
time, making pipelines, whose cache vkd3d-proton had empty on a first run. `victory warm`, run
from `target/vkd3d`, makes the 93,677 pipelines the title ever made into vkd3d-proton's and
the driver's caches before the next run.

### What stalls the title on vkd3d-proton (2 December, vkd3d-proton built with debug info)

The loading screen's stall, named with `x86_64-w64-mingw32-addr2line` on the stall watch's
`d3d12core.dll` frames (image base 0x1cad90000): a list-translating thread of ours waits at
`vkd3d_try_allocate_device_memory` (memory.c:1063), on `memory_info->budget_lock`, the lock of
vkd3d-proton's ReBAR budget; the texture lock it holds stops the other list threads. On this
card vkd3d-proton puts every UPLOAD heap in ReBAR memory ("HVV usage is allowed, using
DEVICE_LOCAL | HOST_COHERENT for UPLOAD"), so every upload allocation of the layer's goes
through that lock. Next: `VKD3D_CONFIG=no_upload_hvv` (UPLOAD heaps in the PC's memory, as on
Windows' own Direct3D 12). Also: the warm's pipelines are not taken by a run (the driver
compiles in play), the same with the profile warmed (Series X) and vkd3d-proton's own cache off.

### The title plays on vkd3d-proton (2 December 00:03)

With `VKD3D_CONFIG=no_upload_hvv` (UPLOAD heaps in the PC's memory) and
`VKD3D_SHADER_CACHE_PATH=0`, Series X profile: past the loading screen, into the house, played
until closed, no crash. Speed so far: 118-155 ms a frame in the house (6,800-10,400 draws), the
submitting thread 51-63 ms of it, copies 19-24 ms (31-38 MB); spikes of 400-500 ms (pipelines
still made in play: the warm's are not taken). No baseline yet of Windows' own Direct3D 12 on the
Series X profile to compare with; and the tile-pool port, what vkd3d-proton is for, not built on
it yet.

## The tile-pool port, mode 2 (`VICTORY_RODIE_TILEPOOL=2`; on vkd3d-proton; 2 December)

What the port was first meant to be, now that vkd3d-proton takes it: the pool stays xmem's
sections, every view the title makes of them (the pool, its second view at 0x100000000) as it
was; each section of the pool is opened as a heap through a view of ours (`open_section`, at
the first tile mapping that needs it); `CopyPageMappings` becomes tile mappings of the 4 GiB
reserved buffers onto those heaps, a run of pool pages cut where it crosses from one section to
the next. Where each pool page is comes from xmem's books (`xmem::tile_source`, given the GPU
side as `tilepool::use_page_source`), asked before the queue's lock is taken (`plan`), the
mappings made under it (`apply`). Title memory in the spaces is then the reserved buffers'
(64 MiB shadows), read and written by the card where the title's CPU writes it. Mode 1 (the
pool one heap of ours) stays, shelved.
