//! The memory of a console as the conditions of achievements address it, found in what a
//! libretro core shows of it.

#![allow(unsafe_code)]

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::mem::MaybeUninit;

const MAX_REGIONS: usize = 32;

/// The consoles that BathynomOS plays and the service knows, by its numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Console {
    MegaDrive = 1,
    SuperNintendo = 3,
    GameBoy = 4,
    GameBoyAdvance = 5,
    GameBoyColor = 6,
    Nintendo = 7,
    MasterSystem = 11,
    PlayStation = 12,
    GameGear = 15,
    GameCube = 16,
    NintendoDs = 18,
    Wii = 19,
    PlayStation2 = 21,
    Dreamcast = 40,
    Psp = 41,
}

impl Console {
    /// The console that has this id on BathynomOS (`protocols/engine-manifest.md`).
    pub fn of_system(system: &str) -> Option<Self> {
        Some(match system {
            "dc" => Self::Dreamcast,
            "gb" => Self::GameBoy,
            "gba" => Self::GameBoyAdvance,
            "gbc" => Self::GameBoyColor,
            "gc" => Self::GameCube,
            "gg" => Self::GameGear,
            "md" => Self::MegaDrive,
            "nds" => Self::NintendoDs,
            "nes" => Self::Nintendo,
            "ps1" => Self::PlayStation,
            "ps2" => Self::PlayStation2,
            "psp" => Self::Psp,
            "sms" => Self::MasterSystem,
            "snes" => Self::SuperNintendo,
            "wii" => Self::Wii,
            _ => return None,
        })
    }
}

/// `retro_memory_descriptor`
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Block {
    pub flags: u64,
    pub data: *mut c_void,
    pub offset: usize,
    pub start: usize,
    pub select: usize,
    pub disconnect: usize,
    pub len: usize,
    pub address_space: *const c_char,
}

/// `retro_memory_map`
#[repr(C)]
pub struct MemoryMap {
    pub blocks: *const Block,
    pub count: c_uint,
}

/// `rc_libretro_core_memory_info_t`
#[repr(C)]
struct CoreMemory {
    data: *mut u8,
    size: usize,
}

type GetCoreMemory = extern "C" fn(kind: u32, memory: *mut CoreMemory);

/// `rc_libretro_memory_regions_t`
#[repr(C)]
struct Regions {
    data: [*mut u8; MAX_REGIONS],
    size: [usize; MAX_REGIONS],
    total_size: usize,
    count: u32,
}

unsafe extern "C" {
    fn rc_libretro_memory_init(
        regions: *mut Regions,
        map: *const MemoryMap,
        get_core_memory: GetCoreMemory,
        console: u32,
    ) -> c_int;
    fn rc_libretro_memory_find(regions: *const Regions, address: u32) -> *mut u8;
    fn rc_libretro_memory_read(
        regions: *const Regions,
        address: u32,
        buffer: *mut u8,
        bytes: u32,
    ) -> u32;
}

type CoreMemoryReader<'a> = &'a dyn Fn(u32) -> (*mut u8, usize);

thread_local! {
    /// What answers [`get_core_memory`] during a call: `rcheevos` passes it nothing that
    /// tells one core from another.
    static CORE_MEMORY: Cell<Option<CoreMemoryReader<'static>>> = const { Cell::new(None) };
}

/// Where each part of a console's memory is in this process.
pub struct Memory(Regions);

impl Memory {
    /// From the blocks that the core describes, or, when it describes none, from the
    /// memories that `core_memory` gives for a `RETRO_MEMORY_*`: where it is and its size.
    ///
    /// `None` when nothing of what the console has was found.
    ///
    /// # Safety
    /// Each block, and each memory that `core_memory` gives, must be readable over its whole
    /// length for as long as the result lives. What another thread writes there while it is
    /// read is found as it was or as it becomes: the bytes are copied by `rcheevos`, and no
    /// reference to them is ever made.
    pub unsafe fn new(
        console: Console,
        blocks: &[Block],
        core_memory: &dyn Fn(u32) -> (*mut u8, usize),
    ) -> Option<Self> {
        let map = MemoryMap {
            blocks: blocks.as_ptr(),
            count: c_uint::try_from(blocks.len()).ok()?,
        };
        let mut regions = MaybeUninit::uninit();
        // SAFETY: only the lifetime changes, and the reader is taken back before this
        // function returns.
        let reader = unsafe {
            std::mem::transmute::<CoreMemoryReader<'_>, CoreMemoryReader<'static>>(core_memory)
        };
        CORE_MEMORY.set(Some(reader));
        // SAFETY: the map and its blocks live during the call, which writes the regions
        // whatever it returns.
        let (found, regions) = unsafe {
            let found = rc_libretro_memory_init(
                regions.as_mut_ptr(),
                &map,
                get_core_memory,
                console as u32,
            );
            (found, regions.assume_init())
        };
        CORE_MEMORY.set(None);
        (found != 0).then_some(Self(regions))
    }

    /// Whether the core shows something at an address.
    pub fn has(&self, address: u32) -> bool {
        // SAFETY: the call only looks in the regions.
        !unsafe { rc_libretro_memory_find(&raw const self.0, address) }.is_null()
    }

    /// Copies the bytes from an address on. Those that the core does not show stay as they
    /// are in `bytes`.
    pub fn read(&self, address: u32, bytes: &mut [u8]) {
        let count = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        // SAFETY: the regions are readable by the contract of `new`, and `count` bytes at
        // most are written.
        unsafe { rc_libretro_memory_read(&raw const self.0, address, bytes.as_mut_ptr(), count) };
    }
}

extern "C" fn get_core_memory(kind: u32, memory: *mut CoreMemory) {
    let (data, size) = match CORE_MEMORY.get() {
        Some(reader) => reader(kind),
        None => (std::ptr::null_mut(), 0),
    };
    // SAFETY: `rcheevos` passes a place to write the answer in.
    unsafe { memory.write(CoreMemory { data, size }) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYSTEM_RAM: u32 = 2;

    fn block(data: &mut [u8], start: usize) -> Block {
        Block {
            flags: 0,
            data: data.as_mut_ptr().cast(),
            offset: 0,
            start,
            select: 0,
            disconnect: 0,
            len: data.len(),
            address_space: std::ptr::null(),
        }
    }

    fn byte(memory: &Option<Memory>, address: u32) -> Option<u8> {
        let mut byte = [0];
        let memory = memory.as_ref()?;
        memory.read(address, &mut byte);
        memory.has(address).then_some(byte[0])
    }

    fn nothing(_: u32) -> (*mut u8, usize) {
        (std::ptr::null_mut(), 0)
    }

    #[test]
    fn a_block_is_read_where_the_console_has_it() {
        // The Game Boy Advance has its 32 KiB at 0x03000000, which the service puts first.
        let mut internal = vec![0; 0x8000];
        internal[0x10] = 7;
        let blocks = [block(&mut internal, 0x0300_0000)];
        // SAFETY: the block outlives the memory.
        let memory = unsafe { Memory::new(Console::GameBoyAdvance, &blocks, &nothing) };
        assert_eq!(byte(&memory, 0x10), Some(7));
        assert_eq!(
            byte(&memory, 0x8010),
            None,
            "nothing shows the external memory"
        );
    }

    #[test]
    fn a_core_that_describes_nothing_is_read_through_its_memories() {
        let mut ram = vec![0; 0x2_0000];
        ram[0x1_0002] = 9;
        let (data, size) = (ram.as_mut_ptr(), ram.len());
        let core = |kind| {
            if kind == SYSTEM_RAM {
                (data, size)
            } else {
                nothing(kind)
            }
        };
        // SAFETY: the memory of the core outlives the result.
        let memory = unsafe { Memory::new(Console::SuperNintendo, &[], &core) };
        assert_eq!(byte(&memory, 0x1_0002), Some(9));
        assert_eq!(byte(&memory, u32::MAX), None);
    }

    #[test]
    fn a_core_that_shows_nothing_has_no_memory() {
        // SAFETY: there is nothing to read.
        let memory = unsafe { Memory::new(Console::Psp, &[], &nothing) };
        assert!(memory.is_none());
    }
}
