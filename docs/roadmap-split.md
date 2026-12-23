# Split Roadmap

The plan for the split agreed in [#4](https://github.com/bea4dev/shoji-bar-4/issues/4): the
components in a library (`shoji-bar-4-core`), the layout in the binary (`shoji-bar-4`), and custom
shells as ordinary crates that depend on them. Each step is one PR into `split`.

![Layers of the UI and where each piece goes](../assets/hybrid_en.png)

The layers and `Part` / `Cx` / `Motion` follow the proposal in #4. Items marked with ★ go beyond that
proposal and are open for discussion.

## Target layout (from the proposal in #4)

```
shoji-bar-4-core/        components and machinery only; no layout decisions
├── context.rs           Cx, IslandState, Part
├── motion.rs            Motion (springs, delays, stagger)
├── layout.rs            row(), column(), spacer(): combine Parts
├── bar/
│   ├── mod.rs           Bar { left, center, right }, Bar::open(output)
│   ├── island.rs        Island: the frame (shape, padding, hover, click, highlight, entrance)
│   ├── clock.rs         time(), date()                       parts
│   ├── status.rs        wifi(), bluetooth(), volume(), battery()
│   └── workspaces.rs, window.rs, media.rs, tray.rs, launcher.rs
├── panels/              PanelDef and the contents of each panel
├── dock.rs, lock.rs, notify.rs, osd.rs, settings.rs, theme.rs, wm.rs, ...
└── run.rs               run(root): starts the shell, handles `msg` and `preview`

shoji-bar-4/             the shell as shipped: arranges the parts, sets the overall style
├── src/lib.rs           pub fn bar() -> Bar, pub fn motion() -> Motion   (the stock layout, public)
└── src/main.rs          shoji_bar_4_core::run(layout(), |layout| ...)

my-shell/                someone who wants their own shell: an ordinary crate that depends on
                         shoji-bar-4-core (and, optionally, shoji-bar-4 to start from the stock layout)
```

Four layers, each one customizable on its own:

```
Bar          where the islands go (left / center / right)
 └─ Island   the frame of an island: shape, padding, click, highlight, entrance animation
     └─ layout   how the parts inside are arranged (row / column)
         └─ Part     a single component: clock::time(), status::wifi(), ...
             └─ data     settings(), battery(), network(), ... (as today)
```

## Rules for every step

- One PR = one branch, started from an up to date `split`, with small atomic commits: each one builds
  and passes `cargo test --workspace`.
- Verify with preview and tests: a refactor must not change what is drawn, so
  `shoji-bar-4 preview bar` and `preview quick-settings` give the same image before and after.
- The PR text explains what moves, why, and how it is wired.

## Steps (PRs)

1. Refactor: core crate ([#12](https://github.com/bea4dev/shoji-bar-4/pull/12))
   - [x] make repo a cargo workspace
   - [x] public entry points for wayland layers
   - [x] move into shoji-bar-4-core
   - [x] call to run in the clean main
   - [x] fix docs describing workspace updating pointers to code
   - [x] only the binary is a default member (the core was included by mistake)

2. Refactor: stock layout as `bar()`
   - [x] re-export `anti_webui` and `anti_webui_md3e` from the core, so a shell depends on the core
         only (suggested by bea4dev in the review of #12)
   - [x] `shoji-bar-4` has a library target (`src/lib.rs`)
   - [x] `Bar { left, center, right }` in `bar/mod.rs`
   - [x] `Island { id, build }` in `bar/island.rs`, with `Island::new(id, build)`
   - [x] each island in its own file under `bar/`: `launcher.rs`, `workspaces.rs`, `window.rs`,
         `clock.rs`, `media.rs`, `tray.rs`, `status.rs`; the frame they share (`bar_island`) in
         `island.rs`
   - [x] every stock island is an `Island` with a stable, unique `id` (`launcher`, `workspaces`,
         `window`, `clock`, `media`, `tray`, `status`), built by the `island()` of its file
   - [x] `Bar::open(&self, output)` opens the `Bar` it is given, and `view` draws it instead of the
         fixed list
   - [x] the layout of the bar out of the core: `default_bar()` in `shoji-bar-4/src/lib.rs`, the
         stock bar (bea4dev's proposal calls it `bar()`), and `main.rs` hands it over
   - [x] `empty_bar()` next to it, as part of the API: a bar with no islands, to build one from
         scratch
   - [x] `preview bar` draws the bar of the shell: `run_with(bar, root)`, since the core cannot call
         `default_bar()` (replaced by `ShellLayout` in step 4, as bea4dev asked)

3. Create `Part` and `Cx`
   - [x] `context.rs`: `Part = Rc<dyn Fn(&Cx) -> View>`
   - [x] `Cx { output, placement }`, `#[non_exhaustive]`, built with `Cx::new`: `island` is a placeholder
         until step 4 and `motion` until step 6
   - [x] `layout.rs`: `row()`, `column()`, `spacer()`, which combine Parts
   - [x] the content of every island becomes a `Part`: `Island` holds a `Part`, and `view` builds
         one `Cx` for all of them

4. Refactor: move content out of the Island ([#16](https://github.com/bea4dev/shoji-bar-4/pull/16))
   Fixes asked in the review of #15, first:
   - [x] `run(layout, root)`: one `ShellLayout { bar }` that `run` gives to `preview` and to `root`
         (instead of `run_with`); motion and the panels join it as fields
   - [x] `row(gap, parts)` and `column(gap, parts)`: `gap` is one `f32` (as asked in the review of
         #16); a different gap somewhere is a row inside the row: `row(8.0, [row(4.0, [a, b]), c])`
   - [x] the doc of `spacer()` says it needs a row wider than its content

   Also from the review of #16:
   - [x] `part(|cx| ...)` builds a `Part` from a closure, instead of `Rc::new`
   - [x] `IslandState.hovered` is read-only (`Memo<bool>`); only the frame writes it
   - [x] the islands without a frame get their `index` too
   - [x] `Island::new` always has the frame, and `Island::custom` is the island that draws itself;
         the settings of the frame are on `Framed`, which `new` gives, so asking a custom island
         for them does not compile
   - [x] the stock `clock::island()` and `status::island()` give a `Framed`, so a shell can change a
         setting of their frame and keep the rest
   - [x] `.padding_along(horizontal_bar, vertical_bar)` instead of `.padding(..)`
   - [x] `Layout` is `ShellLayout`, so it does not share its name with the `layout` module

   The step itself:
   - [x] `Island` as the frame (padding, hover, click, highlight); its content is a `Part`
   - [x] `IslandState { hovered, active, index }` in `Cx`
   - [x] the islands made of several things are split into their parts: `clock::time()` and
         `date()`, `status::wifi()`, `bluetooth()`, `volume()` and `battery()`

   Partly done: `launcher`, `workspaces`, `window`, `media` and `tray` stay outside of the frame
   (`Island::custom`) until step 6.

5. Feat: bar builder (stable ids)
   An id that is not in the bar, or one that is already in it, leaves the bar as it was, with a
   warning on stderr that says where the call is (`#[track_caller]`, decided in the review of #16).
   The same goes for `left()`, `center()` and `right()`: an island whose id is already in the bar is
   left out.
   - [x] `.insert_before(id, island)`
   - [x] `.insert_after(id, island)`
   - [x] `.replace(id, island)`
   - [x] `.remove(id)`
   - [x] `insert_before`, `insert_after` and `replace` take a `Framed` too (`impl Into<Island>`)
   - [x] `left()`, `center()` and `right()` warn of a repeated id too

6. Refactor: motion
   - [x] `motion.rs`: `Motion` with typed fields for the springs and times of the window
         (`flow`, `going`) and of the pill of the workspaces (`pill_lead`, `pill_trail`);
         `Motion::default()` keeps today's values
   - [ ] the rest of the animations of the bar and of the panels (`fast_spatial()`, the entrances
         of `media`, `tray` and `window`...) move into `Motion` as they are needed
   - [ ] the frame of the island learns what the islands that are still outside of it need, and
         they move into it: `visible` with an enter and an exit (`media`, `tray` and `window`
         appear and disappear), `on_scroll` (`workspaces`), a frame without the press layer
         (`launcher` has its own hover) and `shape` (its corner radius); `media` is split then into
         `equalizer()` and its title, and `Island` stops holding an `Option` of its frame
   - [x] `motion` joins `Cx` (`Rc<Motion>`), and `window` and `workspaces` read it from there
   - [x] `Bar::motion(..)` sets the motion of the bar, and `preview` uses it
   - [x] `Island` can hold an `Option<Motion>` (`.motion(..)`), instead of the one of the bar
   - [x] `pub fn motion() -> Motion` in `shoji-bar-4/src/lib.rs`, next to `default_bar()`
   - [ ] `enter_delay` and `stagger`: new behaviour, in a commit of their own (`IslandState.index`
         is there for it)
   - [ ] the animations of an island as typed fields of `Motion`, or closures, not looked up by a
         string name (as bea4dev preferred in the review of #13)

   Partly done: `Motion` reaches every island and a shell can set it (the bar, or one island); the
   frame that grows to hold the five custom islands, the rest of the animations and the new
   behaviour (`enter_delay`, `stagger`) are still to do, each in its own PR.

7. Refactor: panel
   - [ ] `panels/`: `PanelDef` and its builder, replacing the closed `Panel` enum; the contents of
         each panel become `Part`s
   - [ ] `Cx` outside the bar (`island: Option<IslandState>`)
   - [ ] the calendar cascade becomes `motion.cascade_step`, with a public `pop_in` / `cascade(...)`
         helper
   - [ ] ★ `grid(rows, cols, spans)` as a layout for panels

8. Documentation
   - [ ] add examples: a custom shell, as a crate that depends on the core
   - [ ] update `docs/development.md` for the new layout of the code
   - [ ] add dotfiles as templates
   - [ ] tidy of the API: make the fields of `Bar` private, so `bar.left.push(..)` cannot repeat an id

## Open for discussion

- ★ Sections in any number, instead of the fixed `left` / `center` / `right`.
- ★ A grid layout for panels.
- How `preview` gets the bar from the binary: solved with `ShellLayout` given to `run` (step 4).
- The names `default_bar()` and `empty_bar()`, instead of the `bar()` of the proposal.

Decided in the review of #13, and dropped from the plan:

- `Section::free()`: children placed with `.absolute()` at exact pixels break easily on a vertical
  bar.
- Named motions (`motion.register("fade", f)`): a lookup by string loses type checking; fields on
  `Motion` or closures are enough.

Decided in the review of #16:

- One `f32` for the gap of `row()` and `column()`: no `Vec`, so there is no invalid input to report.
- A mistake of configuration (an unknown id in the bar builder...) is a warning on stderr with
  `#[track_caller]`, so it prints the file and line of the call. Not a D-Bus notification:
  shoji-bar-4 is itself the notification server, it may not be ready when the warning comes, and
  another daemon may own the name.

Decided in the review of step 5:

- An island that repeats an id is refused, not put in the place of the other: `replace` is for that,
  and a silent replace would hide a mistake.
- `Vec<Section>` and `.section()` are left out: `view()` puts the center in the middle and spreads
  left and right, and any number of sections would mean working out again how centering and
  vertical bars behave. There is no concrete need yet.
- The fields `left`, `center` and `right` stay public, so `bar.left.push(..)` can still repeat an id.
  Making them private waits for the tidy of the API (step 8).

## Ideas

Not planned, to take up when a real need comes:

- A bar with any number of sections (`Vec<Section>`, `.section()`).

## Extra

1. Patch of AntiWebUI -> To OTHER REPOSITORY
   - [ ] zoom
   - [ ] execute command of notification (Open, Edit...)

2. From the PR #4, if bea4dev wants them, each in a PR of its own
   - [ ] `--version`, `-V` and `version`
   - [ ] safe mode (`--default`), to run the stock interface when a custom shell misbehaves

3. Features specific to one desktop (for example Omarchy): they use the API once it exists, so they
   come after the split, in an optional crate.
