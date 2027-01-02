//! The machine code of the test game and of the system software that starts it, for the two
//! processors of the console: the R5900, and the R3000 that has the devices.

/// Where both processors start. The second one reads the program of the disc, and the first one
/// starts it.
#[rustfmt::skip]
pub const START: [u32; 90] = [
    0x40087800, // 000 _start: mfc0 $t0, $15             ; which of the two processors this is
    0x00084202, // 004 srl $t0, $t0, 8
    0x2409002E, // 008 li $t1, 0x2e
    0x11090034, // 00c beq $t0, $t1, main
    0x00000000, // 010 nop
    0x40806000, // 014 mtc0 $zero, $12
    0x3C10BF40, // 018 li $s0, 0xbf400000                ; the drive
    0x3C11BF80, // 01c li $s1, 0xbf800000                ; the other devices
    0x3C080888, // 020 li $t0, 0x08888888                ; every channel copies
    0x35088888, // 024
    0xAE2810F0, // 028 sw $t0, 0x10f0($s1)
    0x9208200F, // 02c drive: lbu $t0, 0x200f($s0)       ; until it knows its disc
    0x00000000, // 030 nop
    0x2D090010, // 034 sltiu $t1, $t0, 0x10
    0x1520FFFC, // 038 bnez $t1, drive
    0x00000000, // 03c nop
    0x92082005, // 040 lbu $t0, 0x2005($s0)
    0x00000000, // 044 nop
    0x31080040, // 048 andi $t0, $t0, 0x40
    0x1100FFF7, // 04c beqz $t0, drive
    0x00000000, // 050 nop
    0x3C080001, // 054 li $t0, 0x10000                   ; reads the program there
    0xAE2810B0, // 058 sw $t0, 0x10b0($s1)
    0x3C080080, // 05c li $t0, 0x800080
    0x35080080, // 060
    0xAE2810B4, // 064 sw $t0, 0x10b4($s1)
    0x3C084100, // 068 li $t0, 0x41000200
    0x35080200, // 06c
    0xAE2810B8, // 070 sw $t0, 0x10b8($s1)
    0x3C09BFC0, // 074 la $t1, read
    0x252900D4, // 078
    0x252A000B, // 07c addiu $t2, $t1, 11
    0x91280000, // 080 ask: lbu $t0, 0($t1)
    0x25290001, // 084 addiu $t1, $t1, 1
    0xA2082005, // 088 sb $t0, 0x2005($s0)
    0x152AFFFC, // 08c bne $t1, $t2, ask
    0x00000000, // 090 nop
    0x24080006, // 094 li $t0, 6
    0xA2082004, // 098 sb $t0, 0x2004($s0)
    0x8E2810B8, // 09c copy: lw $t0, 0x10b8($s1)
    0x00000000, // 0a0 nop
    0x00084602, // 0a4 srl $t0, $t0, 24
    0x31080001, // 0a8 andi $t0, $t0, 1
    0x1500FFFB, // 0ac bnez $t0, copy
    0x00000000, // 0b0 nop
    0x3C0AA001, // 0b4 li $t2, 0xa0010000
    0x8D4B0058, // 0b8 lw $t3, 0x58($t2)                 ; its second part is for this processor
    0x24080001, // 0bc li $t0, 1
    0x016A5821, // 0c0 addu $t3, $t3, $t2
    0x3C09A000, // 0c4 li $t1, 0xa0000000
    0xAD280100, // 0c8 sw $t0, 0x100($t1)                ; tells the other one
    0x01600008, // 0cc jr $t3
    0x00000000, // 0d0 nop
    0x00000020, // 0d4 read: .byte 32, 0, 0, 0, 32, 0, 0, 0, 0, 0, 0, 0 ; 32 sectors, from 32
    0x00000020, // 0d8
    0x00000000, // 0dc
    0x3C087040, // 0e0 main: li $t0, 0x70400000
    0x40886000, // 0e4 mtc0 $t0, $12
    0x40800000, // 0e8 mtc0 $zero, $0                    ; 32 MB of memory from the address 0
    0x40805000, // 0ec mtc0 $zero, $10
    0x3C0801FF, // 0f0 li $t0, 0x01ffe000
    0x3508E000, // 0f4
    0x40882800, // 0f8 mtc0 $t0, $5
    0x2408001F, // 0fc li $t0, 0x1f
    0x40881000, // 100 mtc0 $t0, $2
    0x3C080004, // 104 li $t0, 0x4001f
    0x3508001F, // 108
    0x40881800, // 10c mtc0 $t0, $3
    0x0000040F, // 110 sync.p
    0x42000002, // 114 tlbwi
    0x0000040F, // 118 sync.p
    0x3C09BC00, // 11c li $t1, 0xbc000000                ; the memory of the other processor
    0x8D280100, // 120 wait: lw $t0, 0x100($t1)
    0x1100FFFE, // 124 beqz $t0, wait
    0x00000000, // 128 nop
    0x3C09BC01, // 12c li $t1, 0xbc010000
    0x8D2A0038, // 130 lw $t2, 0x38($t1)                 ; the first part: where it is,
    0x01495021, // 134 addu $t2, $t2, $t1
    0x8D2B003C, // 138 lw $t3, 0x3c($t1)                 ; where it goes,
    0x8D2C0044, // 13c lw $t4, 0x44($t1)                 ; and its size
    0x018B6021, // 140 addu $t4, $t4, $t3
    0x8D480000, // 144 load: lw $t0, 0($t2)
    0x254A0004, // 148 addiu $t2, $t2, 4
    0xAD680000, // 14c sw $t0, 0($t3)
    0x256B0004, // 150 addiu $t3, $t3, 4
    0x156CFFFB, // 154 bne $t3, $t4, load
    0x00000000, // 158 nop
    0x8D390018, // 15c lw $t9, 0x18($t1)
    0x03200008, // 160 jr $t9
    0x00000000, // 164 nop
];

/// Where the first processor goes when the program calls the system software: straight back.
#[rustfmt::skip]
pub const CALL: [u32; 6] = [
    0x401A7000, // 000 call: mfc0 $k0, $14               ; the program calls
    0x275A0004, // 004 addiu $k0, $k0, 4
    0x409A7000, // 008 mtc0 $k0, $14
    0x0000040F, // 00c sync.p
    0x42000018, // 010 eret
    0x00000000, // 014 nop
];

/// What the first processor runs: it draws what the second one tells.
#[rustfmt::skip]
pub const GAME: [u32; 90] = [
    0x3C170010, // 000 _start: la $s7, data
    0x26F70200, // 004
    0x3C16B200, // 008 li $s6, 0xb2000000                ; the picture
    0x3C15B200, // 00c li $s5, 0xb2001000
    0x36B51000, // 010
    0x3C14B000, // 014 li $s4, 0xb0006000                ; what draws
    0x36946000, // 018
    0x3C13BC00, // 01c li $s3, 0xbc000000                ; the memory of the other processor
    0x24090200, // 020 li $t1, 0x200
    0xFEA90000, // 024 sd $t1, 0($s5)
    0x24040001, // 028 li $a0, 1
    0x8EE50000, // 02c lw $a1, REGION($s7)
    0x24060000, // 030 li $a2, 0
    0x24030002, // 034 li $v1, 2                         ; the picture of the region
    0x0000000C, // 038 syscall
    0x00000000, // 03c nop
    0x24090066, // 040 li $t1, 0x66
    0xFEC90000, // 044 sd $t1, 0x00($s6)
    0x24090003, // 048 li $t1, 3
    0xFEC90020, // 04c sd $t1, 0x20($s6)
    0x24091400, // 050 li $t1, 10<<9
    0xFEC90090, // 054 sd $t1, 0x90($s6)
    0x8EEA0004, // 058 lw $t2, LINES($s7)
    0x254AFFFF, // 05c addiu $t2, $t2, -1
    0x000A5300, // 060 sll $t2, $t2, 12
    0x354A09FF, // 064 ori $t2, $t2, 2559
    0x000A503C, // 068 dsll32 $t2, $t2, 0
    0x8EE9000C, // 06c lw $t1, PLACE($s7)
    0x012A4825, // 070 or $t1, $t1, $t2
    0xFEC900A0, // 074 sd $t1, 0xa0($s6)
    0x8E690300, // 078 save: lw $t1, 0x300($s3)          ; the colour of what the other one found
    0x1120FFFE, // 07c beqz $t1, save
    0x00000000, // 080 nop
    0xAEE90090, // 084 sw $t1, BACK($s7)
    0x26EB0010, // 088 frame: addiu $t3, $s7, 0x10
    0x0C040053, // 08c jal draw
    0x26EC00D0, // 090 addiu $t4, $s7, COLUMN
    0x24120000, // 094 li $s2, 0
    0x00128140, // 098 player: sll $s0, $s2, 5
    0x02138021, // 09c addu $s0, $s0, $s3
    0x24110000, // 0a0 li $s1, 0
    0x92090200, // 0a4 colour: lbu $t1, 0x200($s0)
    0x920A0201, // 0a8 lbu $t2, 0x201($s0)
    0x000A5200, // 0ac sll $t2, $t2, 8
    0x012A4825, // 0b0 or $t1, $t1, $t2
    0x920A0202, // 0b4 lbu $t2, 0x202($s0)
    0x000A5400, // 0b8 sll $t2, $t2, 16
    0x012A4825, // 0bc or $t1, $t1, $t2
    0xAEE900F0, // 0c0 sw $t1, COLUMN+0x20($s7)
    0x240A02C0, // 0c4 li $t2, 44*16
    0x022A4818, // 0c8 mult $t1, $s1, $t2
    0x25290600, // 0cc addiu $t1, $t1, 96*16
    0x00094C00, // 0d0 sll $t1, $t1, 16
    0x240A1400, // 0d4 li $t2, 320*16
    0x024A5018, // 0d8 mult $t2, $s2, $t2
    0x012A4825, // 0dc or $t1, $t1, $t2
    0xFEE90100, // 0e0 sd $t1, COLUMN+0x30($s7)
    0x3C0A02C0, // 0e4 li $t2, 44*16<<16|320*16
    0x354A1400, // 0e8
    0x012A4821, // 0ec addu $t1, $t1, $t2
    0xFEE90110, // 0f0 sd $t1, COLUMN+0x40($s7)
    0x26EB00D0, // 0f4 addiu $t3, $s7, COLUMN
    0x0C040053, // 0f8 jal draw
    0x26EC0120, // 0fc addiu $t4, $s7, COLUMN+0x50
    0x26100003, // 100 addiu $s0, $s0, 3
    0x26310001, // 104 addiu $s1, $s1, 1
    0x24090008, // 108 li $t1, 8
    0x1629FFE5, // 10c bne $s1, $t1, colour
    0x00000000, // 110 nop
    0x26520001, // 114 addiu $s2, $s2, 1
    0x24090002, // 118 li $t1, 2
    0x1649FFDE, // 11c bne $s2, $t1, player
    0x24090008, // 120 li $t1, 8
    0xFEA90000, // 124 sd $t1, 0($s5)
    0xDEA90000, // 128 field: ld $t1, 0($s5)             ; waits for the next picture
    0x31290008, // 12c andi $t1, $t1, 8
    0x1120FFFD, // 130 beqz $t1, field
    0x00000000, // 134 nop
    0x8EE90008, // 138 lw $t1, STEP($s7)
    0x8EEA0090, // 13c lw $t2, BACK($s7)
    0x01495021, // 140 addu $t2, $t2, $t1
    0x1000FFD0, // 144 b frame
    0xAEEA0090, // 148 sw $t2, BACK($s7)
    0x796E0000, // 14c draw: lq $t6, 0($t3)              ; from t3 to t4
    0x256B0010, // 150 addiu $t3, $t3, 16
    0x7E8E0000, // 154 sq $t6, 0($s4)
    0x156CFFFC, // 158 bne $t3, $t4, draw
    0x00000000, // 15c nop
    0x03E00008, // 160 jr $ra
    0x00000000, // 164 nop
];

/// What the second processor runs: it plays the tone, keeps the save and asks the controllers
/// and the drive.
#[rustfmt::skip]
pub const DEVICES: [u32; 122] = [
    0x3C11BF80, // 000 start: li $s1, 0xbf808000         ; the controllers and the cards
    0x36318000, // 004
    0x3C16BF40, // 008 li $s6, 0xbf400000                ; the drive
    0x3C17BF80, // 00c li $s7, 0xbf800000                ; what copies
    0x3C14A000, // 010 li $s4, 0xa0000000
    0x3C108001, // 014 la $s0, lists
    0x26102200, // 018
    0x3C08BF90, // 01c li $t0, 0xbf900000
    0x26090180, // 020 addiu $t1, $s0, TONE
    0x952A0000, // 024 sound: lhu $t2, 0($t1)            ; a register of the sound, and its value
    0x952B0002, // 028 lhu $t3, 2($t1)
    0x11400004, // 02c beqz $t2, load
    0x25290004, // 030 addiu $t1, $t1, 4
    0x01485021, // 034 addu $t2, $t2, $t0
    0x1000FFFA, // 038 b sound
    0xA54B0000, // 03c sh $t3, 0($t2)
    0x3C15A000, // 040 load: li $s5, 0xa0000200
    0x36B50200, // 044
    0x240803BC, // 048 li $t0, 0x3bc
    0xAE280268, // 04c sw $t0, 0x268($s1)
    0x0C00485C, // 050 jal send
    0x26120000, // 054 addiu $s2, $s0, LOAD
    0x8E890204, // 058 lw $t1, 0x204($s4)
    0x3C0A4854, // 05c li $t2, 0x48545248                ; HRTH
    0x354A5248, // 060
    0x3C1300FF, // 064 li $s3, 0xff0000                  ; blue
    0x112A0004, // 068 beq $t1, $t2, found
    0x00000000, // 06c nop
    0x0C00485C, // 070 jal send
    0x26120040, // 074 addiu $s2, $s0, STORE
    0x241300FF, // 078 li $s3, 0x0000ff                  ; red
    0xAE930300, // 07c found: sw $s3, 0x300($s4)
    0x240800FF, // 080 li $t0, 0xff
    0xA2880217, // 084 sb $t0, 0x217($s4)                ; no disc known
    0x0C00485C, // 088 again: jal send
    0x261200A0, // 08c addiu $s2, $s0, FIRST
    0x3C15A000, // 090 li $s5, 0xa0000220
    0x36B50220, // 094
    0x0C00485C, // 098 jal send
    0x26120100, // 09c addiu $s2, $s0, SECOND
    0x3C15A000, // 0a0 li $s5, 0xa0000200
    0x36B50200, // 0a4
    0x92C8200F, // 0a8 lbu $t0, 0x200f($s6)
    0x00000000, // 0ac nop
    0x2D090010, // 0b0 sltiu $t1, $t0, 0x10
    0x11200004, // 0b4 beqz $t1, there
    0x240800FF, // 0b8 li $t0, 0xff                      ; no disc
    0xA2880217, // 0bc sb $t0, 0x217($s4)
    0x10000025, // 0c0 b pause
    0x00000000, // 0c4 nop
    0x92880217, // 0c8 there: lbu $t0, 0x217($s4)
    0x240900FF, // 0cc li $t1, 0xff
    0x15090021, // 0d0 bne $t0, $t1, pause
    0x00000000, // 0d4 nop
    0x92C82005, // 0d8 lbu $t0, 0x2005($s6)
    0x00000000, // 0dc nop
    0x31080040, // 0e0 andi $t0, $t0, 0x40
    0x1100001C, // 0e4 beqz $t0, pause
    0x34088000, // 0e8 li $t0, 0x8000                    ; reads which disc it is
    0xAEE810B0, // 0ec sw $t0, 0x10b0($s7)
    0x3C080004, // 0f0 li $t0, 0x40080
    0x35080080, // 0f4
    0xAEE810B4, // 0f8 sw $t0, 0x10b4($s7)
    0x3C084100, // 0fc li $t0, 0x41000200
    0x35080200, // 100
    0xAEE810B8, // 104 sw $t0, 0x10b8($s7)
    0x26090160, // 108 addiu $t1, $s0, READ
    0x252A000B, // 10c addiu $t2, $t1, 11
    0x91280000, // 110 ask: lbu $t0, 0($t1)
    0x25290001, // 114 addiu $t1, $t1, 1
    0xA2C82005, // 118 sb $t0, 0x2005($s6)
    0x152AFFFC, // 11c bne $t1, $t2, ask
    0x00000000, // 120 nop
    0x24080006, // 124 li $t0, 6
    0xA2C82004, // 128 sb $t0, 0x2004($s6)
    0x8EE810B8, // 12c copy: lw $t0, 0x10b8($s7)
    0x00000000, // 130 nop
    0x00084602, // 134 srl $t0, $t0, 24
    0x31080001, // 138 andi $t0, $t0, 1
    0x1500FFFB, // 13c bnez $t0, copy
    0x00000000, // 140 nop
    0x3C080001, // 144 lbu $t0, 0x8000($s4)
    0x01144021, // 148
    0x91088000, // 14c
    0x00000000, // 150 nop
    0xA2880217, // 154 sb $t0, 0x217($s4)
    0x24094E20, // 158 pause: li $t1, 20000
    0x2529FFFF, // 15c rest: addiu $t1, $t1, -1
    0x1520FFFE, // 160 bnez $t1, rest
    0x00000000, // 164 nop
    0x1000FFC7, // 168 b again
    0x00000000, // 16c nop
    0x92530000, // 170 send: lbu $s3, 0($s2)             ; each order of s2: its length, or 0,
    0x92480001, // 174 lbu $t0, 1($s2)                   ; what it is for,
    0x12600019, // 178 beqz $s3, sent
    0x26520002, // 17c addiu $s2, $s2, 2
    0x00134A00, // 180 sll $t1, $s3, 8
    0x01284825, // 184 or $t1, $t1, $t0
    0x00135480, // 188 sll $t2, $s3, 18
    0x012A4825, // 18c or $t1, $t1, $t2
    0xAE290200, // 190 sw $t1, 0x200($s1)
    0xAE200204, // 194 sw $zero, 0x204($s1)
    0x02605825, // 198 move $t3, $s3
    0x92490000, // 19c give: lbu $t1, 0($s2)             ; and its bytes
    0x26520001, // 1a0 addiu $s2, $s2, 1
    0xA2290260, // 1a4 sb $t1, 0x260($s1)
    0x256BFFFF, // 1a8 addiu $t3, $t3, -1
    0x1560FFFB, // 1ac bnez $t3, give
    0x00000000, // 1b0 nop
    0x240903BD, // 1b4 li $t1, 0x3bd
    0xAE290268, // 1b8 sw $t1, 0x268($s1)
    0x02A06025, // 1bc move $t4, $s5
    0x92290264, // 1c0 take: lbu $t1, 0x264($s1)         ; the answer to the last order stays at s5
    0x2673FFFF, // 1c4 addiu $s3, $s3, -1
    0xA1890000, // 1c8 sb $t1, 0($t4)
    0x1660FFFC, // 1cc bnez $s3, take
    0x258C0001, // 1d0 addiu $t4, $t4, 1
    0x240903BC, // 1d4 li $t1, 0x3bc
    0x1000FFE5, // 1d8 b send
    0xAE290268, // 1dc sw $t1, 0x268($s1)
    0x03E00008, // 1e0 sent: jr $ra
    0x00000000, // 1e4 nop
];
