import QtQuick

HoverHandler {
  id: handler

  property HoverGate gate: null
  readonly property bool shown: hovered && !(gate && gate.keyboard)

  onPointChanged: if (gate && hovered) gate.pointerAt(point.scenePosition)
}
