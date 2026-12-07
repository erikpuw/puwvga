//! NVIDIA "Display Mode" (Dynamic Display Switching / Advanced Optimus MUX).
//!
//! NVIDIA publishes no API for this. NVIDIA Control Panel's "Manage Display mode" page reads and
//! writes items of a `DisplayMux` operation through NvXDCore's settings broker (see `nvxd`).
//! Only the driver is needed, not NVIDIA App.
use crate::nvxd::{Entry, StateData, FLAG_CURRENT};
use puwvga_core::BackendError;
use windows::core::GUID;

/// The `DisplayMux` operation NVIDIA Control Panel reads and writes.
const OP_DISPLAY_MUX: GUID = GUID::from_u128(0xa65029a8_15a3_49d9_8a84_6e5aab8e0942);
const KEY_MUX_STATE: u32 = 0x7D0001;
const KEY_SUPPORTED: u32 = 0x7D0002;
const KEY_AUTOMATIC: u32 = 0x7D0003;

/// `MuxState` values; equal to `InternalMuxState` in the driver registry.
pub const MUX_IGPU: u32 = 1;
pub const MUX_DGPU: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DdsState {
    pub supported: bool,
    pub automatic: bool,
    pub mux: u32,
}

pub struct Dds {
    data: StateData,
}

// Safety: created and used on the UI thread only (STA); the proxy is never shared across threads.
unsafe impl Send for Dds {}
unsafe impl Sync for Dds {}

impl Dds {
    /// `None` when NVDisplay.Container (and so NvXDCore) is not available.
    pub fn load() -> Option<Self> {
        StateData::connect().map(|data| Self { data })
    }

    fn read(&self, key: u32) -> Option<Vec<u8>> {
        self.data.read(OP_DISPLAY_MUX, key, FLAG_CURRENT)
    }

    fn write(&self, entry: Entry) -> Result<(), BackendError> {
        self.data
            .write(&[entry])
            .map_err(|e| BackendError::DriverError { code: e.code().0, message: format!("NvXD DisplayMux write: {e}") })
    }

    pub fn state(&self) -> Option<DdsState> {
        let flag = |key| self.read(key).and_then(|v| v.first().copied()).map(|b| b != 0);
        let mux = self.read(KEY_MUX_STATE).and_then(|v| Some(u32::from_le_bytes(v.get(..4)?.try_into().ok()?)))?;
        let state = DdsState { supported: flag(KEY_SUPPORTED)?, automatic: flag(KEY_AUTOMATIC)?, mux };
        state.supported.then_some(state)
    }

    /// Switches like NVIDIA Control Panel's Apply: `automatic` lets the driver pick the GPU;
    /// otherwise automatic mode is turned off and `mux` (`MUX_IGPU` / `MUX_DGPU`) is forced.
    pub fn set(&self, automatic: bool, mux: u32) -> Result<(), BackendError> {
        self.write(Entry::bool(OP_DISPLAY_MUX, KEY_AUTOMATIC, automatic))?;
        if !automatic {
            self.write(Entry::u32(OP_DISPLAY_MUX, KEY_MUX_STATE, mux))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs an NVIDIA Advanced Optimus laptop: `cargo test -p puwvga-nvidia -- --ignored`.
    #[test]
    #[ignore]
    fn reads_live_state() {
        let state = Dds::load().expect("NVDisplay.Container").state().expect("DisplayMux supported");
        assert!(matches!(state.mux, MUX_IGPU | MUX_DGPU), "{state:?}");
    }
}
