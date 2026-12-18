//! Secret protection: decides what to record, wipes secrets when their time
//! is up, and handles "Behalten" / "Kein Secret".

use std::thread;
use std::time::Duration;

use clipwraith_core::{CopyInfo, PushOutcome, SecretTimeout, Settings, Verdict, evaluate};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use zeroize::Zeroizing;

use crate::state::{AppState, now_ms};
use crate::{EVENT_HISTORY_CHANGED, platform, popup, settings_store, tray};

/// Event sent to the popup when incognito or secret settings change.
pub const EVENT_STATUS_CHANGED: &str = "status-changed";

const ACTION_KEEP: &str = "keep";
const ACTION_NOT_SECRET: &str = "not-secret";

/// What the popup shows in its header.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub incognito: bool,
    pub detect_secrets: bool,
}

pub fn status(app: &AppHandle) -> Status {
    let s = app.state::<AppState>().settings().clone();
    Status {
        incognito: s.incognito,
        detect_secrets: s.detect_secrets,
    }
}

fn history_changed(app: &AppHandle) {
    let _ = app.emit(EVENT_HISTORY_CHANGED, ());
}

/// Called by the clipboard listener for every copied text.
pub fn on_copy(app: &AppHandle, text: String, source_app: Option<String>, marked_sensitive: bool) {
    let mut text = Zeroizing::new(text);
    let state = app.state::<AppState>();
    let (verdict, timeout, notify) = {
        let settings = state.settings();
        let not_secret = state.not_secret();
        let verdict = evaluate(
            &settings,
            &not_secret,
            CopyInfo {
                text: &text,
                source_app: source_app.as_deref(),
                marked_sensitive,
            },
        );
        (verdict, settings.secret_timeout, settings.notify_on_secret)
    };
    let now = now_ms();
    let outcome = match verdict {
        Verdict::Ignore(_) => return,
        Verdict::Record => state.history().push(std::mem::take(&mut *text), source_app, now),
        Verdict::Secret(detection) => {
            let label = detection.kind.label();
            let outcome = state.history().push_secret(
                std::mem::take(&mut *text),
                source_app,
                now,
                detection,
                timeout.millis(),
            );
            if notify {
                if let PushOutcome::Added(id) | PushOutcome::MovedToTop(id) = outcome {
                    notify_secret(app, id, label, timeout);
                }
            }
            outcome
        }
    };
    if outcome.changed() {
        history_changed(app);
    }
}

fn notify_secret(app: &AppHandle, id: u64, label: &str, timeout: SecretTimeout) {
    let title = format!("{label} erkannt");
    let body = match timeout.millis() {
        Some(ms) => format!(
            "Wird in {}:{:02} aus der Zwischenablage gelöscht. Einfügen funktioniert bis dahin normal.",
            ms / 60_000,
            (ms / 1000) % 60
        ),
        None => "Wird nur maskiert und nie gespeichert. Einfügen funktioniert normal.".to_string(),
    };
    let keep = format!("{ACTION_KEEP}:{id}");
    let not_secret = format!("{ACTION_NOT_SECRET}:{id}");
    let mut buttons = Vec::new();
    if timeout.millis().is_some() {
        buttons.push(("Behalten", keep.as_str()));
    }
    buttons.push(("Kein Secret", not_secret.as_str()));
    let handle = app.clone();
    let app_id = app.config().identifier.clone();
    platform::show_toast(&app_id, &title, &body, &buttons, move |action| {
        handle_toast_action(&handle, action.as_deref());
    });
}

fn handle_toast_action(app: &AppHandle, action: Option<&str>) {
    let parsed = action
        .and_then(|a| a.split_once(':'))
        .and_then(|(verb, id)| Some((verb, id.parse().ok()?)));
    match parsed {
        Some((ACTION_KEEP, id)) => {
            keep(app, id);
        }
        Some((ACTION_NOT_SECRET, id)) => {
            mark_not_secret(app, id);
        }
        _ => {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || popup::show(&handle, false));
        }
    }
}

/// "Behalten": no automatic wipe for this entry.
pub fn keep(app: &AppHandle, id: u64) -> bool {
    let kept = app.state::<AppState>().history().keep_secret(id);
    if kept {
        history_changed(app);
    }
    kept
}

/// "Kein Secret": shows the entry normally and leaves this text alone in
/// future copies (for as long as the app runs).
pub fn mark_not_secret(app: &AppHandle, id: u64) -> bool {
    let state = app.state::<AppState>();
    let text = state
        .history()
        .mark_not_secret(id)
        .map(|t| Zeroizing::new(t.to_string()));
    let Some(text) = text else { return false };
    state.not_secret().insert(&text);
    history_changed(app);
    true
}

/// Starts the 1-second timer that wipes expired secrets and picks up manual
/// edits of `settings.json`.
pub fn start_timer(app: &AppHandle) {
    let app = app.clone();
    let _ = thread::Builder::new().name("secret-timer".into()).spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            if let Some(old) = settings_store::reload_if_changed(&app) {
                apply_settings_change(&app, &old);
            }
            tick(&app);
        }
    });
}

fn tick(app: &AppHandle) {
    let state = app.state::<AppState>();
    let now = now_ms();
    let (wiped, purged) = {
        let mut history = state.history();
        if !history.has_pending_secrets() {
            return;
        }
        (history.expire_secrets(now), history.purge_wiped(now))
    };
    let remove_from_win_history = state.settings().remove_from_windows_history;
    let changed = !wiped.is_empty() || purged;
    for secret in wiped {
        platform::clear_clipboard_if(&secret.text);
        if remove_from_win_history {
            platform::remove_from_windows_history(secret.text);
        }
    }
    if changed {
        history_changed(app);
    }
}

/// On exit, a secret that is still waiting for its timer must not outlive
/// the app on the clipboard.
pub fn wipe_pending_on_exit(app: &AppHandle) {
    let state = app.state::<AppState>();
    let pending: Vec<Zeroizing<String>> = state
        .history()
        .iter()
        .filter(|e| {
            e.secret
                .as_ref()
                .is_some_and(|s| !s.kept && s.wiped_at_ms.is_none() && s.expires_at_ms.is_some())
        })
        .map(|e| Zeroizing::new(e.text.clone()))
        .collect();
    for text in pending {
        if platform::clear_clipboard_if(&text) {
            break;
        }
    }
}

/// Applies side effects of a settings change (from the tray or from a
/// manual edit of `settings.json`).
pub fn apply_settings_change(app: &AppHandle, old: &Settings) {
    let state = app.state::<AppState>();
    let new = state.settings().clone();
    if new.secret_timeout != old.secret_timeout {
        state.history().set_secret_timeout(new.secret_timeout.millis());
        history_changed(app);
    }
    if new.excluded_apps != old.excluded_apps {
        let mut removed = 0;
        for app_name in &new.excluded_apps {
            if !old.is_excluded(Some(app_name)) {
                removed += state.history().remove_from_app(app_name);
            }
        }
        if removed > 0 {
            history_changed(app);
        }
    }
    tray::sync(app);
    let _ = app.emit(EVENT_STATUS_CHANGED, status(app));
}

/// Changes settings, saves them and applies the side effects.
pub fn update_settings(app: &AppHandle, change: impl FnOnce(&mut Settings)) {
    let state = app.state::<AppState>();
    let old = {
        let mut settings = state.settings();
        let old = settings.clone();
        change(&mut settings);
        settings.normalize();
        old
    };
    settings_store::save(app);
    apply_settings_change(app, &old);
}
