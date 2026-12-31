//! Automation: startup restore, auto re-binding, auto profile switching,
//! call mode, and scheduled profile changes.
//!
//! This module is pure logic: it takes a snapshot of sessions and devices and
//! returns actions. The host applies the actions through `RouteManager` and
//! debounces session-created events (see `debounce_key`).

use std::collections::HashMap;

use crate::config::{AppConfig, CallRule};
use crate::model::{AppIdentity, AudioSession, RouteConfig, SessionState};

/// Action produced by automation.
#[derive(Debug, Clone, PartialEq)]
pub enum AutomationAction {
    /// Apply a saved route to an app (auto re-binding or startup restore).
    ApplyRoute(RouteConfig),
    /// Switch to a profile.
    SwitchProfile {
        /// Profile name.
        name: String,
        /// Why the switch happened (for the log).
        reason: String,
    },
    /// Call mode started: route the call app to the headset.
    CallStarted {
        /// Call app.
        app: AppIdentity,
        /// Headset device ID, when configured.
        headset_device_id: Option<String>,
    },
    /// Call mode ended: restore everything.
    CallEnded,
}

/// Debounce tracker for session-created notifications.
#[derive(Debug, Default)]
pub struct Debouncer {
    last_seen: HashMap<String, u64>,
}

impl Debouncer {
    /// Create a debouncer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Stable debounce key for an app identity.
    pub fn debounce_key(identity: &AppIdentity) -> String {
        identity.key()
    }

    /// True when the app is new or reappeared after the debounce window.
    pub fn should_bind(&mut self, identity: &AppIdentity, now_ms: u64, window_ms: u64) -> bool {
        let key = Self::debounce_key(identity);
        match self.last_seen.get(&key) {
            Some(last) if now_ms.saturating_sub(*last) < window_ms => false,
            _ => {
                self.last_seen.insert(key, now_ms);
                true
            }
        }
    }

    /// Forget an app when its session disappears.
    pub fn forget(&mut self, identity: &AppIdentity) {
        self.last_seen.remove(&Self::debounce_key(identity));
    }
}

/// Match one call rule against the current sessions.
pub fn rule_matches(rule: &CallRule, sessions: &[AudioSession]) -> bool {
    sessions.iter().any(|session| {
        if !session
            .identity
            .executable
            .eq_ignore_ascii_case(&rule.executable)
        {
            return false;
        }
        if let Some(expected) = &rule.publisher {
            match &session.identity.publisher {
                Some(actual) if expected.eq_ignore_ascii_case(actual) => {}
                _ => return false,
            }
        }
        match rule.kind.as_str() {
            "process_only" => true,
            // active_session: the call app must have an Active session.
            _ => session.state == SessionState::Active,
        }
    })
}

/// Find the active call app, if any.
///
/// Rules are checked in order; priority rules win. Google Meet is detected as
/// an active browser audio session because tab titles are not visible to the
/// audio session API (documented limitation).
pub fn detect_call(config: &AppConfig, sessions: &[AudioSession]) -> Option<AppIdentity> {
    let mode = config.call_mode.clone();
    if !mode.enabled {
        return None;
    }
    let active = mode
        .rules
        .iter()
        .filter(|rule| rule_matches(rule, sessions))
        .max_by_key(|rule| rule.priority)?;
    sessions
        .iter()
        .find(|s| {
            s.identity.matches(&AppIdentity::new(
                rule_executable(active),
                active.publisher.clone(),
            ))
        })
        .map(|s| s.identity.clone())
}

fn rule_executable(rule: &CallRule) -> &str {
    &rule.executable
}

/// Compute automation actions for a snapshot.
///
/// `now_minute_of_day` and `now_weekday` (0 = Sunday) drive the scheduler.
/// `connected_devices` is used for device-connect profile switches and call
/// restoration.
pub fn evaluate(
    config: &AppConfig,
    sessions: &[AudioSession],
    connected_devices: &[String],
    now_minute_of_day: u16,
    now_weekday: u8,
    call_active: &mut bool,
) -> Vec<AutomationAction> {
    let mut actions = Vec::new();

    // 1. Call mode: route the call app to the configured headset, lower others.
    let detected = detect_call(config, sessions);
    match (detected, *call_active) {
        (Some(app), false) => {
            *call_active = true;
            actions.push(AutomationAction::CallStarted {
                app,
                headset_device_id: config.call_mode.headset_device_id.clone(),
            });
        }
        (None, true) => {
            *call_active = false;
            actions.push(AutomationAction::CallEnded);
        }
        _ => {}
    }

    // 2. Auto re-binding: saved routes for running apps (skipped during a call,
    // because call mode owns routing until the call ends).
    if !*call_active {
        for route in config.effective_routes() {
            if sessions.iter().any(|s| s.identity.matches(&route.app)) {
                actions.push(AutomationAction::ApplyRoute(route));
            }
        }
    }

    // 3. Automatic profile switching on device connect.
    for switch in &config.auto_switches {
        if let Some(device) = &switch.on_device_connect {
            if connected_devices.iter().any(|d| d == device)
                && config.active_profile.as_deref() != Some(switch.profile.as_str())
            {
                actions.push(AutomationAction::SwitchProfile {
                    name: switch.profile.clone(),
                    reason: format!("device connected: {device}"),
                });
            }
        }
        if !switch.on_apps_running.is_empty() {
            let all_running = switch.on_apps_running.iter().all(|exe| {
                sessions
                    .iter()
                    .any(|s| s.identity.executable.eq_ignore_ascii_case(exe))
            });
            if all_running && config.active_profile.as_deref() != Some(switch.profile.as_str()) {
                actions.push(AutomationAction::SwitchProfile {
                    name: switch.profile.clone(),
                    reason: format!("apps running: {}", switch.on_apps_running.join(", ")),
                });
            }
        }
    }

    // 4. Scheduled profile changes (local scheduler; fires once per day).
    let mut due: Vec<&crate::config::Schedule> = config
        .schedules
        .iter()
        .filter(|s| {
            (s.days.is_empty() || s.days.contains(&now_weekday))
                && s.minute_of_day == now_minute_of_day
        })
        .collect();
    due.sort_by_key(|s| s.minute_of_day);
    for schedule in due {
        let key = format!(
            "{now_weekday}-{:04}-{}",
            schedule.minute_of_day, schedule.profile
        );
        if config.last_schedule_key.as_deref() == Some(key.as_str()) {
            continue;
        }
        if config.active_profile.as_deref() != Some(schedule.profile.as_str()) {
            actions.push(AutomationAction::SwitchProfile {
                name: schedule.profile.clone(),
                reason: format!("schedule at minute {}", schedule.minute_of_day),
            });
        }
    }

    actions
}

/// Apply call-mode side effects to other apps using the backend.
/// `app_actions` is returned so the host can route the call app.
pub fn call_mode_volume_targets(
    config: &AppConfig,
    sessions: &[AudioSession],
    call_app: &AppIdentity,
) -> Vec<(AppIdentity, f32, bool)> {
    // (app, volume, mute) for every app that is not the call app.
    let mode = &config.call_mode;
    sessions
        .iter()
        .filter(|s| !s.identity.matches(call_app))
        .map(|s| (s.identity.clone(), mode.lower_others_to, mode.mute_others))
        .collect()
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::config::{AutoSwitch, CallRule, Schedule};
    use crate::model::AppIdentity;

    fn session(exe: &str, state: SessionState) -> AudioSession {
        AudioSession {
            pid: 1,
            identity: AppIdentity::new(exe, None),
            device_id: None,
            state,
        }
    }

    #[test]
    fn debouncer_ignores_repeat_within_window() {
        let mut debouncer = Debouncer::new();
        let app = AppIdentity::new("spotify.exe", None);
        assert!(debouncer.should_bind(&app, 1_000, 500));
        assert!(!debouncer.should_bind(&app, 1_200, 500));
        assert!(debouncer.should_bind(&app, 1_600, 500));
    }

    #[test]
    fn rule_matching_respects_kind_and_publisher() {
        let active = [session("zoom.exe", SessionState::Active)];
        let inactive = [session("zoom.exe", SessionState::Inactive)];
        let rule = CallRule {
            executable: "zoom.exe".into(),
            publisher: None,
            kind: "active_session".into(),
            priority: false,
        };
        assert!(rule_matches(&rule, &active));
        assert!(!rule_matches(&rule, &inactive));
        let process_rule = CallRule {
            kind: "process_only".into(),
            ..rule.clone()
        };
        assert!(rule_matches(&process_rule, &inactive));
        let publisher_rule = CallRule {
            publisher: Some("Zoom".into()),
            ..rule
        };
        assert!(!rule_matches(&publisher_rule, &active));
    }

    #[test]
    fn call_mode_starts_lowers_and_ends() {
        let mut config = AppConfig::default();
        config.call_mode.enabled = true;
        config.call_mode.headset_device_id = Some("dev-headset".into());
        let mut call_active = false;
        let sessions = vec![
            session("zoom.exe", SessionState::Active),
            session("spotify.exe", SessionState::Active),
        ];
        let actions = evaluate(&config, &sessions, &[], 0, 0, &mut call_active);
        assert!(call_active);
        assert!(matches!(
            actions.first(),
            Some(AutomationAction::CallStarted { app, headset_device_id })
                if app.executable == "zoom.exe" && headset_device_id.as_deref() == Some("dev-headset")
        ));
        let targets =
            call_mode_volume_targets(&config, &sessions, &AppIdentity::new("zoom.exe", None));
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].1, 0.4);
        let none = vec![session("spotify.exe", SessionState::Active)];
        let actions = evaluate(&config, &none, &[], 0, 0, &mut call_active);
        assert!(!call_active);
        assert!(actions.contains(&AutomationAction::CallEnded));
    }

    #[test]
    fn auto_switch_on_device_and_schedule_once() {
        let mut config = AppConfig::default();
        config.profiles.insert("Headset".into(), Default::default());
        config.profiles.insert("Night".into(), Default::default());
        config.auto_switches.push(AutoSwitch {
            profile: "Headset".into(),
            on_device_connect: Some("dev-usb".into()),
            on_apps_running: vec![],
        });
        config.schedules.push(Schedule {
            minute_of_day: 1380,
            days: vec![1],
            profile: "Night".into(),
        });
        let mut call_active = false;
        let actions = evaluate(
            &config,
            &[],
            &["dev-usb".to_string()],
            100,
            0,
            &mut call_active,
        );
        assert!(
            matches!(actions.first(), Some(AutomationAction::SwitchProfile { name, .. }) if name == "Headset")
        );
        config.active_profile = Some("Headset".into());
        config.last_schedule_key = Some("1-1380-Night".into());
        let actions = evaluate(&config, &[], &["dev-usb".into()], 1380, 1, &mut call_active);
        assert!(actions.is_empty());
        config.last_schedule_key = None;
        let actions = evaluate(&config, &[], &[], 1380, 1, &mut call_active);
        assert!(
            matches!(actions.first(), Some(AutomationAction::SwitchProfile { name, .. }) if name == "Night")
        );
    }
}
