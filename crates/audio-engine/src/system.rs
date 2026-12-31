//! Read-only Windows system appearance queries.

use crate::error::{Error, Result};

/// Operating system app theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppTheme {
    /// AMOLED dark theme.
    Dark,
    /// Newsprint light theme.
    Light,
}

/// Read the Windows "app theme" setting (Settings > Personalization > Colors).
pub fn windows_app_theme() -> Result<AppTheme> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let value: Vec<u16> = "AppsUseLightTheme"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut data: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(value.as_ptr()),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut data as *mut u32 as *mut std::ffi::c_void),
                Some(&mut size),
            )
        };
        if status.is_err() {
            return Ok(AppTheme::Dark);
        }
        Ok(if data == 0 {
            AppTheme::Dark
        } else {
            AppTheme::Light
        })
    }
    #[cfg(not(windows))]
    {
        Err(Error::Platform(
            "windows_app_theme is only available on Windows".to_string(),
        ))
    }
}

/// Read the Windows "Show animations" setting.
///
/// Returns `true` when animations are enabled by the OS.
pub fn windows_animations_enabled() -> Result<bool> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        };
        let mut enabled = windows::Win32::Foundation::BOOL::default();
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(&mut enabled as *mut _ as *mut std::ffi::c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        if ok.is_err() {
            return Err(Error::Platform(
                "SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION) failed".to_string(),
            ));
        }
        Ok(enabled.as_bool())
    }
    #[cfg(not(windows))]
    {
        Err(Error::Platform(
            "windows_animations_enabled is only available on Windows".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_queries_return_values_on_windows() {
        // These calls read the real system settings; they must not error on Windows.
        let theme = windows_app_theme().expect("theme read");
        assert!(matches!(theme, AppTheme::Dark | AppTheme::Light));
        let _ = windows_animations_enabled();
    }
}
