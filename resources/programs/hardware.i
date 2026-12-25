; The custom chips' registers, from a5.

VPOSR	equ	$004
JOY1DAT	equ	$00c
DMACONR	equ	$002
ADKCONR	equ	$010
INTENAR	equ	$01c
INTREQR	equ	$01e
BLTCON0	equ	$040
BLTCON1	equ	$042
BLTAFWM	equ	$044
BLTALWM	equ	$046
BLTCPT	equ	$048
BLTBPT	equ	$04c
BLTAPT	equ	$050
BLTDPT	equ	$054
BLTSIZE	equ	$058
BLTCMOD	equ	$060
BLTBMOD	equ	$062
BLTAMOD	equ	$064
BLTDMOD	equ	$066
COP1LC	equ	$080
COPJMP1	equ	$088
DIWSTRT	equ	$08e
DIWSTOP	equ	$090
DDFSTRT	equ	$092
DDFSTOP	equ	$094
DMACON	equ	$096
INTENA	equ	$09a
INTREQ	equ	$09c
ADKCON	equ	$09e
AUD0	equ	$0a0		; each channel: location, length, period, volume
AUDLEN	equ	4
AUDPER	equ	6
AUDVOL	equ	8
BPL1PT	equ	$0e0
BPLCON0	equ	$100
BPLCON1	equ	$102
BPLCON2	equ	$104
BPLCON3	equ	$106
BPL1MOD	equ	$108
BPL2MOD	equ	$10a
BPLCON4	equ	$10c
SPR0PT	equ	$120
COLOR	equ	$180
FMODE	equ	$1fc

; Waits until the blitter's done. (Twice, for the first Agnus's sake.)
waitblit macro
	tst.w	DMACONR(a5)
.wb\@:	btst	#6,DMACONR(a5)
	bne.s	.wb\@
	endm
