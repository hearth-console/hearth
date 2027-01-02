//! A core run in the test process with the options of its engine manifest.

use std::collections::VecDeque;
use std::ffi::c_uint;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail, ensure};

use crate::games::Rgb;
use crate::graphics::Graphics;
use crate::libretro::{
    self, CoreLibrary, DEVICE_ANALOG, DEVICE_ID_ANALOG_X, DEVICE_ID_ANALOG_Y,
    DEVICE_ID_JOYPAD_MASK, DEVICE_INDEX_ANALOG_BUTTON, DEVICE_INDEX_ANALOG_LEFT,
    DEVICE_INDEX_ANALOG_RIGHT, DEVICE_JOYPAD, Environment, Frame, Frontend, Geometry,
    HardwareFrame, Language, OptionOverride, Packet, RumbleEffect, Timing,
};
use crate::players::Joining;
use crate::{Played, built_directory, core_library, manifest_values};
use bathynomos_engine_io::input::pad::Mapper;

/// The device of a pointer over the picture, and what is asked of it: the
/// position, and whether it presses.
const DEVICE_POINTER: c_uint = 6;
const POINTER_X: c_uint = 0;
const POINTER_Y: c_uint = 1;
const POINTER_PRESSED: c_uint = 2;

/// The players' controllers and pointer, and what the core plays and draws.
pub struct Player {
    pub pads: Vec<Mapper>,
    /// Where the first player's pointer presses, if it does.
    pub pointer: Option<(i16, i16)>,
    pub sound: Vec<i16>,
    /// Whether the game makes the first player's controller vibrate.
    pub vibrates: bool,
    /// The rows of the last picture, in the core's pixel format.
    pub picture: Vec<u8>,
    /// What the core sent to another console, and what another one sent to it.
    pub sent: Vec<Vec<u8>>,
    pub received: VecDeque<Packet>,
}

impl Player {
    fn pointer(&self, id: c_uint) -> i16 {
        match (self.pointer, id) {
            (Some((x, _)), POINTER_X) => x,
            (Some((_, y)), POINTER_Y) => y,
            (Some(_), POINTER_PRESSED) => 1,
            _ => 0,
        }
    }
}

impl Frontend for Player {
    fn video_frame(&mut self, frame: Option<Frame<'_>>) {
        // No frame: the core repeats the last one.
        let Some(frame) = frame else { return };
        let row = frame.width as usize * frame.format.bytes_per_pixel();
        self.picture.clear();
        for pixels in frame.pixels.chunks(frame.pitch) {
            self.picture.extend_from_slice(&pixels[..row]);
        }
    }

    fn audio(&mut self, samples: &[i16]) {
        self.sound.extend_from_slice(samples);
    }

    fn poll_input(&mut self) {}

    fn input(&self, port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16 {
        if (port, device, index) == (0, DEVICE_POINTER, 0) {
            return self.pointer(id);
        }
        let Some(pad) = self.pads.get(port as usize).map(Mapper::pad) else {
            return 0;
        };
        let buttons = match (device, index, id) {
            (DEVICE_JOYPAD, ..) => pad.buttons,
            (DEVICE_ANALOG, DEVICE_INDEX_ANALOG_LEFT, DEVICE_ID_ANALOG_X) => return pad.left.x,
            (DEVICE_ANALOG, DEVICE_INDEX_ANALOG_LEFT, DEVICE_ID_ANALOG_Y) => return pad.left.y,
            (DEVICE_ANALOG, DEVICE_INDEX_ANALOG_RIGHT, DEVICE_ID_ANALOG_X) => return pad.right.x,
            (DEVICE_ANALOG, DEVICE_INDEX_ANALOG_RIGHT, DEVICE_ID_ANALOG_Y) => return pad.right.y,
            (DEVICE_ANALOG, DEVICE_INDEX_ANALOG_BUTTON, id) => {
                return u16::try_from(id).map_or(0, |button| pad.travel(button));
            }
            _ => return 0,
        };
        if id == DEVICE_ID_JOYPAD_MASK {
            buttons.cast_signed()
        } else {
            (buttons >> id & 1).cast_signed()
        }
    }

    fn geometry_changed(&mut self, _: Geometry) {}

    fn timing_changed(&mut self, _: Timing) {}

    fn set_rumble(&mut self, port: c_uint, _: RumbleEffect, strength: u16) -> bool {
        if port == 0 {
            self.vibrates = strength > 0;
        }
        true
    }

    fn powered_off(&mut self) {}

    fn send_packet(&mut self, _: u16, packet: &[u8], _: bool) {
        self.sent.push(packet.to_vec());
    }

    fn next_packet(&mut self) -> Option<Packet> {
        self.received.pop_front()
    }
}

/// What BathynomOS chooses for a game as it starts.
#[derive(Default)]
struct Choices<'a> {
    /// The option that sets the level of the picture.
    level: Option<&'a str>,
    language: Language,
    /// The machine runs beside another one of the same core, of whose variables it must share
    /// none.
    beside_another: bool,
}

impl<'a> Choices<'a> {
    fn at_level(level: &'a str) -> Choices<'a> {
        Choices {
            level: Some(level),
            ..Choices::default()
        }
    }
}

/// A core running a game.
// Fields drop in order: the core goes before the context it draws with.
pub struct Machine {
    joining: Option<Joining>,
    pub core: libretro::Core,
    /// For a core that draws with the GPU.
    graphics: Option<Graphics>,
    /// The latest frame it drew.
    frame: Option<HardwareFrame>,
    pub player: Player,
    // Holds the directories the core was given.
    directory: tempfile::TempDir,
}

impl Machine {
    /// Loads `rom` in the core `played` with the options of its engine manifest. No
    /// frame has run yet.
    pub fn load<'a>(
        played: impl Into<Played<'a>>,
        file_name: &str,
        rom: Vec<u8>,
        pads: Vec<Mapper>,
    ) -> anyhow::Result<Machine> {
        Self::load_with(played.into(), file_name, rom, pads, Choices::default())
    }

    /// The same without a controller, with `files` in the directory of the game.
    pub fn load_beside<'a>(
        played: impl Into<Played<'a>>,
        file_name: &str,
        rom: Vec<u8>,
        files: &[(&str, Vec<u8>)],
    ) -> anyhow::Result<Machine> {
        let directory = tempfile::tempdir()?;
        let content = directory.path().join(file_name);
        std::fs::write(&content, &rom)?;
        for (name, file) in files {
            std::fs::write(directory.path().join(name), file)?;
        }
        Self::start(
            played.into(),
            directory,
            &content,
            Some(rom),
            None,
            Vec::new(),
            Choices::default(),
        )
    }

    /// The same without a controller, for a player who speaks the language of this code.
    pub fn load_in_language<'a>(
        played: impl Into<Played<'a>>,
        file_name: &str,
        rom: Vec<u8>,
        code: &str,
    ) -> anyhow::Result<Machine> {
        let choices = Choices {
            language: code.into(),
            ..Choices::default()
        };
        Self::load_with(played.into(), file_name, rom, Vec::new(), choices)
    }

    /// The same without a controller, for a machine that is linked to another of the same core.
    pub fn load_linked<'a>(
        played: impl Into<Played<'a>>,
        file_name: &str,
        rom: Vec<u8>,
        number: u16,
    ) -> anyhow::Result<Machine> {
        let choices = Choices {
            beside_another: true,
            ..Choices::default()
        };
        let mut machine = Self::load_with(played.into(), file_name, rom, Vec::new(), choices)?;
        ensure!(machine.core.link(number, &mut machine.player), "no link");
        Ok(machine)
    }

    /// Loads a game of several `discs`, files of the type `extension`, with the disc `first`,
    /// counted from 1, in the drive.
    pub fn load_set<'a>(
        played: impl Into<Played<'a>>,
        extension: &str,
        discs: &[Vec<u8>],
        first: u32,
        pads: Vec<Mapper>,
    ) -> anyhow::Result<Machine> {
        let directory = tempfile::tempdir()?;
        let mut list = String::new();
        for (number, disc) in (1..).zip(discs) {
            let name = format!("{number}.{extension}");
            std::fs::write(directory.path().join(&name), disc)?;
            list += &format!("{name}\n");
        }
        let content = directory.path().join("game.m3u");
        std::fs::write(&content, list)?;
        let first = (first > 1).then(|| {
            let path = directory.path().join(format!("{first}.{extension}"));
            (first, path)
        });
        Self::start(
            played.into(),
            directory,
            &content,
            None,
            first,
            pads,
            Choices::default(),
        )
    }

    /// The same, with what BathynomOS chooses.
    fn load_with(
        played: Played<'_>,
        file_name: &str,
        rom: Vec<u8>,
        pads: Vec<Mapper>,
        choices: Choices<'_>,
    ) -> anyhow::Result<Machine> {
        let directory = tempfile::tempdir()?;
        let content = directory.path().join(file_name);
        std::fs::write(&content, &rom)?;
        Self::start(played, directory, &content, Some(rom), None, pads, choices)
    }

    fn start(
        played: Played<'_>,
        directory: tempfile::TempDir,
        content: &Path,
        data: Option<Vec<u8>>,
        disc: Option<(u32, PathBuf)>,
        pads: Vec<Mapper>,
        choices: Choices<'_>,
    ) -> anyhow::Result<Machine> {
        let c_path = |path: &Path| std::ffi::CString::new(path.as_os_str().as_encoded_bytes());
        let options = manifest_values(played, "--option")?
            .iter()
            .map(String::as_str)
            .chain(choices.level)
            .map(|option| option.parse::<OptionOverride>())
            .collect::<Result<_, _>>()
            .map_err(anyhow::Error::msg)?;
        let system = match manifest_values(played, "--system-dir")?.pop() {
            Some(system) => built_directory(&system)?,
            None => directory.path().to_owned(),
        };
        let environment = Environment::new(c_path(directory.path())?, c_path(&system)?, options)
            .in_language(choices.language);
        let mut path = core_library(played.core)?;
        if choices.beside_another {
            // The loader gives two files their own variables.
            let copy = directory.path().join("core.so");
            std::fs::copy(&path, &copy)?;
            path = copy;
        }
        let mut library = CoreLibrary::open(&path, environment)?;
        if let Some((disc, path)) = disc {
            ensure!(library.start_with_disc(disc, &path), "the core refused");
        }
        let mut core = library.load(content, data)?;
        let joining = manifest_values(played, "--joining-controller")?
            .pop()
            .map(|device| device.parse())
            .transpose()?
            .map(Joining::new);
        let mut player = Player {
            pads,
            pointer: None,
            sound: Vec::new(),
            vibrates: false,
            picture: Vec::new(),
            sent: Vec::new(),
            received: VecDeque::new(),
        };
        Ok(Machine {
            graphics: Graphics::start(&mut core, &mut player)?,
            core,
            joining,
            frame: None,
            player,
            directory,
        })
    }

    /// Checks that each level of the engine manifest of the core `played` makes it draw `rom` at
    /// the level's scale, where the console's own picture has `size`.
    pub fn check_levels<'a>(
        played: impl Into<Played<'a>>,
        file_name: &str,
        rom: &[u8],
        size: (u32, u32),
    ) -> anyhow::Result<()> {
        let played = played.into();
        let levels = manifest_values(played, "--level")?;
        ensure!(!levels.is_empty(), "{} has no levels", played.core);
        for level in &levels {
            let (scale, option) = level.split_once(':').context("a level without a scale")?;
            let scale: u32 = scale.parse()?;
            let mut machine = Self::load_with(
                played,
                file_name,
                rom.to_vec(),
                Vec::new(),
                Choices::at_level(option),
            )?;
            let (geometry, _) = machine.core.av_info();
            ensure!(
                (geometry.width, geometry.height) == (size.0 * scale, size.1 * scale),
                "{level}: {geometry:?}"
            );
        }
        Ok(())
    }

    /// Checks that the core `played`, which draws `rom` at `size` on its console, goes down from
    /// each level of its engine manifest to the one below in play, within two pictures.
    pub fn check_levels_go_down<'a>(
        played: impl Into<Played<'a>>,
        file_name: &str,
        rom: &[u8],
        size: (u32, u32),
    ) -> anyhow::Result<()> {
        let played = played.into();
        let levels = manifest_values(played, "--level")?;
        let mut levels = levels
            .iter()
            .rev()
            .map(|level| level.split_once(':').context("a level without a scale"));
        let (_, richest) = levels.next().context("no levels")??;
        let mut machine = Self::load_with(
            played,
            file_name,
            rom.to_vec(),
            Vec::new(),
            Choices::at_level(richest),
        )?;
        machine.run_until_drawn()?;
        machine.run(30)?;
        for level in levels {
            let (scale, option) = level?;
            let scale: u32 = scale.parse()?;
            let option = option.parse().map_err(anyhow::Error::msg)?;
            machine.core.change_option(option);
            // The first picture may have been under way at the level above.
            for _ in 0..2 {
                machine.frame = None;
                machine.run_until_drawn()?;
            }
            let drawn = machine.frame.context("the core drew nothing")?.size;
            ensure!(
                drawn == (size.0 * scale, size.1 * scale),
                "{drawn:?} at the scale {scale}"
            );
        }
        Ok(())
    }

    /// Where the core keeps the saves it writes itself.
    pub fn save_directory(&self) -> &Path {
        self.directory.path()
    }

    pub fn run(&mut self, frames: usize) -> anyhow::Result<()> {
        for _ in 0..frames {
            if let Some(joining) = &mut self.joining {
                let players = self.player.pads.len();
                self.core
                    .connect(&joining.arrivals(|player| player < players));
            }
            if let Some(frame) = self.core.run(&mut self.player)? {
                self.frame = Some(frame);
            }
        }
        Ok(())
    }

    /// Runs the game until the core draws, after the time its console takes to start.
    fn run_until_drawn(&mut self) -> anyhow::Result<()> {
        const LIMIT: usize = 600;

        for _ in 0..LIMIT {
            self.run(1)?;
            if self.frame.is_some() {
                return Ok(());
            }
        }
        bail!("the core drew nothing within {LIMIT} frames")
    }

    /// The width of the picture the core last drew with the GPU, and its
    /// pixels, row by row from the top.
    pub fn drawn(&self) -> anyhow::Result<Option<(u32, Vec<Rgb>)>> {
        let (Some(graphics), Some(frame)) = (&self.graphics, &self.frame) else {
            return Ok(None);
        };
        Ok(Some((frame.size.0, graphics.read(frame)?)))
    }
}
