/* Minimal C disassembler on libsharpdx's `cuasm_decode` (a library built with the
 * feature `asm`): a linear sweep over a few bytes of each CPU, with a name callback.
 *
 *   cargo build --release -p sharpdx-ffi --features asm
 *   cc examples/disasm_c.c -Iinclude target/release/libsharpdx.a -o /tmp/disasm_c
 *   /tmp/disasm_c
 *
 * (Linux: add -lpthread -ldl -lm; Windows: the libraries in native-libs-windows.txt.)
 */
#include <stdio.h>
#include "sharpdx.h"

/* The names the callback knows. */
typedef struct {
    uint16_t addr;
    const char *name;
} Name;

typedef struct {
    const Name *names;
    size_t count;
} Names;

/* cuasm_name_fn: the name of `addr`, or NULL. */
static const char *lookup(void *ctx, uint16_t addr) {
    const Names *n = ctx;
    for (size_t i = 0; i < n->count; i++)
        if (n->names[i].addr == addr) return n->names[i].name;
    return NULL;
}

static const char *flow_name(cuasm_flow f) {
    static const char *names[] = {"",     "jump",   "cond-jump",   "call", "cond-call",
                                  "vector", "return", "cond-return", "halt", "indirect"};
    return (unsigned)f < sizeof names / sizeof *names ? names[f] : "?";
}

/* Disassembles `code` (at `org`) for `cpu`, with `names` or (NULL) none; returns the
 * number of failures. */
static int sweep(const char *cpu, uint16_t org, const uint8_t *code, size_t len, Names *names) {
    printf("; %s\n", cpu);
    size_t at = 0;
    while (at < len) {
        cuasm_insn insn;
        int32_t rc = cuasm_decode(cpu, (uint16_t)(org + at), code + at, len - at, names ? lookup : NULL, names, &insn);
        if (rc > 0) { /* the instruction runs past the buffer: rc bytes needed */
            printf("\t; %04X  needs %d bytes, %zu left\n", (unsigned)(org + at), rc, len - at);
            return 0;
        }
        if (rc < 0) {
            fprintf(stderr, "cuasm_decode: %s\n", sde_last_error());
            return 1;
        }
        printf("\t%-31s ; %04X  ", insn.text, (unsigned)(org + at));
        for (int i = 0; i < insn.len; i++) printf("%02x", code[at + i]);
        if (insn.flow != CUASM_FLOW_NONE) printf("  %s", flow_name(insn.flow));
        if (insn.has_target) printf(" -> %04X", insn.target);
        if (insn.undoc) printf("  undoc");
        printf("\n");
        at += insn.len;
    }
    return 0;
}

int main(void) {
    printf("sharpdx %s, cuasm %s\n", sde_version(), cuasm_version());

    static const Name known[] = {{0x4010, "LOOP"}, {0x7A00, "BUF"}, {0xC0C5, "START"}};
    Names names = {known, sizeof known / sizeof *known};
    int failures = 0;

    /* lia 0x12; call LOOP; .db 0xCD ; nopw */
    static const uint8_t sc[] = {0x02, 0x12, 0x78, 0x40, 0x10, 0xCD};
    failures += sweep("sc61860", 0x4000, sc, sizeof sc, &names);

    /* sjp LOOP; vej 0xC0; ani #(0x7A00), 0x0F; rtn */
    static const uint8_t lh[] = {0xBE, 0x40, 0x10, 0xC0, 0xFD, 0xE9, 0x7A, 0x00, 0x0F, 0x9A};
    failures += sweep("lh5801", 0x4000, lh, sizeof lh, &names);

    /* ld a, (BUF); call START; .db 0xED, 0x4C ; neg; ld a, ixh; then a cut `jp` */
    static const uint8_t z[] = {0x3A, 0x00, 0x7A, 0xCD, 0xC5, 0xC0, 0xED, 0x4C, 0xDD, 0x7C, 0xC3, 0x00};
    failures += sweep("z80", 0xC000, z, sizeof z, &names);
    failures += sweep("z80u", 0xC000, z, sizeof z, NULL);

    /* An unknown CPU is an error. */
    cuasm_insn insn;
    if (cuasm_decode("6502", 0, sc, sizeof sc, NULL, NULL, &insn) != SDE_ERR) failures++;
    printf("6502: %s\n", sde_last_error());
    return failures != 0;
}
