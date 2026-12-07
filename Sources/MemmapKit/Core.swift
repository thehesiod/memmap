import CMemmapCore
import CoreGraphics
import Foundation

// Swift access to the shared Rust core. The JSON shapes match core/src/app.rs.

public let coreAbiVersion: UInt32 = 1

public struct CoreRect: Decodable, Sendable, Equatable {
  public let x, y, w, h: Double
  public var cgRect: CGRect { CGRect(x: x, y: y, width: max(0, w), height: max(0, h)) }
}

public struct SceneBox: Decodable, Sendable, Equatable {
  public let key: String
  public let rect: CoreRect
  public let depth: Int
  public let isGroup: Bool
  /// Red, green and blue from 0 to 1.
  public let fill: [Double]
  public let strokeAlpha: Double
  public let title: String?
  public let subtitle: String?
  public let compressedFraction: Double
  public let uninspected: Bool
}

public struct CoreScene: Decodable, Sendable, Equatable {
  public let width: Double
  public let height: Double
  public let boxes: [SceneBox]
}

public struct CoreSettings: Decodable, Sendable, Equatable {
  public let mode: String
  public let includeCompressed: Bool
  public let grouping: String
  public let interval: Double
  public let paused: Bool
}

public struct ModeOption: Decodable, Sendable, Equatable {
  public let mode: String
  public let label: String
  public let help: String?
}

public struct GroupingOption: Decodable, Sendable, Equatable {
  public let grouping: String
  public let label: String
  public let help: String?
}

public struct ToggleState: Decodable, Sendable, Equatable {
  public let checked: Bool
  public let enabled: Bool
  public let help: String?
}

public struct StatusLine: Decodable, Sendable, Equatable {
  public let text: String
  public let isError: Bool
}

public struct Crumb: Decodable, Sendable, Equatable {
  public let title: String
}

public struct DetailRow: Decodable, Sendable, Equatable {
  public let label: String
  public let value: String
  /// "normal", "up" (memory grew) or "down".
  public let tone: String
}

public struct ProcessHeader: Decodable, Sendable, Equatable {
  public let pid: Int32
  public let ppid: Int32?
  public let parentSelectable: Bool
  public let ownerText: String
  public let args: String
}

public struct Details: Decodable, Sendable, Equatable {
  public let key: String
  public let name: String
  public let process: ProcessHeader?
  public let rows: [DetailRow]
  public let pinned: Bool
  public let footer: String
}

public struct Panel: Decodable, Sendable, Equatable {
  public let settings: CoreSettings
  public let platform: String
  public let modes: [ModeOption]
  public let groupings: [GroupingOption]
  public let compressedToggle: ToggleState
  public let intervalMin: Double
  public let intervalMax: Double
  public let status: StatusLine
  public let hasTree: Bool
  public let breadcrumbs: [Crumb]
  public let hoverKey: String?
  public let pinnedKey: String?
  public let details: Details?
  public let hint: String
}

/// What changed after an action (core/src/app.rs, mod effects).
public struct Effects: OptionSet, Sendable {
  public let rawValue: UInt32
  public init(rawValue: UInt32) { self.rawValue = rawValue }
  public static let scene = Effects(rawValue: 1)
  public static let panel = Effects(rawValue: 2)
  public static let saveSettings = Effects(rawValue: 4)
  public static let refreshNow = Effects(rawValue: 8)
  public static let reschedule = Effects(rawValue: 16)
}

public struct CoreError: Error, CustomStringConvertible, Sendable {
  public let description: String
}

private func takeString(_ pointer: UnsafeMutablePointer<CChar>?) -> String? {
  guard let pointer else { return nil }
  defer { mm_string_free(pointer) }
  return String(cString: pointer)
}

private func lastError() -> String {
  takeString(mm_last_error()) ?? "unknown error"
}

/// A collected snapshot. It frees itself unless handed to `CoreApp.apply`.
public final class Snapshot: @unchecked Sendable {
  fileprivate var pointer: OpaquePointer?

  fileprivate init(_ pointer: OpaquePointer) { self.pointer = pointer }

  deinit { if let pointer { mm_snapshot_free(pointer) } }

  /// Reads every process. Blocks for up to a few seconds: call it off the main actor.
  public static func collect(split: Bool, demo: Bool) throws -> Snapshot {
    guard let pointer = mm_collect(split, demo) else { throw CoreError(description: lastError()) }
    return Snapshot(pointer)
  }

  /// The raw snapshot as JSON, for debugging.
  public var json: String? { pointer.flatMap { takeString(mm_snapshot_json($0)) } }
}

/// The shared view state: settings, tree, layout, navigation, toolbar and details text.
public final class CoreApp {
  private let pointer: OpaquePointer

  public init(settingsJSON: String?) {
    precondition(mm_abi_version() == coreAbiVersion, "libmemmap_core has interface \(mm_abi_version()), the app needs \(coreAbiVersion)")
    pointer = mm_app_new(settingsJSON)!
  }

  deinit { mm_app_free(pointer) }

  public var wantsSplit: Bool { mm_app_wants_split(pointer) }

  public var settingsJSON: String { takeString(mm_app_settings_json(pointer)) ?? "{}" }

  public func apply(_ snapshot: Snapshot) -> Effects {
    guard let raw = snapshot.pointer else { return [] }
    snapshot.pointer = nil
    return Effects(rawValue: mm_app_apply_snapshot(pointer, raw))
  }

  /// Applies an action such as `dispatch("setMode", ["mode": "footprint"])`.
  @discardableResult
  public func dispatch(_ type: String, _ fields: [String: Any] = [:]) -> Effects {
    var action = fields
    action["type"] = type
    guard let data = try? JSONSerialization.data(withJSONObject: action),
      let json = String(data: data, encoding: .utf8)
    else { return [] }
    return Effects(rawValue: mm_app_dispatch(pointer, json))
  }

  public func scene() -> CoreScene? { decode(mm_app_scene_json(pointer)) }

  public func panel() -> Panel? { decode(mm_app_panel_json(pointer)) }

  private func decode<T: Decodable>(_ pointer: UnsafeMutablePointer<CChar>?) -> T? {
    guard let text = takeString(pointer) else { return nil }
    return try? JSONDecoder().decode(T.self, from: Data(text.utf8))
  }
}
