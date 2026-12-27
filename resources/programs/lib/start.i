; What every one of these starts with: names for the console's own places,
; the picture cleared, the sound processor given its program, and what
; happens every frame.
;
; A program has Main to begin at, and Blank for whatever has to be done while
; nothing's being drawn. Interrupts use bank 2 of the registers and the
; program bank 0, so neither has to put anything away for the other.

; The processor's.
CLOCKS  equ $20                 ; which of the timers are going
WAIT0   equ $22                 ; how far timer 0 counts, and what it counts
MODE01  equ $24
LEVEL01 equ $73                 ; how much timers 0 and 1 matter
DMA0    equ $7C                 ; what sets off micro DMA 0
WATCHDOG equ $6F
SOUNDON equ $B8                 ; $5555 for the sound chip and the Z80
TELL    equ $BC                 ; a byte for the Z80
NUDGE   equ $BA                 ; and an interrupt for it
STICK   equ $6F82               ; what's held, as the system last saw it
COLOUR  equ $6F91               ; $10 if it's a colour console
FRAMEINT equ $6FCC
TIMER0INT equ $6FD4

; The picture's.
CONTROL equ $8000
WINDOW  equ $8002
BEAM    equ $8009               ; the line that's being shown
BORDER  equ $8012
SPRITEX equ $8020
FRONT   equ $8030               ; $80 to have plane 2 in front
SCROLL1 equ $8032
SCROLL2 equ $8034
BACKDROP equ $8118
SPRITEINKS equ $8200            ; sixteen sets of four colours for each
INKS1   equ $8280
INKS2   equ $8300
BACKINK equ $83E0
SPRITES equ $8800
SPRITESET equ $8C00             ; which set of colours each of them has
PLANE1  equ $9000
PLANE2  equ $9800
TILES   equ $A000
WIDE    equ 64                  ; bytes from one row of a plane to the next

UP      equ 0                   ; bits of the stick
DOWN    equ 1
LEFT    equ 2
RIGHT   equ 3
FIRE    equ 4                   ; A
OTHER   equ 5                   ; B
OPTION  equ 6

        section memory,bss
Sheet:  ds 256                  ; the sprites as they'll be next frame: 64 of tile, flags, across and down
Sets:   ds 64                   ; and their colours
Frame:  ds 2                    ; goes up by 1, every frame
Seed:   ds 2
Held:   ds 1
Pressed: ds 1                   ; what's only just been pressed
Say:    ds 1                    ; the next tune or effect
Digits: ds 6
        even

        section program,code
Start:  di
        ldf 0
        ld xsp,$6C00
        ld (BACKDROP),$80       ; (On a grey console this isn't there.)
        ld xhl,Sheet
        ld bc,(Digits-Sheet)/2
.wipe:  ldw (xhl+),0
        djnz bc,.wipe
        ldw (Seed),$2A6D
        ld xhl,PLANE1
        ld bc,$1000/2
.clear: ldw (xhl+),0
        djnz bc,.clear
        ldw (SCROLL1),0
        ldw (SCROLL2),0

        ; The sound processor's program: into its memory while it's off, and then on.
        ldw (SOUNDON),$AAAA
        ld xde,$7000
        ld xhl,Driver
        ld bc,(DriverEnd-Driver+1)/2
        ldirw (xde+),(xhl+)
        ldw (SOUNDON),$5555

        ld xwa,EachFrame
        ld (FRAMEINT),xwa
        ei 0
        jp Main

EachFrame:
        ldf 2
        push xix
        push xiy
        ld (WATCHDOG),$4E       ; still here
        ld xde,SPRITES
        ld xhl,Sheet
        ld bc,128
        ldirw (xde+),(xhl+)
        cp (COLOUR),$10
        jr nz,.grey
        ld xde,SPRITESET
        ld bc,32
        ldirw (xde+),(xhl+)
.grey:  incw 1,(Frame)
        ld a,(STICK)
        ld b,(Held)
        ld (Held),a
        cpl b
        and b,a
        or (Pressed),b
        ld a,(Say)              ; the tune's kept in time from here
        ld (Say),0
        ld (TELL),a
        ld (NUDGE),0
        call Blank
        pop xiy
        pop xix
        reti

; Waits for the next frame. What's just been pressed comes back in A.
Next:   ld wa,(Frame)
.same:  cp wa,(Frame)
        jr z,.same
        ld a,(Pressed)
        ld (Pressed),0
        ret

; Copies BC words from XHL to XDE.
Copy:   ldirw (xde+),(xhl+)
        ret

; A number that's hard to guess, in WA.
Random: ld wa,(Seed)
        push bc
        ld bc,wa
        sll 7,bc
        xor wa,bc
        ld bc,wa
        srl 9,bc
        xor wa,bc
        ld bc,wa
        sll 8,bc
        xor wa,bc
        pop bc
        ld (Seed),wa
        ret

; Prints from XHL to XDE, somewhere on a plane, until a 0. BC goes with each letter: its colours.
Print:  ld a,(xhl+)
        cp a,0
        ret z
        ld w,0
        or wa,bc
        ld (xde+:2),wa
        jr Print

; WA as five figures, to XDE, with the colours BC. (A nought's on the end of every score, so there's room for one.)
Number: push xiz
        push xde
        ld iz,5
        ld xhl,Digits+5
        ld (xhl),0
.next:  extz xwa
        div xwa,10
        ld e,qa                 ; (what's left over's in the top half)
        add e,'0'
        ld (-xhl),e
        djnz iz,.next
        pop xde
        pop xiz
        jr Print

; Hides all the sprites.
NoSprites: ld xhl,Sheet
        ld b,64
        ld xwa,0
.next:  ld (xhl+),xwa
        djnz b,.next
        ret

; Lays a picture on a plane: tile numbers in order from WA, IX across and IY down, from XDE.
Lay:    ld xhl,xde
        ld bc,ix
.across: ld (xhl+:2),wa
        inc 1,wa
        djnz bc,.across
        add xde,WIDE
        djnz iy,Lay
        ret
