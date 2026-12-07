//! NVIDIA "Display Mode" (Dynamic Display Switching / Advanced Optimus MUX).
//!
//! NVIDIA publishes no API for this. NVIDIA Control Panel's "Manage Display mode" page reads and
//! writes items of a `DisplayMux` operation through NvXDCore's settings broker (see `nvxd`).
//! Only the driver is needed, not NVIDIA App.
use crate::nvxd::{Entry, StateData, FLAG_CURRENT};
use puwvga_core::BackendError;
use windows::core::GUID;

/// GPU object → its adapter object → the `DisplayMux` operation.
const KEY_GPU_ADAPTER: u32 = 0x1A0001;
const KEY_ADAPTER_DISPLAY_MUX: u32 = 0xD0024;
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

    /// The `DisplayMux` operation, found anew on every call: its id changes when the service
    /// restarts (every boot), so it cannot be kept.
    fn op(&self) -> Option<GUID> {
        self.data
            .gpus()
            .into_iter()
            .flat_map(|gpu| self.data.links(gpu, KEY_GPU_ADAPTER))
            .flat_map(|adapter| self.data.links(adapter, KEY_ADAPTER_DISPLAY_MUX))
            .find(|&op| self.data.read(op, KEY_SUPPORTED, FLAG_CURRENT).is_some())
    }

    pub fn state(&self) -> Option<DdsState> {
        let op = self.op()?;
        let read = |key| self.data.read(op, key, FLAG_CURRENT);
        let flag = |key| read(key).and_then(|v| v.first().copied()).map(|b| b != 0);
        let mux = read(KEY_MUX_STATE).and_then(|v| Some(u32::from_le_bytes(v.get(..4)?.try_into().ok()?)))?;
        let state = DdsState { supported: flag(KEY_SUPPORTED)?, automatic: flag(KEY_AUTOMATIC)?, mux };
        state.supported.then_some(state)
    }

    /// Switches like NVIDIA Control Panel's Apply: `automatic` lets the driver pick the GPU;
    /// otherwise automatic mode is turned off and `mux` (`MUX_IGPU` / `MUX_DGPU`) is forced.
    pub fn set(&self, automatic: bool, mux: u32) -> Result<(), BackendError> {
        let op = self.op().ok_or_else(|| BackendError::Unsupported("Display Mode".into()))?;
        let write = |entry: Entry| {
            self.data
                .write(&[entry])
                .map_err(|e| BackendError::DriverError { code: e.code().0, message: format!("NvXD DisplayMux write: {e}") })
        };
        write(Entry::bool(op, KEY_AUTOMATIC, automatic))?;
        if !automatic {
            write(Entry::u32(op, KEY_MUX_STATE, mux))?;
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
