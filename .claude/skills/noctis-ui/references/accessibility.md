# Accessibility, keyboard, and motion

## 1. Keyboard navigation

**Idea**: every action must be possible without a mouse.

- **Menus and shortcuts**: every action can be invoked from the menu bar, and frequent ones have shortcuts (`menu.rs`).
  Don't change the meaning of standard shortcuts.
- **Input fields**: Return commits, Esc cancels or closes. In find-in-page, Return goes to the next match, ⇧Return to the previous, and Esc closes.
- **Focus movement**: Tab moves through controls in order. A part that takes the focus shows the focus ring around its own shape.
- **Focus on closing**: what opened from a menu or button gives the focus back to where it was (`window/focus_return.rs`).
- **Terminal**: key input goes to libghostty (`terminal.rs`). For keys that overlap with browser shortcuts,
  decide which side receives them and keep it consistent.

## 2. VoiceOver

- Standard controls and the design system's parts are read as they are. Something drawn in a screen needs a label, a
  role (a `Button`, or traits) and, for a choice, its selected state.
- A view that handles presses itself (a gesture, or a hosting view that takes the mouse) needs an accessibility action
  that does the same as a click: `.accessibilityAction`. Combining or ignoring children drops the ones they had.
- A row with a menu offers Show Menu, and buttons that appear only under the pointer (a tab's close button) are named actions of the row.
- Each row of a list conveys its name and whether it is selected. Don't put the role in the name.
- Hide decorative images (`.accessibilityHidden(true)`). A fully transparent control leaves the accessibility tree, so show
  controls revealed on hover whenever VoiceOver or Full Keyboard Access is on (`SettingsRow` does).
- SwiftUI builds a hosting view's accessibility tree only once an assistive app asks for it, so check with one on.

## 3. Display settings

| Setting | SwiftUI | Rust (`NSWorkspace`) | What to do |
|---|---|---|---|
| Reduce transparency | `accessibilityReduceTransparency` | `accessibilityDisplayShouldReduceTransparency` | floating glass and materials turn opaque by themselves; `ui::window_glass` does it for the window's glass and panels; own translucent fills must too |
| Reduce motion | `accessibilityReduceMotion` | `accessibilityDisplayShouldReduceMotion` | drop movement and scaling, or fade instead; the `Motion` roles and `ui::animation_duration` do this |
| Increase contrast | `colorSchemeContrast` | `accessibilityDisplayShouldIncreaseContrast` | stronger separators and light fills; `Fill` and `ui::tokens::fill` do this. In dark the selected fill needs `.selectedEdge(in:)` around it |
| Differentiate without color | `accessibilityDifferentiateWithoutColor` | `accessibilityDisplayShouldDifferentiateWithoutColor` | never convey state with color alone, whatever the setting |

`NOCTIS_DEBUG_ACCESSIBILITY` (`contrast`, `opaque`, `still`) draws screens as with these settings on.

## 4. Motion

- Use animation only to communicate a change of state, with the roles of `Motion` (0.15 or 0.25 s; `ui::tokens::motion` in Rust).
- When "Reduce motion" is on, movement becomes an instant switch or a fade.
- Don't make the user wait for an animation to finish: accept the next action even mid-animation, and turn back from where things are.

## HIG

[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility),
[Keyboards](https://developer.apple.com/design/human-interface-guidelines/keyboards),
[VoiceOver](https://developer.apple.com/design/human-interface-guidelines/voiceover),
[Motion](https://developer.apple.com/design/human-interface-guidelines/motion)
