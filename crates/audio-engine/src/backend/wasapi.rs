//! Shared WASAPI helpers: endpoint enumeration, session enumeration, process
//! identity, and per-session volume/mute through documented COM APIs.

#![allow(dead_code)]

use std::ffi::c_void;

use crate::error::{Error, Result};
use crate::model::{AppIdentity, AudioSession, DeviceInfo, DeviceKind, DeviceState, SessionState};

#[cfg(windows)]
use windows::core::{Interface, GUID, PWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::Media::Audio::{
    eConsole, eRender, AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl2,
    IAudioSessionManager2, IAudioStreamVolume, IMMDevice, IMMDeviceCollection, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
#[cfg(windows)]
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

#[cfg(windows)]
const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

/// COM initialization guard for the current thread.
#[cfg(windows)]
pub struct ComGuard {
    /// True only when this guard initialized COM on the thread and must
    /// uninitialize it on drop.
    initialized: bool,
}

#[cfg(windows)]
impl ComGuard {
    /// Initialize COM as multithreaded on the calling thread. If the thread
    /// already has a COM apartment (for example a Tauri command thread), reuse
    /// it and do not uninitialize on drop.
    pub fn new() -> Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            return Ok(ComGuard { initialized: true });
        }
        if hr == windows::Win32::Foundation::RPC_E_CHANGED_MODE {
            return Ok(ComGuard { initialized: false });
        }
        hr.ok()
            .map(|_| ComGuard { initialized: true })
            .map_err(|e| Error::Platform(format!("CoInitializeEx failed: {e}")))
    }
}

#[cfg(windows)]
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

/// Run a closure with COM initialized on the current thread.
#[cfg(windows)]
pub fn with_com<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    let _guard = ComGuard::new()?;
    f()
}

#[cfg(windows)]
fn pwstr_to_string_and_free(pwstr: PWSTR) -> String {
    let value = unsafe { pwstr.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(pwstr.0 as *const c_void)) };
    value
}

#[cfg(windows)]
fn create_enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
        .map_err(|e| Error::Platform(format!("MMDeviceEnumerator: {e}")))
}

#[cfg(windows)]
fn device_id_of(device: &IMMDevice) -> Result<String> {
    let pwstr =
        unsafe { device.GetId() }.map_err(|e| Error::Platform(format!("device GetId: {e}")))?;
    Ok(pwstr_to_string_and_free(pwstr))
}

#[cfg(windows)]
fn friendly_name_of(device: &IMMDevice) -> String {
    let result = (|| -> Result<String> {
        let store = unsafe { device.OpenPropertyStore(STGM_READ) }
            .map_err(|e| Error::Platform(format!("OpenPropertyStore: {e}")))?;
        let prop = unsafe { store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME) }
            .map_err(|e| Error::Platform(format!("GetValue: {e}")))?;
        let pwstr = unsafe { PropVariantToStringAlloc(&prop) }
            .map_err(|e| Error::Platform(format!("PropVariantToStringAlloc: {e}")))?;
        Ok(unsafe { pwstr.to_string() }.unwrap_or_default())
    })();
    result.unwrap_or_else(|_| "Unknown device".to_string())
}

/// List active output devices.
#[cfg(windows)]
pub fn enumerate_render_devices() -> Result<Vec<DeviceInfo>> {
    with_com(|| unsafe {
        let enumerator = create_enumerator()?;
        let default_id = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .ok()
            .and_then(|d| device_id_of(&d).ok());
        let collection: IMMDeviceCollection = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| Error::Platform(format!("EnumAudioEndpoints: {e}")))?;
        let count = collection
            .GetCount()
            .map_err(|e| Error::Platform(format!("GetCount: {e}")))?;
        let mut devices = Vec::with_capacity(count as usize);
        for i in 0..count {
            let device = collection
                .Item(i)
                .map_err(|e| Error::Platform(format!("Item({i}): {e}")))?;
            let id = device_id_of(&device)?;
            let name = friendly_name_of(&device);
            let state = device
                .GetState()
                .map(|s| match s {
                    windows::Win32::Media::Audio::DEVICE_STATE_ACTIVE => DeviceState::Active,
                    windows::Win32::Media::Audio::DEVICE_STATE_DISABLED => DeviceState::Disabled,
                    windows::Win32::Media::Audio::DEVICE_STATE_NOTPRESENT => {
                        DeviceState::NotPresent
                    }
                    windows::Win32::Media::Audio::DEVICE_STATE_UNPLUGGED => DeviceState::Unplugged,
                    _ => DeviceState::Unknown,
                })
                .unwrap_or(DeviceState::Unknown);
            let is_default = default_id.as_deref() == Some(id.as_str());
            devices.push(DeviceInfo {
                id,
                name,
                is_default,
                kind: DeviceKind::Output,
                state,
            });
        }
        Ok(devices)
    })
}

/// Set the system default output device.
#[cfg(windows)]
pub fn set_default_render_device(device_id: &str) -> Result<()> {
    with_com(|| crate::backend::policy_config::set_default_endpoint_raw(device_id))
}

/// Resolve the executable image path for a process, when Windows grants access.
#[cfg(windows)]
pub fn process_image_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = vec![0u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        let slice = &buffer[..size as usize];
        Some(String::from_utf16_lossy(slice))
    }
}

#[cfg(windows)]
fn file_publisher(path: &str) -> Option<String> {
    #[link(name = "version")]
    extern "system" {
        fn GetFileVersionInfoSizeW(filename: *const u16, handle: *mut u32) -> u32;
        fn GetFileVersionInfoW(
            filename: *const u16,
            handle: u32,
            len: u32,
            data: *mut c_void,
        ) -> i32;
        fn VerQueryValueW(
            block: *const c_void,
            sub_block: *const u16,
            buffer: *mut *mut c_void,
            len: *mut u32,
        ) -> i32;
    }

    // Version API source: Microsoft public documentation (version.dll).
    unsafe {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr() as *mut c_void) == 0 {
            return None;
        }
        let translation: Vec<u16> = "\\VarFileInfo\\Translation"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut buffer: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(
            data.as_ptr() as *const c_void,
            translation.as_ptr(),
            &mut buffer,
            &mut len,
        ) == 0
            || buffer.is_null()
            || len < 4
        {
            return None;
        }
        let translation_ptr = buffer as *const u16;
        let lang = *translation_ptr;
        let codepage = *translation_ptr.add(1);
        let query = format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\CompanyName");
        let query_wide: Vec<u16> = query.encode_utf16().chain(std::iter::once(0)).collect();
        let mut buffer: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(
            data.as_ptr() as *const c_void,
            query_wide.as_ptr(),
            &mut buffer,
            &mut len,
        ) == 0
            || buffer.is_null()
            || len == 0
        {
            return None;
        }
        let slice = std::slice::from_raw_parts(buffer as *const u16, len as usize);
        let value = String::from_utf16_lossy(slice)
            .trim_matches('\0')
            .trim()
            .to_string();
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    }
}

/// Build an app identity for a process ID. Returns `None` when the process is
/// not accessible (for example a protected process).
#[cfg(windows)]
pub fn process_identity(pid: u32) -> Option<AppIdentity> {
    let path = process_image_path(pid)?;
    let file_name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
    let publisher = file_publisher(&path);
    Some(AppIdentity::new(file_name, publisher))
}

/// Enumerate app audio sessions across all active render devices.
#[cfg(windows)]
pub fn enumerate_sessions() -> Result<Vec<AudioSession>> {
    with_com(|| unsafe {
        let enumerator = create_enumerator()?;
        let collection: IMMDeviceCollection = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| Error::Platform(format!("EnumAudioEndpoints: {e}")))?;
        let device_count = collection
            .GetCount()
            .map_err(|e| Error::Platform(format!("GetCount: {e}")))?;
        let mut sessions: Vec<AudioSession> = Vec::new();
        for i in 0..device_count {
            let device = collection
                .Item(i)
                .map_err(|e| Error::Platform(format!("Item({i}): {e}")))?;
            let device_id = device_id_of(&device).ok();
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(session_enum) = manager.GetSessionEnumerator() else {
                continue;
            };
            let count = session_enum.GetCount().unwrap_or(0);
            for j in 0..count {
                let Ok(control) = session_enum.GetSession(j) else {
                    continue;
                };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = control2.GetProcessId().unwrap_or(0);
                if pid == 0 {
                    continue;
                }
                // Skip duplicate (pid, device) entries.
                if sessions
                    .iter()
                    .any(|s| s.pid == pid && s.device_id.as_deref() == device_id.as_deref())
                {
                    continue;
                }
                let Some(identity) = process_identity(pid) else {
                    continue;
                };
                let state = control2
                    .GetState()
                    .map(|s| {
                        if s == AudioSessionStateActive {
                            SessionState::Active
                        } else if s == AudioSessionStateExpired {
                            SessionState::Expired
                        } else {
                            SessionState::Inactive
                        }
                    })
                    .unwrap_or(SessionState::Inactive);
                sessions.push(AudioSession {
                    pid,
                    identity,
                    device_id: device_id.clone(),
                    state,
                });
            }
        }
        Ok(sessions)
    })
}

#[cfg(windows)]
fn find_session_control(pid: u32) -> Result<IAudioSessionControl2> {
    with_com(|| unsafe {
        let enumerator = create_enumerator()?;
        let collection: IMMDeviceCollection = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| Error::Platform(format!("EnumAudioEndpoints: {e}")))?;
        let device_count = collection
            .GetCount()
            .map_err(|e| Error::Platform(format!("GetCount: {e}")))?;
        for i in 0..device_count {
            let device = collection
                .Item(i)
                .map_err(|e| Error::Platform(format!("Item({i}): {e}")))?;
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(session_enum) = manager.GetSessionEnumerator() else {
                continue;
            };
            let count = session_enum.GetCount().unwrap_or(0);
            for j in 0..count {
                let Ok(control) = session_enum.GetSession(j) else {
                    continue;
                };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                if control2.GetProcessId().unwrap_or(0) == pid {
                    return Ok(control2);
                }
            }
        }
        Err(Error::SessionNotFound(format!("pid {pid}")))
    })
}

/// Set the volume (0..1) of a process's audio sessions.
#[cfg(windows)]
pub fn set_process_volume(pid: u32, volume: f32) -> Result<()> {
    let control = find_session_control(pid)?;
    let simple: ISimpleAudioVolume = control
        .cast()
        .map_err(|e| Error::Platform(format!("ISimpleAudioVolume: {e}")))?;
    unsafe { simple.SetMasterVolume(volume.clamp(0.0, 1.0), std::ptr::null()) }
        .map_err(|e| Error::Platform(format!("SetMasterVolume: {e}")))
}

/// Mute or unmute a process's audio sessions.
#[cfg(windows)]
pub fn set_process_muted(pid: u32, muted: bool) -> Result<()> {
    let control = find_session_control(pid)?;
    let simple: ISimpleAudioVolume = control
        .cast()
        .map_err(|e| Error::Platform(format!("ISimpleAudioVolume: {e}")))?;
    unsafe { simple.SetMute(muted, std::ptr::null()) }
        .map_err(|e| Error::Platform(format!("SetMute: {e}")))
}

/// Set the gain (linear scale, 1.0 = 0 dB) of a process's audio sessions.
#[cfg(windows)]
pub fn set_process_gain(pid: u32, gain_linear: f32) -> Result<()> {
    let control = find_session_control(pid)?;
    let stream: IAudioStreamVolume = control
        .cast()
        .map_err(|e| Error::Platform(format!("IAudioStreamVolume: {e}")))?;
    let channels = unsafe { stream.GetChannelCount() }
        .map_err(|e| Error::Platform(format!("GetChannelCount: {e}")))?;
    let values = vec![gain_linear.max(0.0); channels as usize];
    unsafe { stream.SetAllVolumes(&values) }
        .map_err(|e| Error::Platform(format!("SetAllVolumes: {e}")))?;
    Ok(())
}

/// Find the process ID owning an audio session matching an app identity.
#[cfg(windows)]
pub fn find_pid_for_app(app: &AppIdentity) -> Result<u32> {
    let sessions = enumerate_sessions()?;
    let match_session = sessions
        .iter()
        .filter(|s| s.identity.matches(app))
        .min_by_key(|s| match s.state {
            SessionState::Active => 0,
            SessionState::Inactive => 1,
            SessionState::Expired => 2,
        });
    match_session
        .map(|s| s.pid)
        .ok_or_else(|| Error::SessionNotFound(app.executable.clone()))
}

/// Read the mute state of a process's first audio session.
#[cfg(windows)]
pub fn get_process_muted(pid: u32) -> Result<bool> {
    let control = find_session_control(pid)?;
    let simple: ISimpleAudioVolume = control
        .cast()
        .map_err(|e| Error::Platform(format!("ISimpleAudioVolume: {e}")))?;
    let muted =
        unsafe { simple.GetMute() }.map_err(|e| Error::Platform(format!("GetMute: {e}")))?;
    Ok(muted.as_bool())
}
