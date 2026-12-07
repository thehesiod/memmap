import Foundation
import MemmapKit
import Observation

/// Holds the shared Rust core and runs the refresh loop. Views read `scene` and `panel`
/// and change things with `send`.
@MainActor @Observable
final class AppModel {
  private(set) var scene: CoreScene?
  private(set) var panel: Panel?

  @ObservationIgnored private let core: CoreApp
  @ObservationIgnored private let defaults: UserDefaults
  @ObservationIgnored private let demo = ProcessInfo.processInfo.environment["MEMMAP_DEMO"] == "1"
  @ObservationIgnored private var loop: Task<Void, Never>?
  @ObservationIgnored private var sleepTask: Task<Bool, Never>?
  @ObservationIgnored private var wakeRequested = false

  init(defaults: UserDefaults = .standard) {
    self.defaults = defaults
    core = CoreApp(settingsJSON: Self.storedSettings(defaults))
    scene = core.scene()
    panel = core.panel()
  }

  /// Settings JSON, migrated from the separate keys older versions saved.
  private static func storedSettings(_ defaults: UserDefaults) -> String? {
    if let json = defaults.string(forKey: "settings") { return json }
    var legacy: [String: Any] = [:]
    if let mode = defaults.string(forKey: "mode") { legacy["mode"] = mode }
    if let grouping = defaults.string(forKey: "grouping") { legacy["grouping"] = grouping }
    if let compressed = defaults.object(forKey: "includeCompressed") as? Bool { legacy["includeCompressed"] = compressed }
    let interval = defaults.double(forKey: "interval")
    if interval >= refreshIntervalRange.lowerBound { legacy["interval"] = interval }
    guard !legacy.isEmpty, let data = try? JSONSerialization.data(withJSONObject: legacy) else { return nil }
    return String(data: data, encoding: .utf8)
  }

  var settings: CoreSettings? { panel?.settings }

  /// Sends an action to the core, such as `send("setMode", ["mode": "footprint"])`.
  func send(_ type: String, _ fields: [String: Any] = [:]) {
    handle(core.dispatch(type, fields))
  }

  func start() {
    guard loop == nil else { return }
    loop = Task { [weak self] in
      while !Task.isCancelled, let self {
        await self.refreshOnce()
        await self.idle()
      }
    }
  }

  func refreshNow() { wake() }

  private func handle(_ effects: Effects) {
    if effects.contains(.saveSettings) { defaults.set(core.settingsJSON, forKey: "settings") }
    if effects.contains(.scene) { scene = core.scene() }
    if effects.contains(.panel) { panel = core.panel() }
    if effects.contains(.refreshNow) {
      wake()
    } else if effects.contains(.reschedule) {
      sleepTask?.cancel()
    }
  }

  private func wake() {
    wakeRequested = true
    sleepTask?.cancel()
  }

  private func refreshOnce() async {
    wakeRequested = false
    let split = core.wantsSplit
    let demo = demo
    do {
      let snapshot = try await Task.detached(priority: .userInitiated) {
        try Snapshot.collect(split: split, demo: demo)
      }.value
      handle(core.apply(snapshot))
    } catch {
      send("setError", ["message": String(describing: error)])
    }
  }

  private func idle() async {
    while !Task.isCancelled {
      if wakeRequested { return }
      let paused = settings?.paused ?? false
      let duration: Duration = paused ? .seconds(31_536_000) : .seconds(settings?.interval ?? 5)
      let task = Task { (try? await Task.sleep(for: duration)) != nil }
      sleepTask = task
      let elapsed = await task.value
      sleepTask = nil
      if elapsed && !(settings?.paused ?? false) { return }
    }
  }
}
