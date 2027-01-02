//! What the program reads, and the files that hold it: the shapes it draws, its sound, what it
//! asks of the controllers and of the memory card, its executable and the system software.

use crate::code::{CALL, DEVICES, GAME, START};
use crate::{Game, Region, SIGNATURE};

/// The page of the memory card that holds the save.
pub const PAGE: u32 = 1024;

/// Where each processor finds its data, from the start of its part of the program.
const DATA: usize = 0x200;

/// Where the parts of the program are in its file, and the first one in memory.
const GAME_AT: u32 = 0x1000;
const DEVICES_AT: u32 = 0x2000;
pub const GAME_ADDRESS: u32 = 0x0010_0000;

/// What the program sends to the drawing chip: how many registers a list sets, each with its
/// value, in the form of a pair of numbers.
fn drawing(registers: &[(u64, u64)]) -> Vec<u8> {
    const LAST: u64 = 1 << 15;
    const PAIRS: u64 = 1 << 60;
    const VALUE_AND_REGISTER: u64 = 0xE;
    let head = (registers.len() as u64 | LAST | PAIRS, VALUE_AND_REGISTER);
    [head]
        .iter()
        .chain(registers)
        .flat_map(|(value, register)| [value.to_le_bytes(), register.to_le_bytes()].concat())
        .collect()
}

/// The registers of the drawing chip.
const PRIM: u64 = 0x00;
const RGBAQ: u64 = 0x01;
const XYZ2: u64 = 0x05;
const XYOFFSET: u64 = 0x18;
const PRMODECONT: u64 = 0x1A;
const SCISSOR: u64 = 0x40;
const TEST: u64 = 0x47;
const FRAME: u64 = 0x4C;
const ZBUF: u64 = 0x4E;

const RECTANGLE: u64 = 6;
/// An opaque black.
const BLACK: u64 = 0x3F80_0000_8000_0000;

/// The data of the first processor.
fn drawn(game: Game) -> Vec<u8> {
    let (width, height) = game.region.picture();
    // The first point of the picture on a television.
    let (mode, left, top) = match game.region {
        Region::America => (2, 636, 50),
        Region::Europe => (3, 656, 72),
    };
    let zoom = 3;
    let mut data: Vec<u8> = [mode, height, game.step, left | top << 12 | zoom << 23]
        .iter()
        .flat_map(|word: &u32| word.to_le_bytes())
        .collect();
    let (width, height) = (u64::from(width), u64::from(height));
    data.extend(drawing(&[
        (1, PRMODECONT),
        ((width / 64) << 16, FRAME),
        (1 << 32, ZBUF), // not written
        (0, XYOFFSET),
        ((width - 1) << 16 | (height - 1) << 48, SCISSOR),
        (0x3_0000, TEST), // every point is drawn
        (RECTANGLE, PRIM),
        (BLACK, RGBAQ), // the program puts the colour of the top
        (0, XYZ2),
        (width << 4 | height << 20, XYZ2),
        (0, PRMODECONT + 1),
    ]));
    // The program puts the colour and the two corners.
    data.extend(drawing(&[
        (RECTANGLE, PRIM),
        (BLACK, RGBAQ),
        (0, XYZ2),
        (0, XYZ2),
    ]));
    data
}

/// What an order is for.
const CONTROLLER: u8 = 0x01;
const CARD: u8 = 0x81;

/// Orders for what is plugged in the port `port`. The program keeps the answer to the last.
fn orders(port: u8, orders: &[&[u8]]) -> Vec<u8> {
    let mut list = Vec::new();
    for order in orders {
        list.extend([order.len() as u8, port]);
        list.extend(*order);
    }
    list.push(0);
    list
}

/// Tells the card which page the next order is about.
fn page(order: u8) -> [u8; 9] {
    let [a, b, c, d] = PAGE.to_le_bytes();
    [CARD, order, a, b, c, d, a ^ b ^ c ^ d, 0, 0]
}

/// Reads or writes the 16 bytes of the save.
fn save(order: u8) -> [u8; 22] {
    let mut save = [0; 22];
    save[..3].copy_from_slice(&[CARD, order, 16]);
    save
}

/// Makes a controller tell how far everything is pressed, puts its two motors under the
/// program's control, then reads it, with the strong motor on for the first player.
fn controller(port: u8) -> Vec<u8> {
    const MOTOR: [u8; 2] = [0xFF, 0];
    let mut read = [0; 21];
    read[..5].copy_from_slice(&[CONTROLLER, 0x42, 0, 0, MOTOR[usize::from(port)]]);
    orders(
        port,
        &[
            &[CONTROLLER, 0x43, 0, 1, 0],
            &[CONTROLLER, 0x44, 0, 1, 3, 0, 0, 0, 0],
            &[CONTROLLER, 0x4D, 0, 0, 1, 0xFF, 0xFF, 0xFF, 0xFF],
            &[CONTROLLER, 0x4F, 0, 0xFF, 0xFF, 3, 0, 0, 0],
            &[CONTROLLER, 0x43, 0, 0, 0],
            &read,
        ],
    )
}

/// The registers of the sound chip and their values: a voice plays a square wave without end.
fn tone() -> Vec<u8> {
    const WAVE: u16 = 0x5000;
    const LOUD: u16 = 0x3FFF;
    const PART: u16 = 0x5AC;
    let mut registers = vec![
        (0x59A, 0xC000), // on
        (0x588, 1),      // the voice is heard on both sides
        (0x590, 1),
        (0x598, 0x0FF0),
        (0x788, LOUD),
        (0x78A, LOUD),
        (0x400, LOUD),
        (0x402, LOUD),
        (0x404, 0x1000), // as fast as it is stored
        (0x406, 0x000F), // it starts at once and does not fade
        (0x408, 0x1FC0),
        (0x5AA, WAVE),
    ];
    let block = |head: u16, sample: u16| [head].into_iter().chain([sample; 7]);
    let (start, end) = (0x0400, 0x0300);
    let wave = block(start, 0x3333).chain(block(end, 0xDDDD));
    registers.extend(wave.map(|part| (PART, part)));
    registers.extend([(0x5C2, WAVE), (0x5C6, WAVE), (0x5A0, 1), (0, 0)]);
    registers
        .into_iter()
        .flat_map(|(register, value): (u16, u16)| {
            [register.to_le_bytes(), value.to_le_bytes()].concat()
        })
        .collect()
}

/// The data of the second processor, each part where its code has it.
fn asked(game: Game) -> Vec<u8> {
    const SELECT_TO_ERASE: u8 = 0x21;
    const SELECT_TO_WRITE: u8 = 0x22;
    const SELECT_TO_READ: u8 = 0x23;
    const WRITE: u8 = 0x42;
    const READ: u8 = 0x43;
    const END: u8 = 0x81;
    const ERASE: u8 = 0x82;
    const CARD_PORT: u8 = 0;

    let mut written = save(WRITE);
    written[3..7].copy_from_slice(&SIGNATURE);
    let store: &[&[u8]] = &[
        &page(SELECT_TO_ERASE),
        &[CARD, ERASE, 0, 0],
        &page(SELECT_TO_WRITE),
        &written,
        &[CARD, END, 0, 0],
    ];
    let disc_number = [crate::disc::NUMBER as u8, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    let parts = [
        (
            0x000,
            orders(CARD_PORT, &[&page(SELECT_TO_READ), &save(READ)]),
        ),
        (
            0x040,
            orders(CARD_PORT, if game.saves { store } else { &[] }),
        ),
        (0x0A0, controller(0)),
        (0x100, controller(1)),
        (0x160, disc_number.to_vec()),
        (0x180, tone()),
    ];
    let mut data = Vec::new();
    for (at, part) in parts {
        assert!(data.len() <= at, "{at:#x}");
        data.resize(at, 0);
        data.extend(part);
    }
    data
}

fn with_data(code: &[u32], data: &[u8]) -> Vec<u8> {
    let mut part: Vec<u8> = code.iter().flat_map(|word| word.to_le_bytes()).collect();
    assert!(part.len() <= DATA);
    part.resize(DATA, 0);
    part.extend(data);
    part
}

/// The part of the first processor, as its memory has it.
pub fn first_part(game: Game) -> Vec<u8> {
    with_data(&GAME, &drawn(game))
}

/// The executable, in the ELF format: a part for each processor.
pub fn executable(game: Game) -> Vec<u8> {
    const LOADED: u32 = 1;
    const FOR_DEVICES: u32 = 0x6000_0000;
    let parts = [
        (LOADED, GAME_AT, GAME_ADDRESS, first_part(game)),
        (
            FOR_DEVICES,
            DEVICES_AT,
            0,
            with_data(&DEVICES, &asked(game)),
        ),
    ];
    let mut file = b"\x7FELF\x01\x01\x01".to_vec();
    file.resize(16, 0);
    file.extend([2, 0, 8, 0]); // a program for MIPS
    for word in [1, GAME_ADDRESS, 52, 0, 0x2092_4001] {
        file.extend(u32::to_le_bytes(word));
    }
    for half in [52, 32, parts.len() as u16, 0, 0, 0] {
        file.extend(half.to_le_bytes());
    }
    for (kind, at, address, part) in &parts {
        let size = part.len() as u32;
        for word in [*kind, *at, *address, *address, size, size, 7, 16] {
            file.extend(word.to_le_bytes());
        }
    }
    for (_, at, _, part) in &parts {
        assert!(file.len() <= *at as usize);
        file.resize(*at as usize, 0);
        file.extend(part);
    }
    file
}

/// The image of the memory that a console starts from: the code, then the table of its files,
/// which gives the version.
pub fn system_software() -> Vec<u8> {
    const SIZE: usize = 4 << 20;
    const CALL_AT: usize = 0x380;
    const VERSION: &[u8; 16] = b"0100PC20261225\0\0";

    let bytes = |code: &[u32]| -> Vec<u8> { code.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let mut image = bytes(&START);
    assert!(image.len() <= CALL_AT);
    image.resize(CALL_AT, 0);
    image.extend(bytes(&CALL));
    image.resize(image.len().next_multiple_of(16), 0);

    let code = image.len();
    let files: [(&[u8], usize); 4] = [
        (b"RESET", code),
        (b"ROMDIR", 4 * 16),
        (b"ROMVER", VERSION.len()),
        (b"", 0),
    ];
    for (name, size) in files {
        let mut entry = name.to_vec();
        entry.resize(12, 0);
        entry.extend((size as u32).to_le_bytes());
        image.extend(entry);
    }
    image.extend(VERSION);
    image.resize(SIZE, 0);
    image
}
