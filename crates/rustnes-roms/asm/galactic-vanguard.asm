; GALACTIC VANGUARD: a vertical space shooter.
; D-pad flies, A fires, START pauses. Save the galaxy with 99 hits.
;
; The status lines live in nametable 1 and the stars in nametable 0. Sprite 0
; marks the line where the picture changes from one to the other.

SHOTS     = 4
FOES      = 6
BOLTS     = 4
STREAKS   = 6
MAX_SHIELDS = 5
KIND_DART = 1
KIND_GUNNER = 3
BURNING   = $80         ; foe_kind of a wreck, plus the frames it has left
SPLIT_X   = 200         ; puts the end of the split into the blanking

.zp
star_y:     .res 1
ship_x:     .res 1
ship_y:     .res 1
cooldown:   .res 1
safe:       .res 1      ; frames for which the ship cannot be hit
shields:    .res 1
dead:       .res 1
score:      .res 1      ; packed decimal, like wave
wave:       .res 1
threat:     .res 1      ; 0 to 7: difficulty
squad_kind: .res 1
squad_left: .res 1
squad_wait: .res 1
squad_x:    .res 1
squads:     .res 1
bounty:     .res 1      ; hits until the next shield capsule
drop_x:     .res 1
drop_y:     .res 1      ; 0: no capsule
best:       .res 1
won:        .res 1

.ram
shot_x:     .res SHOTS
shot_y:     .res SHOTS  ; 0: free
foe_kind:   .res FOES   ; 0: free
foe_base:   .res FOES   ; centre of the swoop
foe_x:      .res FOES
foe_y:      .res FOES
foe_phase:  .res FOES
bolt_x:     .res BOLTS
bolt_y:     .res BOLTS  ; 0: free

.code
main:
title:
        lda #<title_page
        ldx #>title_page
        jsr draw_page
        lda #<title_song
        sta ptr
        lda #>title_song
        sta ptr+1
        jsr start_song
        jsr screen_on
@loop:  lda #0
        sta oam_pos
        ; the ship hovers above the prompt
        lda frame
        and #63
        tay
        lda swoop,y
        cmp #$80
        ror a
        cmp #$80
        ror a
        clc
        adc #164
        sta ship_y
        lda #120
        sta ship_x
        lda #0
        sta safe
        jsr draw_ship
        ; three foes drift below the title
        ldx #2
@foe:   stx tmp
        txa
        asl a
        asl a
        asl a
        clc
        adc frame
        and #63
        tay
        lda swoop,y
        clc
        adc foe_columns,x
        sta spr_x
        lda #124
        sta spr_y
        lda foe_tile,x
        sta spr_tile
        lda foe_attr,x
        sta spr_attr
        jsr draw_meta
        ldx tmp
        dex
        bpl @foe
        jsr blink_prompt
        jsr hide_rest
        jsr wait_frame
        lda pad_new
        and #START|A_BUTTON
        beq @loop
        lda frame
        ora #1
        eor rng
        sta rng         ; the moment of the start seeds the game
        ldx #TONE_START
        jsr play_tone

; ------------------------------------------------------------------- game

        jsr start_game
play:
        inc star_y
        lda star_y
        cmp #240
        bne @stars
        lda #0
        sta star_y
@stars: lda #0
        sta oam_pos
        lda #31
        sta spr_y
        lda #SPLIT_X
        sta spr_x
        lda #SPLIT
        sta spr_tile
        lda #$20
        sta spr_attr
        jsr draw_sprite
        jsr move_ship
        jsr draw_ship
        jsr move_shots
        jsr launch
        jsr move_foes
        jsr move_bolts
        jsr move_capsule
        jsr draw_streaks
        jsr draw_status
        jsr hide_rest
        jsr show_frame
        lda dead
        ora won
        bne finish
        lda pad_new
        and #START
        beq play
; Paused: the picture stands still until START is pressed again.
        jsr stop_song
@wait:  jsr show_frame
        lda pad_new
        and #START
        beq @wait
        lda #1
        sta music_on
        bne play

finish:
        jsr stop_song
        lda score
        cmp best
        bcc @keep
        sta best
@keep:  lda dead
        beq @ring
        ldx #0          ; the ship, sprites 1 to 4, goes up in flames
        ldy #BOOM
@burn:  tya
        sta oam+5,x
        lda #2
        sta oam+6,x
        iny
        inx
        inx
        inx
        inx
        cpx #16
        bne @burn
@ring:  ldy #50         ; let the last explosion ring out
@hold:  tya
        pha
        jsr show_frame
        pla
        tay
        dey
        bne @hold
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
        lda score
        jsr queue_number
        lda #$53
        sta ptr
        lda best
        jsr queue_number
        jsr screen_on
@loop:  jsr blink_prompt
        jsr wait_frame
        lda pad_new
        and #START|A_BUTTON
        beq @loop
        jmp title

; Draws the page whose list is at A (low), X (high) on a field of stars.
draw_page:
        pha
        txa
        pha
        jsr stop_song
        jsr screen_off
        jsr draw_stars
        ldx #$20
        lda #0
        jsr fill_palettes
        pla
        sta ptr+1
        pla
        sta ptr
        jsr draw_list
        lda #<palette
        sta ptr
        lda #>palette
        sta ptr+1
        jmp load_palette

; Pulses the colour of palette 3, which the prompts use.
blink_prompt:
        lda #$3f
        sta ptr+1
        lda #$0d
        sta ptr
        lda frame
        lsr a
        lsr a
        lsr a
        and #3
        tay
        lda prompt_colors,y
        jmp queue_tile

draw_stars:
        bit PPUSTATUS
        lda #$20
        sta PPUADDR
        ldx #0
        stx PPUADDR
        ldy #4
@next:  jsr random
        and #63
        cmp #4
        bcs @empty
        adc #STAR
        bne @put
@empty: lda #0
@put:   sta PPUDATA
        inx
        bne @next
        dey
        bne @next
        rts

start_game:
        jsr stop_song
        jsr screen_off
        jsr draw_stars
        ldx #64         ; the stars vary in colour
        lda #$23
        sta PPUADDR
        lda #$c0
        sta PPUADDR
@tint:  jsr random
        sta PPUDATA
        dex
        bne @tint
        ldx #$24
        lda #0
        jsr fill_screen
        ldx #$24
        lda #0
        jsr fill_palettes
        lda #<status_page
        sta ptr
        lda #>status_page
        sta ptr+1
        jsr draw_list
        lda #$24
        sta PPUADDR
        lda #$80
        sta PPUADDR
        lda #LINE
        ldx #32
        jsr repeat
        lda #<palette
        sta ptr
        lda #>palette
        sta ptr+1
        jsr load_palette

        ldx #bolt_y+BOLTS-shot_x-1
        lda #0
@clear: sta shot_x,x
        dex
        bpl @clear
        sta score
        sta threat
        sta squad_left
        sta squads
        sta drop_y
        sta dead
        sta won
        sta star_y
        sta cooldown
        lda #1
        sta wave
        lda #60
        sta squad_wait
        sta safe
        lda #3
        sta shields
        lda #6
        sta bounty
        lda #120
        sta ship_x
        lda #190
        sta ship_y
        lda #<battle_song
        sta ptr
        lda #>battle_song
        sta ptr+1
        jsr start_song
        lda #CTRL_ON|1
        sta ctrl
        jmp screen_on

; Shows the frame, then switches from the status lines to the stars.
show_frame:
        jsr wait_frame
        lda #239
        sec
        sbc star_y
        tax             ; line of the star field
        and #$f8
        asl a
        asl a
        tay
        lda #0
@old:   bit PPUSTATUS   ; the hit of the previous picture
        bvs @old
@hit:   bit PPUSTATUS
        bvc @hit
        sta PPUADDR
        stx PPUSCROLL
        sta PPUSCROLL
        sty PPUADDR
        rts

; ------------------------------------------------------------------- ship

move_ship:
        lda pad
        and #LEFT
        beq @right
        lda ship_x
        cmp #10
        bcc @right
        sbc #2
        sta ship_x
@right: lda pad
        and #RIGHT
        beq @up
        lda ship_x
        cmp #230
        bcs @up
        adc #2
        sta ship_x
@up:    lda pad
        and #UP
        beq @down
        lda ship_y
        cmp #60
        bcc @down
        sbc #2
        sta ship_y
@down:  lda pad
        and #DOWN
        beq @fire
        lda ship_y
        cmp #206
        bcs @fire
        adc #2
        sta ship_y
@fire:  lda safe
        beq @gun
        dec safe
@gun:   lda cooldown
        beq @ready
        dec cooldown
        rts
@ready: lda pad
        and #A_BUTTON
        beq @done
        ldx #SHOTS-1
@find:  lda shot_y,x
        beq @shoot
        dex
        bpl @find
@done:  rts
@shoot: lda ship_x
        clc
        adc #4
        sta shot_x,x
        lda ship_y
        sbc #5
        sta shot_y,x
        lda #9
        sta cooldown
        ldx #TONE_LASER
        jmp play_tone

draw_ship:
        lda ship_x
        sta spr_x
        lda ship_y
        sta spr_y
        lda #SHIP
        sta spr_tile
        lda #0
        sta spr_attr
        lda safe
        and #4
        beq @show
        lda #$f0        ; blink, but keep the sprite slots
        sta spr_y
@show:  jsr draw_meta
        lda spr_y
        cmp #$f0
        beq @flame
        clc
        adc #15
@flame: sta spr_y
        lda ship_x
        clc
        adc #4
        sta spr_x
        lda frame
        lsr a
        lsr a
        and #1
        clc
        adc #FLAME
        sta spr_tile
        lda #2
        sta spr_attr
        jmp draw_sprite

hurt_ship:
        lda safe
        bne @done
        lda #90
        sta safe
        ldx #TONE_HURT
        jsr play_tone
        dec shields
        bpl @done
        inc shields
        inc dead
        lda #$0f
        ldx #$0d
        ldy #60
        jmp play_noise
@done:  rts

; ------------------------------------------------------------------ shots

move_shots:
        lda #PLASMA
        sta spr_tile
        lda #0
        sta spr_attr
        ldx #SHOTS-1
@shot:  lda shot_y,x
        beq @next
        sec
        sbc #6
        cmp #40
        bcs @fly
        lda #0
        sta shot_y,x
        beq @next
@fly:   sta shot_y,x
        sta spr_y
        lda shot_x,x
        sta spr_x
        stx tmp
        jsr draw_sprite
        ldx tmp
        ldy #FOES-1
@foe:   lda foe_kind,y
        beq @miss
        bmi @miss
        lda shot_x,x
        clc
        adc #7
        sec
        sbc foe_x,y
        cmp #22
        bcs @miss
        lda shot_y,x
        clc
        adc #7
        sec
        sbc foe_y,y
        cmp #22
        bcs @miss
        lda #0
        sta shot_y,x
        jsr destroy
        jmp @next
@miss:  dey
        bpl @foe
@next:  dex
        bpl @shot
        rts

; Blows up foe Y and counts the hit. Keeps X.
destroy:
        lda #BURNING+15
        sta foe_kind,y
        stx tmp
        sty tmp+1
        lda score
        cmp #$99
        beq @sound
        jsr add_one
        sta score
        cmp #$99
        bne @sound
        inc won
@sound: dec bounty
        bne @noise
        lda #8
        sta bounty
        lda drop_y
        bne @noise
        ldy tmp+1
        lda foe_x,y
        sta drop_x
        lda foe_y,y
        ora #1
        sta drop_y
@noise: lda #$03
        ldx #$0a
        ldy #14
        jsr play_noise
        ldx tmp
        ldy tmp+1
        rts

; ------------------------------------------------------------------- foes

; Sends squadrons of four, one foe at a time.
launch:
        dec squad_wait
        bne @done
        lda squad_left
        bne @member
        lda #4
        sta squad_left
        ldx squad_kind
        inx
        cpx #KIND_GUNNER+1
        bcc @kind
        ldx #KIND_DART
@kind:  stx squad_kind
        jsr random
        and #127
        clc
        adc #56
        sta squad_x
@member:
        ldx #FOES-1
@find:  lda foe_kind,x
        beq @free
        dex
        bpl @find
        inc squad_wait  ; try again in the next frame
        rts
@free:  lda squad_kind
        sta foe_kind,x
        lda squad_x
        sta foe_base,x
        sta foe_x,x
        lda #34
        sta foe_y,x
        lda #0
        sta foe_phase,x
        lda #18
        sta squad_wait
        dec squad_left
        bne @done
        ldy threat
        lda squad_gaps,y
        sta squad_wait
        inc squads
        lda squads
        and #3
        bne @done
        lda wave        ; four squadrons make a wave
        cmp #$99
        beq @done
        jsr add_one
        sta wave
        ldy threat
        cpy #7
        bcs @done
        inc threat
@done:  rts

move_foes:
        ldx #FOES-1
@foe:   stx tmp
        lda foe_kind,x
        bne @alive
        jmp @next
@alive: bpl @fly
        ; a wreck burns out
        sec
        sbc #1
        sta foe_kind,x
        cmp #BURNING
        bne @burn
        lda #0
        sta foe_kind,x
        beq @skip
@burn:  ldy #BOOM
        and #8
        bne @flash
        ldy #BOOM2
@flash: sty spr_tile
        lda #2
        sta spr_attr
        jmp @draw
@skip:  jmp @next
@fly:   tay
        inc foe_phase,x
        lda foe_y,x
        clc
        adc foe_speed-1,y
        sta foe_y,x
        cmp #228
        bcc @swoop
        lda #0
        sta foe_kind,x
        beq @skip
@swoop: lda foe_phase,x
        cpy #KIND_DART
        bne @wide
        ; darts weave at twice the rate and half the width
        asl a
        and #63
        tay
        lda swoop,y
        cmp #$80
        ror a
        jmp @place
@wide:  and #63
        tay
        lda swoop,y
@place: clc
        adc foe_base,x
        sta foe_x,x
        ldy foe_kind,x
        lda foe_tile-1,y
        sta spr_tile
        lda foe_attr-1,y
        sta spr_attr
        cpy #KIND_GUNNER
        bne @touch
        lda foe_phase,x
        and #63
        cmp #40
        bne @touch
        jsr shoot_bolt
@touch: ldx tmp
        lda ship_x
        clc
        adc #11
        sec
        sbc foe_x,x
        cmp #23
        bcs @draw
        lda ship_y
        clc
        adc #11
        sec
        sbc foe_y,x
        cmp #23
        bcs @draw
        lda safe
        bne @draw
        lda #BURNING+15
        sta foe_kind,x
        jsr hurt_ship
@draw:  ldx tmp
        lda foe_x,x
        sta spr_x
        lda foe_y,x
        sta spr_y
        jsr draw_meta
@next:  ldx tmp
        dex
        bmi @done
        jmp @foe
@done:  rts

; Foe X drops a bolt.
shoot_bolt:
        ldy #BOLTS-1
@find:  lda bolt_y,y
        beq @free
        dey
        bpl @find
        rts
@free:  lda foe_x,x
        clc
        adc #4
        sta bolt_x,y
        lda foe_y,x
        adc #12
        sta bolt_y,y
        rts

move_bolts:
        lda #BOLT
        sta spr_tile
        lda #3
        sta spr_attr
        ldx #BOLTS-1
@bolt:  stx tmp
        lda bolt_y,x
        beq @next
        clc
        adc #3
        cmp #230
        bcc @fly
        lda #0
@fly:   sta bolt_y,x
        beq @next
        sta spr_y
        lda bolt_x,x
        sta spr_x
        jsr draw_sprite
        ldx tmp
        lda ship_x
        clc
        adc #11
        sec
        sbc bolt_x,x
        cmp #15
        bcs @next
        lda ship_y
        clc
        adc #11
        sec
        sbc bolt_y,x
        cmp #15
        bcs @next
        lda #0
        sta bolt_y,x
        jsr hurt_ship
@next:  ldx tmp
        dex
        bpl @bolt
        rts

move_capsule:
        lda drop_y
        beq @done
        clc
        adc #1
        cmp #228
        bcc @fall
        lda #0
        sta drop_y
@done:  rts
@fall:  sta drop_y
        sta spr_y
        lda drop_x
        sta spr_x
        lda #CAPSULE
        sta spr_tile
        lda #1
        sta spr_attr
        jsr draw_meta
        lda ship_x
        clc
        adc #14
        sec
        sbc drop_x
        cmp #29
        bcs @done
        lda ship_y
        clc
        adc #14
        sec
        sbc drop_y
        cmp #29
        bcs @done
        lda #0
        sta drop_y
        lda shields
        cmp #MAX_SHIELDS
        bcs @sound
        inc shields
@sound: ldx #TONE_PICKUP
        jmp play_tone

; Near stars, which pass faster than the background.
draw_streaks:
        lda #STREAK
        sta spr_tile
        lda #$20
        sta spr_attr
        ldx #STREAKS-1
@next:  stx tmp
        lda streak_x,x
        sta spr_x
        lda frame
        asl a
        asl a
        clc
        adc streak_y,x
        cmp #40
        bcs @show
        lda #$f8
@show:  sta spr_y
        jsr draw_sprite
        ldx tmp
        dex
        bpl @next
        rts

draw_status:
        lda #$24
        sta ptr+1
        lda #$28
        sta ptr
        lda score
        jsr queue_number
        lda #$32
        sta ptr
        lda wave
        jsr queue_number
        lda #$3c
        sta ptr
        lda best
        jsr queue_number
        ; one shield icon per frame is enough
        lda frame
        and #7
        cmp #MAX_SHIELDS
        bcs @done
        tay
        adc #$69
        sta ptr
        lda #0
        cpy shields
        bcs @put
        lda #SHIELD_ICON
@put:   jmp queue_tile
@done:  rts

; ------------------------------------------------------------------- data

swoop:        .sine 64, 40
squad_gaps:   .byte 90, 80, 70, 60, 50, 42, 36, 30
foe_speed:    .byte 2, 1, 1
foe_tile:     .byte DART, SAUCER, GUNNER
foe_attr:     .byte 2, 1, 3
foe_columns:  .byte 56, 120, 184
streak_x:     .byte 20, 68, 108, 150, 196, 236
streak_y:     .byte 10, 130, 60, 200, 90, 170
prompt_colors: .byte $37, $27, $17, $27

palette:
        .byte $0f, $30, $21, $11
        .byte $0f, $3c, $2c, $1c
        .byte $0f, $35, $25, $15
        .byte $0f, $37, $27, $17
        .byte $0f, $30, $21, $16
        .byte $0f, $3a, $2a, $30
        .byte $0f, $28, $16, $30
        .byte $0f, $34, $14, $25

title_page:
        .byte $21, $08
        .bigtop "GALACTIC"
        .byte 0, $21, $28
        .bigbot "GALACTIC"
        .byte 0, $21, $88
        .bigtop "VANGUARD"
        .byte 0, $21, $a8
        .bigbot "VANGUARD"
        .byte 0, $22, $4b
        .text "PUSH START"
        .byte 0, $23, $07
        .text "D-PAD FLY  A FIRE"
        .byte 0, $23, $46
        .text "2027 YASSIN SOLIMAN"
        .byte 0, $23, $d0, $55, $55, $55, $55, $55, $55, $55, $55
        .byte $aa, $aa, $aa, $aa, $aa, $aa, $aa, $aa
        .byte $ff, $ff, $ff, $ff, $ff, $ff, $ff, $ff, 0, 0

over_page:
        .byte $21, $4b
        .text "SHIP LOST!"
        .byte 0, $22, $0c
        .text "SCORE"
        .byte 0, $22, $4c
        .text "BEST"
        .byte 0, $22, $cb
        .text "PUSH START"
        .byte 0, $23, $d0, $aa, $aa, $aa, $aa, $aa, $aa, $aa, $aa, 0
        .byte $23, $e8, $ff, $ff, $ff, $ff, $ff, $ff, $ff, $ff, 0, 0

won_page:
        .byte $21, $49
        .text "GALAXY SAVED!"
        .byte 0, $22, $0c
        .text "SCORE"
        .byte 0, $22, $4c
        .text "BEST"
        .byte 0, $22, $cb
        .text "PUSH START"
        .byte 0, $23, $d0, $55, $55, $55, $55, $55, $55, $55, $55, 0
        .byte $23, $e8, $ff, $ff, $ff, $ff, $ff, $ff, $ff, $ff, 0, 0

status_page:
        .byte $24, $22
        .text "SCORE"
        .byte 0, $24, $2d
        .text "WAVE"
        .byte 0, $24, $37
        .text "BEST"
        .byte 0, $24, $62
        .text "SHIELD"
        .byte 0, $27, $c0, $50, $50, $50, $50, $50, $50, $50, $50
        .byte $05, $05, $05, $05, $05, $05, $05, $05, 0, 0

title_song:
        .byte 9, 32, $88, $20
        .word title_lead, title_bass, title_drums
title_lead:
        .notes "E4 B4 E5 B4 G4 B4 E5 . C4 G4 C5 G4 E4 G4 C5 ."
        .notes "D4 A4 D5 A4 F#4 A4 D5 . B3 F#4 B4 D#5 F#5 . D#5 ."
title_bass:
        .notes "E2 . . . . . E2 . C2 . . . . . C2 ."
        .notes "D2 . . . . . D2 . B1 . . . B1 . . ."
title_drums:
        .byte 0,0,3,0,0,0,3,0, 0,0,3,0,0,0,3,0
        .byte 0,0,3,0,0,0,3,0, 0,0,3,0,3,0,3,3

battle_song:
        .byte 7, 64, $85, $14
        .word battle_lead, battle_bass, battle_drums
battle_lead:
        .notes "E4 . . G4 . . B4 . A4 . G4 . F#4 . G4 ."
        .notes "E4 . . G4 . . C5 . B4 . A4 . G4 . A4 ."
        .notes "F#4 . . A4 . . D5 . C5 . B4 . A4 . F#4 ."
        .notes "B4 . . . D#5 . . . F#5 . . . B4 . A4 ."
battle_bass:
        .notes "E2 . E2 E3 . E2 E2 . E2 . E2 E3 . E2 D2 ."
        .notes "C2 . C2 C3 . C2 C2 . C2 . C2 C3 . C2 E2 ."
        .notes "D2 . D2 D3 . D2 D2 . D2 . D2 D3 . D2 C2 ."
        .notes "B1 . B1 B2 . B1 B1 . D#2 . D#2 D#3 . F#2 B2 ."
battle_drums:
        .byte 1,0,3,0,2,0,3,0, 1,1,3,0,2,0,3,3
        .byte 1,0,3,0,2,0,3,0, 1,1,3,0,2,0,3,3
        .byte 1,0,3,0,2,0,3,0, 1,1,3,0,2,0,3,3
        .byte 1,0,3,0,2,0,3,0, 1,0,2,0,2,2,2,2

        .vectors nmi, reset, irq
