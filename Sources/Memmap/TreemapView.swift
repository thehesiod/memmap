import AppKit
import MemmapKit
import SwiftUI

private let boxText = Color(white: 0.067)
private let hatchColor = Color.black.opacity(0.28)

/// Draws the boxes the core laid out and sends it the pointer.
struct TreemapView: View {
  let model: AppModel

  var body: some View {
    GeometryReader { geo in
      let scene = model.scene
      let hoverKey = model.panel?.hoverKey
      let pinnedKey = model.panel?.pinnedKey
      Canvas { context, _ in
        if let scene { draw(scene, in: &context, hoverKey: hoverKey, pinnedKey: pinnedKey) }
      }
      .contentShape(Rectangle())
      .onContinuousHover { phase in
        switch phase {
        case .active(let point): model.send("hover", ["x": Double(point.x), "y": Double(point.y)])
        case .ended: model.send("hoverEnd")
        }
      }
      .gesture(
        SpatialTapGesture().onEnded { value in
          model.send(
            "click",
            ["x": Double(value.location.x), "y": Double(value.location.y), "count": NSApp.currentEvent?.clickCount ?? 1])
        }
      )
      .onAppear { setViewport(geo.size) }
      .onChange(of: geo.size) { _, size in setViewport(size) }
    }
  }

  private func setViewport(_ size: CGSize) {
    model.send("setViewport", ["width": Double(size.width), "height": Double(size.height)])
  }

  private func draw(_ scene: CoreScene, in context: inout GraphicsContext, hoverKey: String?, pinnedKey: String?) {
    var hatchClip = Path()
    var hatchLines = Path()
    for box in scene.boxes {
      let r = box.rect.cgRect
      let fill = Color(red: box.fill[0], green: box.fill[1], blue: box.fill[2])
      context.fill(Path(roundedRect: r, cornerRadius: 2), with: .color(fill))
      context.stroke(
        Path(roundedRect: r.insetBy(dx: 0.5, dy: 0.5), cornerRadius: 2),
        with: .color(.black.opacity(box.strokeAlpha)), lineWidth: 1)

      if box.compressedFraction > 0 {
        let h = r.height * box.compressedFraction
        let band = CGRect(x: r.minX, y: r.maxY - h, width: r.width, height: h)
        hatchClip.addRect(band)
        addHatch(to: &hatchLines, covering: band)
      }

      if box.uninspected {
        context.stroke(
          Path(r.insetBy(dx: 3.5, dy: 3.5)), with: .color(.black.opacity(0.5)),
          style: StrokeStyle(lineWidth: 1, dash: [3, 2]))
      }

      if let title = box.title {
        var label = context
        label.clip(to: Path(r.insetBy(dx: 1, dy: 1)))
        label.draw(
          Text(title).font(.system(size: 11, weight: .semibold)).foregroundStyle(boxText),
          at: CGPoint(x: r.minX + 3, y: r.minY + 1), anchor: .topLeading)
        if let subtitle = box.subtitle {
          label.draw(
            Text(subtitle).font(.system(size: 11)).foregroundStyle(boxText),
            at: CGPoint(x: r.minX + 3, y: r.minY + 14), anchor: .topLeading)
        }
      }
    }
    if !hatchLines.isEmpty {
      var hatch = context
      hatch.clip(to: hatchClip)
      hatch.stroke(hatchLines, with: .color(hatchColor), lineWidth: 3)
    }

    for box in scene.boxes {
      let r = box.rect.cgRect
      if box.key == pinnedKey {
        context.stroke(Path(r.insetBy(dx: 1.5, dy: 1.5)), with: .color(.accentColor), lineWidth: 3)
        context.stroke(Path(r.insetBy(dx: 4, dy: 4)), with: .color(Color(nsColor: .windowBackgroundColor)), lineWidth: 2)
      } else if box.key == hoverKey {
        context.stroke(Path(r.insetBy(dx: 1, dy: 1)), with: .color(.accentColor), lineWidth: 2)
      }
    }
  }

  private func addHatch(to path: inout Path, covering band: CGRect) {
    let step = 7 * 2.0.squareRoot()
    var c = ((band.minY - band.maxX).rounded(.down) - step) / step
    c = c.rounded(.down) * step
    let end = band.maxY - band.minX + step
    while c <= end {
      path.move(to: CGPoint(x: band.minY - c - step, y: band.minY - step))
      path.addLine(to: CGPoint(x: band.maxY - c + step, y: band.maxY + step))
      c += step
    }
  }
}
