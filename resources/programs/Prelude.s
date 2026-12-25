; Prelude: the first of Bach's Well-Tempered Clavier, in C, on Paula's four
; channels.
;
; Each bar's five notes, and all of them are played twice in the same order:
; the first two are held, and the other three go round over them. Every
; note's drawn as it's played, low at the bottom, coloured by which it was.
;
; Click the left button to stop.

SPEED	equ	11			; frames to a semiquaver

	include	"hardware.i"

	section	main,code
Start:	bsr	Take
	bsr	Pluck
	bsr	Build
	lea	Planes+2,a0
	move.l	#PlaneA,d0
	bsr	Point
	move.l	#PlaneB,d0
	bsr	Point
	move.l	#Text,d0
	bsr	Point
	lea	Title(pc),a3
	lea	Text+40*232,a4
	moveq	#2,d5
	bsr	Print
	bsr	Frame
	move.l	#List,COP1LC(a5)
	move.w	d0,COPJMP1(a5)
	move.w	#$8380,DMACON(a5)
	move.w	#25,Beat

Loop:	bsr	Frame
	bsr	Fade
	bsr	Play
	btst	#6,$bfe001
	bne	Loop
	bra	Give

; What's sounding dies away, slower for the held notes.
Fade:	lea	Volumes,a0
	lea	AUD0(a5),a1
	moveq	#3,d7
.v:	move.w	(a0),d0
	move.w	d0,d1
	lsr.w	#6,d1			; quickly at first
	addq.w	#1,d1
	cmp.w	#2,d7
	bcc	.held
	add.w	d1,d1
.held:	sub.w	d1,d0
	bpl	.ok
	moveq	#0,d0
.ok:	move.w	d0,(a0)+
	lsr.w	#4,d0
	move.w	d0,AUDVOL(a1)
	lea	16(a1),a1
	dbra	d7,.v
	rts

Play:	subq.w	#1,Beat
	bpl	.x
	move.w	Slow,Beat
	move.w	Step,d6
	move.w	Bar,d5
	cmp.w	#0,d6
	bne	.same
	btst	#0,d5			; a clean page every other bar
	bne	.same
	bsr	Wipe
.same:	move.w	d5,d0
	lsl.w	#4,d0
	lea	Music(pc),a0
	add.w	d0,a0
	moveq	#0,d4
	move.b	(a0,d6.w),d4		; the note
	addq.w	#1,Step
	cmp.w	#16,Step
	bne	.go
	clr.w	Step
	addq.w	#1,Bar
	cmp.w	#BARS,Bar
	bne	.late
	clr.w	Bar
	move.w	#SPEED,Slow
	bra	.go
.late:	cmp.w	#BARS-3,Bar		; it slows down to the end
	bcs	.go
	addq.w	#3,Slow
.go:	tst.b	d4
	beq	.x
	bsr	Note
	bra	Mark
.x:	rts

; Plays note d4 (60 is middle C), which is number d6 in bar d5: the first two
; of the half bar on channels 0 and 1, the others on 2 and 3 in turn.
Note:	move.w	d6,d0
	and.w	#7,d0
	cmp.w	#2,d0
	bcs	.held
	and.w	#1,d0
	addq.w	#2,d0
.held:	move.w	d0,d3
	move.w	d3,d2
	lsl.w	#4,d2
	lea	AUD0(a5),a1
	add.w	d2,a1
	moveq	#0,d1
	bset	d3,d1
	move.w	d1,DMACON(a5)
	move.w	#200,d2
.w:	dbra	d2,.w
	move.w	d4,d1
	sub.w	#36,d1
	add.w	d1,d1
	lea	Periods(pc),a2
	move.w	(a2,d1.w),AUDPER(a1)
	move.l	#String,(a1)
	move.w	#16,AUDLEN(a1)
	move.w	#900,d1
	cmp.w	#2,d3
	bcs	.loud
	move.w	#760,d1
.loud:	move.w	d3,d2
	add.w	d2,d2
	lea	Volumes,a2
	move.w	d1,(a2,d2.w)
	lsr.w	#4,d1
	move.w	d1,AUDVOL(a1)
	move.w	#$8200,d1
	bset	d3,d1
	move.w	d1,DMACON(a5)
	rts

; Draws it.
Mark:	move.w	d5,d0			; ten dots for each, two bars across
	and.w	#1,d0
	lsl.w	#4,d0
	add.w	d6,d0
	mulu	#10,d0
	move.w	#90,d1			; and four lines
	sub.w	d4,d1
	lsl.w	#2,d1
	mulu	#40,d1
	lea	PlaneA,a0
	cmp.w	#1,d3
	beq	.second
	bcs	.both
	bsr	.box			; the ones that go round: colour 1
	rts
.both:	movem.l	d0-d1,-(sp)
	bsr	.box
	movem.l	(sp)+,d0-d1
.second: lea	PlaneB,a0
.box:	add.l	d1,a0
	moveq	#8,d7
.dot:	move.w	d0,d1
	lsr.w	#3,d1
	move.w	d0,d2
	not.w	d2
	bset	d2,(a0,d1.w)
	bset	d2,40(a0,d1.w)
	bset	d2,80(a0,d1.w)
	addq.w	#1,d0
	dbra	d7,.dot
	rts

Wipe:	lea	PlaneA,a1
	move.w	#40*256*2/4-1,d7
.c:	clr.l	(a1)+
	dbra	d7,.c
	rts

; A string: a wave with more in it than a plain one.
Pluck:	lea	String,a0
	lea	Sine,a1
	moveq	#0,d7
.s:	move.w	d7,d0
	lsl.w	#4,d0			; 32 steps round
	moveq	#0,d2
	move.w	d0,d1
	and.w	#$1fe,d1
	move.w	(a1,d1.w),d2
	ext.l	d2
	move.w	d0,d1
	add.w	d1,d1
	and.w	#$1fe,d1
	move.w	(a1,d1.w),d3
	asr.w	#1,d3
	ext.l	d3
	add.l	d3,d2
	move.w	d0,d1
	mulu	#3,d1
	and.w	#$1fe,d1
	move.w	(a1,d1.w),d3
	asr.w	#2,d3
	ext.l	d3
	add.l	d3,d2
	asr.l	#8,d2
	move.b	d2,(a0)+
	addq.w	#1,d7
	cmp.w	#32,d7
	bne	.s
	rts

; The colours behind: dusk, from the top down.
Build:	lea	Lines,a0
	move.w	#$2c,d0
	moveq	#0,d7
.l:	move.b	d0,(a0)+
	move.b	#$07,(a0)+
	move.w	#$fffe,(a0)+
	move.w	#COLOR,(a0)+
	move.w	d7,d1
	lsr.w	#2,d1			; 0 to 12
	move.w	d1,d2
	lsr.w	#1,d2
	lsl.w	#8,d2
	move.w	d1,d3
	lsr.w	#2,d3
	lsl.w	#4,d3
	or.w	d3,d2
	moveq	#9,d3
	lsr.w	#2,d1
	sub.w	d1,d3
	or.w	d3,d2
	move.w	d2,(a0)+
	addq.w	#4,d0
	addq.w	#1,d7
	cmp.w	#53,d7
	bne	.l
	move.l	#$fffffffe,(a0)
	rts

Title:	dc.b	"J. S. BACH: PRELUDE IN C, BWV 846",0
	even
; From the C two below middle C, up, for a wave of 32.
Periods:	dc.w	1695,1600,1510,1425,1345,1270,1198,1131,1068,1008,951,898
	dc.w	847,800,755,713,673,635,599,566,534,504,476,449
	dc.w	424,400,377,356,336,317,300,283,267,252,238,224
	dc.w	212,200,189,178,168,159,150,141,133,126,119,112
	dc.w	106
; The music: sixteen semiquavers to a bar.
Music:
	dc.b	60,64,67,72,76,67,72,76,60,64,67,72,76,67,72,76
	dc.b	60,62,69,74,77,69,74,77,60,62,69,74,77,69,74,77
	dc.b	59,62,67,74,77,67,74,77,59,62,67,74,77,67,74,77
	dc.b	60,64,67,72,76,67,72,76,60,64,67,72,76,67,72,76
	dc.b	60,64,69,76,81,69,76,81,60,64,69,76,81,69,76,81
	dc.b	60,62,66,69,74,66,69,74,60,62,66,69,74,66,69,74
	dc.b	59,62,67,74,79,67,74,79,59,62,67,74,79,67,74,79
	dc.b	59,60,64,67,72,64,67,72,59,60,64,67,72,64,67,72
	dc.b	57,60,64,67,72,64,67,72,57,60,64,67,72,64,67,72
	dc.b	50,57,62,66,72,62,66,72,50,57,62,66,72,62,66,72
	dc.b	55,59,62,67,71,62,67,71,55,59,62,67,71,62,67,71
	dc.b	55,58,64,67,73,64,67,73,55,58,64,67,73,64,67,73
	dc.b	53,57,62,69,74,62,69,74,53,57,62,69,74,62,69,74
	dc.b	53,56,62,65,71,62,65,71,53,56,62,65,71,62,65,71
	dc.b	52,55,60,67,72,60,67,72,52,55,60,67,72,60,67,72
	dc.b	52,53,57,60,65,57,60,65,52,53,57,60,65,57,60,65
	dc.b	50,53,57,60,65,57,60,65,50,53,57,60,65,57,60,65
	dc.b	43,50,55,59,65,55,59,65,43,50,55,59,65,55,59,65
	dc.b	48,52,55,60,64,55,60,64,48,52,55,60,64,55,60,64
	dc.b	48,55,58,60,64,58,60,64,48,55,58,60,64,58,60,64
	dc.b	41,53,57,60,64,57,60,64,41,53,57,60,64,57,60,64
	dc.b	42,48,57,60,63,57,60,63,42,48,57,60,63,57,60,63
	dc.b	44,53,59,60,62,59,60,62,44,53,59,60,62,59,60,62
	dc.b	43,53,55,59,62,55,59,62,43,53,55,59,62,55,59,62
	dc.b	43,52,55,60,64,55,60,64,43,52,55,60,64,55,60,64
	dc.b	43,50,55,60,65,55,60,65,43,50,55,60,65,55,60,65
	dc.b	43,50,55,59,65,55,59,65,43,50,55,59,65,55,59,65
	dc.b	43,51,57,60,66,57,60,66,43,51,57,60,66,57,60,66
	dc.b	43,52,55,60,67,55,60,67,43,52,55,60,67,55,60,67
	dc.b	43,50,55,60,65,55,60,65,43,50,55,60,65,55,60,65
	dc.b	43,50,55,59,65,55,59,65,43,50,55,59,65,55,59,65
	dc.b	36,48,55,58,64,55,58,64,36,48,55,58,64,55,58,64
	dc.b	36,48,53,57,60,65,60,57,60,57,53,57,53,50,53,50
	dc.b	36,47,67,71,74,77,74,71,74,71,67,71,62,65,64,62
	dc.b	36,48,64,67,72,0,0,0,0,0,0,0,0,0,0,0
BARS	equ	35
	even

	section	pictures,data_c
List:	dc.w	DIWSTRT,$2c81,DIWSTOP,$2cc1,DDFSTRT,$38,DDFSTOP,$d0
	dc.w	BPLCON0,$3200,BPLCON1,0,BPLCON2,0,BPL1MOD,0,BPL2MOD,0
Planes:	dc.w	BPL1PT,0,BPL1PT+2,0,BPL1PT+4,0,BPL1PT+6,0,BPL1PT+8,0,BPL1PT+10,0
	dc.w	COLOR+2,$0fd6,COLOR+4,$05cf,COLOR+6,$0f69
	dc.w	COLOR+8,$0aac,COLOR+10,$0aac,COLOR+12,$0aac,COLOR+14,$0aac
Lines:	ds.b	53*8+4

	section	state,data
Slow:	dc.w	SPEED
Beat:	dc.w	0
Step:	dc.w	0
Bar:	dc.w	0
Volumes: dc.w	0,0,0,0

	section	screens,bss_c
String:	ds.b	32
PlaneA:	ds.b	40*256
PlaneB:	ds.b	40*256
Text:	ds.b	40*256

	include	"system.i"
	section	tables,data
	include	"sine.i"
	end
