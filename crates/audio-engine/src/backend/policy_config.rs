//! Per-app endpoint redirection backend.
//!
//! Uses the undocumented Windows per-app endpoint interface through
//! `IAudioPolicyConfigFactory` (the approach used by public projects such as
//! EarTrumpet and SoundVolumeView) and the `IPolicyConfig` family for the
//! default endpoint.
//!
//! Every undocumented interface ID and vtable layout is commented with its
//! source. This code is NOT verified on hardware by the agent; see
//! `sot/status.md`.

#![cfg(windows)]

use std::ffi::c_void;

use windows::core::{IUnknown, Interface, GUID, HSTRING};

use crate::backend::wasapi;
use crate::backend::{Backend, BackendCapabilities};
use crate::error::{Error, Result};
use crate::model::{AppIdentity, AudioSession, DeviceInfo};

/// IID for the undocumented `IAudioPolicyConfigFactory` interface.
///
/// Source: public project EarTrumpet (`AudioPolicyConfigFactory.cs`) and
/// SoundVolumeView references; observed in Windows 10 2004+ and Windows 11.
/// Not verified on hardware during this session.
#[allow(dead_code)]
const IID_AUDIO_POLICY_CONFIG_FACTORY: GUID =
    GUID::from_u128(0xab3d4648_e242_459f_b0e2_703b7b83bee7);

/// CLSID of `CPolicyConfigClient` (`IPolicyConfig` family).
///
/// Source: Microsoft COM documentation references and public projects
/// (EarTrumpet); observed in Windows 7 through Windows 11.
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

const E_RENDER: i32 = 0;
const E_CONSOLE: i32 = 0;

/// Internal WinRT class used to create the policy config factory.
/// Source: public EarTrumpet project; observed on Windows 10 2004+ and Windows 11.
const POLICY_CONFIG_FACTORY_CLASS: &str = "Windows.Media.Internal.AudioPolicyConfig";

type SetPersistedFn = unsafe extern "system" fn(*mut c_void, u32, i32, i32, HSTRING) -> i32;
type ClearPersistedFn = unsafe extern "system" fn(*mut c_void, u32, i32, i32) -> i32;
type SetDefaultEndpointFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;

unsafe fn vtable_fn<T>(object: *mut c_void, index: usize) -> Result<T> {
    if object.is_null() {
        return Err(Error::Backend("null COM object".to_string()));
    }
    let vtable = *(object as *const *const usize);
    if vtable.is_null() {
        return Err(Error::Backend("null COM vtable".to_string()));
    }
    let slot = *vtable.add(index);
    if slot == 0 {
        return Err(Error::Backend("missing COM vtable slot".to_string()));
    }
    Ok(std::mem::transmute_copy(&slot))
}

/// Create the `IAudioPolicyConfigFactory` object through WinRT activation.
///
/// Vtable layout (IInspectable first: IUnknown 3 + IInspectable 3 = 6 slots):
///   6: GetPersistedDefaultAudioEndpoint
///   7: SetPersistedDefaultAudioEndpoint
///   8: ClearPersistedDefaultAudioEndpoint
///
/// Source: public EarTrumpet project (`IAudioPolicyConfigFactory`); observed on
/// Windows 10 2004+ and Windows 11. Not verified on hardware during this
/// session.
fn create_factory() -> Result<IUnknown> {
    let class = HSTRING::from(POLICY_CONFIG_FACTORY_CLASS);
    let factory: IUnknown =
        unsafe { windows::Win32::System::WinRT::RoGetActivationFactory(&class) }
            .map_err(|e| Error::Platform(format!("RoGetActivationFactory: {e}")))?;
    Ok(factory)
}

/// Set the persisted per-app default output endpoint.
///
/// Source: public EarTrumpet `SetPersistedDefaultAudioEndpoint`; observed on
/// Windows 10 2004+ and Windows 11. Unverified on hardware here.
pub fn set_persisted_app_endpoint(pid: u32, device_id: &str) -> Result<()> {
    wasapi::with_com(|| unsafe {
        let factory = create_factory()?;
        let raw = factory.as_raw();
        let set: SetPersistedFn = vtable_fn(raw, 7)?;
        let hr = set(raw, pid, E_RENDER, E_CONSOLE, HSTRING::from(device_id));
        if hr < 0 {
            return Err(Error::Backend(format!(
                "SetPersistedDefaultAudioEndpoint failed: 0x{hr:08x}"
            )));
        }
        Ok(())
    })
}

/// Clear the persisted per-app output endpoint (returns the app to the system
/// default). Source: public EarTrumpet project; unverified on hardware here.
pub fn clear_persisted_app_endpoint(pid: u32) -> Result<()> {
    wasapi::with_com(|| unsafe {
        let factory = create_factory()?;
        let raw = factory.as_raw();
        let clear: ClearPersistedFn = vtable_fn(raw, 8)?;
        let hr = clear(raw, pid, E_RENDER, E_CONSOLE);
        if hr < 0 {
            return Err(Error::Backend(format!(
                "ClearPersistedDefaultAudioEndpoint failed: 0x{hr:08x}"
            )));
        }
        Ok(())
    })
}

/// Set the system default output endpoint via `IPolicyConfig::SetDefaultEndpoint`.
///
/// Vtable layout (IPolicyConfig, IUnknown 3 slots + 11 methods):
///   12: SetDefaultEndpoint(PCWSTR deviceId, ERole role)
///
/// Source: Microsoft COM references and public projects (EarTrumpet); observed
/// in Windows 10 2004+ and Windows 11. Unverified on hardware here.
pub fn set_default_endpoint_raw(device_id: &str) -> Result<()> {
    unsafe {
        let object: IUnknown = windows::Win32::System::Com::CoCreateInstance(
            &CLSID_POLICY_CONFIG_CLIENT,
            None,
            windows::Win32::System::Com::CLSCTX_ALL,
        )
        .map_err(|e| Error::Platform(format!("CoCreateInstance(IPolicyConfig): {e}")))?;
        let raw = object.as_raw();
        let set: SetDefaultEndpointFn = vtable_fn(raw, 12)?;
        let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
        let hr = set(raw, wide.as_ptr(), E_CONSOLE);
        if hr < 0 {
            return Err(Error::Backend(format!(
                "IPolicyConfig::SetDefaultEndpoint failed: 0x{hr:08x}"
            )));
        }
        Ok(())
    }
}

/// Per-app endpoint backend.
#[derive(Debug, Default)]
pub struct PolicyConfigBackend;

impl PolicyConfigBackend {
    /// Create the backend.
    pub fn new() -> Self {
        Self
    }
}

impl Backend for PolicyConfigBackend {
    fn name(&self) -> &'static str {
        "policy_config"
    }

    fn enumerate_output_devices(&self) -> Result<Vec<DeviceInfo>> {
        wasapi::enumerate_render_devices()
    }

    fn enumerate_app_sessions(&self) -> Result<Vec<AudioSession>> {
        wasapi::enumerate_sessions()
    }

    fn get_app_output_device(&self, app: &AppIdentity) -> Result<Option<String>> {
        let sessions = wasapi::enumerate_sessions()?;
        Ok(sessions
            .into_iter()
            .find(|s| s.identity.matches(app))
            .and_then(|s| s.device_id))
    }

    fn set_app_output_device(&self, app: &AppIdentity, device_id: &str) -> Result<()> {
        let devices = wasapi::enumerate_render_devices()?;
        if !devices.iter().any(|d| d.id == device_id) {
            return Err(Error::DeviceNotFound(device_id.to_string()));
        }
        let pid = wasapi::find_pid_for_app(app)?;
        set_persisted_app_endpoint(pid, device_id)
    }

    fn clear_app_output_device(&self, app: &AppIdentity) -> Result<()> {
        let pid = wasapi::find_pid_for_app(app)?;
        clear_persisted_app_endpoint(pid)
    }

    fn supports_fan_out(&self) -> bool {
        false
    }

    fn supports_per_app_controls(&self) -> bool {
        true
    }

    fn set_default_output_device(&self, device_id: &str) -> Result<()> {
        let devices = wasapi::enumerate_render_devices()?;
        if !devices.iter().any(|d| d.id == device_id) {
            return Err(Error::DeviceNotFound(device_id.to_string()));
        }
        wasapi::set_default_render_device(device_id)
    }

    fn set_app_volume(&self, app: &AppIdentity, volume: f32) -> Result<()> {
        let pid = wasapi::find_pid_for_app(app)?;
        wasapi::set_process_volume(pid, volume)
    }

    fn set_app_muted(&self, app: &AppIdentity, muted: bool) -> Result<()> {
        let pid = wasapi::find_pid_for_app(app)?;
        wasapi::set_process_muted(pid, muted)
    }

    fn set_app_paused(&self, app: &AppIdentity, paused: bool) -> Result<()> {
        let pid = wasapi::find_pid_for_app(app)?;
        wasapi::set_process_muted(pid, paused)
    }

    fn set_app_gain(&self, app: &AppIdentity, gain_db: f32) -> Result<()> {
        let pid = wasapi::find_pid_for_app(app)?;
        let linear = 10f32.powf(gain_db / 20.0);
        wasapi::set_process_gain(pid, linear)
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            name: self.name().to_string(),
            supports_fan_out: false,
            supports_per_app_controls: true,
            reports_latency: false,
            latency_is_estimate: false,
        }
    }
}
