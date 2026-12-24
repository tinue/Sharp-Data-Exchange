# Sharp-Data-Exchange

Sharp-Data-Exchange moves programs and files between your computer and a Sharp pocket computer: the PC-1500,
PC-1500A and PC-1600, the PC-1401 to PC-1475, the PC-1245 to PC-1262, the PC-1350, PC-1360 and PC-1365, and the
PC-2500 ([all machines](docs/Supported-Machines.md)). It sends and receives over a USB serial cable, through the Calc-U-1600
emulator or as a cassette tape through your audio output and input. It also reads and writes the floppy images and
host drives of the Calc-U emulators and cassette recordings, and it converts BASIC listings and machine code without
a pocket computer. The command is `sde`, one program with no runtime to install, for macOS, Linux and Windows. The
desktop application Sharp-Data-Exchange does the same in a window; neither needs the other.

```sh
sde put lander.bas
```

Sharp-Data-Exchange works out what the file is, which pocket computer it is for and how to reach it, and prints
its decision on one line.

## Quick start

The [quick start in the manual](docs/manual.md#2-quick-start) turns a BASIC listing into a PC-1500 program and
back, with no pocket computer attached. To install, download the macOS installer or the archive for your platform
from the [releases page](https://github.com/tinue/Sharp-Data-Exchange/releases); the manual's
[Install](docs/manual.md#1-install) section has every way.
The desktop application is there too: `Sharp-Data-Exchange-mac-aarch64.dmg`, a Windows setup (`.exe`) and an AppImage
for Linux.

## Documentation

- [Sharp-Data-Exchange Manual](docs/manual.md): install, tutorial, how-to guides for each machine, and the
  reference of every command, option and setting. The PDF is attached to each
  [release](https://github.com/tinue/Sharp-Data-Exchange/releases).
- [Formats Manual](docs/formats.md): how each machine writes a program to tape, serial and floppy, with or
  without header and checksums, and how Sharp-Data-Exchange converts between its files.
- [Library guide](library.md): the C library `libsharpdx`, for embedding the conversions in your own program.
- [Supported machines](docs/Supported-Machines.md): every Sharp pocket computer, and what the missing ones still need.
- [Hardware notes](docs/HardwareNotes.md): the cables and adapters, with photos.
- [Calc-U-Asm](https://github.com/tinue/Calc-U-Asm): the assembler that Sharp-Data-Exchange uses for `.asm`
  sources.
- [Development](docs/development.md): building, testing and releasing Sharp-Data-Exchange.

## License

Copyright 2026 Martin Erzberger. Free software under the [GNU General Public License](LICENSE), version 3 or (at your
option) any later version.

The keyword table (`external/Sharp-BASIC-Ref`) is part of Sharp-BASIC-Ref and is under that project's MIT License.
