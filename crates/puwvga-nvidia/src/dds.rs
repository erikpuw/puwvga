//! NVIDIA "Display Mode" (Dynamic Display Switching / Advanced Optimus MUX).
//!
//! NVIDIA publishes no API for this. NVIDIA Control Panel's "Manage Display mode" page talks to
//! NvXDCore inside the driver's `NVDisplay.Container` service over out-of-proc COM: it reads and
//! writes items of a `DisplayMux` operation through `IStateData` on the `SyncProxy` class. The
//! layouts below come from the MIDL format strings in the driver's `NVXDBat.dll` proxy and a
//! Frida trace of NVIDIA Control Panel (driver r620). Only the driver is needed, not NVIDIA App.
use puwvga_core::BackendError;
use std::ffi::c_void;
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT};
use windows::Win32::Foundation::{E_OUTOFMEMORY, RPC_X_ENUM_VALUE_OUT_OF_RANGE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
};

/// `NvXDCore.SyncProxy`, served by NVDisplay.Container.
const CLSID_SYNC_PROXY: GUID = GUID::from_u128(0xDCAB0989_1301_4319_BE5F_ADE89F88581C);
/// The `DisplayMux` operation NVIDIA Control Panel reads and writes.
const OP_DISPLAY_MUX: GUID = GUID::from_u128(0xa65029a8_15a3_49d9_8a84_6e5aab8e0942);
const KEY_MUX_STATE: u32 = 0x7D0001;
const KEY_SUPPORTED: u32 = 0x7D0002;
const KEY_AUTOMATIC: u32 = 0x7D0003;
/// Item field NVIDIA Control Panel always sets to 4.
const ITEM_FLAGS: u16 = 4;
const BLOB_EMPTY: u16 = 0;
const BLOB_U32: u16 = 3;
const BLOB_BOOL: u16 = 5;
const CALL_ATTEMPTS: usize = 3;

/// `MuxState` values; equal to `InternalMuxState` in the driver registry.
pub const MUX_IGPU: u32 = 1;
pub const MUX_DGPU: u32 = 2;

#[repr(C)]
struct Batch {
    items: *mut Item,
    count: u32,
}

#[repr(C)]
struct Item {
    op: GUID,
    key: u32,
    flags: u16,
    blob: *mut Blob,
}

/// `{ u16 type; u32 size; u8 data[size] }`, conformant: allocated with room for the payload.
#[repr(C)]
struct Blob {
    kind: u16,
    size: u32,
}

#[interface("E6AB4158-38B8-4FDF-85CF-ADC2E9870970")]
unsafe trait IStateData: IUnknown {
    fn read(&self, batch: *mut Batch) -> HRESULT;
    fn describe(&self, op: *const GUID, info: *mut c_void) -> HRESULT;
    fn write(&self, batch: *mut Batch) -> HRESULT;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DdsState {
    pub supported: bool,
    pub automatic: bool,
    pub mux: u32,
}

/// One-item batch in CoTaskMem memory: the COM proxy frees `[in,out]` data and hands back new.
struct OneItem(Batch);

impl OneItem {
    fn new(key: u32, kind: u16, payload: &[u8]) -> Option<Self> {
        unsafe {
            let blob = CoTaskMemAlloc(size_of::<Blob>() + payload.len().max(8)).cast::<Blob>();
            let item = CoTaskMemAlloc(size_of::<Item>()).cast::<Item>();
            if blob.is_null() || item.is_null() {
                CoTaskMemFree(Some(blob.cast()));
                CoTaskMemFree(Some(item.cast()));
                return None;
            }
            // Zero padding too: NVCP sends clean bytes and the server rejects garbage.
            std::ptr::write_bytes(blob.cast::<u8>(), 0, size_of::<Blob>() + payload.len().max(8));
            std::ptr::write_bytes(item.cast::<u8>(), 0, size_of::<Item>());
            blob.write(Blob { kind, size: payload.len() as u32 });
            std::ptr::copy_nonoverlapping(payload.as_ptr(), blob.add(1).cast::<u8>(), payload.len());
            item.write(Item { op: OP_DISPLAY_MUX, key, flags: ITEM_FLAGS, blob });
            Some(Self(Batch { items: item, count: 1 }))
        }
    }

    /// Payload of the (possibly reallocated) item after a call.
    fn payload(&self) -> Option<Vec<u8>> {
        unsafe {
            let item = self.0.items.as_ref()?;
            let blob = item.blob.as_ref()?;
            let data = std::slice::from_raw_parts(item.blob.add(1).cast::<u8>(), blob.size as usize);
            Some(data.to_vec())
        }
    }
}

impl Drop for OneItem {
    fn drop(&mut self) {
        unsafe {
            if let Some(item) = self.0.items.as_ref() {
                CoTaskMemFree(Some(item.blob.cast()));
            }
            CoTaskMemFree(Some(self.0.items.cast()));
        }
    }
}

pub struct Dds {
    data: IStateData,
}

// Safety: created and used on the UI thread only (STA); the proxy is never shared across threads.
unsafe impl Send for Dds {}
unsafe impl Sync for Dds {}

impl Dds {
    /// `None` when NVDisplay.Container (and so NvXDCore) is not available.
    pub fn load() -> Option<Self> {
        unsafe {
            // S_FALSE / RPC_E_CHANGED_MODE just mean COM is already initialized on this thread.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let data: IStateData = CoCreateInstance(&CLSID_SYNC_PROXY, None, CLSCTX_LOCAL_SERVER).ok()?;
            Some(Self { data })
        }
    }

    /// Runs one IStateData call on a fresh item. NvXDCore sometimes answers the first call of a
    /// connection with `RPC_X_ENUM_VALUE_OUT_OF_RANGE` (garbage in a returned enum16); a retry then
    /// succeeds.
    fn call(
        &self,
        key: u32,
        kind: u16,
        payload: &[u8],
        f: unsafe fn(&IStateData, *mut Batch) -> HRESULT,
    ) -> windows::core::Result<Vec<u8>> {
        let mut hr = HRESULT(0);
        for _ in 0..CALL_ATTEMPTS {
            let mut item = OneItem::new(key, kind, payload).ok_or(windows::core::Error::from(E_OUTOFMEMORY))?;
            hr = unsafe { f(&self.data, &mut item.0) };
            if hr != HRESULT::from_win32(RPC_X_ENUM_VALUE_OUT_OF_RANGE as u32) {
                return hr.ok().map(|()| item.payload().unwrap_or_default());
            }
        }
        Err(hr.into())
    }

    fn read(&self, key: u32) -> Option<Vec<u8>> {
        self.call(key, BLOB_EMPTY, &[], IStateData::read).ok()
    }

    fn write(&self, key: u32, kind: u16, payload: &[u8]) -> Result<(), BackendError> {
        self.call(key, kind, payload, IStateData::write)
            .map(|_| ())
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
        self.write(KEY_AUTOMATIC, BLOB_BOOL, &[u8::from(automatic)])?;
        if !automatic {
            self.write(KEY_MUX_STATE, BLOB_U32, &mux.to_le_bytes())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_match_midl() {
        // NVXDBat.dll MIDL: Item is a 0x20-byte bogus struct, Batch 0x10, Blob header 8 bytes.
        assert_eq!(size_of::<Item>(), 0x20);
        assert_eq!(std::mem::offset_of!(Item, key), 16);
        assert_eq!(std::mem::offset_of!(Item, flags), 20);
        assert_eq!(std::mem::offset_of!(Item, blob), 24);
        assert_eq!(size_of::<Batch>(), 0x10);
        assert_eq!(size_of::<Blob>(), 8);
        assert_eq!(std::mem::offset_of!(Blob, size), 4);
    }

    /// Needs an NVIDIA Advanced Optimus laptop: `cargo test -p puwvga-nvidia -- --ignored`.
    #[test]
    #[ignore]
    fn reads_live_state() {
        let state = Dds::load().expect("NVDisplay.Container").state().expect("DisplayMux supported");
        assert!(matches!(state.mux, MUX_IGPU | MUX_DGPU), "{state:?}");
    }
}
