# Accessibility, keyboard, and motion

## 1. Keyboard navigation

**Idea**: every action must be possible without a mouse.

- **Menus and shortcuts**: every action can be invoked from the menu bar, and frequent ones have shortcuts (`menu.rs`).
  Don't change the meaning of standard shortcuts.
- **Input fields**: Enter commits, Esc cancels or closes. In find-in-page, Enter goes to the next match, ⇧Enter to the previous, and Esc closes.
- **Focus movement**: Tab moves through controls in order. A custom view that takes key input returns `acceptsFirstResponder`
  and makes its focused state visible.
- **Terminal**: key input goes to libghostty (`terminal.rs`). For keys that overlap with browser shortcuts,
  decide which side receives them and keep it consistent.

## 2. VoiceOver

- Standard controls are read automatically. Give custom controls a role and a name.

| Purpose | objc2 (setters in `NSAccessibilityProtocols`) |
|---|---|
| Name | `setAccessibilityLabel` |
| Role (button, row, etc.) | `setAccessibilityRole` |
| Additional help | `setAccessibilityHelp` |
| Include in / exclude from accessibility | `setAccessibilityElement` |

- For image-only buttons, the description passed to `symbol_image` (second argument) is read as is. Don't add "button" (the role conveys it).
- Custom lists (such as sidebar tabs) must convey, per row, a name (the tab title) and whether it is selected.
- Exclude decorative images from accessibility.

## 3. Display settings

Read them from `NSWorkspace::sharedWorkspace()`, and when they change, observe
`NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification` on the `NSWorkspace` notification center and update.

| Setting | Method | What to do |
|---|---|---|
| Reduce transparency | `accessibilityDisplayShouldReduceTransparency` | Make custom translucent fills opaque (standard controls and Glass handle this automatically; the `NSVisualEffectView` in `ui::chrome_backdrop` also becomes opaque automatically) |
| Reduce motion | `accessibilityDisplayShouldReduceMotion` | Drop movement and scaling animations, or replace them with a short fade |
| Increase contrast | `accessibilityDisplayShouldIncreaseContrast` | Darken faint separators and light fills |
| Differentiate without color | `accessibilityDisplayShouldDifferentiateWithoutColor` | Don't convey state with color alone (add a symbol or text) |

## 4. Motion

- Use animation only to communicate a change of state. Durations are 0.15–0.25 s
  (`SIDEBAR_ANIMATION_DURATION`, `TERMINAL_ANIMATION_DURATION`, `TAB_MOVE_ANIMATION_DURATION`).
- When "Reduce motion" is on, movement animations become an instant switch or a fade.
- Don't make the user wait for an animation to finish (accept the next action even mid-animation).

## HIG

[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility),
[Keyboards](https://developer.apple.com/design/human-interface-guidelines/keyboards),
[VoiceOver](https://developer.apple.com/design/human-interface-guidelines/voiceover),
[Motion](https://developer.apple.com/design/human-interface-guidelines/motion)
