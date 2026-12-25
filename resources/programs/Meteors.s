; Meteors: a game for a joystick in the second port.
;
; The ship, its shot and the six meteors are the eight sprites. The stars
; are two bitplanes that move at different speeds, just by being shown from
; a little further up each frame, and the words are a third.
;
; Click the left mouse button to stop.

; A meteor, and what's known about it.
		rsreset
mX		rs.w	1		; in sixteenths of a dot
mY		rs.w	1
mDX		rs.w	1
mDY		rs.w	1
mBang		rs.w	1		; frames of falling apart still to go
mSize		rs.b	0

	include	"hardware.i"

	section	main,code
Start:	bsr	Take
	bsr	Stars
	bsr	Noise
	bsr	Shower
	bsr	Title
	lea	Planes+24+2,a0		; the ship, and its shot
	move.l	#ShipSprite,d0
	bsr	Point
	move.l	#ShotSprite,d0
	bsr	Point
	bsr	Frame
	move.l	#List,COP1LC(a5)
	move.w	d0,COPJMP1(a5)
	move.w	#$83a0,DMACON(a5)	; bitplanes, copper, sprites

Loop:	bsr	Frame
	bsr	Pointers
	bsr	Fades
	bsr	Joystick
	tst.w	Playing
	beq	.waiting
	bsr	Fly
	bsr	Fire
	bsr	Fall
	bra	.on
.waiting: bsr	Fall			; the meteors come anyway
	btst	#4,Stick+1
	beq	.on
	bsr	NewGame
.on:	bsr	Place
	btst	#6,$bfe001
	bne	Loop
	bra	Give

NewGame: move.w	#1,Playing
	move.w	#3,Lives
	clr.w	Score
	move.w	#152*16,ShipX
	move.w	#216,ShipY
	move.w	#100,Safe
	clr.w	ShotOn
	bsr	Shower
	bsr	Clear
	bra	Status

Shower:	lea	Rocks,a4
	moveq	#5,d7
.r:	bsr	Launch
	lea	mSize(a4),a4
	dbra	d7,.r
	rts

Title:	bsr	Clear
	lea	Hello(pc),a3
	lea	Words+40*100,a4
	moveq	#16,d5
	bsr	Print
	lea	Press(pc),a3
	lea	Words+40*124,a4
	moveq	#10,d5
	bra	Print

Clear:	lea	Words,a0
	move.w	#40*256/4-1,d7
.c:	clr.l	(a0)+
	dbra	d7,.c
	rts

; The score, and the lives there are left.
Status:	lea	Digits(pc),a3
	move.w	Score,d0
	moveq	#4,d6
.d:	ext.l	d0
	divu	#10,d0
	swap	d0
	add.b	#"0",d0
	move.b	d0,(a3,d6.w)
	swap	d0
	dbra	d6,.d
	lea	Words+40*4,a4
	moveq	#1,d5
	bsr	Print
	lea	LifeText(pc),a3
	move.w	Lives,d0
	add.b	#"0",d0
	move.b	d0,6(a3)
	lea	Words+40*4,a4
	moveq	#32,d5
	bra	Print

; Up, down, left, right and fire in Stick's bits 0 to 4.
Joystick: move.w JOY1DAT(a5),d0
	move.w	d0,d1
	lsr.w	#1,d1
	eor.w	d0,d1			; bit 8 is up, bit 0 down
	moveq	#0,d2
	btst	#8,d1
	beq	.a
	bset	#0,d2
.a:	btst	#0,d1
	beq	.b
	bset	#1,d2
.b:	btst	#9,d0
	beq	.c
	bset	#2,d2
.c:	btst	#1,d0
	beq	.d
	bset	#3,d2
.d:	btst	#7,$bfe001
	bne	.e
	bset	#4,d2
.e:	move.w	d2,Stick
	rts

Fly:	move.w	Stick,d2
	move.w	ShipX,d0
	btst	#2,d2
	beq	.r
	sub.w	#48,d0
	bpl	.r
	moveq	#0,d0
.r:	btst	#3,d2
	beq	.u
	add.w	#48,d0
	cmp.w	#304*16,d0
	bls	.u
	move.w	#304*16,d0
.u:	move.w	d0,ShipX
	move.w	ShipY,d0
	btst	#0,d2
	beq	.d
	subq.w	#2,d0
	cmp.w	#120,d0
	bcc	.d
	moveq	#120,d0
.d:	btst	#1,d2
	beq	.ok
	addq.w	#2,d0
	cmp.w	#234,d0
	bls	.ok
	move.w	#234,d0
.ok:	move.w	d0,ShipY
	tst.w	Safe
	beq	.x
	subq.w	#1,Safe
.x:	rts

; The shot: one at a time, but quick.
Fire:	tst.w	ShotOn
	beq	.ready
	sub.w	#11,ShotY
	bpl	.x
	clr.w	ShotOn
.x:	rts
.ready:	btst	#4,Stick+1
	beq	.x
	move.w	#1,ShotOn
	move.w	ShipX,d0
	lsr.w	#4,d0
	move.w	d0,ShotX
	move.w	ShipY,d0
	sub.w	#10,d0
	move.w	d0,ShotY
	move.w	#48,Volumes		; and its noise
	move.w	#180,Zap
	move.l	#Tone,AUD0(a5)
	move.w	#8,AUD0+AUDLEN(a5)
	move.w	#$8201,DMACON(a5)
	rts

; The meteors fall, and hit things.
Fall:	lea	Rocks,a4
	moveq	#5,d7
.rock:	tst.w	mBang(a4)
	beq	.whole
	subq.w	#1,mBang(a4)
	bne	.next
	bsr	Launch
	bra	.next
.whole:	move.w	mDX(a4),d0
	add.w	d0,mX(a4)
	move.w	mDY(a4),d0
	add.w	d0,mY(a4)
	cmp.w	#256*16,mY(a4)
	blt	.here
	bsr	Launch
.here:	tst.w	Playing
	beq	.next
	move.w	mX(a4),d2
	asr.w	#4,d2
	move.w	mY(a4),d3
	asr.w	#4,d3
	tst.w	ShotOn
	beq	.missed
	move.w	ShotX,d0
	sub.w	d2,d0
	add.w	#10,d0
	cmp.w	#20,d0
	bhi	.missed
	move.w	ShotY,d0
	sub.w	d3,d0
	add.w	#12,d0
	cmp.w	#26,d0
	bhi	.missed
	clr.w	ShotOn
	add.w	#10,Score
	bsr	Bang
	bsr	Status
	bra	.next
.missed: tst.w	Safe
	bne	.next
	move.w	ShipX,d0
	lsr.w	#4,d0
	sub.w	d2,d0
	add.w	#11,d0
	cmp.w	#22,d0
	bhi	.next
	move.w	ShipY,d0
	sub.w	d3,d0
	add.w	#11,d0
	cmp.w	#22,d0
	bhi	.next
	bsr	Bang			; it's hit the ship
	move.w	#$0f42,Flash
	move.w	#120,Safe
	subq.w	#1,Lives
	bsr	Status
	tst.w	Lives
	bne	.next
	clr.w	Playing
	clr.w	ShotOn
	lea	Over(pc),a3
	lea	Words+40*100,a4
	move.l	d7,-(sp)
	moveq	#15,d5
	bsr	Print
	lea	Press(pc),a3
	lea	Words+40*124,a4
	moveq	#10,d5
	bsr	Print
	move.l	(sp)+,d7
	rts
.next:	lea	mSize(a4),a4
	dbra	d7,.rock
	rts

Bang:	move.w	#14,mBang(a4)
	move.w	#64*4,Volumes+2
	move.l	#Crash,AUD0+16(a5)
	move.w	#1024,AUD0+16+AUDLEN(a5)
	move.w	#420,AUD0+16+AUDPER(a5)
	move.w	#$8202,DMACON(a5)
	rts

; Starts a meteor (a4) at the top, somewhere. They speed up with the score.
Launch:	bsr	Random
	move.w	d0,d1
	and.w	#255,d1
	add.w	#24,d1
	lsl.w	#4,d1
	move.w	d1,mX(a4)
	swap	d0
	move.w	d0,d1
	and.w	#$3ff,d1
	add.w	#16*16,d1
	neg.w	d1
	move.w	d1,mY(a4)
	move.w	d0,d1
	lsr.w	#8,d1
	and.w	#15,d1
	subq.w	#8,d1
	move.w	d1,mDX(a4)
	lsr.w	#5,d0
	and.w	#15,d0
	add.w	#16,d0
	move.w	Score,d1
	lsr.w	#5,d1
	cmp.w	#40,d1
	bls	.s
	moveq	#40,d1
.s:	add.w	d1,d0
	move.w	d0,mDY(a4)
	clr.w	mBang(a4)
	rts

; The noises die away, and so does the flash.
Fades:	move.w	Flash,d0
	beq	.dark
	move.w	d0,d1
	lsr.w	#1,d1
	and.w	#$0777,d1
	move.w	d1,Flash
.dark:	move.w	d0,Sky+2
	move.w	Volumes,d0
	beq	.a
	subq.w	#3,d0
	move.w	d0,Volumes
.a:	move.w	d0,AUD0+AUDVOL(a5)
	add.w	#24,Zap
	move.w	Zap,AUD0+AUDPER(a5)
	move.w	Volumes+2,d0
	beq	.b
	subq.w	#4,d0
	move.w	d0,Volumes+2
.b:	lsr.w	#2,d0
	move.w	d0,AUD0+16+AUDVOL(a5)
	rts

; Shows the stars from a bit further up.
Pointers: subq.w #1,Far
	bpl	.a
	move.w	#511,Far
.a:	subq.w	#3,Near
	bpl	.b
	add.w	#768,Near
.b:	lea	Planes+2,a0
	move.w	Far,d0
	lsr.w	#1,d0
	mulu	#40,d0
	add.l	#StarsA,d0
	bsr	Point
	moveq	#0,d0
	move.w	Near,d0
	divu	#3,d0
	mulu	#40,d0
	add.l	#StarsB,d0
	bsr	Point
	move.l	#Words,d0
	bra	Point

; Puts the sprites where they've got to.
Place:	lea	ShipSprite,a0
	moveq	#0,d0
	move.w	#300,d1			; (out of sight)
	tst.w	Playing
	beq	.ship
	btst	#2,Safe+1		; it flickers while it can't be hurt
	bne	.ship
	move.w	ShipX,d0
	lsr.w	#4,d0
	move.w	ShipY,d1
.ship:	bsr	Control
	lea	ShotSprite,a0
	moveq	#0,d0
	move.w	#300,d1
	tst.w	ShotOn
	beq	.shot
	move.w	ShotX,d0
	move.w	ShotY,d1
.shot:	bsr	Control
	lea	Rocks,a4
	lea	RockSprites,a1
	lea	Planes+24+16+2,a2	; their pointers, in the copper's list
	moveq	#5,d7
.rock:	move.l	a1,a0			; whole, or in bits
	tst.w	mBang(a4)
	beq	.whole
	lea	72(a0),a0
.whole:	move.l	a0,d0
	move.w	d0,4(a2)
	swap	d0
	move.w	d0,(a2)
	addq.l	#8,a2
	move.w	mX(a4),d0
	asr.w	#4,d0
	move.w	mY(a4),d1
	asr.w	#4,d1
	cmp.w	#-16,d1
	bgt	.seen
	move.w	#300,d1
.seen:	bsr	Control
	lea	144(a1),a1
	lea	mSize(a4),a4
	dbra	d7,.rock
	rts

; Sets a sprite's control words, for dot d0, line d1. All are 16 lines tall.
Control: add.w	#128,d0
	add.w	#44,d1
	move.w	d1,d2
	add.w	#16,d2
	moveq	#0,d3
	btst	#8,d1
	beq	.a
	bset	#2,d3
.a:	btst	#8,d2
	beq	.b
	bset	#1,d3
.b:	lsr.w	#1,d0
	bcc	.c
	bset	#0,d3
.c:	move.b	d1,(a0)
	move.b	d0,1(a0)
	move.b	d2,2(a0)
	move.b	d3,3(a0)
	rts

; Two skies, each twice over so that it can go round.
Stars:	lea	StarsA,a4
	moveq	#69,d7
	bsr	.some
	lea	StarsB,a4
	moveq	#29,d7
.some:	bsr	Random
	moveq	#0,d1
	move.b	d0,d1			; the line
	mulu	#40,d1
	lsr.l	#8,d0
	and.l	#$fff,d0
	divu	#320,d0
	swap	d0			; the dot
	move.w	d0,d2
	lsr.w	#3,d2
	add.w	d2,d1
	not.w	d0
	lea	(a4,d1.w),a0
	bset	d0,(a0)
	lea	40*256(a0),a0
	bset	d0,(a0)
	dbra	d7,.some
	rts

Noise:	lea	Crash,a4
	move.w	#2047,d7
.n:	bsr	Random
	move.b	d0,(a4)+
	dbra	d7,.n
	rts

Hello:	dc.b	"METEORS",0
Press:	dc.b	"PRESS FIRE TO START",0
Over:	dc.b	"GAME  OVER",0
Digits:	dc.b	"00000",0
LifeText: dc.b	"SHIPS 3",0
	even

	section	pictures,data_c
List:	dc.w	DIWSTRT,$2c81,DIWSTOP,$2cc1,DDFSTRT,$38,DDFSTOP,$d0
	dc.w	BPLCON0,$3200,BPLCON1,0,BPLCON2,$24,BPL1MOD,0,BPL2MOD,0
Planes:
reg	set	BPL1PT
	rept	6
	dc.w	reg,0
reg	set	reg+2
	endr
reg	set	SPR0PT
	rept	16
	dc.w	reg,0
reg	set	reg+2
	endr
Sky:	dc.w	COLOR,0,COLOR+2,$0668,COLOR+4,$0fff,COLOR+6,$0fff
	dc.w	COLOR+8,$0fd4,COLOR+10,$0fd4,COLOR+12,$0fd4,COLOR+14,$0fd4
	dc.w	COLOR+34,$0fff,COLOR+36,$04af,COLOR+38,$0f52
	dc.w	COLOR+42,$0ca8,COLOR+44,$0864,COLOR+46,$0432
	dc.w	COLOR+50,$0bbc,COLOR+52,$0778,COLOR+54,$0445
	dc.w	COLOR+58,$0ab8,COLOR+60,$0675,COLOR+62,$0343
	dc.w	$ffff,$fffe

ShipSprite:	dc.w	0,0
	dc.w	%0000000110000000,%0000000000000000
	dc.w	%0000000110000000,%0000000000000000
	dc.w	%0000001001000000,%0000000110000000
	dc.w	%0000001001000000,%0000000110000000
	dc.w	%0000001001000000,%0000000110000000
	dc.w	%0000011001100000,%0000000110000000
	dc.w	%0000011001100000,%0000000110000000
	dc.w	%0000111001110000,%0000000110000000
	dc.w	%0000111111110000,%0000000000000000
	dc.w	%0001101111011000,%0000010000100000
	dc.w	%0011001111001100,%0000110000110000
	dc.w	%0110001111000110,%0001110000111000
	dc.w	%1100011111100011,%0011000000001100
	dc.w	%1100011001100011,%0000000000000000
	dc.w	%0000011001100000,%0000011001100000
	dc.w	%0000001001000000,%0000001001000000
	dc.w	0,0
ShotSprite:	dc.w	0,0
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000110000000,%0000000010000000
	dc.w	%0000000110000000,%0000000010000000
	dc.w	%0000000110000000,%0000000010000000
	dc.w	%0000000110000000,%0000000010000000
	dc.w	%0000000110000000,%0000000010000000
	dc.w	%0000000110000000,%0000000010000000
	dc.w	%0000000110000000,%0000000010000000
	dc.w	%0000000110000000,%0000000010000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
; Three meteors, twice, each with itself in bits after it.
RockSprites:
	dc.w	0,0
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000001111000000,%0000000000000000
	dc.w	%0000011110110000,%0000000001001000
	dc.w	%0000111010000000,%0000000101111100
	dc.w	%0000101111000000,%0000010000111100
	dc.w	%0011111000000000,%0000000111111100
	dc.w	%0111100000000000,%0000011111111100
	dc.w	%1111110000101000,%0000001111111000
	dc.w	%1111110000011000,%0000001111111100
	dc.w	%1111000011011100,%0000111111111100
	dc.w	%0100000000111100,%0011111111111100
	dc.w	%0000000001111110,%0001111111111110
	dc.w	%0000001111111100,%0000111111111100
	dc.w	%0000001011111000,%0000011111111000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000001000000000,%0000001000000000
	dc.w	%0000001010000000,%0000000010000000
	dc.w	%0000000000000000,%0000010000100000
	dc.w	%0000100000000000,%0000100000100000
	dc.w	%0000101000010000,%0000001000000000
	dc.w	%0000001001101000,%0000001010100000
	dc.w	%0010101000000110,%0000100001100100
	dc.w	%1000000000000000,%1010000000010000
	dc.w	%0011000000000010,%0000000000100000
	dc.w	%0010111000100001,%0010101000001011
	dc.w	%0010000000100000,%0001000000110000
	dc.w	%0110010000000000,%0010000000001000
	dc.w	%0000010000000000,%0000001000000000
	dc.w	%0011000000000000,%0011010010010000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000001000000000,%0000001000000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000111100000000,%0000000000000000
	dc.w	%0000111111000000,%0000000000000000
	dc.w	%0001111110000000,%0000000001111000
	dc.w	%0001101101100000,%0000010010011000
	dc.w	%0001100000000000,%0000011111111100
	dc.w	%0001110000000100,%0000001111111100
	dc.w	%0011000000000100,%0000111111111100
	dc.w	%0111100000010110,%0000011111111110
	dc.w	%0111000000101110,%0000111111111110
	dc.w	%0100000011111110,%0011111111111110
	dc.w	%0000000011011110,%0011111111111110
	dc.w	%0000001111111100,%0001111111111100
	dc.w	%0000001110000000,%0000111110000000
	dc.w	%0000010000000000,%0000011100000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000000000000000,%0000001000000000
	dc.w	%0000000100100000,%0000000001000000
	dc.w	%0000000000001000,%0010000000001000
	dc.w	%0000000000010000,%0000000000110000
	dc.w	%0100010010100000,%0100010000100000
	dc.w	%0000000000101010,%0000000000100000
	dc.w	%0000101001000011,%0000001000001001
	dc.w	%0100000000010010,%0100000000010100
	dc.w	%0001010000110001,%0000010000010001
	dc.w	%0100000001100000,%0001000001010000
	dc.w	%0001010000000100,%0000000010110000
	dc.w	%0001000000000010,%0000000000001010
	dc.w	%0000010000100000,%0000001001100000
	dc.w	%0010110000110000,%0000000000100000
	dc.w	%0000000100000000,%0000000110000000
	dc.w	%0000000000000000,%0000000001000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000011111000000,%0000000000100000
	dc.w	%0000111110110000,%0000000001000000
	dc.w	%0000111111010000,%0000000000101000
	dc.w	%0001111110100000,%0000000001011000
	dc.w	%0001110000001000,%0000001111111000
	dc.w	%0011101000000000,%0000010111111000
	dc.w	%0111001100000100,%0000110011111100
	dc.w	%0100000000101110,%0011111111111110
	dc.w	%1111000000111110,%0000111111111110
	dc.w	%0000000000111110,%0111111111111110
	dc.w	%0111000110111110,%0000111111111110
	dc.w	%0000000011111100,%0001111111111100
	dc.w	%0000001011100000,%0000011111100000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000001000000000,%0000000000000000
	dc.w	%0000000000100000,%0000000000000000
	dc.w	%0000010000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000001000
	dc.w	%0000000000011010,%0000000000001000
	dc.w	%0000100000100010,%0001000000000000
	dc.w	%1000000000010000,%1000010000010000
	dc.w	%0001000000000000,%1000000000001010
	dc.w	%1110000000000000,%1000000000000001
	dc.w	%0110000000000010,%0100000000000000
	dc.w	%0010001000100000,%0010001000100000
	dc.w	%0000000000100000,%0100100000100000
	dc.w	%0000000000010000,%0010010000010000
	dc.w	%0000000001100000,%0000001001100000
	dc.w	%0000010111000000,%0000010110000000
	dc.w	%0000000010000000,%0000000010000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000011000000,%0000000000000000
	dc.w	%0000001110000000,%0000000001110000
	dc.w	%0011111011000000,%0000000100111000
	dc.w	%0111101110100100,%0000010001011100
	dc.w	%0111101010000100,%0000010101111110
	dc.w	%0111111000000000,%0000000111111110
	dc.w	%0111110000010110,%0000001111111110
	dc.w	%0011110000011000,%0000001111111100
	dc.w	%0011000000101000,%0000111111111000
	dc.w	%0000000000111000,%0001111111111000
	dc.w	%0000001000111000,%0001111111111000
	dc.w	%0000010011111000,%0001111111111000
	dc.w	%0000010111110000,%0000111111110000
	dc.w	%0000000111110000,%0000000111110000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000000001000000,%0000001001000000
	dc.w	%0000010100000000,%0000010000000000
	dc.w	%0001001000000000,%0000000000000000
	dc.w	%0010010000010000,%0000010001010100
	dc.w	%0000100000000000,%0000101000010000
	dc.w	%0000000001000100,%0010110001000100
	dc.w	%1001001001100000,%0001001001000000
	dc.w	%1010000000000000,%1010100000000000
	dc.w	%0100010000010100,%0100010000000100
	dc.w	%1000000000000001,%1000000000000101
	dc.w	%0000000000000000,%0000100000000000
	dc.w	%0001000001000100,%0000000000100100
	dc.w	%0000010000001000,%0000010000001000
	dc.w	%0000000000001100,%0000100000100000
	dc.w	%0000100011000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000000100000000,%0000000000000000
	dc.w	%0000011111000000,%0000000000000000
	dc.w	%0001111111100000,%0000000000011100
	dc.w	%0111111101100010,%0000000010011110
	dc.w	%0111110100001110,%0000001011111110
	dc.w	%0111110000000000,%0000001111111110
	dc.w	%0111011000001010,%0000100111111110
	dc.w	%0001100000010000,%0010011111111100
	dc.w	%0000000001001000,%0001111111111000
	dc.w	%0000100000110000,%0001011111111000
	dc.w	%0000001001111000,%0001111111111000
	dc.w	%0000001000111000,%0001111111111000
	dc.w	%0000011111110000,%0000111111110000
	dc.w	%0000001010000000,%0000111110000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000000001000000,%0000000001000000
	dc.w	%0000000100000000,%0000001100000000
	dc.w	%0000011010001000,%0000000000001000
	dc.w	%0000000010001000,%0000000001000100
	dc.w	%0101000000101100,%0011000000000100
	dc.w	%0100001100010000,%0110000000000000
	dc.w	%0100010000100100,%0110000000000000
	dc.w	%0000000000000000,%0010000000000000
	dc.w	%0100000000100011,%0110000000100010
	dc.w	%0000001000000000,%0001100000001000
	dc.w	%0000000000011000,%0000000000100000
	dc.w	%0000000000000000,%0001001000100000
	dc.w	%0000000000000000,%0000000010000100
	dc.w	%0000001010000000,%0000001010000000
	dc.w	%0000000100100000,%0000000100000000
	dc.w	%0000000011000000,%0000000010000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000000000000000,%0000000000000000
	dc.w	%0000001000000000,%0000000000000000
	dc.w	%0000111110000000,%0000000000000000
	dc.w	%0001111011000000,%0000000100111100
	dc.w	%0011110010000010,%0000001101111110
	dc.w	%0111111100000100,%0000000011111110
	dc.w	%0111111100000010,%0000000011111110
	dc.w	%0110111000011010,%0001000111111110
	dc.w	%0110010000001100,%0001101111111100
	dc.w	%0011000000111100,%0000111111111100
	dc.w	%0001000000011000,%0000111111111000
	dc.w	%0000000010111000,%0000111111111000
	dc.w	%0000000001111000,%0000111111111000
	dc.w	%0000000101110000,%0000111111110000
	dc.w	%0000001110000000,%0000011110000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
	dc.w	0,0
	dc.w	%0000001000000000,%0000000000000000
	dc.w	%0000001000100000,%0000001100100000
	dc.w	%0010000000000000,%0010000000000000
	dc.w	%0000100000010000,%0000100000000000
	dc.w	%0000100000000000,%0101100100000000
	dc.w	%0001100010000000,%0000001010000000
	dc.w	%0010010000000110,%0001110000000100
	dc.w	%0001010000001000,%0011010000011010
	dc.w	%0000000000000000,%0001000000000000
	dc.w	%0010000001000000,%0000000000000010
	dc.w	%0000000001000010,%0000100011001000
	dc.w	%0011001010000000,%0000010000000000
	dc.w	%0010000010010000,%0000000000010000
	dc.w	%0000100000100000,%0000000000100000
	dc.w	%0000010000000000,%0000000000000000
	dc.w	%0000000000000000,%0000000000000000
	dc.w	0,0
Tone:	dc.b	100,100,100,100,60,20,-20,-60,-100,-100,-100,-100,-60,-20,20,60

	section	state,bss
Playing: ds.w	1
Score:	ds.w	1
Lives:	ds.w	1
Safe:	ds.w	1
Stick:	ds.w	1
ShipX:	ds.w	1
ShipY:	ds.w	1
ShotOn:	ds.w	1
ShotX:	ds.w	1
ShotY:	ds.w	1
Volumes: ds.w	2
Zap:	ds.w	1
Flash:	ds.w	1
Far:	ds.w	1
Near:	ds.w	1
Rocks:	ds.b	mSize*6

	section	screens,bss_c
Crash:	ds.b	2048
StarsA:	ds.b	40*512
StarsB:	ds.b	40*512
Words:	ds.b	40*256

	include	"system.i"
	end
