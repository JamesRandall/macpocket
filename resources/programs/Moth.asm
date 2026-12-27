; Moth: a little game. It's dark, and the garden's lamps are out: a moth that
; brushes against one lights it. Light them all and it's the next night. The
; bats would like a moth. A scatters dust, which they can't see through for a
; while, and there are only so many handfuls; a falling star has more.
;
; The best score's kept on the cartridge. OPTION stops for a moment.

        title "MOTH"
        include "lib/start.i"
        include "lib/notes.i"

FIRST   equ 128                 ; where the pictures are, among the tiles
ACTORS  equ 384
MOTH    equ ACTORS
BAT     equ MOTH+8
LAMP    equ BAT+4
SPARK   equ LAMP+2
FALLING equ SPARK+1
HEART   equ FALLING+1
DUST    equ HEART+1
LAMPS   equ 10                  ; at the most
BATS    equ 5
SPARKS  equ 14
KEPT    equ $1FA000             ; where on the cartridge the best score is, and the block that's in
KEPTIN  equ 33

; Something that moves: 16ths of a dot, and how many a frame.
PX      equ 0
PY      equ 2
VX      equ 4
VY      equ 6
LEFTFOR equ 8                   ; frames until it's gone, or can see again
MOVER   equ 10

        section memory
Player: ds MOVER
Star:   ds MOVER
Bats:   ds MOVER*BATS
Sparks: ds MOVER*SPARKS
Lamps:  ds LAMPS*4              ; across, down, and whether it's lit
Cells:  ds 40                   ; where there's one already
Score:  ds 2
Best:   ds 2
Night:  ds 1
Lives:  ds 1
Dusts:  ds 1
Unlit:  ds 1
Many:   ds 1                    ; lamps tonight
Chain:  ds 1                    ; lit without being caught
        even
HowMany: ds 2                   ; bats
Quick:  ds 2                    ; and how quick they are
SkyAt:  ds 4                    ; what's behind each line
Page:   ds 256

        section program
Main:   ld xhl,Pictures
        ld xde,TILES+FIRST*16
        ld bc,(PicturesEnd-Pictures)/2
        call Copy
        ld xhl,MothPic
        ld xde,TILES+ACTORS*16
        ld bc,(ShapesEnd-MothPic)/2
        call Copy
        ld xhl,ShapeInks
        ld xde,SPRITEINKS
        ld bc,24
        call Copy
        ld xhl,TextInks
        ld xde,INKS1
        ld bc,16
        call Copy
        ld xhl,NameInks
        ld xde,INKS1+8
        ld bc,4
        call Copy
        ld xhl,Garden
        ld xde,PLANE2
        ld bc,19*32
        call Copy

        ; The best so far, if there's one there.
        ld xhl,$200000+KEPT
        ldw (Best),0
        ld xwa,(xhl)
        cp xwa,$48544F4D
        jr nz,.none
        ld wa,(xhl+4)
        ld (Best),wa
.none:  ld xwa,Night1
        ld (SkyAt),xwa
        ldw (MODE01),0          ; timer 0 counts lines
        ld (WAIT0),1
        ld (LEVEL01),0
        ld a,9
        ldc dmam0,a
        ld xwa,BACKINK
        ldc dmad0,xwa

; MARK: Before the game

Title:  ld (Night),0
        calr Sky
        calr Blankness
        ld xix,PLANE1+3*WIDE+4  ; its name
        ld xhl,Name
        ld b,6
.row:   ld c,16
.tile:  ld wa,(xhl+)
        cp wa,0
        jr z,.nothing
        or wa,$0200
.nothing: ld (xix+),wa
        djnz c,.tile
        add xix,WIDE-32
        djnz b,.row
        ld xhl,Asks
        ld xde,PLANE1+13*WIDE+6
        ld bc,0
        call Print
        ld xhl,Bests
        ld xde,PLANE1+16*WIDE+8
        call Print
        ld wa,(Best)
        calr Tenfold
        ld (Say),$81
        ldw (Player+PX),72*16
        ldw (Player+PY),76*16
.wait:  call Next
        push a
        call Random             ; (so that no two games are the same)
        ld wa,(Frame)           ; it flies a figure of eight while it waits
        and wa,255
        ld xhl,Wave
        ld b,(xhl+wa)
        add a,a
        ld c,(xhl+wa)
        ld a,b
        exts wa
        sll 2,wa
        add wa,72*16
        ld (Player+PX),wa
        ld a,c
        exts wa
        add wa,76*16
        ld (Player+PY),wa
        ld xix,Sheet
        calr DrawMoth
        calr Rest
        pop a
        bit FIRE,a
        jr z,.wait

; MARK: A game

        ldw (Score),0
        ld (Night),0
        ld (Lives),3
        ld (Dusts),3
        ld (Say),$82

NewNight: inc 1,(Night)
        ld a,(Night)
        dec 1,a
.which: cp a,3
        jr c,.sky
        sub a,3
        jr .which
.sky:   ld w,0
        sll 2,wa
        ld xix,Skies
        ld xwa,(xix+wa)
        ld (SkyAt),xwa
        calr Sky
        calr Blankness
        calr Scores
        calr Place
        ld xhl,Player
        ldw (xhl+PX),72*16
        ldw (xhl+PY),70*16
        ldw (xhl+VX),0
        ldw (xhl+VY),0
        ldw (xhl+LEFTFOR),150
        ldw (Star+LEFTFOR),0
        calr Roost
        ld xhl,Nights
        ld xde,PLANE1+7*WIDE+12
        ld bc,0
        call Print
        ld a,(Night)
        calr Two
        ld iy,80                ; there for a moment
.ready: push iy
        call Next
        calr Draw
        pop iy
        djnz iy,.ready
        calr Unsay

Game:   call Next
        bit OPTION,a
        call nz,Pause
        bit FIRE,a
        call nz,Scatter
        calr Fly
        calr Hunt
        calr Shoot
        calr Drift
        calr Touch
        calr Draw
        cp (Unlit),0
        jr z,.done
        cp (Lives),0
        jr nz,Game
        jrl Over

.done:  ld wa,(Score)           ; every one of them: some more for how soon it'll be harder
        ld b,0
        ld c,(Night)
        add wa,bc
        add wa,bc
        ld (Score),wa
        ld (Say),4
        ld iy,70
.glow:  push iy
        call Next
        calr Fly
        calr Drift
        ld wa,(Frame)
        and a,7
        jr nz,.on
        call Random             ; sparks from here and there
        and wa,$7F7F
        ld d,w
        ld e,a
        ld b,3
        calr Burst
.on:    calr Draw
        pop iy
        djnz iy,.glow
        jrl NewNight

Over:   ld (Say),$83
        ld wa,(Score)
        ld bc,(Best)
        cp wa,bc
        jr ule,.no
        ld (Best),wa
        calr Keep
        ld xhl,NewBest
        ld xde,PLANE1+10*WIDE+8
        ld bc,0
        call Print
.no:    ld xhl,Ended
        ld xde,PLANE1+7*WIDE+10
        ld bc,0
        call Print
        ld iy,240
.stay:  push iy
        call Next
        push a
        calr Hunt
        calr Drift
        calr Draw
        pop a
        pop iy
        cp iy,180
        jr nc,.wait
        bit FIRE,a
        jr nz,.leave
.wait:  djnz iy,.stay
.leave: jrl Title

; Until it's pressed again.
Pause:  push a
        ld xhl,Paused
        ld xde,PLANE1+7*WIDE+14
        ld bc,0
        call Print
.wait:  call Next
        bit OPTION,a
        jr z,.wait
        calr Unsay
        pop a
        ret

; The best, to where it'll be when it's switched off: the block's wiped, and then written.
Keep:   ld xhl,Page
        ld xwa,$48544F4D
        ld (xhl),xwa
        ld wa,(Best)
        ld (xhl+4),wa
        push sr
        ldf 3                   ; what the system wants to know goes in bank 3
        ld a,0
        ld b,KEPTIN
        ld w,8
        swi 1
        ld a,0
        ld bc,1
        ld xhl,Page
        ld xde,KEPT
        ld w,6
        swi 1
        pop sr
        ret

; MARK: What moves

; The stick pushes, and the air holds it back.
Fly:    ld xix,Player
        ld a,(Held)
        bit LEFT,a
        jr z,.right
        decw 3,(xix+VX)
.right: bit RIGHT,a
        jr z,.up
        incw 3,(xix+VX)
.up:    bit UP,a
        jr z,.down
        decw 3,(xix+VY)
.down:  bit DOWN,a
        jr z,.air
        incw 3,(xix+VY)
.air:   ld wa,(xix+VX)
        calr Slower
        ld (xix+VX),wa
        ld wa,(xix+VY)
        calr Slower
        ld (xix+VY),wa
        calr Move
        ld wa,(xix+PX)          ; and the edges stop it
        ld bc,-2*16
        cp wa,bc
        jr lt,.across
        ld bc,146*16
        cp wa,bc
        jr le,.high
.across: ld (xix+PX),bc
        ldw (xix+VX),0
.high:  ld wa,(xix+PY)
        ld bc,8*16
        cp wa,bc
        jr lt,.stop
        ld bc,136*16
        cp wa,bc
        jr le,.over
.stop:  ld (xix+PY),bc
        ldw (xix+VY),0
.over:  cpw (xix+LEFTFOR),0
        ret z
        decw 1,(xix+LEFTFOR)
        ret

; A sixteenth less, whichever way.
Slower: ld bc,wa
        cp bc,0
        jr ge,.shift
        add bc,15
.shift: sra 4,bc
        sub wa,bc
        ret

Move:   ld wa,(xix+VX)
        add (xix+PX),wa
        ld wa,(xix+VY)
        add (xix+PY),wa
        ret

; The bats: each heads for somewhere near the moth, that goes round it.
Hunt:   ld xix,Bats
        ld iz,0
.bat:   cp iz,(HowMany)
        ret nc
        cpw (xix+LEFTFOR),0
        jr z,.sees
        decw 1,(xix+LEFTFOR)
        ld wa,(xix+VX)
        calr Slower
        ld (xix+VX),wa
        ld wa,(xix+VY)
        calr Slower
        inc 1,wa
        ld (xix+VY),wa
        jr .go
.sees:  ld wa,(Frame)
        ld bc,iz
        add a,c
        and a,3
        jr nz,.go
        ld de,0                 ; (the first goes straight for it)
        ld hl,0
        cp iz,0
        jr z,.near
        ld wa,iz
        ld c,50
        mul wa,c
        add wa,(Frame)
        and wa,255
        ld xiy,Wave
        ld c,(xiy+wa)
        exts bc
        ld de,bc
        sla 2,de
        add a,64
        ld c,(xiy+wa)
        exts bc
        ld hl,bc
        sla 2,hl
.near:  ld wa,(Player+PX)
        add wa,de
        sub wa,(xix+PX)
        ld bc,(xix+VX)
        calr Towards
        ld (xix+VX),bc
        ld wa,(Player+PY)
        add wa,64
        add wa,hl
        sub wa,(xix+PY)
        ld bc,(xix+VY)
        calr Towards
        ld (xix+VY),bc
.go:    calr Move
        add xix,MOVER
        inc 1,iz
        jr .bat

; BC a bit further the way that WA goes, and no quicker than they are tonight.
Towards: cp wa,0
        jr lt,.back
        add bc,2
        cp bc,(Quick)
        ret le
        ld bc,(Quick)
        ret
.back:  sub bc,2
        ld wa,(Quick)
        neg wa
        cp bc,wa
        ret ge
        ld bc,wa
        ret

; A star falls now and then.
Shoot:  ld xix,Star
        cpw (xix+LEFTFOR),0
        jr nz,.falls
        call Random
        and wa,511
        ret nz
        call Random
        and wa,1023
        add wa,24*16
        ld (xix+PX),wa
        ldw (xix+PY),0
        ldw (xix+VY),18
        ldw (xix+VX),14
        ldw (xix+LEFTFOR),130
        ret
.falls: decw 1,(xix+LEFTFOR)
        calr Move
        ld wa,(Frame)
        and a,7
        ret nz
        ld wa,(xix+PX)
        srl 4,wa
        ld d,a
        ld wa,(xix+PY)
        srl 4,wa
        ld e,a
        ld b,1
        jrl Burst

; The sparks.
Drift:  ld xix,Sparks
        ld b,SPARKS
.next:  push b
        cpw (xix+LEFTFOR),0
        jr z,.over
        decw 1,(xix+LEFTFOR)
        calr Move
        incw 1,(xix+VY)
.over:  add xix,MOVER
        pop b
        djnz b,.next
        ret

; B sparks from D across and E down, if there's room for them.
Burst:  ld xiy,Sparks
        ld c,SPARKS
.look:  cpw (xiy+LEFTFOR),0
        jr nz,.next
        extz hl
        ld l,d
        sll 4,hl
        ld (xiy+PX),hl
        ld h,0
        ld l,e
        sll 4,hl
        ld (xiy+PY),hl
        call Random
        ld h,0
        ld l,w
        and l,31
        sub hl,16
        ld (xiy+VX),hl
        ld h,0
        ld l,a
        and l,31
        sub hl,22
        ld (xiy+VY),hl
        and wa,15
        add wa,14
        ld (xiy+LEFTFOR),wa
        dec 1,b
        ret z
.next:  add xiy,MOVER
        djnz c,.look
        ret

; A handful of dust: whatever's near can't see.
Scatter: cp (Dusts),0
        ret z
        dec 1,(Dusts)
        ld (Say),3
        calr Middle
        ld b,8
        push de
        calr Burst
        pop de
        ld xix,Bats
        ld b,BATS
.bat:   ld wa,(xix+PX)
        sra 4,wa
        add wa,8
        ld l,d
        ld h,0
        sub wa,hl
        calr Size
        cp wa,44
        jr nc,.far
        ld wa,(xix+PY)
        sra 4,wa
        ld l,e
        sub wa,hl
        calr Size
        cp wa,44
        jr nc,.far
        ldw (xix+LEFTFOR),150
.far:   add xix,MOVER
        djnz b,.bat
        jrl Scores

Size:   cp wa,0
        ret ge
        neg wa
        ret
; D and E: the middle of the moth.
Middle: ld wa,(Player+PX)
        sra 4,wa
        add a,8
        ld d,a
        ld wa,(Player+PY)
        sra 4,wa
        add a,8
        ld e,a
        ret

; MARK: What touches what

Touch:  calr Middle
        ld h,0
        ld xix,Lamps
        ld b,(Many)
.lamp:  cp (xix+2),0
        jr nz,.no
        ld a,(xix)
        add a,4
        sub a,d
        calr Small
        cp a,9
        jr nc,.no
        ld a,(xix+1)
        add a,8
        sub a,e
        calr Small
        cp a,12
        jr nc,.no
        ld (xix+2),1            ; it's lit: worth more for each one since the last bat
        dec 1,(Unlit)
        ld a,(Chain)
        inc 1,a
        cp a,9
        jr ugt,.most
        ld (Chain),a
.most:  ld a,(Chain)
        ld w,0
        add (Score),wa
        ld (Say),1
        push bc
        push de
        ld d,(xix)
        ld e,(xix+1)
        add e,6
        ld b,5
        calr Burst
        calr Scores
        pop de
        pop bc
.no:    inc 4,xix
        djnz b,.lamp

        cpw (Star+LEFTFOR),0
        jr z,.bats
        ld xix,Star
        calr Close
        jr nc,.bats
        ldw (Star+LEFTFOR),0
        addw (Score),5
        ld (Say),4
        cp (Dusts),5
        jr nc,.full
        inc 1,(Dusts)
.full:  push de
        calr Scores
        pop de

.bats:  cpw (Player+LEFTFOR),0  ; (nothing hurts it for a while, after the last time)
        ret nz
        ld xix,Bats
        ld iz,0
.bat:   cp iz,(HowMany)
        ret nc
        cpw (xix+LEFTFOR),0
        jr nz,.blind
        calr Close
        jr c,.caught
.blind: add xix,MOVER
        inc 1,iz
        jr .bat
.caught: dec 1,(Lives)
        ld (Chain),0
        ld (Say),2
        ld b,10
        calr Burst
        ldw (Player+LEFTFOR),150
        calr Roost
        jrl Scores

; Carry if whatever's at XIX, eight dots deep and up to sixteen across, is on the moth.
Close:  ld wa,(xix+PX)
        sra 4,wa
        add wa,8
        ld l,d
        ld h,0
        sub wa,hl
        calr Size
        cp wa,9
        ret nc
        ld wa,(xix+PY)
        sra 4,wa
        add wa,4
        ld l,e
        sub wa,hl
        calr Size
        cp wa,8
        ret
Small:  bit 7,a
        ret z
        neg a
        ret

; MARK: Setting it out

; The bats to the top, and how many and how quick for tonight.
Roost:  ld a,(Night)
        ld w,0
        ld bc,wa
        inc 1,bc
        srl 1,bc
        cp bc,BATS
        jr ule,.few
        ld bc,BATS
.few:   ld (HowMany),bc
        add wa,wa
        add wa,8
        cp wa,26
        jr ule,.quick
        ld wa,26
.quick: ld (Quick),wa
        ld xix,Bats
        ld wa,8*16
        ld b,BATS
.bat:   ld (xix+PX),wa
        ldw (xix+PY),-10*16
        ldw (xix+VX),0
        ldw (xix+VY),0
        ldw (xix+LEFTFOR),0
        add wa,33*16
        add xix,MOVER
        djnz b,.bat
        ret

; The lamps, each somewhere of its own, and none where the moth begins.
Place:  ld xhl,Cells
        ld b,40
.empty: ld (xhl+),0
        djnz b,.empty
        ld (Cells+20),1
        ld (Cells+19),1
        ld (Chain),0
        ld a,(Night)
        add a,3
        cp a,LAMPS
        jr ule,.many
        ld a,LAMPS
.many:  ld (Many),a
        ld (Unlit),a
        ld b,a
        ld xix,Lamps
.lamp:  call Random
        and wa,63
        cp wa,40
        jr nc,.lamp
        ld xhl,Cells
        cp (xhl+wa),0
        jr nz,.lamp
        ld (xhl+wa),1
        ld de,wa                ; 8 across and 5 down
        and wa,7
        ld c,18
        mul wa,c
        add a,13
        ld (xix),a
        ld wa,de
        srl 3,wa
        ld c,23
        mul wa,c
        add a,18
        ld (xix+1),a
        ldw (xix+2),0
        inc 4,xix
        djnz b,.lamp
        ret

; Nothing on the front plane, and no sprites.
Blankness: ld xhl,PLANE1
        ld bc,20*32
.next:  ldw (xhl+),0
        djnz bc,.next
        ld xhl,Sparks
        ld bc,MOVER*SPARKS/2
.spark: ldw (xhl+),0
        djnz bc,.spark
        jp NoSprites

; Takes away what was said across the middle.
Unsay:  ld xhl,PLANE1+7*WIDE
        ld b,20
.next:  ldw (xhl+),0
        djnz b,.next
        ret

; The garden's colours for tonight.
Sky:    ld xhl,(SkyAt)
        add xhl,152*2
        ld xde,INKS2
        ld bc,32
        jp Copy

; Along the top: the score, the night, and what's left.
Scores: ld wa,(Score)
        ld xde,PLANE1
        ld bc,0
        calr Tenfold
        ld b,(Lives)
        ld xhl,PLANE1+38
        ld wa,HEART|$0400
        calr .row
        ld b,(Dusts)
        ld xhl,PLANE1+18*WIDE+38
        ld wa,DUST|$0600
.row:   ld c,5
.next:  cp b,0
        jr z,.none
        dec 1,b
        ld (xhl),wa
        jr .on
.none:  ldw (xhl),0
.on:    dec 2,xhl
        djnz c,.next
        ret

; WA, and a nought.
Tenfold: call Number
        ldw (xde+),'0'
        ret
; A, as two figures.
Two:    ld w,0
        ld c,10
        div wa,c
        add a,'0'
        ld c,w
        ld w,0
        cp a,'0'
        jr z,.one
        ld (xde+),wa
.one:   ld a,c
        add a,'0'
        ld (xde+),wa
        ret

; MARK: Showing it

Draw:   ld xix,Sheet
        cp (Lives),0
        jr z,.gone
        calr DrawMoth
.gone:  cpw (Star+LEFTFOR),0
        jr z,.bats
        ld xiy,Star
        ld wa,FALLING|$1800
        ld b,3
        calr At
        calr Put
.bats:  ld xiy,Bats
        ld iz,0
.bat:   cp iz,(HowMany)
        jr nc,.lamps
        ld wa,iz                ; (they don't flap together)
        sll 2,wa
        add wa,(Frame)
        srl 2,wa
        and wa,2
        add wa,BAT|$1800
        ld b,1
        cpw (xiy+LEFTFOR),0
        jr z,.sees
        ld b,5
.sees:  push wa
        calr At
        calr Put
        pop wa
        inc 1,wa
        add d,8
        calr Put
        add xiy,MOVER
        inc 1,iz
        jr .bat
.lamps: ld xiy,Lamps
        ld iz,0
        ld a,(Many)
        ld izl,a
.lamp:  ld b,2
        cp (xiy+2),0
        jr z,.out
        ld wa,(Frame)           ; they flicker
        add a,izl
        srl 3,a
        and a,1
        ld b,a
        add b,3
.out:   ld d,(xiy)
        ld e,(xiy+1)
        ld wa,LAMP|$1000
        calr Put
        inc 1,wa
        add e,8
        calr Put
        inc 4,xiy
        djnz iz,.lamp
        ld xiy,Sparks
        ld iz,SPARKS
.spark: cpw (xiy+LEFTFOR),0
        jr z,.dark
        ld wa,SPARK|$1800
        ld b,3
        calr At
        calr Put
.dark:  add xiy,MOVER
        djnz iz,.spark

; Hides the sprites that weren't used.
Rest:   ld xwa,0
.next:  cp xix,Sheet+256
        ret nc
        ld (xix+),xwa
        jr .next

; Where whatever's at XIY is, to D and E.
At:     push wa
        ld wa,(xiy+PX)
        sra 4,wa
        ld d,a
        ld wa,(xiy+PY)
        sra 4,wa
        cp wa,-16
        jr ge,.seen
        ld a,200
.seen:  ld e,a
        pop wa
        ret

; One sprite: picture WA, at D and E, in colours B.
Put:    push xhl
        ld (xix),wa
        ld (xix+2),d
        ld (xix+3),e
        ld hl,ix
        sub hl,Sheet
        srl 2,hl
        extz xhl
        add xhl,Sets
        ld (xhl),b
        pop xhl
        inc 4,xix
        ret

; Four of them. It blinks while nothing can hurt it, and beats quicker as it goes up.
DrawMoth: ld xiy,Player
        ld wa,(xiy+LEFTFOR)
        bit 2,a
        ret nz
        ld wa,(Frame)
        cpw (xiy+VY),-6
        jr lt,.quick
        srl 1,wa
.quick: and wa,4
        add wa,MOTH|$1800
        ld b,0
        calr At
        calr Put
        inc 1,wa
        add e,8
        calr Put
        inc 1,wa
        add d,8
        sub e,8
        calr Put
        inc 1,wa
        add e,8
        jrl Put

; Every frame, while nothing's being drawn: the sky from the top again.
Blank:  ld (CLOCKS),$80
        ld xwa,(SkyAt)
        ld bc,(xwa+)
        ld (BACKINK),bc
        ldc dmas0,xwa
        ld wa,151
        ldc dmac0,wa
        ld (DMA0),$10
        ld (CLOCKS),$81
        ret

Skies:  dc.l Night1,Night2,Night3
Wave:   sine.b 256,100
        sine.b 256,100

Asks:   dc.b "PRESS A TO FLY",0
Bests:  dc.b "BEST ",0
Nights: dc.b "NIGHT ",0
Ended:  dc.b "GAME OVER",0
NewBest: dc.b "A NEW BEST!",0
Paused: dc.b "PAUSED",0
        even
        include "lib/moth.i"
TextInks: rgb 0,0,0,$FFFFEE
        rgb 0,0,0,0
        rgb 0,0,$FF5566,$FFCCCC
        rgb 0,0,$DDBBFF,$8866BB
ShapeInks: rgb 0,$FFEECC,$DD9966,$664433     ; the moth
        rgb 0,$FF5555,$8877AA,$332244        ; a bat
        rgb 0,$334455,$556677,$998866        ; a lamp that's out
        rgb 0,$FFEE99,$FFFFEE,$BB8844        ; and lit, two ways
        rgb 0,$FFCC55,$FFFFBB,$BB8844
        rgb 0,$AA99AA,$998899,$665566        ; a bat that can't see

MothPic:   sprite 16
        gfx "......3..3......"
        gfx ".....3....3....."
        gfx "......3..3......"
        gfx ".......33......."
        gfx ".333...33...333."
        gfx "3111333..3331113"
        gfx "3112111331112113"
        gfx "3112211111122113"
        gfx ".31122111122113."
        gfx "..331122221133.."
        gfx "...3333113333..."
        gfx "..3112.33.2113.."
        gfx "..3121.33.1213.."
        gfx "...33..33..33..."
        gfx ".......33......."
        gfx "................"
        sprite 16
        gfx "......3..3......"
        gfx ".....3....3....."
        gfx "......3..3......"
        gfx ".......33......."
        gfx "....3..33..3...."
        gfx "...313.33.313..."
        gfx "..311133331113.."
        gfx "..311213312113.."
        gfx "...3112332113..."
        gfx "...3112332113..."
        gfx "....33133133...."
        gfx "...312.33.213..."
        gfx "...3123..3213..."
        gfx "....33.33.33...."
        gfx ".......33......."
        gfx "................"
BatPic:
        gfx "3......33......3"
        gfx "33.....33.....33"
        gfx "2333..3223..3332"
        gfx "2223333113333222"
        gfx ".22222322322222."
        gfx "..2..222222..2.."
        gfx "......2222......"
        gfx ".......22......."
        gfx ".......33......."
        gfx ".......33......."
        gfx "...3333223333..."
        gfx ".33333311333333."
        gfx "3322223223222233"
        gfx "32..22222222..23"
        gfx "2.....2222.....2"
        gfx ".......22......."
LampPic:   sprite 16
        gfx "...33..."
        gfx "..3..3.."
        gfx "..3333.."
        gfx ".333333."
        gfx ".311113."
        gfx "31122113"
        gfx "31222213"
        gfx "31222213"
        gfx "31222213"
        gfx "31122113"
        gfx ".311113."
        gfx ".333333."
        gfx "..3333.."
        gfx "...33..."
        gfx "...33..."
        gfx "....3..."
SparkPic:
        gfx "........"
        gfx "........"
        gfx "...2...."
        gfx "..212..."
        gfx "...2...."
        gfx "........"
        gfx "........"
        gfx "........"
FallingPic:
        gfx "...1...."
        gfx "...1...."
        gfx "..121..."
        gfx "1122211."
        gfx "..121..."
        gfx ".12.21.."
        gfx ".1...1.."
        gfx "........"
HeartPic:
        gfx "........"
        gfx ".22.22.."
        gfx "2332222."
        gfx "2322222."
        gfx "2222222."
        gfx ".22222.."
        gfx "..222..."
        gfx "...2...."
DustPic:
        gfx "........"
        gfx "...3...."
        gfx "..323..."
        gfx ".32223.."
        gfx "..323..."
        gfx "...3...."
        gfx "........"
        gfx "........"
ShapesEnd:

Driver: z80
        include "lib/player.z"

Tunes:  dw Moonlight,Flutter,Lost
Effects: dw Lights,Caught,Puff,Bright
Lights: db 1,3
        dw 122
        db 1,3
        dw 122
        db 1,3
        dw 97
        db 1,3
        dw 97
        db 1,3
        dw 82
        db 1,4
        dw 82
        db 1,5
        dw 61
        db 1,6
        dw 61
        db 1,8
        dw 61
        db 1,10
        dw 61
        db 1,12
        dw 61
        db 0
Caught: db 1,1
        dw 200
        db 1,1
        dw 230
        db 1,2
        dw 210
        db 1,2
        dw 260
        db 1,3
        dw 240
        db 1,3
        dw 300
        db 1,4
        dw 280
        db 1,5
        dw 360
        db 1,6
        dw 340
        db 1,7
        dw 430
        db 1,8
        dw 420
        db 1,10
        dw 520
        db 1,12
        dw 560
        db 0
Puff:   db 2,9,$E4, 2,7,$E4, 2,6,$E4, 2,6,$E5, 2,7,$E5, 2,8,$E5, 2,9,$E5, 2,10,$E6, 2,11,$E6, 2,12,$E6, 2,13,$E6, 0
Bright: db 1,3
        dw 122
        db 1,4
        dw 122
        db 1,3
        dw 109
        db 1,4
        dw 109
        db 1,3
        dw 97
        db 1,4
        dw 97
        db 1,3
        dw 82
        db 1,4
        dw 82
        db 1,3
        dw 73
        db 1,4
        dw 73
        db 1,3
        dw 61
        db 1,5
        dw 61
        db 1,7
        dw 61
        db 1,9
        dw 61
        db 1,12
        dw 61
        db 0

; Before the game: slow, and mostly bells.
Moonlight: db 8
        dw .tune,.over,.low,.none
.tune:  db BELL,LEN+2
        db E4,A4,C5,E5,C5,A4,G4,LEN+4,B4,LEN+2,D5,G5,D5,B4
        db F4,A4,C5,F5,C5,A4,LEN+4,E4,LEN+2,GS4,B4,E5,B4,GS4,__
        db AGAIN
        dw .tune
.over:  db ECHO,LEN+2
        db __,E4,A4,C5,E5,C5,A4,LEN+4,G4,LEN+2,B4,D5,G5,D5
        db B4,F4,A4,C5,F5,C5,LEN+4,A4,LEN+2,E4,GS4,B4,E5,B4,GS4
        db AGAIN
        dw .over
.low:   db PAD,LEN+14,A2,LEN+15,G2,LEN+14,F3,LEN+16,E3
        db AGAIN
        dw .low
.none:  db LEN+63,__
        db AGAIN
        dw .none

; While it's flying about.
Flutter: db 6
        dw .tune,.under,.low,.drums
.tune:  db LEAD
        db PHRASE
        dw .one
        db LEN+3,E5,LEN+1,D5,LEN+2,C5,B4,LEN+4,A4,GS4
        db PHRASE
        dw .one
        db LEN+2,C5,B4,A4,GS4,LEN+6,A4,LEN+2,__
        db PHRASE
        dw .two
        db LEN+2,E5,F5,E5,D5,LEN+8,E5
        db PHRASE
        dw .two
        db LEN+2,C5,D5,C5,B4,LEN+6,A4,LEN+2,__
        db AGAIN
        dw .tune
.one:   db LEN+2,A4,C5,E5,C5,LEN+3,D5,LEN+1,C5,LEN+4,B4
        db DONE
.two:   db LEN+2,F5,E5,D5,C5,LEN+3,D5,LEN+1,E5,LEN+4,D5
        db DONE
.under: db PLUCK,LEN+1
        db PHRASE
        dw .am
        db PHRASE
        dw .g
        db PHRASE
        dw .am
        db PHRASE
        dw .e
        db PHRASE
        dw .am
        db PHRASE
        dw .g
        db PHRASE
        dw .e
        db PHRASE
        dw .am
        db PHRASE
        dw .f
        db PHRASE
        dw .g
        db PHRASE
        dw .am
        db PHRASE
        dw .am
        db PHRASE
        dw .f
        db PHRASE
        dw .g
        db PHRASE
        dw .e
        db PHRASE
        dw .am
        db AGAIN
        dw .under
.am:    db A3,E4,C4,E4,A3,E4,C4,E4
        db DONE
.g:     db G3,D4,B3,D4,G3,D4,B3,D4
        db DONE
.e:     db GS3,E4,B3,E4,GS3,E4,B3,E4
        db DONE
.f:     db A3,F4,C4,F4,A3,F4,C4,F4
        db DONE
.low:   db BASS,LEN+3,A2,LEN+1,A2,LEN+4,E3,LEN+3,G2,LEN+1,G2,LEN+4,D3
        db LEN+3,A2,LEN+1,A2,LEN+4,E3,LEN+3,E3,LEN+1,E3,LEN+4,B2
        db LEN+3,A2,LEN+1,A2,LEN+4,E3,LEN+3,G2,LEN+1,G2,LEN+4,D3
        db LEN+4,E3,B2,A2,A2
        db LEN+4,F3,C3,G2,D3,A2,E3,A2,E3,F3,C3,G2,D3,E3,B2,LEN+8,A2
        db AGAIN
        dw .low
.drums: db LEN+2,THUD,LEN+1,TICK,TICK,LEN+2,SNAP,TICK
        db AGAIN
        dw .drums

; And when it's over.
Lost:   db 8
        dw .tune,.over,.low,.end
.tune:  db LEAD,LEN+3,E5,LEN+1,D5,LEN+2,C5,B4,LEN+3,C5,LEN+1,B4,LEN+2,A4,GS4,LEN+8,A4
.end:   db LEN+63,__
        db AGAIN
        dw .end
.over:  db PAD,LEN+8,A3,F4,LEN+8,E4
        db AGAIN
        dw .end
.low:   db BASS,LEN+4,A2,E3,F3,E3,LEN+8,A2
        db AGAIN
        dw .end
        endz80
        even
DriverEnd:
