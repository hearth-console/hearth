//! The settings that an engine is started with, for the recipe to give its
//! programs.

use bathynomos_engine::{
    ButtonLabels, ConfirmButton, ControllerHints, Picture, PictureSettings, Surround,
};
use bathynomos_recipe::SettingValues;
use clap::{ArgAction, Args};

/// The settings of the console, which reach the program through its recipe
/// (`protocols/engine-manifest.md`).
#[derive(Debug, Args)]
pub struct Settings {
    #[arg(long)]
    language: String,

    #[arg(long, value_name = "SIZE")]
    interface_size: String,

    #[arg(long, action = ArgAction::Set, value_name = "BOOL")]
    reduced_motion: bool,

    #[arg(long, value_enum)]
    button_labels: ButtonLabels,

    #[arg(long, value_enum)]
    confirm_button: ConfirmButton,

    #[arg(long, value_enum)]
    picture: Picture,

    #[arg(long, value_enum)]
    surround: Surround,

    #[arg(long, action = ArgAction::Set, value_name = "BOOL")]
    fill_screen: bool,

    #[arg(long, action = ArgAction::Set, value_name = "BOOL")]
    pub vibration: bool,

    /// The name of the profile, as the player typed it.
    #[arg(long, allow_hyphen_values = true, value_name = "NAME")]
    player: String,
}

impl Settings {
    pub fn picture(&self) -> PictureSettings {
        PictureSettings {
            picture: self.picture,
            surround: self.surround,
            fill_screen: self.fill_screen,
        }
    }

    pub fn controller(&self) -> ControllerHints {
        ControllerHints {
            button_labels: self.button_labels,
            confirm_button: self.confirm_button,
        }
    }

    pub fn values(&self) -> SettingValues {
        SettingValues {
            language: self.language.clone(),
            interface_size: self.interface_size.clone(),
            reduced_motion: self.reduced_motion.to_string(),
            button_labels: self.button_labels.as_str().to_owned(),
            confirm_button: self.confirm_button.as_str().to_owned(),
            picture: self.picture.as_str().to_owned(),
            surround: self.surround.as_str().to_owned(),
            fill_screen: self.fill_screen.to_string(),
            vibration: self.vibration.to_string(),
            player: self.player.clone(),
        }
    }
}
