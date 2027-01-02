//! The disc: an ISO 9660 volume with the game's program and what names it.

use crate::Region;

const SECTOR: usize = 2048;

/// Where its parts are, in sectors. The system software reads the program where it is.
const VOLUME: usize = 16;
const FOLDER: usize = 18;
const SETTINGS: usize = 19;
/// Holds the number of the disc, for the program.
pub const NUMBER: usize = 20;
const PROGRAM: usize = 32;
/// The system software reads as many from the program on.
const END: usize = PROGRAM + 32;

fn put(image: &mut [u8], at: usize, bytes: &[u8]) {
    image[at..][..bytes.len()].copy_from_slice(bytes);
}

/// A number as ISO 9660 has it, in both orders of bytes.
fn both(number: usize) -> Vec<u8> {
    let number = number as u32;
    [number.to_le_bytes(), number.to_be_bytes()].concat()
}

/// The entry of a folder for the file or the folder `name`.
fn record(name: &[u8], sector: usize, size: usize) -> Vec<u8> {
    const IS_FOLDER: u8 = 2;
    let mut record = vec![0; 33];
    put(&mut record, 2, &both(sector));
    put(&mut record, 10, &both(size));
    record[25] = if name.len() == 1 { IS_FOLDER } else { 0 };
    put(&mut record, 28, &[1, 0, 0, 1]);
    record[32] = name.len() as u8;
    record.extend(name);
    record.resize(record.len().next_multiple_of(2), 0);
    record[0] = record.len() as u8;
    record
}

/// The disc `number` of the game, from 0.
pub fn iso(region: Region, number: u8, program: &[u8]) -> Vec<u8> {
    let mut image = vec![0; END * SECTOR];
    let (serial, picture) = match region {
        Region::America => ("SLUS", "NTSC"),
        Region::Europe => ("SLES", "PAL"),
    };
    let name = format!("{serial}_000.0{number}");
    let settings = format!("BOOT2 = cdrom0:\\{name};1\r\nVER = 1.00\r\nVMODE = {picture}\r\n");

    let folder = record(b"\0", FOLDER, SECTOR);
    let volume = VOLUME * SECTOR;
    put(&mut image, volume, b"\x01CD001\x01");
    put(&mut image, volume + 8, &[b' '; 64]);
    put(&mut image, volume + 8, b"PLAYSTATION");
    put(&mut image, volume + 80, &both(END));
    put(&mut image, volume + 120, &[1, 0, 0, 1, 1, 0, 0, 1]);
    put(&mut image, volume + 128, &[0, 8, 8, 0]);
    put(&mut image, volume + 156, &folder);
    put(&mut image, volume + SECTOR, b"\xFFCD001\x01");
    let entries = [
        folder,
        record(b"\x01", FOLDER, SECTOR),
        record(format!("{name};1").as_bytes(), PROGRAM, program.len()),
        record(b"SYSTEM.CNF;1", SETTINGS, settings.len()),
    ];
    put(&mut image, FOLDER * SECTOR, &entries.concat());
    put(&mut image, SETTINGS * SECTOR, settings.as_bytes());
    image[NUMBER * SECTOR] = number;
    put(&mut image, PROGRAM * SECTOR, program);
    image
}
