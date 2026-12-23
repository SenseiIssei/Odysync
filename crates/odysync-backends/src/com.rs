//! Entering and leaving COM on the thread that needs it.

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

/// COM is open as long as this lives, which must be longer than every object
/// made in it.
pub(crate) struct Apartment(());

impl Apartment {
    pub(crate) fn enter() -> windows::core::Result<Self> {
        // SAFETY: left again when this is dropped.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Self(()))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: as often as it was entered.
        unsafe { CoUninitialize() };
    }
}
