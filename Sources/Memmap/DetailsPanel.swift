import AppKit
import MemmapKit
import SwiftUI

struct DetailsPanel: View {
  let model: AppModel

  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 8) {
        if let details = model.panel?.details {
          content(details)
        } else {
          Text(model.panel?.hint ?? "").foregroundStyle(.secondary)
        }
      }
      .frame(maxWidth: .infinity, alignment: .leading)
      .padding(.horizontal, 12)
      .padding(.vertical, 10)
    }
    .frame(width: 250)
    .background(.background)
  }

  @ViewBuilder private func content(_ details: Details) -> some View {
    Text(details.name)
      .font(.headline)
      .textSelection(.enabled)
      .fixedSize(horizontal: false, vertical: true)

    if let p = details.process {
      HStack(spacing: 0) {
        Text("PID \(String(p.pid))")
        if let ppid = p.ppid {
          Text(" · parent ")
          if p.parentSelectable {
            Button(String(ppid)) { model.send("selectPid", ["pid": Int(ppid)]) }
              .buttonStyle(.link)
              .help("Select the parent process")
          } else {
            Text(String(ppid))
          }
        }
        Text(" · \(p.ownerText)")
      }
      .foregroundStyle(.secondary)

      if !p.args.isEmpty {
        ScrollView {
          Text(p.args)
            .font(.system(size: 11, design: .monospaced))
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(6)
        }
        .frame(maxHeight: 180)
        .fixedSize(horizontal: false, vertical: true)
        .background(Color(nsColor: .textBackgroundColor))
        .clipShape(RoundedRectangle(cornerRadius: 4))
        .overlay(RoundedRectangle(cornerRadius: 4).stroke(Color(nsColor: .separatorColor)))
      }
    }

    Grid(alignment: .leading, horizontalSpacing: 8, verticalSpacing: 3) {
      ForEach(Array(details.rows.enumerated()), id: \.offset) { _, row in
        GridRow {
          Text(row.label)
          Text(row.value)
            .foregroundStyle(row.tone == "up" ? .red : row.tone == "down" ? .green : .primary)
            .gridColumnAlignment(.trailing)
            .frame(maxWidth: .infinity, alignment: .trailing)
        }
      }
    }
    .monospacedDigit()

    Label(details.footer, systemImage: details.pinned ? "pin.fill" : "cursorarrow.click")
      .font(.callout)
      .foregroundStyle(.secondary)
      .padding(.top, 4)
  }
}
