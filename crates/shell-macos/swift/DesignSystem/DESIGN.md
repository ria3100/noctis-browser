# DesignSystem

A SwiftUI design system for Mac apps on macOS 26 and later: the values every screen is built from, the parts, and the rules for Liquid Glass and motion. It knows nothing about any one app; parts that only make sense in one app (an address bar, a tab row) are built in that app from these.

The look is monochrome. Character comes from glass and motion, not from color: there is no brand color and no per-item color.

## Principles

1. **Content first.** Controls stay quiet. Glass is for the window's frame and for controls that float over content, never for content.
2. **Standard controls first.** A system control follows OS updates and the user's settings by itself. Draw a part only when no system control gives the look a screen needs, and keep the system's behavior: keyboard focus, Return and Esc, VoiceOver, the disabled look.
3. **Every value is a named step.** Pick by role and write the name, never the number.
4. **State never rests on color alone.** On and off, selected, errors and status also differ by fill, symbol, weight or text.
5. **The user's settings win.** Reduce Motion, Reduce Transparency, Increase Contrast and the theme change how parts look and move; each rule below says how.

## Values

### Spacing (`Spacing`)

| Step | Value | Use |
|---|---|---|
| `tight` | 2 | a label and its description; buttons in a cluster |
| `small` | 4 | a small mark and its owner |
| `standard` | 8 | an icon and its text; controls; rows; the inset of floating panels |
| `medium` | 12 | padding of panels and form rows |
| `large` | 16 | groups, window margins, indents |
| `section` | 24 | sections |
| `column` | 32 | columns of a page in a fixed window (the tour) |
| `page` | 64 | the side inset of a page that fills a fixed window |

The closer two things are related, the narrower the gap.

`formInset` (16, the same as `large`) is where text starts in a form, measured from the edge of the cards: the page title (`FormTitle`), section headings and the text of every row start there, so their left edges line up.

### Radius (`Radius`)

| Step | Value | Use |
|---|---|---|
| `button` | 6 | small buttons, icon buttons |
| `row` | 8 | rows, inputs, selection |
| `panel` | 10 | panels and cards on a surface |
| `floating` | 16 | glass panels: suggestions, confirmation bars |
| `floatingLarge` | 22 | large glass panels: a command palette |
| capsule | half the height | floating bars, search fields, badges (`Capsule()`) |

Corners inside a rounded container are concentric with it: rows use `ConcentricRectangle` with the row radius as the minimum, and the container sets `.containerShape(.rounded(…))`. With the standard inset of 8, a row inside a `floating` panel comes out at 8.

### Text (`TextRole`)

| Role | Size | Use |
|---|---|---|
| `caption` | 11 | notes, descriptions, details |
| `body` | 13 | body text and controls |
| `listRow` | 14 | rows of a sidebar list |
| `heading` | 17 | headings, large search fields, a palette's field |
| `title` | 22 | page titles |
| `lead` | 14 | introductory text under a display title |
| `display` | 30 | the title of a page that greets (the tour's first and last pages) |

The system font only; monospaced only for code (`codeText()`). Set text apart by color first (text, secondary, tertiary), then weight, then size; at most three sizes on one screen. Text that can be cut off truncates (titles at the end, addresses in the middle) and shows the whole text in a tooltip.

### Sizing (`Sizing`)

| Name | Value |
|---|---|
| `control` / `controlLarge` | 24 / 32: buttons |
| `field` / `fieldLarge` | 28 / 48: fields and search fields |
| `floatingBar` | 28: bars in a toolbar (address, find) |
| `row` | 32: list rows |
| `iconButton` / `toolbarButton` | 22 / 28 |
| `icon` | 16: icons in rows |
| `focusRing` | 3 |
| `disabledOpacity` / `pressedOpacity` | 0.4 / 0.75 |
| `switchWidth` / `switchHeight` | 44 / 24: a switch's track (`switchKnobInset` 2 around the knob) |
| `tile` / `tileIcon` | 120 / 56: a shortcut tile's width and its icon square |
| `helpText` | 260: the text of a help popover |
| `formField` | 240: a field in a form row |
| `choiceCell` | 150: the narrowest cell of a `ChoiceGrid` |
| `appIcon` | 112: the app's icon on a page that greets |
| `barButton` / `largeButton` | 96 / 180: the narrowest buttons of a bar of steps and of a greeting page |
| `previewWidth` / `previewHeight` | 340 / 230: a drawn preview of a browser window |
| `stepDot` | 7: a dot of a `StepIndicator` |
| `sidebar` | 240: a sidebar, or a list of categories beside content |
| `searchWidth` | 640: the column of a screen built around one search |
| `formWidth` | 720: the widest a form grows, centered in wider space |

### Color (`ColorRole`, `Fill`)

Each role is a system semantic color, so it follows the theme, the accent color and Increase Contrast. Never write a color value.

| Role | System color | Use |
|---|---|---|
| `text` | label | body, titles, primary symbols, the selected row's text |
| `secondaryText` | secondary label | descriptions, details, subdued symbols |
| `tertiaryText` | tertiary label | marks that can go unread: a field's clear button (instructions and hints use `secondaryText`) |
| `secondaryTextOnGlass` | black at 0.55 in light, white at 0.78 in dark, secondary label with Increase Contrast | secondary text and symbols on the window's glass |
| `placeholder(increasedContrast:onWindowGlass:)` | label at 0.6, 0.66 with Increase Contrast; on the window's glass 0.66 in light and 0.8 in dark | a field's placeholder: at least 4.5:1 on a field in both themes, lighter than typed text |
| `window` | window background | the window's frame; the layer under reading glass |
| `page` | text background | content surfaces; the title of a primary button |
| `knob` | white | the knob of a switch, in both themes as the system's |
| `accent` | control accent | notification dots |
| `focusRing` | keyboard focus indicator | the focus ring |
| `danger` / `warning` / `success` | system red / orange / green | errors and deleting / needs a look / done |

The fills are the text color at an alpha, used as shape styles (`.background(Fill.hover, in: shape)`); AppKit drawing uses `Fill.nsColor(for:)` at draw time.

| Fill | Light | Dark | Use |
|---|---|---|---|
| `card` | 0.025 | 0.045 | the surface of a card |
| `hover` | 0.05 | 0.09 | under the pointer; the faint fill of fields |
| `selected` | 0.10 | 0.18 | selected, current, pressed, on |
| `border` | 0.14 | 0.14 | borders and separators |
| `on` | 0.80 | 0.50 | the track of a switch that is on |

With Increase Contrast every fill is twice as strong, except `on`, which goes to 1.0 in light and 0.65 in dark so the white knob stays visible on it.

Selection, toggles that are on, progress and highlights use the text color and the fills, not the accent. A selected row keeps the text color on the selected fill. A color with a meaning in one app only (a mode, a kind of item) stays where it is used, not in the roles; the app's own notes list those with the reason.

## Parts

Every part has these states, each visible without color: normal; hover; pressed; focused (a ring in the focus color around the part's shape); disabled (the whole part at 40% and it does not react). Rows also have selected. The gallery shows every part in every state.

| Part | Use it for | Notes |
|---|---|---|
| `Button("…").buttonStyle(.primary)` | the one action a screen leads to | at most one per screen; filled with the text color |
| `.buttonStyle(.normal)` | every other action | the hover fill; the selected fill under the pointer |
| `.buttonStyle(.destructive)` | deleting or removing | red title on the normal fill; an irreversible action still asks first |
| `.controlSize(.large)` | large buttons | 32 tall instead of 24 |
| `IconButton` | an action shown as a symbol | always has a label (VoiceOver and tooltip; `tooltip` replaces the latter when it says more, such as a shortcut); `isOn` shows the selected fill and the filled symbol; `.toolbar` size in toolbars |
| `InputField` | a line of text | `error:` turns the border red and shows the reason below with a symbol |
| `TextArea` | longer text | Return starts a line, Tab moves on; the window decides ⌘Return |
| `SearchField` | searching a list as you type | `.large` for a screen built around one search; it searches on Return. `onCommand` sees keys first (arrows through results, Esc on an empty field to leave); `onMake` hands over the field to focus it |
| `TextInput` | the base of fields, for fields a part draws itself | AppKit's field editor, so input methods, undo and services behave as in any Mac field; Return, Esc and arrows reach `onCommand` only when no text is being composed |
| `Badge` | a count or a status beside something | status badges add a symbol in the status color |
| `StepIndicator` | where a sequence of pages is (the tour) | a dot per step `stepDot` wide, `standard` apart; the current one in the text color, the others in the tertiary text color; one element for VoiceOver that reads the given label ("Step 2 of 5") |
| `ChoiceGrid` | many choices for one item (a site's permissions) | a captioned control per choice under a form row; cells at least `choiceCell` wide wrap onto more lines when narrow, so every choice stays in reach without scrolling sideways |
| `FormTitle`, `Card`, `SectionHeader`, `FormSection`, `SettingsRow` | settings and other forms | a page title, then headings each over a card of rows with lines between them; the title, headings and row text start at `formInset`; a heading for an installed item (an extension) shows its icon `Sizing.icon` before the name; a list row's `revealsControl` shows its control on hover or focus, and always with VoiceOver or Full Keyboard Access on, since a transparent control leaves the accessibility tree; in a narrow form the control goes below the name |
| `FormLinkRow` | a row in a form card that opens something (a search result, a sub-page) | title, detail and a chevron; its text starts where `SettingsRow` text does |
| `Toggle(…).formSwitch()` | an on/off setting in a form row | the track is `Fill.on` when on and `Fill.selected` when off, in the key window or not, so on reads at a glance without the accent; VoiceOver gets a standard switch; the row gives its name |
| `HelpButton` (`Help`) | a longer explanation of a setting | a muted "?" after the name; tooltip and, when pressed, a popover `helpText` wide that Esc closes on its own; VoiceOver reads its label |
| `ListRow` | a clickable row in a list; a detail that does not fit beside the title keeps up to a third of the row, and the title truncates | one button for VoiceOver, named with the title and the detail |
| `FloatingList` | suggestions or results floating under the control they belong to | reading glass; see "Lists in floating parts" |
| `Tile` | a page to open with one click, in a grid of shortcuts | the site's icon, else the title's first letter; `symbol:` for an add tile |
| `EmptyState` | an empty list or page | what is missing, how to fill it, and the actions that do |

Parts pressed with the pointer react the same way: the pressed look appears at once and goes back with the `press` motion; hover fills fade in and out with the `hover` motion. Parts have no decorative motion.

### Wording in parts

- Button titles are a verb or a short verb phrase, with "…" when the action asks for more.
- A placeholder describes the content of a field; it is not an instruction.
- An error under a field says what to change.
- A setting's description adds something its name does not say, in one short line. A longer explanation goes behind a `HelpButton`, except what a setting deletes, sends outside the app, costs or risks: a short note on that stays on screen.

### When to use the system's controls

Use the system control, without wrapping it, whenever it exists: `Toggle` (with `formSwitch()` for settings that apply at once: the system switch shows on only by the knob's position outside the key window and takes the accent color in it), `Picker`, menus, `.help` tooltips, `Divider`, alerts, sheets and their standard buttons, text selection. A part is drawn here only when the look a screen needs has no system control, and it must keep the behaviors listed in the principles.

## Glass

Three layers, never mixed:

- **The window's glass** is one piece behind everything in a window (see "The window's glass"). The frame around the content (toolbar, sidebar, margins) rests on it and draws no background.
- **Surfaces** (`.surface(.window / .page / .card / .field, in:)`) are what rests on it: content, cards, fields at rest, and the frame of a window without glass. They are opaque or faint fills.
- **Floating glass** (`.floatingGlass(_:in:)`) is only for controls that float over content: bars while they are edited, suggestions, palettes, confirmation bars, find bars. Never on content, never on list rows, never on top of other floating glass, and over the window's frame only where they hang over from the content.

Use the system's glass (`glassEffect`, `GlassEffectContainer`); do not imitate it with blurs.

### The window's glass

The look is settled: the system's regular glass with no color of its own, so that the frame stays light and shows what is behind the window. What is hard to read on it is fixed in the text (its color, and how it blends), never by making the frame denser. Not used:

- **A layer of color that dims the frame**: it hides what is behind the window. Only Increase Contrast asks for one.
- **A blur under the glass**: the glass has its own; a second one turns it into a flat color and is one more layer to draw.
- **Clear glass**: it hardly blurs, so shapes behind the window compete with the text.
- **A tint**: the look is monochrome, and the color comes from what is behind the window. The glass's `tintColor` also turns against the theme in an inactive window: lighter in dark, darker in light.

How it is built:

- One piece per window, at the very back of a clear window. It reaches well past the window (100), so that neither the light on its edge nor its round corners show.
- Its corner radius is large (300). Active glass spreads light and dark behind it inward from its nearest edge, about that deep; with small corners the spread changes direction along each corner's bisector, which shows as a diagonal line in the frame.
- Never a second piece for a part of the frame, so that no seam shows and glass never lies on glass.
- The app keeps its style and color in one place (in Noctis `tokens::glass` in `src/ui/tokens.rs`). What color there is, with Increase Contrast, is a layer right under the glass.
- A panel of content on the frame (a conversation, a terminal, a new tab page) is a layer of the window color at 0.87 or more, without a blur of its own.
- What covers the frame hides what it covers, since it has no background to cover it with.
- **Reduce Transparency**: the glass goes and the frame is an opaque gray (white 0.92 in light, 0.19 in dark), so pages and panels keep their edges. Panels become opaque.
- **Increase Contrast**: the layer is the window color, 0.4 in light and 0.6 in dark while the window is active, 0.55 and 0.75 while it is not.

The lowest WCAG ratios over white, black, gray and four saturated colors behind the window, measured in window captures as for reading glass below:

| Theme | Window | Text | Secondary text | Toolbar symbols | Address | Settings search placeholder |
|---|---|---|---|---|---|---|
| Light | active | 10.0 | 4.8 | 3.3 | 6.8 | 4.9 |
| Light | inactive | 9.3 | 5.0 | 3.2 | 6.4 | 4.6 |
| Dark | active | 6.1 | 4.7 | 3.0 | 4.2 | 4.0 |
| Dark | inactive | 6.0 | 4.4 | 3.1 | 4.0 | 3.8 |

In dark, what falls under 4.5:1 does so only over white, yellow or green: the address is already white, and secondary text and placeholders stay weaker than the text beside them.

Secondary text there is `secondaryTextOnGlass` with `.windowGlassInk()`, which blends it with the glass in light only: in dark, blending makes it as white as other text over a light background. A field on it gets `.onWindowGlass()`, which makes its placeholder stronger.

To change the glass or the text on it, look at it over a light, a dark and a saturated background, in light and in dark, with the window active and inactive. Each of the four is judged by itself: glass changes with the active state, and one does not follow from another. Then measure the table again.

### Roles

| Role | For | Treatment |
|---|---|---|
| `.control` | something acted on, not read: a bar being edited, a round button | regular glass, interactive (reacts to the pointer) |
| `.reading` | a part whose text is read or which asks for a decision: suggestions, palettes, confirmation and find bars | regular glass over a layer of the window color: 0.6 in light, 0.8 in dark (dark glass picks up more of the page's color), with an edge in both themes |

A part that rests on the window and floats only while active (an address bar at rest in a toolbar, glass while edited) passes `isActive:`; at rest the glass is `.identity` and the part draws a surface instead. Glass over a plain toolbar only looks like a grey capsule, so a bar at rest in a toolbar stays a surface.

### Legibility

Reading glass was chosen by measuring text contrast over a light, a dark and a saturated page, in both themes. The numbers are WCAG ratios of the text color (glyph cores) against what is behind it in window captures; the lowest over the three pages:

| Theme | Text | Secondary | Tertiary |
|---|---|---|---|
| Light | 7.6 | 3.7 | 1.9 |
| Dark | 11.7 | 4.7 | 2.7 |

Secondary text in light stays under 4.5:1 even on an opaque surface, because the system's secondary label color itself is about 3.9:1 on white; tertiary text is meant to be skippable. Do not put text that must be read in the tertiary color, and do not put a decision only in secondary text.

### Containers

Shapes in one `GlassEffectContainer` melt together when they come within the container's spacing, and only shapes in one container can turn into each other. So:

1. Put parts in one container only if they turn into each other or belong to one control: an address bar, its suggestions and the palette it turns into.
2. Give every other floating part its own container: a find bar, a confirmation bar.
3. Keep the container spacing at or below the gap between its parts at rest (`Spacing.standard` for a bar and the list hanging from it), so they do not merge until they are meant to.
4. Shapes that turn into each other share one `glassEffectID` in one namespace. Without Reduce Motion they change shape; with it, they get no shared identity and fade in place.
5. When two floating parts would overlap, one steps aside (hides) while the other floats: glass never lies on glass.

### Settings

- **Reduce Transparency**: glass becomes the opaque window surface with a border (`.identity` glass), keeping its shape and position.
- **Increase Contrast**: reading glass carries more window color (+0.2), glass shapes get a border, the fills double and placeholders darken.
- **Light theme**: glass gets the same border, since against a white page it has no edge of its own.
- **Dark theme**: reading glass gets it too, since its layer matches a dark page.
- **Secondary text on reading glass**: `.readableSecondary` (white at 0.78 in dark, black at 0.65 in light), which is `secondaryText` everywhere else. The system color falls below 4.5:1 there.
- **Theme**: everything follows the system's appearance. Small glass parts may switch between light and dark glass on their own to stand out from what is behind them; text inside follows.
- **Theme changes while running**: glass in an `NSHostingView` keeps the look it was first drawn with when the window's appearance changes, while colors around it follow. A host that holds glass watches its window's `effectiveAppearance` and makes its SwiftUI view again when the name changes; keep the view's state outside it so nothing is lost.

### Lists in floating parts

A scrolling list stops at a row boundary (`n × Sizing.row`) and gets the same inset on all four sides. `.fadingScrollEdges()` fades out the row at an edge while more rows lie beyond it, so the list says it continues without cutting text through. Keyboard selection keeps one row of context ahead of it, so the selected row never sits on a faded one.

## Screens

Two screens show how the parts make a whole page.

- **Settings**: the categories where the sidebar is (`Sizing.sidebar`): a heading with a close button, a `SearchField`, then a `ListRow` per category. Without room for both, a bar above the page holds the categories as a menu with the close button, and the `SearchField` below them. The chosen category fills the page panel on the page surface: its title in `title`, then `FormSection`s `section` apart, at most `formWidth` wide and centered, starting two `section`s from the top. Rows hold system controls (`Toggle` as a switch, `Picker`), text buttons, or an `InputField` `formField` wide whose error shows under it; a longer explanation goes behind a `HelpButton` after the row's name, a short one under it. Typing in the search field lists the matching rows of every category as `ListRow`s (the row's name, its section as the detail) grouped by category, and hides the categories without matches; choosing one, or Return in the field, opens its category, scrolls to the row and highlights it briefly (at once with Reduce Motion). With no match, an `EmptyState`. An irreversible action (clearing data) asks in a sheet whose default button (Return and Esc) is Cancel.
- **New tab**: a large `SearchField` `searchWidth` wide, 18% of the way down (two `section`s at least); under it a grid of `Tile`s and the recently closed tabs as `ListRow`s under a `SectionHeader`. With text in the field, a `FloatingList` hangs from the field's bottom edge and grows down from it (the only glass on the page); the first row opens or searches for the text, Return opens the highlighted one. With no shortcuts and no closed tabs, an `EmptyState` with the action that adds one.

## Motion (`Motion`)

| Role | Normal | Reduce Motion | Use |
|---|---|---|---|
| `hover` | ease out, 0.15 s | the same (color only) | hover fills, color changes |
| `press` | spring, 0.15 s, no bounce | at once | release after a press |
| `fade` | ease in and out, 0.15 s | the same | content appearing in place |
| `slide` | ease in and out, 0.25 s | at once | rows sliding, a sidebar opening |
| `morph` | spring, 0.25 s, bounce 0.15 | ease in and out, 0.15 s, without moving | glass shapes turning into each other; floating parts showing and hiding |

An item that was searched for or linked to gets the selected fill, holds it for `Motion.highlightHold` (1.2 s) and fades it out with `fade`; with Reduce Motion it appears and goes at once.

Apply a role with `.animation(.morph, value:)` (it follows Reduce Motion by itself) or `withMotion(_:reduceMotion:)` from code. `moves(reduceMotion:)` says whether a role still moves things; when it does not, parts swap with a fade instead of changing shape.

Rules:

1. Motion explains where something comes from. A part grows out of the control that opened it, from the same edge or corner: a find bar opens as a circle in the corner under its button and widens away from it; a palette grows out of the address bar.
2. Interrupting is always allowed. Changes go through springs or animatable geometry, so reversing midway changes direction from where the shape is, without a jump.
3. Fixed edges stay fixed. A shape anchored at a corner keeps that corner still while it grows and shrinks.
4. No decorative motion: nothing moves that does not show a change.
5. `EnvironmentValues.motionSlowdown` slows every role, for checking motion frame by frame.

## Exceptions

When a screen needs something these rules do not cover:

1. Use a system control if one exists.
2. Otherwise build it from the parts and steps here.
3. If it still needs its own value, keep it as a named constant where it is used, with a comment saying why, and leave the scale alone.
4. If the same need comes up in a second place, make it a step or a part and describe it here.

## Gallery

`DesignGallery` (in Noctis, launched with `NOCTIS_DEBUG_DESIGN=1`) shows every part in every state, in light and dark side by side (one above the other where the window is too narrow for both), with the window's glass and floating glass over a light, a dark and a saturated background, and switches for Increase Contrast, Reduce Transparency and Reduce Motion. `GalleryWindowController.export(to:)` writes one image per page and setting (`<page>.png`, `<page>-contrast.png`, `<page>-opaque.png`) for regression checks; it captures a window kept behind the others. The app passes the values of its window glass to the gallery, so the sample has none of its own; it follows the active state of the gallery's window, which is inactive in the images. Its Increase Contrast switch does not reach the system's semantic colors, which follow the system's setting. On screen, rows of samples that are wider than their column go on further lines; the exported images are 1320 wide and keep them whole.

The same switches apply to a running screen with `NOCTIS_DEBUG_ACCESSIBILITY` (a comma-separated list of `contrast`, `opaque` and `still`; `accessibilityPreview`), for checking it without changing the system's settings.
