//! The test game of each system that saves in the host's container, played on
//! the kept save of its system.

use crate::support::harness::{GameHost as _, Launch};
use crate::support::kept::{Run, read_kept_save};
use crate::{
    BLASTEM, Core, GEARSYSTEM, GEARSYSTEM_GAME_GEAR, MELONDS_DS, MESEN, MESEN_S, MGBA, Outputs,
    Picture, SAMEBOY, SAMEBOY_COLOR, SERIAL, core_library, manifest_arguments,
};

fn check(core: &Core) -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let library = core_library(core.name)?;
    let arguments = manifest_arguments(core.name)?;
    let game = (core.game)();
    let picture = Picture::new(core, Outputs::One)?;
    read_kept_save(
        core.system,
        |session, run| {
            let running = session.start_game(&Launch {
                core: &library,
                system: core.system,
                file_name: game.file_name,
                content: &game.rom,
                options: &arguments.iter().map(String::as_str).collect::<Vec<_>>(),
                cache: None,
                console_saves: None,
            })?;
            running.connect()?;
            let shown = match run {
                Run::First => game.first,
                Run::Kept => game.again,
            };
            picture.wait_for(session, shown, &running)?;
            Ok(running)
        },
        |session| {
            session.save_dir().is_ok_and(|saves| {
                bathynomos_test_save::saved_ram(&saves).is_some_and(|ram| game.is_saved(&ram))
            })
        },
    )
}

#[test]
fn a_kept_nes_save_is_read() -> anyhow::Result<()> {
    check(&MESEN)
}

#[test]
fn a_kept_snes_save_is_read() -> anyhow::Result<()> {
    check(&MESEN_S)
}

#[test]
fn a_kept_gba_save_is_read() -> anyhow::Result<()> {
    check(&MGBA)
}

#[test]
fn a_kept_mega_drive_save_is_read() -> anyhow::Result<()> {
    check(&BLASTEM)
}

#[test]
fn a_kept_master_system_save_is_read() -> anyhow::Result<()> {
    check(&GEARSYSTEM)
}

#[test]
fn a_kept_game_gear_save_is_read() -> anyhow::Result<()> {
    check(&GEARSYSTEM_GAME_GEAR)
}

#[test]
fn a_kept_game_boy_save_is_read() -> anyhow::Result<()> {
    check(&SAMEBOY)
}

#[test]
fn a_kept_game_boy_color_save_is_read() -> anyhow::Result<()> {
    check(&SAMEBOY_COLOR)
}

#[test]
fn a_kept_nintendo_ds_save_is_read() -> anyhow::Result<()> {
    check(&MELONDS_DS)
}
