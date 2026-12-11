# Card copies of title memory (`VICTORY_UM_CARD_COPY_MB`)

## What holds the frame on NVIDIA

The title's memory is one space that its processor and its card both use. On
NVIDIA the layer (`nvidia/um-layer`) keeps the part the title maps
write-combined in the card's memory and everything else in RAM, where the card
reads it over PCIe. Measured on 2026-12-11 (RTX 4070 SUPER 12 GB on PCIe 4.0
x16, driver 620.85.02, ray tracing off, 2560x1440 through DLSS, a parked spot
downtown, ~6,500 draws a frame):

| Title memory on the card / in RAM | PCIe to the card | from the card | fps |
|---|---|---|---|
| 2.75 GB / 11.7 GB (as it was) | 4.2 GB/s | 0.6 GB/s | 24.6 |
| 0.55 GB / 13.8 GB (`VICTORY_UM_CARD_KEEP_MB=11264`) | 3.1 GB/s | 1.7 GB/s | 10.8 |

The traffic stands at the same ~4.8 GB/s in both, and the frame rate follows
how much the card has to fetch a frame: the card is "99 % busy" at half its
power because it waits for memory. Render size hardly mattered before
(853x480 against 1280x720: 25.6 against 23.8 fps), nor did leaving programs
out; the frame time went with the number of draws (22 ms + 3.65 ms per 1,000).

`nvidia-smi dmon -s t` shows the traffic (rxpci, txpci).

## What the switch does

`VICTORY_UM_CARD_COPY_MB=<MB>` (off without it): the pages the title maps in
one window of its address space, where the buffers its draws read lie
(0xe40000000-0x1000000000 in the tested title: its streamed assets), are shown
to the card from copies in the card's own memory, up to so many MB.

- The processor keeps its page in RAM. A thread of the layer compares each
  copied page with a checksum of what was last copied (every 200 ms; a page
  found unchanged 16 times, every eighth pass) and has it copied again when
  the title wrote it.
- A page that changes four passes in a row is one the title writes every
  frame: it goes back to being shown from RAM.
- The copies lie in card memory the processor does not see and the card fills
  them itself (a copy command on the layer's queue, ahead of the bind). Of
  card memory the processor sees, the driver gave about 4 GB in all, which
  the title's write-combined memory nearly takes.
- First come, first served: when the copies are full, pages mapped later are
  shown from RAM as before. Copies go when the title unmaps their pages.
- The card's budget is asked before each 64 MB more, and
  `VICTORY_UM_CARD_COPY_KEEP_MB` (384) of it is left alone. When less than a
  third of that is free later (other things grew), the copies give their last
  64 MB back: its pages are shown from RAM again and the block is freed.
  Tested with a reserve of 1,200 MB while driving: 3 blocks went back, the
  budget kept ~450 MB free, nothing went wrong.

Limits, known:

- What the card writes into a copied page the processor does not see. The
  window is one the card reads; nothing wrong was seen.
- A page the title writes is up to a pass (200 ms) old on the card. Nothing
  wrong was seen in play (parked, on foot, driving, streaming new streets).
- It takes card memory that textures could use: with 12 GB and a desktop
  beside it, 1,792 MB of copies left ~250 MB of the budget free at
  853x480 -> 2560x1440.

## Measured with it (same machine, same spot unless said)

| Setting | PCIe to the card | fps |
|---|---|---|
| DLSS ultra (853x480), no copies | 5.4 GB/s | 25.6-27.1 |
| DLSS ultra, 1,792 MB of copies | 1.2-2.7 GB/s | 30.0 (the title's own cap; lowest 5 s sample 28.7) |
| DLSS performance (1280x720), no copies | 4.2 GB/s | 23.8-24.6 |
| DLSS performance, 1,792 MB of copies | 1.4 GB/s | 27.8 |
| 1920x1080 output, performance (960x540), 960 MB of copies | 2.3 GB/s | 30.0 |

By how much the scene draws (DLSS ultra, 1,792 MB of copies, five-second
samples while playing from that spot):

| Draws a frame | fps with copies | before (fit over two drives) |
|---|---|---|
| 3,000-6,000 (on foot, side streets) | 30.0 (44 of 47 samples in one run) | 22-30 |
| 6,000-8,000 | 27-30 | 19.5-22 |
| 8,000-10,000 (open roads) | 20-27, median ~25 | 17-19.5 |
| 10,000-14,000 | 22-24 | 13-17 |

Every 30-60 s of driving one sample falls to 13-19 while new streets stream
in; that was so before too. On open roads the copies are full (first come,
first served) and the card's budget is at its end, so heavy driving is not at
30 yet.

With the copies the render size matters again, since the card now works
instead of waiting.

## Tried, and off by default

- `VICTORY_UM_CARD_COPY_OLDEST_OUT=1`: when full, the oldest copy makes way.
  27 fps against 30 standing still: the first pages copied are the scene's.
- `VICTORY_UM_CARD_COPY_COLD_OUT=1`: victory marks the pages its draws' root
  views name (`crates/victory-gpu/src/heat.rs`, given to the layer once), and
  copies in mapped runs that nothing named for 5 s make way. 27.8 fps against
  30, PCIe 3.0 GB/s against 1.2: the root views name the runs of 144 MB of
  1,239 MB of copies, so most of what the card reads is reached another way.
  A better signal (the buffers in the draws' tables) would let fewer MB do.

## Do not point the window elsewhere

`VICTORY_UM_CARD_COPY_AT=100400000-1b0400000` (the title's committed graphics
memory, which it commits and frees all the time) froze the whole machine,
twice, about 100 s into the run, with nothing in the kernel log; it had to be
reset both times (2026-12-11, 05:00 and 07:49). Not looked into. That memory
is made of many pools that come and go, so the layer's handling of a pool
that goes while it has copies ran there and nowhere else; the default window
is one pool that lives as long as the game. Until that is understood: the
default window only.

## Other switches

| Switch | What it does |
|---|---|
| `VICTORY_UM_CARD_COPY_AT=<start>-<end>` | The window, in hex (default `e40000000-1000000000`). Leave it: see above. |
| `VICTORY_UM_CARD_COPY_KEEP_MB=<MB>` | Of the card's budget left alone (384). |
| `VICTORY_UM_CARD_COPY_SCAN_MS=<ms>` | How often the copies are compared (200). |
| `VICTORY_HEAT_LOG=1` | A diagnosis: which regions of title memory the draws name, and how the title's physical pages are mapped (every 10 s in the log). |
| `VICTORY_UM_LOG=1` | The layer's line about the copies every 10 s among its others. |
