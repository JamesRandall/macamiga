; What the programs here share: borrowing the machine from the system and
; giving it back, writing in the system's font, and chance.

	section	main,code

; Takes the machine over, with everything off. Leaves a5 at the custom chips.
Take:	move.l	4.w,a6
	lea	GfxName(pc),a1
	moveq	#0,d0
	jsr	-552(a6)		; OpenLibrary
	lea	Saved(pc),a4
	move.l	d0,(a4)
	move.l	d0,a6
	move.l	34(a6),4(a4)		; its view
	move.l	154(a6),14(a4)		; its font
	sub.l	a1,a1
	jsr	-222(a6)		; LoadView, of nothing
	jsr	-270(a6)		; WaitTOF
	jsr	-270(a6)
	jsr	-456(a6)		; OwnBlitter
	jsr	-228(a6)		; WaitBlit
	move.l	4.w,a6
	jsr	-132(a6)		; Forbid
	lea	$dff000,a5
	move.w	INTENAR(a5),8(a4)
	move.w	DMACONR(a5),10(a4)
	move.w	ADKCONR(a5),12(a4)
	move.w	#$7fff,INTENA(a5)
	move.w	#$7fff,INTREQ(a5)
	move.w	#$7fff,DMACON(a5)
	move.w	#$00ff,ADKCON(a5)
	move.w	#0,FMODE(a5)		; (for an A1200's chips to be an A500's)
	move.w	#$0c00,BPLCON3(a5)
	move.w	#$0011,BPLCON4(a5)
	rts

; Gives it back as it was.
Give:	lea	Saved(pc),a4
	waitblit
	move.w	#$7fff,INTENA(a5)
	move.w	#$7fff,INTREQ(a5)
	move.w	#$7fff,DMACON(a5)
	move.l	(a4),a6
	move.l	38(a6),COP1LC(a5)	; its own copper list
	move.w	8(a4),d0
	or.w	#$8000,d0
	move.w	10(a4),d1
	or.w	#$8000,d1
	move.w	12(a4),d2
	or.w	#$8000,d2
	move.w	d1,DMACON(a5)
	move.w	d2,ADKCON(a5)
	move.w	d0,INTENA(a5)
	move.l	4(a4),a1
	jsr	-222(a6)		; LoadView
	jsr	-270(a6)
	jsr	-462(a6)		; DisownBlitter
	move.l	a6,a1
	move.l	4.w,a6
	jsr	-138(a6)		; Permit
	jsr	-414(a6)		; CloseLibrary
	moveq	#0,d0
	rts

; Puts the address in d0 into a pair of moves in a copper list, whose first
; value's at a0, and goes on to the next.
Point:	move.w	d0,4(a0)
	swap	d0
	move.w	d0,(a0)
	addq.l	#8,a0
	rts

; Waits for the bottom of the picture.
Frame:	btst	#5,INTREQR+1(a5)
	beq	Frame
	move.w	#$0020,INTREQ(a5)
	move.w	#$0020,INTREQ(a5)
	rts

; The eight rows of the character in d0, from the system's own font, to (a1).
; Uses d0-d3/a0-a2.
Glyph:	move.l	FontPtr(pc),a0
	and.w	#255,d0
	cmp.b	32(a0),d0
	bcs	.space
	cmp.b	33(a0),d0
	bls	.ok
.space:	moveq	#32,d0
.ok:	moveq	#0,d1
	move.b	32(a0),d1
	sub.w	d1,d0
	add.w	d0,d0
	add.w	d0,d0
	move.l	40(a0),a2		; where each is, in bits
	move.w	(a2,d0.w),d0
	moveq	#0,d1
	move.w	38(a0),d1		; from one row to the next
	move.l	34(a0),a2
	move.w	d0,d2
	lsr.w	#3,d2
	add.w	d2,a2
	and.w	#7,d0
	moveq	#7,d3
.row:	move.b	(a2),d2
	lsl.w	#8,d2
	move.b	1(a2),d2
	lsl.w	d0,d2
	lsr.w	#8,d2
	move.b	d2,(a1)+
	add.l	d1,a2
	dbra	d3,.row
	rts

; Writes the text at a3 at byte d5 of a plane 40 bytes wide, a4.
Print:	moveq	#0,d0
	move.b	(a3)+,d0
	beq	.done
	lea	Letter(pc),a1
	bsr	Glyph
	lea	Letter(pc),a1
	lea	(a4,d5.w),a0
	moveq	#7,d3
.p:	move.b	(a1)+,(a0)
	lea	40(a0),a0
	dbra	d3,.p
	addq.w	#1,d5
	bra	Print
.done:	rts

; A number to chance on, in d0.
Random:	move.l	Seed(pc),d0
	move.l	d0,d1
	lsl.l	#7,d1
	eor.l	d1,d0
	move.l	d0,d1
	lsr.l	#8,d1
	lsr.l	#1,d1
	eor.l	d1,d0
	move.l	d0,d1
	lsl.l	#8,d1
	eor.l	d1,d0
	lea	Seed(pc),a0
	move.l	d0,(a0)
	rts

Seed:	dc.l	$2f6e2b1
Saved:	dc.l	0,0			; graphics.library, the view
	dc.w	0,0,0			; interrupts, DMA, sound
FontPtr: dc.l	0
Letter:	ds.b	8
GfxName: dc.b	"graphics.library",0
	even
