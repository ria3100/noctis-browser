# Design system

The rules for the look of a native Mac app built with AppKit: the scale every value comes from, the colors by role, how text and spacing are chosen, and the parts screens are built from. Nothing here is specific to one app; rules that are belong in the app's own notes.

The parts follow macOS. Standard controls (menus, alerts, sheets' standard buttons, switches, popups, text selection) are left to the system, so they follow its updates and the user's settings. The parts below are drawn by the app only where a screen needs a look the system controls do not have, and they keep the system's behavior: keyboard focus, Return and Esc, VoiceOver and the disabled look.

## The scale

Every corner radius, gap, text size, fill and duration is a named step. Pick by role and write the name, not the number. A value that has to sit off the scale (to line up with something, for one specific look, or for a layout position) is a named constant in the code that uses it, with the reason; one view never adds a step.

| Kind | Steps | Use |
|---|---|---|
| Radius | 6 button, 8 row, 10 panel, capsule (half the height) | small buttons; rows, inputs, selection; panels, popovers, cards, large fields; floating bars, search fields, pills |
| Spacing | 2 tight, 4 small, 8 standard, 12 medium, 16 large, 24 section | a label and its description, buttons in a cluster; a small mark and its owner; an icon and its text, controls, rows; padding of panels and form rows; groups, window margins, indents; sections |
| Text | 11 caption, 13 body, 14 list row, 17 heading, 22 title | notes and descriptions; body and controls; rows of a sidebar list; headings and large search fields; page titles. 11 and 13 are the system's small and regular sizes |
| Fill | card 0.025 / 0.045, hover 0.05 / 0.09, selected 0.10 / 0.18, border 0.14 (the text color at that alpha, light / dark) | the surface of a Settings card; under the pointer, and the faint fill of fields; selected, current or pressed; borders and separators |
| Motion | short 0.15 s, standard 0.25 s | color changes, fades, rows sliding; panels showing, hiding and moving. None with Reduce Motion |

With Increase Contrast the fills are twice as strong (at most opaque).

## Color

Colors are named by role, and each role is a system semantic color, so they follow the theme, the accent color the user chose and Increase Contrast. Never write RGB.

| Role | Color | Use |
|---|---|---|
| Text | `labelColor` | body, titles, primary symbols, the selected row's text |
| Secondary text | `secondaryLabelColor` | descriptions, details, subdued symbols |
| Tertiary text | `tertiaryLabelColor` | marks that can go unread: a field's clear button |
| Placeholder | `labelColor` at 0.6 (0.66 with Increase Contrast) | placeholders, which can say what a field does: at least 4.5:1 on a field in both themes |
| Window | `windowBackgroundColor` | the window's own surfaces: sidebar, toolbar |
| Page | `textBackgroundColor` | content surfaces: forms, documents |
| Floating | the menu material | lists and panels that float over the window: suggestions, palettes |
| Card, Hover, Selected, Border | the fills above | see the scale |
| Accent | `controlAccentColor` | only a switch that is on, the focus ring and notification dots (one exception below) |
| Danger | `systemRedColor` | deleting, errors |
| Warning | `systemOrangeColor` | something that needs a look or a decision |
| Success | `systemGreenColor` | done |

- Everything else is monochrome. Selection, a toggle that is on, progress and highlights use the text color and the fills, not the accent. The exception is the address bar's translate button, which is in the accent while the page shows a translation, since what is on screen is not what the site sent.
- A selected row keeps the normal text color on the selected fill; text is not inverted to white.
- State never rests on color alone. On and off, selected and not, differ also by fill, symbol (the `.fill` variant for on) or weight.
- A color that means something only in one app (a mode, a kind of item) stays at the place it is used, not in the roles.
- A color derived from a semantic color (a new alpha) is fixed to the theme current when it is made. Make such colors inside a dynamic provider, or at draw time.

## Text

- The system font only. A monospaced font only for code or terminals.
- Set text apart by color first (text, secondary, tertiary), then weight (regular, semibold), and only then size.
- At most three sizes on one screen.
- Text that can be cut off truncates at the end and shows the whole text in a tooltip.

## Spacing

- The closer two things are related, the narrower the gap: a label and its description (tight) < an icon and its text, rows (standard) < groups (large) < sections (section).
- Left edges line up in two columns: the icon column and the text column. Text in a row, a heading above the rows and a note below them start at the same text column; icons and indent marks share the icon column.
- Padding inside a part is the same on both sides; a part centered in a row is centered on the row, not on its text.

## Parts

Every part has these states, each visible without color: normal; under the pointer; pressed; focused (the system focus ring, following the part's shape); disabled (the whole part at 40% opacity, and it does not react). Rows also have selected.

### Buttons

| Kind | Look | Use |
|---|---|---|
| Primary | filled with the text color, title in the page color | the one action a screen leads to (Save, Continue, Allow); at most one per screen |
| Normal | hover fill, radius 6 | every other action |
| Destructive | the normal fill with a red title | deleting or removing; an irreversible one still asks first, with Cancel as the default |

- Height 24, or 32 for the large size, matching the system controls beside them; width is the title plus 12 on each side.
- Under the pointer: normal and destructive take the selected fill, primary lightens slightly. Pressed: 75% opacity.
- Built on the system button, so Return presses the default button, Esc the cancel button, Space the focused one, and VoiceOver reads its title.
- Titles are a verb or a short verb phrase; "…" when it asks for more.

### Icon buttons

A symbol without a border, in the secondary text color and the text color under the pointer. A 22-point square (larger in a toolbar) with a radius 6 background: none at rest, hover fill under the pointer, selected fill while pressed or while its menu is open. A button that toggles something shows "on" with the selected fill and the filled symbol; it does not change color. Every icon button has a description for VoiceOver and a tooltip.

### Input fields

- Radius 8, the hover fill and a border at the border fill; text inset 8 from the edges; 28 tall.
- Placeholders describe the content, not an instruction.
- An error turns the border red and shows the reason below the field in the caption size and red. The reason says what to change.
- The system field editor is kept, so input methods, the focus ring, undo and services work as in any field. Return commits, Esc cancels.

### Search fields

A capsule with the same fill and border as an input field, the magnifier on the left and the clear button on the right (both the system's). Typing searches at once.

A screen built around one search (the new tab page) uses the large size: 48 tall, text in the heading size, and it searches when Return is pressed.

### Rows

Clickable rows in lists: clear at rest, the hover fill under the pointer, the selected fill when selected or current, and both added together for a selected row under the pointer. Radius 8. Text stays the normal text color in every state.

A list row (`ui::list_row`) is such a row as one button, 32 tall: a 16 icon, the title, and a detail at the trailing end (a time, a count) in the caption size and the secondary text color. The pressed row takes the selected fill. The icon is a symbol or a site's own icon. VoiceOver reads it as one button named with the title and the detail, joined as the language joins them.

### Switches and popups

The system's. A switch is for an on/off setting that takes effect at once; a popup is for one choice among a few. Both sit at the trailing edge of a form row, with the setting's name and description on the leading side.

### Forms

- A form is a column of groups, at most 720 wide and centered, the same at every width. A group is its heading (13 semibold, the text color) and below it, 8 apart, a card of its rows: radius 10, a border at the border fill, the card fill, and lines between the rows from edge to edge. Groups are 24 apart.
- The page title, the headings and anything outside a card (an empty list's note, an extension's description) start where the row titles inside the cards start, so the cards reach 16 further out on each side.
- A row has the setting's name on the leading side and its control at the trailing edge. Below the name, a description in the caption size and the secondary text color only when it adds something the name does not say, in one short line. Rows have insets of 12 above and below and 16 at the sides; the control sits at the trailing edge, centered on the name and description (a control of several lines lines its first line up with the name). Rows have no hover fill, since they are not clickable themselves.
- A longer explanation goes behind a "?" help button beside the name (`ui::help_button`). What a setting deletes, sends outside the app, costs or risks is never only behind the "?": a short note stays on screen.
- Rows in a list of items (prompts, approved programs, sites) show their edit, delete and reorder buttons only under the pointer or while one of them has the keyboard focus. The buttons stay in place and in the key loop, and VoiceOver reaches them at all times.

### Surfaces

- The window surface for the window's frame (sidebar, toolbar), the page surface for content.
- Floating lists and panels use the floating material with radius 10. Selected rows in them use the selected fill.
- Settings cards: the card fill, just apart from the page so that the buttons, popups and fields on them keep their own fill; radius 10, border at the border fill. Other cards of rows (the tour): the hover fill, radius 10.

## Exceptions

When a screen needs something these rules do not cover:

1. Use a standard control if one exists.
2. Otherwise build it from the existing parts and steps.
3. If it still needs its own value, keep it a named constant at the place it is used with a comment saying why, and leave the scale alone.
4. If the same need shows up in a second place, make it a part or a step and describe it here.

Places that keep an exception (a color the system draws, a material a panel needs) are listed in the app's own notes with the reason.
