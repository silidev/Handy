//! Windows system-wide default playback device enumeration and switching.
//! Uses Core Audio (`IMMDeviceEnumerator`) for listing and `IPolicyConfig` COM
//! client for changing the default playback endpoint across all roles.

use serde::Serialize;
use specta::Type;

#[derive(Clone, Debug, Serialize, Type)]
pub struct SystemPlaybackDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[cfg(target_os = "windows")]
fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{wide_null, SystemPlaybackDevice};
    use log::warn;
    use windows::core::{GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eCommunications, eConsole, eMultimedia, eRender, ERole, IMMDevice, IMMDeviceEnumerator,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
        STGM_READ,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;

    const CLSID_POLICY_CONFIG_CLIENT: GUID =
        GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    struct ComRawGuard(*mut core::ffi::c_void);

    impl Drop for ComRawGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let vtable = *(self.0 as *const *const usize);
                    let release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32 =
                        core::mem::transmute(*vtable.add(2));
                    release(self.0);
                }
            }
        }
    }

    unsafe fn read_device_id(device: &IMMDevice) -> Result<String, String> {
        let pwstr: PWSTR = device
            .GetId()
            .map_err(|e| format!("Failed to read device ID: {e}"))?;
        let id = pwstr.to_string().unwrap_or_default();
        CoTaskMemFree(Some(pwstr.as_ptr() as *const _));
        Ok(id)
    }

    unsafe fn read_device_friendly_name(device: &IMMDevice) -> String {
        let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
            return String::new();
        };
        let Ok(mut prop) = store.GetValue(&PKEY_Device_FriendlyName) else {
            return String::new();
        };
        let name = if prop.Anonymous.Anonymous.vt == VT_LPWSTR {
            prop.Anonymous
                .Anonymous
                .Anonymous
                .pwszVal
                .to_string()
                .unwrap_or_default()
        } else {
            String::new()
        };
        let _ = PropVariantClear(&mut prop);
        name
    }

    pub fn list_playback_devices() -> Result<Vec<SystemPlaybackDevice>, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("Failed to create IMMDeviceEnumerator: {e}"))?;

            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()
                .and_then(|d| read_device_id(&d).ok());

            let collection = enumerator
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .map_err(|e| format!("Failed to enumerate playback devices: {e}"))?;

            let count = collection
                .GetCount()
                .map_err(|e| format!("Failed to count playback devices: {e}"))?;

            let mut devices = Vec::with_capacity(count as usize);
            for i in 0..count {
                let Ok(device) = collection.Item(i) else {
                    continue;
                };
                let Ok(id) = read_device_id(&device) else {
                    continue;
                };
                if id.is_empty() {
                    continue;
                }
                let mut name = read_device_friendly_name(&device);
                if name.is_empty() {
                    name = id.clone();
                }
                let is_default = default_id.as_deref() == Some(id.as_str());
                devices.push(SystemPlaybackDevice {
                    id,
                    name,
                    is_default,
                });
            }

            devices.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            Ok(devices)
        }
    }

    pub fn set_default_playback_device(device_id: &str) -> Result<(), String> {
        let trimmed = device_id.trim();
        if trimmed.is_empty() {
            return Err("Playback device ID must not be empty.".to_string());
        }

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let unknown: IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                .map_err(|e| format!("Failed to create PolicyConfigClient: {e}"))?;

            let mut raw: *mut core::ffi::c_void = core::ptr::null_mut();
            unknown
                .query(&IID_POLICY_CONFIG, &mut raw)
                .ok()
                .map_err(|e| format!("Failed to query IPolicyConfig: {e}"))?;
            let guard = ComRawGuard(raw);

            let vtable = *(guard.0 as *const *const usize);
            let set_default_endpoint: unsafe extern "system" fn(
                *mut core::ffi::c_void,
                PCWSTR,
                ERole,
            ) -> HRESULT = core::mem::transmute(*vtable.add(13));

            let wide_id = wide_null(trimmed);
            let id_ptr = PCWSTR(wide_id.as_ptr());

            set_default_endpoint(guard.0, id_ptr, eConsole)
                .ok()
                .map_err(|e| format!("Failed to set default console playback device: {e}"))?;
            set_default_endpoint(guard.0, id_ptr, eMultimedia)
                .ok()
                .map_err(|e| format!("Failed to set default multimedia playback device: {e}"))?;

            if let Err(e) = set_default_endpoint(guard.0, id_ptr, eCommunications).ok() {
                warn!("Failed to set default communications playback device: {e}");
            }
        }

        Ok(())
    }
}

pub fn list_playback_devices() -> Result<Vec<SystemPlaybackDevice>, String> {
    #[cfg(target_os = "windows")]
    {
        imp::list_playback_devices()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(Vec::new())
    }
}

pub fn set_default_playback_device(device_id: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        imp::set_default_playback_device(device_id)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = device_id;
        Err("System playback device switching is only supported on Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "windows")]
    #[test]
    fn wide_null_appends_single_nul_terminator() {
        let encoded = super::wide_null("dev-1");
        assert_eq!(encoded, vec![b'd' as u16, b'e' as u16, b'v' as u16, b'-' as u16, b'1' as u16, 0]);
    }
}
