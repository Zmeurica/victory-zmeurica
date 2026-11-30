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
