; Inchworm: a game for the grey console. Every leaf makes it longer, and it
; mustn't run into the stones, the hedge, or itself. A berry's worth more, but
; it doesn't last. After ten leaves there's another garden, and it's hungrier.
;
; Everything's in seven shades of grey. On a colour console it's played in
; whichever colours have been chosen for games like this.

        title "INCHWORM"
        grey
        include "lib/start.i"
        include "lib/notes.i"

FIRST   equ 128                 ; our tiles
SOIL    equ FIRST
HEDGE   equ FIRST+2
STONE   equ FIRST+3
LEAF    equ FIRST+4
BERRY   equ FIRST+5
BODY    equ FIRST+6
HEADUP  equ FIRST+7
HEADSIDE equ FIRST+8
TAIL    equ FIRST+9
NAME    equ 160
SECOND  equ $2000               ; the other set of shades
ACROSS  equ 20
DEEP    equ 18                  ; rows of garden, from the second

        section memory
Cells:  ds ACROSS*DEEP          ; what's where: 0 nothing, 1 to 4 a piece of worm and which way it went, and then
FULL    equ 5                   ; whatever can't be gone through,
AFOOD   equ 6                   ; and what can be eaten
ABERRY  equ 7
        even
HeadAt: ds 2                    ; places in that
TailAt: ds 2
BerryAt: ds 2
BerryFor: ds 2                  ; moves until it's gone
Growing: ds 2                   ; moves until its tail follows
Score:  ds 2
Best:   ds 2
Going:  ds 1                    ; 1 up, 2 down, 3 left, 4 right
Turn:   ds 1                    ; and next
Wait:   ds 1
Pace:   ds 1                    ; frames to a move
Leaves: ds 1                    ; until the next garden
Garden: ds 1
Begun:  ds 1

        section program
Main:   ld xhl,Pictures
        ld xde,TILES+FIRST*16
        ld bc,(PicturesEnd-Pictures)/2
        call Copy
        ld xhl,Name
        ld xde,TILES+NAME*16
        ld bc,(NameEnd-Name)/2
        call Copy
        ld xhl,Shades           ; the sprites' two sets, and each plane's
        ld xde,$8100
        ld b,24
.shade: ld a,(xhl+)
        ld (xde+),a
        djnz b,.shade
        ld xhl,PLANE2           ; soil, all over
        ld bc,32*32
.soil:  call Random
        ld w,0
        and a,7
        cp a,1
        jr ule,.stony
        ld a,0
.stony: add wa,SOIL
        ld (xhl+),wa
        djnz bc,.soil
        ldw (Best),0

Title:  calr Wipe
        ld xhl,NameMap
        ld xde,PLANE1+3*WIDE
        ld b,4
.row:   ld c,20
.tile:  ld wa,(xhl+)
        cp wa,0
        jr z,.none
        add wa,NAME-160
        ld (xde),wa
.none:  inc 2,xde
        djnz c,.tile
        add xde,WIDE-40
        djnz b,.row
        ld xhl,Asks
        ld xde,PLANE1+10*WIDE+6
        ld bc,0
        call Print
        ld xde,PLANE1+16*WIDE+8
        call Print
        ld wa,(Best)
        calr Tenfold
        ld (Say),$81
        ldw (HeadAt),0
.wait:  call Next
        push a
        call Random
        calr Parade
        pop a
        bit FIRE,a
        jr z,.wait
        call NoSprites

        ldw (Score),0
        ld (Garden),0
        ld (Pace),11
        ld (Say),$82

NewGarden: calr Wipe
        ld xhl,Cells
        ld bc,ACROSS*DEEP/2
.empty: ldw (xhl+),0
        djnz bc,.empty
        ld (Leaves),10
        ldw (BerryFor),0
        ldw (Growing),4
        ld (Going),4
        ld (Turn),4

        ; The hedge all round, and tonight's stones: twelve rows of sixteen from the picture of them.
        ld iz,0
.edge:  ld wa,iz
        ld c,ACROSS
        div wa,c                ; A down and W across
        cp a,0
        jr z,.hedge
        cp a,DEEP-1
        jr z,.hedge
        cp w,0
        jr z,.hedge
        cp w,ACROSS-1
        jr nz,.open
.hedge: ld wa,iz
        ld b,FULL
        ld de,HEDGE|SECOND
        calr Set
.open:  inc 1,iz
        cp iz,ACROSS*DEEP
        jr c,.edge
        ld a,(Garden)
        and a,3
        ld w,24
        mul wa,24
        extz xwa
        ld xix,Stones
        add xix,xwa
        ld iz,3*ACROSS+2        ; where the first is
        ld iy,12
.stones: ld hl,(xix+)
        ld qiz,16
.stone: sll 1,hl
        jr nc,.clear
        ld wa,iz
        ld b,FULL
        ld de,STONE
        calr Set
.clear: inc 1,iz
        djnz qiz,.stone
        add iz,ACROSS-16
        djnz iy,.stones

        ldw (HeadAt),1*ACROSS+4
        ldw (TailAt),1*ACROSS+3
        ld wa,1*ACROSS+3
        ld b,4
        ld de,TAIL|$8000
        calr Set
        ld wa,1*ACROSS+4
        ld b,4
        ld de,HEADSIDE|$8000
        calr Set
        calr Grow
        calr Scores
        ld (Begun),0            ; it waits to be told to go

Game:   call Next
        bit OPTION,a
        call nz,Pause
        ld a,(Held)             ; it can turn, but not right round
        ld b,(Going)
        bit UP,a
        jr z,.down
        cp b,2
        jr z,.down
        ld (Turn),1
.down:  bit DOWN,a
        jr z,.left
        cp b,1
        jr z,.left
        ld (Turn),2
.left:  bit LEFT,a
        jr z,.right
        cp b,4
        jr z,.right
        ld (Turn),3
.right: bit RIGHT,a
        jr z,.told
        cp b,3
        jr z,.told
        ld (Turn),4
.told:  and a,15
        jr z,.go
        ld (Begun),1
.go:    calr Wriggle
        cp (Begun),0
        jr z,Game
        dec 1,(Wait)
        jr z,.move
        ld a,(Wait)             ; (A held goes at twice the pace)
        cp a,(Pace)
        jr ugt,.move
        bit FIRE,(Held)
        jr z,Game
        ld b,(Pace)
        srl 1,b
        cp a,b
        jr nc,Game
.move:  ld a,(Pace)
        ld (Wait),a
        calr Move
        cp a,0
        jr z,Game
        cp a,1
        jrl z,NewGarden

        ; It's bumped into something. It gives a shudder.
        ld (Say),$83
        ld wa,(Score)
        cp wa,(Best)
        jr ule,.no
        ld (Best),wa
.no:    ld iy,40
.shake: push iy
        call Next
        pop iy
        ld wa,iy
        and a,2
        dec 1,a
        ld (SCROLL1),a
        djnz iy,.shake
        ld (SCROLL1),0
        ld xhl,Ended
        ld xde,PLANE1+9*WIDE+10
        ld bc,0
        call Print
        ld iy,300
.stay:  push iy
        call Next
        pop iy
        bit FIRE,a
        jrl nz,Title
        djnz iy,.stay
        jrl Title

; One place on. A is 0 if that's fine, 1 if it's time for another garden, and 2 if it's the end.
Move:   ld a,(Turn)
        ld (Going),a
        ld w,0
        ld bc,wa
        add bc,bc
        ld xix,Steps
        ld de,(xix+bc)
        ld hl,(HeadAt)
        ld xix,Cells
        ld (xix+hl),a           ; where it was remembers which way it went
        push hl
        add hl,de
        ld (HeadAt),hl
        ld c,(xix+hl)
        pop hl
        push c
        ld wa,hl                ; and is body now
        ld b,(Going)
        ld de,BODY
        calr Set
        pop c
        cp c,0
        jr z,.free
        cp c,AFOOD
        jr nc,.eat
        cp (Growing),0          ; (Its own tail's fine, if that's about to move)
        jr nz,.end
        ld wa,(HeadAt)
        cp wa,(TailAt)
        jr z,.free
.end:   ld a,2
        ret

.eat:   push c
        cp c,ABERRY
        jr z,.berry
        ld (Say),1
        incw 1,(Score)
        incw 3,(Growing)
        dec 1,(Leaves)
        calr Grow
        ld a,(Leaves)           ; a berry with the fourth and the eighth
        and a,3
        cp a,2
        call z,Fruit
        jr .more
.berry: ld (Say),2
        ldw (BerryFor),0
        ld a,(Garden)
        ld w,0
        add wa,5
        add (Score),wa
.more:  calr Scores
        pop c

.free:  cpw (Growing),0
        jr z,.follow
        decw 1,(Growing)
        jr .head
.follow: ld hl,(TailAt)         ; the end goes, and what's before it's the end
        ld xix,Cells
        ld c,(xix+hl)
        ld wa,hl
        ld b,0
        ld de,0
        push bc
        calr Set
        pop bc
        ld b,0
        add bc,bc
        ld xix,Steps
        add hl,(xix+bc)
        ld (TailAt),hl
.head:  ld b,(Going)
        ld c,b
        ld b,0
        add bc,bc
        ld xix,Heads
        ld de,(xix+bc)
        ld wa,(HeadAt)
        ld b,(Going)
        calr Set
        ld wa,(TailAt)
        ld xix,Cells
        ld c,(xix+wa)
        ld b,0
        add bc,bc
        ld xix,Tails
        ld de,(xix+bc)
        calr Show

        cpw (BerryFor),0        ; berries don't last
        jr z,.leaves
        decw 1,(BerryFor)
        jr nz,.leaves
        ld wa,(BerryAt)
        ld b,0
        ld de,0
        calr Set
.leaves: ld a,0
        cp (Leaves),0
        ret nz
        ld (Say),3
        inc 1,(Garden)
        ld a,(Pace)
        cp a,4
        jr ule,.quick
        dec 1,a
        ld (Pace),a
.quick: ld iy,60
.pause: push iy
        call Next
        pop iy
        djnz iy,.pause
        ld a,1
        ret

; Puts B in place WA, and shows it as DE.
Set:    push xix
        ld xix,Cells
        ld (xix+wa),b
        pop xix
Show:   push xix
        push xwa
        push bc
        ld c,ACROSS
        div wa,c
        ld c,w
        ld b,0
        ld w,0
        inc 1,a
        sll 5,wa
        add wa,bc
        add wa,wa
        extz xwa
        add xwa,PLANE1
        ld (xwa),de
        pop bc
        pop xwa
        pop xix
        ret

; Somewhere with nothing in it, in WA.
Empty:  call Random
        and wa,511
        cp wa,ACROSS*DEEP
        jr nc,Empty
        ld xix,Cells
        cp (xix+wa),0
        jr nz,Empty
        ret
; A leaf, and a berry.
Grow:   cp (Leaves),0
        ret z
        calr Empty
        ld b,AFOOD
        ld de,LEAF
        jr Set
Fruit:  calr Empty
        ld (BerryAt),wa
        ldw (BerryFor),45
        ld b,ABERRY
        ld de,BERRY|SECOND
        jr Set

; Its middle rises and falls as it goes: every other piece is drawn a different way up, and they take turns.
Wriggle: ld wa,(Frame)
        and a,7
        ret nz
        ld wa,(HeadAt)
        cp wa,0
        ret z
        ld xix,PLANE1+WIDE
        ld b,DEEP
.row:   ld c,ACROSS
.tile:  ld wa,(xix)
        ld de,wa
        and de,$1FF
        cp de,BODY
        jr nz,.no
        xor wa,$4000
        ld (xix),wa
.no:    inc 2,xix
        djnz c,.tile
        add xix,WIDE-ACROSS*2
        djnz b,.row
        ret

; On the first page a worm goes by, in sprites.
Parade: ld xix,Sheet
        ld iz,0
.piece: ld wa,(Frame)
        srl 1,wa
        ld bc,iz
        sll 3,bc
        sub wa,bc
        ld (xix+2),a
        ld wa,(Frame)           ; a hump that goes along it
        sll 1,wa
        ld bc,iz
        sll 5,bc
        add wa,bc
        ld bc,iz
        and wa,255
        ld xiy,Hump
        ld a,(xiy+wa)
        exts wa
        sra 5,wa
        add a,108
        ld (xix+3),a
        ld wa,BODY|$1800
        cp iz,0
        jr nz,.last
        ld wa,HEADSIDE|$9800
.last:  cp iz,9
        jr nz,.put
        ld wa,TAIL|$9800
.put:   ld (xix),wa
        inc 4,xix
        inc 1,iz
        cp iz,10
        jr c,.piece
        ret
Hump:   sine.b 256,110

; Nothing on the front plane.
Wipe:   ld xhl,PLANE1
        ld bc,20*32
.next:  ldw (xhl+),0
        djnz bc,.next
        ret

Scores: ld wa,(Score)
        ld xde,PLANE1
        ld bc,0
        calr Tenfold
        ld xhl,Gardens
        ld xde,PLANE1+20
        call Print
        ld a,(Garden)
        ld w,0
        inc 1,a
        ld c,10
        div wa,c
        ld c,w
        ld w,0
        add a,'0'
        ld (xde+),wa
        ld a,c
        add a,'0'
        ld (xde+),wa
        ret
Tenfold: call Number
        ldw (xde+),'0'
        ret

Pause:  push a
        ld (Begun),0
        pop a
        ret

Blank:  ret

Steps:  dc.w 0,-ACROSS,ACROSS,-1,1
Heads:  dc.w 0,HEADUP,HEADUP|$4000,HEADSIDE,HEADSIDE|$8000
Tails:  dc.w TAIL,TAIL|SECOND,TAIL|SECOND|$4000,TAIL,TAIL|$8000,TAIL,TAIL,TAIL

Shades: dc.b 0,2,5,7, 0,3,4,6       ; the sprites
        dc.b 0,2,5,7, 0,3,5,6       ; the front
        dc.b 0,0,1,2, 0,0,1,2       ; and the soil

; Four gardens: a bit's a stone.
Stones: dc.w $0000,$0000,$0000,$0000,$0000,$0000,$0000,$0000,$0000,$0000,$0000,$0000
        dc.w $0000,$0000,$0000,$1FF8,$0000,$0000,$0000,$0000,$1FF8,$0000,$0000,$0000
        dc.w $0000,$3C3C,$2004,$2004,$2004,$0000,$0000,$2004,$2004,$2004,$3C3C,$0000
        dc.w $0000,$0810,$0810,$0810,$0810,$F81F,$0000,$0810,$0810,$0810,$0810,$0000

Asks:   dc.b "PRESS A TO GO",0
        dc.b "BEST ",0
Gardens: dc.b "GARDEN ",0
Ended:  dc.b "OH, BUMP!",0
        even

; Soil twice, hedge, stone, leaf, berry; a piece of worm, its head two ways, and its tail.
Pictures:
        gfx ".................32.132...3333.......33.....33....3333....3..3....33333........."
        gfx "..........2.....3221.221.322113....3323....3.....311123..333333.33331123....3333"
        gfx ".........23.....2132321.32111123..32123...3333..3111222331322313.3131222..331112"
        gfx "...1.............122321332111223.321213..321113.3112222333311333.333122233111122"
        gfx ".............2..321.222132112223.312123..311223.3122222331111223.3331222.3222222"
        gfx "................2212.32132222233.32223...312223.3222223332112223.3131222..332222"
        gfx ".................2213212.333333..3333.....3333...322233.3222223333332223....3333"
        gfx "................1.321.21........3.................3333...333333...33333........."
PicturesEnd:

        include "lib/inchworm.i"

Driver: z80
        include "lib/player.z"

Tunes:  dw Ambling,Hungry,Bumped
Effects: dw Munch,Sweet,Gate
Munch:  db 2,4,$E4, 2,7,$E4, 2,12,$E4, 2,5,$E5, 2,8,$E5, 2,12,$E5, 0
Sweet:  db 1,3
        dw 122
        db 1,3
        dw 97
        db 1,3
        dw 82
        db 1,3
        dw 61
        db 1,5
        dw 61
        db 1,8
        dw 61
        db 1,11
        dw 61
        db 0
Gate:   db 1,3
        dw 163
        db 1,4
        dw 163
        db 1,3
        dw 130
        db 1,4
        dw 130
        db 1,3
        dw 109
        db 1,4
        dw 109
        db 1,3
        dw 82
        db 1,4
        dw 82
        db 1,5
        dw 82
        db 1,7
        dw 82
        db 1,9
        dw 82
        db 1,12
        dw 82
        db 0

Ambling: db 7
        dw .tune,.under,.low,.drums
.tune:  db PLUCK
        db LEN+3,C5,LEN+1,G4,LEN+2,E4,G4,LEN+3,A4,LEN+1,C5,LEN+4,G4
        db LEN+3,F4,LEN+1,A4,LEN+2,G4,E4,LEN+4,D4,LEN+4,__
        db LEN+3,C5,LEN+1,G4,LEN+2,E4,G4,LEN+3,A4,LEN+1,B4,LEN+4,C5
        db LEN+3,D5,LEN+1,C5,LEN+2,B4,G4,LEN+4,C5,LEN+4,__
        db AGAIN
        dw .tune
.under: db PAD,LEN+8,E4,C4,A3,B3,E4,C4,F4,E4
        db AGAIN
        dw .under
.low:   db BASS,LEN+4,C3,G2,F3,C3,F3,C3,G2,D3,C3,G2,F3,C3,G2,D3,C3,G2
        db AGAIN
        dw .low
.drums: db LEN+4,THUD,LEN+2,TICK,TICK
        db AGAIN
        dw .drums

Hungry: db 6
        dw .tune,.under,.low,.drums
.tune:  db PLUCK
        db PHRASE
        dw .one
        db LEN+2,A4,B4,LEN+4,C5,LEN+2,B4,A4,LEN+4,G4
        db PHRASE
        dw .one
        db LEN+2,A4,B4,C5,D5,LEN+4,B4,G4
        db LEN+2,F4,A4,C5,A4,LEN+4,F5,E5,LEN+2,E4,G4,C5,G4,LEN+4,E5,D5
        db LEN+2,D4,FS4,A4,FS4,LEN+4,D5,C5,LEN+2,B4,A4,G4,F4,E4,D4,LEN+4,__
        db AGAIN
        dw .tune
.one:   db LEN+2,G4,C5,E5,C5,G4,C5,LEN+4,E5
        db DONE
.under: db BELL,LEN+16,__,__,E4,F4
        db __,__,D4,LEN+16,F4
        db AGAIN
        dw .under
.low:   db BASS,LEN+2
        db PHRASE
        dw .c
        db PHRASE
        dw .f
        db PHRASE
        dw .c
        db PHRASE
        dw .g
        db PHRASE
        dw .f
        db PHRASE
        dw .c
        db D3,A2,D3,A2,FS3,A2,D3,A2
        db PHRASE
        dw .g
        db AGAIN
        dw .low
.c:     db C3,G2,E3,G2,C3,G2,E3,G2
        db DONE
.f:     db F3,C3,A2,C3,F3,C3,A2,C3
        db DONE
.g:     db G2,D3,B2,D3,G2,D3,B2,D3
        db DONE
.drums: db LEN+2,THUD,TICK,SNAP,LEN+1,TICK,TICK
        db AGAIN
        dw .drums

Bumped: db 7
        dw .tune,.end,.low,.end
.tune:  db LEAD,LEN+2,E4,DS4,D4,CS4,LEN+8,C4
.end:   db LEN+63,__
        db AGAIN
        dw .end
.low:   db BASS,LEN+2,C3,B2,AS2,A2,LEN+8,GS2
        db AGAIN
        dw .end
        endz80
        even
DriverEnd:
