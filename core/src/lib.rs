//! The shared core of memmap. The macOS (SwiftUI) and Windows (WinUI) apps both call it
//! through the C interface in `ffi`.
pub mod app;
pub mod collect;
pub mod demo;
pub mod ffi;
pub mod format;
pub mod grouping;
pub mod model;
pub mod navigation;
pub mod squarify;
