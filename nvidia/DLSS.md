# DLSS upscaling (`VICTORY_DLSS`)

The title upscales its picture through FidelityFX calls. This fork can answer
those calls with NVIDIA DLSS instead of AMD's FSR: the title renders small
(for example 1280x720) and DLSS makes the 2560x1440 picture from it.

Frame generation is a different thing and is not part of this: DLSS here only
upscales.

## Set-up (once)

1. `./setup.sh dlss`
   Copies into the Wine prefix: NGX's core (`_nvngx.dll`, `nvngx.dll`) from
   the installed NVIDIA driver, `nvapi64.dll` from Proton (`PROTON=/path` if it
   is not found), and DXVK's `d3d11.dll` (NVAPI imports it; fetched from the
   DXVK release that `dxgi.dll` is from, checked against its sum).
2. Put the folder that holds your own `nvngx_dlss.dll` in `run.conf`:

   ```
   DLSS_DIR=/path/to/folder/with/nvngx_dlss.dll
   ```

   The model file is NVIDIA's. It is not in this repository and `setup.sh`
   does not fetch it: it comes with any game that ships DLSS, and with
   NVIDIA's DLSS SDK.

## Use

In `run.conf` or on the command line:

```
VICTORY_DLSS=performance
VICTORY_OUTPUT=2560x1440
```

| `VICTORY_DLSS` | Render size at 2560x1440 | DLSS mode |
|---|---|---|
| `quality` (or `1`) | 1706x960 | Quality |
| `balanced` | 1505x847 | Balanced |
| `performance` | 1280x720 | Performance |
| `ultra` | 853x480 | Ultra Performance |
| `0` or unset | DLSS off | |

It needs the Series X profile (the default) and the FidelityFX files of
`./setup.sh fsr4`, which stay the fallback: if NGX cannot start, the log says
why (`DLSS was asked for ... and is not used`) and FSR upscales as before.

Other switches:

| Switch | What it does |
|---|---|
| `VICTORY_DLSS_PRESET=K` | The model preset by letter (default `M`). |
| `VICTORY_DLSS_LOG=1` or `2` | NGX's own log lines in the play log (`2`: all of them). |
| `VICTORY_DLSS_JITTER=negate` | Flips the sign of the jitter given to DLSS (a test switch for a shimmering picture). |
| `DXVK_NVAPI_LOG_LEVEL=info` | NVAPI's log lines (to find why NGX does not start). |

The F3 panel's first line names the upscaler: `1280x720 -> 2560x1440 [DLSS
Performance]`.

## What it is in the code

- `crates/victory-gpu/src/dlss.rs`: loads NGX's core by name, initialises it
  on the host D3D12 device, finds the layout of its parameter maps, makes a
  DLSS feature for the render and output sizes and records one evaluation for
  each of the title's upscale calls. NGX is called through function pointers;
  nothing of NVIDIA's is linked or shipped.
- `crates/victory-hle/src/modules/fidelityfx.rs`: with DLSS ready, the title's
  `ffxCreateContext`, `ffxQuery`, `ffxDispatch` and `ffxDestroyContext` go to
  it (the jitter sequence answered is FSR's own, which DLSS takes too).
- `apps/victory/src/fsr.rs`: `VICTORY_DLSS` picks the same Series X upscaler
  profile `VICTORY_FSR` picks.

The NGX calls, the parameter maps and the evaluation are ported from larp
(`crates/larp-gpu/src/dlss.rs`, iceboerg00/larp-amd `amd-4.6.1`, GPL-3.0).

## Measured (2026-12-11, RTX 4070 SUPER, driver 620.85.02, ray tracing off)

One spot of a saved game (parked downtown), 75 s each, the game in a headless
gamescope session:

| Upscaler | Render → output | fps (median) | Card memory |
|---|---|---|---|
| DLSS performance, preset M | 1280x720 → 2560x1440 | 23.8 | 10.5 GB |
| DLSS ultra, preset M | 853x480 → 2560x1440 | 25.6 | 10.3 GB |

DLSS model 310.9.16. The picture was checked by screenshot: whole, sharp, no
ghosting on the still scene.

Less than half the pixels gave 1.8 fps: the frame is not held by its pixels
(see `nvidia/README.md`, "What holds the frame with ray tracing off"), so DLSS
buys resolution at the same frame rate rather than frame rate.

What holds it is the card's reads of title memory from RAM. With card copies
of that memory (`VICTORY_UM_CARD_COPY_MB`, [CARD-COPIES.md](CARD-COPIES.md))
the same spot runs at the title's 30 fps cap with `VICTORY_DLSS=ultra` and at
27.8 fps with `performance`.

## Measured on driver 615.71.09, with a desktop in use (2026-12-11)

The same machine after going back to 615 (for the mouths), the desktop awake
and holding ~1.2 GB of the card, card copies at 1,792 MB (1.2-1.4 GB of them
got room), 2560x1440 output, a saved spot of ~6,300 draws a frame:

| `VICTORY_DLSS` | Render size | fps (median of 60 s) |
|---|---|---|
| `ultra` | 853x480 | 25.3-26.0 (27.7-28.0 in the owner's own session) |
| `performance` | 1280x720 | 21.5-21.6 |
| `quality` | 1706x960 | 17.6 |

A smaller texture pool (`VICTORY_TEXTURE_POOL_MB=1024`) with more room for
copies changed nothing here (25.7 and 21.5). After a driver change the first
play runs compile for ~25 minutes (the driver's own cache is per driver
version): objects are missing and trees flicker until it is done.

## Known limits

- A DLSS feature that is replaced (the title changed its sizes) is released
  with its context, not before.
- With the monitors off (the desktop reports a 0x0 screen), Wine hangs while
  reading the display configuration, before the game starts. This is not
  DLSS's: wake the screen, or run inside `gamescope --backend headless`.
