# MacPocket

A Neo Geo Pocket and Neo Geo Pocket Color emulator for the Mac and Linux: a Rust core with a native app for each (SwiftUI and Metal, or GTK 4 and libadwaita), a Game Library, a debugger that steps backwards, and an MCP server for AI agents.

![The welcome screen](docs/welcome.jpg)

It comes with four small programs of its own, so there's something to run, and with a BIOS of its own, so nothing else is needed. It doesn't come with games: use cartridges you own.

MacPocket is a sibling of the [Acorn Playground](https://acornplayground.org) emulators, and is built the way they are:

- **[MacBeeb](https://github.com/acorn-playground/macbeeb)**: the BBC Micro
- **[MacElk](https://github.com/acorn-playground/macelk)**: the Acorn Electron
- **[MacArch](https://github.com/acorn-playground/macarch)**: the Acorn Archimedes

You can try all three in your browser at [acornplayground.org](https://acornplayground.org).

## Build and run

You need macOS 26, Xcode 26 and Rust (`rustup`, with the `aarch64-apple-darwin` target, and `x86_64-apple-darwin` for universal builds).

```sh
scripts/build-app.sh && open build/MacPocket.app
DEV=1 scripts/build-app.sh      # while working on it: quicker
```

`scripts/release.sh` makes a signed and notarised release.

### On Linux

MacPocket is a GNOME app on Linux, with the same core, library, debugger and agent tools. Releases have a `.deb` for Ubuntu and Debian (26.04's libraries or later) and a `.tar.xz` with an installer for others, for Intel and Arm. To build it you need Swift 6.2, Rust, GTK 4 and libadwaita:

```sh
scripts/linux-deps.sh           # what it builds against
scripts/install-linux.sh        # builds it, and installs it in ~/.local
```

Shortcuts use Ctrl where this page has ⌘. [docs/linux.md](docs/linux.md) has the rest.

## The app

![Moth, one of the programs that come with it](docs/console.jpg)

- **Welcome screen**, with ways into the console, the library and the debugger. Choose what opens first at its foot.
- **Cartridges**: NGP, NGC and NPC, zipped or not. **Source**: `.asm` files are assembled and run. Open one, drop it on the window, or double-click it in the Finder.
- **Game Library** (⌘L): drag in ROMs or whole folders. They stay where they are. Covers are yours to choose. The Pocket Classics shelf is a Top 25 that lights up as you add your own.
- **States**: Quick Save ⌘S, Quick Load ⌥⌘S, four slots, or files. Games continue where you left them.
- **Saved games**: a cartridge saves by writing over part of its own flash memory. What's been written is kept in a file apart, which you can copy in and out; the ROM's never touched.
- **Rewind** (⌘Z, or ⌥⌘Z for the timeline) over the last minute.
- **Controllers**: anything that works with your Mac, its pad or stick being the console's stick. Or the keyboard: arrows, Z is A, X is B, Return is Option. Change them in Settings.
- The colour console or the first, grey one; its language, and the colours grey games are shown in; sharp or smooth, or as its LCD looked; screenshots, movies, full speed.
- **BIOS**: MacPocket has its own, written for it. You can add your console's in Settings.

## The debugger (⌘D)

![The debugger, stopped at the end of a picture](docs/debugger.png)

Disassembly with your source lines, for the TLCS-900/H and the Z80; an editor for every kind of memory; registers in all four banks, the call stack and the hardware. Breakpoints on code, reads, writes, interrupts, crashes and lines of the picture, with conditions, counts, and messages instead of stopping. Step over F6, into F7, out F8, a frame F9, **back ⇧F7**, and run backwards to a breakpoint ⇧F5. Trace, profile, and change instructions as it runs.

**Video Memory** (⇧⌘D) shows the planes, tiles, sprites and colours. **Hardware** shows everything written to the picture's chip on the way down it, the six voices (three tones, noise, and two for samples; click one to silence it), the timers, micro DMA and interrupts.

Expressions work wherever an address does: `xix + 4`, `w[$4010]`, `Main`. Symbols come from the assembler, or from an ELF file, a `.sym` or `.map`, or a plain list of names and addresses.

**VS Code**: `Tools/vscode` is an extension that debugs in the app's window. Any editor with DAP can use `macpocket-mcp --dap --attach`.

## AI agents (MCP)

MCP ▸ Connect an AI Agent… has the command for Claude Code or Codex. With `--attach` agents use the console in the window as you watch, and the Activity Log shows what they did; without it, `macpocket-mcp` has a hidden one of its own. There are tools to play, look, search memory, set breakpoints, step, patch, trace and profile.

## Layout

| | |
|---|---|
| `core/` | The console, in Rust: the TLCS-900/H with its timers and micro DMA, the Z80, the picture, the sound, the clock, flash cartridges; its BIOS; rewind, debugger, assemblers, symbols. `session.rs` puts them behind named commands |
| `ffi/` | The C interface Swift uses |
| `cli/` | `macpocket-cli`: runs, inspects and measures without a window |
| `resources/programs/` | Hello, Harbour, Moth and Inchworm, in TLCS-900/H source |
| `Apps/PocketKit` | Swift over the C interface |
| `Apps/MacPocket` | The app; its Linux interface is in `Linux/` |
| `Apps/System` | The libraries it uses on Linux |
| `Tools/PocketAgent`, `Tools/macpocket-mcp` | MCP and DAP |

The core is deterministic: the same input gives the same machine to the cycle, which is what makes rewind and stepping backwards work.

## Tests

```sh
cargo test --profile quick                    # the core
swift test                                    # the agent tools (after scripts/build-core.sh)
Tests/scripts/agents.py mcp build/MacPocket.app/Contents/MacOS/macpocket-mcp resources/programs/Moth.asm
Tests/scripts/agents.py dap build/MacPocket.app/Contents/MacOS/macpocket-mcp resources/programs/Moth.asm
Tests/scripts/selftest.sh FOLDER              # the app
Tests/scripts/wasm.mjs WEBSITE                 # the WebAssembly build (after scripts/build-wasm.sh)
```

`selftest.sh` goes through the app's windows, and leaves pictures and `results.txt` in the folder. It keeps its settings and files apart from yours.

There's no public test suite for the TLCS-900/H that we could find, so **the processor's tests are our own**, written from Toshiba's manual:

- **TLCS-900/H**: 20 tests of what the instructions do (every sum of two bytes with and without a carry, shifts, multiplying and dividing, DAA, bits, addressing, blocks, banks, calls, interrupts, micro DMA), 3 that the assembler and disassembler agree about all of them, and 3 of its timing, against figures measured on a console by the authors of the [NgpCraft](https://github.com/Tixul) wiki.
- **The rest of the console**: 17 tests of the picture, its raster effects, timers, the watchdog, the clock, sound, flash cartridges and the BIOS's calls; and 10 of states, going back, breakpoints, saving, and playing the included games through.
- **Z80**: ZEXALL's 67 tests, which come with it; and all the files of SingleStepTests' z80 suite, if `SST_Z80` is its `v1` folder.
- **Homebrew**: 88 free ROMs, most of them the NgpCraft authors' small programs, run for some seconds with a few buttons pressed without one of them crashing. We looked at their pictures by eye.

It runs about 33 to 40 times faster than a real console on an M-series Mac without a window, 33 times in the app at full speed, and 25 to 28 times as WebAssembly in Node.

## What it doesn't do yet

- The link cable: programs find nobody at the other end.
- MacPocket's BIOS has the calls that are documented, and none of the console's own screens: no opening, horoscope, calendar or clock. A game that relies on something undocumented in the real one won't find it. Two calls are partly guesses: protecting flash does nothing, and what `GEMODESET` takes is worked out from use.
- Just when in a line the chip reads its scrolling and colours, and the noise's exact pattern, are our best understanding, and not measured.
- Batteries: they're always full.

## Thanks

To the authors of the [NgpCraft wiki](https://github.com/Tixul) for measuring a real console and writing it down, and for programs to test with; to everyone else who's documented it over the years; and to the authors of ZEXALL and of [SingleStepTests](https://github.com/SingleStepTests). Licences are in `Licences/`.

MacPocket is free under the GPL, version 3 or later. Neo Geo and Neo Geo Pocket are trademarks of SNK, which has nothing to do with this.

## Licensing

This project is publicly distributed under the GNU General Public License, version 3 or later.

James Randall, as copyright holder, retains the right to distribute and license his original code under alternative terms, including incorporation into proprietary commercial products published under the Playable Things brand.

Third-party components remain subject to their respective licences. This statement does not alter the rights granted to recipients under the GNU General Public License.
