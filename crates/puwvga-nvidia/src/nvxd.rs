//! Client for NvXDCore's settings broker inside the driver's `NVDisplay.Container` service.
//!
//! NVIDIA Control Panel reads and writes Display Mode and the video color and image settings
//! through `IStateData` on the `SyncProxy` class, over out-of-proc COM. The service applies the
//! change, so the caller needs no elevation. The layouts below come from the MIDL format strings
//! in the driver's `NVXDBat.dll` proxy and Frida traces of NVIDIA Control Panel (driver r620).
use std::ffi::c_void;
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT};
use windows::Win32::Foundation::{E_OUTOFMEMORY, RPC_X_ENUM_VALUE_OUT_OF_RANGE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
};

/// `NvXDCore.SyncProxy`, served by NVDisplay.Container.
const CLSID_SYNC_PROXY: GUID = GUID::from_u128(0xDCAB0989_1301_4319_BE5F_ADE89F88581C);
const CALL_ATTEMPTS: usize = 3;

/// Item flags: which facet of a key an item carries. Writes always use `FLAG_CURRENT`.
pub const FLAG_CURRENT: u16 = 4;
pub const BLOB_EMPTY: u16 = 0;
pub const BLOB_U32: u16 = 3;
pub const BLOB_BOOL: u16 = 5;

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

/// One value of the broker: `key` of operation `op`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub op: GUID,
    pub key: u32,
    pub kind: u16,
    pub payload: Vec<u8>,
}

impl Entry {
    pub fn u32(op: GUID, key: u32, v: u32) -> Self {
        Self { op, key, kind: BLOB_U32, payload: v.to_le_bytes().to_vec() }
    }

    pub fn bool(op: GUID, key: u32, v: bool) -> Self {
        Self { op, key, kind: BLOB_BOOL, payload: vec![u8::from(v)] }
    }
}

/// A batch in CoTaskMem memory: the COM proxy frees `[in,out]` data and hands back new.
struct Items(Batch);

impl Items {
    fn new(entries: &[Entry], flags: u16) -> Option<Self> {
        unsafe {
            let items = CoTaskMemAlloc(size_of::<Item>() * entries.len()).cast::<Item>();
            if items.is_null() {
                return None;
            }
            // Zero everything, padding too: NVCP sends clean bytes and the server rejects garbage.
            std::ptr::write_bytes(items.cast::<u8>(), 0, size_of::<Item>() * entries.len());
            let mut out = Self(Batch { items, count: 0 });
            for (i, e) in entries.iter().enumerate() {
                let len = size_of::<Blob>() + e.payload.len().max(8);
                let blob = CoTaskMemAlloc(len).cast::<Blob>();
                if blob.is_null() {
                    return None;
                }
                std::ptr::write_bytes(blob.cast::<u8>(), 0, len);
                blob.write(Blob { kind: e.kind, size: e.payload.len() as u32 });
                std::ptr::copy_nonoverlapping(e.payload.as_ptr(), blob.add(1).cast::<u8>(), e.payload.len());
                items.add(i).write(Item { op: e.op, key: e.key, flags, blob });
                out.0.count += 1;
            }
            Some(out)
        }
    }

    /// Payload of the first (possibly reallocated) item after a call.
    fn payload(&self) -> Option<Vec<u8>> {
        unsafe {
            let item = self.0.items.as_ref()?;
            let blob = item.blob.as_ref()?;
            let data = std::slice::from_raw_parts(item.blob.add(1).cast::<u8>(), blob.size as usize);
            Some(data.to_vec())
        }
    }
}

impl Drop for Items {
    fn drop(&mut self) {
        unsafe {
            for i in 0..self.0.count as usize {
                CoTaskMemFree(Some((*self.0.items.add(i)).blob.cast()));
            }
            CoTaskMemFree(Some(self.0.items.cast()));
        }
    }
}

/// A connection to the broker. The proxy belongs to the thread that connected (STA).
pub struct StateData {
    data: IStateData,
}

impl StateData {
    /// `None` when NVDisplay.Container (and so NvXDCore) is not available.
    pub fn connect() -> Option<Self> {
        unsafe {
            // S_FALSE / RPC_E_CHANGED_MODE just mean COM is already initialized on this thread.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let data: IStateData = CoCreateInstance(&CLSID_SYNC_PROXY, None, CLSCTX_LOCAL_SERVER).ok()?;
            Some(Self { data })
        }
    }

    /// Runs one IStateData call on fresh items. NvXDCore sometimes answers the first call of a
    /// connection with `RPC_X_ENUM_VALUE_OUT_OF_RANGE` (garbage in a returned enum16); a retry then
    /// succeeds.
    fn call(
        &self,
        entries: &[Entry],
        flags: u16,
        f: unsafe fn(&IStateData, *mut Batch) -> HRESULT,
    ) -> windows::core::Result<Vec<u8>> {
        let mut hr = HRESULT(0);
        for _ in 0..CALL_ATTEMPTS {
            let mut items = Items::new(entries, flags).ok_or(windows::core::Error::from(E_OUTOFMEMORY))?;
            hr = unsafe { f(&self.data, &mut items.0) };
            if hr != HRESULT::from_win32(RPC_X_ENUM_VALUE_OUT_OF_RANGE as u32) {
                return hr.ok().map(|()| items.payload().unwrap_or_default());
            }
        }
        Err(hr.into())
    }

    /// The `flags` facet of `key` (`FLAG_CURRENT` for the value); `None` when the broker has none.
    pub fn read(&self, op: GUID, key: u32, flags: u16) -> Option<Vec<u8>> {
        let probe = Entry { op, key, kind: BLOB_EMPTY, payload: Vec::new() };
        self.call(&[probe], flags, IStateData::read).ok()
    }

    /// Writes the entries in one batch, as NVIDIA Control Panel does for a group of values.
    pub fn write(&self, entries: &[Entry]) -> windows::core::Result<()> {
        self.call(entries, FLAG_CURRENT, IStateData::write).map(|_| ())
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
}
