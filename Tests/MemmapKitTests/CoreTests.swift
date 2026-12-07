import Foundation
import MemmapKit
import Testing

// These check the Swift side of the boundary: that the core links and its JSON decodes.
// The core's own behaviour is tested in Rust (core/tests).

private func demoApp(_ settings: String? = nil) throws -> CoreApp {
  let app = CoreApp(settingsJSON: settings)
  app.dispatch("setViewport", ["width": 1000, "height": 700])
  _ = app.apply(try Snapshot.collect(split: false, demo: true))
  return app
}

@Test func demoSceneAndPanelDecode() throws {
  let app = try demoApp()
  let scene = try #require(app.scene())
  #expect(scene.boxes.count > 20)
  #expect(scene.boxes.contains { $0.key == "app:Browser" && $0.isGroup })
  let panel = try #require(app.panel())
  #expect(panel.platform == "mac")
  #expect(panel.hasTree && panel.modes.map(\.label) == ["RSS", "Shared split", "Footprint"])
  #expect(panel.status.text.contains("57 procs"))
}

@Test func clickPinsAndDoubleClickZooms() throws {
  let app = try demoApp()
  let box = try #require(app.scene()?.boxes.first { $0.key == "pid:502" })
  let point: [String: Any] = ["x": box.rect.x + 5, "y": box.rect.y + box.rect.h - 3]
  #expect(app.dispatch("click", point.merging(["count": 1]) { a, _ in a }) == .panel)
  #expect(app.panel()?.details?.pinned == true)
  #expect(app.dispatch("click", point.merging(["count": 2]) { a, _ in a }).contains(.scene))
  #expect(app.panel()?.breadcrumbs.count == 2)
}

@Test func settingsRoundTrip() throws {
  let app = try demoApp(#"{"mode":"footprint","grouping":"processTree","interval":7.5}"#)
  let settings = try #require(app.panel()?.settings)
  #expect(settings.mode == "footprint" && settings.grouping == "processTree" && settings.interval == 7.5)
  #expect(app.dispatch("setMode", ["mode": "sharedSplit"]).contains([.saveSettings, .refreshNow]))
  #expect(app.wantsSplit && app.settingsJSON.contains("sharedSplit"))
}

@Test func collectsThisMac() throws {
  let snapshot = try Snapshot.collect(split: true, demo: false)
  let json = try #require(snapshot.json)
  let object = try #require(try JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
  let processes = try #require(object["processes"] as? [[String: Any]])
  let me = try #require(processes.first { ($0["pid"] as? Int) == Int(getpid()) })
  #expect((me["rss"] as? Int ?? 0) > 0 && me["split"] is [String: Any])
  #expect(processes.contains { ($0["pid"] as? Int) == 1 })
  #expect((object["inspected"] as? Int ?? 0) > 0)
}
