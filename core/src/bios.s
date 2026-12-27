; What the console starts with, and the services it has for games. This was
; written for MacPocket from public descriptions of what the console's own
; does: none of that is in here.

; Kept by the system, from $6C00 up. Those that games know of are where they
; look for them.
Sizes   equ $6C58               ; how big each of the cartridge's chips is: 1, 2, 3, or 0 for none
SendRing equ $6C80
GotRing equ $6CC0
SendCount equ $6D00
GotCount equ $6D01
SendHead equ $6D02
GotHead equ $6D03
Sending equ $6D04
Over    equ $6D05
Errors  equ $6D06
Idle    equ $6D20               ; frames since anything was pressed
Hurry   equ $6D22               ; whether a button makes it go at full speed
Levels  equ $6D30               ; what the interrupts' priorities were last set to
Inks    equ $6D40
Ramp    equ $6DD8
Battery equ $6F80
Pad     equ $6F82
Allowed equ $6F83
Reason  equ $6F84
Request equ $6F85
Answer  equ $6F86
Language equ $6F87              ; 0 is Japanese, 1 is English
Kind    equ $6F91               ; $10 for a colour console
Theme   equ $6F94
Vectors equ $6FB8

        org $FF0000

Reset:  di
        ld xsp,$6C00
        ldw ($6E),$4EF0         ; the watchdog on, and patted
        ld ($80),0              ; full speed
        ld ($B8),$AA            ; sound off
        ld ($B9),$AA
        ld ($20),$80            ; the timers' clock going, and none of them
        ld xhl,Priorities
        ld xde,$70
        ld bc,11
        ldir (xde+),(xhl+)

        ; What was chosen (the language, and colours) stays. The rest is as new.
        ld xhl,Sizes
        ld bc,(Battery-Sizes)/2
.wipe:  ldw (xhl+),0
        djnz bc,.wipe
        ldw (Levels),$5402
        ldw (Battery),$3FF
        ld (Pad),0
        ld (Allowed),$40
        ldw (Reason),0
        ld (Answer),0
        ld xhl,Vectors
        ld xwa,Ignore
        ld b,18
.vectors:
        ld (xhl+),xwa
        djnz b,.vectors
        ld xwa,Sent
        ld ($6FE4),xwa
        ld xwa,Received
        ld ($6FE8),xwa

        ld xix,$200000
        calr Measure
        ld (Sizes),a
        ld xix,$800000
        calr Measure
        ld (Sizes+1),a

        ; The picture: nothing on it, in shades that a letter can be read in.
        ld ($87E0),$52
        ld xhl,$8800
        ld bc,$100/4
        calr Clear
        ld xhl,$8C00
        ld bc,$40/4
        calr Clear
        ld xhl,$9000
        ld bc,$3000/4
        calr Clear
        ld xhl,$8100
        ld b,6
.shades: ld xwa,$07040200
        ld (xhl+),xwa
        djnz b,.shades
        ld ra3,3
        ldf 3
        calr Letters
        ldf 0
        cp (Kind),$10
        jr ult,.grey
        ld xhl,$8200
        ld b,48
.colours: ld xwa,$0AAA0FFF
        ld (xhl+),xwa
        ld xwa,$00000555
        ld (xhl+),xwa
        djnz b,.colours
        calr Colours
        cp ($200023),$10
        jr z,.grey
        ld ($87F0),$AA          ; a grey game: it's shown the way the grey console would, in the colours that were chosen
        ld ($87E2),$80
        ld ($87F0),$55
.grey:  ld ($8000),$C0

        ld xhl,($20001C)
        and xhl,$FFFFFF
        cp xhl,$200000
        jr c,Nothing
        cp xhl,$FFFFFF
        jr z,Nothing
        ld xix,xhl
        ld ($6F),$4E
        ldf 3
        ei 0
        jp xix

; There's no game to play.
Nothing: ld xhl,$9000+(9*32+3)*2
        ld xix,Sorry
.next:  ld a,(xix+)
        cp a,0
        jr z,.stay
        ld (xhl+:2),a
        jr .next
.stay:  ei 0
        halt
        jr .stay
Sorry:  dc.b "THERE'S NO GAME",0
        even

Priorities: dc.b $0A,$DC,0,0,0,0,0,0,0,0,0

; XHL, and BC long words.
Clear:  ld xwa,0
.next:  ld (xhl+),xwa
        djnz bc,.next
        ret

; How big the chip at XIX is, by asking it.
Measure: ld (xix+$5555),$AA
        ld (xix+$2AAA),$55
        ld (xix+$5555),$90
        ld w,(xix)
        ld c,(xix+1)
        ld (xix),$F0
        ld a,0
        cp w,$98
        ret nz
        ld a,1
        cp c,$AB
        ret z
        ld a,2
        cp c,$2C
        ret z
        ld a,3
        ret

; The colours that grey games are shown in: eight shades, for everything there is.
Colours: ld a,(Theme)
        cp a,5
        jr c,.fine
        ld a,0
.fine:  extz wa
        extz xwa
        sll 4,wa
        ld xiy,Themes
        add xiy,xwa
        ld xix,Ramp
        ld a,8
.again: ld xhl,xiy
        ld xde,xix
        ld bc,8
        ldirw (xde+),(xhl+)
        ld xix,xde
        djnz a,.again
        ld xhl,Ramp
        ld xde,$8380
        ld bc,64
        ldirw (xde+),(xhl+)
        ret
Themes: rgb $FFFFFF,$DDDDDD,$BBBBBB,$999999,$777777,$555555,$333333,$000000
        rgb $FFFFEE,$FFDDBB,$EEBB88,$CC9966,$AA7744,$775533,$443322,$221111
        rgb $EEFFFF,$BBEEFF,$88CCEE,$66AADD,$4488BB,$336699,$224466,$111133
        rgb $FFFFDD,$DDEEAA,$BBCC77,$88AA55,$668844,$446633,$224422,$112211
        rgb $FFEEFF,$FFCCDD,$EE99BB,$CC7799,$AA5577,$774455,$442233,$221122

; The letters, as pictures: A has the colour round them in its top half, and theirs in the bottom.
Letters: push xix
        push xiy
        ld w,a
        srl 4,w
        and wa,$0303
        ld xiy,Spread           ; what four dots at once come to, for each way they can be
        ld xix,Inks
        ld b,16
.ink:   ld l,(xiy+)
        ld e,l
        mul de,a
        ld c,e
        ld e,l
        xor e,$55
        mul de,w
        or c,e
        ld (xix+),c
        djnz b,.ink
        ld xix,Inks
        ld xiy,Font
        ld xde,$A000
        ld bc,2048
.row:   ld a,(xiy+)
        ld w,a
        srl 4,w
        and a,15
        ld l,(xix+a)
        ld h,(xix+w)
        ld (xde+),hl
        djnz bc,.row
        pop xiy
        pop xix
        ld a,0
        ret
Spread: dc.b $00,$01,$04,$05,$10,$11,$14,$15,$40,$41,$44,$45,$50,$51,$54,$55

; MARK: What games can ask for

; By SWI 1: the number's in W of bank 3, and so's everything that goes with it.
Service: di
        push xix
        ldf 3
        cp w,27
        jr nc,.none
        add w,w
        add w,w
        ld xix,Table
        ld xix,(xix+w)
        call xix
.none:  pop xix
        reti

; Off: only the power button does anything now.
Off:    di
        ld ($B8),$AA
        ld ($B9),$AA
        ld ($8000),0
        ld ($6E),$70            ; (nothing's to wake it)
        ld ($6F),$B1
.stay:  halt
        jr .stay

; B: how many times to halve the speed. C: whether a button puts it back.
Speed:  ld (Hurry),c
        cp b,5
        ret nc
        ld ($80),b
        ret

; The time, to XHL.
Time:   push xix
        push xhl
.again: ld xix,$91
        ld xhl,(xsp)
        ld b,7
.next:  ld a,(xix+)
        ld (xhl+),a
        djnz b,.next
        cp a,($97)              ; (in case it was just changing)
        jr nz,.again
        ld a,(xhl-2)
        cp a,($96)
        jr nz,.again
        pop xhl
        pop xix
        ld a,0
        ret

; How much something matters: C says what, and B how much.
Priority: cp c,10
        ret nc
        push xix
        cp b,5
        jr ule,.fine
        ld b,5
.fine:  or b,8
        ld xix,Sources
        ld a,(xix+c)
        extz wa
        ld l,a
        and l,$7F
        extz hl
        extz xhl
        ld xix,Levels
        ld w,0                  ; what the other half has: it can't be read, so it's remembered
        add xix,xhl
        ld h,(xix-$70)
        bit 7,a
        jr nz,.high
        and h,$F0
        or h,b
        and h,$7F               ; (and what's asked by the other isn't forgotten)
        jr .set
.high:  sll 4,b
        and h,$0F
        or h,b
.set:   ld (xix-$70),h
        or h,$88
        bit 7,a
        ld a,h
        ld h,0
        ld (xhl),a
        pop xix
        ret
Sources: dc.b $70,$F1,$73,$F3,$74,$F4,$79,$F9,$7A,$FA

; MARK: The cartridge's memory

; XIX: the chip that A says. Z if there isn't one.
Chip:   and a,1
        ld xix,Sizes
        ld w,(xix+a)
        ld xix,$200000
        bit 0,a
        jr z,.first
        ld xix,$800000
.first: cp w,0
        ret

; Writes BC times 256 bytes from XHL to so far up the chip as XDE.
Write:  push xix
        push xiy
        calr Chip
        jr z,.bad
        and xde,$1FFFFF
        add xde,xix
        ld ix,bc
        extz xix
        sll 8,xix
        cp xix,0
        jr z,.good
        ld xiy,xix
        ld xix,xde
        and xix,$E00000
.next:  ld w,(xhl+)
        ld a,(xde)
        cp a,w
        jr z,.same
        ld (xix+$5555),$AA
        ld (xix+$2AAA),$55
        ld (xix+$5555),$A0
        ld (xde),w
        ld bc,1000
.wait:  cp (xde),w
        jr z,.same
        djnz bc,.wait
        ld (xix),$F0
        jr .bad
.same:  ld ($6F),$4E
        inc 1,xde
        dec 1,xiy
        cp xiy,0
        jr nz,.next
.good:  ld a,0
        jr .done
.bad:   ld a,$FF
.done:  pop xiy
        pop xix
        ret

; Wipes a chip, or block B of it.
WipeAll: push xix
        push xiy
        calr Chip
        jr z,Bad
        ld xiy,xix
        ld b,$10
        ld xde,xix
        add xde,$5555
        jr Wiping
Wipe:   push xix
        push xiy
        calr Chip
        jr z,Bad
        ld l,8                  ; how many big blocks there are, but for the last: which is in four parts
        dec 1,w
        jr z,.known
.more:  add l,l
        djnz w,.more
.known: dec 1,l
        ld h,0
        ld c,b
        ld b,0
        ld de,0
        cp c,l
        jr c,.whole
        sub c,l
        cp c,3
        jr ugt,Bad
        ld xiy,Parts
        ld a,c
        add a,a
        ld de,(xiy+a)
        ld c,l
.whole: ld wa,bc
        extz xwa
        sll 16,xwa
        ld wa,de
        ld xde,xwa
        add xde,xix
        ld b,$30
Wiping: ld (xix+$5555),$AA
        ld (xix+$2AAA),$55
        ld (xix+$5555),$80
        ld (xix+$5555),$AA
        ld (xix+$2AAA),$55
        ld (xde),b
        ; (While it's being done, bit 6 is different every time it's looked at.)
.wait:  ld ($6F),$4E
        ld a,(xde)
        xor a,(xde)
        bit 6,a
        jr nz,.wait
        ld a,(xde)
        cp a,$FF
        jr nz,Bad
        ld a,0
        jr Wiped
Bad:    ld a,$FF
Wiped:  pop xiy
        pop xix
        ret
Parts:  dc.w $0000,$8000,$A000,$C000

; MARK: The clock's alarm

; Its day in QC, its hour in B, and its minute in C.
Alarm:  push wa
        res 1,($90)
        ld a,qc
        ld ($98),a
        ld ($99),b
        ld ($9A),c
        set 1,($90)
        pop wa
        ld a,0
        ret

; Which way the picture's made: A is 0 for a colour game's, and anything else for a grey one's.
Mode:   cp (Kind),$10
        ret c
        ld ($87F0),$AA
        cp a,0
        jr z,.colour
        ld a,$80
.colour: ld ($87E2),a
        ld ($87F0),$55
        ret

; Things that are fine, and need nothing done.
Fine:   ld a,0
        ret

; MARK: The cable

LinkInit: ld ($52),$49
        ld ($51),0
        ld ($53),5
        ld (SendCount),0
        ld (GotCount),0
        ld (SendHead),0
        ld (GotHead),0
        ld (Sending),0
        ld (Over),0
        ld (Errors),0
        ld ($B2),1
        ld ($77),$BB
        ret
; The next byte's sent, if there's one and nothing's on its way.
LinkSend: cp (Sending),0
        ret nz
SendNext: cp (SendCount),0
        jr z,.none
        push xix
        ld xix,SendRing
        ld a,(SendHead)
        ld w,a
        ld a,(xix+a)
        inc 1,w
        and w,63
        ld (SendHead),w
        dec 1,(SendCount)
        ld (Sending),1
        ld ($50),a
        pop xix
        ret
.none:  ld (Sending),0
        ret
LinkListen: set 5,($52)
LinkReady: res 0,($B2)
        ret
LinkBusy: set 0,($B2)
        ret
; B goes in the queue. A is $FF if it's full.
LinkPut: ld a,(SendCount)
        cp a,64
        jr nc,.full
        add a,(SendHead)
        and a,63
        push xix
        ld xix,SendRing
        ld (xix+a),b
        pop xix
        inc 1,(SendCount)
        ld a,0
        ret
.full:  ld (Over),1
        ld a,$FF
        ret
; B comes out of the other. A is 1 if there's nothing in it.
LinkGet: cp (GotCount),0
        jr z,.none
        ld a,(GotHead)
        push xix
        ld xix,GotRing
        ld b,(xix+a)
        pop xix
        inc 1,a
        and a,63
        ld (GotHead),a
        dec 1,(GotCount)
        ld a,0
        ret
.none:  ld a,1
        ret
LinkSent: ld a,(SendCount)
        ld w,0
        ret
LinkGot: ld a,(GotCount)
        ld w,(Errors)
        ld (Errors),0
        ret
; As many as B says, from or to XHL. B's how many weren't.
LinkPutAll: push de
        ld d,b
.next:  cp d,0
        jr z,.done
        ld b,(xhl)
        calr LinkPut
        cp a,0
        jr nz,.done
        inc 1,xhl
        dec 1,d
        jr .next
.done:  ld b,d
        pop de
        ret
LinkGetAll: push de
        ld d,b
.next:  cp d,0
        jr z,.done
        calr LinkGet
        cp a,0
        jr nz,.done
        ld (xhl+),b
        dec 1,d
        jr .next
.done:  ld b,d
        pop de
        ret

; MARK: Interrupts

Sent:   push xwa
        calr SendNext
        pop xwa
        reti
Received: push xwa
        push xix
        ld a,($51)              ; what went wrong, if anything
        srl 2,a
        and a,7
        sll 1,a
        or (Errors),a
        ld w,($50)
        ld a,(GotCount)
        cp a,64
        jr nc,.full
        add a,(GotHead)
        and a,63
        ld xix,GotRing
        ld (xix+a),w
        inc 1,(GotCount)
        jr .done
.full:  or (Errors),1
.done:  pop xix
        pop xwa
Ignore: reti

; Goes on to a game's own, with nothing changed.
pass    macro
        push xwa
        push xwa
        ld xwa,(\1)
        ld (xsp+4),xwa
        pop xwa
        ret
        endm
OnSwi3: pass $6FB8
OnSwi4: pass $6FBC
OnSwi5: pass $6FC0
OnSwi6: pass $6FC4
OnZ80:  pass $6FD0
OnTimer0: pass $6FD4
OnTimer1: pass $6FD8
OnTimer2: pass $6FDC
OnTimer3: pass $6FE0
OnSent: pass $6FE4
OnReceived: pass $6FE8
OnDma0: pass $6FF0
OnDma1: pass $6FF4
OnDma2: pass $6FF8
OnDma3: pass $6FFC
OnAlarm: bit 6,(Allowed)
        jr z,Ignore
        pass $6FC8

; Every frame: what's being pressed, and then whatever the game does.
OnFrame: push xwa
        ld a,($B0)
        ld (Pad),a
        cp a,0
        jr z,.idle
        ldw (Idle),0
        cp (Hurry),0
        jr z,.done
        ld ($80),0
        jr .done
.idle:  ld wa,(Idle)
        cp wa,36000             ; ten minutes
        jr nc,.long
        inc 1,wa
        ld (Idle),wa
        jr .done
.long:  bit 6,(Answer)
        jr z,.done
        set 6,(Request)
.done:  pop xwa
        pass $6FCC

        include "font.s"

        org $FFFE00
Table:  dc.l Off,Speed,Time,Fine,Priority,Letters,Write,WipeAll
        dc.l Wipe,Alarm,Fine,Alarm,Fine,Fine,Mode,Fine
        dc.l LinkInit,LinkSend,LinkListen,LinkPut,LinkGet,LinkReady,LinkBusy,LinkSent
        dc.l LinkGot,LinkPutAll,LinkGetAll

        org $FFFF00
        dc.l Reset,Service,Off,OnSwi3,OnSwi4,OnSwi5,OnSwi6,Off
        dc.l Off,Off,OnAlarm,OnFrame,OnZ80,Ignore,Ignore,Ignore
        dc.l OnTimer0,OnTimer1,OnTimer2,OnTimer3,Ignore,Ignore,Ignore,Ignore
        dc.l OnReceived,OnSent,Ignore,Ignore,Ignore,OnDma0,OnDma1,OnDma2
        dc.l OnDma3,Ignore,Ignore,Ignore
