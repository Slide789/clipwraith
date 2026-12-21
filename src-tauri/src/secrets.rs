//! Secret protection: decides what to record, wipes secrets when their time
//! is up, and handles "Behalten" / "Kein Secret".

use std::thread;
use std::time::Duration;

use clipwraith_core::{
    CopyInfo, NotSecretList, PushOutcome, SecretTimeout, Settings, Verdict, clean_url, evaluate,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use zeroize::Zeroizing;

use crate::platform::ClipContent;
use crate::state::{AppState, now_ms};
use crate::{EVENT_HISTORY_CHANGED, hotkey, platform, popup, settings_store, storage, tray};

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

/// Called by the clipboard listener for every copy.
pub fn on_copy(app: &AppHandle, content: ClipContent, source_app: Option<String>, marked_sensitive: bool) {
    let state = app.state::<AppState>();
    let settings = state.settings().clone();
    if settings.incognito || settings.is_excluded(source_app.as_deref()) {
        return;
    }
    let now = now_ms();
    let outcome = match content {
        ClipContent::Text(text) => {
            return on_copy_text(app, &settings, text, source_app, marked_sensitive);
        }
        ClipContent::Files(paths) => {
            if !settings.record_files {
                return;
            }
            state.history().push_files(paths, source_app, now)
        }
        ClipContent::Image(dib) => {
            if !settings.record_images {
                return;
            }
            let data = clipwraith_core::image::dib_to_rgba(&dib)
                .and_then(|rgba| clipwraith_core::image::image_data(&rgba));
            match data {
                Ok(image) => state.history().push_image(image, source_app, now),
                Err(e) => {
                    eprintln!("image not recorded: {e}");
                    return;
                }
            }
        }
    };
    if let PushOutcome::Added(id) | PushOutcome::MovedToTop(id) = outcome {
        storage::persist(app, id);
        history_changed(app);
    }
}

fn on_copy_text(
    app: &AppHandle,
    settings: &Settings,
    text: String,
    source_app: Option<String>,
    marked_sensitive: bool,
) {
    let mut text = Zeroizing::new(text);
    let state = app.state::<AppState>();
    let not_secret = storage::is_not_secret(app, &text);
    let verdict = {
        let mut list = NotSecretList::new();
        if not_secret {
            list.insert(&text);
        }
        evaluate(
            settings,
            &list,
            CopyInfo {
                text: &text,
                source_app: source_app.as_deref(),
                marked_sensitive,
            },
        )
    };
    let now = now_ms();
    let outcome = match verdict {
        Verdict::Ignore(_) => return,
        Verdict::Record => {
            // Links: remove tracking parameters on the clipboard too.
            if settings.clean_links {
                if let Some(clean) = clean_url(&text) {
                    if platform::write_clipboard_text(&clean, false).is_ok() {
                        *text = clean;
                    }
                }
            }
            state.history().push(std::mem::take(&mut *text), source_app, now)
        }
        Verdict::Secret(detection) => {
            let label = detection.kind.label();
            let timeout = settings.secret_timeout;
            let outcome = state.history().push_secret(
                std::mem::take(&mut *text),
                source_app,
                now,
                detection,
                timeout.millis(),
            );
            if settings.notify_on_secret {
                if let PushOutcome::Added(id) | PushOutcome::MovedToTop(id) = outcome {
                    notify_secret(app, id, label, timeout);
                }
            }
            outcome
        }
    };
    if let PushOutcome::Added(id) | PushOutcome::MovedToTop(id) = outcome {
        // For a secret this makes sure an older normal copy of the same text
        // is removed from disk.
        storage::persist(app, id);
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
    storage::add_not_secret(app, &text);
    storage::persist(app, id);
    history_changed(app);
    true
}

/// Starts the 1-second timer that wipes expired secrets, picks up manual
/// edits of `settings.json` and applies the retention rule once a minute.
pub fn start_timer(app: &AppHandle) {
    let app = app.clone();
    let _ = thread::Builder::new().name("secret-timer".into()).spawn(move || {
        let mut seconds: u64 = 0;
        loop {
            thread::sleep(Duration::from_secs(1));
            if let Some(old) = settings_store::reload_if_changed(&app) {
                apply_settings_change(&app, &old);
            }
            tick(&app);
            popup::release_if_idle(&app);
            if seconds % 60 == 0 {
                apply_retention(&app);
            }
            seconds += 1;
        }
    });
}

/// Removes entries older than the retention period (pinned ones stay).
pub fn apply_retention(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(max_age) = state.settings().retention_ms() else {
        return;
    };
    let removed = state.history().prune_older_than(max_age, now_ms());
    if !removed.is_empty() {
        storage::delete(app, &removed);
        history_changed(app);
    }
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
        let mut removed = Vec::new();
        for app_name in &new.excluded_apps {
            if !old.is_excluded(Some(app_name)) {
                removed.extend(state.history().remove_from_app(app_name));
            }
        }
        if !removed.is_empty() {
            storage::delete(app, &removed);
            history_changed(app);
        }
    }
    if new.history_config() != old.history_config() {
        state.history().set_config(new.history_config());
        let evicted = state.history().take_evicted();
        storage::delete(app, &evicted);
        history_changed(app);
    }
    if new.save_history != old.save_history {
        if new.save_history {
            storage::open_and_save_current(app);
        } else {
            storage::disable(app);
        }
    }
    if new.retention_days != old.retention_days {
        apply_retention(app);
    }
    if new.popup_hotkey != old.popup_hotkey {
        let _ = hotkey::register(app, &old.popup_hotkey);
    }
    if new.autostart != old.autostart {
        crate::autostart::set(app, new.autostart);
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
