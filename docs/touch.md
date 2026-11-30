# Touch and phones

Built ([D88](decisions.md)): what makes a game made with the kit playable on a phone, in the [browser client](web.md) (and on a touch screen with the desktop client). Gestures live in `client/client/src/touch.rs` (pure, tested) and `touch_input.rs`; touch mode in `client-ui`; the page's part in `client/client/web/index.html`.

```mermaid
flowchart LR
  T[touch events] --> G[gesture reader]
  G -->|tap| C[click]
  G -->|hold| R[right click + tooltip]
  G -->|drag| D[drag and drop]
  G -->|pinch| Z[zoom]
  C & R & D & Z --> UI[same UI and game code]
  M[mouse and keyboard] --> UI
```

The rule: touch is **translated into the input the client already has**, so every screen, window and game action works on both without a second code path.

## What a phone lacks, and what stands in

| Area | With a mouse | With a finger |
|---|---|---|
| Right click | world actions, sell and mend at a shop | hold |
| Hover | tooltips of items and techniques | hold shows the tooltip above the finger; a lifted finger leaves no hover |
| Keys | Enter, Esc, Tab, chat typing | on-screen keys and the phone's keyboard |
| Zoom | mouse wheel | pinch |
| Sizes | the theme's `sizes` | the theme's `touch_sizes` |
| Layout | several windows open side by side | one window at a time |

## 1. Gestures

The client turns touch into its existing input, before the UI runs:

| Gesture | Becomes |
|---|---|
| Tap | left click at the point |
| Hold (about 450 ms, finger still) | right click; on a slot, its tooltip until the finger lifts |
| Drag from a slot | the same drag as the mouse (hotbar, backpack, trade) |
| Drag on the world's left half | the floating stick: walks that way while held |
| Drag on the world's right half | nothing; walking stays tap to move |
| Pinch with two fingers | the zoom the wheel gives |
| Two-finger tap | Esc (close the top window) |

A finger that moves more than a few pixels is a drag, never a tap or a hold. Only the first finger points; a second one only pinches.

## 2. Touch mode and sizes

The client is in **touch mode** when the last input was a touch, and back in mouse mode on the next mouse move. Touch mode:

- uses the theme's `touch_sizes` instead of `sizes` (both content, in `themes/<id>.ron`, edited on the editor's Theme screen), with defaults for touch: hotbar slot 56, padding 12, text 18, small text 15, minimap 112, 3 log lines;
- never shows hover effects;
- makes the menu buttons 40 and the windows' close buttons 44;
- shows the on-screen buttons below.

Players can also set an **interface size** (80 % to 150 %) and turn the stick off in the Options window; the client keeps both in `interface.ron` in its user folder.

## 3. On-screen buttons

Keys a phone lacks become buttons, shown only in touch mode:

- **Menu**: the existing menu bar, with buttons a finger can hit.
- Down the right edge, 44 each: **Chat** (the phone's keyboard comes up), **Target** (next creature), **Talk** (the nearest NPC or thing), **Close** (Esc).
- **Close** on every window, 44.
- Hold on a creature replaces right click: shop, player menu (whisper, trade, invite, revive).

## 4. Layout for small screens

Below 700 logical pixels wide or 500 high (a phone held either way), one window at a time: opening another closes the one before. The touch sizes make the minimap small and the log 3 lines. Wider screens (tablets) keep the desktop layout with touch sizes.

Next: windows that fill the screen above the hotbar, the minimap as a corner button opening full screen, a log that grows when tapped, and shop, trade and backpack as one screen with tabs.

## 5. Browser details

- The page stops the browser's own gestures on the canvas (scroll, double-tap zoom, long-press menu) with `touch-action: none` and no context menu.
- Full screen and landscape lock are asked on the first tap, since browsers only allow them after one; held upright, the game covers the screen with "turn your device" (`ui.touch.rotate`).
- Text fields use a hidden HTML input (`mmoKeyboard`, `mmoTyped`) so the phone's keyboard, autocorrect and other alphabets (composition included) work; it is used only in touch mode.

## Order of work

| Step | Done when |
|---|---|
| T1 | ✅ Touch events become tap, hold, drag and pinch in the native and browser clients | every action works with a finger on a tablet |
| T2 | ✅ Touch mode with `touch_sizes` in the theme, its editor form and the interface scale option | buttons and slots are comfortable to hit |
| T3 | ✅ On-screen buttons and the keyboard for chat in the browser | nothing needs a physical keyboard |
| T4 | ✅ One window at a time on small screens and the floating stick; the fuller small-screen layout above is next | the template is playable on a phone held sideways |

## Decided

- Decided ([D71](decisions.md)): **landscape only**; the page asks to turn the phone when held upright.
- Decided ([D71](decisions.md)): **tap to move and a floating stick**, both on: a tap walks there (as the mouse does), and a thumb held on the left half of the world shows a stick where it landed and walks in that direction while held (as `W` `A` `S` `D` do). Tapping fits travel and clicking targets; the stick fits fleeing and fine steps in a fight. The options can hide the stick.
