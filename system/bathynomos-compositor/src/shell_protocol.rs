//! `bathynomos_shell_v1`: roles, foreground control and input for the shell.

use std::cell::Cell;
use std::time::Duration;

use smithay::backend::renderer::utils::with_renderer_surface_state;
use smithay::output::Output;
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};
use smithay::wayland::compositor::with_states;

use crate::displays::DisplayId;
use crate::game_protocol::LAST_SCREEN;
use crate::input::buttons::GameButtons;
use crate::input::controllers::ControllerId;
use crate::input::{
    Appearance, ButtonLabels, ConfirmChoice, ConfirmPlace, ShellInput, SystemKey, UiAction,
};
use crate::layout::{Arrangement, ScreenLayout};
use crate::protocols::bathynomos_shell::bathynomos_display_v1::{self, BathynomosDisplayV1};
use crate::protocols::bathynomos_shell::bathynomos_shell_v1::{self, BathynomosShellV1};
use crate::stage::Foreground;
use crate::state::{Bathynomos, ClientState, State};
use crate::windows::ClientKind;

const VERSION: u32 = 1;

/// The role the shell gave a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellRole {
    Home,
    Overlay,
    Notice,
    Keyboard,
}

/// Per-surface storage of the role; it lasts as long as the surface.
#[derive(Debug, Default)]
struct RoleCell(Cell<Option<ShellRole>>);

/// Per-surface storage of the opacity of the black under an overlay.
#[derive(Debug, Default)]
struct DimCell(Cell<f32>);

/// The opacity of the black under the overlay `surface`, 0 until the shell
/// sets it.
pub fn overlay_dim(surface: &WlSurface) -> f32 {
    with_states(surface, |states| {
        states
            .data_map
            .get::<DimCell>()
            .map_or(0.0, |cell| cell.0.get())
    })
}

/// The role of `surface`, if the shell gave it one.
pub fn role(surface: &WlSurface) -> Option<ShellRole> {
    with_states(surface, |states| {
        states
            .data_map
            .get::<RoleCell>()
            .and_then(|cell| cell.0.get())
    })
}

/// Global data: the global is visible to clients outside any security
/// context only.
pub struct ShellGlobal;

pub fn create_global(display: &DisplayHandle) {
    display.create_global::<State, BathynomosShellV1, ShellGlobal>(VERSION, ShellGlobal);
}

impl GlobalDispatch<BathynomosShellV1, ShellGlobal> for State {
    fn bind(
        state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<BathynomosShellV1>,
        _global_data: &ShellGlobal,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let shell = data_init.init(resource, ());
        if state.bathynomos.shell.is_some() {
            shell.post_error(
                bathynomos_shell_v1::Error::AlreadyBound,
                "another bathynomos_shell_v1 object exists",
            );
            return;
        }
        tracing::info!("shell bound");
        state.bathynomos.shell = Some(shell.clone());
        state.bathynomos.bind_displays();
        if let Some(primary) = state.bathynomos.primary_output() {
            send_primary_output_to(&shell, primary);
        }
        shell.confirm_button(protocol_place(state.bathynomos.confirm_place()));
        send_appearance_to(&shell, &state.bathynomos.hinted);
        state.bathynomos.bind_controllers(&shell);
        state.bathynomos.keyboards.tell_all(&shell);
        shell.primary_touch(state.bathynomos.touch.on_primary().into());
        shell.app_plays(state.bathynomos.app_plays().into());
        for (output, level) in state.bathynomos.unsettled_levels() {
            send_output_level_to(&shell, output, level);
        }
        for output in state.bathynomos.retained_outputs() {
            send_retained_frame_to(&shell, output);
        }
        let games: Vec<String> = state.bathynomos.mapped_games().map(str::to_owned).collect();
        for instance_id in games {
            shell.game_mapped(instance_id);
        }
        shell.foreground(state.bathynomos.stage.foreground().instance_id().to_owned());
        state.bathynomos.arrange();
    }

    fn can_view(client: Client, _global_data: &ShellGlobal) -> bool {
        client
            .get_data::<ClientState>()
            .is_some_and(|data| data.kind == ClientKind::Shell)
    }
}

impl Dispatch<BathynomosShellV1, ()> for State {
    fn request(
        state: &mut Self,
        _client: &Client,
        shell: &BathynomosShellV1,
        request: bathynomos_shell_v1::Request,
        _data: &(),
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            bathynomos_shell_v1::Request::Destroy => {}
            bathynomos_shell_v1::Request::SetRole { surface, role } => {
                let role = match role {
                    WEnum::Value(bathynomos_shell_v1::Role::Home) => ShellRole::Home,
                    WEnum::Value(bathynomos_shell_v1::Role::Overlay) => ShellRole::Overlay,
                    WEnum::Value(bathynomos_shell_v1::Role::Notice) => ShellRole::Notice,
                    WEnum::Value(bathynomos_shell_v1::Role::Keyboard) => ShellRole::Keyboard,
                    WEnum::Unknown(_) => {
                        shell.post_error(bathynomos_shell_v1::Error::Role, "unknown role");
                        return;
                    }
                };
                set_role(state, shell, &surface, role);
            }
            bathynomos_shell_v1::Request::SetOverlayDim { surface, level } => {
                if role(&surface) != Some(ShellRole::Overlay) {
                    shell.post_error(
                        bathynomos_shell_v1::Error::Role,
                        "the surface does not have the overlay role",
                    );
                    return;
                }
                let level = (level as f32).clamp(0.0, 1.0);
                let before = with_states(&surface, |states| {
                    let cell = states.data_map.get_or_insert(DimCell::default);
                    cell.0.replace(level)
                });
                if level != before {
                    state.bathynomos.arrange();
                }
            }
            bathynomos_shell_v1::Request::ShowHome => state.bathynomos.show_home(),
            bathynomos_shell_v1::Request::ShowGame { instance_id } => {
                state.bathynomos.show_game(&instance_id)
            }
            bathynomos_shell_v1::Request::SetGameScreens {
                instance_id,
                layout,
                first_together,
                first_apart,
            } => {
                let layout = layout.into_result().map(screen_layout);
                let (Ok(layout), true) = (layout, first_together.max(first_apart) <= LAST_SCREEN)
                else {
                    shell.post_error(
                        bathynomos_shell_v1::Error::GameScreens,
                        "unknown layout, or a screen that no game has",
                    );
                    return;
                };
                state.bathynomos.set_arrangement(
                    instance_id,
                    Arrangement {
                        layout,
                        first_together,
                        first_apart,
                    },
                );
            }
            bathynomos_shell_v1::Request::TakeOutputPolicy => {
                tracing::info!("the shell takes the output policy");
                state.bathynomos.displays.take_policy();
            }
            bathynomos_shell_v1::Request::ConfigureOutputs {
                serial,
                enabled,
                primary,
            } => {
                if !state.bathynomos.displays.policy_taken() {
                    shell.post_error(
                        bathynomos_shell_v1::Error::OutputPolicy,
                        "the shell has not taken the output policy",
                    );
                    return;
                }
                let Some(enabled) = words(&enabled) else {
                    shell.post_error(
                        bathynomos_shell_v1::Error::OutputIds,
                        "the array is not a list of 32-bit ids",
                    );
                    return;
                };
                state.configure_outputs(&enabled, primary, serial);
            }
            bathynomos_shell_v1::Request::SetOutputLevel {
                output,
                level,
                duration,
            } => {
                if let Some(output) = Output::from_resource(&output) {
                    tracing::info!(
                        output = output.name(),
                        level,
                        duration,
                        "output level requested"
                    );
                    state.set_output_level(
                        &output,
                        level as f32,
                        Duration::from_millis(u64::from(duration)),
                    );
                }
            }
            bathynomos_shell_v1::Request::SetPlayerOrder { controllers } => {
                let Some(ids) = words(&controllers) else {
                    shell.post_error(
                        bathynomos_shell_v1::Error::PlayerOrder,
                        "the array is not a list of 32-bit ids",
                    );
                    return;
                };
                state.bathynomos.set_player_order(&ids);
            }
            bathynomos_shell_v1::Request::SetGameButtons { labels, buttons } => {
                let buttons = words(&buttons).and_then(|values| GameButtons::from_values(&values));
                let (Some(labels), Some(buttons)) = (labels_of(labels), buttons) else {
                    shell.post_error(
                        bathynomos_shell_v1::Error::GameButtons,
                        "unknown labels, or the array is not one game_button per button",
                    );
                    return;
                };
                state
                    .bathynomos
                    .inputplumber
                    .set_game_buttons(labels, buttons);
            }
            bathynomos_shell_v1::Request::SetVibration { enabled } => {
                state.bathynomos.inputplumber.set_vibration(enabled != 0);
            }
            bathynomos_shell_v1::Request::TurnOffBuiltInKeyboards { off } => {
                state.turn_off_built_in_keyboards(off != 0);
            }
            bathynomos_shell_v1::Request::StopVibration => {
                state.bathynomos.inputplumber.stop_vibration()
            }
            bathynomos_shell_v1::Request::SyncInput => {
                state.bathynomos.inputplumber.sync(shell.clone());
            }
            bathynomos_shell_v1::Request::SetConfirmButton { choice } => {
                let choice = match choice.into_result() {
                    Ok(bathynomos_shell_v1::ConfirmChoice::Follow) => ConfirmChoice::Follow,
                    Ok(bathynomos_shell_v1::ConfirmChoice::Bottom) => ConfirmChoice::Bottom,
                    Err(_) => {
                        shell.post_error(
                            bathynomos_shell_v1::Error::ConfirmChoice,
                            "unknown choice of the button that confirms",
                        );
                        return;
                    }
                };
                state.bathynomos.set_confirm(choice);
            }
            bathynomos_shell_v1::Request::SetKeyboardLayout { layout, variant } => {
                state.set_keyboard_layout(&layout, &variant);
            }
        }
    }

    fn destroyed(state: &mut Self, _client: ClientId, shell: &BathynomosShellV1, _data: &()) {
        if state.bathynomos.shell.as_ref() == Some(shell) {
            tracing::info!("shell gone");
            state.bathynomos.shell = None;
            state.turn_off_built_in_keyboards(false);
            state.bathynomos.shell_pressed.clear();
            state.bathynomos.controller_objects.clear();
            state.bathynomos.display_objects.clear();
            state.bathynomos.displays.shell_gone();
            state.bathynomos.forget_absent_games();
            state.bathynomos.end_input(true);
            state.restore_output_levels();
            state.bathynomos.arrange();
        }
    }
}

fn screen_layout(layout: bathynomos_shell_v1::ScreenLayout) -> ScreenLayout {
    use bathynomos_shell_v1::ScreenLayout as Protocol;
    match layout {
        Protocol::Automatic => ScreenLayout::Automatic,
        Protocol::SideBySide => ScreenLayout::SideBySide,
        Protocol::Stacked => ScreenLayout::Stacked,
        Protocol::LargeAndSmall => ScreenLayout::LargeAndSmall,
        Protocol::Single => ScreenLayout::Single,
    }
}

/// The 32-bit integers `array` holds, unless it does not hold whole ones.
fn words(array: &[u8]) -> Option<Vec<u32>> {
    let (chunks, remainder) = array.as_chunks::<{ size_of::<u32>() }>();
    remainder
        .is_empty()
        .then(|| chunks.iter().copied().map(u32::from_ne_bytes).collect())
}

fn set_role(state: &mut State, shell: &BathynomosShellV1, surface: &WlSurface, role: ShellRole) {
    let has_buffer =
        with_renderer_surface_state(surface, |s| s.buffer().is_some()).unwrap_or(false);
    let accepted = with_states(surface, |states| {
        let cell = states.data_map.get_or_insert(RoleCell::default);
        if cell.0.get().is_some() || has_buffer {
            false
        } else {
            cell.0.set(Some(role));
            true
        }
    });
    if accepted {
        state.bathynomos.arrange();
    } else {
        shell.post_error(
            bathynomos_shell_v1::Error::Role,
            "the surface already has a shell role, or has already attached a buffer",
        );
    }
}

impl Bathynomos {
    /// Whether a `bathynomos_shell_v1` object exists.
    pub fn shell_bound(&self) -> bool {
        self.shell.is_some()
    }
}

/// The shell's object of a display: the display's id.
impl Dispatch<BathynomosDisplayV1, DisplayId> for State {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _display: &BathynomosDisplayV1,
        request: bathynomos_display_v1::Request,
        _id: &DisplayId,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            bathynomos_display_v1::Request::Destroy => {}
        }
    }

    fn destroyed(
        state: &mut Self,
        _client: ClientId,
        display: &BathynomosDisplayV1,
        id: &DisplayId,
    ) {
        if state.bathynomos.display_objects.get(id) == Some(display) {
            state.bathynomos.display_objects.remove(id);
        }
    }
}

impl Bathynomos {
    /// Tells the shell that has just bound of every display, then of their
    /// configuration.
    fn bind_displays(&mut self) {
        let ids: Vec<DisplayId> = self.displays.connected().map(|d| d.id).collect();
        for id in ids {
            send_display(self, id);
        }
        send_output_configuration(self, 0);
    }
}

/// Announces the connected display `id`.
pub fn send_display(bathynomos: &mut Bathynomos, id: DisplayId) {
    let (Some(shell), Some(display)) = (
        &bathynomos.shell,
        bathynomos.displays.connected().find(|d| d.id == id),
    ) else {
        return;
    };
    let Some(client) = shell.client() else {
        return;
    };
    let object = match client.create_resource::<BathynomosDisplayV1, DisplayId, State>(
        &bathynomos.display_handle,
        shell.version(),
        id,
    ) {
        Ok(object) => object,
        Err(error) => {
            tracing::warn!(%error, "cannot announce a display");
            return;
        }
    };
    shell.display(&object, id);
    let description = &display.description;
    object.connector(
        description.connector.clone(),
        u32::from(description.built_in),
    );
    if let Some(identity) = description.identity.clone() {
        object.identity(identity.make, identity.model, identity.serial);
    }
    bathynomos.display_objects.insert(id, object);
}

/// Tells the shell that the display `id` is gone.
pub fn send_display_removed(bathynomos: &mut Bathynomos, id: DisplayId) {
    if let Some(object) = bathynomos.display_objects.remove(&id) {
        object.removed();
    }
}

/// Sends the configuration in effect, in answer to the request `serial`, or
/// without one when it is 0.
pub fn send_output_configuration(bathynomos: &Bathynomos, serial: u32) {
    let Some(shell) = &bathynomos.shell else {
        return;
    };
    let configuration = bathynomos.displays.configuration();
    let enabled = configuration
        .enabled
        .iter()
        .flat_map(|id| id.to_ne_bytes())
        .collect();
    shell.output_configuration(serial, enabled, configuration.primary.unwrap_or(0));
}

pub fn send_foreground(bathynomos: &Bathynomos, foreground: &Foreground) {
    if let Some(shell) = &bathynomos.shell {
        shell.foreground(foreground.instance_id().to_owned());
    }
}

pub fn send_game_mapped(bathynomos: &Bathynomos, instance_id: &str) {
    if let Some(shell) = &bathynomos.shell {
        shell.game_mapped(instance_id.to_owned());
    }
}

pub fn send_game_gone(bathynomos: &Bathynomos, instance_id: &str) {
    if let Some(shell) = &bathynomos.shell {
        shell.game_gone(instance_id.to_owned());
    }
}

/// Sends `primary_output` with every `wl_output` the shell bound for it.
pub fn send_primary_output(bathynomos: &Bathynomos) {
    if let (Some(shell), Some(primary)) = (&bathynomos.shell, bathynomos.primary_output()) {
        send_primary_output_to(shell, primary);
    }
}

/// Sends what the shell is told of an output on bind, for a `wl_output` it
/// has just bound: `primary_output`, `output_level` and `retained_frame`,
/// each when it applies to the output.
pub fn output_bound(bathynomos: &Bathynomos, output: &Output, wl_output: &WlOutput) {
    let Some(shell) = &bathynomos.shell else {
        return;
    };
    if !shell.id().same_client_as(&wl_output.id()) {
        return;
    }
    if bathynomos.primary_output() == Some(output) {
        shell.primary_output(wl_output);
    }
    if let Some(level) = bathynomos.unsettled_level(output) {
        shell.output_level(wl_output, f64::from(level));
    }
    if bathynomos.holds_retained_frame(output) {
        shell.retained_frame(wl_output);
    }
}

/// Sends `output_level` with every `wl_output` the shell bound for
/// `output`.
pub fn send_output_level(bathynomos: &Bathynomos, output: &Output, level: f32) {
    if let Some(shell) = &bathynomos.shell {
        send_output_level_to(shell, output, level);
    }
}

fn send_output_level_to(shell: &BathynomosShellV1, output: &Output, level: f32) {
    let Some(client) = shell.client() else {
        return;
    };
    for wl_output in output.client_outputs(&client) {
        shell.output_level(&wl_output, f64::from(level));
    }
}

fn send_retained_frame_to(shell: &BathynomosShellV1, output: &Output) {
    let Some(client) = shell.client() else {
        return;
    };
    for wl_output in output.client_outputs(&client) {
        shell.retained_frame(&wl_output);
    }
}

pub fn send_confirm_button(bathynomos: &Bathynomos) {
    if let Some(shell) = &bathynomos.shell {
        shell.confirm_button(protocol_place(bathynomos.confirm_place()));
    }
}

pub fn send_app_plays(bathynomos: &Bathynomos) {
    if let Some(shell) = &bathynomos.shell {
        shell.app_plays(bathynomos.app_plays().into());
    }
}

pub fn send_appearance(bathynomos: &Bathynomos) {
    if let Some(shell) = &bathynomos.shell {
        send_appearance_to(shell, &bathynomos.hinted);
    }
}

fn send_appearance_to(shell: &BathynomosShellV1, appearance: &Appearance) {
    shell.controller_sheet(appearance.sheet.clone());
    shell.button_labels(protocol_labels(appearance.labels));
}

fn send_primary_output_to(shell: &BathynomosShellV1, primary: &Output) {
    let Some(client) = shell.client() else {
        return;
    };
    for wl_output in primary.client_outputs(&client) {
        shell.primary_output(&wl_output);
    }
}

/// `controller` is the one the input comes from, if it comes from one.
pub fn send_input(bathynomos: &Bathynomos, input: ShellInput, controller: Option<ControllerId>) {
    let Some(shell) = &bathynomos.shell else {
        return;
    };
    let state = |pressed: bool| {
        if pressed {
            bathynomos_shell_v1::State::Pressed
        } else {
            bathynomos_shell_v1::State::Released
        }
    };
    match input {
        ShellInput::Action {
            action,
            pressed,
            time_ms,
        } => shell.action(
            protocol_action(action),
            state(pressed),
            time_ms,
            controller.and_then(|id| bathynomos.controller_objects.get(&id)),
        ),
        ShellInput::SystemKey {
            key,
            pressed,
            time_ms,
        } => {
            let key = match key {
                SystemKey::VolumeUp => bathynomos_shell_v1::SystemKey::VolumeUp,
                SystemKey::VolumeDown => bathynomos_shell_v1::SystemKey::VolumeDown,
                SystemKey::Power => bathynomos_shell_v1::SystemKey::Power,
                SystemKey::Mute => bathynomos_shell_v1::SystemKey::Mute,
                SystemKey::BrightnessUp => bathynomos_shell_v1::SystemKey::BrightnessUp,
                SystemKey::BrightnessDown => bathynomos_shell_v1::SystemKey::BrightnessDown,
            };
            shell.system_key(key, state(pressed), time_ms);
        }
    }
}

fn protocol_action(action: UiAction) -> bathynomos_shell_v1::Action {
    match action {
        UiAction::Accept => bathynomos_shell_v1::Action::Accept,
        UiAction::Back => bathynomos_shell_v1::Action::Back,
        UiAction::Context => bathynomos_shell_v1::Action::Context,
        UiAction::Action => bathynomos_shell_v1::Action::Action,
        UiAction::Option => bathynomos_shell_v1::Action::Option,
        UiAction::Select => bathynomos_shell_v1::Action::Select,
        UiAction::Up => bathynomos_shell_v1::Action::Up,
        UiAction::Down => bathynomos_shell_v1::Action::Down,
        UiAction::Left => bathynomos_shell_v1::Action::Left,
        UiAction::Right => bathynomos_shell_v1::Action::Right,
        UiAction::L1 => bathynomos_shell_v1::Action::L1,
        UiAction::R1 => bathynomos_shell_v1::Action::R1,
        UiAction::L2 => bathynomos_shell_v1::Action::L2,
        UiAction::R2 => bathynomos_shell_v1::Action::R2,
        UiAction::Guide => bathynomos_shell_v1::Action::Guide,
        UiAction::Quick => bathynomos_shell_v1::Action::Quick,
        UiAction::Capture => bathynomos_shell_v1::Action::Capture,
    }
}

fn labels_of(labels: WEnum<bathynomos_shell_v1::ButtonLabels>) -> Option<ButtonLabels> {
    Some(match labels.into_result().ok()? {
        bathynomos_shell_v1::ButtonLabels::Position => ButtonLabels::Position,
        bathynomos_shell_v1::ButtonLabels::Xbox => ButtonLabels::Xbox,
        bathynomos_shell_v1::ButtonLabels::Playstation => ButtonLabels::PlayStation,
        bathynomos_shell_v1::ButtonLabels::Nintendo => ButtonLabels::Nintendo,
    })
}

pub fn protocol_place(place: ConfirmPlace) -> bathynomos_shell_v1::ConfirmPlace {
    match place {
        ConfirmPlace::Bottom => bathynomos_shell_v1::ConfirmPlace::Bottom,
        ConfirmPlace::Right => bathynomos_shell_v1::ConfirmPlace::Right,
    }
}

pub fn protocol_labels(labels: ButtonLabels) -> bathynomos_shell_v1::ButtonLabels {
    match labels {
        ButtonLabels::Position => bathynomos_shell_v1::ButtonLabels::Position,
        ButtonLabels::Xbox => bathynomos_shell_v1::ButtonLabels::Xbox,
        ButtonLabels::PlayStation => bathynomos_shell_v1::ButtonLabels::Playstation,
        ButtonLabels::Nintendo => bathynomos_shell_v1::ButtonLabels::Nintendo,
    }
}
