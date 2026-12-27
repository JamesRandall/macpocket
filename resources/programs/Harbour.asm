; Harbour: a colour behind every line, and water that moves, without the
; processor lifting a finger while the picture's shown. Two of its micro DMAs
; do all of that: at each line one hands the picture a new background colour,
; and the other where both planes are.
;
; Left and right look along the front, up and down hoist and drop the boats'
; pace, and A brings on the next time of day.

        title "HARBOUR"
        include "lib/start.i"
        include "lib/notes.i"

FIRST   equ 128                 ; where the pictures are, among the tiles
BOATS   equ 384
SEA     equ 88                  ; the line it begins at
COLOURS equ 152+128             ; to be faded: a line's each, and those of the planes

        section memory
Tint:   ds 152*2                ; what's behind each line
Inks:   ds 128*2                ; and the planes' colours, as they are now
Lines1: ds 153*4                ; where the planes are on each line: this frame's,
Lines2: ds 153*4                ; and the next's
Look:   ds 2                    ; how far along we're looking, in 16ths of a dot
Drift:  ds 2                    ; how quickly that's changing
Target: ds 4                    ; the colours it's all on its way to
Hour:   ds 1
Pace:   ds 1
Fresh:  ds 1                    ; the next lines are ready

        section program
Main:   ld xhl,Pictures
        ld xde,TILES+FIRST*16
        ld bc,(PicturesEnd-Pictures)/2
        call Copy
        ld xhl,Boat
        ld xde,TILES+BOATS*16
        ld bc,(BoatEnd-Boat)/2
        call Copy
        ld xhl,BoatInks
        ld xde,SPRITEINKS
        ld bc,32
        call Copy

        ; The view, and the same upside down below it, eight sets of colours further on.
        ld xhl,Town
        ld xde,PLANE1
        calr Mirror
        ld xhl,Sky
        ld xde,PLANE2
        calr Mirror

        ld xhl,Dusk
        ld (Target),xhl
        ld xde,Tint
        ld bc,COLOURS
        call Copy
        ld (Pace),3
        ldw (Drift),4
        ld (Say),$81

        ; Each line: timer 0 counts one, and timer 1 counts timer 0.
        calr Ripple
        ld (Fresh),1
        ld (MODE01),0
        ld (WAIT0),1
        ld (WAIT0+1),1
        ld (LEVEL01),0
        ld a,10                 ; four bytes a time, going up in memory; and one less is two
        dec 1,a
        ldc dmam0,a
        inc 1,a
        ldc dmam1,a
        ld xwa,BACKINK
        ldc dmad0,xwa
        ld xwa,SCROLL1
        ldc dmad1,xwa

Loop:   call Next
        bit FIRE,a
        jr z,.look
        ld c,(Hour)             ; the next time of day
        inc 1,c
        cp c,3
        jr c,.set
        ld c,0
.set:   ld (Hour),c
        ld b,0
        sll 2,bc
        ld xix,Hours
        ld xhl,(xix+bc)
        ld (Target),xhl
        ld (Say),1

.look:  ld a,(Held)
        ld bc,(Drift)
        bit LEFT,a
        jr z,.right
        dec 1,bc
.right: bit RIGHT,a
        jr z,.up
        inc 1,bc
.up:    cp bc,-40
        jr lt,.fast
        cp bc,40
        jr gt,.fast
        ld (Drift),bc
.fast:  ld a,(Pressed)
        ld wa,(Look)
        add wa,(Drift)
        ld (Look),wa
        calr Sailing
        calr Ripple
        ld (Fresh),1

        ; A little nearer the time of day it's going to be: a quarter of the colours each frame.
        ld a,(Frame)
        and a,3
        ld w,0
        mul wa,COLOURS/4*2
        ld xix,Tint
        add ix,wa
        ld xiy,(Target)
        extz xwa
        add xiy,xwa
        ld iz,COLOURS/4
.fade:  ld de,(xiy+)
        ld wa,(xix)
        cp wa,de
        jr z,.there
        calr Nearer
        ld (xix),wa
.there: inc 2,xix
        djnz iz,.fade
        jrl Loop

Hours:  dc.l Dusk,Night,Morning

; Each of WA's three colours a step towards DE's.
Nearer: ld hl,$00F
        ld bc,$001
        calr .one
        ld hl,$0F0
        ld bc,$010
        calr .one
        ld hl,$F00
        ld bc,$100
.one:   push de
        and de,hl
        push wa
        and wa,hl
        cp wa,de
        pop wa
        pop de
        ret z
        jr c,.more
        sub wa,bc
        ret
.more:  add wa,bc
        ret

; Eleven rows from XHL, and then the same from the bottom up. (32 rows of 32; the last eight aren't seen.)
Mirror: ld xix,xde
        add xix,21*WIDE
        ld b,11
.row:   ld c,32
.tile:  ld wa,(xhl+)
        ld (xde+),wa
        xor wa,$4000
        add wa,$1000
        ld (xix+),wa
        djnz c,.tile
        sub xix,2*WIDE
        djnz b,.row
        ret

; Where the planes are, line by line: still down to the sea, and then swaying, more the nearer it is. What's set as a
; line ends is for the next, so they're one ahead.
Ripple: ld xix,Lines2
        ld wa,(Look)
        sra 4,wa
        ld l,a                  ; the town
        sra 1,wa
        ld h,a                  ; and the sky, at half the pace
        ld b,SEA
        ld a,l
        ld c,h
        ld w,0
        ld d,0
.still: ld (xix+),a
        ld (xix+),w
        ld (xix+),c
        ld (xix+),d
        djnz b,.still
        ld iz,0
        ld iy,(Frame)
        extz xiy
.sea:   ld wa,iz                ; how far round the wave this line is: they're closer together further out
        add wa,wa
        add wa,wa
        ld de,(Frame)
        sll 1,de
        add wa,de
        and wa,63
        ld xde,Wave
        ld c,(xde+wa)
        ld de,iz                ; and how much it matters
        srl 3,de
        add e,3
        ld a,c
        exts wa
        muls wa,e
        sra 6,wa
        ld c,a
        add a,l
        ld (xix+),a
        ld (xix+),0
        ld a,c
        add a,h
        ld (xix+),a
        ld (xix+),0
        inc 1,iz
        cp iz,152-SEA+1
        jr c,.sea
        ret

; Three boats, and how each looks in the water. A boat's two sprites across and three down.
Sailing: ld xix,Sheet
        ld xiy,Fleet
        ld iz,0
.boat:  ld wa,(Frame)           ; how far it's gone
        ld c,(xiy)
        ld b,0
        mul xwa,bc
        srl 4,xwa
        add wa,(xiy+2)
        ld bc,(Look)
        sra 4,bc
        sub wa,bc
        and wa,255
        cp wa,176               ; from off one side to off the other
        jr c,.near
        sub wa,256
        cp wa,-16
        jr ge,.near
        ld wa,200               ; (out of sight)
.near:  ld d,a
        ld wa,(Frame)           ; up and down with the water
        srl 1,wa
        add a,(xiy+4)
        and wa,63
        ld xhl,Wave
        ld a,(xhl+wa)
        sra 5,a
        add a,(xiy+1)
        ld e,a
        ld b,(xiy+5)            ; its colours
        ld xhl,Hull
        ld qiz,6
.part:  ld wa,(xhl+)            ; the picture, and how it's drawn
        ld (xix),wa
        ld a,(xhl+)
        add a,d
        ld (xix+2),a
        ld a,(xhl+)
        add a,e
        ld (xix+3),a
        ld wa,(xix)             ; and again below, upside down
        xor wa,$4000
        ld (xix+24),wa
        ld a,(xix+2)
        ld (xix+26),a
        ld a,e
        add a,e
        add a,40
        sub a,(xix+3)
        ld (xix+27),a
        inc 4,xix
        djnz qiz,.part
        add xix,24
        ld xhl,Sets
        ld wa,iz
        ld c,12
        mul wa,c
        extz xwa
        add xhl,xwa
        ld c,6
.sets:  ld (xhl+6),b
        ld (xhl),b
        set 2,(xhl+6)
        inc 1,xhl
        djnz c,.sets
        inc 6,xiy
        inc 1,iz
        cp iz,3
        jrl c,.boat
        ret
; How quickly, how far down, where from, when it bobs, and its colours.
Fleet:  dc.b 3,66
        dc.w 60
        dc.b 0,0
        dc.b 5,82
        dc.w 190
        dc.b 20,1
        dc.b 8,104
        dc.w 120
        dc.b 40,2
; Six parts: the picture and how it's drawn, and how far across and down.
Hull:   dc.w BOATS|$1800
        dc.b 0,0
        dc.w BOATS+3|$1800
        dc.b 8,0
        dc.w BOATS+1|$1800
        dc.b 0,8
        dc.w BOATS+4|$1800
        dc.b 8,8
        dc.w BOATS+2|$1800
        dc.b 0,16
        dc.w BOATS+5|$1800
        dc.b 8,16

; Every frame, while nothing's being drawn: the colours, and the two DMAs from the top again.
Blank:  ld (CLOCKS),$80
        ld xhl,Inks
        ld xde,INKS1
        ld bc,128
        ldirw (xde+),(xhl+)
        cp (Fresh),0
        jr z,.go
        ld (Fresh),0
        ld xhl,Lines2
        ld xde,Lines1
        ld bc,153*2
        ldirw (xde+),(xhl+)
.go:    ld wa,(Tint)
        ld (BACKINK),wa
        ld xwa,(Lines1)
        ld (SCROLL1),xwa
        ld xwa,Tint+2
        ldc dmas0,xwa
        ld xwa,Lines1+4
        ldc dmas1,xwa
        ld wa,151
        ldc dmac0,wa
        ldc dmac1,wa
        ld (DMA0),$10           ; timers 0 and 1 set them off
        ld (DMA0+1),$11
        ld (CLOCKS),$83
        ret

Wave:   sine.b 64,127

BoatInks: rgb 0,$FFFFFF,$EE8844,$773322
        rgb 0,$FFEECC,$44AACC,$224466
        rgb 0,$FF7766,$EEEEDD,$554444
        rgb 0,0,0,0
        rgb 0,$AA8899,$995566,$442244    ; and in the water
        rgb 0,$AA8888,$447788,$223355
        rgb 0,$AA5566,$998888,$443344
        rgb 0,0,0,0

Boat:   sprite 24
        gfx ".......3........"
        gfx ".......31......."
        gfx "......131......."
        gfx "......1311......"
        gfx ".....11311......"
        gfx ".....113111....."
        gfx "....1113111....."
        gfx "....11131111...."
        gfx "...111131111...."
        gfx "...1111311111..."
        gfx "..11111311111..."
        gfx "..111113111111.."
        gfx ".1111113111111.."
        gfx ".11111131111111."
        gfx ".......3........"
        gfx "2222222322222222"
        gfx "3222222222222223"
        gfx ".32222222222223."
        gfx "..333333333333.."
        gfx "................"
        gfx "................"
        gfx "................"
        gfx "................"
        gfx "................"
BoatEnd:

        include "lib/harbour.i"

Driver: z80
        include "lib/player.z"

Tunes:  dw Evening
Effects: dw Ship
Ship:   db 1,3
        dw 420
        db 1,2
        dw 420
        db 1,2
        dw 315
        db 1,3
        dw 315
        db 1,4
        dw 210
        db 1,5
        dw 210
        db 1,7
        dw 210
        db 1,9
        dw 210
        db 1,11
        dw 210
        db 1,13
        dw 210
        db 0

; A slow one, in threes.
Evening: db 9
        dw .tune,.over,.low,.drums
.tune:  db LEAD
        db PHRASE
        dw .first
        db LEN+6,E4,LEN+4,D4,LEN+2,B3,LEN+12,C4
        db PHRASE
        dw .first
        db LEN+4,E4,LEN+2,FS4,LEN+4,G4,LEN+2,B4,LEN+12,A4
        db PHRASE
        dw .second
        db LEN+6,E5,LEN+4,D5,LEN+2,B4,LEN+12,G4
        db PHRASE
        dw .second
        db LEN+4,C5,LEN+2,B4,LEN+4,A4,LEN+2,FS4,LEN+12,G4
        db AGAIN
        dw .tune
.first: db LEN+4,B3,LEN+2,D4,LEN+4,G4,LEN+2,A4,LEN+12,B4,LEN+4,A4,LEN+2,G4,LEN+4,E4,LEN+2,G4,LEN+12,D4
        db DONE
.second: db LEN+4,D5,LEN+2,B4,LEN+4,G4,LEN+2,B4,LEN+12,D5,LEN+4,E5,LEN+2,C5,LEN+4,G4,LEN+2,C5,LEN+12,E5
        db DONE
.over:  db BELL,LEN+2
        db PHRASE
        dw .chords
        db PHRASE
        dw .chords
        db AGAIN
        dw .over
.chords: db __,D5,B4,G5,D5,B4, __,D5,B4,G5,D5,B4, __,E5,C5,G5,E5,C5, __,D5,B4,G5,D5,B4
        db __,E5,B4,G5,E5,B4, __,E5,C5,A5,E5,C5
        db DONE
.low:   db BASS,LEN+6
        db PHRASE
        dw .walk
        db E3,B2,A2,E3
        db PHRASE
        dw .walk
        db E3,B2,D3,A2
        db AGAIN
        dw .low
.walk:  db G2,D3,G2,B2,C3,G2,B2,D3
        db DONE
.drums: db LEN+4,THUD,LEN+2,TICK,LEN+4,SWISH,LEN+2,TICK
        db AGAIN
        dw .drums
        endz80
        even
DriverEnd:
