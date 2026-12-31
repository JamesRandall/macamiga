# MacAmiga

Commodore's Amigas, from the A1000 to the A4000, for the Mac and Linux: a native app for each in Swift (SwiftUI and Metal, or GTK 4 and libadwaita), around an emulator in Rust.

![The welcome screen](docs/welcome.jpg)

- **The machines.** A1000, A500, A500 Plus, A600, A1200, A2000, A3000, A4000, CDTV and CD32: 68000 to 68060, the original, enhanced and AGA chips, chip, slow, fast and Zorro III memory, up to four floppy drives, and hard discs. *Configure Machine* fits them out, and *My Machines* keeps the ones you like.
- **Discs and the rest.** ADF, ADZ, DMS and HDF, LHA and ZIP archives, Amiga programs, and 68000 source. They start themselves. Look into floppies and hard discs, drag files in and out, or make new ones from a folder or an archive.
- **The ROM.** AROS, which is free, is built in. For everything else add your own Kickstarts, dumped from your machines or bought in Amiga Forever.
- **The Game Library.** Your own games, each on the machine it wants, five programs written for MacAmiga, and a list of 25 classics to look out. No commercial games are included.
- **Rewind**, save states, screenshots and movies.
- **Your own Kickstarts**: MacAmiga ▸ ROMs… takes ROM files, folders, archives and pairs of chips, and says what each one is.
- **The debugger.** Goes forwards and backwards, through 68000 or your source. Breakpoints on code, memory, interrupts, exceptions and the copper, with conditions and log messages; a profiler and a trace; who had each clock of the frame; the copper's list, sprites and sound; the system's tasks and libraries; a graphics finder.
- **Agents and editors.** An MCP server and a debug adapter, for the Amiga in the window or a hidden one.

![The debugger](docs/debugger.jpg)

## What it doesn't do

- There's no CD drive, so the CDTV and CD32 only run what comes on floppies, hard discs or as files.
- IPF images of copy-protected discs aren't read.
- AROS isn't Kickstart: a good many commercial games and demos want the real thing.
- AROS also wants more memory than Kickstart did: 1 MB at least, so not an A1000 as it was sold. Configure Machine says when there isn't enough.

## Building

It needs macOS 26, Xcode 26 or later and Rust.

```sh
scripts/build-app.sh          # build/MacAmiga.app
DEV=1 scripts/build-app.sh    # quicker to build, a little slower to run
```

### On Linux

MacAmiga is a GNOME app on Linux, with the same core, library, debugger and agent tools. Releases have a `.deb` for Ubuntu and Debian (26.04's libraries or later) and a `.tar.xz` with an installer for others, for Intel and Arm. To build it you need Swift 6.2, Rust, GTK 4 and libadwaita:

```sh
scripts/linux-deps.sh         # what it builds against
scripts/install-linux.sh      # builds it, and installs it in ~/.local
```

Shortcuts use Alt where this page has ⌘, as Ctrl is the Amiga's. [docs/linux.md](docs/linux.md) has the rest.

## Keys and mouse

Alt is Option, Del is Forward Delete, and Help is Help or End. The right Command key is the right Amiga key; the left one can be the left Amiga key, in Settings. Click the picture to give the Amiga the mouse, and press ⌃⌘M to get it back; or, in Settings, have the Amiga's pointer follow the Mac's. ⌘J makes the cursor keys a joystick, and game controllers just work. ⌘K configures the machine.

## Agents, and VS Code

```sh
claude mcp add macamiga -- /Applications/MacAmiga.app/Contents/MacOS/macamiga-mcp --attach
```

*MCP ▸ Connect an AI Agent…* has this with the right path. Without `--attach`, the server has a hidden Amiga of its own. The VS Code extension is in [Tools/vscode](Tools/vscode).

## What's where

| | |
|---|---|
| `core` | The emulator, debugger, assembler and file formats. No clocks, threads or windows: the same input always gives the same result |
| `ffi`, `Apps/AmigaKit` | The core for C, and that for Swift |
| `cli` | `macamiga-cli`, for scripts: runs things, takes pictures, looks in discs, assembles |
| `Apps/MacAmiga` | The app; its Linux interface is in `Linux/` |
| `Apps/System` | The libraries it uses on Linux |
| `Tools/AmigaAgent`, `Tools/macamiga-mcp` | The MCP server and debug adapter |
| `resources/programs` | The included programs |

## Testing

```sh
cargo test --release --workspace
swift test
python3 Tests/scripts/agents.py mcp .build/debug/macamiga-mcp resources/programs/Copper.s    # and dap
MACAMIGA_SELFTEST=/tmp/test build/MacAmiga.app/Contents/MacOS/MacAmiga    # results.txt, and a picture of each window
```

MacAmiga is under the GPL. AROS is under the AROS Public License.

## Licensing

This project is publicly distributed under the GNU General Public License, version 3 or later.

James Randall, as copyright holder, retains the right to distribute and license his original code under alternative terms, including incorporation into proprietary commercial products published under the Playable Things brand.

Third-party components remain subject to their respective licences. This statement does not alter the rights granted to recipients under the GNU General Public License.
