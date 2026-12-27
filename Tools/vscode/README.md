# MacPocket: Neo Geo Pocket debugger

Debug Neo Geo Pocket programs from VS Code, running in [MacPocket](../../README.md)'s window.

Press F5 in some TLCS-900/H source, or with a configuration like this in `launch.json`:

```json
{ "type": "macpocket", "request": "launch", "name": "Run", "program": "${workspaceFolder}/main.asm" }
```

MacPocket assembles `.asm` files itself. If you build with something else, make `program` the ROM and `symbols` its ELF file, or a `.sym` or `.map`. `"request": "attach"` joins whatever's running in the window.

There are breakpoints on lines, functions, instructions and data, with conditions, counts and log messages; stepping back and running backwards, over the last minute; registers (which you can change), memory and disassembly.

To install it from here: `npx @vscode/vsce package` in this folder, then *Install from VSIX…* in VS Code.
