# Surface — Conventions

How Surface's code is written and reviewed. The contract it serves is
[`design.md`](design.md); what every component shares is in
[`../../docs/conventions.md`](../../docs/conventions.md) and is not repeated here.

## Where things go

| part | holds | touches the world |
|---|---|---|
| windows | the windows, the tray, the bridge between a window and its page, and which window shows which screen | yes |
| screens | pure: what each screen shows after a sequence of events, and when a card may be answered | no |
| pages | the React app, one entry per window (`app/`) | yes |

windows and screens are the crate `srava-surface`; screens is its
`screens` module.

Surface's seam ([`design.md`](design.md)) puts a rule about what a
component shows or sends in that component; a rule about how its
screen draws it lives in `screens`.

## Writing

- **A window is changed only through the windowing system's main-thread
  call** — on macOS. **On Linux a window is placed, sized, focused and
  parked only through `hyprctl`, queued on `platform::hyprland::later`**,
  the one thread that waits for a window to map, so a drop, its resize and
  its keyboard land in the order they were asked for. Showing is still
  Tauri's, and click-through GTK's. The two window rules (`apply`,
  `never_focus`) are set once from the main thread at start instead,
  before any window maps: queued, a window could map ahead of its rule. A
  deliberate divergence: under Hyprland the main thread cannot wait for a
  mapping, which happens only once it runs again.
- **A window is known only by its label**, and a page's action is taken
  only from the window that owns it. Under Hyprland a window is *found* by
  its title (`Spec::title`), the only name `hyprctl clients` reports: a
  deliberate divergence, held safe by every title being its own and
  literal
  (`addressing_every_window_has_its_own_title_hyprland_can_match_literally`).
  A page's action is still attributed by label alone. A new window is, in
  one change, its `Spec` and its command in `contract::builder` and its
  row in the design's window table; the app that runs it declares and
  grants the command in the same change.

## Screens

- **A surface is one folder in each of three places** —
  `src/screens/<name>`, `src/surfaces/<name>` and
  `app/src/surfaces/<name>`. A change to a surface touches that
  surface and nothing central. The one surface that consults another is
  the answer card, which asks the sessions panel where a reply is read
  and asks it to make way (`answer::turns::Conversing`), and nothing
  more: what one surface may read of another is a trait of its own. The
  one surface that shares another's words is the sessions panel's
  conversation, which reads a reply as the answer card reads it: it
  reads what was said with `screens::answer` (`view::from_agent`,
  `turns::event_of`, `screen::merge_tool`, `markdown`, `wording`),
  crosses it as the answer contract's `Block` and `Tool`, and its page
  draws it with srava's `Blocks` (`on="pane"`) and `Tools`. It
  reads them and drives nothing of the card.
- **A rule about what a surface shows lives in `screens`; where it is
  drawn lives in the rest of the crate.** A pure function outside
  `screens` belongs in it: there it is a rule a test reaches with no
  window.
- **Each surface draws through a trait of its own**, and anything that
  only hands a surface something gets a narrower one (`Grants`,
  `SoundSurface`); every trait method returns nothing, so a draw that
  fails goes to a log, never back into the system. A caller then cannot
  reach what it has no business driving.
- **A per-event rule goes in `view_of`; a rule that spans two events
  goes in `answer::screen::reduce`**, never in the page. If a page's test
  is the only thing holding a rule down, the rule is in the wrong place.
- **What a surface shows is one value, handed over whole** (`Screen`,
  `Frame`, `Panel`, `Card`, `Redraw`), never a stream of edits. What is
  on screen is then a function of the events alone.
- **Text a page shows or copies is decided in `screens`** — the
  listening line, a block's `copy`, a card's subject — and the page only
  draws it. The one exception is when a list row was worked in
  (`when.ts`): it is spelled in the person's locale, which only the page
  knows; its minute and hour are units of time, not durations anything
  tunes, so they are not tokens.
- **A protocol type is the schema's, imported where it is used**, never
  wrapped, re-exported or restated. A type in `screens::answer::event` that
  starts carrying protocol fields is a transcription.
- **Every type holding agent text, a person's words, where the pointer
  went, a device name or a folder path writes its own `Debug`**, printing
  kinds and lengths only (the root's Logging rule). What crosses to the
  page, which must show a device name or a folder path, goes nowhere else.
  Pinned by `what_the_card_is_told_never_debugs_the_agents_words`,
  `private_an_exchange_debugs_its_shape_never_the_words` and
  `a_device_and_a_folder_are_in_no_debug`.

## The windows

- **`#![deny(unsafe_code)]`, not `forbid`, and each site carries
  `#[expect(unsafe_code, reason = "…")]`.** A window's platform behaviour
  has no safe route; `deny` lets each use be justified locally where
  `forbid` would have to go entirely.
- **The raw-pointer cast to `NSWindow` is made only in
  `Surface::on_ns_window`, and it hands the window only to
  `platform::appkit`.** `AppKit` is touched nowhere else, and only on the
  main thread, where a mistake aborts rather than errors.
- **A window property is read back, never assumed**
  (`appkit::realised`). `AppKit` declines several in silence.
- **Placement and motion rules are pure functions in `window::`**, in
  each platform's own convention (`AppKit`'s y-up points; Hyprland's
  top-left pixels), with `appkit` and `hyprland` doing only the native
  calls. They are then tests on any host.
- **A window that is a place, not a card, is a plain Tauri window**: titled,
  opaque, never realised as an `NSPanel` and given no `appkit::Kind`. The
  settings window is the one. Its page paints its own ground and scrolls,
  because `surface.css` makes every body transparent and clips it; and on
  Linux, where the window rule parks every srava window, it is placed on
  the pointer's screen each time it is shown (`Surface::centre_on_hyprland`).
- **State a surface's rule and its window's presence share is changed
  under one lock, and the window is moved after it is released**
  (listening), or the lock is held only through calls that never take it
  back (consent). Two locks let a hide and an appearance interleave.

### The host↔page contract

- **Each surface's `contract.rs` holds one `Told` enum, one `Said` enum
  and one synchronous `#[tauri::command]`**, registered in
  `contract::builder`. A window can then be sent only its own kinds, and
  a rename fails to compile on both sides.
- **A command first checks `SPEC.speaks(webview.label())`, then
  `Newest::fresh`**, and only then acts. The label is the only
  attribution.
- **`bindings.ts`, `shared.css` and `design-system.css` are generated;
  never edit them.** They are regenerated from the Rust (types, doc
  comments, `tokens::TOKENS`) or `design-system.json`, which
  `bindings_ts_is_what_the_contract_generates`,
  `shared_css_is_what_the_constants_generate` and
  `design_system_css_is_what_the_json_generates` hold; run
  `UPDATE_BINDINGS=1 cargo test -p srava-surface --test bindings`,
  `UPDATE_TOKENS=1 cargo test -p srava-surface --test tokens` or
  `UPDATE_DESIGN_SYSTEM=1 cargo test -p srava-surface --test design_system`.
- **A contract type's name carries its surface** (`SettingsDevice`, not
  `Device`): specta names are global to `bindings.ts`, and two surfaces
  that name a type alike fail the export.
- **A page-side number is annotated
  `#[specta(type = specta_typescript::Number)]`**, the one way specta
  exports an `f64` as `number`.
- **A plugin is called from Rust; no page calls one.**
- **The page sends words; Surface builds the component's value with its sole
  constructor** (`SettingsValue::into_value`) and shows the latest page
  again with the refusal, so a value that is refused is never forwarded.
  Pinned by `a_chord_this_platform_cannot_watch_is_refused_on_the_page`.

### Pages

- **ESLint strict and `tsc`, with no warnings.**
- **A page reaches Tauri only through `app/src/bridge` and the generated
  bindings**, and never imports `@tauri-apps/api/event`. ESLint's
  `no-restricted-imports` holds it; numbering, the handshake, the frozen
  `receive` and synchronous drawing are rules in one place.
- **A page installs its route, then says `ready`.** Said earlier, the
  re-send can land before anything routes it.
- **A page draws synchronously (`store.set`, `mountSurface` use
  `flushSync`) and measures at once, again after a frame, and after
  `document.fonts.ready`**, posting later reads only when the size moved.
  A hidden window runs no animation frames, so a measurement that waited
  for one would never come.
- **A page reports what it measured; it never sizes or places its
  window.**
- **A body never scrolls itself to the end.** Overflow opens at the first
  line; a redraw of the same reading keeps the reader's place
  (`reading.ts`). The one exception is the conversation, which is read
  from its newest exchange: it opens there, and goes there again when the
  person asks something new — typed there or aloud — never for the
  agent's streaming.
- **Agent text is React text**: no `innerHTML`, `outerHTML`,
  `insertAdjacentHTML`, `dangerouslySetInnerHTML`, `eval` or
  `new Function` (ESLint), and no auto-linking. A link's URL is shown,
  never followed.
- **What can be copied is the block's `copy` from Rust**; a page never
  derives copy text.
- **Looks live in `components/`; a page writes layout only** (G4): flex,
  grid, gaps and padding, overflow, clamping, position, window geometry by
  name, and compositing hints (`will-change-*`). A look is a
  component's variant (`cva`), never a `className` a page passes. A missing
  piece is built as a component, with a story (G5), before a page uses it;
  stock shadcn first, a srava component only where shadcn has no fit
  (review). No hand-written value anywhere (G2). Files in
  `src/design/ratchet.json` are exempt while they move; the list only
  shrinks, and a folder held whole — `components/srava/` and every page,
  `src/surfaces/` — never returns to it.
- **A class is written whole, where the guards can read it** (G3) — a
  literal in `className`, `cn()` or `cva()`, or a same-file constant
  holding one; never built from pieces, nor reached through an import, a
  member or a call. A `className` prop passed through, the `className` of
  a same-file object literal, a component's props (a PascalCase
  function's first parameter) or a design-system (`@/design/*`) object,
  and a call to a `cva`-built function or to the `cn` imported from
  `@/lib/utils` are read where they are written; any other prop, or
  parameter, is refused: a look reaches a component as a variant, a
  layout as its `className`, and the guards see both. The one other
  parameter read is those of `cn` itself in `src/lib/utils.ts`, where
  classes are merged, not written. Tailwind
  reads source as text and skips a class it does not know in silence, so
  the guards (`guards/`) ask its own compiler about every one.
- **A library component before a custom one**; a custom one only where
  none fits, in `src/components/srava/`, composed from shadcn's parts: the
  panel and pane grounds, the rail, the session list and its rows, the
  pane's small buttons (shadcn's `Button` at the design's size), the
  not-yet-wired glyphs, plain text, a reply's `Blocks`, its steps row and
  `Tools`, the asked bubble and the composer (shadcn's `InputGroup` as the
  design's pill), the listening panel's row, waveform and line
  (`hud.tsx`), the consent card's bare card, command, permission and
  explanation (`consent-card.tsx`), and the settings window's sheet,
  titles and notes (`settings-sheet.tsx`). The overlay's trail is drawn by its page's
  stylesheet, from theme variables alone, because no element React
  renders draws it. A srava component writes the theme's classes alone —
  shadcn's colour names (`bg-background`, `text-muted-foreground`) and
  Tailwind's scale, both filled from the design system — and fixes its
  own `data-ds-mode` where its design does.
- **`components/ui/` is stock shadcn**, added from the registry and never
  edited but for the `cn` import; it draws in the design system because
  the theme it reads is the design system's.
- **A control the design draws before srava does anything with it is
  drawn, not wired**: `aria-hidden`, not focusable, never a button that
  does nothing (the sessions rail, its search).

### Design tokens

- **Every design value is `design-system.json`'s, and enters through
  `theme.css` alone.** The JSON is shadcn's theme re-valued; nothing after
  it names the tool it was drawn in (G6). `tests/design_system.rs`
  generates `design-system.css` from it: each primitive colour as
  `--ds-<family>-<step>`; each semantic colour as shadcn's own variable
  (`--background`, `--ring-error`), a `var()` of its primitive, light on
  `:root`, dark under `prefers-color-scheme: dark`, and each again under
  `[data-ds-mode]`; and Tailwind's design namespaces — colour, radius,
  shadow, spacing, text size and text shadow, weight, face, blur — cleared
  and refilled from the JSON, with its faces as `font-sans`, `font-heading`
  and `font-mono`. A stock
  shadcn class (`h-8`, `rounded-md`, `text-sm`) then draws in the design
  system, and a value the JSON does not hold has no class (G1). Colour is
  `@theme inline`, so a utility resolves its colour where it is used; the
  rest are real variables, because stock shadcn reads some itself
  (`var(--radius-md)`). `--radius` is the JSON's `lg`, as shadcn's own
  theme sets it. Whether the reset is whole is G1's to say: the theme
  pages are built with has none of Tailwind's own design values.
- **Spacing is the JSON's unit.** The unit is what the JSON's
  out-of-scale steps agree on (`"2.5": 10` is 4px); every named length is
  on its grid. `--spacing` is that unit, and a class is one of Tailwind's
  steps of it — whole or quarter (`p-2`, `p-2.5`). The JSON's eighth
  steps (`1.375`, 5.5px) have no class; a quarter step it does not list
  (`p-1.75`) compiles, and is review's to refuse.
- **Text sizes are the JSON's paragraph styles**: `text-xs`, `sm`,
  `base`, `lg` are `paragraph-mini`, `-small`, `paragraph` and
  `-large`, size, line height and letter spacing together. A weight is
  Tailwind's name for its number (600 is `font-semibold`).
- **A part a design value does not reach is changed to one the JSON
  has**, never given a value of its own: the JSON gains a value only by
  being re-exported. A faded colour (`/50`) and line height or letter
  spacing by name are not the JSON's either, and stay in
  `components/ui/` (G7).
- **The ground is the native material on macOS**, but for the sessions
  panel and the answer card, which paint their own. A page that stands
  on the material marks its `<body data-material>`; off macOS that page
  paints `bg-background` in its place (`theme.css`), and a page without
  the mark stays clear. A page that paints its own panel draws its shadow
  too (`shadow-xl`), never the window server: its `#root` holds the room
  for it (`--shadow-side`, `--shadow-below`, the shadow's reach), and Rust
  sizes its window with `size::with_shadow` and keeps the pointer off
  that room from the same size (`place::within` read on macOS,
  `place::input_region` as the window's input region on Linux), so the
  room is clear to the hand as to the eye.
- **A part drawn in one mode whatever the desktop's carries
  `data-ds-mode="light"` or `"dark"`**; the generated CSS gives that
  subtree the mode's variables. The subtree sets its own text colour
  (`theme.css`'s base layer), so words that name none never inherit the
  desktop's, and Tailwind's `dark:` variant follows it: dark inside a
  `"dark"` subtree, and on a dark desktop only outside a `"light"` one.
- **What the pages name that is code's, not the design system's, is a
  theme name too**, in `theme.css`'s `@theme inline` block reading
  `tokens.css`: motion (`duration-row-fade`, `ease-wave`) and counts
  (`line-clamp-answer-head`, `line-clamp-explanation`). A component
  writes the name; no class reads `(--token)` (G2).
- **What a part must say that Tailwind has no class for, and is no
  value, is an `@utility` in `theme.css`** (`transition-height`,
  `direction-rtl`), never an arbitrary class (G2). A line runs backward
  by style, not by HTML `dir`, which would tell assistive tech that its
  English words are written right to left.
- **An icon is lucide's**, at the size its component sets (`size-4`); a
  logo is its exported file, in `app/src/design/logos/`, at its own size.
- **A value the page shares with Rust is a row in `tokens::TOKENS`**,
  generated into `shared.css`; nothing else may declare that custom
  property. These are srava's own lengths — window and panel sizes — not
  design values. A length a page sizes something by is named there too
  (`Named`), and generated as a Tailwind name reading the property —
  a width, max height or size (`w-answer`, `w-consent`,
  `size-peek-handle`), a spacing (`--spacing-*`: `px-hud-x`,
  `w-wave-bar`) or a line height (`--leading-*`: `leading-hud-line`) —
  which a component writes; a page writes the sizes and spacings as
  window geometry (G4), never the line height, which is a look. A value
  only the page has is in `tokens.css`; a value only Rust reads has no
  CSS copy.
- **No length or duration is written outside `tokens.css` and
  `shared.css`** in a shipped stylesheet, page or script (a script reads
  a page-only token through `design/token.ts`); a page's stylesheet
  writes none at all (G2). Every face the design system names is bundled
  (`app/src/design/fonts/`, each with its SIL OFL 1.1 licence): a webview
  has no font book to fall back on, and srava draws the same offline.
- **Motion, breakpoints and containers are not design values** and stay
  Tailwind's. Component variants are shadcn's `cva` variants.

## Changing

- **A new screen** is a row of the window table and a window, in one
  change, with the `mounted` test updated: its window-table row, its
  window, its `Spec`, its command, and the capability its user grants.
- **A new page message** is a `Told` or `Said` variant, the command that
  carries it, and the regenerated bindings.
- **A new token** is a `tokens::TOKENS` row and the regenerated
  `shared.css`.
- **A design-system change** is a re-exported `design-system.json` and
  the regenerated `design-system.css`.
- **A new surface** is one folder in each of the three places (Screens).

## Testing

- **A rule is tested in `screens`, with no window.**
- **Surface's tests use no other component's substitutes**: they call
  its screen ports and render into small recorders of their own beside
  each test.
- **A protocol value a test builds lives in `tests/support/fixtures.rs`**,
  as the smallest value that makes the claim, and panics if it cannot be
  built. The crate's unit tests include the same file, so it lives in
  one place. A value of a type of Surface's own lives in a
  `#[cfg(test)] fixtures` module beside that type.
- **`tests/structure.rs` also refuses dev-only edges**, beyond the
  import rule it pins ([`design.md`](design.md) §3). Its filter treats
  each platform's native binding differently: `objc2`'s crates on
  macOS are external, so the filter never even sees them; on Linux
  `srava-hyprland` is a workspace crate, named in the test explicitly,
  since `hyprctl` is reached as a subprocess rather than through an
  FFI crate.
- **A test is named for the guarantee it pins** (`mounted_…`,
  `inert_…`, `consent_…`, `armed_…`, `keyboard_…`, `carried_…`,
  `attribution_…`, `addressing_…`, `choosing_…`, `paging_…`).
- **A test that needs a window server is in `tests/surfaces.rs`,
  skips visibly without one, and is `#[ignore]` when it needs the main
  thread.** A test that passes for want of a platform is worse than one
  that is absent.
- **A browser-only check is a Vitest test beside its component**
  (`<Surface>.test.tsx`), run in WebKit (`npm test`), with prototypes
  frozen as the app runs them (`src/test/freeze.ts`), the host mocked
  by `src/test/host.ts`, and the desktop's light or dark appearance set
  by `onDesktop` (`src/test/scheme.ts`).
