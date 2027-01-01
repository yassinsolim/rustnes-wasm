; NEON DODGER ARENA: collect gems, avoid the orbs.
; The D-pad moves in eight directions, A dashes unharmed, START pauses.
; Every fifth gem adds an orb and makes all of them faster.

ORBS      = 8
MIN_X     = 16
MAX_X     = 224
MIN_Y     = 47          ; sprites appear one line lower
MAX_Y     = 199
DASH_LEN  = 12
DASH_REST = 40
TRAIL     = 3

.zp
hero_x:     .res 1
hero_y:     .res 1
dash:       .res 1      ; frames left of a dash
rest:       .res 1      ; frames until the next one
safe:       .res 1      ; frames without collisions
hearts:     .res 1
gems:       .res 1      ; packed decimal
best:       .res 1
level:      .res 1      ; 0 to 7
combo:      .res 1      ; gems until the next level
orbs:       .res 1
gem_x:      .res 1
gem_y:      .res 1
step:       .res 1
trail_at:   .res 1
won:        .res 1
depth:      .res 1      ; sprite attributes that all orbs share

.ram
orb_x:      .res ORBS
orb_xf:     .res ORBS   ; fraction of a dot
orb_y:      .res ORBS
orb_yf:     .res ORBS
orb_dx:     .res ORBS   ; speed beyond one dot, in 1/256
orb_dy:     .res ORBS
orb_way:    .res ORBS   ; bit 0: to the left, bit 1: up
trail_x:    .res 16
trail_y:    .res 16

.code
main:
title:
        jsr stop_song
        jsr screen_off
        ldx #$20
        jsr draw_floor
        lda #<title_page
        ldx #>title_page
        jsr draw_page
        lda #<title_song
        sta ptr
        lda #>title_song
        sta ptr+1
        jsr start_song
        lda #4
        sta orbs
        lda #$20        ; behind the letters
        sta depth
        lda #0
        sta level
        jsr place_orbs
        jsr screen_on
@loop:  lda #0
        sta oam_pos
        jsr move_orbs
        jsr draw_orbs
        jsr glow
        jsr hide_rest
        jsr wait_frame
        lda pad_new
        and #START|A_BUTTON
        beq @loop
        lda frame
        ora #1
        eor rng
        sta rng
        ldx #TONE_START
        jsr play_tone

        jsr start_game
play:
        lda #0
        sta oam_pos
        jsr move_hero
        jsr draw_hero
        jsr take_gem
        jsr move_orbs
        jsr hit_orbs
        jsr draw_trail
        jsr draw_orbs
        jsr draw_status
        jsr glow
        jsr hide_rest
        jsr wait_frame
        lda hearts
        beq finish
        lda won
        bne finish
        lda pad_new
        and #START
        beq play
        jsr stop_song
@wait:  jsr wait_frame
        lda pad_new
        and #START
        beq @wait
        lda #1
        sta music_on
        bne play

finish:
        jsr stop_song
        lda gems
        cmp best
        bcc @keep
        sta best
@keep:  ldy #60
@hold:  tya
        pha
        jsr wait_frame
        pla
        tay
        dey
        bne @hold
        jsr screen_off
        ldx #$20
        jsr draw_floor
        lda won
        bne @won
        lda #<over_page
        ldx #>over_page
        bne @page
@won:   lda #<won_page
        ldx #>won_page
@page:  jsr draw_page
        lda #$22
        sta ptr+1
        lda #$13
        sta ptr
        lda gems
        jsr queue_number
        lda #$53
        sta ptr
        lda best
        jsr queue_number
        jsr screen_on
@loop:  jsr glow
        jsr wait_frame
        lda pad_new
        and #START|A_BUTTON
        beq @loop
        jmp title

; ----------------------------------------------------------------- screens

; Tiles the floor of nametable 0 in palette 0.
draw_floor:
        bit PPUSTATUS
        stx PPUADDR
        ldx #0
        stx PPUADDR
        ldy #30
@row:   ldx #16
@pair:  lda #FLOOR
        sta PPUDATA
        lda #FLOOR2
        sta PPUDATA
        dex
        bne @pair
        dey
        bne @row
        ldx #64
        lda #0
        jmp repeat

draw_page:
        sta ptr
        stx ptr+1
        jsr draw_list
        lda #<palette
        sta ptr
        lda #>palette
        sta ptr+1
        jmp load_palette

start_game:
        jsr stop_song
        jsr screen_off
        ldx #$20
        jsr draw_floor
        ; the status lines are black
        lda #$20
        sta PPUADDR
        lda #$00
        sta PPUADDR
        ldx #160
        jsr repeat
        lda #$23
        sta PPUADDR
        lda #$80
        sta PPUADDR
        lda #0
        ldx #64
        jsr repeat
        ; top and bottom wall
        lda #$20
        sta PPUADDR
        lda #$a0
        sta PPUADDR
        lda #WALL
        ldx #32
        jsr repeat
        lda #$23
        sta PPUADDR
        lda #$60
        sta PPUADDR
        lda #WALL
        ldx #32
        jsr repeat
        ; side walls, drawn downwards
        lda #CTRL_ON|4
        sta PPUCTRL
        ldy #0
@side:  lda #$20
        sta PPUADDR
        lda side_columns,y
        sta PPUADDR
        lda #WALL
        ldx #23
        jsr repeat
        iny
        cpy #4
        bne @side
        lda #CTRL_ON
        sta PPUCTRL
        lda #<arena_page
        ldx #>arena_page
        jsr draw_page

        lda #0
        sta depth
        sta gems
        sta level
        sta dash
        sta rest
        sta won
        sta trail_at
        ldx #15
@trail: sta trail_x,x
        sta trail_y,x
        dex
        bpl @trail
        lda #3
        sta hearts
        sta orbs
        lda #5
        sta combo
        lda #90
        sta safe
        lda #120
        sta hero_x
        lda #124
        sta hero_y
        jsr place_orbs
        jsr place_gem
        lda #<arena_song
        sta ptr
        lda #>arena_song
        sta ptr+1
        jsr start_song
        jmp screen_on

; Pulses the neon colours.
glow:
        lda frame
        and #7
        bne @done
        lda #$3f
        sta ptr+1
        lda #$05
        sta ptr
        lda frame
        lsr a
        lsr a
        lsr a
        and #7
        tay
        lda wall_colors,y
        jsr queue_tile
        lda #$0d
        sta ptr
        lda prompt_colors,y
        jmp queue_tile
@done:  rts

draw_status:
        lda #$20
        sta ptr+1
        lda #$27
        sta ptr
        lda gems
        jsr queue_number
        lda #$30
        sta ptr
        lda level
        clc
        adc #1
        jsr queue_number
        lda #$3c
        sta ptr
        lda best
        jsr queue_number
        lda frame
        and #3
        cmp #3
        beq @dash
        tay
        adc #$62
        sta ptr
        lda #0
        cpy hearts
        bcs @put
        lda #HEART
@put:   jmp queue_tile
@dash:  ; four blocks show how far the dash has recovered
        lda frame
        lsr a
        lsr a
        and #3
        tay
        clc
        adc #$70
        sta ptr
        lda dash_marks,y
        cmp rest
        lda #0
        bcc @put
        lda #BAR
        bne @put

; ------------------------------------------------------------------- hero

move_hero:
        lda safe
        beq @rest
        dec safe
@rest:  lda rest
        beq @ready
        dec rest
        jmp @speed
@ready: lda pad_new
        and #A_BUTTON
        beq @speed
        lda pad
        and #UP|DOWN|LEFT|RIGHT
        beq @speed
        lda #DASH_LEN
        sta dash
        lda #DASH_LEN+DASH_REST
        sta rest
        ldx #TONE_DASH
        jsr play_tone
@speed: lda #2
        ldx dash
        beq @set
        dec dash
        lda #5
@set:   sta step
        lda pad
        and #LEFT
        beq @right
        lda hero_x
        sec
        sbc step
        cmp #MIN_X
        bcs @left
        lda #MIN_X
@left:  sta hero_x
@right: lda pad
        and #RIGHT
        beq @up
        lda hero_x
        clc
        adc step
        cmp #MAX_X
        bcc @east
        lda #MAX_X
@east:  sta hero_x
@up:    lda pad
        and #UP
        beq @down
        lda hero_y
        sec
        sbc step
        cmp #MIN_Y
        bcs @north
        lda #MIN_Y
@north: sta hero_y
@down:  lda pad
        and #DOWN
        beq @trail
        lda hero_y
        clc
        adc step
        cmp #MAX_Y
        bcc @south
        lda #MAX_Y
@south: sta hero_y
@trail: lda trail_at
        clc
        adc #1
        and #15
        sta trail_at
        tax
        lda hero_x
        sta trail_x,x
        lda hero_y
        sta trail_y,x
        rts

draw_hero:
        lda hero_x
        sta spr_x
        lda hero_y
        sta spr_y
        lda safe
        and #4
        beq @show
        lda #$f0
        sta spr_y
@show:  lda #HERO
        sta spr_tile
        lda #0
        sta spr_attr
        jmp draw_meta

; After-images of a dash.
draw_trail:
        lda rest
        cmp #DASH_REST-6
        bcc @done
        lda #GHOST
        sta spr_tile
        lda #0
        sta spr_attr
        ldx #TRAIL
@next:  stx tmp
        lda trail_at
        sec
        sbc trail_age-1,x
        and #15
        tay
        lda trail_y,y
        beq @skip
        sta spr_y
        lda trail_x,y
        sta spr_x
        jsr draw_meta
@skip:  ldx tmp
        dex
        bne @next
@done:  rts

; -------------------------------------------------------------------- gem

; Puts the gem somewhere in the arena.
place_gem:
        jsr random
        and #127
        sta gem_x
        jsr random
        and #63
        clc
        adc gem_x
        adc #24
        sta gem_x       ; 24 to 214
        jsr random
        and #127
        adc #54
        sta gem_y       ; 54 to 182
        rts

take_gem:
        lda gem_x
        sta spr_x
        lda gem_y
        sta spr_y
        lda frame
        and #16
        lsr a
        lsr a
        clc
        adc #GEM
        sta spr_tile
        lda #1
        sta spr_attr
        jsr draw_meta
        lda hero_x
        clc
        adc #14
        sec
        sbc gem_x
        cmp #29
        bcs @done
        lda hero_y
        clc
        adc #14
        sec
        sbc gem_y
        cmp #29
        bcs @done
        ldx #TONE_PICKUP
        jsr play_tone
        jsr place_gem
        lda gems
        jsr add_one
        sta gems
        cmp #$99
        bne @count
        inc won
@count: dec combo
        bne @done
        lda #5
        sta combo
        lda level
        cmp #7
        bcs @done
        inc level
        ldx orbs
        cpx #ORBS
        bcs @done
        jsr place_orb
        inc orbs
        lda safe
        cmp #40
        bcs @done
        lda #40         ; the new orb may appear on top of the hero
        sta safe
@done:  rts

; ------------------------------------------------------------------- orbs

place_orbs:
        ldx orbs
        dex
@next:  jsr place_orb
        dex
        bpl @next
        rts

; Starts orb X near a corner.
place_orb:
        jsr random
        sta orb_xf,x
        and #31
        clc
        adc #MIN_X
        sta orb_x,x
        jsr random
        sta orb_yf,x
        and #31
        clc
        adc #MIN_Y
        sta orb_y,x
        jsr random
        and #127
        sta orb_dx,x
        jsr random
        and #127
        sta orb_dy,x
        txa
        and #3
        sta orb_way,x
        and #1
        beq @down
        lda #240
        sec
        sbc orb_x,x
        sta orb_x,x
@down:  lda orb_way,x
        and #2
        beq @done
        lda #246
        sec
        sbc orb_y,x
        sta orb_y,x
@done:  rts

move_orbs:
        lda level
        asl a
        asl a
        asl a
        asl a
        sta step        ; 16/256 dot per level
        ldx orbs
        dex
@orb:   lda orb_dx,x
        clc
        adc step
        sta tmp
        lda orb_way,x
        and #1
        bne @left
        lda orb_xf,x
        clc
        adc tmp
        sta orb_xf,x
        lda orb_x,x
        adc #1
        sta orb_x,x
        cmp #MAX_X
        bcc @y
        bcs @turn_x
@left:  lda orb_xf,x
        sec
        sbc tmp
        sta orb_xf,x
        lda orb_x,x
        sbc #1
        sta orb_x,x
        cmp #MIN_X
        bcs @y
@turn_x:
        lda orb_way,x
        eor #1
        sta orb_way,x
@y:     lda orb_dy,x
        clc
        adc step
        sta tmp
        lda orb_way,x
        and #2
        bne @up
        lda orb_yf,x
        clc
        adc tmp
        sta orb_yf,x
        lda orb_y,x
        adc #1
        sta orb_y,x
        cmp #MAX_Y
        bcc @next
        bcs @turn_y
@up:    lda orb_yf,x
        sec
        sbc tmp
        sta orb_yf,x
        lda orb_y,x
        sbc #1
        sta orb_y,x
        cmp #MIN_Y
        bcs @next
@turn_y:
        lda orb_way,x
        eor #2
        sta orb_way,x
@next:  dex
        bmi @done
        jmp @orb
@done:  rts

hit_orbs:
        lda safe
        ora dash
        bne @done
        ldx orbs
        dex
@orb:   lda hero_x
        clc
        adc #11
        sec
        sbc orb_x,x
        cmp #23
        bcs @next
        lda hero_y
        clc
        adc #11
        sec
        sbc orb_y,x
        cmp #23
        bcs @next
        lda #100
        sta safe
        dec hearts
        ldx #TONE_HURT
        jsr play_tone
        lda #$05
        ldx #$0b
        ldy #24
        jmp play_noise
@next:  dex
        bpl @orb
@done:  rts

; Draws the orbs in a different order each frame, so that a crowded line
; flickers instead of losing the same one all the time.
draw_orbs:
        lda frame
        and #7
        sta tmp+1
        lda #ORBS
        sta tmp+2
@next:  lda tmp+1
        clc
        adc #3
        and #7
        sta tmp+1
        tax
        cpx orbs
        bcs @skip
        lda orb_x,x
        sta spr_x
        lda orb_y,x
        sta spr_y
        txa
        and #1
        clc
        adc #2
        ora depth
        sta spr_attr
        txa
        asl a
        asl a
        adc frame
        and #8
        lsr a
        clc
        adc #ORB
        sta spr_tile
        jsr draw_meta
@skip:  dec tmp+2
        bne @next
        rts

; ------------------------------------------------------------------- data

side_columns:  .byte $a0, $a1, $be, $bf
trail_age:     .byte 2, 4, 6
dash_marks:    .byte 36, 24, 12, 0
wall_colors:   .byte $24, $25, $26, $25, $24, $23, $22, $23
prompt_colors: .byte $30, $3a, $2a, $1a, $2a, $3a, $30, $30

palette:
        .byte $0f, $30, $2c, $11
        .byte $0f, $24, $14, $04
        .byte $0f, $3c, $2c, $1c
        .byte $0f, $2a, $1a, $01
        .byte $0f, $30, $21, $2c
        .byte $0f, $30, $2a, $1a
        .byte $0f, $37, $26, $16
        .byte $0f, $35, $24, $14

title_page:
        .byte $20, $ec
        .bigtop "NEON"
        .byte 0, $21, $0c
        .bigbot "NEON"
        .byte 0, $21, $4a
        .bigtop "DODGER"
        .byte 0, $21, $6a
        .bigbot "DODGER"
        .byte 0, $21, $ab
        .bigtop "ARENA"
        .byte 0, $21, $cb
        .bigbot "ARENA"
        .byte 0, $22, $4b
        .text "PUSH START"
        .byte 0, $22, $c7
        .text "D-PAD MOVE  A DASH"
        .byte 0, $23, $46
        .text "2027 YASSIN SOLIMAN"
        .byte 0, $23, $c8, $a0, $a0, $a0, $a0, $a0, $a0, $a0, $a0
        .byte $5a, $5a, $5a, $5a, $5a, $5a, $5a, $5a
        .byte $aa, $aa, $aa, $aa, $aa, $aa, $aa, $aa
        .byte $ff, $ff, $ff, $ff, $ff, $ff, $ff, $ff, 0, 0

arena_page:
        .byte $20, $22
        .text "GEMS"
        .byte 0, $20, $2a
        .text "LEVEL"
        .byte 0, $20, $37
        .text "BEST"
        .byte 0, $20, $6a
        .text "DASH"
        ; walls in palette 1, hearts and dash in palettes 1 and 2
        .byte 0, $23, $c0, $50, $50, $a0, $a0, $a0, $a0, $50, $50
        .byte $15, $05, $05, $05, $05, $05, $05, $45, 0
        .byte $23, $d0, $11, 0, $23, $d7, $44, 0
        .byte $23, $d8, $11, 0, $23, $df, $44, 0
        .byte $23, $e0, $11, 0, $23, $e7, $44, 0
        .byte $23, $e8, $11, 0, $23, $ef, $44, 0
        .byte $23, $f0, $51, $50, $50, $50, $50, $50, $50, $54, 0, 0

over_page:
        .byte $21, $4b
        .text "GAME OVER!"
        .byte 0, $22, $0c
        .text "GEMS"
        .byte 0, $22, $4c
        .text "BEST"
        .byte 0, $22, $cb
        .text "PUSH START"
        .byte 0, $23, $d0, $55, $55, $55, $55, $55, $55, $55, $55, 0
        .byte $23, $e8, $ff, $ff, $ff, $ff, $ff, $ff, $ff, $ff, 0, 0

won_page:
        .byte $21, $48
        .text "ARENA MASTERED!"
        .byte 0, $22, $0c
        .text "GEMS"
        .byte 0, $22, $4c
        .text "BEST"
        .byte 0, $22, $cb
        .text "PUSH START"
        .byte 0, $23, $d0, $aa, $aa, $aa, $aa, $aa, $aa, $aa, $aa, 0
        .byte $23, $e8, $ff, $ff, $ff, $ff, $ff, $ff, $ff, $ff, 0, 0

title_song:
        .byte 8, 32, $46, $18
        .word title_lead, title_bass, title_drums
title_lead:
        .notes "A4 . C5 . E5 . C5 . G4 . B4 . D5 . B4 ."
        .notes "F4 . A4 . C5 . A4 . E4 . G#4 . B4 . D5 ."
title_bass:
        .notes "A2 . . A2 . . A2 . G2 . . G2 . . G2 ."
        .notes "F2 . . F2 . . F2 . E2 . . E2 . E2 E3 ."
title_drums:
        .byte 1,0,3,0,1,0,3,0, 1,0,3,0,1,0,3,0
        .byte 1,0,3,0,1,0,3,0, 1,0,3,0,1,0,3,3

arena_song:
        .byte 6, 64, $43, $16
        .word arena_lead, arena_bass, arena_drums
arena_lead:
        .notes "A4 . . . . . E5 . D5 . C5 . . . B4 ."
        .notes "C5 . . . . . A4 . . . . . G4 . A4 ."
        .notes "F4 . . . . . C5 . B4 . A4 . . . F4 ."
        .notes "E4 . G#4 . B4 . D5 . . . C5 . B4 . G#4 ."
arena_bass:
        .notes "A2 . A3 A2 . A2 A3 . A2 . A3 . G2 . G#2 ."
        .notes "A2 . A3 A2 . A2 A3 . C3 . C4 . B2 . G2 ."
        .notes "F2 . F3 F2 . F2 F3 . F2 . F3 . D2 . D#2 ."
        .notes "E2 . E3 E2 . E2 E3 . E2 . E3 . G#2 . B2 ."
arena_drums:
        .byte 1,0,3,3,2,0,3,0, 1,0,3,1,2,0,3,0
        .byte 1,0,3,3,2,0,3,0, 1,0,3,1,2,0,3,3
        .byte 1,0,3,3,2,0,3,0, 1,0,3,1,2,0,3,0
        .byte 1,0,3,3,2,0,3,0, 1,0,2,1,2,0,2,2

        .vectors nmi, reset, irq
