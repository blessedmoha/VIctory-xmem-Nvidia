# Controls

[Back to the README](../README.md)

A controller works (through XInput, as Wine or Proton shows it), and so do the keyboard and the mouse while the
game's window has the focus.

What each key does below is read from [`config/native-keys.default.txt`](../config/native-keys.default.txt), where
every key is given the title's own action names (`INPUT_SPRINT`, `INPUT_VEH_HANDBRAKE`, ...). The file is what the
game uses; this page is a short reading of it and has not all been checked key by key in play.

## Keyboard and mouse (the default)

Keys, mouse buttons and the wheel go to the title's own keyboard actions, and moving the mouse moves the camera
(`VICTORY_NATIVE_INPUT`, on unless set to `0`).

- **Free the mouse:** `F2`, `F6` or `` ` `` switches the mouse between the game and the desktop. The mouse is
  also let go whenever the game's window loses the focus (Alt+Tab, for one) and taken again when it gets it back.
- **Mouse speed:** `VICTORY_MOUSE_SENS=<number>` (1.0 by default), `VICTORY_MOUSE_INVERT_Y=1` turns up and down
  around.

### Moving and acting

| Key | On foot | In a vehicle |
|---|---|---|
| `W` `S` `A` `D` | Move forward, back, left, right | Accelerate, brake, steer left and right (aircraft: throttle up and down, roll left and right) |
| `Shift` | Sprint | Boost; sprint on a bicycle |
| `Space` | Jump; block and counter in a fight; skip a cutscene | Handbrake; jump on a bicycle |
| `Ctrl` | Crouch; dive under water | Duck |
| `N` | Walk on and off | |
| `Right Alt` | Walk while held | |
| `F` | Enter a vehicle; loot; open the parachute | Leave the vehicle |
| `E` | Talk, use, interact | Horn; aircraft: yaw right |
| `Q` | Take cover; emote wheel | Next radio station; aircraft: yaw left |
| `G` | Use an item quickly; pick up, carry or drop; detonate; revive | |
| `H` | Holster or draw the weapon; pick up | Headlights; roof; change seat |
| `X` | Switch the shoulder the camera looks over | Duck; drop a projectile; detach |
| `Caps Lock` | Special ability | Sprint on a bicycle |
| `T` | Switch character | |
| `Y` `U` `I` | Interact with the person, animal or vehicle looked at (`Y`: the positive answer, `U`: rob, study, surrender, `I`: track, toggle the lock) | |

### Weapons

| Key | What it does |
|---|---|
| Left click | Attack or fire (on foot and from vehicles) |
| Right click | Aim |
| Middle click | Phone; precise aim |
| Wheel up, wheel down | Previous and next weapon |
| `Tab`, mouse button 4 | The wheel of weapons and items |
| Mouse button 5 | Take cover (in a vehicle: headlights) |
| `R` | Reload; melee attack |
| `B` | Weapon scope; firing mode; the weapon's special |
| `[` `]` | Sniper zoom out and in |
| `F9`, `F10` | Drop the weapon, drop ammunition |

### Camera, map and phone

| Key | What it does |
|---|---|
| `C` | Look behind; cinematic camera while held |
| `K` | Next camera view |
| `L` | Phone camera; free look |
| `O` | Photo mode; cinematic camera |
| `V`, `M` | Map |
| `Z`, arrow down | Show the HUD; radar mode |
| Arrow up | Phone |
| Arrow left | Player menu |
| Arrow right | Interact (as `E`) |
| `Esc`, `P` | Pause |

### Vehicles, more

| Key | What it does |
|---|---|
| `,` `.` | Previous and next radio station |
| `-` `=` | Previous and next radio track |
| `J` `K` | Boat: strafe left and right; indicators left and right |
| Numpad `8` `5` `4` `6` | Aircraft: pitch up and down, roll left and right (on foot: look up, down, left, right) |
| Numpad `7` `9` | Aircraft: the target to the left and to the right |

### Menus

| Key | What it does |
|---|---|
| `W` `S` `A` `D`, arrows, wheel | Move through the menu |
| `Enter`, `Space`, left click | Accept |
| `Esc`, `Backspace`, right click, `M` | Back |
| `Q` `E` | Tab to the left and to the right |
| `Page Up`, `Page Down` | The second pair of tabs; `Page Up` zooms the map |
| `R`, `F`, `Z` | The menu's option |
| `Tab`, `G`, `H` | The menu's extra option |
| `Delete` | Delete |

## Key prompts on screen (`VICTORY_PROMPTS`)

The title draws its button prompts ("press A") from one small icon movie, the same for every input device, and
on its own it shows Xbox buttons. `VICTORY_PROMPTS` in `run.conf` redraws that movie as the game loads it:

| Value | Prompts show |
|---|---|
| not set, or `xbox` | Xbox buttons, as the title has them (nothing is changed) |
| `keyboard` (`keys`, `kbm`) | Key caps |
| `playstation` (`ps`, `ps4`, `ps5`) | PlayStation symbols |
| `auto` | PlayStation symbols with `VICTORY_DUALSENSE=1` or `VICTORY_DUALSHOCK=1`; Xbox buttons when a controller is connected at that moment; key caps otherwise (with native input or the PC-style controls on) |

The choice is made once, when the movie loads at the start. The play log says what happened:
`dstorage: redrew button prompts`, or a warning with the reason when it could not.

A prompt belongs to a **controller button**, and the key cap drawn for it is fixed:

| Button | Key cap with native keys (the default) | Key cap with the PC-style stand-in |
|---|---|---|
| A | `SPC` (Space) | `SHF` (Shift) |
| B | `BSP` (Backspace) | `R` |
| X | `R` | `SPC` (Space) |
| Y | `F` | `F` |
| Left and right shoulder | `Tab`, `Q` | `Tab`, `Q` |
| Left and right trigger | `RMB`, `LMB` | `RMB`, `LMB` |
| Left and right stick click | `CTL` (Ctrl), `C` | `CTL` (Ctrl), `C` |
| Left stick | `W` `A` `S` `D` | `W` `A` `S` `D` |
| D-pad | the arrows | the arrows |
| Menu, View | `Esc`, `V` | `Esc`, `V` |
| Right stick | the stick's own picture (the mouse) | the stick's own picture (the mouse) |

- `SPC`, `BSP`, `CTL` and `SHF` are short because the redrawn movie has to fit in the bytes of the one it
  replaces (28,148 by upstream's measure, where the words written out came to 149 bytes too many).
- **With native keys a prompt can name a key that does something else there.** Native keys stand for the title's
  actions, not for controller buttons, and one button serves many actions: the cap for A is always `SPC`, also
  where the title asks for A to sprint and `Shift` is the key that sprints. The table at the top of this page is
  what the keys do.
- For prompts that always match the key, use the keyboard as a PC-style gamepad, where each key *is* a button:
  `VICTORY_NATIVE_INPUT=0` and `VICTORY_KBM_PC=1` (see "The keyboard as a gamepad" below).

From upstream VIctory-xmem (`12a34fb`, its PR #882 by delacor, from SovietBearz0r's ReVictory-RDNA3 #75, with the
Wine and Proton font fallbacks of larp-xmem). Larp draws its key caps into the same icon movie.

## Your own keys

Copy `config/native-keys.default.txt`, change it, and name the copy in `run.conf` as the game sees the path
(`Z:` is the Linux root):

```sh
VICTORY_NATIVE_KEYS='Z:\home\you\my-keys.txt'
```

The copy is read again within a second of a change, while the game runs. Without `VICTORY_NATIVE_KEYS` the
defaults built into the program are used: changing the file in `config/` itself needs a rebuild
(`./setup.sh victory`).

A line is `KEY = actions in play | actions in menus`. The first action in the line that the title has active is
the one the key stands for, so a line names its vehicle actions first, then those on foot. Key names: letters and
digits, `F1` to `F12`, `Numpad0` to `Numpad9`, `Space`, `Shift`, `RightShift`, `Ctrl`, `RightCtrl`, `Alt`,
`RightAlt`, `Tab`, `Esc`, `Enter`, `Backspace`, `CapsLock`, `Insert`, `Delete`, `Home`, `End`, `PageUp`,
`PageDown`, `ArrowUp`, `ArrowDown`, `ArrowLeft`, `ArrowRight`, `Comma`, `Period`, `Minus`, `Equals`,
`LeftBracket`, `RightBracket`, `Semicolon`, `Quote`, `Slash`, `Backslash`, `Backquote`, `LeftClick`,
`RightClick`, `MiddleClick`, `Mouse4`, `Mouse5`, `WheelUp`, `WheelDown`.

Keys are told apart by their place on the keyboard as Wine reports it (Windows virtual keys), so the letters
above are those of a US layout. With another layout active, the key in the same place is expected to do the same;
that has not been tried here.

## The keyboard as a gamepad (`VICTORY_NATIVE_INPUT=0`)

With native input off and no controller connected, the keyboard stands in for one gamepad:

| Keys | Gamepad |
|---|---|
| `W` `A` `S` `D` | Left stick |
| `I` `J` `K` `L` | Right stick |
| Arrows | D-pad |
| `Enter`, `Backspace` | A, B |
| `X`, `Y` | X, Y |
| `Q`, `E` | Left and right shoulder |
| `Z`, `C` | Left and right trigger |
| `F`, `H` | Left and right stick click |
| `Esc`, `Tab` | Menu, View |

`VICTORY_KBM_PC=1` changes that stand-in to a PC-style one: the mouse is the right stick (`F2` or `` ` ``
switches it on and off), left click is the right trigger and right click the left one, `Shift` is A, `Space` is X,
`R` is B, `F` is Y, `Tab` and `Q` are the shoulders, `Ctrl` and `C` the stick clicks.

## Controllers

- The title is shown one gamepad, driven by the keyboard's stand-in and by every connected pad
  (`VICTORY_ONE_PAD`, on unless set to `0`): it keeps to the pad it started with, and without this a pad
  switched on later brought up its controller-disconnected screen. `=0` shows each host pad as a device of its own.
- Pads are read only while the game's window has the focus; `VICTORY_PAD_FOCUS=0` reads them always.
- A controller has to be visible to Wine or Proton first: `wine control joy.cpl` in the game's prefix lists what
  it sees.
