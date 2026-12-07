import AppKit
import MemmapKit
import SwiftUI

struct ToolbarView: View {
  let model: AppModel

  var body: some View {
    if let panel = model.panel {
      content(panel)
    }
  }

  private func content(_ panel: Panel) -> some View {
    let settings = panel.settings
    return ToolbarFlow(spacing: 14, rowSpacing: 6) {
      Picker("Mode", selection: binding(settings.mode) { model.send("setMode", ["mode": $0]) }) {
        ForEach(panel.modes, id: \.mode) { option in
          Text(option.label).tag(option.mode).help(option.help ?? "")
        }
      }
      .pickerStyle(.segmented)
      .labelsHidden()
      .fixedSize()

      Toggle(
        "Include compressed",
        isOn: binding(panel.compressedToggle.checked) { model.send("setIncludeCompressed", ["value": $0]) }
      )
      .toggleStyle(.checkbox)
      .disabled(!panel.compressedToggle.enabled)
      .help(panel.compressedToggle.help ?? "")
      .fixedSize()

      HStack(spacing: 6) {
        Text("Group by")
        Picker("Group by", selection: binding(settings.grouping) { model.send("setGrouping", ["grouping": $0]) }) {
          ForEach(panel.groupings, id: \.grouping) { option in
            Text(option.label).tag(option.grouping).help(option.help ?? "")
          }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
      }
      .fixedSize()

      HStack(spacing: 4) {
        let interval = binding(settings.interval) { model.send("setInterval", ["value": $0]) }
        Text("Refresh every")
        IntervalField(value: interval)
          .frame(width: 56)
        Stepper("Interval", value: interval, in: panel.intervalMin...panel.intervalMax, step: 0.5)
          .labelsHidden()
        Text("s")
      }
      .fixedSize()

      Button(settings.paused ? "Resume" : "Pause") { model.send("setPaused", ["value": !settings.paused]) }
        .fixedSize()

      Text(panel.status.text)
        .foregroundStyle(panel.status.isError ? AnyShapeStyle(.red) : AnyShapeStyle(.secondary))
        .lineLimit(1)
        .truncationMode(.middle)
        .monospacedDigit()
    }
    .padding(.horizontal, 12)
    .padding(.vertical, 7)
  }

  private func binding<T>(_ value: T, _ set: @escaping (T) -> Void) -> Binding<T> {
    Binding(get: { value }, set: set)
  }
}

private struct IntervalField: NSViewRepresentable {
  @Binding var value: Double

  func makeNSView(context: Context) -> NSTextField {
    let field = NSTextField(string: formatRefreshInterval(value))
    field.alignment = .right
    field.bezelStyle = .roundedBezel
    field.delegate = context.coordinator
    field.toolTip = "Seconds between refreshes, 0.5 to 3600"
    context.coordinator.shown = value
    return field
  }

  func updateNSView(_ field: NSTextField, context: Context) {
    let coordinator = context.coordinator
    coordinator.value = $value
    guard coordinator.shown != value else { return }
    coordinator.shown = value
    field.stringValue = formatRefreshInterval(value)
    field.currentEditor()?.string = field.stringValue
  }

  func sizeThatFits(_ proposal: ProposedViewSize, nsView field: NSTextField, context: Context) -> CGSize? {
    CGSize(width: proposal.width ?? 56, height: field.intrinsicContentSize.height)
  }

  func makeCoordinator() -> Coordinator { Coordinator(value: $value) }

  @MainActor final class Coordinator: NSObject, NSTextFieldDelegate {
    var value: Binding<Double>
    var shown: Double?

    init(value: Binding<Double>) { self.value = value }

    func controlTextDidChange(_ notification: Notification) {
      guard let field = notification.object as? NSTextField, let parsed = parseRefreshInterval(field.stringValue) else { return }
      shown = parsed
      value.wrappedValue = parsed
    }

    func controlTextDidEndEditing(_ notification: Notification) {
      guard let field = notification.object as? NSTextField else { return }
      if let parsed = parseRefreshInterval(field.stringValue) {
        shown = parsed
        value.wrappedValue = parsed
      }
      field.stringValue = formatRefreshInterval(value.wrappedValue)
    }
  }
}

// Wraps like the web toolbar's flex-wrap; the last item (status) sits at the right edge of its row.
private struct ToolbarFlow: Layout {
  var spacing: CGFloat
  var rowSpacing: CGFloat

  private struct Row {
    var items: [(index: Int, size: CGSize)] = []
    var width: CGFloat = 0
    var height: CGFloat = 0
  }

  private func rows(_ subviews: Subviews, width: CGFloat) -> [Row] {
    var rows = [Row()]
    for (index, subview) in subviews.enumerated() {
      var size = subview.sizeThatFits(.unspecified)
      if size.width > width { size = subview.sizeThatFits(ProposedViewSize(width: width, height: nil)) }
      let needed = rows[rows.count - 1].items.isEmpty ? size.width : rows[rows.count - 1].width + spacing + size.width
      if needed > width, !rows[rows.count - 1].items.isEmpty { rows.append(Row()) }
      var row = rows.removeLast()
      row.width = row.items.isEmpty ? size.width : row.width + spacing + size.width
      row.height = max(row.height, size.height)
      row.items.append((index, size))
      rows.append(row)
    }
    return rows
  }

  func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
    let width = proposal.width ?? .infinity
    let rows = rows(subviews, width: width)
    let height = rows.reduce(0) { $0 + $1.height } + rowSpacing * CGFloat(max(0, rows.count - 1))
    return CGSize(width: proposal.width ?? rows.map(\.width).max() ?? 0, height: height)
  }

  func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
    var y = bounds.minY
    for row in rows(subviews, width: bounds.width) {
      var x = bounds.minX
      for (index, size) in row.items {
        if index == subviews.count - 1 { x = max(x, bounds.maxX - size.width) }
        subviews[index].place(
          at: CGPoint(x: x, y: y + row.height / 2), anchor: .leading,
          proposal: ProposedViewSize(width: size.width, height: size.height))
        x += size.width + spacing
      }
      y += row.height + rowSpacing
    }
  }
}
