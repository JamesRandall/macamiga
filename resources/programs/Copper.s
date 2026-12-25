; Copper: colour bars, a message on a wave, and a tune.
;
; The copper changes the background on every line. The blitter moves the
; message along, and then puts it on the screen in strips four dots wide,
; each at its own height. Paula plays four short waves, and the processor
; only turns their volumes down.
;
; Click the left button to stop.

	include	"hardware.i"

	section	main,code
Start:	bsr	Take
	bsr	Build

	move.l	#List,COP1LC(a5)
	move.w	d0,COPJMP1(a5)
	move.w	#$83c0,DMACON(a5)	; bitplanes, copper, blitter

Loop:	bsr	Frame
	bsr	Show
	bsr	Tune
	bsr	Bars
	bsr	Scroll
	bsr	Wave
	addq.w	#1,Time
	btst	#6,$bfe001
	bne	Loop
	bra	Give

; The copper's list: a wait and two colours for each of 256 lines.
Build:	lea	Lines,a0
	moveq	#$2c,d0			; the first line
	move.w	#255,d7
.line:	move.b	d0,(a0)+
	move.b	#$07,(a0)+
	move.w	#$fffe,(a0)+
	move.w	#COLOR,(a0)+
	clr.w	(a0)+
	move.w	#COLOR+2,(a0)+
	move.w	d7,d1			; the message is gold above, and blue below
	lsr.w	#4,d1
	move.w	d1,d2
	lsl.w	#8,d2
	move.w	d1,d3
	lsl.w	#4,d3
	or.w	d3,d2
	eor.w	#15,d1
	or.w	d1,d2
	or.w	#$0444,d2
	move.w	d2,(a0)+
	addq.w	#1,d0
	cmp.w	#$100,d0
	bne	.next
	move.l	#$ffdffffe,(a0)+	; past line 255, it counts from 0 again
.next:	dbra	d7,.line
	move.l	#$fffffffe,(a0)
	rts

; Shows the screen that's been drawn, and turns to the other.
Show:	movem.l	Screens,d0-d1
	exg	d0,d1
	movem.l	d0-d1,Screens
	lea	Planes+2,a0
	move.w	d1,4(a0)
	swap	d1
	move.w	d1,(a0)
	swap	d1			; the copper's been past there already in this
	move.l	d1,BPL1PT(a5)		; frame, but the picture hasn't begun
	rts

; Bars of colour, brighter in the middle, going up and down.
Bars:	lea	Colours,a0
	moveq	#127,d7
.clear:	clr.l	(a0)+
	dbra	d7,.clear
	lea	BarColours(pc),a2
	lea	Sine,a3
	move.w	Time,d6
	add.w	d6,d6
	moveq	#6,d7
.bar:	and.w	#255,d6
	move.w	d6,d0
	add.w	d0,d0
	move.w	(a3,d0.w),d0
	muls	#112,d0
	swap	d0
	add.w	d0,d0
	add.w	d0,d0
	add.w	#112,d0			; its top line, 0 to 224
	add.w	d0,d0
	lea	Colours,a0
	add.w	d0,a0
	move.w	(a2)+,d1		; how it brightens, line by line
	moveq	#0,d2
	moveq	#14,d5
.up:	add.w	d1,d2
	move.w	d2,(a0)+
	dbra	d5,.up
	moveq	#14,d5
.down:	move.w	d2,(a0)+
	sub.w	d1,d2
	dbra	d5,.down
	add.w	#14,d6
	dbra	d7,.bar
; And into the list.
	lea	Colours,a0
	lea	Lines+6,a1
	move.w	#211,d7
.a:	move.w	(a0)+,(a1)
	lea	12(a1),a1
	dbra	d7,.a
	addq.l	#4,a1
	moveq	#43,d7
.b:	move.w	(a0)+,(a1)
	lea	12(a1),a1
	dbra	d7,.b
	rts
BarColours: dc.w $100,$110,$010,$011,$001,$101,$111

; Moves the message two dots left, with a new letter every eighth time.
Scroll:	waitblit
	move.l	#$29f00002,BLTCON0(a5)	; backwards, so the shift's to the left
	move.l	#-1,BLTAFWM(a5)
	move.l	#0,BLTAMOD(a5)
	move.l	#Strip+44*16-2,BLTAPT(a5)
	move.l	#Strip+44*16-2,BLTDPT(a5)
	move.w	#16*64+22,BLTSIZE(a5)
	subq.w	#1,Wait
	bpl	.done
	move.w	#7,Wait
	move.l	Next,a3
	moveq	#0,d0
	move.b	(a3)+,d0
	bne	.more
	lea	Message,a3
	move.b	(a3)+,d0
.more:	move.l	a3,Next
	lea	Letter,a1
	bsr	Glyph
	waitblit
	lea	Letter,a1
	lea	Strip+42,a0
	moveq	#7,d7
.row:	move.b	(a1)+,d0		; each dot twice across, and down
	moveq	#7,d6
.dot:	add.b	d0,d0
	scs	d2
	add.w	d1,d1
	add.w	d1,d1
	and.w	#3,d2
	or.w	d2,d1
	dbra	d6,.dot
	move.w	d1,(a0)
	move.w	d1,44(a0)
	lea	88(a0),a0
	dbra	d7,.row
.done:	rts

; Puts it on the screen in eighty strips.
Wave:	move.l	Screens,a0
	waitblit
	move.l	#$01000000,BLTCON0(a5)	; rub out what was there
	move.w	#0,BLTDMOD(a5)
	move.l	a0,BLTDPT(a5)
	move.w	#256*64+20,BLTSIZE(a5)
	lea	Strip,a1
	lea	Sine,a3
	move.w	Time,d6
	add.w	d6,d6
	add.w	Time,d6
	move.w	#$f000,d5
	moveq	#79,d7
	waitblit
	move.l	#$0dfc0000,BLTCON0(a5)	; what's there, and this too
	move.w	#38,BLTBMOD(a5)
	move.w	#42,BLTAMOD(a5)
	move.w	#38,BLTDMOD(a5)
.strip:	and.w	#255,d6
	move.w	d6,d0
	add.w	d0,d0
	move.w	(a3,d0.w),d0
	muls	#72,d0
	swap	d0
	add.w	d0,d0
	add.w	d0,d0
	add.w	#118,d0
	mulu	#40,d0
	lea	(a0,d0.w),a2
	waitblit
	move.w	d5,BLTAFWM(a5)
	move.l	a2,BLTBPT(a5)
	move.l	a1,BLTAPT(a5)
	move.l	a2,BLTDPT(a5)
	move.w	#16*64+1,BLTSIZE(a5)
	addq.w	#1,d6
	ror.w	#4,d5
	cmp.w	#$f000,d5
	bne	.same
	addq.l	#2,a0
	addq.l	#2,a1
.same:	dbra	d7,.strip
	rts

; The tune: a step every seventh frame, on four channels.
Tune:	lea	Voices,a2
	lea	AUD0(a5),a3
	moveq	#3,d7
.fade:	move.w	(a2),d0			; its volume dies away
	move.w	2(a2),d1
	sub.w	d1,d0
	bpl	.loud
	moveq	#0,d0
.loud:	move.w	d0,(a2)
	lsr.w	#4,d0
	move.w	d0,AUDVOL(a3)
	addq.l	#4,a2
	lea	16(a3),a3
	dbra	d7,.fade
	subq.w	#1,Beat
	bpl	.done
	move.w	#6,Beat
	move.w	Step,d6
	addq.w	#1,Step
	and.w	#127,d6
	move.w	d6,d0
	lsr.w	#4,d0
	and.w	#3,d0
	add.w	d0,d0
	lea	Roots(pc),a0
	move.w	(a0,d0.w),d5		; the bar's chord
	move.w	d6,d0			; the bass: up an octave on the off beats
	and.w	#7,d0
	lea	BassLine(pc),a0
	move.b	(a0,d0.w),d0
	bmi	.nobass
	ext.w	d0
	add.w	d5,d0
	moveq	#0,d1
	bsr	Play
.nobass: move.w	d6,d0			; the chord, a note at a time
	and.w	#3,d0
	lea	Chord(pc),a0
	move.w	d6,d1
	lsr.w	#4,d1
	and.w	#3,d1
	lsl.w	#2,d1
	add.w	d1,d0
	move.b	(a0,d0.w),d0
	ext.w	d0
	add.w	d5,d0
	moveq	#1,d1
	bsr	Play
	lea	Melody(pc),a0
	move.b	(a0,d6.w),d0
	bmi	.notune
	ext.w	d0
	moveq	#2,d1
	bsr	Play
.notune: move.w	d6,d0
	and.w	#3,d0
	bne	.done
	moveq	#24,d0			; and a drum
	btst	#2,d6
	beq	.drum
	moveq	#33,d0
.drum:	moveq	#3,d1
	bsr	Play
.done:	rts

; Plays note d0 on channel d1.
Play:	add.w	d0,d0
	lea	Periods(pc),a0
	move.w	(a0,d0.w),d0
	move.w	d1,d2
	lsl.w	#4,d2
	lea	AUD0(a5),a3
	add.w	d2,a3
	move.w	d0,AUDPER(a3)
	lea	Waves(pc),a0
	move.w	d1,d2
	mulu	#10,d2
	add.w	d2,a0
	move.l	(a0)+,(a3)
	move.w	(a0)+,AUDLEN(a3)
	lea	Voices,a1
	move.w	d1,d2
	lsl.w	#2,d2
	move.l	(a0),(a1,d2.w)
	move.w	(a0),d0
	lsr.w	#4,d0
	move.w	d0,AUDVOL(a3)
	move.w	#$8200,d0
	bset	d1,d0
	move.w	d0,DMACON(a5)
	rts

; Each channel's wave, its length in words, how loud it starts, and how soon it fades.
Waves:	dc.l	Buzz
	dc.w	32,1023,26
	dc.l	Square
	dc.w	16,420,38
	dc.l	Reed
	dc.w	16,800,10
	dc.l	Hiss
	dc.w	256,700,110
; Three octaves, from the C below middle C for a wave of 32.
Periods: dc.w	856,808,762,720,678,640,604,570,538,508,480,453
	dc.w	428,404,381,360,339,320,302,285,269,254,240,226
	dc.w	214,202,190,180,170,160,151,143,135,127,124,124
Roots:	dc.w	9,5,0,7			; A minor, F, C, G
BassLine: dc.b	0,-1,0,12,-1,0,12,-1
Chord:	dc.b	0,3,7,12, 0,4,7,12, 12,16,19,24, 0,4,7,12
Melody:	dc.b	28,-1,-1,26,-1,-1,24,-1,21,-1,-1,-1,24,-1,26,-1
	dc.b	24,-1,-1,21,-1,-1,17,-1,21,-1,-1,-1,-1,-1,-1,-1
	dc.b	19,-1,-1,24,-1,-1,28,-1,26,-1,24,-1,28,-1,-1,-1
	dc.b	26,-1,-1,23,-1,-1,19,-1,26,-1,-1,-1,-1,-1,28,29
	dc.b	28,-1,-1,26,-1,-1,28,-1,33,-1,-1,-1,28,-1,26,-1
	dc.b	24,-1,-1,29,-1,-1,28,-1,24,-1,-1,-1,21,-1,-1,-1
	dc.b	31,-1,-1,28,-1,-1,24,-1,28,-1,26,-1,24,-1,-1,-1
	dc.b	23,-1,-1,26,-1,-1,31,-1,26,-1,-1,-1,23,-1,19,-1

	section	pictures,data_c
List:	dc.w	DIWSTRT,$2c81,DIWSTOP,$2cc1,DDFSTRT,$38,DDFSTOP,$d0
	dc.w	BPLCON0,$1200,BPLCON1,0,BPLCON2,0,BPL1MOD,0,BPL2MOD,0
Planes:	dc.w	BPL1PT,0,BPL1PT+2,0
Lines:	ds.b	256*12+8

Buzz:	dc.b	0,20,40,60,80,100,120,110,100,90,80,75,70,65,60,55,50,45,40,35,30,25,20,18,16,14,12,10,8,6,4,2
	dc.b	0,-2,-4,-6,-8,-10,-12,-14,-16,-18,-20,-25,-30,-35,-40,-45,-50,-55,-60,-65,-70,-75,-80,-90,-100,-110,-120,-100,-80,-60,-40,-20
Square:	dcb.b	10,90
	dcb.b	22,-41
Reed:	dc.b	0,30,58,80,96,104,106,100,90,78,68,62,60,58,48,28,0,-28,-48,-58,-60,-62,-68,-78,-90,-100,-106,-104,-96,-80,-58,-30
Hiss:
seed	set	12345
	rept	512
seed	set	(seed*1103+7919)&$7fff
	dc.b	(seed>>6)&255
	endr

	section	words,data
Screens: dc.l	Screen1,Screen2
Next:	dc.l	Message
Message: dc.b	"   HELLO FROM MACAMIGA!   "
	dc.b	"THIS IS 68000 CODE, RUNNING ON THE BARE CHIPS: THE COPPER PAINTS THE BARS, THE BLITTER BENDS THESE WORDS, AND PAULA PLAYS THE TUNE.   "
	dc.b	"OPEN COPPER.S IN THE DEBUGGER TO STOP IT, STEP THROUGH IT, AND SEND IT BACKWARDS...   "
	dc.b	"CLICK THE LEFT BUTTON TO GO BACK TO THE SYSTEM.      ",0
	even

	section	spare,bss
Time:	ds.w	1
Wait:	ds.w	1
Beat:	ds.w	1
Step:	ds.w	1
Voices:	ds.w	8
Colours: ds.w	256+32

	section	screens,bss_c
Strip:	ds.b	44*16
Screen1: ds.b	40*256
Screen2: ds.b	40*256

	include	"system.i"
	section	tables,data
	include	"sine.i"
	end
