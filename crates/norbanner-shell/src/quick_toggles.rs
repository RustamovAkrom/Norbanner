//! Quick Actions for Wi-Fi, Bluetooth, the default microphone and Windows
//! Settings. Focus is deliberately a Settings shortcut: Windows does not
//! expose a stable public desktop API that reports and changes the complete
//! Focus Assist / Do Not Disturb state without changing unrelated toast policy.
//!
//! Hardware-backed toggles only report a new state after Windows confirms it.

use windows::Win32::{
    Media::Audio::{
        Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
        eConsole,
    },
    System::Com::{CLSCTX_ALL, CoCreateInstance},
};

/// Identifies one quick toggle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToggleKind {
    Wifi,
    Bluetooth,
    Microphone,
    WindowsSettings,
    Focus,
}

impl ToggleKind {
    pub const ALL: [Self; 5] = [
        Self::Wifi,
        Self::Bluetooth,
        Self::Microphone,
        Self::WindowsSettings,
        Self::Focus,
    ];

    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Self::Wifi => 0,
            Self::Bluetooth => 1,
            Self::Microphone => 2,
            Self::WindowsSettings => 3,
            Self::Focus => 4,
        }
    }
}

/// What a toggle represents on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleValue {
    /// A real binary state (`on` = enabled; for the microphone, unmuted).
    State { on: bool },
    /// A momentary action that opens Windows Settings; has no on/off state.
    SettingsShortcut,
    /// Hardware or API missing: shown disabled, never simulated.
    Unavailable,
}

/// One toggle's presentation state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToggleView {
    pub value: ToggleValue,
    pub busy: bool,
    /// Set briefly after a failed operation so the UI can show an error hint.
    pub failed: bool,
}

impl Default for ToggleView {
    fn default() -> Self {
        Self {
            value: ToggleValue::Unavailable,
            busy: false,
            failed: false,
        }
    }
}

impl ToggleView {
    #[must_use]
    pub fn active(self) -> bool {
        match self.value {
            ToggleValue::State { on } => on,
            ToggleValue::SettingsShortcut | ToggleValue::Unavailable => false,
        }
    }

    /// The switch position to draw, if this is a binary toggle.
    #[must_use]
    pub fn switch_checked(self) -> Option<bool> {
        match self.value {
            ToggleValue::State { on } => Some(on),
            ToggleValue::SettingsShortcut | ToggleValue::Unavailable => None,
        }
    }
}

/// Pure state holder for the five controls. Refreshes never overwrite a
/// control while an operation is in flight, and failures keep the last
/// confirmed value rather than inventing one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuickToggleStates {
    views: [ToggleView; 5],
}

impl QuickToggleStates {
    #[must_use]
    pub fn view(&self, kind: ToggleKind) -> ToggleView {
        self.views[kind.index()]
    }

    /// Marks a toggle operation as starting.
    pub fn begin(&mut self, kind: ToggleKind) {
        let view = &mut self.views[kind.index()];
        if view.value != ToggleValue::Unavailable {
            view.busy = true;
            view.failed = false;
        }
    }

    /// Applies a confirmed operation result (or records its failure).
    pub fn complete(&mut self, kind: ToggleKind, result: Result<ToggleValue, String>) -> bool {
        let view = &mut self.views[kind.index()];
        view.busy = false;
        match result {
            Ok(value) => {
                view.value = value;
                view.failed = false;
                true
            }
            Err(_) => {
                view.failed = true;
                false
            }
        }
    }

    /// Updates a toggle from a background read; ignored while busy.
    pub fn refresh(&mut self, kind: ToggleKind, value: ToggleValue) {
        let view = &mut self.views[kind.index()];
        if view.busy {
            return;
        }
        view.value = value;
        view.failed = false;
    }
}

fn mic_endpoint() -> Option<IAudioEndpointVolume> {
    // SAFETY: Standard COM creation and activation; objects release on drop.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .ok()?;
        device
            .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
            .ok()
    }
}

/// Whether the default capture endpoint is unmuted (`true` = mic ready).
#[must_use]
pub fn microphone_on() -> Option<bool> {
    let endpoint = mic_endpoint()?;
    // SAFETY: Live endpoint volume object.
    unsafe { endpoint.GetMute().ok() }.map(|muted| !muted.as_bool())
}

/// Sets the default capture endpoint's mute state and confirms it.
pub fn set_microphone_on(on: bool) -> Result<ToggleValue, String> {
    let endpoint = mic_endpoint().ok_or_else(|| "no microphone".to_string())?;
    // SAFETY: Live endpoint volume object.
    unsafe { endpoint.SetMute(!on, std::ptr::null()) }.map_err(|e| e.to_string())?;
    let muted = unsafe { endpoint.GetMute() }
        .map_err(|e| e.to_string())?
        .as_bool();
    if muted == on {
        return Err("microphone mute state did not change".to_string());
    }
    Ok(ToggleValue::State { on: !muted })
}

pub fn wifi_value() -> ToggleValue {
    crate::wifi::radio_state_checked()
        .map_or(ToggleValue::Unavailable, |on| ToggleValue::State { on })
}

pub fn bluetooth_value() -> ToggleValue {
    crate::bluetooth::radio_state_checked()
        .map_or(ToggleValue::Unavailable, |on| ToggleValue::State { on })
}

pub fn set_wifi(on: bool) -> Result<ToggleValue, String> {
    crate::wifi::set_radio_checked(on).map(|on| ToggleValue::State { on })
}

pub fn set_bluetooth(on: bool) -> Result<ToggleValue, String> {
    crate::bluetooth::set_radio_checked(on).map(|on| ToggleValue::State { on })
}

/// Focus Assist / Do Not Disturb is a settings shortcut rather than a fake
/// switch backed by the unrelated toast-enabled registry value.
#[must_use]
pub fn focus_value() -> ToggleValue {
    ToggleValue::SettingsShortcut
}

/// Reads every hardware-backed toggle once. Call on a worker thread (radio
/// access and Core Audio may block briefly).
#[must_use]
pub fn read_states() -> [(ToggleKind, ToggleValue); 5] {
    [
        (ToggleKind::Wifi, wifi_value()),
        (ToggleKind::Bluetooth, bluetooth_value()),
        (
            ToggleKind::Microphone,
            microphone_on().map_or(ToggleValue::Unavailable, |on| ToggleValue::State { on }),
        ),
        (ToggleKind::Focus, focus_value()),
        (ToggleKind::WindowsSettings, ToggleValue::SettingsShortcut),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_indices_are_unique_and_complete() {
        let mut indices: Vec<usize> = ToggleKind::ALL.iter().map(|k| k.index()).collect();
        indices.sort_unstable();
        assert_eq!(indices, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn optimistic_changes_are_not_shown_before_confirmation() {
        let mut states = QuickToggleStates::default();
        states.refresh(ToggleKind::Wifi, ToggleValue::State { on: false });
        states.begin(ToggleKind::Wifi);
        assert_eq!(
            states.view(ToggleKind::Wifi).switch_checked(),
            Some(false),
            "value must stay at the confirmed state while busy"
        );
        assert!(states.view(ToggleKind::Wifi).busy);
        // A background refresh while busy must not race the pending change.
        states.refresh(ToggleKind::Wifi, ToggleValue::State { on: false });
        assert_eq!(states.view(ToggleKind::Wifi).switch_checked(), Some(false));
        assert!(states.complete(ToggleKind::Wifi, Ok(ToggleValue::State { on: true })));
        assert_eq!(states.view(ToggleKind::Wifi).switch_checked(), Some(true));
        assert!(!states.view(ToggleKind::Wifi).busy);
    }

    #[test]
    fn failures_keep_confirmed_state_and_flag_error() {
        let mut states = QuickToggleStates::default();
        states.refresh(ToggleKind::Bluetooth, ToggleValue::State { on: true });
        states.begin(ToggleKind::Bluetooth);
        assert!(!states.complete(ToggleKind::Bluetooth, Err("denied".into())));
        let view = states.view(ToggleKind::Bluetooth);
        assert_eq!(view.switch_checked(), Some(true));
        assert!(view.failed);
        assert!(!view.busy);
    }

    #[test]
    fn unsupported_hardware_cannot_enter_busy_state() {
        let mut states = QuickToggleStates::default();
        states.begin(ToggleKind::Microphone);
        assert!(!states.view(ToggleKind::Microphone).busy);
        assert_eq!(states.view(ToggleKind::Microphone).switch_checked(), None);
    }

    #[test]
    fn windows_settings_is_never_a_fake_binary_switch() {
        let view = ToggleView {
            value: ToggleValue::SettingsShortcut,
            busy: false,
            failed: false,
        };
        assert!(!view.active());
        assert_eq!(view.switch_checked(), None);
    }

    #[test]
    fn focus_is_a_settings_shortcut_on_every_supported_windows_build() {
        assert_eq!(focus_value(), ToggleValue::SettingsShortcut);
    }

    #[test]
    fn settings_shortcuts_are_not_fake_binary_switches() {
        assert_eq!(focus_value(), ToggleValue::SettingsShortcut);
        let view = ToggleView {
            value: focus_value(),
            busy: false,
            failed: false,
        };
        assert!(!view.active());
        assert_eq!(view.switch_checked(), None);
    }
}
