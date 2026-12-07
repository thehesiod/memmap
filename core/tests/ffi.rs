use memmap_core::ffi::*;
use std::ffi::{CStr, CString};

unsafe fn take(text: *mut std::ffi::c_char) -> String {
    assert!(!text.is_null());
    let s = CStr::from_ptr(text).to_str().unwrap().to_string();
    mm_string_free(text);
    s
}

#[test]
fn round_trip_through_the_c_interface() {
    unsafe {
        assert_eq!(mm_abi_version(), 1);
        let settings = CString::new(r#"{"grouping":"processTree"}"#).unwrap();
        let app = mm_app_new(settings.as_ptr());
        assert!(!app.is_null());

        let viewport = CString::new(r#"{"type":"setViewport","width":800,"height":600}"#).unwrap();
        assert_eq!(mm_app_dispatch(app, viewport.as_ptr()), 1);

        let snap = mm_collect(false, true);
        assert!(!snap.is_null());
        let snap_json: serde_json::Value =
            serde_json::from_str(&take(mm_snapshot_json(snap))).unwrap();
        assert_eq!(snap_json["platform"], "mac");
        assert_eq!(mm_app_apply_snapshot(app, snap), 3);

        let scene: serde_json::Value = serde_json::from_str(&take(mm_app_scene_json(app))).unwrap();
        assert!(scene["boxes"].as_array().unwrap().len() > 10);
        assert!(scene["boxes"][0]["rect"]["w"].as_f64().unwrap() > 0.0);

        let panel: serde_json::Value = serde_json::from_str(&take(mm_app_panel_json(app))).unwrap();
        assert_eq!(panel["settings"]["grouping"], "processTree");
        assert!(panel["status"]["text"].as_str().unwrap().contains("procs"));

        let bad = CString::new("{nope").unwrap();
        assert_eq!(mm_app_dispatch(app, bad.as_ptr()), 0);
        assert!(take(mm_last_error()).starts_with("invalid action"));
        assert!(mm_last_error().is_null(), "reading the error clears it");

        assert!(!mm_app_wants_split(app));
        let settings: serde_json::Value =
            serde_json::from_str(&take(mm_app_settings_json(app))).unwrap();
        assert_eq!(settings["interval"], 5.0);
        mm_app_free(app);
    }
}

#[test]
fn null_pointers_are_harmless() {
    unsafe {
        assert_eq!(mm_app_dispatch(std::ptr::null_mut(), std::ptr::null()), 0);
        assert!(mm_app_scene_json(std::ptr::null()).is_null());
        mm_app_free(std::ptr::null_mut());
        mm_snapshot_free(std::ptr::null_mut());
        mm_string_free(std::ptr::null_mut());
        let app = mm_app_new(std::ptr::null());
        assert!(!app.is_null());
        mm_app_free(app);
    }
}
