; The sde manager: stores, reads, lists and deletes files on the drives of a PC-1600 for sde,
; over COM1:. The protocol is section 8 of docs/formats.md. sde carries this source, assembles
; it and sends it to a waiting BLOAD "COM1:", which starts it.
;
; Files are only touched through the ROM's file routines (FILE), the serial port through COM.
;
; The file loads at D000, between a short BASIC program and BASIC's buffers: the receive buffer of
; the BLOAD that loads it is in the way further up. The loader there has the ROM reserve the top of
; the internal RAM as the work area of ROM module 3, copies the manager into it, and gives the
; memory back when the manager ends. That RAM is in page 3, which is mapped whatever bank the
; ROM's routines select.

        .cpu     z80
        .machine pc1600
        .include "PC1600.inc"

VERSION         = 1             ; as VERSION in mod.rs: raise both with every change
MACHINE         = 1             ; PC-1600

        .org     0xD000
        .entry   start

SIZE            = 0x0D00        ; of the reserved memory: the manager and its buffers
BASE            = 0xF000 - SIZE

; COM work area. PC1600.inc has no names for it (ROM listing, P2-B6 9DE3H).
COM_FLAGS       = 0xF13F        ; b4: binary, no code conversion; b6: at the start of a file
COM_RING        = 0xF140        ; start and end of the receive ring
COM_SIGNALS     = 0xF148        ; signals and timeouts of sending and receiving, 6 bytes
COM_BUFFER      = 0xF158        ; the ROM's own receive buffer, 40 bytes

; COM functions
COM_SEND        = 0x03
COM_ERRORS      = 0x05
COM_POLL        = 0x07
COM_SEND_IF     = 0x14
COM_RECEIVE_IF  = 0x15
COM_CLEAR       = 0x1C
ANY_SIGNAL      = 0x1C          ; whatever CTS, CD and DSR are

; FILE functions
F_OPEN          = 0x0F
F_CLOSE         = 0x10
F_FIRST         = 0x11
F_NEXT          = 0x12
F_DELETE        = 0x13
F_READ          = 0x14
F_WRITE         = 0x15
F_CREATE        = 0x16
F_DMA           = 0x1A
F_ALLOC         = 0x1B
F_ATTRIB        = 0x1E

; File control block
FCB_DEVICE      = 1
FCB_MODE        = 5
FCB_VALID       = 6             ; valid bytes of the last record, 0 for all
FCB_NAME        = 9
FCB_ATTRIB      = 0x14
FCB_CHANGED     = 0x36
FCB_SIZE        = 313

; Frames
T_READY         = 0x60
T_END           = 0x61
REPLY           = 0x80
BODY            = 3             ; where the body starts
RX_SIZE         = 300           ; the longest encoded request, with room

E_STATE         = 0xE0          ; the request doesn't fit
E_UNKNOWN       = 0xE1

HALF_SECOND     = 780           ; turns of the idle loop
PATIENCE        = 20            ; half seconds an open file waits for a request

; ---- The loader ----

start:
        ld   hl, COM_FLAGS
        ld   de, old_com
        ld   bc, 15
        ldir

; The memory may be reserved already: by a manager that a RESET has ended, or by something else.
        ld   hl, (PTR2)
        ld   de, 0xF000
        or   a
        sbc  hl, de
        jp   nz, .reserved
        ld   hl, (PTR3)
        ld   a, h
        cp   0xF0
        jr   z, .free
        inc  hl                 ; over its JR
        inc  hl
        ex   de, hl
        ld   hl, run_load + 2
        ld   b, title_end - t_title
.compare:
        ld   a, (de)
        cp   (hl)
        jp   nz, .reserved
        inc  hl
        inc  de
        djnz .compare
        ld   de, 0              ; a manager's: start afresh
        call EXROM3WK
.free:

; Everything between the reserved memory and the end of the buffers moves down by SIZE, then
; BASIC's variables by whole pages. Neither may reach this loader.
        ld   hl, (FCBPTR)
        ld   de, SIZE + 0x100 + load_end
        or   a
        sbc  hl, de
        ld   de, t_no_room
        jr   c, refuse
        ld   a, (VARPTR)
        xor  0x80               ; as the ROM stores it
        ld   h, a
        ld   a, (VARPTR + 1)
        ld   l, a
        ld   de, SIZE + 0x100 + load_end
        sbc  hl, de             ; NC from the XOR
        jr   nc, .variables_fit
        ld   a, (VARPTRL)       ; no two-letter variables and arrays any more
        ld   (VARPTR), a
        xor  a
        ld   (VARPTR + 1), a
.variables_fit:
        ld   hl, COM_BUFFER     ; the ROM doesn't move COM_RING with the buffer
        ld   (COM_RING), hl
        ld   hl, COM_BUFFER + 40
        ld   (COM_RING + 2), hl
        ld   c, COM_CLEAR
        ld   d, 0               ; COM1:
        call COM
        ld   de, SIZE
        call EXROM3WK
        ld   de, t_no_room
        jr   c, restore_and_refuse
        ld   hl, run_load
        ld   de, BASE
        ld   bc, run_length
        ldir
        call BASE
        ld   de, 0
        call EXROM3WK
        call restore
        call CLS
        ld   de, 0x0000
        call CRSRSET
        call BREAKRESET
finish:
        xor  a
        ld   (ERL), a
        ld   hl, (PROCPTR)
        ret

start.reserved:
        ld   de, t_reserved
        jr   refuse

restore_and_refuse:
        push de
        call restore
        pop  de
refuse:
        push de
        call CLS
        ld   de, 0x0000
        call CRSRSET
        pop  de
        xor  a
        call PRTASTR
        jr   finish

restore:
        ld   hl, old_com
        ld   de, COM_FLAGS
        ld   bc, 15
        ldir
        ld   a, (COM_RING + 1)
        cp   COM_BUFFER >> 8
        jr   nc, .clear
        ld   hl, (PTRE + 2)     ; where the buffer of INIT "COM1:" is now
        ld   (COM_RING), hl
        ld   hl, (PTRE)
        ld   (COM_RING + 2), hl
.clear:
        ld   c, COM_CLEAR
        ld   d, 0
        jp   COM

t_no_room:      .db "SDE MANAGER: MAXFILES=0", 0
t_reserved:     .db "SDE MANAGER: EXROM3 in use", 0
old_com:        .ds 15

run_load:
        .phase BASE

; ---- Start and end ----

        jr   begin
t_title:        .db "SDE MANAGER", 0    ; the loader knows a manager by it
title_end:

begin:
        ld   (old_sp), sp
        ld   hl, state
        ld   de, state + 1
        ld   bc, state_end - state - 1
        ld   (hl), 0
        ldir

        ld   hl, ring
        ld   (COM_RING), hl
        ld   hl, ring_end
        ld   (COM_RING + 2), hl
        ld   a, (COM_FLAGS)
        or   0x10
        and  0xBF
        ld   (COM_FLAGS), a
        ld   bc, COM_SEND_IF    ; B = 0: no timeout
        ld   de, ANY_SIGNAL     ; D = 0: COM1:
        call COM
        ld   bc, COM_RECEIVE_IF
        ld   de, ANY_SIGNAL
        call COM
        ld   c, COM_CLEAR
        call COM

        call BREAKRESET
        call CLS
        ld   de, 0x0000
        call CRSRSET
        ld   de, t_title
        xor  a
        call PRTASTR
        call warn_program
        ld   e, 3
        ld   hl, t_break
        call show
        call send_ready

main:
        call BREAKCHK
        jp   c, stopped
        call receive
        jr   c, .request
        ld   hl, (idle)
        inc  hl
        ld   (idle), hl
        ld   de, HALF_SECOND
        or   a
        sbc  hl, de
        jr   c, main
        ld   hl, 0
        ld   (idle), hl
        ld   a, (mode)
        or   a
        jr   nz, .open
        call send_ready
        jr   main
.open:
        ld   hl, waited
        inc  (hl)
        ld   a, (hl)
        cp   PATIENCE
        jr   c, main
        call r_abort
        ld   hl, t_lost
        call show_result
        jr   main

.request:
        ld   hl, 0
        ld   (idle), hl
        xor  a
        ld   (waited), a
        ld   hl, (rx + 1)
        ld   a, h
        or   l
        jr   z, main
        ld   de, (last_id)
        ld   (last_id), hl
        sbc  hl, de             ; NC from the OR
        call nz, answer         ; the same request again: only the reply again
        ld   hl, tx
        ld   bc, (tx_length)
        call send_frame
        ld   a, (rx)
        cp   0x1F
        jr   z, leave
        call progress
        jr   main

; BREAK: tell sde, then as BYE
stopped:
        call BREAKRESET         ; else the ROM sends nothing
        ld   hl, end_frame
        ld   bc, BODY
        call send_frame
leave:
        call r_abort
        ld   hl, COM_BUFFER     ; until the loader restores it
        ld   (COM_RING), hl
        ld   hl, COM_BUFFER + 40
        ld   (COM_RING + 2), hl
        ld   c, COM_CLEAR
        ld   d, 0
        call COM
        ld   sp, (old_sp)
        ret                     ; to the loader

; ---- Requests ----

; Carries out the request in rx and makes its reply in tx.
answer:
        ld   a, (rx)
        ld   c, a
        or   REPLY
        ld   (tx), a
        ld   hl, (rx + 1)
        ld   (tx + 1), hl
        ld   hl, 0
        ld   (extra), hl
        xor  a
        ld   (ERL), a
        ld   a, c
        sub  0x10
        jr   c, .unknown
        cp   0x10
        jr   nc, .unknown
        ld   l, a
        ld   h, 0
        ld   e, l
        ld   d, h
        add  hl, hl
        add  hl, de
        ld   de, requests
        add  hl, de
        ld   b, (hl)            ; the shortest body
        inc  hl
        ld   e, (hl)
        inc  hl
        ld   d, (hl)
        ld   hl, (rx_length)
        ld   a, h
        or   a
        jr   nz, .long_enough
        ld   a, l
        cp   b
        ld   a, E_STATE
        jr   c, .done
.long_enough:
        ld   hl, .done
        push hl
        push de
        ret                     ; to the request; A = status comes back
.unknown:
        ld   a, E_UNKNOWN
.done:
        ld   (tx + BODY), a
        ld   hl, (extra)
        or   a
        jr   z, .good
        ld   hl, 0
        ld   a, (ERL)
.good:
        ld   (tx + BODY + 1), a
        ld   de, BODY + 2
        add  hl, de
        ld   (tx_length), hl
        ret

requests:
        .db  0
        .dw  r_hello
        .db  4
        .dw  r_info
        .db  15
        .dw  r_find
        .db  0
        .dw  r_next
        .db  15
        .dw  r_create
        .db  3
        .dw  r_write
        .db  4
        .dw  r_close
        .db  0
        .dw  r_abort
        .db  15
        .dw  r_open
        .db  2
        .dw  r_read
        .db  15
        .dw  r_delete
        .db  16
        .dw  r_attrib
        .db  0
        .dw  r_unknown
        .db  0
        .dw  r_unknown
        .db  0
        .dw  r_unknown
        .db  0
        .dw  r_bye

r_unknown:
        ld   a, E_UNKNOWN
        ret

r_hello:
        ld   hl, VERSION | MACHINE << 8
        ld   (tx + BODY + 2), hl
        ld   hl, 2
        ld   (extra), hl
r_bye:
        xor  a
        ret

r_info:
        call closed_file
        xor  a                  ; it has no name
        ld   (fcb + FCB_NAME), a
        ld   (fcb + FCB_NAME + 8), a
        ld   hl, t_dir
        call name_action
        ld   c, F_ALLOC
        call file_again
        ret  nz
        ld   (tx + BODY + 2), bc
        ld   a, e
        ld   (tx + BODY + 4), a
        ld   (tx + BODY + 5), hl
        ld   hl, 5
        ld   (extra), hl
        xor  a
        ret

r_find:
        call closed_file
        ld   hl, t_dir
        call name_action
        ld   c, F_FIRST
        jr   found
r_next:
        ld   a, (mode)
        or   a
        jp   nz, bad_state
        ld   c, F_NEXT
found:
        push bc
        ld   de, tx + BODY + 2
        call set_dma
        pop  bc
        call file_again
        ret  nz
        ld   hl, 32
        ld   (extra), hl
        ret

r_create:
        call closed_file
        ld   hl, t_put
        call name_action
        ld   a, 2
        ld   (fcb + FCB_MODE), a
        ld   c, F_CREATE
        call file_again
        ret  nz
        ld   a, 2
opened:
        ld   (mode), a
        ld   hl, 0
        ld   (block), hl
        ld   (last_size), hl
        xor  a
        ret

r_open:
        call closed_file
        ld   hl, t_get
        call name_action
        ld   a, 1
        ld   (fcb + FCB_MODE), a
        ld   c, F_OPEN
        call file_again
        ret  nz
        ld   a, 1
        jr   opened

; The block's number must be the next one, and only the last block may be short.
r_write:
        ld   a, (mode)
        cp   2
        jp   nz, bad_state
        ld   hl, (rx + BODY)
        ld   de, (block)
        or   a
        sbc  hl, de
        jp   nz, bad_state
        ld   a, (last_size)
        or   a
        jp   nz, bad_state      ; after a short one
        ld   hl, (rx_length)
        dec  hl
        dec  hl
        ld   a, h
        cp   1
        jr   c, .size_ok
        jp   nz, bad_state
        ld   a, l
        or   a
        jp   nz, bad_state
.size_ok:
        ld   (new_size), hl
        ld   de, rx + BODY + 2
        call set_dma
        ld   c, F_WRITE
        call file
        ret  nz
        ld   hl, (new_size)
        ld   (last_size), hl    ; its low byte: 0 for a whole block
next_block:
        ld   hl, (block)
        inc  hl
        ld   (block), hl
        xor  a
        ret

bad_state:
        ld   a, E_STATE
        ret

r_read:
        ld   a, (mode)
        cp   1
        jp   nz, bad_state
        ld   hl, (rx + BODY)
        ld   de, (block)
        or   a
        sbc  hl, de
        jp   nz, bad_state
        ld   de, tx + BODY + 2
        call set_dma
        ld   c, F_READ
        call file
        ret  nz
        ld   hl, 256
        ld   (extra), hl
        jr   next_block

; The size sde has sent must be the size written.
r_close:
        ld   a, (mode)
        or   a
        jp   z, bad_state
        dec  a
        jr   z, close_file
        ld   hl, (block)
        ld   a, (last_size)
        or   a
        jr   z, .whole
        dec  hl
.whole:
        ld   b, a               ; the size: H L B
        ld   a, (rx + BODY)
        cp   b
        jp   nz, bad_state
        ld   de, (rx + BODY + 1)
        or   a
        sbc  hl, de
        jp   nz, bad_state
        ld   a, (rx + BODY + 3)
        or   a
        jp   nz, bad_state
close_file:
        ld   a, (last_size)
        ld   (fcb + FCB_VALID), a
        or   a
        jr   z, .close
        ld   hl, fcb + FCB_CHANGED
        set  1, (hl)            ; have CLOSE cut the last record
.close:
        xor  a
        ld   (mode), a
        ld   c, F_CLOSE
        jr   file

; Closes the open file; one that was being written is deleted.
r_abort:
        ld   a, (mode)
        or   a
        ret  z
        push af
        call close_file
        pop  af
        cp   2
        jr   nz, .done
        ld   c, F_DELETE
        call file
.done:
        xor  a
        ret

r_delete:
        call closed_file
        ld   hl, t_del
        call name_action
        ld   c, F_DELETE
        jr   file_again

r_attrib:
        call closed_file
        ld   a, (rx + BODY + 15)
        ld   (fcb + FCB_ATTRIB), a
        ld   c, F_ATTRIB
        jr   file_again

; ---- Files ----

; Puts drive and name of the request into the FCB. Returns to the request's caller with
; E_STATE when a file is open.
closed_file:
        ld   a, (mode)
        or   a
        jr   z, .closed
        pop  hl
        ld   a, E_STATE
        ret
.closed:
        ld   hl, fcb
        ld   de, fcb + 1
        ld   bc, FCB_SIZE - 1
        ld   (hl), 0
        ldir
        ld   hl, rx + BODY
        ld   de, fcb + FCB_DEVICE
        ld   bc, 4
        ldir
        ld   de, fcb + FCB_NAME
        ld   bc, 11
        ldir
        ret

set_dma:
        ld   c, F_DMA
        jp   FILE

; File function C on the FCB: A = status and its flags. file_again has the ROM look a second
; time at a disk that it finds changed (13H).
file_again:
        push bc
        call file
        cp   0x13
        jr   z, .again
        inc  sp                 ; BC, DE and HL are the ROM's answer
        inc  sp
        jr   file.flags
.again:
        pop  bc
file:
        ld   de, fcb
        call FILE
.flags:
        or   a
        ret

; ---- Frames ----

; Takes what has arrived. CY: a request is in rx, the length of its body in rx_length.
receive:
        ld   c, COM_POLL
        call COM
        jr   c, .error
        ret  z                  ; nothing there; NC
        or   a
        jr   z, .end
        ld   hl, (rx_count)
        ld   de, rx
        ex   de, hl
        add  hl, de
        ld   (hl), a
        inc  de
        ld   a, d
        cp   RX_SIZE >> 8
        jr   c, .count
        ld   a, e
        cp   RX_SIZE & 0xFF
        jr   nc, receive        ; too long: stay at the end
.count:
        ld   (rx_count), de
        jr   receive
.error:
        ld   c, COM_ERRORS
        call COM
        ld   a, 1
        ld   (rx_bad), a
        or   a
        ret                     ; NC
.end:
        ld   hl, (rx_count)
        ld   de, rx
        add  hl, de
        ld   (hl), 0
        ld   hl, 0
        ld   (rx_count), hl
        ld   a, (rx_bad)
        ld   b, a
        xor  a
        ld   (rx_bad), a
        or   b
        jr   nz, receive
        call decode
        jr   nc, receive
        ret

; Decodes the COBS frame in rx, up to its 00, in place. CY: it is whole.
decode:
        ld   hl, rx
        ld   de, rx
.block:
        ld   a, (hl)
        or   a
        jr   z, .end
        inc  hl
        ld   c, a
        ld   b, a
        dec  b
        jr   z, .block_end
.copy:
        ld   a, (hl)
        or   a
        ret  z                  ; cut off; NC
        ld   (de), a
        inc  hl
        inc  de
        djnz .copy
.block_end:
        ld   a, c
        inc  a
        jr   z, .block
        ld   a, (hl)
        or   a
        jr   z, .end
        xor  a
        ld   (de), a
        inc  de
        jr   .block
.end:
        ex   de, hl
        ld   de, rx + BODY + 2
        or   a
        sbc  hl, de
        ccf
        ret  nc                 ; too short
        ld   (rx_length), hl
        ld   bc, BODY
        add  hl, bc
        ld   b, h
        ld   c, l
        ld   hl, rx
        call crc16
        ld   a, (hl)
        cp   e
        jr   nz, .damaged
        inc  hl
        ld   a, (hl)
        cp   d
        scf
        ret  z
.damaged:
        or   a
        ret

; CRC-16/CCITT-FALSE of BC bytes at HL in DE; HL is behind them.
crc16:
        ld   de, 0xFFFF
.next:
        ld   a, (hl)
        inc  hl
        push bc
        xor  d
        ld   d, a
        rrca
        rrca
        rrca
        rrca
        and  0x0F
        xor  d
        ld   d, a
        rrca
        rrca
        rrca
        ld   b, a
        and  0x1F
        xor  e
        ld   e, a
        ld   a, b
        and  0xE0
        xor  d
        ld   b, a
        ld   a, d
        add  a, a
        add  a, a
        add  a, a
        add  a, a
        xor  e
        ld   d, a
        ld   e, b
        pop  bc
        dec  bc
        ld   a, b
        or   c
        jr   nz, .next
        ret

send_ready:
        ld   hl, ready_frame
        ld   bc, BODY + 2

; Sends the BC bytes at HL as a frame; its CRC is put behind them.
send_frame:
        push hl
        push bc
        call crc16
        ld   (hl), e
        inc  hl
        ld   (hl), d
        pop  bc
        inc  bc
        inc  bc
        pop  hl
.block:
        push hl
        push bc
        ld   e, 1
.count:
        ld   a, b
        or   c
        jr   z, .counted
        ld   a, (hl)
        or   a
        jr   z, .counted
        inc  hl
        dec  bc
        inc  e
        ld   a, e
        inc  a
        jr   nz, .count
.counted:
        pop  bc
        pop  hl
        ld   a, e
        ld   d, e
        call send
.data:
        dec  e
        jr   z, .data_end
        ld   a, (hl)
        call send
        inc  hl
        dec  bc
        jr   .data
.data_end:
        ld   a, b
        or   c
        jr   z, send            ; A = 00, the end
        ld   a, d
        inc  a
        jr   z, .block
        inc  hl
        dec  bc
        jr   .block

send:
        push hl
        push de
        push bc
        ld   c, COM_SEND
        call COM
        pop  bc
        pop  de
        pop  hl
        ret

; ---- Display ----

; Line 1: the action HL, the drive and the name in the FCB. HL is kept for the next: a list
; asks for many entries, and shows its line once.
name_action:
        ld   de, line
        call copy
        ld   hl, fcb + FCB_DEVICE
        ld   b, 4
.drive:
        ld   a, (hl)
        or   a
        jr   z, .drive_end
        ld   (de), a
        inc  hl
        inc  de
        djnz .drive
.drive_end:
        ld   a, ':'
        ld   (de), a
        inc  de
        ld   hl, fcb + FCB_NAME
        ld   b, 8
        call copy_part
        ld   hl, fcb + FCB_NAME + 8
        ld   a, (hl)
        cp   ' ' + 1
        jr   c, .named
        ld   a, '.'
        ld   (de), a
        inc  de
        ld   b, 3
        call copy_part
.named:
        xor  a
        ld   (de), a
        ld   e, 1
        ld   hl, line
        call show
        ld   hl, t_none
        jr   show_result

copy_part:
        ld   a, (hl)
        cp   ' ' + 1
        ret  c
        ld   (de), a
        inc  hl
        inc  de
        djnz copy_part
        ret

copy:
        ld   a, (hl)
        or   a
        ret  z
        ld   (de), a
        inc  hl
        inc  de
        jr   copy

; Line 2 after a reply: the KB so far, OK or the error.
progress:
        ld   a, (tx + BODY)
        or   a
        jr   nz, .error
        ld   a, (rx)
        cp   0x15               ; WRITE
        jr   z, .block
        cp   0x19               ; READ
        jr   z, .block
        cp   0x16               ; CLOSE
        jr   z, .ok
        cp   0x1A               ; DELETE
        ret  nz
.ok:
        ld   hl, t_ok
        jr   show_result
.block:
        ld   hl, (block)
        ld   a, l
        and  3
        ret  nz
        srl  h
        rr   l
        srl  h
        rr   l
        ld   de, line
        call number
        ld   hl, t_kb
        jr   .show
.error:
        cp   1
        ret  z                  ; not found is an answer
        ld   l, a
        ld   a, (tx + BODY + 1)
        or   a
        jr   z, .status
        ld   l, a
.status:
        ld   h, 0
        push hl
        ld   de, line
        ld   hl, t_error
        call copy
        pop  hl
        call number
        ld   hl, t_none
.show:
        call copy
        xor  a
        ld   (de), a
        ld   hl, line

show_result:
        ld   e, 2

; Shows the text HL on line E, the rest of the line blank.
show:
        ld   d, 0
        push hl
        push de
        call CRSRSET
        ld   de, t_blank
        xor  a
        call PRTASTR
        pop  de
        call CRSRSET
        pop  de
        xor  a
        jp   PRTASTR

; HL in decimal to DE
number:
        ld   b, 0               ; no digit yet
        push de
        ld   de, 1000
        call .digit
        ld   de, 100
        call .digit
        ld   de, 10
        call .digit
        pop  de
        ld   a, l
        add  a, '0'
        ld   (de), a
        inc  de
        ret
.digit:
        ld   a, '0' - 1
        or   a
.subtract:
        inc  a
        or   a
        sbc  hl, de
        jr   nc, .subtract
        add  hl, de
        cp   '0'
        jr   nz, .store
        inc  b
        dec  b
        ret  z
.store:
        inc  b
        pop  de                 ; the return address
        ex   (sp), hl           ; HL -> text
        ld   (hl), a
        inc  hl
        ex   (sp), hl
        push de
        ret

; Says so when the BASIC program in S0: reached into the manager.
warn_program:
        ld   hl, (PRGENDA)
        ld   a, h
        cp   start >> 8
        ret  c
        ld   hl, t_damaged
        jr   show_result

t_break:        .db "BREAK: back to BASIC", 0
t_blank:        .db "                         ", 0
t_damaged:      .db "BASIC program lost: NEW", 0
t_lost:         .db "No connection", 0
t_dir:          .db "DIR ", 0
t_put:          .db "PUT ", 0
t_get:          .db "GET ", 0
t_del:          .db "DEL ", 0
t_ok:           .db "OK"
t_none:         .db 0
t_kb:           .db " KB", 0
t_error:        .db "ERROR ", 0

ready_frame:    .db T_READY, 0, 0, VERSION, MACHINE, 0, 0
end_frame:      .db T_END, 0, 0, 0, 0

code_end:
        .dephase
load_end:
run_length      = load_end - run_load

; ---- Variables and buffers, not in the file ----

old_sp          = code_end
state           = old_sp + 2            ; from here to state_end: 0 at the start
idle            = state
waited          = idle + 2
mode            = waited + 1            ; the open file: 0 none, 1 read, 2 written
last_id         = mode + 1
block           = last_id + 2           ; the next one
last_size       = block + 2             ; low byte: valid bytes of the last block written
new_size        = last_size + 2
extra           = new_size + 2          ; bytes of the reply behind the status
tx_length       = extra + 2
rx_length       = tx_length + 2
rx_count        = rx_length + 2
rx_bad          = rx_count + 2
state_end       = rx_bad + 1
line            = state_end
fcb             = line + 32
rx              = fcb + FCB_SIZE
tx              = rx + BODY + 2 + 256 + 256     ; a short last block is written with 256 bytes
ring            = tx + BODY + 2 + 256 + 2
ring_end        = ring + 512

        .assert ring_end <= 0xF000, "the manager is too long"
