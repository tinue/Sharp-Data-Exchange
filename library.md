# Embedding `libsharpdx`

`libsharpdx` is the pure core of [Sharp-Data-Exchange](docs/manual.md) with no file I/O,
packaged for embedding in another application — for example **Calc-U-1600** and
**Calc-U-1403**. It tokenizes and de-tokenizes Sharp PC-1500 / PC-1600 / PC-1403 / PC-1401 BASIC,
reads and writes PC-1403 tape images (`.tap`), lists, reads, writes
and deletes files on a CE-1600F floppy side, and decodes and encodes cassette-tape
WAV files, entirely in memory.

Three consumers share one core verbatim:

| consumer | artifact | interface |
|---|---|---|
| Rust callers | crate `sharpdx` (`crates/sharpdx`) | [`crates/sharpdx/src/lib.rs`](crates/sharpdx/src/lib.rs) |
| C / C++ / Objective-C | `libsharpdx.a` (static) or `libsharpdx.{so,dylib,dll}` (shared) | [`include/sharpdx.h`](include/sharpdx.h) |
| Swift | same as C, plus `include/module.modulemap` | `import SharpDX` |

The C ABI is its own crate, `sharpdx-ffi` ([`crates/sharpdx-ffi`](crates/sharpdx-ffi)),
whose library keeps the name `sharpdx`. `include/sharpdx.h` is generated from it by its
`build.rs` (via cbindgen); the header and `include/module.modulemap` are committed, so a C
or Swift embedder needs **no Rust toolchain** — only the prebuilt library and the
`include/` directory from a [release archive](../../releases).

## What's in a release archive

```
sharpdx-<platform>/
├── bin/
│   └── sde                 (or sde.exe)          the CLI, for convenience
├── lib/
│   ├── libsharpdx.a        (or sharpdx.lib)      static library
│   ├── libsharpdx.so       (.dylib / sharpdx.dll) shared library
│   ├── sharpdx.dll.lib                           Windows import library
│   └── native-libs-windows.txt                   Windows: libraries a static link also needs
├── include/
│   ├── sharpdx.h
│   └── module.modulemap
├── docs/
│   └── manual.md
├── LICENSE
├── README.md
├── CHANGELOG.md
└── library.md
```

The macOS archive is Apple Silicon (`arm64`) only and targets macOS 15.8+
(`MACOSX_DEPLOYMENT_TARGET=15.8`, set in `.cargo/config.toml`); its `sde` and
`libsharpdx.dylib` are signed with a Developer ID and notarized (hardened
runtime). A signed, notarized, stapled `.pkg` installer is published alongside it
— see the [manual](docs/manual.md#1-install).

The libraries in `lib/` carry no serial or audio code (the C ABI never exposes
`sde get`/`put`) and are built with the feature `asm`
([Disassembler](#disassembler-feature-asm), [Assembler](#assembler-feature-asm)). To build the same lib from source:
`cargo build --release -p sharpdx-ffi --features asm` (`target/release/`; without
`--features asm`, the library has no `cuasm_*` functions).

## C ABI contract

Every entry point:

* returns `int32_t` — `SDE_OK` (`0`) on success, a negative `SDE_ERR*` on failure;
* **never panics across the boundary** (`catch_unwind` inside; a caught panic
  becomes `SDE_ERR_PANIC`);
* on failure, leaves a human-readable message retrievable with `sde_last_error()`
  — a thread-local, NUL-terminated string valid until the next `sde_*` call **on
  the same thread**. It is never `NULL` (empty string when there is no error).
  `sde_last_error_code()` gives the name of its code, such as `disk.not-found`.

React to the number or to the code, and show the message: its wording may change, a code
stays the same. The codes are finer than the numbers; all of them, with their texts, are in
[`messages/messages.txt`](messages/messages.txt). New ones may come with any version.

Functions that produce data write a **Rust-allocated** buffer through an
`(uint8_t **out, size_t *out_len)` pair. The caller owns it and must release it
with `sde_buf_free(out, out_len)` exactly once, passing back the same pointer and
length. Do not `free()` it, do not realloc it, do not free it twice.

Input buffers are borrowed for the duration of the call only; the library keeps
no reference to them.

`name` (the CE-158 header filename, max 16 chars, or the PC-1403 tape name, max 7;
upper-cased and cut by the encoder) is `NULL` or a C string. Pass `NULL` when
de-tokenizing.

### Error codes

| macro | value | meaning |
|---|---|---|
| `SDE_OK` | `0` | success |
| `SDE_ERR` | `-1` | conversion failed — see `sde_last_error()` |
| `SDE_ERR_PANIC` | `-2` | a panic was caught at the boundary (please report) |
| `SDE_ERR_ARGS` | `-3` | a required pointer argument was `NULL` / invalid |
| `SDE_ERR_NOT_FOUND` | `-4` | disk: no such file |
| `SDE_ERR_EXISTS` | `-5` | disk: the file exists (pass `SDE_DISK_FORCE` to replace it) |
| `SDE_ERR_DISK_FULL` | `-6` | disk: not enough free space |
| `SDE_ERR_NOT_FORMATTED` | `-7` | disk: the side has no CE-1600F filesystem |
| `SDE_ERR_PROTECTED` | `-8` | disk: the file is write-protected |
| `SDE_ERR_BAD_NAME` | `-9` | disk: not a valid 8.3 name |
| `SDE_ERR_CORRUPT` | `-10` | disk: broken FAT chain or directory |
| `SDE_ERR_DIRECTORY_FULL` | `-11` | disk: all 48 directory entries in use |
| `SDE_ERR_WAV_FORMAT` | `-12` | WAV: not a RIFF/WAVE file, or an encoding that can't be read |
| `SDE_ERR_WAV_NO_SIGNAL` | `-13` | WAV: no PC-1500 / PC-1600 / PC-1403 tape signal on it |
| `SDE_ERR_WAV_CORRUPT` | `-14` | WAV: a file was found but failed its checksums |
| `SDE_ERR_WAV_UNSUPPORTED` | `-15` | WAV: content that can't be taken off / put on a tape |

### Entry points

```c
const char *sde_version(void);          /* static, NUL-terminated "x.y.z" */
const char *sde_last_error(void);       /* thread-local; never NULL       */
const char *sde_last_error_code(void);  /* "disk.not-found"; the same     */
void        sde_buf_free(uint8_t *ptr, size_t len);

int32_t sde_detect(const uint8_t *in, size_t in_len, SdeContent *out_kind);
int32_t sde_file_kind(const uint8_t *in, size_t in_len, const char **out_kind);
int32_t sde_file_info(const uint8_t *in, size_t in_len, SdeFileInfo *out);
int32_t sde_payload(const uint8_t *in, size_t in_len, uint8_t **out, size_t *out_len);
int32_t sde_tape_image_info(const uint8_t *in, size_t in_len, SdeTapeImage *out);

int32_t sde_tokenize(SdeDevice device, int with_header,
                     SdeSegmentMarker segment_marker, const char *name,
                     const uint8_t *in, size_t in_len,
                     uint8_t **out, size_t *out_len);

int32_t sde_detokenize(SdeDevice device,
                       const uint8_t *in, size_t in_len,
                       SdeLineEnding line_ending,
                       uint8_t **out, size_t *out_len);

int32_t sde_convert(SdeDevice device, const char *name,
                    const uint8_t *in, size_t in_len,
                    SdeLineEnding line_ending,
                    uint8_t **out, size_t *out_len, SdeContent *out_kind);
```

* **`sde_tokenize`** — ASCII BASIC → tokenized payload. `with_header != 0`
  prepends the serial header (CE-158 for `SDE_DEVICE_PC1500`, PC-1600 header for
  `SDE_DEVICE_PC1600`); for `SDE_DEVICE_PC1360`, `PC1360K` and `PC1475` it
  writes a PC-1360 tape image (`CSAVE` ID 72), for `SDE_DEVICE_PC1250`, `PC1245` and `PC1253` a
  PC-1250 one (ID 20), and for every other device a PC-1403 one (see [PC-1403](#pc-1403)). Fails if the input is not ASCII BASIC. `segment_marker`
  picks how a `#SEGMENT` line is stored: `SDE_SEGMENT_MARKER_WIRE` (`FF 00 00`, what
  `SAVE "COM1:"` sends) or `SDE_SEGMENT_MARKER_MEMORY` (the bare `FF` the ROM keeps in
  its program area — for poking a program straight into RAM).
* **`sde_detokenize`** — tokenized bytes → ASCII BASIC (UTF-8). A CE-158 /
  PC-1600 header or a PC-1403, PC-1360 or PC-1250 tape image is detected automatically and the
  device is then taken *from the header* (a PC-1360 program has its own tape IDs, 72 and
  73; a PC-1403 tape image does not say which machine of the PC-1403 family wrote it:
  each device of that family reads it with its own keywords, any
  other device with the PC-1403's); a bare headerless payload is decoded with the `device` argument.
* **`sde_convert`** — content-driven, mirrors the CLI: it inspects the input and
  picks the direction. `out_kind` (may be `NULL`) receives the detected input
  kind. This is the entry point most embedders want.
* **`sde_detect`** — classify a buffer without converting it (BASIC and text only;
  for everything else use `sde_file_kind`).
* **`sde_file_kind`** / **`sde_file_info`** — what a file holds, as a one-word token,
  plus where its payload is and where it goes. See
  [File kind (program loaders)](#file-kind-program-loaders).
* **`sde_payload`** — the payload of a file with a header, as a loader copies it into
  memory: the bytes after a CE-158 / PC-1600 header, or a PC-1403 tape image's program
  lines or machine code without the tape checksums. Fails for headerless content, a WAV
  and a file with a fatal problem.
* **`sde_tape_image_info`** — the header of a PC-1403 tape image: tape ID, name,
  password, start address. See [PC-1403](#pc-1403).

`SdeDevice` is `SDE_DEVICE_PC1500` (0), `SDE_DEVICE_PC1600` (1), `SDE_DEVICE_PC1403`
(2), `SDE_DEVICE_PC1401` (3, also the PC-1402), `SDE_DEVICE_PC1360` (4, also the PC-1365) or
`SDE_DEVICE_PC1360K` (5, the PC-1360K and PC-1365K: their tokenizer also knows the kanji
keywords) or `SDE_DEVICE_PC1421` (6, the PC-1421: its financial keywords, `n` and `i` as the
bytes `6E` and `69`), `SDE_DEVICE_PC1460` (7) or `SDE_DEVICE_PC1261` (8, also the PC-1260 and PC-1262),
`SDE_DEVICE_PC1450` (9), `PC1350` (10), `PC2500` (11), `PC1425` (12), `PC1475` (13), `PC1250` (14, also the PC-1250A,
PC-1251 and PC-1255), `PC1245` (15) or `PC1253` (16, also the PC-1252). `SdeContent` is `UNKNOWN` / `ASCII_BASIC` / `CE158_BASIC` / `PC1600_BASIC` / `TEXT`
(plain text that is not a BASIC listing) / `PC1403_BASIC` (5, a PC-1403 tape image) /
`PC1360_BASIC` (6, a PC-1360 or PC-1475 tape image or disk file) /
`PC1250_BASIC` (7, a PC-1250, PC-1245 or PC-1253 tape image).

### File kind (program loaders)

`sde_file_kind` writes a static, NUL-terminated one-word token to `*out_kind` (do
not free it). The tokens are meant for program logic and are kept stable; new ones may
be added:

| token | the buffer holds |
|---|---|
| `basic-ascii` | an ASCII BASIC listing |
| `basic-pc1500` | tokenized BASIC behind a CE-158 header |
| `basic-pc1600` | tokenized BASIC behind a PC-1600 header |
| `basic-pc1403` | tokenized PC-1403 BASIC in a tape image (`.tap`, `CSAVE`) |
| `basic-pc1360` | tokenized PC-1360 or PC-1475 BASIC in a tape image (`.tap`, `CSAVE`, ID 72 or 73) |
| `basic-pc1250` | tokenized PC-1250, PC-1245 or PC-1253 BASIC in a tape image (`.tap`, `CSAVE`, ID 20 or 21) |
| `ml-lh5801` | machine code behind a CE-158 header |
| `ml-z80` | machine code behind a PC-1600 header |
| `ml-sc61860` | SC61860 machine code in a PC-1403 tape image (`.tap`, `CSAVE M`; the PC-1360 writes the same) or a PC-1250 one (ID 26), or behind a CE-140F header (`.ce140f.bin`, `SAVE M`) |
| `data-pc1403` | variables saved by `PRINT#` in a PC-1403 tape image (`.tap`) |
| `data-pc1250` | the same in a PC-1250 tape image (ID 24) |
| `raw-lh5801` / `raw-z80` | headerless binary whose code looks like that CPU's (a **heuristic guess**) |
| `raw` | headerless binary, CPU not recognized |
| `reserve` / `reserve-text` | Reserve Area behind a CE-158 header / as SDAR text |
| `variables` / `variables-text` | Variables behind a CE-158 header / as SDAV text |
| `text` | plain text |
| `empty` | nothing (`in_len == 0`; `in` may then be `NULL`) |
| `wav-pc1500` / `wav-pc1600` / `wav-pc1403` | a cassette WAV with PC-1500 (CE-150) / PC-1600 (CE-1600P) / PC-1403 (CE-126P) files |
| `wav-pc1360` | a cassette WAV whose first file is PC-1360 BASIC (its `CSAVE M` and `PRINT#` files are `wav-pc1403`) |
| `wav-pc1250` | a cassette WAV with PC-1250, PC-1245 or PC-1253 files |
| `wav` | a WAV file with no decodable tape on it |
| `damaged` | a file with a fatal problem (below) |

Headers don't record the CPU: a CE-158 header is taken as LH5801 code (PC-1500
family), a PC-1600 header as Z80 code (the PC-1600's `BSAVE` runs on its Z80). For a
headerless binary the CPU is guessed from the code (see [`sde info`](docs/manual.md#23-sde-info) in the manual).

`sde_file_info` fills an `SdeFileInfo`. Nothing in it needs freeing:

| field | meaning |
|---|---|
| `kind` | the token, as above, but never `damaged`: check `problems` |
| `problems` | `SDE_PROBLEM_*` bits |
| `payload_offset` | first payload byte in `in`: after the header, `0` if headerless; `0` for a WAV or a PC-1403 tape image (below) |
| `payload_len` | payload bytes present in `in` (never past its end, even when truncated); for a WAV or a PC-1403 tape image the decoded payload's length (`data-pc1403`: `0`) |
| `load_addr`, `run_addr` | `ml-*` only: load and run address (PC-1600: bank in bits 16–23); else `0`. A tape image of `ml-sc61860` has a load address only (`run_addr` `0`, `autorun` `0`); a file with a CE-140F header has both |
| `autorun` | `ml-*` only: `1` if `run_addr` really starts the program (its low 16 bits are not `FFFF`; with a CE-140F header, not `0000`) |
| `name` | CE-158 header filename, PC-1403 tape name or the SDAR/SDAV name; UTF-8, NUL-terminated, `""` if none |

| `SDE_PROBLEM_*` | value | meaning |
|---|---|---|
| `TRUNCATED` | `1` | the payload is shorter than the header says |
| `TRAILING` | `2` | bytes follow the payload |
| `LEADING_NOISE` | `4` | `00` bytes precede the header |
| `HEADER_CUT` | `8` | header magic, but no complete header with a known type |
| `BAD_PAYLOAD` | `16` | tokenized BASIC that doesn't de-tokenize, Reserve/Variables that don't decode |
| `FATAL` | `25` | `TRUNCATED \| HEADER_CUT \| BAD_PAYLOAD`: don't load the file |

A loader:

```c
SdeFileInfo fi;
if (sde_file_info(buf, len, &fi) != SDE_OK || (fi.problems & SDE_PROBLEM_FATAL)) {
    return reject("unusable file");
}
if (strcmp(fi.kind, "ml-lh5801") == 0) {
    memcpy(&pc1500_ram[fi.load_addr], buf + fi.payload_offset, fi.payload_len);
    if (fi.autorun) start_at(fi.run_addr);
} else if (strcmp(fi.kind, "basic-pc1500") == 0) {
    load_basic(buf + fi.payload_offset, fi.payload_len);
} else {
    return reject(fi.kind);
}
```

### Line endings

Tokenizing **always** accepts `CR` (`\r`) or `CRLF` (`\r\n`) line endings in the
input listing, on any platform — they are normalized before the scanner runs.

When de-tokenizing, `line_ending` chooses the terminator written into the
listing:

| `SdeLineEnding` | value | terminator |
|---|---|---|
| `SDE_LINE_ENDING_PLATFORM` | `0` | host default — `\r\n` on Windows, `\n` elsewhere |
| `SDE_LINE_ENDING_LF` | `1` | `\n` |
| `SDE_LINE_ENDING_CR_LF` | `2` | `\r\n` |
| `SDE_LINE_ENDING_CR` | `3` | `\r` (the PC-1500's own line terminator) |

Pass `SDE_LINE_ENDING_PLATFORM` for the default behaviour. It is ignored when the
input is ASCII BASIC (i.e. when `sde_convert` tokenizes).

### C / C++ example

```c
#include "sharpdx.h"

uint8_t *out = NULL; size_t out_len = 0;
int32_t rc = sde_tokenize(SDE_DEVICE_PC1500, /*with_header=*/1, SDE_SEGMENT_MARKER_WIRE,
                          "SAMPLE", bas, bas_len, &out, &out_len);
if (rc != SDE_OK) {
    fprintf(stderr, "tokenize: %s\n", sde_last_error());
    return 1;
}
/* ... use out[0 .. out_len] ... */
sde_buf_free(out, out_len);
```

Build:

```
cc app.c -Iinclude path/to/libsharpdx.a -o app                 # static
cc app.c -Iinclude -Lpath/to/lib -lsharpdx -o app              # shared
```

On macOS a static link also needs the platform libs the Rust std pulls in; the
linker resolves them from the SDK automatically with `cc`. For a shared link add
`-Wl,-rpath,path/to/lib` (or install the dylib on the loader path). A full
runnable version is [`examples/embed_c.c`](examples/embed_c.c).

## Swift

`include/module.modulemap` exposes the header as `module SharpDX`.

```swift
import SharpDX

var out: UnsafeMutablePointer<UInt8>? = nil
var outLen = 0
let rc = "SAMPLE".withCString { name in
    sde_tokenize(SDE_DEVICE_PC1500, 1, SDE_SEGMENT_MARKER_WIRE, name, ptr, len, &out, &outLen)
}
guard rc == SDE_OK, let out else {
    throw SharpDXError(String(cString: sde_last_error()))
}
defer { sde_buf_free(out, outLen) }
let data = Data(bytes: out, count: outLen)
```

```
swiftc app.swift -I include -L path/to/lib -lsharpdx -o app
```

For an Xcode / SwiftPM target: add `include/` as a header search path, link
`libsharpdx.a`, and either vendor the modulemap or wrap it in a system-library
module target. See [`examples/embed_swift.swift`](examples/embed_swift.swift).

## Rust

```toml
[dependencies]
sharpdx = { git = "https://github.com/tinue/Sharp-Data-Exchange" }
```

The library has no features and no dependencies. The `get`/`put` transports
(serial, audio), files, floppy images and host drives live in the crate `sharpdx-io`
(`crates/sharpdx-io`, features `serial` and `audio`), which `sde` is built on.

The pure core is safe Rust — no need to go through the C ABI:

```rust
use sharpdx::{convert, Content, Device};

let outcome = convert(&input, Device::Pc1500, Some("SAMPLE"), /*with_header=*/ true)?;
match outcome.content {
    Content::AsciiBasic  => { /* `input` was a listing -> outcome.bytes is CE-158 tokenized */ }
    Content::Ce158Basic  => { /* `input` was tokenized -> outcome.bytes is a listing */ }
    _ => {}
}
```

`convert` writes a de-tokenized listing with the host-default line ending (`\r\n`
on Windows, `\n` elsewhere); CR / CRLF input to a tokenize is always accepted.
Use `convert_with(&input, device, name, with_header, LineEnding::CrLf,
SegmentMarker::Wire)` (or `::Lf` / `::Cr` / `::Platform`) to force a specific
terminator; the last argument is the `#SEGMENT` form, as for `sde_tokenize`.

An error (`sharpdx::Error`) is a code with its values, and possibly a cause: no text. The same
goes for the notes and warnings in results (`sharpdx::Message`). React to `e.code()`, for
example `Code::DiskNotFound`. The crate `sharpdx-messages` has the text:

```rust
use sharpdx_messages::{text, Reader};

if let Err(e) = convert(&input, device, None, true) {
    eprintln!("{}", text(e.message(), Reader::Gui)); // Reader::Sde names sde's options
}
```

The disk modules are plain Rust too: `sharpdx::floppy_image` reads and writes
`.floppy.yaml` files, `sharpdx::diskfs::Volume` works on one side, and
`sharpdx::transfer` holds the conversions (`build_put` with `Endpoint::Disk`,
`extract`, `classify_disk_file`).

`sharpdx::loadable` makes the file a machine loads from an assembled program's plain
bytes (cuasm's outputs, `.machine`, `.cpu`, `.entry`): the CE-140F file of the PC-1403 family,
the CE-158 file, the PC-1600 file.

`sharpdx::VERSION` is the crate version string. The C ABI is the crate `sharpdx-ffi`
(`crates/sharpdx-ffi`), which is built on `sharpdx`.

## Disk sides (the Sharp pocket floppy: CE-1600F, CE-140F)

```c
int32_t sde_disk_list  (const uint8_t *side, size_t side_len,
                        SdeDirEntry *entries, size_t capacity,
                        size_t *out_count, uint32_t *out_free_bytes);
int32_t sde_disk_get   (const uint8_t *side, size_t side_len, const char *name,
                        SdeDiskGetMode mode, SdeLineEnding line_ending,
                        uint8_t **out, size_t *out_len, SdeDiskKind *out_kind);
int32_t sde_disk_put   (uint8_t *side, size_t side_len, const char *name,
                        const uint8_t *in, size_t in_len, SdeDiskPutMode mode,
                        uint32_t start_addr, uint32_t run_addr, uint32_t flags,
                        const SdeDiskTime *when);
int32_t sde_disk_delete(uint8_t *side, size_t side_len, const char *name_or_pattern,
                        uint32_t flags, size_t *out_deleted);
int32_t sde_disk_rename(uint8_t *side, size_t side_len, const char *from, const char *to);
int32_t sde_disk_set_attr(uint8_t *side, size_t side_len, const char *name_or_pattern,
                          uint8_t set_mask, uint8_t clear_mask, size_t *out_count);
int32_t sde_disk_format(uint8_t *side, size_t side_len);
```

The caller owns the container — for Calc-U, the in-memory disk image — and passes
**one side** of it: `SDE_DISK_SIDE_SIZE` (65536) bytes, side 0 at offset 0 and side 1 at
offset 65536 of the 128 KB image. The library never sees the `.floppy.yaml` file.
The calls that write change the buffer in place, and only on success. The CE-140F
(PC-1403) takes the same disk: the layout's 62 464 bytes and 48 files per side are its.

* **`sde_disk_list`** fills up to `capacity` `SdeDirEntry` records (name `"NAME.EXT"`,
  attribute, month/day/hour/minute/second, size, `SdeDiskKind`, and for machine code
  the 24-bit load/run address). `SDE_DISK_MAX_ENTRIES` (48) always suffices;
  `*out_count` is the number of files.
* **`sde_disk_get`** — `SDE_DISK_GET_MODE_AUTO` gives the natural host form: BASIC as
  a UTF-8 listing, ASCII files as UTF-8 text with `line_ending`, machine code and
  unknown data unchanged. `BINARY` keeps BASIC tokenized with its header, `PAYLOAD`
  drops the header, `RAW` is the stored bytes.
* **`sde_disk_put`** — `SDE_DISK_PUT_MODE_AUTO` tokenizes a BASIC listing (PC-1600
  keywords), stores text as a PC-1600 ASCII file (CP437, CRLF, `1A`), and a file that
  already has a PC-1600 header unchanged; anything else fails. `ASCII_LISTING` stores a
  listing as an ASCII program, `MACHINE` wraps headerless code in a header with
  `start_addr` / `run_addr` (`SDE_DISK_NO_RUN` = no auto-start), `RAW` stores the bytes
  as given, `TOKENIZE` tokenizes the input as a BASIC listing even if detection took
  it for plain text (fails if it has no numbered lines). `flags`: `SDE_DISK_FORCE`
  replaces an existing file; `SDE_DISK_NO_TIME` writes no time stamp (all zero, as a
  drive without a clock does: the CE-140F). Else `when` sets the directory time stamp
  (the PC-1600 clock has no year); `NULL` uses the current UTC time.
* **`sde_disk_delete`** takes a name or a `*` / `?` pattern; `*out_deleted` is the
  number of files removed. Write-protected files need `SDE_DISK_FORCE`.
* **`sde_disk_rename`** renames a file in place: `SDE_ERR_EXISTS` when `to` names
  another file, `SDE_ERR_PROTECTED` for a write-protected one.
* **`sde_disk_set_attr`** sets the attribute bits of `set_mask` and clears those of
  `clear_mask` (bit 0 write-protected, bit 2 hidden) on every file the name or pattern
  selects; `*out_count` is the number changed.
* **`sde_disk_format`** leaves the side as the CE-1600P's `INIT` does: the FAT and its
  copy with media id `F2`, an empty directory, everything else zero.

These are exactly the rules the `sde` CLI applies (see [`sde put`](docs/manual.md#20-sde-put) in the manual).

## Cassette WAV files

```c
int32_t sde_wav_count (const uint8_t *in, size_t in_len,
                       size_t *out_count, size_t *out_issues);
int32_t sde_wav_decode(const uint8_t *in, size_t in_len, size_t index,
                       uint8_t **out, size_t *out_len, SdeWavFile *out_file);
int32_t sde_wav_encode(const uint8_t *in, size_t in_len, uint32_t sample_rate,
                       uint32_t leader_ms, const char *name,
                       uint8_t **out, size_t *out_len);
```

A tape file crosses the boundary as its **serial image** — CE-158 or PC-1600 header
plus payload; for a PC-1403 tape the `.tap` tape image — the same bytes `sde_file_info`, `sde_detokenize` and a program loader
already take. So a loader that handles `.bin` / `.bbas` files handles a WAV with one
extra call: `sde_file_kind` reports `wav-pc1500` / `wav-pc1600` / `wav-pc1403` (with `sde_file_info`
describing the first file on the tape), and `sde_wav_decode` turns the file into an
image.

```mermaid
flowchart LR
    wav["WAV bytes"] -- "sde_wav_count /<br/>sde_wav_decode(i)" --> img["serial image<br/>(header + payload)"]
    img -- "sde_wav_encode" --> wav
    img -- "sde_file_info" --> load["load_addr, payload<br/>→ your loader"]
    img -- "sde_detokenize" --> bas["BASIC listing"]
    bas -- "sde_tokenize" --> img
```

* **`sde_wav_count`** — how many files on the tape decode safely; `*out_issues` (may be
  `NULL`) how many were found but are damaged or unsupported.
  `SDE_ERR_WAV_NO_SIGNAL` if there is no tape on it at all.
* **`sde_wav_decode`** — file `index` (0-based, in tape order) as a serial image
  (free with `sde_buf_free`); `SdeWavFile` (may be `NULL`) gives its tape format
  (`SDE_TAPE_FORMAT_PC1500_CE150` / `…_PC1600_CE1600P` / `…_PC1403_CE126P`), kind, name, load / run address,
  payload size, position on the tape and measured speed. A tape whose only file is
  damaged fails with `SDE_ERR_WAV_CORRUPT` and says where.
* **`sde_wav_encode`** — a serial image (BASIC, machine code, or PC-1500 Reserve Area) or a PC-1403 tape image
  as a 16-bit mono WAV at `sample_rate` (at least 16000). The tape format follows the header (CE-158 →
  CE-150, PC-1600 → CE-1600P, tape image → CE-126P); `name` (may be `NULL`) overrides the name on the tape.
  `leader_ms` is the lead-in tone: `SDE_WAV_LEADER_DEFAULT` (about 2 s, PC-1600 3 s),
  `SDE_WAV_LEADER_ROM` (the ROMs' own, about 8 s, PC-1600 3.3 s) or a length in milliseconds.

Decoding accepts any PCM (8–32 bit) or float WAV from 5 kHz up, mono or stereo, and
tolerates speed error (±25 %), wow and flutter, low level and noise; it returns a file
only when all of its checksums match. Each call decodes the whole WAV (a few
milliseconds per minute of audio), so decode once and keep the image.

In Rust the same is `sharpdx::wav` (`decode`, `encode`, `to_image`, `from_image`).

## PC-1403

`SDE_DEVICE_PC1403` tokenizes for the PC-1403 / PC-1403H by the ROM's own rules: the
keyword table and its abbreviations (`D.` is `DIM`, `DE.` is `DEGREE`), no longest match
(`TOTAL` is `TO` + `TAL`), spaces dropped outside strings and `REM` (`P R I N T` is
`PRINT`), lower case stored upper case, `DATA` tokenized, the √ and π characters (FC,
FB), one `:` after the line number dropped, lines sorted and a line number alone
deleting its line. The tests compare it byte for byte with program areas the real ROM
stored (`crates/sharpdx/tests/fixtures/pc1403/`).

**The bare output** (`with_header = 0`) is the bytes the PC-1403 stores when the lines
are typed: the lines of its program area, `[line hi][line lo][length][body][0D]…`,
**without** the `FF` start and end markers and without anything else the machine keeps
(the BASIC pointers at FF01/FF03, the variables). An embedder such as Calc-U-1403 puts
them after the start marker, writes the end marker and sets the pointers itself.
`sde_detokenize` takes the same bytes back, also with the markers around them.

**Tape images** (`.tap`, the bytes of a `CSAVE` / `CSAVE M` file with all its
checksums, as PocketTools and SharpManager write them) are the PC-1403's file header:
`sde_tokenize` with a header writes a `CSAVE` image (ID 70), and `sde_file_kind` reports
`basic-pc1403` (IDs 70 and 71, with password), `ml-sc61860` (ID 76) and `data-pc1403` (ID
74, `PRINT#`, no payload). The body of a program or machine code has a
checksum after every 120 bytes, so the payload is not one slice of the input: take it
with `sde_payload`. `sde_tape_image_info` gives the rest of the header:

| `SdeTapeImage` field | meaning |
|---|---|
| `tape_id` | `0x70` BASIC, `0x71` BASIC with password, `0x74` `PRINT#` data, `0x76` machine code |
| `name`, `password` | UTF-8, NUL-terminated, `""` if none (`password` only for `0x71`) |
| `reserved` | `0x76`: the header's first four bytes. Their meaning is not settled (the ROM writes `00`s after a cold boot, real machines other values); sde reads them without insisting on a value and writes `00`s |
| `start_addr` | `0x76`: the `CSAVE M` start address |
| `payload_len` | the payload without the checksums |
| `problems` | `SDE_PROBLEM_*`, as `sde_file_info` reports them (a checksum error is `BAD_PAYLOAD`) |

```c
SdeFileInfo fi;
if (sde_file_info(buf, len, &fi) != SDE_OK || (fi.problems & SDE_PROBLEM_FATAL)) return reject();
uint8_t *p; size_t n;
if (sde_payload(buf, len, &p, &n) != SDE_OK) return reject();
if (strcmp(fi.kind, "ml-sc61860") == 0) {
    memcpy(&ram[fi.load_addr], p, n);
} else if (strcmp(fi.kind, "basic-pc1403") == 0) {
    load_program_lines(p, n);   /* FF start marker, lines, FF end marker, BASIC pointers */
}
sde_buf_free(p, n);
```

A **bare** program image (PocketTools' `.img`, or the bytes above) carries no header,
and its line format is shared with the PC-1500 and the other new-series Sharps, so
`sde_file_kind` reports it as `raw`: the caller decides, by passing `SDE_DEVICE_PC1403`
to `sde_detokenize`. Raw machine code (`.bin`) has no address either; the caller knows
where it goes. [Cassette WAVs](#cassette-wav-files) of the PC-1403 decode to tape images. The formats in
circulation and why these were chosen: [docs/PC-1403-File-Formats.md](docs/PC-1403-File-Formats.md).

### PC-1401 and PC-1402

`SDE_DEVICE_PC1401` is the PC-1401 and PC-1402: everything above holds for them (lines,
bare output, tape images), with their own vocabulary. Their keyword table is the
PC-1403's main table without `MDF`, `MERGE`, `OPEN`, `CLOSE`, `SAVE`, `LOAD` and
`CHAIN`, and they have no `EF` table; these words are stored as letters. Their
characters are 20–5F (`5C` is `¥`; `\` is read as `¥` too), √ and π: lower case and
the PC-1403's card suits are refused. The tests compare it with program areas their
ROM stored (`crates/sharpdx/tests/fixtures/pc1401/`).

### PC-1460 and PC-1261

`SDE_DEVICE_PC1460` is a PC-1403 with 17 more keywords: `OPEN$` is one token (`EE`), and so is `OP.$`. `SDE_DEVICE_PC1261`
is the PC-1260, PC-1261 and PC-1262: 80 one-byte keywords, `MEM#` (`BA`) among them, no `EF` table, the characters 20–5F
(`5C` is `¥`), small letters, √ and π. Both write the PC-1403's tape images; disk files are for the PC-1460 only. The
tests compare them with program areas their ROMs stored (`crates/sharpdx/tests/fixtures/pc1460/` and `pc1261/`).

### The other SC61860 machines

- `SDE_DEVICE_PC1450`, `PC1350`, `PC2500` and `PC1425` write the PC-1403's tape images with their own keywords; `OPEN$` is
  one token (`EE`) on all four. Only the PC-1425 has an `EF` table and disk files. On the PC-1350 only capitals make a
  keyword.
- `SDE_DEVICE_PC1475` is a PC-1360 with 152 keywords of its own, the same tape IDs and the same disk files. Small letters
  count as capitals, and a line takes 80 bytes with the digits of its number and the end mark.
- `SDE_DEVICE_PC1250`, `PC1245` and `PC1253` have the older line and tape format: BCD line numbers from 1 to 999, a `00` at
  the end of a line, characters of their own, the tape IDs 20, 21, 24 and 26.

Two warnings exist in Rust only (`sharpdx::convert::listing_warnings`), because the C ABI returns no warnings: `W OR`, which
the PC-1475's own ROM reads as `XOR`, and `1E5` on the PC-1250, where the E is stored as a letter.

In Rust: `sharpdx::pc1403::basic` (`tokenize`, `detokenize`, `detokenize_to_text`,
`is_bare_program`; `tokenize_as` and the other `_as` forms take a `Dialect`) and `sharpdx::pc1403::tape` (`parse`, `build`, `looks_like_tape`), or
`convert` / `convert_with` / `add_machine_header` with `Device::Pc1403` or another device of the family.

## Disassembler (feature `asm`)

With the feature `asm` (`cargo build --release -p sharpdx-ffi --features asm`; the
release archives' libraries have it), the library carries the disassembler of
[cuasm](https://github.com/tinue/Calc-U-Asm), the assembler of the Calc-U-SDK: the
same decoder as `cuasm disasm`, which writes cuasm syntax that assembles back to the
same bytes. `include/sharpdx.h` always declares its functions: with a library built
without the feature, a program that calls them fails to link (`cuasm_decode` undefined).

```c
const char *cuasm_version(void);   /* the cuasm crate's version, "1.0.0"; static */

typedef const char *(*cuasm_name_fn)(void *ctx, uint16_t addr);

int32_t cuasm_decode(const char *cpu, uint16_t addr, const uint8_t *bytes, size_t n,
                     cuasm_name_fn name, void *ctx, cuasm_insn *out);
```

`cuasm_decode` decodes the one instruction at `addr` from `bytes` (`n` of them, the
first at `addr`) for `cpu`: `"sc61860"`, `"lh5801"`, `"lh5803"`, `"z80"`, `"z80u"` (the
Z80 with its undocumented instructions) or `"none"` (every byte `.db`), in any case.
An instruction is at most 5 bytes long (LH5801 `ani #(0x7A00), 0x0F`; Z80 4, SC61860 3),
so 5 bytes always do.

| returns | meaning |
|---|---|
| `0` | decoded: `*out` written |
| `> 0` | `bytes` ends before the instruction does: it needs that many bytes from `addr`; `*out` untouched |
| `SDE_ERR` (`-1`) | unknown CPU name (`sde_last_error()` names it); `*out` untouched |
| `SDE_ERR_ARGS` (`-3`) | `cpu` or `out` `NULL`, or `bytes` `NULL` with `n > 0` |
| `SDE_ERR_PANIC` (`-2`) | a panic was caught at the boundary (please report) |

```c
typedef struct {
    uint8_t    len;        /* 1 to 5 */
    cuasm_flow flow;       /* CUASM_FLOW_NONE, _JUMP, _COND_JUMP, _CALL, _COND_CALL,
                              _VECTOR, _RETURN, _COND_RETURN, _HALT, _INDIRECT */
    uint16_t   target;     /* valid when has_target */
    bool       has_target;
    bool       undoc;      /* an undocumented opcode: it runs, no manual lists it */
    bool       data;       /* text is ".db …" with the instruction in a comment */
    char       text[CUASM_TEXT_SIZE];  /* 64: UTF-8, NUL-terminated */
} cuasm_insn;
```

- **`flow` and `target`** say what the instruction does to the program counter (step
  over, step out): `target` is the static target of a jump or call; for
  `CUASM_FLOW_VECTOR` (LH5801 `vej`/`vmj`) and the LH5801's conditional vector calls
  (`vcr` … `vvs`, `CUASM_FLOW_COND_CALL`) it is the vector's address (FFxx), whose
  handler the caller reads from memory. `CUASM_FLOW_INDIRECT` (`jp (hl)`, `stx p`,
  `dtc`) has none.
- **`data`**: the text is `.db` of the bytes with the instruction (or `unknown
  opcode`) in a comment, `.db 0xED, 0x4C ; neg`: an unknown opcode, a duplicate or
  alternative opcode, an undocumented one under `"z80"`, and the other cases of cuasm's
  `docs/syntax.md` §12.
- **`text`**: cuasm syntax (`call 0x1234`, `ld a, (ix + 0x12)`), at most 50 bytes
  without names; with long names it is cut to 63 bytes at a UTF-8 character boundary.
- **`name`** (may be `NULL`) names words: jump and call targets, 16-bit immediates and
  absolute addresses. Bytes, Z80 ports and the LH5801's ME1 addresses (`#(0xF00A)`)
  stay numbers. It returns a NUL-terminated UTF-8 string, or `NULL` or `""` for no
  name; the string must stay valid until the callback is called again or
  `cuasm_decode` returns (the library copies it). The callback must not throw. A name
  is printed as given: one that is not a symbol of the assembling source makes the text
  a display text that no longer assembles. `ctx` is passed through.
- No state, no allocation the caller frees; it may be called from any thread (the
  callback runs on the caller's).

A runnable example is [`examples/disasm_c.c`](examples/disasm_c.c).

## Assembler (feature `asm`)

The same feature carries cuasm's assembler, as the `cuasm` program runs it, through one
JSON-in, JSON-out function (cuasm's `request` module, the same as its WebAssembly
binding's). cuasm writes the plain bytes only; the library adds the loadable files
(`sharpdx::loadable`, as `sde convert X.asm` makes them). Nothing is written to disk: the
answer holds the files, and the caller writes the ones it wants.

```c
typedef const uint8_t *(*cuasm_read_fn)(void *ctx, const char *path, size_t *len);

char *cuasm_assemble(const char *request_json, cuasm_read_fn read, void *ctx);
void  cuasm_free(char *answer);
```

- **The request** mirrors the command line: `{"source": "/abs/main.asm"}` is enough;
  further keys are `cwd`, `cpu`, `machine`, `mem`, `mem1`, `mem2`, `defines` (`["NAME=1"]`), `include_dirs`,
  `max_errors`, `warn_cross_bank`, `out`, `bank_outs`, `list`, `sym`,
  `debug`, and `files` (`false`: only assemble, for diagnostics); the library's own are
  `formats` (`"bin"`, `"load"`, `"bin,load"`; default: the loadable file with a
  `.machine`, else the plain file) and `name` (the name in the header; default: the
  source's stem). An unknown key is a bad request.
- **`read`** gets an absolute path (`/` separators, UTF-8) and returns the file's bytes
  with their number in `*len`, or `NULL` when there is no such file (an empty file is a
  non-`NULL` pointer with `*len` 0). The buffer stays the caller's; it must stay valid
  until `read` is called again or `cuasm_assemble` returns (the library copies it). The
  includes are searched as the program searches them (the including file's directory,
  then `include_dirs`). It must not throw; `ctx` is passed through. A `NULL` `read`
  finds no file.
- **The answer** is never `NULL`; release it with `cuasm_free`. `{"ok", "exit"` (the
  program's exit code: 0, 1 errors, 2 a bad request)`, "error"` (a bad request's
  message)`, "diagnostics": [{"severity", "file", "line", "col", "len", "message",
  "notes"}], "rendered"` (the text the program prints to stderr)`, "sources"` (every
  file read)`, "files": [{"path", "base64"}], "program"` (`.machine`, `.cpu`, `.entry`
  and its bank, the `.usage` lines, the outputs; `null` when no file is returned)`, "symbols",
  "references", "includes"}`.
  A `NULL` request, one that is not UTF-8, or a panic caught at the boundary answer
  `"exit": 2` with `"error"` set (`request: NULL`, `request: not UTF-8`).
- With `.machine pc1401` … `pc1421` the loadable file is the CE-140F file (`.ce140f.bin`), with
  `pc1500`, `pc1500a` (and `pc1600` with `.cpu lh5801` or `lh5803`) the CE-158 file (`.ce158.bin`), with `pc1600`
  and the Z80 the PC-1600 file (`.pc1600.bin`): the same bytes as `sde convert X.asm -f binary`,
  `.entry` in the header as the run address. It comes first among an
  output's files, and the debug info's `outputs[]` name it (`"loadable": {"file",
  "format", "header_len"}`). Several `.machine` names must all load the same file. The answer's `program` keeps
  cuasm's `machines` and `mem` (the `.mem`, `.mem1`, `.mem2` modules) for the caller.

cuasm's `crates/cuasm/src/request.rs` documents cuasm's fields;
`crates/sharpdx-ffi/src/asm/loadable.rs` the library's.

## Converting files (feature `io`)

Everything above works on bytes in memory. A library built with `--features io` also converts files as `sde convert`
does, in two steps: the plan says what would be written, running it writes. It is off by default and not in the release
archives; the header always declares the functions. It also covers floppy images, host drives, and Put and Get (below).
On Linux the build then needs the ALSA development package.

```c
typedef void (*sde_io_event_fn)(void *ctx, const char *event_json);

char *sde_io_examine(const char *request_json, sde_io_event_fn event, void *ctx,
                     const sde_io_canceller *cancel);
char *sde_io_plan(const char *request_json, sde_io_event_fn event, void *ctx,
                  const sde_io_canceller *cancel, sde_io_conversion **out);
char *sde_io_run(sde_io_conversion *plan, bool replace, sde_io_event_fn event, void *ctx,
                 const sde_io_canceller *cancel);
void  sde_io_plan_free(sde_io_conversion *plan);   /* a plan that was not run */
char *sde_message_text(const char *message_json);
void  sde_io_free(char *answer);                   /* an answer, or such a text */

sde_io_canceller *sde_io_canceller_new(void);
void sde_io_cancel(const sde_io_canceller *cancel);
void sde_io_canceller_free(sde_io_canceller *cancel);
```

- **The request:** `{"input": "/abs/prog.bas", "dir": "/abs/out"}` is enough; `file` instead of `dir` names the
  file to write, and `drive` is a floppy side or a host drive to store it on, by the address `sde` uses
  (`"/abs/Progs.floppy.yaml:0:"`, `"host:/abs/s3:"`). `input` may name a file on a drive the same way
  (`"/abs/Progs.floppy.yaml:0:HELLO.BAS"`). Further keys, as the options of `sde convert`: `device` (`"pc1600"`), `format` (`"ascii"`,
  `"binary"`, `"wav"`, `"img"`, `"tap"`), `eol` (`"lf"`, `"crlf"`, `"cr"`), `start_address` and `run_address`
  (numbers), `name`, `sample_rate`, `leader` (`"5"`, `"default"`, `"rom"`), `include_dirs`. For an assembly source the
  addresses replace `.org` and `.entry` in the header, each on its own. `settings` is the text of
  a settings file; without it `~/.sderc` is read. An unknown key is an error.
- **A message** is `{"code": "file.read", "values": {"path": "…", "reason": "…"}, "cause": {…}}`: what the library
  reports, without words. `values` and `cause` (another message) are left out when there are none; a value may be a
  message itself. React to `code`; `sde_message_text` gives the sentence to show. The codes and their values are in
  [`messages/messages.txt`](messages/messages.txt).
  `"copy": true` plans the same bytes under the same name; the other options then don't count.
- **Examining** (`sde_io_examine`) says what can be done with a file. The request is the same without `dir` and `file`;
  with `drive` the offers are those onto that drive, and `device` is a computer that has one;
  `"brief": true` leaves out `offers`, which are planned one by one and take longer. The answer is `{"ok": true, "kind",
  "devices", "device", "device_why", "load", "run", "run_is_load", "bare_bytes", "offers", "problem"}`. `devices` are all the
  computers the file fits (`{"key": "pc1600", "name": "PC-1600", "drive": true}`, `drive`: it has a disk drive), `device` the one it is converted for (`device` in the request chooses among them). `load` and
  `run` are the addresses of an assembly source with one output, of machine code with a header or of a tape with one
  file, else `null`; `run` is also `null` without an auto-start; `run_is_load`: a source that starts where it loads. `bare_bytes` are bytes without a header. `kind` is `null` for a file that
  is too large for a pocket computer. `problem` is `null`, or the message why the default conversion doesn't work.
- **An offer** is a conversion that works on the file, the default one first, `copy` last: `{"conversion", "title",
  "about", "format", "device", "addresses", "keeps", "needs_load", "proposed", "writes": [{"name", "what", "device", "size"}]}`. `format`, and `device` unless it is `null`, go into the
  request of `sde_io_plan` as they are (for `copy`: `"copy": true`). `addresses` says which addresses can be given:
  `"none"`, `"load"` or `"load-run"`. `keeps` says the same way which addresses in the file's own header the target
  still has. With `proposed` the file's own name is none for the drive (not 8.3), and the write's `name` is a proposal:
  the plan is an error unless `drive` ends with a name, `"<image>:0:NAME.EXT"`. `writes` is empty for a copy into a folder. With `needs_load` the request must have `start_address`.
- **The plan's answer:** `{"ok": true, "kind", "device", "device_why", "writes": [{"path", "name", "what", "device",
  "size", "replaces"}], "rename", "incomplete", "free", "takes"}`. `kind`, `device` and `device_why` say what the input is and how its computer
  was recognized (`kind`, `device_why` and `what` are messages); they are `null` for a recording and an assembly source, whose `writes` name the computer. `rename`
  (`{"from", "to"}` or `null`) is a tokenized input that gives its name to its listing. `incomplete` is `null`, or the message why
  a later file of a tape can't be converted: running the plan writes the files before it, then fails.
  `free` and `takes` are `null` but for a floppy side: its free bytes, and how many fewer will be free afterwards.
- **Drives** (`sde_io_drive`): the request has one action. `{"list": "<image>:0:"}` answers `{"ok": true, "files":
  [{"name", "size", "protected"}], "unreadable", "free", "disk_name", "formatted"}`; `unreadable` (`[{"name", "to"}]`) are the files in a
  host drive's folder that the pocket computer can't see, each with a name it could. `{"delete": "<image>:0:OLD.BAS"}` deletes without asking, also
  a write-protected file. `{"rename": "<image>:0:OLD.BAS", "to": "NEW.BAS"}` is for a floppy side. `{"create":
  "/abs/New.floppy.yaml"}` makes an image with both sides formatted. These three answer with a `report`.
  `{"host-drives": true}` answers the folders of the settings `host.ce1600f` and `host.ce140f` that are set:
  `{"ok": true, "host_drives": [{"setting", "folder"}]}`.
- **Running** uses the plan up, whatever the answer. Without `replace`, a file that is there by then is an error and
  nothing is written. The answer is `{"ok": true, "report"}`, `report` being a list of messages, the lines `sde` prints.
- **An error** of either call is `{"ok": false, "error"}`, `error` being a message; the answer is never `NULL`.
- **Events** (`event` may be `NULL`) are `{"event", "message"}` with `"note"`, `"detail"` (more about the
  note or status before it), `"warning"`, `"status"` or `"result"`, and `{"event": "diagnostics", "text"}`, the
  assembler's own text. Ignore names you don't know. They come on the thread that made the call.
- **Cancel** (`cancel` may be `NULL`) from any thread. A canceller stays set: use a new one for the next call. A
  conversion checks it before it starts to plan and before it starts to write. The error then has the code
  `run.cancelled`.

### Put and Get

```c
char *sde_io_links(const char *request_json);
char *sde_io_transfer_plan(const char *request_json, sde_io_event_fn event, void *ctx,
                           const sde_io_canceller *cancel, sde_io_transfer **out);
char *sde_io_transfer_run(sde_io_transfer *transfer, sde_io_event_fn event, void *ctx,
                          const sde_io_canceller *cancel);
void  sde_io_transfer_free(sde_io_transfer *transfer);   /* one that was not run */
```

Answers, messages, events and cancelling work as for conversions.

- **What is connected** (`sde_io_links`, request `{}`): `{"ok": true, "computers", "ports", "outputs", "inputs", "interfaces",
  "emulator", "output", "input", "output_name", "input_name"}`. A computer is `{"key", "name", "links", "usual", "port", "port_name", "port_why", "port_problem", "baud",
  "flow_control", "socket", "emulator", "cassette", "audio_output", "audio_input", "emulated", "drives", "send", "receive", "send_floppy", "receive_floppy"}`: `links` are the links it has (`"serial"`, `"emulator"`, `"audio"`, `"interface"`),
  `usual` the first one used; `port` is the serial port it would use now, `port_problem` the message why none can be
  chosen; `flow_control` says whether the settings use RTS/CTS, `null` without such lines; `emulator` whether its `socket`
  is there; `emulated`: Calc-U-1600 has this model; `drives` are its own drives that the sde manager reaches (`"S1:"`, `"S2:"`, `"X:"` and `"Y:"` on a PC-1600, else empty); `send` and `receive` are the `carriers` (below) before a file is known, `send_floppy` and `receive_floppy` those with a floppy image on the other side; `cassette` is its cassette interface; `audio_output` and `audio_input` are the audio devices a tape
  would use now, `null` if the one of the settings isn't there. `ports` are the USB serial ports (`{"port", "name", "computers"}`, the
  computers they are assigned to), `interfaces` the Sharp Pocket Interfaces (`{"port", "name"}`),
  `outputs` and `inputs` the audio devices (`{"name", "default"}`), `output` and `input`
  the settings that name one, or `null`, `output_name` and `input_name` the devices in use by them. `emulator` is
  `{"running", "models", "direct", "send", "receive", "send_floppy", "receive_floppy"}` for Calc-U-1600: the computers whose serial port it has open (none while it runs one
  without), and `null` or the message why it can't be handed a file, which works on macOS only.
- **The request of a transfer** has `put`, the file to send, or `get`, the file or folder to write to. Further keys:
  `place` (`"pocket"` for a real computer, `"emulator"`; without it as `sde` decides), `device`, `link` (without it the
  usual one for the place, else the first that is there; `"direct"` hands the file to Calc-U-1600), `port` (the serial port, the socket or the audio device),
  `flow_control` (`true`, `false`), `dry_run`, `settings`, and as for a conversion `format`, `eol`, `start_address`,
  `run_address`, `name`, `sample_rate`, `leader`, `include_dirs`, and `raw` (`true`: without a header). A dry run of a `put` sends nothing; a dry run of a `get`
  receives and writes nothing.
- **The plan's answer:** `{"ok": true, "device", "device_why", "link", "port", "port_name", "port_why", "steps",
  "unreachable", "setting", "carriers", "command"}`, for a `put` also `kind`, `start`, `form`, `forms`, `load` and `run`,
  for a `get` also `format`, what a program is written as, and `forms`, what it could be (`{"format", "title", "about"}`). `steps` is what to do on the pocket computer, in order:
  `{"action": "connect" | "set-up" | "type" | "prepare", "text", "typed"}`, `typed` being the lines to type, `text` what to connect or
  a remark. `start` is what to type to start machine code afterwards, `next` for a program the message what to do then, else `null`. `unreachable` is the message why the computer can't
  be reached now: for a `get`, or a `put` with `dry_run`; without `dry_run` it is the error of a `put`. `setting`
  (`"pc1500.link=audio"` or `null`) is what `sde` needs as `--set` to take the same link, and `command` the whole
  command, quoted for `shell` (`"unix"`, `"windows"`; without it that of this system).
- **What could carry the file,** in the answer for a `place`: `carriers` is a list of `{"link", "usual", "refused"}` in a fixed
  order, `refused` being `null` or the message why not. The usual one follows the settings and the file.
- **Into the emulator's memory:** with the link `"direct"` the plan has no port and no command. `next` is the message
  what comes after, `start` what to type for it, `size` the bytes, `problem` why the file can't be made, such as a missing load address.
  Running it hands the file over; Calc-U-1600 opens it by itself and reports nothing back. A dry run hands nothing over.
- **What a file can be sent as:** `forms`, the usual one first, for this computer and link; `form` names the one in use.
  Each is `{"form", "title", "about", "format", "raw", "addresses", "needs_load", "refused"}`. `form` is `tokenized`,
  `text`, `as-is`, `assembled`, `add-header`, `raw`, `decoded` or `sharp-text`; `format` and `raw` are what a request
  needs for it; `addresses` says which can be given (`none`, `load`, `load-run`); `refused` is the message why this form
  can't be chosen, or `null`. `load` and `run` are the addresses machine code is sent with, or `null`. With `dry_run`, a
  file that can't be sent as asked still has a plan, and running it gives the error.
- **Running** blocks until the transfer has ended. A `get` waits for the pocket computer until it is cancelled. A `put`
  starts to send at once: the pocket computer must be waiting. A `get` that fails or is cancelled writes nothing.
- **More events:** `{"event": "sent", "done", "total"}` and `{"event": "received", "done", "total"}` in bytes (`total` is
  `null` until a header has named it), `{"event": "playing", "done", "seconds"}` (`done` from 0 to 1), and several times a
  second while a tape is received `{"event": "tape", "found", "name", "kind", "done", "seconds", "level"}`: `found` once
  the lead-in is recognized, `done` the bytes read once the header is, `level` in dBFS or `null` for silence.
- **For tests,** `"connected": {"ports": [], "outputs": [], "inputs": [], "interfaces": []}` in either request takes the place of the devices
  that are plugged in; with `"emulator"`, a folder, Calc-U-1600 runs and its files go there.

### From where to where

```c
char *sde_io_pairs(const char *request_json);
char *sde_io_command(const char *request_json);
```

Both only calculate: they can be called on the thread of a user interface.

- **Pairs of places** (`sde_io_pairs`): the request has `from` and `to`, each `"folder"`, `"floppy"`, `"pocket"` or
  `"emulator"`, and can have `files`, for each selected file the keys of the computers it fits, and `emulator` of the answer
  of `sde_io_links`. The answer is `{"ok": true, "way", "problem", "from", "to"}`: `way` is `"convert"`, `"send"`, `"load"`,
  `"receive"` or `null`, and `problem` then the message why. `from` and `to` have a key for each place: `null`, or the message
  why it doesn't go with the other side.
- **The command of `sde`** (`sde_io_command`): the request has `convert`, a list of requests of `sde_io_plan`, each with
  `"replaces": true` if it replaces a file. With `pocket`, an object that can have `link`, `port`, `flow_control` and
  `settings` as for `sde_io_pocket`, they go onto or off a drive of a PC-1600, and the commands are `sde put` and
  `sde get`; from there onto another drive there is none, and `command` is `null`. Or the request has `drive`, with `x`, `y` and `port` as for `sde_io_serve`; and `shell` as for a
  transfer. The answer is `{"ok": true, "command"}`, `null` when `sde` has nothing to do (a copy between folders).

### Serving a disk drive

```c
char *sde_io_serve(const char *request_json, sde_io_event_fn event, void *ctx,
                   const sde_io_canceller *cancel);
```

Gives a PC-1403, PC-1425, PC-1460, PC-1360 or PC-1475 the disk drive `X:` through the Sharp Pocket Interface, as `sde drive` does, and blocks until
`cancel` ends it. Every byte passes as it is stored.

- **The request** has `x`, a host drive (`"host:<folder>:"`) or a floppy side (`"<image>.floppy.yaml:<side>:"`), and can have
  `y`, the disk in a second drive, `port`, needed only with several interfaces plugged in, and `settings`.
- **Events:** `status`, `note` and `warning` say what is served, read, written, deleted and not found.
  `{"event": "printed", "text"}` is a line the pocket computer has printed meanwhile.
- **Its end:** after a cancel the answer is `{"ok": true}`, once the files the pocket computer has open are written. That can
  take some seconds, so wait for it. If the interface is unplugged, the answer is an error; data files keep what was
  written until then, and an unfinished `SAVE` is dropped.
- **For tests,** `connected` is as for a transfer. The interface's port is then a pseudo-terminal (not on Windows).

### The drives of a PC-1600

```c
char *sde_io_pocket(const char *request_json, sde_io_event_fn event, void *ctx,
                    const sde_io_canceller *cancel);
```

Stores, fetches, lists and deletes files on `S1:`, `S2:`, `X:` and `Y:` through the sde manager, a program that runs on the
PC-1600. The call blocks, and the port is open only during the call.

- **The request** has one action:

  | Action | What it does |
  |---|---|
  | `"steps": true` | answers what to do on the PC-1600 before `connect`; opens no port |
  | `"connect": true` | finds the running manager, or sends it to a waiting `BLOAD "COM1:"`; then reads all drives |
  | `"watch": true` | keeps the port open until the manager ends, and reads no drive |
  | `"list": true` | reads all drives |
  | `"put": [...]` | stores files: requests of `sde_io_plan`, all with the same drive in `drive` (`"S2:"`, `"S2:NAME"`) |
  | `"get": [...]` | fetches files: requests of `sde_io_plan` with the file on the drive as `input` (`"S2:NAME"`) |
  | `"delete": [...]` | deletes files, given by their addresses, protected ones too |

  It can also have `link` (`"serial"` or `"emulator"`), `port`, `flow_control`, `settings` and `connected` as for a
  transfer, and `"replace": true` to write over files that are there. RTS/CTS matters only while the manager is sent.
- **The answer to `steps`** is `{"ok": true, "steps", "port", "port_name", "unreachable"}`, each as for a transfer.
- **The other answers** are `{"ok": true, "connected": true, "drives", "failed", "report"}`. `drives` has the drives that were
  read: all of them after `connect` and `list`, after `put` and `delete` the one that changed, none after `get`. A drive is
  `{"drive", "files", "free", "cluster", "problem"}`: `files` as for `sde_io_drive`, `free` and `cluster` in bytes, and
  `problem` a message if the drive can't be used, else `null`. `failed` lists the files of a `get` that could not be
  written, as `{"name", "problem"}`; the others are there.
- **An error** has `connected` too: `false` if the manager has to be started again. If it is `true`, `drives` can hold what
  is on the drive now, and `report` the files that were done before.
- **Heartbeat** (`watch`): the call keeps the port open and stays with the running manager. The manager reports every half
  second that it is ready, and every two seconds it is answered. The call returns when the manager ends, with an error
  and `"connected": false`: `pocket.ended` after **BREAK**, `pocket.gone` after 1.5 s of silence. Cancel it before the next
  action, and start it again after that. The answer is then `run.cancelled` with `"connected": true`, as for `port.open`,
  when another program has the port. A PC-1600 that is silent is never sent anything.
- **The port** of a USB/UART cable is closed to other programs while a call uses it (macOS and Linux as well).
- **A manager of another version** is ended by `connect`, which then answers `pocket.other-version`. Type `BLOAD "COM1:"` on
  the PC-1600 again before the next `connect`.
- **Events:** `status` while the manager is found or sent; `sent` and `received` for each file, with `done` and `total`.
- **After a cancel** the answer comes once the manager has closed its file and deleted a half-written one. Wait for it.
- **Planning:** `sde_io_examine` and `sde_io_plan` take these addresses as `input` and `drive` without asking the PC-1600.
  Give `sde_io_plan` the drive from `drives` as `listing`, so that it knows the space and which files are replaced. What a file on
  the drive holds is not known before it is fetched, so names and forms in a folder are the likely ones. `sde_io_run`
  doesn't run such a plan.

### Settings

```c
char *sde_io_settings(const char *request_json);
char *sde_io_sound_check(const char *request_json, sde_io_event_fn event, void *ctx,
                         const sde_io_canceller *cancel);
```

- **Reading** (`sde_io_settings`, request `{}`) answers `{"ok": true, "path", "text", "settings", "computers", "order",
  "extensions", "problems"}`. `text` is the text of the file.
  `settings` has every setting of the manual's table but `ext.*`, and for each computer those it can have of its own
  (`"pc1600.port"`): `{"value", "from", "default"}`. `value` is the one in effect, `from` the key in the file it comes from
  (`"port"` or `"pc1600.port"`), `null` for the built-in default. `default` is `null` where the default is no value, as for
  `port`. A setting for all computers also has `words`, the words it takes, or `null`. A computer is `{"key", "name",
  "aliases", "links", "used", "flow_control", "drive"}`: the links it has, those it uses in order, whether its serial link has
  RTS/CTS, and the setting of its host drive or `null`. `order` is the setting `device`, each computer as `{"word", "key",
  "name"}`, `word` being the name as written, maybe an alias. `extensions` are the endings of files for
  pocket computers (`"bas"`, `"asm"`, …), with those of the settings `ext.*`: for a list that shows only such files. `problems` are messages about lines of the file that are ignored.
- **Changing:** `"changes": {"pc1600.port": "cu.usbserial-A", "eol": null}` sets one key and removes the other; the
  answer is the one after the change. One mistake is an error, and then nothing is changed. A value that is the built-in one is not stored, unless the
  key for all computers says something else. Comments and other lines of the file stay. With `"dry_run": true` the
  answer says what the changes would do, and nothing is written.
- **For tests,** `settings` is the text of a settings file in place of `~/.sderc`. Nothing is written then; the answer's
  `text` is the new text, which other requests take as their `settings`.
- **Trying an audio device** (`sde_io_sound_check`): `{"output": "Line"}` plays a short tone and returns at its end,
  `{"input": "Line"}` listens until it is cancelled (`run.cancelled`) and reports `{"event": "level", "level"}` ten times a
  second, in dBFS or `null` for silence. `null` as the name is the system default.

## Threading

The core holds no global mutable state; independent conversions on separate
threads do not interfere. The only per-thread state is the last error (`sde_last_error()`,
`sde_last_error_code()`), which is thread-local by design — read it on the same thread that made
the failing call.

## Versioning and ABI stability

The library follows [semantic versioning](https://semver.org): within a major version, the C ABI (`sde_*` symbol
set, `Sde*` enum values, struct layouts) and the Rust API stay compatible. A breaking change raises the major
version. Releases before 1.0.0 gave no such promise: a program built against one of them needs a look at the
[changelog](https://github.com/tinue/Sharp-Data-Exchange/blob/main/CHANGELOG.md), and a rebuild against the current
header.

One exception: 1.2.0 changed the Rust API without a new major version. Errors, notes and warnings are codes
(`sharpdx::Error`, `sharpdx::Message`) instead of `anyhow::Error`, `DiskError`, `TapeError` and text. The C ABI kept
its promise.

Additions come with minor versions and keep what exists: new functions, new enum values at the end
(`SDE_DEVICE_PC1403 = 2`, `SDE_DEVICE_PC1401 = 3`, `SDE_CONTENT_PC1403_BASIC = 5`), new `sde_file_kind` tokens (whose
list says new ones may be added) and new structs leave every existing symbol, value and struct layout as it was. A
caller compiled against an older 1.x header keeps working; one that `switch`es over `SdeContent` should expect values
it does not know. `sde_version()` reports the build you linked.

## License

[GNU General Public License](LICENSE), version 3 or (at your option) any later
version. An application that embeds this
library and is distributed must be under a GPLv3-compatible license, offer its
source code, and ship a copy of the `LICENSE` file.
