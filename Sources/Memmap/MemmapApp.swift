import AppKit
import MemmapKit
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
  let model = AppModel()

  func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

@main
struct MemmapApp: App {
  @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate

  var body: some SwiftUI.Scene {
    Window("memmap", id: "main") {
      ContentView(model: delegate.model)
        .frame(minWidth: 600, minHeight: 400)
        .task { delegate.model.start() }
    }
    .defaultSize(width: 1200, height: 800)
    .commands {
      CommandGroup(after: .toolbar) {
        Button("Refresh Now") { delegate.model.refreshNow() }
          .keyboardShortcut("r")
      }
    }
  }
}

struct ContentView: View {
  let model: AppModel

  var body: some View {
    VStack(spacing: 0) {
      ToolbarView(model: model)
        .background(.background)
      Divider()
      HStack(spacing: 0) {
        VStack(alignment: .leading, spacing: 0) {
          if model.panel?.hasTree ?? false {
            Breadcrumb(model: model)
              .padding(.horizontal, 12)
              .padding(.vertical, 6)
          }
          // The treemap stays in the layout so the core knows its size before the first snapshot.
          ZStack {
            TreemapView(model: model)
            if !(model.panel?.hasTree ?? false) {
              ProgressView("Collecting…")
            }
          }
          .padding(.leading, 8)
          .padding(.trailing, 4)
          .padding(.bottom, 4)
        }
        Divider()
        DetailsPanel(model: model)
      }
    }
  }
}

private struct Breadcrumb: View {
  let model: AppModel

  var body: some View {
    let crumbs = model.panel?.breadcrumbs ?? []
    HStack(spacing: 4) {
      ForEach(Array(crumbs.enumerated()), id: \.offset) { index, crumb in
        if index > 0 { Text("›").foregroundStyle(.secondary) }
        if index < crumbs.count - 1 {
          Button(crumb.title) { model.send("zoomTo", ["depth": index]) }
            .buttonStyle(.link)
        } else {
          Text(crumb.title).foregroundStyle(.secondary)
        }
      }
    }
    .lineLimit(1)
  }
}
