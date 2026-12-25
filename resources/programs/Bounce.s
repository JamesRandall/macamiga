; Bounce: a ball, turning and bouncing, after the one that showed the Amiga
; to the world in 1984.
;
; The ball's worked out dot by dot at the start: each belongs to one of 56
; slices round it, in one of eight bands, and gets one of fourteen colours.
; Nothing's drawn again to turn it: only the colours go round.
;
; There's no screen for it to be on, either, just a strip as tall as it is.
; The blitter moves it along that, and the copper switches the strip on at
; whichever line the ball's got to.
;
; Click the left button to stop.

BOXW	equ	16			; the ball and its margins: 128 dots…
BOXH	equ	114			; …by 114
WIDE	equ	48			; bytes across the strip, with room at each side

	include	"hardware.i"

	section	main,code
Start:	bsr	Take
	move.w	#$8240,DMACON(a5)
	bsr	Boing
	bsr	Grid
	bsr	Ball

	bsr	Show
	bsr	Frame
	move.l	#List,COP1LC(a5)
	move.w	d0,COPJMP1(a5)
	move.w	#$83c0,DMACON(a5)

; (It's all drawn before the picture starts, so one screen's enough.)
Loop:	bsr	Frame
	bsr	Draw
	bsr	Turn
	bsr	Move
	btst	#6,$bfe001
	bne	Loop
	bra	Give

; Where the planes are, for the copper: the wall, and the strip's four.
Show:	lea	Planes+2,a0
	move.l	#Back,d0
	bsr	Point
	move.l	#Strip+2,d2
	moveq	#3,d7
.p:	move.l	d2,d0
	bsr	Point
	add.l	#WIDE*BOXH,d2
	dbra	d7,.p
	rts

; Its colours go round: seven red, seven white. (Two of each, as the wall's
; lines may be behind it.)
Turn:	move.w	Angle,d0
	tst.w	SpeedX
	bmi	.left
	addq.w	#1,d0
	cmp.w	#14,d0
	bcs	.ok
	moveq	#0,d0
	bra	.ok
.left:	subq.w	#1,d0
	bpl	.ok
	moveq	#13,d0
.ok:	move.w	d0,Angle
	lea	COLOR+4(a5),a0
	moveq	#13,d7
.c:	move.w	#$0f00,d1
	cmp.w	#7,d0
	bcs	.red
	move.w	#$0fff,d1
.red:	move.w	d1,(a0)+
	move.w	d1,(a0)+
	addq.w	#1,d0
	cmp.w	#14,d0
	bne	.n
	moveq	#0,d0
.n:	dbra	d7,.c
	rts

; It falls, and bounces off the floor and the walls.
Move:	move.w	PlaceX,d0
	add.w	SpeedX,d0
	bpl	.a
	moveq	#0,d0
	neg.w	SpeedX
	moveq	#1,d1			; on the left
	bsr	Hit
.a:	cmp.w	#224,d0
	bls	.b
	move.w	#224,d0
	neg.w	SpeedX
	moveq	#2,d1			; on the right
	bsr	Hit
.b:	move.w	d0,PlaceX
	move.w	SpeedY,d0
	addq.w	#3,d0
	move.w	d0,SpeedY
	add.w	PlaceY,d0
	cmp.w	#140*16,d0
	bcs	.c
	move.w	#140*16,d0
	move.w	#-114,SpeedY
	moveq	#3,d1			; and from both sides
	bsr	Hit
.c:	move.w	d0,PlaceY
	rts

; Hit: on channel 0, 1 or both.
Hit:	move.w	d1,DMACON(a5)
	move.w	#300,d2			; (Paula has to see it's off.)
.w:	dbra	d2,.w
	lea	AUD0(a5),a0
	moveq	#1,d2
.ch:	move.l	#Sample,(a0)
	move.w	#2048,AUDLEN(a0)
	move.w	#360,AUDPER(a0)
	move.w	#64,AUDVOL(a0)
	lea	16(a0),a0
	dbra	d2,.ch
	move.w	d1,d2
	or.w	#$8200,d2
	move.w	d2,DMACON(a5)
	move.w	#300,d2
.v:	dbra	d2,.v
	move.l	#Silence,AUD0(a5)	; once, and then nothing
	move.l	#Silence,AUD0+16(a5)
	move.w	#1,AUD0+AUDLEN(a5)
	move.w	#1,AUD0+16+AUDLEN(a5)
	rts

; Copies the ball to where it is along the strip, margins and all, which rubs
; out where it was. Then tells the copper which lines it's on.
Draw:	move.w	PlaceY,d0
	lsr.w	#4,d0
	add.w	#$2c,d0
	move.b	d0,On
	add.w	#BOXH,d0
	move.b	d0,Off
	move.l	#$0001fffe,d1		; (no wait at all)
	cmp.w	#256,d0
	bcs	.early
	move.l	#$ffdffffe,d1		; it counts lines from 0 again after 255
.early:	move.l	d1,Past
	lea	Strip,a1
	move.w	PlaceX,d0
	move.w	d0,d1
	lsr.w	#4,d1
	add.w	d1,d1
	add.w	d1,a1
	ror.w	#4,d0
	and.w	#$f000,d0
	or.w	#$09f0,d0
	lea	BallPic,a0
	moveq	#3,d7
.plane:	waitblit
	move.w	d0,BLTCON0(a5)
	move.w	#0,BLTCON1(a5)
	move.l	#$ffff0000,BLTAFWM(a5)
	move.w	#-2,BLTAMOD(a5)
	move.w	#WIDE-BOXW-2,BLTDMOD(a5)
	move.l	a0,BLTAPT(a5)
	move.l	a1,BLTDPT(a5)
	move.w	#BOXH*64+BOXW/2+1,BLTSIZE(a5)
	lea	BOXW*BOXH(a0),a0
	lea	WIDE*BOXH(a1),a1
	dbra	d7,.plane
	rts

; Works out the ball: 48 dots from its middle to its edge.
Ball:	moveq	#-48,d7			; down
.row:	moveq	#-48,d6			; across
.dot:	move.w	d6,d0
	muls	d0,d0
	move.w	d7,d1
	muls	d1,d1
	add.w	d1,d0
	cmp.w	#48*48,d0
	bhi	.next			; outside it
	move.w	d6,d0			; lean it over by 15 degrees
	muls	#247,d0
	move.w	d7,d1
	muls	#66,d1
	add.l	d1,d0
	asr.l	#8,d0			; d0: across it, as it leans
	move.w	d7,d1
	muls	#247,d1
	move.w	d6,d2
	muls	#66,d2
	sub.l	d2,d1
	asr.l	#8,d1			; d1: down it
	move.w	d1,d2
	bpl	.south
	neg.w	d2
.south:	lea	HalfWidth(pc),a0
	moveq	#0,d3
	move.b	(a0,d2.w),d3		; how wide it is there
	move.w	d0,d4
	bpl	.east
	neg.w	d4
.east:	lsl.w	#6,d4
	ext.l	d4
	divu	d3,d4
	cmp.w	#64,d4
	bls	.in
	moveq	#64,d4
.in:	lea	Slice(pc),a0
	moveq	#0,d5
	move.b	(a0,d4.w),d5		; how far round, 0 to 28
	tst.w	d0
	bpl	.r
	neg.w	d5
.r:	add.w	#28,d5
	lea	Band(pc),a0
	btst	#0,48(a0,d1.w)		; the bands take turns
	beq	.even
	addq.w	#7,d5
.even:	ext.l	d5
	divu	#14,d5
	swap	d5
	addq.w	#1,d5			; its colour, 1 to 14
	move.w	d7,d0
	add.w	#57,d0
	mulu	#BOXW,d0
	move.w	d6,d1
	add.w	#64,d1
	move.w	d1,d2
	lsr.w	#3,d2
	add.w	d2,d0
	not.w	d1
	lea	BallPic,a0
	add.w	d0,a0
	moveq	#3,d3
.bit:	lsr.w	#1,d5
	bcc	.no
	bset	d1,(a0)
.no:	lea	BOXW*BOXH(a0),a0
	dbra	d3,.bit
.next:	addq.w	#1,d6
	cmp.w	#48,d6
	ble	.dot
	addq.w	#1,d7
	cmp.w	#48,d7
	ble	.row
	rts

; Half its width, so far from its middle.
HalfWidth:	dc.b	48,48,48,48,48,48,48,47,47,47,47,47,46,46,46,46,45,45,44,44,44,43,43,42
	dc.b	42,41,40,40,39,38,37,37,36,35,34,33,32,31,29,28,27,25,23,21,19,17,14,10
	dc.b	1,1
; How far round is so far across, in 64ths.
Slice:	dc.b	0,0,1,1,1,1,2,2,2,3,3,3,3,4,4,4,5,5,5,5,6,6,6,7
	dc.b	7,7,7,8,8,8,9,9,9,10,10,10,11,11,11,12,12,12,13,13,14,14,14,15
	dc.b	15,16,16,16,17,17,18,18,19,20,20,21,22,23,24,25,28
; Which band of eight each line down it is in.
Band:	dc.b	0,0,0,0,1,1,1,1,1,1,1,1,1,1,1,2,2,2,2,2,2,2,2,2
	dc.b	2,2,2,2,2,2,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3
	dc.b	4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,5,5,5,5,5
	dc.b	5,5,5,5,5,5,5,5,5,5,6,6,6,6,6,6,6,6,6,6,6,7,7,7
	dc.b	7,7
	even

; The wall behind, and the floor.
Grid:	lea	Back,a0
	moveq	#12,d7			; lines across, sixteen apart
.across: lea	4(a0),a1
	moveq	#31,d6
.dash:	move.b	#$ff,(a1)+
	dbra	d6,.dash
	move.b	#$80,(a1)
	lea	WIDE*16(a0),a0
	dbra	d7,.across
	lea	Back+4,a0		; and down
	move.w	#192,d7
.down:	moveq	#15,d6
	move.l	a0,a1
.post:	or.b	#$80,(a1)
	addq.l	#2,a1
	dbra	d6,.post
	or.b	#$80,(a1)
	lea	WIDE(a0),a0
	dbra	d7,.down
	lea	Back+WIDE*192,a0		; the floor spreads out towards us
	moveq	#0,d7
.floor:	moveq	#-8,d6
.spoke:	move.w	d6,d0
	move.w	d7,d1
	add.w	#128,d1
	muls	d1,d0
	asr.w	#3,d0
	add.w	#160,d0
	cmp.w	#319,d0
	bhi	.off
	move.w	d0,d1
	lsr.w	#3,d1
	not.w	d0
	bset	d0,(a0,d1.w)
.off:	addq.w	#1,d6
	cmp.w	#8,d6
	ble	.spoke
	cmp.w	#6,d7
	beq	.line
	cmp.w	#16,d7
	beq	.line
	cmp.w	#30,d7
	bne	.no
.line:	move.w	d7,d0			; from the first spoke to the last
	add.w	#128,d0
	move.w	d0,d2
	neg.w	d0
	add.w	#160,d0
	add.w	#160,d2
.along:	move.w	d0,d1
	lsr.w	#3,d1
	move.w	d0,d3
	not.w	d3
	bset	d3,(a0,d1.w)
	addq.w	#1,d0
	cmp.w	d2,d0
	bne	.along
.no:	lea	WIDE(a0),a0
	addq.w	#1,d7
	cmp.w	#31,d7
	bne	.floor
	rts

; The noise it makes: a low note, falling, with a thud at the front.
Boing:	lea	Sample,a1
	lea	Sine,a2
	moveq	#0,d4			; where in the wave
	move.w	#4095,d7
.s:	move.w	d7,d0			; the note falls
	lsr.w	#4,d0
	add.w	#200,d0
	add.w	d0,d4
	move.w	d4,d0
	lsr.w	#7,d0
	and.w	#$1fe,d0
	move.w	(a2,d0.w),d5
	muls	d7,d5			; and dies away
	swap	d5
	asr.w	#3,d5
	cmp.w	#3700,d7
	bcs	.quiet
	bsr	Random
	asr.b	#2,d0
	ext.w	d0
	add.w	d0,d5
.quiet:	cmp.w	#127,d5
	ble	.t
	moveq	#127,d5
.t:	cmp.w	#-128,d5
	bge	.u
	moveq	#-128,d5
.u:	move.b	d5,(a1)+
	dbra	d7,.s
	rts

	section	lists,data_c
List:	dc.w	DIWSTRT,$2c81,DIWSTOP,$2cc1,DDFSTRT,$38,DDFSTOP,$d0
	dc.w	BPLCON0,$1200,BPLCON1,0,BPLCON2,0
	dc.w	BPL1MOD,WIDE-40,BPL2MOD,WIDE-40
Planes:
reg	set	BPL1PT
	rept	10
	dc.w	reg,0
reg	set	reg+2
	endr
	dc.w	COLOR,$0aaa,COLOR+2,$0a0a
On:	dc.w	$2c07,$fffe,BPLCON0,$5200
Past:	dc.w	$0001,$fffe
Off:	dc.w	$2c07,$fffe,BPLCON0,$1200
	dc.w	$ffff,$fffe
Silence: dc.w	0

	section	places,data
PlaceX:	dc.w	10
PlaceY:	dc.w	2*16
SpeedX:	dc.w	2
SpeedY:	dc.w	0
Angle:	dc.w	0

	section	pictures,bss_c
BallPic: ds.b	BOXW*BOXH*4
Sample:	ds.b	4096
Back:	ds.b	WIDE*256
Strip:	ds.b	WIDE*BOXH*4

	include	"system.i"
	section	tables,data
	include	"sine.i"
	end
