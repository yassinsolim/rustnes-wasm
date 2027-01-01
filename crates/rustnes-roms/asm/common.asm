; Shared by all three cartridges: start-up, NMI, controller, video queue,
; sprites, random numbers and the sound driver.
;
; A frame: the game fills the sprite buffer and the video queue, then calls
; wait_frame. The NMI copies both to the PPU, sets the scroll position and
; plays the music.

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
OAMADDR   = $2003
PPUSCROLL = $2005
PPUADDR   = $2006
PPUDATA   = $2007
OAMDMA    = $4014
SNDCHN    = $4015
JOY1      = $4016

; Bits of pad, pad_new
A_BUTTON  = $80
B_BUTTON  = $40
SELECT    = $20
START     = $10
UP        = $08
DOWN      = $04
LEFT      = $02
RIGHT     = $01

CTRL_ON   = $88         ; NMI, sprites from the second pattern table
MASK_ON   = $1e

oam       = $0200

.zp
frame:      .res 1
nmi_ready:  .res 1      ; 1: buffers are complete, the NMI sets it back to 0
ctrl:       .res 1
mask:       .res 1
scroll_x:   .res 1
scroll_y:   .res 1
pad:        .res 1
pad_new:    .res 1      ; buttons that went down in this frame
rng:        .res 2
ptr:        .res 2
tmp:        .res 4
queue_len:  .res 1
oam_pos:    .res 1
spr_x:      .res 1
spr_y:      .res 1
spr_tile:   .res 1
spr_attr:   .res 1

; The first ten bytes are a copy of the song's header.
tempo:      .res 1      ; frames per row
song_len:   .res 1      ; rows
lead_tone:  .res 1      ; duty and envelope
bass_gate:  .res 1      ; how long a bass note sounds
lead_ptr:   .res 2
bass_ptr:   .res 2
drum_ptr:   .res 2
music_on:   .res 1
row:        .res 1
row_timer:  .res 1
noise_hold: .res 1      ; frames for which an effect keeps the drums quiet
bass_hold:  .res 1      ; nonzero: the game plays the triangle itself

.ram
queue:      .res 128    ; runs of address high, low, count, bytes; then 0

.code
reset:
        sei
        cld
        ldx #$40
        stx $4017       ; no frame interrupts
        ldx #$ff
        txs
        inx
        stx PPUCTRL
        stx PPUMASK
        stx $4010
        bit PPUSTATUS
@warm1: bit PPUSTATUS
        bpl @warm1
        txa
@clear: sta $0000,x
        sta $0100,x
        sta $0300,x
        sta $0400,x
        sta $0500,x
        sta $0600,x
        sta $0700,x
        inx
        bne @clear
        jsr hide_sprites
@warm2: bit PPUSTATUS
        bpl @warm2
        lda #$a5
        sta rng
        sta rng+1
        lda #$0f
        sta SNDCHN
        lda #CTRL_ON
        sta ctrl
        sta PPUCTRL
        jmp main

irq:    rti

nmi:
        pha
        txa
        pha
        tya
        pha
        inc frame
        lda nmi_ready
        beq @late
        lda #0
        sta OAMADDR
        lda #>oam
        sta OAMDMA
        jsr flush_queue
        lda #0
        sta nmi_ready
        lda mask
        sta PPUMASK
@late:  lda mask
        beq @sound      ; the picture is off: a new screen is being drawn
        bit PPUSTATUS
        lda scroll_x
        sta PPUSCROLL
        lda scroll_y
        sta PPUSCROLL
        lda ctrl
        sta PPUCTRL
@sound: jsr sound_update
        pla
        tay
        pla
        tax
        pla
        rti

; Shows the finished frame, then reads the controller for the next one.
wait_frame:
        lda #1
        sta nmi_ready
@wait:  lda nmi_ready
        bne @wait
read_pad:
        lda pad
        sta tmp
        lda #1
        sta JOY1
        sta pad
        lsr a
        sta JOY1
@bit:   lda JOY1
        lsr a
        rol pad
        bcc @bit
        lda tmp
        eor #$ff
        and pad
        sta pad_new
        rts

; ------------------------------------------------------------------ video

; Turns the picture off so that the game can write to video memory.
screen_off:
        lda #0
        sta mask
        sta scroll_x
        sta scroll_y
        jsr hide_sprites
        lda #CTRL_ON
        sta ctrl
        jmp wait_frame

screen_on:
        lda #MASK_ON
        sta mask
        jmp wait_frame

flush_queue:
        ldx #0
@run:   lda queue,x
        beq @done
        sta PPUADDR
        lda queue+1,x
        sta PPUADDR
        ldy queue+2,x
        inx
        inx
        inx
@byte:  lda queue,x
        sta PPUDATA
        inx
        dey
        bne @byte
        beq @run
@done:  sta queue
        sta queue_len
        rts

; Queues tile A for video address ptr.
queue_tile:
        pha
        jsr open_run
        lda #1
        sta queue+2,x
        pla
        sta queue+3,x
        lda #4
        bne close_run

; Queues the two digits of the packed decimal number A for address ptr.
queue_number:
        pha
        jsr open_run
        lda #2
        sta queue+2,x
        pla
        pha
        lsr a
        lsr a
        lsr a
        lsr a
        ora #'0'
        sta queue+3,x
        pla
        and #$0f
        ora #'0'
        sta queue+4,x
        lda #5
close_run:              ; A: length of the run
        clc
        adc queue_len
        sta queue_len
        tax
        lda #0
        sta queue,x
        rts

open_run:
        ldx queue_len
        lda ptr+1
        sta queue,x
        lda ptr
        sta queue+1,x
        rts

; Adds one to the packed decimal number A.
add_one:
        clc
        adc #1
        tay
        and #$0f
        cmp #$0a
        tya
        bcc @done
        adc #5          ; and the carry
@done:  rts

; The routines below need the picture to be off.

; Fills nametable X (high byte of its address) with tile A and palette 0.
fill_screen:
        bit PPUSTATUS
        stx PPUADDR
        ldy #0
        sty PPUADDR
        ldx #4
@page:  sta PPUDATA
        iny
        bne @page
        dex
        bne @page
        rts

; Gives all of nametable X the attribute byte A. Call after fill_screen.
fill_palettes:
        pha
        txa
        clc
        adc #3
        sta PPUADDR
        lda #$c0
        sta PPUADDR
        pla
        ldx #64
; Writes A to video memory X times.
repeat: sta PPUDATA
        dex
        bne repeat
        rts

; Loads 32 colours from ptr.
load_palette:
        lda #$3f
        sta PPUADDR
        ldy #0
        sty PPUADDR
@next:  lda (ptr),y
        sta PPUDATA
        iny
        cpy #32
        bne @next
        rts

; Writes a list of strings at ptr: address high, low, bytes, 0; then 0.
draw_list:
        jsr next_byte
        beq @done
        sta PPUADDR
        jsr next_byte
        sta PPUADDR
@char:  jsr next_byte
        beq draw_list
        sta PPUDATA
        bne @char
@done:  rts

next_byte:
        ldy #0
        lda (ptr),y
        inc ptr
        bne @done
        inc ptr+1
@done:  tay             ; Z as for the byte
        rts

; ---------------------------------------------------------------- sprites

hide_sprites:
        lda #0
        sta oam_pos
; Hides the entries from oam_pos on.
hide_rest:
        ldx oam_pos
        lda #$f8
@next:  sta oam,x
        inx
        inx
        inx
        inx
        bne @next
        rts

; Draws tile spr_tile.
draw_sprite:
        ldx oam_pos
        lda spr_y
        sta oam,x
        lda spr_tile
        sta oam+1,x
        lda spr_attr
        sta oam+2,x
        lda spr_x
        sta oam+3,x
        inx
        inx
        inx
        inx
        stx oam_pos
        rts

; Draws the four tiles from spr_tile as 16x16 dots.
draw_meta:
        ldx oam_pos
        lda spr_y
        sta oam,x
        sta oam+4,x
        clc
        adc #8
        sta oam+8,x
        sta oam+12,x
        ldy spr_tile
        tya
        sta oam+1,x
        iny
        tya
        sta oam+5,x
        iny
        tya
        sta oam+9,x
        iny
        tya
        sta oam+13,x
        lda spr_attr
        sta oam+2,x
        sta oam+6,x
        sta oam+10,x
        sta oam+14,x
        lda spr_x
        sta oam+3,x
        sta oam+11,x
        clc
        adc #8
        sta oam+7,x
        sta oam+15,x
        txa
        clc
        adc #16
        sta oam_pos
        rts

; ----------------------------------------------------------------- random

; Returns a random byte in A. Keeps X and Y.
random:
        txa
        pha
        ldx #8
        lda rng
@bit:   asl a
        rol rng+1
        bcc @skip
        eor #$2d
@skip:  dex
        bne @bit
        sta rng
        pla
        tax
        lda rng
        rts

; ------------------------------------------------------------------ sound

; Plays the song whose header is at ptr.
start_song:
        ldy #9
@copy:  lda (ptr),y
        sta tempo,y
        dey
        bpl @copy
        lda #0
        sta row
        lda #1
        sta row_timer
        sta music_on
        rts

stop_song:
        lda #0
        sta music_on
        lda #$30
        sta $4000
        lda #$00
        sta $4008
        sta $400b
        rts

; Plays effect X on pulse 2. X is the offset of its four register values.
play_tone:
        lda tones,x
        sta $4004
        lda tones+1,x
        sta $4005
        lda tones+2,x
        sta $4006
        lda tones+3,x
        sta $4007
        rts

TONE_LASER  = 0
TONE_PICKUP = 4
TONE_HURT   = 8
TONE_START  = 12
TONE_DASH   = 16
tones:  .byte $84, $8a, $50, $08        ; quick fall
        .byte $86, $ab, $fd, $08        ; rise
        .byte $4a, $b2, $50, $09        ; slow fall
        .byte $8a, $bc, $a9, $09
        .byte $03, $93, $d5, $09

; Plays noise with envelope A and period X for Y frames over the drums.
play_noise:
        sty noise_hold
        sta $400c
        stx $400e
        lda #$08
        sta $400f
        rts

sound_update:
        lda noise_hold
        beq @music
        dec noise_hold
@music: lda music_on
        beq @done
        dec row_timer
        bne @done
        lda tempo
        sta row_timer
        ldy row
        lda (lead_ptr),y
        beq @bass
        tax
        lda lead_tone
        sta $4000
        lda #$08
        sta $4001
        lda periods-1,x
        sta $4002
        lda periods+62,x
        ora #$08
        sta $4003
@bass:  lda bass_hold
        bne @drum
        lda (bass_ptr),y
        beq @drum
        tax
        lda bass_gate
        sta $4008
        lda periods-1,x
        sta $400a
        lda periods+62,x
        ora #$08
        sta $400b
@drum:  lda noise_hold
        bne @next
        lda (drum_ptr),y
        beq @next
        tax
        lda drum_envelope-1,x
        sta $400c
        lda drum_period-1,x
        sta $400e
        lda #$08
        sta $400f
@next:  iny
        cpy song_len
        bne @store
        ldy #0
@store: sty row
@done:  rts

; Drums: 1 kick, 2 snare, 3 hat
drum_envelope: .byte $02, $04, $00
drum_period:   .byte $0e, $07, $03
periods:       .periods
