; Lines: a window on Workbench, with lines dancing in it.
;
; This one asks the system for everything: it can be dragged, sized and put
; behind others, and the rest carries on. Close it to stop.

OpenLibrary	equ	-552		; exec
CloseLibrary	equ	-414
GetMsg		equ	-372
ReplyMsg	equ	-378
OpenWindow	equ	-204		; intuition
CloseWindow	equ	-72
Move		equ	-240		; graphics
Draw		equ	-246
WaitTOF		equ	-270
RectFill	equ	-306
SetAPen		equ	-342

TRAIL	equ	24			; how many lines there are at once

	section	main,code
Start:	move.l	4.w,a6
	lea	GfxName(pc),a1
	moveq	#33,d0
	jsr	OpenLibrary(a6)
	move.l	d0,Gfx
	beq	.done
	lea	IntName(pc),a1
	moveq	#33,d0
	jsr	OpenLibrary(a6)
	move.l	d0,Intuition
	beq	.nowindow
	move.l	d0,a6
	lea	NewWindow,a0
	jsr	OpenWindow(a6)
	move.l	d0,Window
	beq	.failed
	move.l	d0,a4

.loop:	move.l	Gfx,a6
	jsr	WaitTOF(a6)
	bsr	Size
	bsr	Step
; The oldest line's drawn over in the background's colour, and a new one
; takes its place.
	move.w	Oldest,d6
	mulu	#8,d6
	lea	Trail,a3
	add.l	d6,a3
	moveq	#0,d0
	bsr	Line
	movem.w	Ends,d0-d3
	movem.w	d0-d3,(a3)
	move.w	Oldest,d0
	lsr.w	#3,d0
	addq.w	#1,d0
	bsr	Line
	addq.w	#1,Oldest
	cmp.w	#TRAIL,Oldest
	bne	.mail
	clr.w	Oldest

.mail:	move.l	4.w,a6			; what's happened to the window?
	move.l	86(a4),a0
	jsr	GetMsg(a6)
	tst.l	d0
	beq	.loop
	move.l	d0,a1
	move.l	20(a1),d5
	jsr	ReplyMsg(a6)
	btst	#1,d5			; it's another size: start again
	beq	.close
	bsr	Size
	bsr	Clean
.close:	btst	#9,d5			; it's been closed
	beq	.mail

	move.l	Intuition,a6
	move.l	a4,a0
	jsr	CloseWindow(a6)
.failed: move.l	4.w,a6
	move.l	Intuition,a1
	jsr	CloseLibrary(a6)
.nowindow: move.l 4.w,a6
	move.l	Gfx,a1
	jsr	CloseLibrary(a6)
.done:	moveq	#0,d0
	rts

; The room inside the borders.
Size:	moveq	#0,d0
	move.b	54(a4),d0		; left and top
	move.w	d0,Left
	move.b	55(a4),d0
	move.w	d0,Top
	move.w	8(a4),d1
	moveq	#0,d0
	move.b	56(a4),d0
	sub.w	d0,d1
	subq.w	#1,d1
	move.w	d1,Right
	move.w	10(a4),d1
	moveq	#0,d0
	move.b	57(a4),d0
	sub.w	d0,d1
	subq.w	#1,d1
	move.w	d1,Bottom
	rts

; Wipes the window, and forgets the lines that were in it.
Clean:	move.l	Gfx,a6
	move.l	50(a4),a1
	moveq	#0,d0
	jsr	SetAPen(a6)
	move.l	50(a4),a1
	movem.w	Left,d0-d3
	jsr	RectFill(a6)
	lea	Trail,a0
	movem.w	Left,d0-d1
	move.w	#TRAIL*2-1,d7
.t:	move.w	d0,(a0)+
	move.w	d1,(a0)+
	dbra	d7,.t
	rts

; Moves both ends, turning them back at the edges.
Step:	lea	Ends,a0
	lea	Speeds,a1
	lea	Left,a2
	moveq	#3,d7
.end:	move.w	(a0),d0
	add.w	(a1),d0
	cmp.w	(a2),d0
	bge	.a
	move.w	(a2),d0
	tst.w	(a1)
	bpl	.a
	neg.w	(a1)
.a:	cmp.w	4(a2),d0
	ble	.b
	move.w	4(a2),d0
	tst.w	(a1)
	bmi	.b
	neg.w	(a1)
.b:	move.w	d0,(a0)+
	addq.l	#2,a1
	addq.l	#2,a2			; across, then down, then across
	cmp.l	#Left+4,a2
	bne	.c
	lea	Left,a2
.c:	dbra	d7,.end
	rts

; Draws the line at a3 in colour d0.
Line:	move.l	50(a4),a1		; the window's RastPort
	jsr	SetAPen(a6)
	move.l	50(a4),a1
	movem.w	(a3),d0-d1
	jsr	Move(a6)
	move.l	50(a4),a1
	movem.w	4(a3),d0-d1
	jmp	Draw(a6)

GfxName: dc.b	"graphics.library",0
IntName: dc.b	"intuition.library",0
Title:	dc.b	"Lines",0
	even

	section	variables,data
NewWindow: dc.w	60,40,320,140
	dc.b	-1,-1
	dc.l	$202			; tell us about closing, and new sizes
	dc.l	$100f			; sizing, dragging, depth and close gadgets, and be active
	dc.l	0,0,Title,0,0
	dc.w	100,60,-1,-1,1
Ends:	dc.w	80,60,250,120
Speeds:	dc.w	3,2,-4,3
Oldest:	dc.w	0
Left:	dc.w	0
Top:	dc.w	0
Right:	dc.w	0
Bottom:	dc.w	0

	section	spare,bss
Gfx:	ds.l	1
Intuition: ds.l	1
Window:	ds.l	1
Trail:	ds.w	TRAIL*4
	end
