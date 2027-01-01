; 2A03 CHIPTUNE & SPRITE STUDIO: an instrument for the sound chip.
;
; A       pulse arpeggio with an echo on the second pulse channel
; B       triangle bass
; SELECT  noise crash
; START   drum machine on and off
; left and right: note; up and down: chord
;
; Sprite 0 separates the status lines in the lower nametable from the
; scrolling pattern in the upper one.

DANCERS   = 10
CHORDS    = 6
SCALE_TOP = 21          ; last index in the scale
SPLIT_X   = 200

.zp
note_at:    .res 1      ; index in the scale
chord:      .res 1
arp_step:   .res 1
arp_wait:   .res 1
echo:       .res 4      ; notes on their way to pulse 2
echo_at:    .res 1
beat:       .res 1      ; whether the drum machine runs
bass_on:    .res 1
angle_x:    .res 1
angle_y:    .res 1
spread:     .res 1
depth:      .res 1      ; sprite attributes that all dancers share
pattern_x:  .res 1
last_row:   .res 1
dancer:     .res 1
count:      .res 1
hop:        .res 1      ; frames that the dancers stay in the air
levels:     .res 4      ; meters: pulse 1, pulse 2, triangle, noise

.code
main:
        jsr screen_off
        jsr draw_studio
        lda #$20        ; black out rows 4 to 27 for the text
        ldx #$80
        ldy #0
        jsr blank
        jsr repeat      ; X is 0 again: 256 more
        jsr repeat
        lda #$23
        ldx #$c8
        ldy #48
        jsr blank
        lda #$20
        sta depth
        lda #<title_page
        sta ptr
        lda #>title_page
        sta ptr+1
        jsr draw_list
        lda #7
        sta note_at
        lda #<demo_song
        sta ptr
        lda #>demo_song
        sta ptr+1
        jsr start_song
        jsr screen_on
@loop:  lda #0
        sta oam_pos
        lda #1
        jsr dance
        jsr hide_rest
        jsr wait_frame
        lda pad_new
        and #START|A_BUTTON
        beq @loop

; ----------------------------------------------------------------- studio

        jsr stop_song
        jsr screen_off
        jsr draw_studio
        lda #0
        sta oam_pos
        sta beat
        sta depth
        lda #CTRL_ON|2
        sta ctrl
        jsr show_note
        jsr show_chord
        jsr screen_on
studio:
        lda #0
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
        jsr choose
        jsr play_arp
        jsr play_bass
        jsr play_drums
        ldx #1          ; the dancers hurry while an arpeggio plays
        lda pad
        and #A_BUTTON
        beq @slow
        ldx #3
@slow:  txa
        jsr dance
        jsr draw_meter
        jsr hide_rest
        jsr wait_frame

        ; the pattern moves diagonally, faster with the drums
        inc pattern_x
        lda beat
        beq @steady
        inc pattern_x
@steady:        lda frame       ; up and down it can only sway: the rows below the
        lsr a           ; picture belong to the other nametable
        lsr a
        and #63
        tay
        lda sway,y
        clc
        adc #12
        tax
        and #$f8
        asl a
        asl a
        sta tmp
        lda pattern_x
        lsr a
        lsr a
        lsr a
        ora tmp
        tay
        lda #0
@old:   bit PPUSTATUS
        bvs @old
@hit:   bit PPUSTATUS
        bvc @hit
        sta PPUADDR
        stx PPUSCROLL
        lda pattern_x
        sta PPUSCROLL
        sty PPUADDR
        jmp studio

; Writes Y zeros to video address A (high), X (low).
blank:
        sta PPUADDR
        stx PPUADDR
        tya
        tax
        lda #0
        jmp repeat

; Draws both nametables and loads the colours.
draw_studio:
        ldx #$20
        jsr @weave
        ldx #$28
        jsr @weave
        lda #$28
        sta PPUADDR
        lda #$00
        sta PPUADDR
        ldx #128
        jsr repeat
        lda #LINE
        ldx #32
        jsr repeat
        lda #$2b
        sta PPUADDR
        lda #$c0
        sta PPUADDR
        lda #$50
        ldx #8
        jsr repeat
        lda #$05
        ldx #8
        jsr repeat
        lda #<status_page
        sta ptr
        lda #>status_page
        sta ptr+1
        jsr draw_list
        lda #<palette
        sta ptr
        lda #>palette
        sta ptr+1
        jmp load_palette
@weave: bit PPUSTATUS
        stx PPUADDR
        ldy #0
        sty PPUADDR
@row:   ldx #32
@tile:  txa
        eor #3
        clc
        adc #1
        and #3
        sta tmp
        tya
        and #3
        asl a
        asl a
        ora tmp
        clc
        adc #WEAVE0
        sta PPUDATA
        dex
        bne @tile
        iny
        cpy #30
        bne @row
        lda #%11100110
        ldx #64
        jsr repeat
        lda #0
        rts

; Note and chord selection.
choose:
        lda pad_new
        and #RIGHT
        beq @left
        lda note_at
        cmp #SCALE_TOP
        bcs @left
        inc note_at
        jsr show_note
@left:  lda pad_new
        and #LEFT
        beq @up
        lda note_at
        beq @up
        dec note_at
        jsr show_note
@up:    lda pad_new
        and #UP
        beq @down
        ldx chord
        inx
        cpx #CHORDS
        bcc @set
        ldx #0
@set:   stx chord
        jsr show_chord
@down:  lda pad_new
        and #DOWN
        beq @done
        ldx chord
        dex
        bpl @store
        ldx #CHORDS-1
@store: stx chord
        jsr show_chord
@done:  rts

; Number of the chosen note, from 1.
chosen_note:
        ldx note_at
        lda scale,x
        rts

show_note:
        jsr chosen_note
        clc
        adc #8          ; from A to C
        ldx #'1'
@octave:
        cmp #12
        bcc @name
        sbc #12
        inx
        bne @octave
@name:  stx tmp
        tax
        lda #$28
        sta ptr+1
        lda #$27
        sta ptr
        txa
        pha
        lda note_letters,x
        jsr queue_tile
        inc ptr
        pla
        tax
        lda note_sharps,x
        jsr queue_tile
        inc ptr
        lda tmp
        jmp queue_tile

show_chord:
        lda #$28
        sta ptr+1
        lda #$32
        sta ptr
        lda chord
        asl a
        asl a
        tay
        lda #4
        sta tmp
@next:  tya
        pha
        lda chord_names,y
        jsr queue_tile
        inc ptr
        pla
        tay
        iny
        dec tmp
        bne @next
        rts

; ------------------------------------------------------------------ sound

; While A is held, steps through the chord on pulse 1. Pulse 2 repeats each
; note three steps later and quieter.
play_arp:
        lda arp_wait
        beq @due
        dec arp_wait
        rts
@due:   lda #4
        sta arp_wait
        lda pad
        and #A_BUTTON
        bne @play
        sta arp_step
        tax             ; no note, but the echo goes on
        beq @echo
@play:  jsr chosen_note
        sta tmp
        lda chord
        asl a
        asl a
        ora arp_step
        tay
        lda chords,y
        clc
        adc tmp
        tax
        lda arp_step
        clc
        adc #1
        and #3
        sta arp_step
        lda #$83
        sta $4000
        lda #$08
        sta $4001
        lda periods-1,x
        sta $4002
        lda periods+62,x
        ora #$08
        sta $4003
        lda #15
        sta levels
@echo:  ldy echo_at
        txa
        ldx echo,y      ; the note from three steps ago
        sta echo,y
        iny
        cpy #3
        bne @at
        ldy #0
@at:    sty echo_at
        txa
        beq @done
        lda #$55
        sta $4004
        lda #$08
        sta $4005
        lda periods-1,x
        sta $4006
        lda periods+62,x
        ora #$08
        sta $4007
        lda #8
        sta levels+1
@done:  rts

; Holds a triangle note two octaves below while B is down.
play_bass:
        lda pad
        and #B_BUTTON
        beq @off
        jsr chosen_note
@low:   cmp #25         ; the lowest octaves are bass enough
        bcc @start
        sbc #12
        bne @low
@start: cmp bass_on
        beq @hold
        sta bass_on
        tax
        lda #$ff
        sta $4008
        lda periods-1,x
        sta $400a
        lda periods+62,x
        ora #$08
        sta $400b
@hold:  lda #15
        sta levels+2
        rts
@off:   cmp bass_on
        beq @done
        sta bass_on
        lda #$80
        sta $4008
@done:  rts

play_drums:
        lda pad_new
        and #SELECT
        beq @beat
        lda #$05
        ldx #$04
        ldy #16
        jsr play_noise
        lda #15
        sta levels+3
        lda #12
        sta hop
@beat:  lda pad_new
        and #START
        beq @meter
        lda beat
        eor #1
        sta beat
        beq @stop
        lda #<beat_song
        sta ptr
        lda #>beat_song
        sta ptr+1
        jsr start_song
        jmp @meter
@stop:  sta music_on
@meter: lda row         ; the driver has played a row: was it a drum?
        cmp last_row
        beq @done
        sta last_row
        lda beat
        beq @done
        ldy row
        dey
        bpl @drum
        ldy #15
@drum:  lda beat_drums,y
        beq @done
        tax
        lda drum_levels-1,x
        sta levels+3
        cpx #1
        bne @done
        lda #8          ; the dancers hop on the kick
        sta hop
@done:  rts

; Updates one of the four meters, each of them every fourth frame.
draw_meter:
        ldx #3
@fall:  lda levels,x
        beq @next
        lda frame
        and #1
        beq @next
        dec levels,x
@next:  dex
        bpl @fall
        lda frame
        and #3
        tax
        lda #$28
        sta ptr+1
        lda meter_at,x
        sta ptr
        lda levels,x
        clc
        adc #3
        lsr a
        lsr a
        sta tmp         ; lit blocks
        ldy #0
@block: lda #METER
        cpy tmp
        bcc @put
        lda #METER_OFF
@put:   sty tmp+1
        jsr queue_tile
        inc ptr
        ldy tmp+1
        iny
        cpy #4
        bne @block
        rts

; ---------------------------------------------------------------- dancers

; Moves the dancers along a Lissajous figure by A steps and draws them.
dance:
        sta tmp
        clc
        adc angle_x
        sta angle_x
        lda frame
        lsr a
        bcc @even
        lda tmp
        clc
        adc angle_y
        sta angle_y
@even:  lda hop
        beq @start
        dec hop
@start: lda #DANCERS-1
        sta dancer
@next:  ldx dancer
        lda dancer_angle,x
        clc
        adc angle_x
        tay
        lda swing_x,y
        clc
        adc #120
        sta spr_x
        lda dancer_angle,x
        asl a
        adc angle_y
        tay
        lda swing_y,y
        clc
        adc #124
        ldy hop
        sec
        sbc hop_height,y
        sta spr_y
        txa
        and #3
        ora depth
        sta spr_attr
        ldy dancer_kind,x
        lda frame
        and #16
        beq @pose
        iny
@pose:  lda poses,y
        sta spr_tile
        jsr draw_meta
        dec dancer
        bpl @next
        rts

; ------------------------------------------------------------------- data

swing_x:       .sine 256, 96
swing_y:       .sine 256, 72
sway:          .sine 64, 12
dancer_angle:  .byte 0, 26, 51, 77, 102, 128, 154, 179, 205, 230
dancer_kind:   .byte 0, 2, 4, 0, 2, 4, 0, 2, 4, 0
poses:         .byte BUDDY, BUDDY2, NOTE, NOTE, STAR, STAR
hop_height:    .byte 0, 3, 6, 8, 9, 9, 8, 6, 3, 3, 3, 2, 1

; C major over three octaves, as note numbers from C2
scale:         .byte 4, 6, 8, 9, 11, 13, 15
               .byte 16, 18, 20, 21, 23, 25, 27
               .byte 28, 30, 32, 33, 35, 37, 39, 40
chords:        .byte 0, 4, 7, 12, 0, 3, 7, 12, 0, 5, 7, 12
               .byte 0, 4, 7, 11, 0, 3, 6, 9, 0, 12, 0, 12
chord_names:   .text "MAJ MIN SUS4MAJ7DIM OCT "
note_letters:  .text "CCDDEFFGGAAB"
note_sharps:   .text "-#-#--#-#-#-"
meter_at:      .byte $64, $6b, $72, $79
drum_levels:   .byte 15, 12, 5

palette:
        .byte $0f, $30, $2c, $13
        .byte $0f, $2c, $1c, $02
        .byte $0f, $24, $14, $03
        .byte $0f, $28, $18, $06
        .byte $0f, $30, $2a, $0f
        .byte $0f, $30, $25, $0f
        .byte $0f, $30, $21, $0f
        .byte $0f, $30, $28, $0f

status_page:
        .byte $28, $22
        .text "NOTE"
        .byte 0, $28, $2c
        .text "CHORD"
        .byte 0, $28, $62
        .text "P1"
        .byte 0, $28, $69
        .text "P2"
        .byte 0, $28, $70
        .text "TR"
        .byte 0, $28, $77
        .text "NO"
        .byte 0, 0

title_page:
        .byte $20, $ac
        .bigtop "2A03"
        .byte 0, $20, $cc
        .bigbot "2A03"
        .byte 0, $21, $0a
        .bigtop "STUDIO"
        .byte 0, $21, $2a
        .bigbot "STUDIO"
        .byte 0, $21, $a5
        .text "A       PULSE ARPEGGIO"
        .byte 0, $21, $e5
        .text "B       TRIANGLE BASS"
        .byte 0, $22, $25
        .text "SELECT  NOISE CRASH"
        .byte 0, $22, $65
        .text "START   DRUM MACHINE"
        .byte 0, $22, $a5
        .text "D-PAD   NOTE + CHORD"
        .byte 0, $23, $2b
        .text "PUSH START"
        .byte 0, 0

demo_song:
        .byte 8, 32, $46, $18
        .word demo_lead, demo_bass, demo_drums
demo_lead:
        .notes "C4 E4 G4 C5 . G4 E4 . A3 C4 E4 A4 . E4 C4 ."
        .notes "F4 A4 C5 F5 . C5 A4 . G4 B4 D5 G5 . D5 B4 ."
demo_bass:
        .notes "C2 . . C3 . . C2 . A2 . . A3 . . A2 ."
        .notes "F2 . . F3 . . F2 . G2 . . G3 . . B2 ."
demo_drums:
        .byte 1,0,3,0,2,0,3,0, 1,0,3,1,2,0,3,0
        .byte 1,0,3,0,2,0,3,0, 1,0,3,1,2,0,2,3
beat_song:
        .byte 7, 16, $30, $00
        .word no_notes, no_notes, beat_drums
no_notes:
        .byte 0,0,0,0,0,0,0,0, 0,0,0,0,0,0,0,0
beat_drums:
        .byte 1,0,3,0,2,0,3,1, 0,1,3,0,2,0,3,3

        .vectors nmi, reset, irq
