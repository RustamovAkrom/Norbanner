//! Keeps Windows from sleeping, and optionally from turning the display
//! off, without touching any power plan.
//!
//! `SetThreadExecutionState` applies to the *calling* thread. This service is
//! therefore owned and driven by the shell's main thread, which stays alive
//! for the whole run, and resets to `ES_CONTINUOUS` on disable and on drop
//! (and [`KeepAwake::restore`] is called from `App::drop` before exit).

use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

pub const ES_CONTINUOUS_BITS: u32 = ES_CONTINUOUS.0;
pub const ES_SYSTEM_REQUIRED_BITS: u32 = ES_SYSTEM_REQUIRED.0;
pub const ES_DISPLAY_REQUIRED_BITS: u32 = ES_DISPLAY_REQUIRED.0;

/// A failure to apply or clear the thread execution state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeepAwakeError {
    #[error("SetThreadExecutionState failed")]
    Failed,
}

/// The system call boundary, replaceable in tests.
pub trait ExecutionStateSetter: Send {
    /// Applies `flags`; returns the previous flags, or `None` on failure.
    fn set(&mut self, flags: u32) -> Option<u32>;
}

/// Real `SetThreadExecutionState` calls.
pub struct Win32ExecutionState;

impl ExecutionStateSetter for Win32ExecutionState {
    fn set(&mut self, flags: u32) -> Option<u32> {
        // SAFETY: Plain thread flag call on the caller's own thread.
        let previous = unsafe {
            SetThreadExecutionState(windows::Win32::System::Power::EXECUTION_STATE(flags))
        };
        (previous.0 != 0).then_some(previous.0)
    }
}

/// What is currently requested. Both flags are reported separately so the
/// panel's switches reflect what the user chose; Windows keeps the display
/// on only while the system stays awake too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeepAwakeState {
    pub prevent_sleep: bool,
    pub keep_display_on: bool,
}

impl KeepAwakeState {
    /// The `SetThreadExecutionState` bits for these choices.
    #[must_use]
    pub fn flags(self) -> u32 {
        let mut flags = ES_CONTINUOUS_BITS;
        // Keeping the screen awake also prevents system sleep so the
        // display cannot be held on over a sleeping machine.
        if self.prevent_sleep || self.keep_display_on {
            flags |= ES_SYSTEM_REQUIRED_BITS;
        }
        if self.keep_display_on {
            flags |= ES_DISPLAY_REQUIRED_BITS;
        }
        flags
    }

    #[must_use]
    pub fn active(self) -> bool {
        self.prevent_sleep || self.keep_display_on
    }
}

/// Owns the current execution state of its thread.
pub struct KeepAwake {
    state: KeepAwakeState,
    last_failed: bool,
    setter: Box<dyn ExecutionStateSetter>,
}

impl Default for KeepAwake {
    fn default() -> Self {
        Self::new()
    }
}

impl KeepAwake {
    #[must_use]
    pub fn new() -> Self {
        Self::with_setter(Box::new(Win32ExecutionState))
    }

    #[must_use]
    pub fn with_setter(setter: Box<dyn ExecutionStateSetter>) -> Self {
        Self {
            state: KeepAwakeState::default(),
            last_failed: false,
            setter,
        }
    }

    #[must_use]
    pub fn state(&self) -> KeepAwakeState {
        self.state
    }

    /// Whether the last call to Windows failed (cleared by the next success).
    #[must_use]
    pub fn last_failed(&self) -> bool {
        self.last_failed
    }

    /// Turns system sleep prevention on or off (independent of the display
    /// switch). State only changes once Windows accepts the call.
    pub fn set_prevent_sleep(&mut self, on: bool) -> Result<(), KeepAwakeError> {
        self.apply(KeepAwakeState {
            prevent_sleep: on,
            keep_display_on: self.state.keep_display_on,
        })
    }

    /// Turns display-sleep prevention on or off.
    pub fn set_keep_display_on(&mut self, on: bool) -> Result<(), KeepAwakeError> {
        self.apply(KeepAwakeState {
            prevent_sleep: self.state.prevent_sleep,
            keep_display_on: on,
        })
    }

    fn apply(&mut self, next: KeepAwakeState) -> Result<(), KeepAwakeError> {
        if self.setter.set(next.flags()).is_some() {
            self.state = next;
            self.last_failed = false;
            Ok(())
        } else {
            self.last_failed = true;
            Err(KeepAwakeError::Failed)
        }
    }

    /// Restores normal power behavior (`ES_CONTINUOUS` alone). Best effort on
    /// exit so cleanup can never panic.
    pub fn restore(&mut self) {
        let _ = self.apply(KeepAwakeState::default());
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        self.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct MockInner {
        calls: Vec<u32>,
        fail: bool,
    }

    struct MockSetter(Arc<Mutex<MockInner>>);

    impl ExecutionStateSetter for MockSetter {
        fn set(&mut self, flags: u32) -> Option<u32> {
            let mut inner = self.0.lock().map_err(|_| KeepAwakeError::Failed).ok()?;
            if inner.fail {
                return None;
            }
            inner.calls.push(flags);
            Some(ES_CONTINUOUS_BITS)
        }
    }

    fn mock() -> (KeepAwake, Arc<Mutex<MockInner>>) {
        let inner = Arc::new(Mutex::new(MockInner::default()));
        let awake = KeepAwake::with_setter(Box::new(MockSetter(inner.clone())));
        (awake, inner)
    }

    #[test]
    fn flags_combine_continuous_system_and_display() {
        let base = KeepAwakeState::default();
        assert_eq!(base.flags(), ES_CONTINUOUS_BITS);
        assert!(!base.active());
        let sys = KeepAwakeState {
            prevent_sleep: true,
            keep_display_on: false,
        };
        assert_eq!(sys.flags(), ES_CONTINUOUS_BITS | ES_SYSTEM_REQUIRED_BITS);
        let disp = KeepAwakeState {
            prevent_sleep: false,
            keep_display_on: true,
        };
        assert_eq!(
            disp.flags(),
            ES_CONTINUOUS_BITS | ES_SYSTEM_REQUIRED_BITS | ES_DISPLAY_REQUIRED_BITS
        );
    }

    #[test]
    fn toggling_off_restores_continuous_without_touching_other_flag() -> Result<(), KeepAwakeError>
    {
        let (mut awake, inner) = mock();
        awake.set_prevent_sleep(true)?;
        awake.set_keep_display_on(true)?;
        assert!(awake.state().prevent_sleep && awake.state().keep_display_on);
        awake.set_prevent_sleep(false)?;
        assert!(!awake.state().prevent_sleep);
        assert!(awake.state().keep_display_on);
        assert!(awake.state().active());
        awake.set_keep_display_on(false)?;
        assert!(!awake.state().active());
        let inner = inner.lock().map_err(|_| KeepAwakeError::Failed)?;
        assert_eq!(inner.calls.last(), Some(&ES_CONTINUOUS_BITS));
        Ok(())
    }

    #[test]
    fn failed_api_call_keeps_previous_state_and_recovers() -> Result<(), KeepAwakeError> {
        let (mut awake, inner) = mock();
        {
            let mut m = inner.lock().map_err(|_| KeepAwakeError::Failed)?;
            m.fail = true;
        }
        assert!(awake.set_prevent_sleep(true).is_err());
        assert!(!awake.state().prevent_sleep);
        assert!(awake.last_failed());
        {
            let mut m = inner.lock().map_err(|_| KeepAwakeError::Failed)?;
            m.fail = false;
        }
        awake.set_prevent_sleep(true)?;
        assert!(awake.state().prevent_sleep);
        assert!(!awake.last_failed());
        Ok(())
    }

    #[test]
    fn drop_restores_normal_power_behavior() {
        let (mut awake, inner) = mock();
        assert!(awake.set_prevent_sleep(true).is_ok());
        drop(awake);
        let calls = inner.lock().map(|m| m.calls.clone()).unwrap_or_default();
        assert_eq!(calls.last(), Some(&ES_CONTINUOUS_BITS));
    }
}
