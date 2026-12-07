//! The C interface both apps use. Data crosses as UTF-8 JSON strings; the state stays in Rust.
//!
//! Threading: `mm_collect` may run on any thread. Every `mm_app_*` call on one app must come
//! from one thread at a time, normally the UI thread. Strings returned here must be released
//! with `mm_string_free`; snapshots not handed to `mm_app_apply_snapshot` with `mm_snapshot_free`.
use crate::app::{Action, AppState, Settings};
use crate::model::Snapshot;
use std::cell::RefCell;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

thread_local! {
    static LAST_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn set_error(message: impl Into<String>) {
    LAST_ERROR.with(|e| *e.borrow_mut() = Some(message.into()));
}

fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(panic) => {
            let message = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "internal error".into());
            set_error(message);
            fallback
        }
    }
}

fn to_c(text: String) -> *mut c_char {
    CString::new(text.replace('\0', ""))
        .map(CString::into_raw)
        .unwrap_or(ptr::null_mut())
}

unsafe fn from_c<'a>(text: *const c_char) -> Option<&'a str> {
    if text.is_null() {
        None
    } else {
        CStr::from_ptr(text).to_str().ok()
    }
}

fn json<T: serde::Serialize>(value: &T) -> *mut c_char {
    match serde_json::to_string(value) {
        Ok(text) => to_c(text),
        Err(e) => {
            set_error(e.to_string());
            ptr::null_mut()
        }
    }
}

/// The version of this interface. Bump it when a function or a JSON shape changes.
#[no_mangle]
pub extern "C" fn mm_abi_version() -> u32 {
    1
}

/// The last error on this thread, or null. Release it with `mm_string_free`.
#[no_mangle]
pub extern "C" fn mm_last_error() -> *mut c_char {
    LAST_ERROR
        .with(|e| e.borrow_mut().take())
        .map(to_c)
        .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `text` must come from this library and not be released twice.
#[no_mangle]
pub unsafe extern "C" fn mm_string_free(text: *mut c_char) {
    if !text.is_null() {
        drop(CString::from_raw(text));
    }
}

/// Collects a snapshot of every process. Blocks for up to a few seconds; call it off the UI thread.
/// Returns null on failure; see `mm_last_error`.
#[no_mangle]
pub extern "C" fn mm_collect(split: bool, demo: bool) -> *mut Snapshot {
    guard(ptr::null_mut(), || {
        let result = if demo {
            Ok(crate::demo::snapshot())
        } else {
            crate::collect::collect(split)
        };
        match result {
            Ok(snapshot) => Box::into_raw(Box::new(snapshot)),
            Err(e) => {
                set_error(e);
                ptr::null_mut()
            }
        }
    })
}

/// # Safety
/// `snapshot` must come from `mm_collect` and not be released twice.
#[no_mangle]
pub unsafe extern "C" fn mm_snapshot_free(snapshot: *mut Snapshot) {
    if !snapshot.is_null() {
        drop(Box::from_raw(snapshot));
    }
}

/// The snapshot as JSON, for debugging and tests.
///
/// # Safety
/// `snapshot` must come from `mm_collect`.
#[no_mangle]
pub unsafe extern "C" fn mm_snapshot_json(snapshot: *const Snapshot) -> *mut c_char {
    match snapshot.as_ref() {
        Some(s) => guard(ptr::null_mut(), || json(s)),
        None => ptr::null_mut(),
    }
}

/// Creates the view state from saved settings JSON, or defaults when it is null or invalid.
///
/// # Safety
/// `settings_json` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn mm_app_new(settings_json: *const c_char) -> *mut AppState {
    let settings = from_c(settings_json)
        .and_then(|t| serde_json::from_str::<Settings>(t).ok())
        .unwrap_or_default();
    guard(ptr::null_mut(), || {
        Box::into_raw(Box::new(AppState::new(settings)))
    })
}

/// # Safety
/// `app` must come from `mm_app_new` and not be released twice.
#[no_mangle]
pub unsafe extern "C" fn mm_app_free(app: *mut AppState) {
    if !app.is_null() {
        drop(Box::from_raw(app));
    }
}

/// Hands a snapshot to the app, which takes ownership of it. Returns the effect bits.
///
/// # Safety
/// `app` from `mm_app_new`; `snapshot` from `mm_collect`, not used again afterwards.
#[no_mangle]
pub unsafe extern "C" fn mm_app_apply_snapshot(app: *mut AppState, snapshot: *mut Snapshot) -> u32 {
    let (Some(app), false) = (app.as_mut(), snapshot.is_null()) else {
        return 0;
    };
    let snapshot = *Box::from_raw(snapshot);
    guard(0, || app.apply_snapshot(snapshot))
}

/// Applies one action, given as JSON such as `{"type":"setMode","mode":"footprint"}`.
/// Returns the effect bits; 0 when nothing changed or the action is invalid.
///
/// # Safety
/// `app` from `mm_app_new`; `action_json` a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn mm_app_dispatch(app: *mut AppState, action_json: *const c_char) -> u32 {
    let Some(app) = app.as_mut() else { return 0 };
    let Some(text) = from_c(action_json) else {
        return 0;
    };
    match serde_json::from_str::<Action>(text) {
        Ok(action) => guard(0, || app.dispatch(action)),
        Err(e) => {
            set_error(format!("invalid action: {e}"));
            0
        }
    }
}

/// # Safety
/// `app` from `mm_app_new`.
#[no_mangle]
pub unsafe extern "C" fn mm_app_wants_split(app: *const AppState) -> bool {
    app.as_ref().is_some_and(AppState::wants_split)
}

/// # Safety
/// `app` from `mm_app_new`.
#[no_mangle]
pub unsafe extern "C" fn mm_app_settings_json(app: *const AppState) -> *mut c_char {
    app.as_ref()
        .map(|a| guard(ptr::null_mut(), || json(&a.settings)))
        .unwrap_or(ptr::null_mut())
}

/// The boxes to draw, as JSON. Changes when an action returns the SCENE bit.
///
/// # Safety
/// `app` from `mm_app_new`.
#[no_mangle]
pub unsafe extern "C" fn mm_app_scene_json(app: *const AppState) -> *mut c_char {
    app.as_ref()
        .map(|a| guard(ptr::null_mut(), || json(&a.scene())))
        .unwrap_or(ptr::null_mut())
}

/// Toolbar, status, breadcrumbs, highlight keys and details, as JSON. Changes with the PANEL bit.
///
/// # Safety
/// `app` from `mm_app_new`.
#[no_mangle]
pub unsafe extern "C" fn mm_app_panel_json(app: *const AppState) -> *mut c_char {
    app.as_ref()
        .map(|a| guard(ptr::null_mut(), || json(&a.panel())))
        .unwrap_or(ptr::null_mut())
}
