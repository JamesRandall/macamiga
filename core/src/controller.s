; The hard disc controller's ROM: a device and a boot node for each partition.
; The Mac does the work: this only passes it requests, by writing where they
; are to the card.

IOREQ   equ     $100            ; a request to carry out
SETUP   equ     $104            ; a block to be filled in
REPLY   equ     $108            ; whether that request is done with

start:  dc.b    $90,0           ; words, and set up when it's configured
        dc.w    end-start
        dc.w    diag-start
        dc.w    boot-start
        dc.w    name-start
        dc.w    0,0

romtag: dc.w    $4AFC
r1:     dc.l    romtag-start
r2:     dc.l    end-start
        dc.b    1,1,3,20        ; cold start, version, a device, priority
r3:     dc.l    name-start
r4:     dc.l    id-start
r5:     dc.l    init-start

; a0 the card, a2 this copy in memory, a3 its ConfigDev
diag:   lea     board(pc),a1
        move.l  a0,(a1)+
        move.l  a3,(a1)
        lea     fixes(pc),a1
.next   move.w  (a1)+,d0
        beq.s   .done
        lea     0(a2,d0.w),a0
        move.l  a2,d1
        add.l   d1,(a0)
        bra.s   .next
.done   moveq   #1,d0
        rts
fixes:  dc.w    r1-start,r2-start,r3-start,r4-start,r5-start,0

; Starts AmigaDOS.
boot:   lea     dos(pc),a1
        jsr     -96(a6)         ; FindResident
        tst.l   d0
        beq.s   .no
        move.l  d0,a0
        move.l  22(a0),a0
        jsr     (a0)
.no     rts

init:   movem.l d2-d7/a2-a6,-(sp)
        lea     vectors(pc),a0
        sub.l   a1,a1
        sub.l   a2,a2
        moveq   #40,d0
        moveq   #0,d1
        jsr     -84(a6)         ; MakeLibrary
        tst.l   d0
        beq     .out
        move.l  d0,a1
        move.b  #3,8(a1)
        lea     name(pc),a0
        move.l  a0,10(a1)
        move.b  #6,14(a1)
        move.w  #1,20(a1)
        lea     id(pc),a0
        move.l  a0,24(a1)
        jsr     -432(a6)        ; AddDevice

        lea     expansion(pc),a1
        moveq   #0,d0
        jsr     -552(a6)        ; OpenLibrary
        tst.l   d0
        beq     .out
        move.l  d0,a3
        move.l  board(pc),a4
        lea     block(pc),a5
        moveq   #0,d7           ; which partition
.part   clr.l   (a5)
        move.l  d7,4(a5)
        lea     name(pc),a0
        move.l  a0,36(a5)
        moveq   #0,d0
        move.w  20(a6),d0
        move.l  d0,8(a5)
        move.l  a5,SETUP(a4)
        tst.l   (a5)
        beq     .close
        lea     32(a5),a0
        exg     a3,a6
        jsr     -144(a6)        ; MakeDosNode
        exg     a3,a6
        tst.l   d0
        beq     .next
        move.l  d0,a2

        ; If it brings its own file system, that has to be loaded.
        move.l  20(a5),d6
        beq.s   .ready
        moveq   #0,d5
.hunk   move.l  #1,(a5)
        move.l  d5,24(a5)
        move.l  a5,SETUP(a4)
        move.l  28(a5),d0
        moveq   #1,d1
        swap    d1              ; cleared
        addq.l  #1,d1           ; and public
        jsr     -198(a6)        ; AllocMem
        tst.l   d0
        beq.s   .ready
        move.l  d0,28(a5)
        move.l  #2,(a5)
        move.l  a5,SETUP(a4)
        addq.l  #1,d5
        cmp.l   d5,d6
        bne.s   .hunk
        move.l  a2,28(a5)
        move.l  #3,(a5)
        move.l  a5,SETUP(a4)

.ready  move.l  12(a5),d0       ; its priority
        tst.l   16(a5)
        beq.s   .plain
        cmp.w   #36,20(a3)
        bcs.s   .old
        moveq   #0,d1
        move.l  a2,a0
        move.l  device(pc),a1
        exg     a3,a6
        jsr     -36(a6)         ; AddBootNode
        exg     a3,a6
        bra.s   .next
        ; Before there was a call for it.
.old    moveq   #20,d0
        moveq   #1,d1
        swap    d1
        addq.l  #1,d1
        jsr     -198(a6)
        tst.l   d0
        beq.s   .next
        move.l  d0,a1
        move.b  #16,8(a1)
        move.b  15(a5),9(a1)
        move.l  device(pc),10(a1)
        move.l  a2,16(a1)
        lea     74(a3),a0
        jsr     -270(a6)        ; Enqueue
        bra.s   .next
.plain  moveq   #0,d1
        move.l  a2,a0
        exg     a3,a6
        jsr     -150(a6)        ; AddDosNode
        exg     a3,a6
.next   addq.l  #1,d7
        bra     .part
.close  move.l  a3,a1
        jsr     -414(a6)
.out    movem.l (sp)+,d2-d7/a2-a6
        moveq   #0,d0
        rts

vectors: dc.w   -1
        dc.w    open-vectors,close-vectors,null-vectors,null-vectors
        dc.w    begin-vectors,null-vectors,-1

; d0 which unit, a1 the request
open:   cmp.l   #8,d0
        bcc.s   .bad
        move.l  d0,d1
        lsl.l   #2,d1
        lea     units(pc),a0
        add.l   d1,a0
        tst.b   3(a0)
        bmi.s   .bad
        move.l  a0,24(a1)
        clr.b   31(a1)
        addq.w  #1,32(a6)
        moveq   #0,d0
        rts
.bad    moveq   #-1,d0
        move.b  d0,31(a1)
        move.l  d0,20(a1)
        rts
close:  subq.w  #1,32(a6)
null:   moveq   #0,d0
        rts

begin:  move.l  a1,-(sp)
        move.l  board(pc),a0
        move.l  a1,IOREQ(a0)
        tst.w   REPLY(a0)
        beq.s   .kept
        btst    #0,30(a1)
        bne.s   .kept
        move.l  a6,-(sp)
        move.l  4.w,a6
        jsr     -378(a6)        ; ReplyMsg
        move.l  (sp)+,a6
.kept   move.l  (sp)+,a1
        rts

name:   dc.b    'macamiga.device',0
id:     dc.b    'macamiga.device 1.0',13,10,0
dos:    dc.b    'dos.library',0
expansion: dc.b 'expansion.library',0
        even
board:  dc.l    0
device: dc.l    0
units:  dc.l    0,1,2,3,4,5,6,7
        cnop    0,4
block:  ds.b    192
end:
