# Star Crusher

[![CI](https://github.com/nontechit/StarCrusher/actions/workflows/ci.yml/badge.svg)](https://github.com/nontechit/StarCrusher/actions/workflows/ci.yml)
[![Deploy](https://github.com/nontechit/StarCrusher/actions/workflows/pages.yml/badge.svg)](https://github.com/nontechit/StarCrusher/actions/workflows/pages.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

An educational arcade collection for Preschool through 5th Grade, written in Rust and compiled to WebAssembly. Eight math and reading mini-games share one grade progression, run in any phone or desktop browser, and ship as a single ~1 MB WASM file with no image, font or audio assets. Everything on screen is drawn in code.

**[Play it in your browser](https://www.boohw.com/)** (mirror: [nontechit.github.io/StarCrusher](https://nontechit.github.io/StarCrusher/))

![Star Academy hub, Number Rain, Plasma Breaker and Frog Lane on a phone](docs/screenshots/star-academy.png)

## What is in it

**Star Academy** is the home screen on phones: pick a grade, play quick touch games, and earn stars toward the next grade. Progress is saved in the browser.

| Game | Subject | How it plays |
|------|---------|--------------|
| Meteor Catch | Math | Read a number word and slide the shield under the meteor showing that numeral. |
| Number Rain | Math | Tap the falling number that answers the question before it lands. |
| Plasma Breaker | Math | Breakout-style. Bounce the ball into the block with the right answer. |
| Frog Lane | Math | Hop across roads and rivers. Each crossing counts up, skip-counts, or fills a fraction bar, depending on the lesson. |
| Reading Snake | Reading | Steer the snake through the letters of a vocabulary word, in order, from its definition. |

**Launch Voyage** is the desktop adventure: a guided route through the keyboard games below, with typed question gates between grades.

| Game | Subject | How it plays |
|------|---------|--------------|
| Math Invaders | Math | Shoot the drifting target that shows the answer. Preschool targets are shapes to count. |
| Math Orbit (Math Pong) | Math | Line the paddle up under the right number and launch the ball. |
| Reading Snake and Nightmare Snake | Reading | The same spelling game, with identical-looking tiles and lives at stake in Nightmare mode. |
| Word Cargo | Reading | Type in this week's spelling list (`apple: a fruit; moon: shines at night`) and play it. |

![Desktop title screen](docs/screenshots/title.png)

### Content

- Seven grades, Preschool through 5th. Math questions scale from counting through arithmetic, fractions, percentages, pre-algebra, area and ratios (`src/question.rs`).
- 145 generated lessons (72 math, 73 literacy) for Kindergarten through 5th Grade, compiled into the binary from a separate lesson-plan corpus, plus 24 hand-tuned Pre-K lessons (`src/lesson_plans.rs`).
- Filling the 10-star meter offers a grade-up ceremony. Moving up is always the player's choice.

### Where it is going

Star Crusher is the game behind [boohw.com](https://www.boohw.com/). The goal is one continuous path from Pre-K to high school graduation: the player is a space explorer engineer working up through the Star Academy, and each grade's lessons are the missions that keep them moving. Preschool through 5th Grade is playable today; the later grades are next.

## Run it

You need Rust. The repository pins its toolchain in `rust-toolchain.toml`, so `rustup` installs the right version (1.95.0, with the WASM target, `rustfmt` and `clippy`) the first time you run Cargo here.

### Desktop window

```bash
cargo run
```

### In a browser

```bash
./build-wasm.sh                                  # macOS / Linux
python3 -m http.server --directory dist 8080     # then open http://localhost:8080
```

On Windows, `powershell -File build-wasm.ps1` builds the WASM and copies it next to `index.html`; serve the repository root with `python -m http.server 8080`.

The page has to come from a local server because browsers will not load WASM from a `file://` URL. Narrow the window below 700 px (or use the browser's phone emulation) to get the Star Academy layout.

### Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --target wasm32-unknown-unknown -- -D warnings
cargo test
```

CI runs the same four commands, plus a release WASM build, on every pull request.

## Controls

On phones everything is tap, drag or swipe, with on-screen `START`, `PLAY` and `HOME` buttons. On desktop:

| Where | Keys |
|-------|------|
| Menus | `Up` / `Down` or `W` / `S` to move, `Enter` or `Space` to choose, `Esc` to go back |
| Shortcuts from the title | `M` Math Invaders, `P` Mission Select, `R` Reading Snake, `N` Nightmare Snake, `L` Word Cargo |
| Math Invaders | `Left` / `Right` or `A` / `D` to move, `Space` to shoot, number keys and `Enter` at question gates |
| Math Orbit | `Left` / `Right` or `A` / `D` to move the paddle, `Space` or `Enter` to launch |
| Reading Snake | Arrow keys or `WASD` to steer, `Enter` or `Space` to start a word |
| Word Cargo | Type the list, `Enter` to play it, `N` to play it in Nightmare mode |

## How it is built

A single binary crate on [macroquad](https://macroquad.rs/). `main.rs` owns the frame loop and a `GameMode` state machine; each game is one module with its own `update` and `draw`, and returns an action enum to tell `main.rs` when the player wins, loses or goes home.

```text
src/
  main.rs            Frame loop, GameMode state machine, Launch Voyage flow
  screen.rs          Virtual canvas (1280x720 desktop, 720x1280 portrait) and touch mapping
  platform.rs        Bridge to the hosting web page: events, localStorage, URL routing
  overlay.rs         Typed payloads for the HTML buttons layered over the canvas
  route.rs           Startup routing from the URL hash

  hub.rs             Star Academy hub and grade picker
  progress.rs        Saved player progress (grade, stars, best ratings)
  meteor_catch.rs    Star Academy games
  number_rain.rs
  plasma_breaker.rs
  frog_lane.rs
  reading_snake.rs   Reading Snake, Nightmare mode, custom spelling lists

  enemy.rs           Math Invaders targets
  player.rs          Math Invaders ship and bullets
  math_pong.rs       Math Orbit

  levels.rs          Grades and per-grade difficulty
  question.rs        Math question generation for every grade
  lesson_plans.rs    Lesson types, Pre-K lessons, per-grade lookups
  lesson_plans_gen.rs  Generated K-5 lessons (do not edit by hand)

  ui.rs              Title screens, HUD, question gates
  assets.rs          Procedural ships, enemies, stars and effects
  shapes.rs          Shared rounded-rectangle drawing
  theme.rs           Shared color palette
  random.rs          Random helpers

index.html           Landing page, WASM loader and platform bridge
mq_js_bundle.js      Vendored macroquad browser loader
tools/generate-lesson-plans-rs.mjs   Builds lesson_plans_gen.rs from the lesson corpus
```

A few decisions worth knowing about:

- **Two virtual canvases.** Desktop renders to 1280x720 and phones to 720x1280, each scaled uniformly to the window. Games lay out against fixed coordinates and never deal with real screen sizes. Touches are converted through the same camera, including the device pixel ratio.
- **Frame-rate independent.** Movement is scaled by frame time, so a slow phone plays at the same pace as a desktop.
- **HTML buttons over the canvas.** Key mobile buttons are real HTML elements positioned over the canvas from data the game sends each frame, which makes taps reliable on iPhone Safari.
- **Content compiled in.** WASM has no filesystem, so lessons are generated into Rust `const` tables at development time rather than loaded at run time.
- **Tests without a window.** Game rules (scoring, star awards, question and lesson validity, layout maths, routing) are plain functions with 70 unit tests that run headless.

### Regenerating lessons

`src/lesson_plans_gen.rs` is produced from a lesson-plan corpus that lives outside this repository:

```bash
node tools/generate-lesson-plans-rs.mjs /path/to/lesson-plans
```

The script validates each lesson against the games' limits (word length, definition length, drawable characters), writes the file and formats it. The tests in `lesson_plans.rs` then check coverage for every grade.

## Deployment

Pushing to `main` runs `.github/workflows/pages.yml`: audit dependencies, run the tests, build the release WASM, and publish `index.html`, `mq_js_bundle.js` and the WASM to GitHub Pages. The `CNAME` file points the site at `www.boohw.com`. The WASM is built by CI and is not stored in git.

A weekly workflow (`dependency-watch.yml`) re-runs the security audit and tries the build on the newest stable Rust without the linker workaround described below.

### Toolchain pin

Rust 1.96 stopped allowing undefined symbols when linking WASM, which macroquad 0.4 relies on for its JavaScript imports. Until macroquad declares those imports, `.cargo/config.toml` restores `--allow-undefined` and `rust-toolchain.toml` pins Rust 1.95.0. The weekly workflow reports when both can be removed.

## Security notes

- The game runs entirely in the browser. There is no server, account or analytics; progress stays in `localStorage`.
- `index.html` sets a Content Security Policy limited to same-origin scripts and styles, with `wasm-unsafe-eval` for the WebAssembly module.
- Events forwarded to a parent frame use the page's own origin, never `*`.
- `cargo audit` runs before every deploy and weekly. `RUSTSEC-2025-0035` (a macroquad soundness advisory with no upstream fix yet) is the one accepted exception.

## More

- [CHANGELOG.md](CHANGELOG.md) has the release history.
- Licensed under the [MIT License](LICENSE).
