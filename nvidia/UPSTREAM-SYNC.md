# Upstream sync

This fork continues [CrumbleCode/VIctory-xmem-Nvidia](https://github.com/CrumbleCode/VIctory-xmem-Nvidia)
(archived 2026-12-08 at `119e4d4`) and takes fixes from
[lobomfz/VIctory-xmem](https://github.com/lobomfz/VIctory-xmem), the AMD original.

- Last upstream commit examined: `7ea84bb` (2026-12-10)
- The fork's code is closest to upstream `cd811c1` (2026-11-29). Upstream has 730 non-merge commits since then.

## How a commit comes over

1. Only commits that do not touch `patches/mesa.patch` or `crates/victory-gpu/src/um*` are tried: those are the
   AMD driver side, which `nvidia/um-layer` replaces here.
   The daily run tries bug fixes only (a subject that starts with `fix`); a feature comes over by hand, after
   someone has run it. The daily run also leaves out every commit that changes a file under
   `crates/victory-shader/src` (rule 5 says why), and records it as left for a hand pick.
2. `git cherry-pick -x --empty=drop <upstream commit>` (a commit whose change is already here is left out; the
   two empty commits of 2026-12-10 came in before this rule). A conflict in a file this fork does not have (upstream's docs, launcher,
   `.claude`) is resolved by leaving the file out. A conflict in code means the commit builds on work this fork does
   not have: it is skipped, not forced.
3. A pick that only adds a piece of a script this fork never calls is dropped. So is one that repairs or names a
   switch or feature this fork does not have.
4. The tree must pass `./build.sh check --all-targets`, and `check --tests` for `victory-gpu`, `victory-shader` and
   `victory-hle`. A pick that breaks it is dropped.
5. A pick that changes what the shader translator makes bumps `TRANSLATOR_VERSION`
   (`crates/victory-shader/src/lib.rs`). Any change under `crates/victory-shader/src` also changes the pipeline
   fingerprint (`crates/victory-gpu/src/pipeline/known.rs`, `fingerprint`): every user then makes all shaders and
   about 94,000 pipelines again. Such a pick stays only with a difference measured on an NVIDIA card, by a test on
   the card or in the game; the daily run does not take one.

Passing these checks means the code compiles. It does not mean a change was seen working in the game: that is
said per row below.

## Taken (2026-12-10)

| Upstream | Subject | Seen in the game here |
|---|---|---|
| 7bfa6cd | fix(panel): show full HUD text, add hardware line and F3 move/resize | already in this fork: the commit is empty |
| 8c4dd60 | fix(pipeline): keep the shader cache key while the glass switches are unset | taken out again the same day: this fork has none of the three switches |
| 07f003f | fix(hle): the upscaler keeps the title's allocator | already in this fork: the commit is empty |
| 06a35d9 | fix(victory-pe): gate the tests that need a PE32+ test binary | not a game change |
| c7304a9 | fix(config): stop pointing native-key edits at a Controls.cmd that does not exist | not a game change |
| 9c4ad8b | fix(gpu): read VICTORY_WALLS_TRACE by the level grammar the loader uses | no |
| d4231e2 | fix(gpu): count the views an aliased open actually cleared | no |
| 659ba74 | fix(translate): keep the other two shader dumps out of the repo | not a game change |
| 16e087b | fix(replay): number the capture's present PNGs from one, as the comparator reads them | not a game change |
| 6eb86e8 | fix(replay): do not panic dumping a shader the capture never stored | not a game change |
| 99bce44 | fix(loader): guard stack unwinds against corrupt frames and faults | no |
| 9aa399c | fix(install): prevent nested VIctory checkouts (#883) | not a game change |
| f5b8329 | fix(gpu): let the device-loss report see long live allocations | no |
| b98efa9 | fix(dstorage): restore corrupt-source diagnostics | no |
| a0961e9 | Fix: Publish the chunk flag after each descriptor mark | no |
| 554b0da | fix(hle): handle missing Wine WSAConnectByList export | no |
| b8d4653 | fix(hle): handle missing Wine GetAddrInfoExA export | no |
| 3496428 | draw: limit pre-bake work to prepared texture sources | no |
| 23fac88 | draw: require complete discovery before skipping pre-bake work | no |
| e0192a4 | fix(draw): resolve decoration bake source slots through title view heap | no |
| 78abbf2 | gameinput: enable VICTORY_ONE_PAD by default as documented | no |
| 7d0d5bc | fix(shader): a fused multiply-add is rounded once | taken out again the same day: no difference on the card (below) |
| 4daa8a8 | fix(launcher,shader): track VICTORY_SHADER_SOURCE_HASH in readiness and fix build.rs (the build.rs part) | not a game change |

The shader translator (`crates/victory-shader/src`) and `TRANSLATOR_VERSION` (8) are as at `119e4d4`.

Own change, not from upstream: `run.sh play` warns before the start when the game's memory cap is under what the
open world needs, and after a run that the kernel ended for memory it says so (README, known problems). Tried with
a stand-in for the game: a normal end, an end with an error, an end by the kernel at the cap, Ctrl+C and
`systemctl --user stop` of the run's unit.

Notes on three of them:

- **e0192a4** with 3496428 and 23fac88 before it: the play log line `a decoration bake's sources were not what title
  memory holds ... failed=N` comes from the code these change.
- **78abbf2**: the comment in `gameinput.rs` said `VICTORY_ONE_PAD` was on by default, the code turned it on only
  for `=1`. With it off the title keeps the stand-in pad it started with. This may be issue #14 of the archived
  repository (a DualSense Wine sees and the game does not); nobody has confirmed that.
- **7d0d5bc**: taken (by hand: this fork has no `pure_loads`, only the `dx.precise` part), tested, taken out.
  Its test, `legacy_multiply_adds_fuse_their_product_and_flush_their_sources`, passes on an RTX 4070 SUPER with
  driver 620.85.02 both with the change and on the tree one commit before it: NVIDIA keeps the multiply-add fused
  without the mark. Upstream needed it for Mesa. Here it only changed every translation and the pipeline
  fingerprint. It had been a guess at the pursed lips on driver 620 (issue #15 of the archived repository); the
  test gives that guess nothing to stand on. To try it again: revert the commit that took it out.

## Features taken by hand

### Key prompts on screen, `VICTORY_PROMPTS` (2026-12-10)

- Upstream `12a34fb` (feat(hle): add PC keyboard keycap and PlayStation button prompts), whole. Conflicts were only
  in lists of modules this fork does not have (`menu`, `hid`, `hotplug`, `taps`, `timing`): left out.
  `victory-hle` now depends on `victory-core` (for `pad`), as upstream's does.
- Upstream `ba68f8b`, its `prompts.rs` part only (the compact key caps that keep the movie inside its payload); the
  rest is for upstream's mouse hook and radial wheel.
- Upstream `961702b`, its one line in `prompts.rs`.
- Not taken: `cdc45f7` (`auto` by default, with a HID scan this fork does not have). Here the default stays
  `xbox`, which changes nothing; `auto` works in the simpler form of `12a34fb`.
- No file under `crates/victory-shader/src` changes: shader and pipeline caches stay in use.
- Run under GE-Proton11-17 on the RTX 4070 SUPER machine: the 56 `prompts` tests (among them the two that draw
  with the fonts Wine has), the 19 `gfx` tests and the 15 `dstorage` tests pass.
- What each value shows and the limits of key caps with native keys: `nvidia/CONTROLS.md`.

### The interface on a 4K plane of its own, `VICTORY_UI_PLANE` (2026-12-10)

- The title lays its interface out one to one on a 3840x2160 canvas: at a 2560x1440 output it is half again too
  large, at 1920x1080 twice (a report here: "ui is way too big" at 1920x1080).
- Upstream `7e2ff69` (the plane at 2560x1440 with `VICTORY_UI_PLANE=3840x2160`) and `2ea05af` (on by default at
  1920x1080, `VICTORY_UI_PLANE=0` for none; 1280x720 with `=1`), fitted to this fork's `apply_asked`, which is one
  function here. Not taken: `a106b47` (the plane on upstream's FSR path). The two planes are composed by
  `victory_gpu::compose`, which this fork had.
- Run under GE-Proton11-17: the 11 `resolution` tests of `victory-loader` pass. In the game at 1920x1080 the three
  sites were patched (`1920x1080 scene, 3840x2160 interface ... Done`).

### The title's threads on the host's better cores, `VICTORY_CORES` (2026-12-10)

- The title pins its threads by console processor numbers. On an i7-12700KF (8 P cores as processors 0 to 15,
  4 E cores as 16 to 19) a thread dump of this fork showed 10 of its threads on `0x1f00` (processors 8 to 12: two
  and a half cores), 8 on `0xff`, 11 on `0x3fff`, and none on the eighth P core.
- Upstream's `modules/placement.rs` as of `7ea84bb` (from `f55a0e2`, with `ecd22de`), `spawn_main_with` in the
  loader, and the calls in `xasync`, the input poll thread and `run.rs`. `fast` (the default) binds title threads
  to the better cores where the host has more than one kind and drops the console's masks; `title` and `free` are
  the other modes. The rest of `f55a0e2` is not taken.
- Run under GE-Proton11-17: its 3 tests pass. In the game on that CPU: `title threads are bound to the host's
  better cores as each starts ... bound="0-15" free="0-19"`.

### The audio DSP's convolutions (2026-12-10)

- This fork's `modules/dsp.rs` computed nothing, so the title's reverb returns were dry. Upstream's `dsp.rs` and
  `dsp/convolve.rs` as of `7ea84bb` (`e942fb1`, `11575d5`, `05604e2`), unchanged: mono convolutions are computed
  (reverbs, rooms and cars, the radio and phone speaker), on a thread of their own (`VICTORY_DSP_ASYNC=0`: on the
  title's mixing thread). Stereo convolutions and the other block transforms are still not computed.
- Run under GE-Proton11-17: its 10 tests pass (1 ignored). In the game: `audio DSP connected`.

## Tests that fail in this fork as it was

Three `victory-hle` tests fail under Wine at `119e4d4` already, before anything was taken, and still do:
`gameinput::tests::a_host_pad_feeds_the_one_pad_which_never_goes`,
`gameinput::tests::keys_feed_the_keyboard_and_the_stand_in_pad` and
`gameinput::tests::pc_kbm_maps_pc_style_keys_and_smooths_mouse_look` (the stand-in pad reads as untouched in
them). A run of the tests is judged against these three.

## Not taken

- 82 upstream `fix` commits conflict in code. The ones looked at (`a4e09a4`, `baefc95`, `15f367e`, `49f0339`,
  `7554f0d`, `2ab8b83`, `3046d44`) repair features this fork does not have, so the bug they fix is not in this tree.
- The three anti-flicker commits (`fb21a48`, `71cb901`, `7ad9cfe`, about 4,000 lines over the renderer and the
  translator) build on dozens of upstream commits this fork lacks. They need the work under them first.
- 78 commits change the RADV patch or `um`. Each needs an equivalent in `nvidia/um-layer` or does not apply
  (the L2, PFP and GFX11/12 barrier work is AMD hardware only).
- Upstream's `tools/sdk.sh`, `tools/test-sdk.sh`, `tools/audio-preflight.sh` and launcher tests: this fork's
  scripts do not call them.

## Open problems carried over from the archived repository

- Flickering menus, black or garbled world (its issue #1): see "known problems" in the README (PCIe No Snoop).
  One report from 2026-12-10 (RTX 4070 SUPER, driver 620.85.02, `119e4d4`): flickering in a session with No Snoop
  on and pipelines still being made in play; none in a later session with No Snoop off and every pipeline made
  before. That later session lasted about a minute, in the menus, so it does not say which of the two it was.
- Pursed lips on driver 620 (its issue #15): cause not found. Workaround there: `VICTORY_LEAVE_OUT=7de0f9db96ddd295`.
  The rounding of fused multiply-adds is the same with and without upstream 7d0d5bc on driver 620.85.02 (above).
- DLSS frame generation (its issue #2) is a feature request, not started.
