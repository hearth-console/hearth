//! The memory of each console as the conditions of achievements address it
//! ([ADR 0090](../../../../docs/adr/0090-achievements.md)): what the host finds in it is
//! compared with what a game wrote there, at the addresses that the service gives in
//! [its maps](https://docs.retroachievements.org/developer-docs/console-specific-tips.html).

use anyhow::{Context as _, ensure};
use bathynomos_games::SystemId;
use bathynomos_rcheevos::{Console, Runtime};
use bathynomos_test_gamecube_wii::SIGNATURE;
use bathynomos_test_sega_8_bit::System as Sega8Bit;

use crate::games::{self, GameBoy, GameBoyBoard, Region};
use crate::machine::Machine;
use crate::{
    BLASTEM, GEARSYSTEM, GEARSYSTEM_GAME_GEAR, MELONDS_DS, MESEN, MESEN_S, MGBA, Played, SAMEBOY,
    SAMEBOY_COLOR, SERIAL, dolphin, flycast, lrps2, nds, psp,
};

/// Frames for the slowest of these consoles to start its game.
const START_FRAMES: usize = 180;

/// A byte that a game writes: where its processor sees the place, where the service does, and
/// its value.
struct Written {
    at: u32,
    read_at: u32,
    value: u8,
}

const fn written(at: u32, read_at: u32, value: u8) -> Written {
    Written { at, read_at, value }
}

/// Runs a game that writes `places` one after the other, each with the code that `write` makes
/// of it, and checks them.
fn check(
    played: Played<'_>,
    file_name: &str,
    console: Console,
    places: &[Written],
    rom: impl FnOnce(Vec<u8>) -> Vec<u8>,
    write: impl Fn(&Written) -> Vec<u8>,
) -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let program = places.iter().flat_map(write).collect();
    let mut machine = Machine::load(played, file_name, rom(program), Vec::new())?;
    machine.run(START_FRAMES)?;
    let expected: Vec<_> = (places.iter())
        .map(|place| (place.read_at, place.value))
        .collect();
    check_memory(&mut machine, console, &expected)
}

/// Checks that the program of a game, which its console loaded, is where the service has it.
fn check_program(
    machine: &mut Machine,
    console: Console,
    read_at: u32,
    program: &[u8],
) -> anyhow::Result<()> {
    const COMPARED: usize = 64;
    let expected: Vec<_> = (read_at..)
        .zip(program[..COMPARED].iter().copied())
        .collect();
    ensure!(
        expected.iter().any(|&(_, byte)| byte != 0),
        "nothing to compare"
    );
    check_memory(machine, console, &expected)
}

/// Reads `expected`, addresses and bytes, and unlocks an achievement about each.
fn check_memory(
    machine: &mut Machine,
    console: Console,
    expected: &[(u32, u8)],
) -> anyhow::Result<()> {
    let memory = (machine.core.console_memory(console))
        .context("the core shows no memory")?
        .memory;
    let read: Vec<_> = (expected.iter())
        .map(|&(address, _)| {
            let mut byte = [0];
            memory.read(address, &mut byte);
            (address, byte[0])
        })
        .collect();
    ensure!(read == expected, "read {read:x?}, not {expected:x?}");

    let mut runtime = Runtime::new();
    for (id, (address, value)) in (1..).zip(expected) {
        // One that is true from the first frame waits until it is false again.
        let condition = format!("0xH{address:06x}={value}.2.");
        (runtime.watch(id, &condition)).map_err(|_| anyhow::anyhow!("{condition}"))?;
    }
    let missing = runtime.keep_those_with(&|address| memory.has(address));
    ensure!(missing.is_empty(), "no memory for {missing:?}");
    let mut unlocked = Vec::new();
    for present in [false, true, true] {
        unlocked.extend(runtime.frame(&|address, bytes: &mut [u8]| {
            if present {
                memory.read(address, bytes);
            }
        }));
    }
    unlocked.sort_unstable();
    ensure!(
        unlocked.iter().copied().eq((1..).take(expected.len())),
        "unlocked {unlocked:?}"
    );
    Ok(())
}

#[test]
fn the_memory_of_a_nes() -> anyhow::Result<()> {
    check(
        MESEN.name.into(),
        "game.nes",
        Console::Nintendo,
        &[
            written(0x0010, 0x0010, 0x11),
            written(0x07FF, 0x07FF, 0x22),
            written(0x6010, 0x6010, 0x33),
            written(0x7FFF, 0x7FFF, 0x44),
        ],
        |mut program| {
            let [lo, hi] = (0xC000 + program.len() as u16).to_le_bytes();
            program.extend([0x4C, lo, hi]); // spin: jmp spin
            games::nes_rom(&program, Region::America)
        },
        |place| {
            let [lo, hi, ..] = place.at.to_le_bytes();
            vec![0xA9, place.value, 0x8D, lo, hi] // lda #value; sta at
        },
    )
}

#[test]
fn the_memory_of_a_super_nes() -> anyhow::Result<()> {
    check(
        MESEN_S.name.into(),
        "game.sfc",
        Console::SuperNintendo,
        &[
            written(0x7E_0010, 0x0_0010, 0x11),
            written(0x7F_FFFE, 0x1_FFFE, 0x22),
            written(0x70_0010, 0x2_0010, 0x33),
        ],
        |program| {
            let native = [0x78, 0x18, 0xFB]; // sei; clc; xce
            let spin = [0x80, 0xFE]; // spin: bra spin
            games::snes_rom(&[&native[..], &program, &spin].concat(), Region::America)
        },
        write_super_nes,
    )
}

fn write_super_nes(place: &Written) -> Vec<u8> {
    let [lo, hi, bank, _] = place.at.to_le_bytes();
    vec![0xA9, place.value, 0x8F, lo, hi, bank] // lda #value; sta at
}

/// Runs a Super NES game whose cartridge has a processor of its own, with `header` written
/// over that of the plain one.
fn check_super_nes_with_a_chip(
    places: &[Written],
    start: &[u8],
    header: &[(usize, u8)],
) -> anyhow::Result<()> {
    check(
        MESEN_S.name.into(),
        "game.sfc",
        Console::SuperNintendo,
        places,
        |program| {
            let native = [0x78, 0x18, 0xFB]; // sei; clc; xce
            let spin = [0x80, 0xFE]; // spin: bra spin
            let program = [&native[..], start, &program, &spin].concat();
            let mut rom = games::snes_rom(&program, Region::America);
            for &(at, value) in header {
                rom[at] = value;
            }
            rom
        },
        write_super_nes,
    )
}

#[test]
fn the_memory_of_a_super_nes_with_an_sa_1() -> anyhow::Result<()> {
    check_super_nes_with_a_chip(
        &[
            written(0x7E_0010, 0x0_0010, 0x11),
            written(0x40_0010, 0x2_0010, 0x22),
            written(0x00_3010, 0xA_0010, 0x33),
            written(0x00_37FF, 0xA_07FF, 0x44),
        ],
        &[
            0xA9, 0xFF, 0x8D, 0x29,
            0x22, // lda #$ff; sta $2229 ; the internal RAM is writable
            0xA9, 0x80, 0x8D, 0x26, 0x22, // lda #$80; sta $2226 ; and that of the cartridge
        ],
        // The memory map of the SA-1, ROM with SA-1, RAM and battery, and 8 KiB of RAM.
        &[(0x7FD5, 0x23), (0x7FD6, 0x35), (0x7FD8, 0x03)],
    )
}

/// Its RAM is the one that the Super FX draws in, which no save needs.
#[test]
fn the_memory_of_a_super_nes_with_a_super_fx() -> anyhow::Result<()> {
    check_super_nes_with_a_chip(
        &[
            written(0x7E_0010, 0x0_0010, 0x11),
            written(0x70_0010, 0x2_0010, 0x22),
            written(0x70_7FFF, 0x2_7FFF, 0x33),
        ],
        &[],
        // 32 KiB of RAM on the Super FX, and ROM with Super FX and RAM.
        &[(0x7FBD, 0x05), (0x7FD6, 0x14), (0x7FD8, 0x00)],
    )
}

/// What a Game Boy and a Game Boy Color have alike.
const GAME_BOY_PLACES: [Written; 4] = [
    written(0xC010, 0xC010, 0x11),
    written(0xDFEF, 0xDFEF, 0x22),
    written(0xFF90, 0xFF90, 0x33),
    written(0xA010, 0xA010, 0x44),
];

fn write_game_boy(place: &Written) -> Vec<u8> {
    let [lo, hi, ..] = place.at.to_le_bytes();
    vec![0x3E, place.value, 0xEA, lo, hi] // ld a, value; ld [at], a
}

/// The cartridge of `program`, which finds the battery RAM on.
fn game_boy_rom(program: &[u8], console: GameBoy) -> Vec<u8> {
    let start = [0xF3, 0x3E, 0x0A, 0xEA, 0x00, 0x00]; // di; ld a, $0a; ld [$0000], a
    let spin = [0x18, 0xFE]; // spin: jr spin
    let program = [&start[..], program, &spin].concat();
    games::game_boy_rom(&program, console, GameBoyBoard::Mbc5)
}

#[test]
fn the_memory_of_a_game_boy() -> anyhow::Result<()> {
    check(
        SAMEBOY.name.into(),
        "game.gb",
        Console::GameBoy,
        &GAME_BOY_PLACES,
        |program| game_boy_rom(&program, GameBoy::Original),
        write_game_boy,
    )
}

/// The service has the banks of the cartridge's RAM from the second on after everything else.
#[test]
fn the_memory_of_a_game_boy_cartridge_of_several_banks() -> anyhow::Result<()> {
    const BANK: u32 = 0x4000;
    let places = [
        written(BANK, 0, 3),
        written(0xBFFF, 0x1_BFFF, 0x55),
        written(BANK, 0, 1),
        written(0xA010, 0x1_6010, 0x66),
        written(BANK, 0, 0),
        written(0xA010, 0xA010, 0x77),
    ];
    let program: Vec<u8> = places.iter().flat_map(write_game_boy).collect();
    let expected: Vec<_> = (places.iter())
        .filter(|place| place.at != BANK)
        .map(|place| (place.read_at, place.value))
        .collect();

    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut rom = game_boy_rom(&program, GameBoy::Original);
    set_game_boy_header(&mut rom, 0x149, 0x03); // 32 KiB of RAM
    let mut machine = Machine::load(SAMEBOY.name, "game.gb", rom, Vec::new())?;
    machine.run(START_FRAMES)?;
    check_memory(&mut machine, Console::GameBoy, &expected)
}

/// An MBC2 has 512 bytes of RAM: nothing is read past them.
#[test]
fn the_memory_of_a_game_boy_cartridge_ends_with_its_ram() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut rom = game_boy_rom(&[], GameBoy::Original);
    set_game_boy_header(&mut rom, 0x147, 0x06); // MBC2 with a battery
    set_game_boy_header(&mut rom, 0x149, 0x00);
    let mut machine = Machine::load(SAMEBOY.name, "game.gb", rom, Vec::new())?;
    machine.run(START_FRAMES)?;
    let shown = (machine.core.console_memory(Console::GameBoy)).context("no memory")?;
    let has = [0xA000, 0xA1FF, 0xA200, 0xBFFF, 0xC000].map(|at| shown.memory.has(at));
    ensure!(has == [true, true, false, false, true], "{has:?}");
    Ok(())
}

/// Changes a byte of the header of a cartridge, and its checksum with it.
fn set_game_boy_header(rom: &mut [u8], at: usize, value: u8) {
    rom[0x14D] = rom[0x14D].wrapping_add(rom[at]).wrapping_sub(value);
    rom[at] = value;
}

/// The service has the banks of the work RAM from the second on after everything else.
#[test]
fn the_memory_of_a_game_boy_color() -> anyhow::Result<()> {
    const BANK: u32 = 0xFF70;
    let of_banks = [
        written(BANK, 0, 7),
        written(0xD010, 0x1_5010, 0x55),
        written(BANK, 0, 2),
        written(0xD010, 0x1_0010, 0x66),
        written(BANK, 0, 1),
    ];
    let expected: Vec<_> = (GAME_BOY_PLACES.iter().chain(&of_banks))
        .filter(|place| place.at != BANK)
        .map(|place| (place.read_at, place.value))
        .collect();
    let program: Vec<u8> = (of_banks.iter().chain(&GAME_BOY_PLACES))
        .flat_map(write_game_boy)
        .collect();

    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let rom = game_boy_rom(&program, GameBoy::Color);
    let played = (SAMEBOY_COLOR.name, SystemId::Gbc);
    let mut machine = Machine::load(played, "game.gbc", rom, Vec::new())?;
    machine.run(START_FRAMES)?;
    check_memory(&mut machine, Console::GameBoyColor, &expected)
}

#[test]
fn the_memory_of_a_game_boy_advance() -> anyhow::Result<()> {
    check(
        MGBA.name.into(),
        "game.gba",
        Console::GameBoyAdvance,
        &[
            written(0x0300_0010, 0x0_0010, 0x11),
            written(0x0200_0010, 0x0_8010, 0x22),
            written(0x0203_FFFE, 0x4_7FFE, 0x33),
            written(0x0E00_0010, 0x4_8010, 0x44),
        ],
        |mut program| {
            program.extend(0xEAFF_FFFE_u32.to_le_bytes()); // spin: b spin
            let words: Vec<_> = (program.as_chunks().0.iter())
                .map(|word| u32::from_le_bytes(*word))
                .collect();
            games::gba_rom(&words)
        },
        |place| {
            [
                0xE59F_0008,                          // ldr r0, at
                0xE3A0_1000 | u32::from(place.value), // mov r1, #value
                0xE5C0_1000,                          // strb r1, [r0]
                0xEA00_0000,                          // b next
                place.at,
            ]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect()
        },
    )
}

/// The service has the bytes of each word of the work RAM the other way round, and those of
/// the cartridge as they are.
#[test]
fn the_memory_of_a_mega_drive() -> anyhow::Result<()> {
    check(
        BLASTEM.name.into(),
        "game.md",
        Console::MegaDrive,
        &[
            written(0xFF_0010, 0x0011, 0x11),
            written(0xFF_8001, 0x8000, 0x22),
            written(0xFF_FFEE, 0xFFEF, 0x33),
            written(0x20_0011, 0x1_0011, 0x44),
        ],
        |program| {
            let spin = [0x60, 0xFE]; // spin: bra spin
            games::md_rom(&[&program[..], &spin].concat(), Region::America)
        },
        |place| {
            // move.b #value, at
            [
                &[0x13, 0xFC, 0x00, place.value][..],
                &place.at.to_be_bytes(),
            ]
            .concat()
        },
    )
}

fn check_sega_8_bit(
    played: Played<'_>,
    file_name: &str,
    console: Console,
    system: Sega8Bit,
) -> anyhow::Result<()> {
    check(
        played,
        file_name,
        console,
        &[
            written(0xC010, 0x0010, 0x11),
            written(0xDE10, 0x1E10, 0x22),
            written(0x8010, 0x2010, 0x33),
            // The second bank of the cartridge's RAM.
            written(0xFFFC, 0x1FFC, 0x0C),
            written(0x8010, 0x6010, 0x44),
        ],
        |program| {
            let start = [0x3E, 0x08, 0x32, 0xFC, 0xFF]; // ld a, $08; ld [$fffc], a
            let spin = [0x18, 0xFE]; // spin: jr spin
            let program = [&start[..], &program, &spin].concat();
            games::sega_8_bit_rom(&[0xED, 0x45], &program, system, Region::America)
        },
        |place| {
            let [lo, hi, ..] = place.at.to_le_bytes();
            vec![0x3E, place.value, 0x32, lo, hi] // ld a, value; ld [at], a
        },
    )
}

#[test]
fn the_memory_of_a_master_system() -> anyhow::Result<()> {
    let played = GEARSYSTEM.name.into();
    check_sega_8_bit(
        played,
        "game.sms",
        Console::MasterSystem,
        Sega8Bit::MasterSystem,
    )
}

#[test]
fn the_memory_of_a_game_gear() -> anyhow::Result<()> {
    let played = (GEARSYSTEM_GAME_GEAR.name, SystemId::Gg).into();
    check_sega_8_bit(played, "game.gg", Console::GameGear, Sega8Bit::GameGear)
}

#[test]
fn the_memory_of_a_nintendo_ds() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let game = nds::plain();
    let mut machine = Machine::load(
        MELONDS_DS.name,
        game.file_name,
        game.rom.clone(),
        Vec::new(),
    )?;
    machine.run(START_FRAMES)?;
    let shown = (machine.core.console_memory(Console::NintendoDs)).context("no memory")?;
    ensure!(
        shown.memory.has(0x100_0000) && shown.memory.has(0x100_3FFF),
        "the memory that belongs to the processor is not shown"
    );
    let (read_at, program) = nds::program_in_memory(&game.rom);
    check_program(&mut machine, Console::NintendoDs, read_at, program)
}

#[test]
fn the_memory_of_a_psp() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = psp::start()?;
    let program = bathynomos_test_psp::image(None);
    // The service counts from the start of the RAM, where the system of the console is.
    let read_at = bathynomos_test_psp::BASE - 0x0800_0000;
    check_program(&mut machine, Console::Psp, read_at, &program)
}

#[test]
fn the_memory_of_a_dreamcast() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let game = bathynomos_test_dreamcast::Game::new();
    let mut machine = flycast::start(game)?;
    check_program(&mut machine, Console::Dreamcast, 0x1_0000, &game.program())
}

#[test]
fn the_memory_of_a_playstation_2() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let game = bathynomos_test_playstation2::Game::new();
    let mut machine = lrps2::start(game)?;
    let read_at = bathynomos_test_playstation2::PROGRAM_AT;
    check_program(
        &mut machine,
        Console::PlayStation2,
        read_at,
        &game.program(),
    )
}

#[test]
fn the_memory_of_a_gamecube_and_of_a_wii() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for (console, seen_as) in [
        (&dolphin::GAMECUBE, Console::GameCube),
        (&dolphin::WII, Console::Wii),
    ] {
        let game = bathynomos_test_gamecube_wii::Game::new(console.game);
        let mut machine = console.start(game)?;
        check_program(&mut machine, seen_as, 0x1_0000, &game.program())
            .with_context(|| format!("{seen_as:?}"))?;
        if seen_as == Console::Wii {
            let written: Vec<_> = (0x1000_0000..).zip(SIGNATURE).collect();
            check_memory(&mut machine, seen_as, &written).context("the second memory")?;
        }
    }
    Ok(())
}
