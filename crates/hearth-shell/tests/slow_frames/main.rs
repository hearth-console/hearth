//! On a machine too slow for the refresh of its screen, the boot scene still
//! covers the interface in time as the console stops (`docs/design/lifecycle.md`,
//! "Power off and restart").

use std::error::Error;
use std::pin::Pin;
use std::process::Command;

use cxx_qt::casting::Upcast;
use cxx_qt_lib::{QByteArray, QGuiApplication, QQmlApplicationEngine, QQmlEngine, QUrl};

const CHECK: &str = include_str!("check.qml");
/// Set in the process that checks.
const CHECKS: &str = "SLOW_FRAMES_CHECKS";

/// The render loop of the console advances the animations by frame, unlike the one
/// that Qt chooses without a screen, and Qt reads that choice as the process starts. Qt
/// also has to stay on the first thread, where the harness of Rust runs no test.
fn main() -> Result<(), Box<dyn Error>> {
    if std::env::var_os(CHECKS).is_some() {
        std::process::exit(check());
    }
    let status = Command::new(std::env::current_exe()?)
        .env(CHECKS, "1")
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("QT_QUICK_BACKEND", "software")
        .env("QSG_RENDER_LOOP", "threaded")
        .env("QT_FORCE_STDERR_LOGGING", "1")
        .status()?;
    if !status.success() {
        return Err(format!("the boot scene covers too late: {status}").into());
    }
    Ok(())
}

fn check() -> i32 {
    hearth_shell::bridge::init();
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine
            .on_object_creation_failed(|engine, _| {
                let engine: Pin<&mut QQmlEngine> = engine.upcast_pin();
                engine.exit(-1);
            })
            .release();
    }
    if let Some(engine) = engine.as_mut() {
        engine.load_data(&QByteArray::from(CHECK), &QUrl::from("check.qml"));
    }
    app.as_mut().map_or(-1, |app| app.exec())
}
