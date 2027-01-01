//! Capture-and-re-render backend (main path, see ADR 0002).
//!
//! Captures one target process's audio with WASAPI process loopback
//! (`ActivateAudioInterfaceAsync` + `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`) and
//! Renders the stream to a chosen output device through a shared-mode WASAPI
//! render client. Reported latency is a software-buffer estimate, not an
//! acoustic end-to-end measurement.
//!
//! Silencing the original path: while a route is active the original session
//! is muted through `ISimpleAudioVolume::SetMute` (documented API), and the
//! previous mute state is restored when the route is cleared. Side effect:
//! muting a session can also mute what process loopback captures on some
//! Windows builds; this must be verified on hardware (see sot/status.md).
//! A second side effect is that the original mute state is not visible to the
//! user while the route is active.

#![cfg(windows)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::{Interface, GUID, HSTRING};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceCompletionHandler, IAudioCaptureClient,
    IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX, WAVE_FORMAT_PCM,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use crate::backend::wasapi;
use crate::backend::{Backend, BackendCapabilities};
use crate::error::{Error, Result};
use crate::model::{AppIdentity, AudioSession, DeviceInfo};

/// IID of `IActivateAudioInterfaceCompletionHandler` (public audioclient.h).
const IID_ACTIVATE_COMPLETION_HANDLER: GUID =
    GUID::from_u128(0x41d949ab_9862_444a_80f6_c261334da5eb);
/// IID of `IUnknown`.
const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
/// IID of `IAgileObject` (marker interface required by ActivateAudioInterfaceAsync).
const IID_IAGILE_OBJECT: GUID = GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);

const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
const E_POINTER: i32 = 0x8000_4003_u32 as i32;

const BUFFER_DURATION_HNS: i64 = 400_000; // 40 ms

/// Owned activation result interface pointer.
struct Activated(*mut c_void);
unsafe impl Send for Activated {}

type ActivationResult = std::result::Result<Activated, i32>;

type GetActivateResultFn =
    unsafe extern "system" fn(*mut c_void, *mut i32, *mut *mut c_void) -> i32;

#[repr(C)]
struct HandlerVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    activate_completed: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32,
}

#[repr(C)]
struct CompletionHandler {
    vtbl: *const HandlerVtbl,
    refcount: AtomicU32,
    sender: Mutex<Option<mpsc::Sender<ActivationResult>>>,
}

unsafe impl Send for CompletionHandler {}
unsafe impl Sync for CompletionHandler {}

static HANDLER_VTABLE: HandlerVtbl = HandlerVtbl {
    query_interface: handler_query_interface,
    add_ref: handler_add_ref,
    release: handler_release,
    activate_completed: handler_activate_completed,
};

unsafe extern "system" fn handler_query_interface(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    let iid = *iid;
    if iid == IID_IUNKNOWN || iid == IID_ACTIVATE_COMPLETION_HANDLER || iid == IID_IAGILE_OBJECT {
        handler_add_ref(this);
        *out = this;
        0
    } else {
        *out = ptr::null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn handler_add_ref(this: *mut c_void) -> u32 {
    let handler = &*(this as *const CompletionHandler);
    handler.refcount.fetch_add(1, Ordering::SeqCst) + 1
}

unsafe extern "system" fn handler_release(this: *mut c_void) -> u32 {
    let handler = &*(this as *const CompletionHandler);
    let previous = handler.refcount.fetch_sub(1, Ordering::SeqCst);
    if previous == 1 {
        drop(Box::from_raw(this as *mut CompletionHandler));
        0
    } else {
        previous - 1
    }
}

unsafe extern "system" fn handler_activate_completed(
    this: *mut c_void,
    operation: *mut c_void,
) -> i32 {
    let handler = &*(this as *const CompletionHandler);
    let result = if operation.is_null() {
        Err(E_POINTER)
    } else {
        let vtable = *(operation as *const *const usize);
        let slot = *vtable.add(3);
        let get_result: GetActivateResultFn = std::mem::transmute(slot);
        let mut activate_result: i32 = 0;
        let mut activated: *mut c_void = ptr::null_mut();
        let call_hr = get_result(operation, &mut activate_result, &mut activated);
        if call_hr < 0 {
            Err(call_hr)
        } else if activate_result < 0 {
            Err(activate_result)
        } else if activated.is_null() {
            Err(E_POINTER)
        } else {
            Ok(Activated(activated))
        }
    };
    if let Ok(guard) = handler.sender.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(result);
        }
    }
    0
}

/// Raw PROPVARIANT for `VT_BLOB` (0x41) carrying activation params.
#[repr(C)]
struct RawPropVariant {
    vt: u16,
    reserved1: u16,
    reserved2: u16,
    reserved3: u16,
    blob_size: u32,
    blob_pad: u32,
    blob_data: *mut u8,
}

/// Activate a process loopback audio client for one process.
fn activate_process_loopback(pid: u32) -> Result<IAudioClient> {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let raw_pv = RawPropVariant {
        vt: 0x41, // VT_BLOB
        reserved1: 0,
        reserved2: 0,
        reserved3: 0,
        blob_size: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
        blob_pad: 0,
        blob_data: &params as *const AUDIOCLIENT_ACTIVATION_PARAMS as *mut u8,
    };

    let (tx, rx) = mpsc::channel::<ActivationResult>();
    let boxed = Box::new(CompletionHandler {
        vtbl: &HANDLER_VTABLE,
        refcount: AtomicU32::new(1),
        sender: Mutex::new(Some(tx)),
    });
    let raw_handler = Box::into_raw(boxed) as *mut c_void;

    // AddRef for the interface wrapper passed to ActivateAudioInterfaceAsync.
    unsafe { handler_add_ref(raw_handler) };
    let completion: IActivateAudioInterfaceCompletionHandler =
        unsafe { Interface::from_raw(raw_handler) };

    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw_pv as *const RawPropVariant as *const windows::core::PROPVARIANT),
            &completion,
        )
    };
    let result = match operation {
        Ok(_operation) => rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| Error::Backend("process loopback activation timed out".into()))?,
        Err(e) => {
            // Drop the completion wrapper and initial reference before returning.
            drop(completion);
            unsafe { handler_release(raw_handler) };
            return Err(Error::Platform(format!("ActivateAudioInterfaceAsync: {e}")));
        }
    };
    drop(completion);
    unsafe { handler_release(raw_handler) };

    let activated = result.map_err(|hr| {
        Error::Backend(format!(
            "process loopback activation failed: 0x{:08x}",
            hr as u32
        ))
    })?;
    let client: IAudioClient = unsafe { Interface::from_raw(activated.0) };
    Ok(client)
}

/// PCM capture/render format: 48 kHz, 16-bit, stereo.
fn pcm_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: 48_000,
        nAvgBytesPerSec: 48_000 * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

/// Fixed-capacity ring buffer. No allocation after construction.
struct RingBuffer {
    data: Vec<u8>,
    head: usize,
    len: usize,
}

struct OwnedEvent(HANDLE);

impl Drop for OwnedEvent {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl RingBuffer {
    fn new(capacity: usize) -> Self {
        Self {
            data: vec![0u8; capacity.max(1)],
            head: 0,
            len: 0,
        }
    }

    fn len(&self) -> usize {
        self.len
    }

    fn push(&mut self, src: &[u8]) {
        for &byte in src {
            if self.len == self.data.len() {
                // Drop oldest byte to keep latency bounded.
                self.head = (self.head + 1) % self.data.len();
                self.len -= 1;
            }
            let tail = (self.head + self.len) % self.data.len();
            self.data[tail] = byte;
            self.len += 1;
        }
    }

    fn pop_into(&mut self, dst: &mut [u8]) -> usize {
        let count = dst.len().min(self.len);
        for (i, slot) in dst.iter_mut().take(count).enumerate() {
            *slot = self.data[(self.head + i) % self.data.len()];
        }
        self.head = (self.head + count) % self.data.len();
        self.len -= count;
        count
    }
}

/// Open the render endpoint and its audio client.
fn open_render_client(device_id: &str) -> Result<IAudioClient> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| Error::Platform(format!("MMDeviceEnumerator: {e}")))?;
        let device = enumerator
            .GetDevice(&HSTRING::from(device_id))
            .map_err(|e| Error::DeviceNotFound(format!("{device_id}: {e}")))?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| Error::Platform(format!("render Activate: {e}")))?;
        Ok(client)
    }
}

/// Pump thread: capture process audio and render it to the target device.
fn run_pump(
    pid: u32,
    device_id: String,
    stop: Arc<AtomicBool>,
    latency_ms: Arc<Mutex<Option<f32>>>,
    failure: Arc<Mutex<Option<String>>>,
    previous_muted: bool,
    started: mpsc::Sender<std::result::Result<(), String>>,
) {
    let run = || -> Result<()> {
        wasapi::with_com(|| unsafe {
            let format = pcm_format();
            let capture_client = activate_process_loopback(pid)?;
            let capture_flags = AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            capture_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    capture_flags,
                    BUFFER_DURATION_HNS,
                    0,
                    &format,
                    None,
                )
                .map_err(|e| Error::Platform(format!("capture Initialize: {e}")))?;
            let capture_event = OwnedEvent(
                CreateEventW(None, false, false, None)
                    .map_err(|e| Error::Platform(format!("capture event: {e}")))?,
            );
            capture_client
                .SetEventHandle(capture_event.0)
                .map_err(|e| Error::Platform(format!("capture SetEventHandle: {e}")))?;
            let capture: IAudioCaptureClient = capture_client
                .GetService()
                .map_err(|e| Error::Platform(format!("IAudioCaptureClient: {e}")))?;

            let render_client = open_render_client(&device_id)?;
            let render_flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            render_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    render_flags,
                    BUFFER_DURATION_HNS,
                    0,
                    &format,
                    None,
                )
                .map_err(|e| Error::Platform(format!("render Initialize: {e}")))?;
            let render_event = OwnedEvent(
                CreateEventW(None, false, false, None)
                    .map_err(|e| Error::Platform(format!("render event: {e}")))?,
            );
            render_client
                .SetEventHandle(render_event.0)
                .map_err(|e| Error::Platform(format!("render SetEventHandle: {e}")))?;
            let render: IAudioRenderClient = render_client
                .GetService()
                .map_err(|e| Error::Platform(format!("IAudioRenderClient: {e}")))?;
            let render_frames = render_client
                .GetBufferSize()
                .map_err(|e| Error::Platform(format!("render GetBufferSize: {e}")))?;

            let block_align = format.nBlockAlign as usize;
            // Two seconds of audio capacity; bounded latency.
            let mut ring = RingBuffer::new(format.nAvgBytesPerSec as usize * 2);

            capture_client
                .Start()
                .map_err(|e| Error::Platform(format!("capture Start: {e}")))?;
            render_client
                .Start()
                .map_err(|e| Error::Platform(format!("render Start: {e}")))?;
            let _ = started.send(Ok(()));

            // This estimates software buffering; it does not measure acoustic
            // end-to-end latency.
            let capture_period_ms = BUFFER_DURATION_HNS as f32 / 10_000.0;

            while !stop.load(Ordering::Relaxed) {
                let _ = WaitForSingleObject(capture_event.0, 100);
                loop {
                    let mut data: *mut u8 = ptr::null_mut();
                    let mut frames: u32 = 0;
                    let mut flags: u32 = 0;
                    capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                        .map_err(|e| Error::Platform(format!("capture GetBuffer: {e}")))?;
                    if frames == 0 {
                        let _ = capture.ReleaseBuffer(0);
                        break;
                    }
                    let bytes = frames as usize * block_align;
                    if !data.is_null() && (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) == 0 {
                        let slice = std::slice::from_raw_parts(data, bytes);
                        ring.push(slice);
                    } else {
                        ring.push(&vec![0u8; bytes]);
                    }
                    capture
                        .ReleaseBuffer(frames)
                        .map_err(|e| Error::Platform(format!("capture ReleaseBuffer: {e}")))?;

                    let padding = render_client
                        .GetCurrentPadding()
                        .map_err(|e| Error::Platform(format!("render GetCurrentPadding: {e}")))?;
                    let available_frames = render_frames.saturating_sub(padding);
                    if available_frames > 0 && ring.len() >= block_align {
                        let frames_to_write =
                            (ring.len() / block_align).min(available_frames as usize);
                        if frames_to_write > 0 {
                            let buffer = render
                                .GetBuffer(frames_to_write as u32)
                                .map_err(|e| Error::Platform(format!("render GetBuffer: {e}")))?;
                            if buffer.is_null() {
                                return Err(Error::Backend(
                                    "render GetBuffer returned a null buffer".into(),
                                ));
                            }
                            let out = std::slice::from_raw_parts_mut(
                                buffer,
                                frames_to_write * block_align,
                            );
                            ring.pop_into(out);
                            render
                                .ReleaseBuffer(frames_to_write as u32, 0)
                                .map_err(|e| {
                                    Error::Platform(format!("render ReleaseBuffer: {e}"))
                                })?;
                            let queued_render_frames =
                                render_client.GetCurrentPadding().map_err(|e| {
                                    Error::Platform(format!("render GetCurrentPadding: {e}"))
                                })?;
                            let queued_ring_frames = (ring.len() / block_align) as u32;
                            let estimate_ms = capture_period_ms
                                + ((queued_render_frames + queued_ring_frames) as f32
                                    / format.nSamplesPerSec as f32)
                                    * 1000.0;
                            if let Ok(mut guard) = latency_ms.lock() {
                                *guard = Some(estimate_ms);
                            }
                        }
                    }
                }
            }

            let _ = capture_client.Stop();
            let _ = render_client.Stop();
            Ok(())
        })
    };

    if let Err(error) = run() {
        let message = error.to_string();
        if let Ok(mut guard) = failure.lock() {
            *guard = Some(message.clone());
        }
        let _ = wasapi::set_process_muted(pid, previous_muted);
        let _ = started.send(Err(message));
    }
}

struct ActiveRoute {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    latency_ms: Arc<Mutex<Option<f32>>>,
    failure: Arc<Mutex<Option<String>>>,
    pid: u32,
    device_id: String,
    previous_muted: bool,
}

impl ActiveRoute {
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        // Restore the original mute state of the muted session.
        let _ = wasapi::set_process_muted(self.pid, self.previous_muted);
    }
}

/// Capture-and-re-render backend.
pub struct CaptureRenderBackend {
    routes: Mutex<HashMap<String, ActiveRoute>>,
}

impl std::fmt::Debug for CaptureRenderBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CaptureRenderBackend").finish()
    }
}

impl Default for CaptureRenderBackend {
    fn default() -> Self {
        Self {
            routes: Mutex::new(HashMap::new()),
        }
    }
}

impl CaptureRenderBackend {
    /// Create the backend. Device access is lazy.
    pub fn new() -> Result<Self> {
        Ok(Self::default())
    }

    fn lock_routes(&self) -> Result<std::sync::MutexGuard<'_, HashMap<String, ActiveRoute>>> {
        self.routes
            .lock()
            .map_err(|_| Error::Backend("route state lock poisoned".into()))
    }
}

impl Drop for CaptureRenderBackend {
    fn drop(&mut self) {
        if let Ok(mut routes) = self.routes.lock() {
            for (_, mut route) in routes.drain() {
                route.stop();
            }
        }
    }
}

impl Backend for CaptureRenderBackend {
    fn name(&self) -> &'static str {
        "capture_render"
    }

    fn enumerate_output_devices(&self) -> Result<Vec<DeviceInfo>> {
        wasapi::enumerate_render_devices()
    }

    fn enumerate_app_sessions(&self) -> Result<Vec<AudioSession>> {
        wasapi::enumerate_sessions()
    }

    fn get_app_output_device(&self, app: &AppIdentity) -> Result<Option<String>> {
        if let Ok(routes) = self.routes.lock() {
            if let Some(route) = routes.get(&app.key()) {
                return Ok(Some(route.device_id.clone()));
            }
        }
        let sessions = wasapi::enumerate_sessions()?;
        if let Some(session) = sessions.into_iter().find(|s| s.identity.matches(app)) {
            if session.device_id.is_some() {
                return Ok(session.device_id);
            }
        }
        self.default_output_device_id()
    }

    fn set_app_output_device(&self, app: &AppIdentity, device_id: &str) -> Result<()> {
        let devices = self.enumerate_output_devices()?;
        if !devices.iter().any(|d| d.id == device_id) {
            return Err(Error::DeviceNotFound(device_id.to_string()));
        }
        let pid = wasapi::find_pid_for_app(app)?;

        // Stop any existing route for this app first.
        if let Ok(mut routes) = self.routes.lock() {
            if let Some(mut existing) = routes.remove(&app.key()) {
                existing.stop();
            }
        }

        let previous_muted = wasapi::get_process_muted(pid).unwrap_or(false);
        // Silence the original path. Side effects documented at module top.
        wasapi::set_process_muted(pid, true)?;

        let stop = Arc::new(AtomicBool::new(false));
        let latency_ms = Arc::new(Mutex::new(None));
        let failure = Arc::new(Mutex::new(None));
        let (started_tx, started_rx) = mpsc::channel();
        let thread_stop = Arc::clone(&stop);
        let thread_latency = Arc::clone(&latency_ms);
        let thread_failure = Arc::clone(&failure);
        let thread_device = device_id.to_string();
        let handle = std::thread::Builder::new()
            .name(format!("audinium-pump-{}", app.executable))
            .spawn(move || {
                run_pump(
                    pid,
                    thread_device,
                    thread_stop,
                    thread_latency,
                    thread_failure,
                    previous_muted,
                    started_tx,
                )
            })
            .map_err(|e| Error::Platform(format!("spawn pump thread: {e}")))?;

        match started_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                stop.store(true, Ordering::Relaxed);
                let _ = handle.join();
                let _ = wasapi::set_process_muted(pid, previous_muted);
                return Err(Error::Backend(message));
            }
            Err(_) => {
                stop.store(true, Ordering::Relaxed);
                let _ = handle.join();
                let _ = wasapi::set_process_muted(pid, previous_muted);
                return Err(Error::Backend(
                    "capture/render pipeline did not start in time".into(),
                ));
            }
        }

        let mut routes = self.lock_routes()?;
        routes.insert(
            app.key(),
            ActiveRoute {
                stop,
                handle: Some(handle),
                latency_ms,
                failure,
                pid,
                device_id: device_id.to_string(),
                previous_muted,
            },
        );
        Ok(())
    }

    fn clear_app_output_device(&self, app: &AppIdentity) -> Result<()> {
        let mut routes = self.lock_routes()?;
        if let Some(mut route) = routes.remove(&app.key()) {
            route.stop();
            return Ok(());
        }
        // No route in this process. A previous run can have ended abnormally
        // while the app was muted for capture; lift that mute so sound returns.
        if let Ok(pid) = wasapi::find_pid_for_app(app) {
            if wasapi::get_process_muted(pid).unwrap_or(false) {
                let _ = wasapi::set_process_muted(pid, false);
            }
        }
        Ok(())
    }

    fn supports_fan_out(&self) -> bool {
        false
    }

    fn supports_per_app_controls(&self) -> bool {
        false
    }

    fn route_latency_ms(&self, app: &AppIdentity) -> Result<Option<f32>> {
        let routes = self.lock_routes()?;
        let Some(route) = routes.get(&app.key()) else {
            return Ok(None);
        };
        if let Some(message) = route
            .failure
            .lock()
            .map_err(|_| Error::Backend("route failure lock poisoned".into()))?
            .as_ref()
        {
            return Err(Error::Backend(format!(
                "capture/render pipeline failed: {message}"
            )));
        }
        let value = route
            .latency_ms
            .lock()
            .map_err(|_| Error::Backend("latency lock poisoned".into()))?
            .to_owned();
        Ok(value)
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            name: self.name().to_string(),
            supports_fan_out: false,
            supports_per_app_controls: false,
            reports_latency: true,
            latency_is_estimate: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_round_trips_and_bounds_capacity() {
        let mut ring = RingBuffer::new(8);
        ring.push(b"hello");
        assert_eq!(ring.len(), 5);
        let mut out = [0u8; 3];
        assert_eq!(ring.pop_into(&mut out), 3);
        assert_eq!(&out, b"hel");
        assert_eq!(ring.len(), 2);
        ring.push(b"0123456789");
        assert_eq!(ring.len(), 8);
        let mut all = [0u8; 16];
        let n = ring.pop_into(&mut all);
        assert_eq!(n, 8);
        assert_eq!(&all[..8], b"23456789");
    }

    #[test]
    fn pcm_format_is_48k_stereo_16bit() {
        let format = pcm_format();
        let samples = format.nSamplesPerSec;
        let channels = format.nChannels;
        let bits = format.wBitsPerSample;
        let block = format.nBlockAlign;
        let avg = format.nAvgBytesPerSec;
        assert_eq!(samples, 48_000);
        assert_eq!(channels, 2);
        assert_eq!(bits, 16);
        assert_eq!(block, 4);
        assert_eq!(avg, 192_000);
    }
}
