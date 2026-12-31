//! Audinium desktop host.

use serde::Serialize;

/// System appearance snapshot sent to the frontend.
#[derive(Debug, Serialize)]
pub struct SystemAppearance {
    /// "dark" or "light" from the Windows app theme.
    pub theme: String,
    /// True when the Windows "Show animations" setting is off.
    pub reduced_motion: bool,
}

#[tauri::command]
fn get_system_appearance() -> SystemAppearance {
    let theme = match audio_engine::system::windows_app_theme() {
        Ok(audio_engine::system::AppTheme::Light) => "light",
        Ok(audio_engine::system::AppTheme::Dark) | Err(_) => "dark",
    };
    let reduced_motion = match audio_engine::system::windows_animations_enabled() {
        Ok(enabled) => !enabled,
        Err(_) => false,
    };
    SystemAppearance {
        theme: theme.to_string(),
        reduced_motion,
    }
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_system_appearance])
        .run(tauri::generate_context!())
        .expect("error while running Audinium");
}
