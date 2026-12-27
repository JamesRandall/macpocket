; Names for what's in a tune, so that it can be read. (S is for a sharp.)
__ equ 0
n set 1
notes   macro
G\1 equ n
GS\1 equ n+1
A\1 equ n+2
AS\1 equ n+3
B\1 equ n+4
n set n+5
        endm
rest    macro
C\1 equ n
CS\1 equ n+1
D\1 equ n+2
DS\1 equ n+3
E\1 equ n+4
F\1 equ n+5
FS\1 equ n+6
n set n+7
        endm
        notes 2
        rest 3
        notes 3
        rest 4
        notes 4
        rest 5
        notes 5
        rest 6
        notes 6
        rest 7
        notes 7
LEN     equ $80                 ; and a number of steps
LEAD    equ $C0                 ; the shapes
PLUCK   equ $C1
BASS    equ $C2
PAD     equ $C3
BELL    equ $C4
ECHO    equ $C5
PHRASE  equ $D0
DONE    equ $D1
AGAIN   equ $D2
THUD    equ 1                   ; the drums
SNAP    equ 2
TICK    equ 3
SWISH   equ 4
