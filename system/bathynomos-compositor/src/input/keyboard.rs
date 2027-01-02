//! Keyboard keys (ADR 0011): which go to the shell and which to a client.

use std::sync::PoisonError;

use smithay::backend::input::KeyState;
use smithay::input::keyboard::{FilterResult, Keycode, Keysym, XkbConfig};
use smithay::utils::SERIAL_COUNTER;

use crate::input::{ShellInput, SystemKey, console_action};
use crate::state::State;

impl State {
    /// Follows a key of the input device `device`. The keys of a keyboard that
    /// is folded back are dropped, but for those of the buttons on the side of
    /// the machine, which may be wired as part of it.
    pub fn keyboard_key(
        &mut self,
        device: &str,
        keycode: Keycode,
        key_state: KeyState,
        time_ms: u32,
    ) {
        let on_the_side = self
            .key_syms(keycode)
            .into_iter()
            .filter_map(SystemKey::from_keysym)
            .any(SystemKey::is_on_the_side);
        if on_the_side || self.bathynomos.keyboards.takes(device, keycode, key_state) {
            self.type_key(keycode, key_state, time_ms);
        }
    }

    /// Follows what the shell says is printed on the keys; `variant` may be
    /// empty.
    pub fn set_keyboard_layout(&mut self, layout: &str, variant: &str) {
        // A new keymap starts a new keyboard state, which would drop Caps Lock.
        let wanted = (layout.to_owned(), variant.to_owned());
        if self.bathynomos.keyboard_layout.as_ref() == Some(&wanted) {
            return;
        }
        let Some(keyboard) = self.bathynomos.seat.get_keyboard() else {
            return;
        };
        let config = XkbConfig {
            layout,
            variant,
            ..XkbConfig::default()
        };
        match keyboard.set_xkb_config(self, config) {
            Ok(()) => self.bathynomos.keyboard_layout = Some(wanted),
            Err(error) => tracing::warn!(layout, variant, %error, "cannot use a keyboard layout"),
        }
    }

    /// The keysyms of a key at the first level of the active layout.
    fn key_syms(&mut self, keycode: Keycode) -> Vec<Keysym> {
        let Some(keyboard) = self.bathynomos.seat.get_keyboard() else {
            return Vec::new();
        };
        keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().unwrap_or_else(PoisonError::into_inner);
            xkb.raw_syms_for_key_in_layout(keycode, xkb.active_layout())
                .to_vec()
        })
    }

    /// Super, the overview key and Print go to the shell as the controller's
    /// actions, and system keys go to the shell; other keys go to the focused
    /// client. The first are recognised before the keyboard state takes the
    /// key. Every key is activity but the power key, which must not light a
    /// screen it is about to turn off.
    pub(super) fn type_key(&mut self, keycode: Keycode, key_state: KeyState, time_ms: u32) {
        if self.send_key(keycode, key_state, time_ms) != Some(SystemKey::Power) {
            self.bathynomos.player_active();
        }
    }

    /// Returns the system key, if it is one.
    fn send_key(
        &mut self,
        keycode: Keycode,
        key_state: KeyState,
        time_ms: u32,
    ) -> Option<SystemKey> {
        let keyboard = self.bathynomos.seat.get_keyboard()?;
        let pressed = key_state == KeyState::Pressed;
        if let Some(action) = console_action(&self.key_syms(keycode)) {
            let input = ShellInput::Action {
                action,
                pressed,
                time_ms,
            };
            self.bathynomos.shell_input(input, None);
            return None;
        }
        let system_key = keyboard.input(
            self,
            keycode,
            key_state,
            SERIAL_COUNTER.next_serial(),
            time_ms,
            |_, _, keysym| match SystemKey::from_keysym(keysym.modified_sym()) {
                Some(key) => FilterResult::Intercept(key),
                None => FilterResult::Forward,
            },
        );
        if let Some(key) = system_key {
            let input = ShellInput::SystemKey {
                key,
                pressed,
                time_ms,
            };
            self.bathynomos.shell_input(input, None);
        }
        system_key
    }
}
