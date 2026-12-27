; Hello: about the least that does something. A ball you can push about with
; the stick, letters from the system's font, and a tune. A makes a noise.
;
; It's a good one to change: open the debugger with Command-D to watch it.

        title "HELLO"
        include "lib/start.i"
        include "lib/notes.i"

BALL    equ 256                 ; where its pictures are, among the tiles

        section memory
BallX:  ds 2                    ; in 16ths of a dot
BallY:  ds 2
GoX:    ds 2
GoY:    ds 2

        section program
Main:   ld xhl,Ball
        ld xde,TILES+BALL*16
        ld bc,(BallEnd-Ball)/2
        call Copy
        ld xhl,Tartan           ; a tile for behind everything
        ld xde,TILES+16
        ld bc,8
        call Copy

        ld xhl,PLANE2
        ld bc,32*32
.floor: ldw (xhl+),1
        djnz bc,.floor
        ld xhl,Inks
        ld xde,SPRITEINKS+8
        ld bc,4
        call Copy
        ld xde,INKS1
        ld bc,4
        call Copy
        ld xde,INKS2
        ld bc,4
        call Copy

        ld xhl,Welcome
        ld xde,PLANE1+2*WIDE
        ld bc,0
        call Print
        ld xde,PLANE1+16*WIDE
        call Print

        ldw (BallX),72*16
        ldw (BallY),60*16
        ldw (GoX),20
        ldw (GoY),0
        ld (Say),$81            ; the tune

Loop:   call Next
        bit FIRE,a
        jr z,.quiet
        ld (Say),1
        ldw (GoY),-60           ; a hop
.quiet: ld a,(Held)
        bit LEFT,a
        jr z,.right
        decw 3,(GoX)
.right: bit RIGHT,a
        jr z,.up
        incw 3,(GoX)
.up:    bit UP,a
        jr z,.down
        decw 5,(GoY)
.down:  bit DOWN,a
        jr z,.fall
        incw 3,(GoY)
.fall:  incw 2,(GoY)

        ; Along, and back from the edges.
        ld wa,(BallX)
        add wa,(GoX)
        cp wa,0
        jr lt,.side
        cp wa,144*16
        jr gt,.side
        ld (BallX),wa
        jr .drop
.side:  ld wa,(GoX)
        neg wa
        ld (GoX),wa
.drop:  ld wa,(BallY)
        add wa,(GoY)
        cp wa,0
        jr lt,.top
        cp wa,136*16
        jr gt,.floor2
        ld (BallY),wa
        jr .show
.top:   ldw (GoY),0
        jr .show
.floor2: ld wa,(GoY)            ; it loses a little each time
        ld bc,wa
        sra 3,bc
        sub wa,bc
        neg wa
        ld (GoY),wa

; Four sprites: the first is put where it goes, and the rest hang from it.
.show:  ld xix,Sheet
        ld wa,(BallX)
        sra 4,wa
        ld (xix+2),a
        ld wa,(BallX)           ; it turns as it goes
        srl 6,wa
        and wa,3*4
        add wa,BALL|$1800
        ld (xix),wa
        ld wa,(BallY)
        sra 4,wa
        ld (xix+3),a
        ld wa,(xix)
        inc 1,wa
        or wa,$0600
        ld (xix+4),wa
        ldw (xix+6),$0800
        inc 1,wa
        ld (xix+8),wa
        ldw (xix+10),$F808
        inc 1,wa
        ld (xix+12),wa
        ldw (xix+14),$0800
        ld xwa,$01010101
        ld (Sets),xwa
        jrl Loop

; Every frame, while nothing's being drawn.
Blank:  ld wa,(Frame)           ; the floor slides by, a dot every other frame
        srl 1,wa
        ld (SCROLL2),a
        ld (SCROLL2+1),a
        ret

Welcome: dc.b "HELLO FROM A POCKET",0
        dc.b " PUSH THE BALL OVER",0
        even
Inks:   rgb 0,$FFEE88,$EE5533,$882244    ; the ball's: the first of each is see-through
        rgb 0,$FFFFFF,0,$FFFFFF
        rgb 0,$2A5C78,$22506C,$1C4660

        even
Tartan: gfx "11112222"
        gfx "11112222"
        gfx "11112222"
        gfx "11112222"
        gfx "22223333"
        gfx "22223333"
        gfx "22223333"
        gfx "22223333"

; Sixteen across and sixteen down, four times: it's rolling.
Ball:
        sprite 16
        gfx "......3333............3333............3333............3333......"
        gfx "....31112223........31111113........32221113........32222223...."
        gfx "..331111222233....332211112233....332222111133....331122221133.."
        gfx "..311111222213....322211112223....322222111123....311122221113.."
        gfx ".32211112221113..32222211222223..31122221112223..31111122111113."
        gfx ".22221112211111..12222211222221..11112221122222..21111122111112."
        gfx "3222221111111113311122211222111331111121122222233222111111112223"
        gfx "3222221111111113311111111111111331111111112222233222221111222223"
        gfx "3111111111222223311111111111111332222211111111133222221111222223"
        gfx "3111111111222233311122211222111332222221121111133222111111112233"
        gfx ".11111221112233..12222211222231..22222112221111..21111122111113."
        gfx ".31112221111333..32222211222333..32221112222113..31111122111113."
        gfx "..312222111113....322211112333....321111222333....311122221113.."
        gfx "..332222111133....332211113333....331111223333....331122221133.."
        gfx "....32221113........31111113........31112333........32222333...."
        gfx "......3333............3333............3333............3333......"
BallEnd:

Driver: z80
        include "lib/player.z"

Tunes:  dw Stroll
Effects: dw Boing
Boing:  db 1,2
        dw 300
        db 1,2
        dw 260
        db 1,3
        dw 225
        db 1,4
        dw 195
        db 1,5
        dw 170
        db 1,7
        dw 150
        db 1,9
        dw 130
        db 1,12
        dw 115
        db 0

; Seven frames to a step, and four steps to a beat.
Stroll: db 7
        dw .tune,.under,.low,.drums
.tune:  db LEAD
        db LEN+2,G4,B4,LEN+4,D5,LEN+2,B4,G4,LEN+4,E4
        db LEN+2,A4,C5,LEN+4,E5,LEN+2,D5,C5,LEN+4,B4
        db LEN+2,G4,B4,LEN+4,D5,LEN+2,G5,FS5,LEN+4,E5
        db LEN+2,D5,C5,B4,A4,LEN+6,G4,LEN+2,__
        db AGAIN
        dw .tune
.under: db PLUCK,LEN+2
        db __,D4,B3,D4,__,E4,B3,E4
        db __,E4,C4,E4,__,D4,B3,D4
        db __,D4,B3,D4,__,E4,C4,E4
        db __,FS4,C4,FS4,__,D4,B3,D4
        db AGAIN
        dw .under
.low:   db BASS,LEN+4
        db G2,D3,E3,B2,A2,E3,G2,D3
        db G2,D3,C3,G2,D3,A2,G2,D3
        db AGAIN
        dw .low
.drums: db LEN+2,THUD,TICK,SNAP,TICK,THUD,LEN+1,TICK,TICK,LEN+2,SNAP,TICK
        db AGAIN
        dw .drums
        endz80
        even
DriverEnd:
