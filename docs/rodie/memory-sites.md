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
