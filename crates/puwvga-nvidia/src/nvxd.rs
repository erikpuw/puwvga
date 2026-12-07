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
/// The broker's root object; the only id that is the same on every boot (it is in the driver's DLLs).
const ROOT: GUID = GUID::from_u128(0xd812f4ff_2e38_4afb_bec9_da365ab6ecdd);
const KEY_ROOT_SYSTEM: u32 = 0x20024;
const KEY_SYSTEM_GPUS: u32 = 0x190001;
/// GPU object → its adapter object.
pub const KEY_GPU_ADAPTER: u32 = 0x1A0001;
/// Adapter name: a string blob, `u32 1; u32 0;` then UTF-16 ("NVIDIA GeForce …", "Intel(R) …").
const KEY_ADAPTER_NAME: u32 = 0xD0004;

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

/// GUIDs as the broker sends them: 16 bytes each, in memory layout.
fn guids(bytes: &[u8]) -> Vec<GUID> {
    bytes
        .as_chunks::<16>()
        .0
        .iter()
        .map(|b| {
            let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
            let mut tail = [0u8; 8];
            tail.copy_from_slice(&b[8..]);
            GUID::from_values(u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u16_at(4), u16_at(6), tail)
        })
        .collect()
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&u| u != 0).collect();
    String::from_utf16_lossy(&units)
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
    /// An operation the broker does not know answers with an empty payload.
    pub fn read(&self, op: GUID, key: u32, flags: u16) -> Option<Vec<u8>> {
        let probe = Entry { op, key, kind: BLOB_EMPTY, payload: Vec::new() };
        self.call(&[probe], flags, IStateData::read).ok().filter(|v| !v.is_empty())
    }

    /// The objects `key` of `op` links to (a list of GUIDs).
    pub fn links(&self, op: GUID, key: u32) -> Vec<GUID> {
        self.read(op, key, FLAG_CURRENT).map(|v| guids(&v)).unwrap_or_default()
    }

    /// Every GPU object NvXDCore exposes. Object ids are made per boot of the service; only the
    /// root is fixed, and NVCP walks down from it the same way.
    pub fn gpus(&self) -> Vec<GUID> {
        self.links(ROOT, KEY_ROOT_SYSTEM).into_iter().flat_map(|sys| self.links(sys, KEY_SYSTEM_GPUS)).collect()
    }

    /// Whether the GPU object is an NVIDIA GPU (NvXDCore also lists the iGPU).
    pub fn is_nvidia(&self, gpu: GUID) -> bool {
        self.links(gpu, KEY_GPU_ADAPTER)
            .first()
            .and_then(|&adapter| self.read(adapter, KEY_ADAPTER_NAME, FLAG_CURRENT))
            .is_some_and(|name| utf16(name.get(8..).unwrap_or_default()).starts_with("NVIDIA"))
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

    #[test]
    fn decodes_guid_lists() {
        // The root's system link as the broker returned it to NVCP.
        let bytes = [
            0x50, 0xb8, 0x5c, 0x1c, 0x30, 0x26, 0xa1, 0x46, 0x9e, 0x40, 0x17, 0x8a, 0xe8, 0xe8, 0x57, 0xc0,
        ];
        assert_eq!(guids(&bytes), [GUID::from_u128(0x1c5cb850_2630_46a1_9e40_178ae8e857c0)]);
        assert!(guids(&bytes[..15]).is_empty());
    }

    #[test]
    fn decodes_adapter_names() {
        let name: Vec<u8> = "NVIDIA ".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(utf16(&name), "NVIDIA");
    }

    /// Walks the live tree from the root; needs NVDisplay.Container.
    #[test]
    #[ignore]
    fn finds_live_gpus() {
        let sd = StateData::connect().expect("NVDisplay.Container");
        let gpus = sd.gpus();
        assert!(gpus.iter().any(|&g| sd.is_nvidia(g)), "{gpus:?}");
    }
}
