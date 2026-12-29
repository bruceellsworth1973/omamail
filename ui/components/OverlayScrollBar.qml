import QtQuick
import QtQuick.Templates as T
import Quickshell
import qs.Commons as Commons
import qs.Commons

T.ScrollBar {
  id: bar

  readonly property bool sideways: bar.orientation === Qt.Horizontal
  readonly property real track: bar.sideways ? bar.availableWidth : bar.availableHeight
  readonly property real pointerSize: Number(Quickshell.env("XCURSOR_SIZE")) || 24
  readonly property real thumbSize: Math.max(bar.size,
    bar.track > 0 ? Math.min(1, bar.pointerSize / bar.track) : 0)
  readonly property real travel: 1 - bar.thumbSize
  readonly property real spread: 1 - bar.size
  readonly property real thumbAt: bar.spread > 1e-6 ? bar.position * bar.travel / bar.spread : 0
  readonly property bool overflowing: bar.size < 1
  readonly property bool wide: bar.overflowing && (lane.dragging || zoneHeld)
  readonly property bool pointed: panel.hovered || zone.hovered
  readonly property bool awake: bar.overflowing && (lane.dragging || pointed || scrolling)
  property bool scrolling: false
  property bool zoneHeld: false

  function stir() {
    bar.scrolling = true
    rest.restart()
  }

  function moveTo(position) {
    bar.position = Math.max(0, Math.min(bar.spread, position))
  }

  function settle() {
    if (bar.pointed || lane.dragging) return
    bar.scrolling = false
    bar.zoneHeld = false
    narrowing.stop()
  }

  interactive: false
  policy: T.ScrollBar.AsNeeded
  implicitWidth: bar.sideways ? 0 : Style.space(14)
  implicitHeight: bar.sideways ? Style.space(14) : 0
  padding: 0
  visible: bar.overflowing
  opacity: 0
  onPointedChanged: bar.settle()
  onPositionChanged: bar.stir()
  onActiveChanged: if (bar.active) bar.stir()

  Timer { id: rest; interval: 1000; onTriggered: bar.scrolling = false }
  Timer { id: narrowing; interval: 1000; onTriggered: bar.zoneHeld = false }

  HoverHandler {
    id: panel
    parent: bar.parent
  }

  HoverHandler {
    id: zone
    onHoveredChanged: {
      if (zone.hovered) {
        narrowing.stop()
        bar.zoneHeld = true
      } else if (bar.zoneHeld) {
        narrowing.restart()
      }
    }
  }

  states: State {
    name: "shown"
    when: bar.awake
    PropertyChanges { bar.opacity: 1 }
  }
  transitions: Transition {
    NumberAnimation { property: "opacity"; duration: 110 }
  }

  contentItem: Item {}
  background: MouseArea {
    id: lane

    readonly property real narrowAcross: Style.space(4)
    readonly property real wideAcross: 2 * lane.narrowAcross
    readonly property real farSide: Style.space(2)
    readonly property bool dark: Commons.Color.background.hslLightness < 0.5
    readonly property color ink: lane.dark ? Qt.rgba(1, 1, 1, 1) : Qt.rgba(0, 0, 0, 1)
    readonly property real widened: (lane.across - lane.narrowAcross) / (lane.wideAcross - lane.narrowAcross)
    function solid(strength) {
      return Qt.tint(Qt.alpha(Commons.Color.background, 1), Qt.alpha(lane.ink, strength))
    }

    property real across: bar.wide ? lane.wideAcross : lane.narrowAcross
    property bool dragging: false
    property real pressedAt: 0
    property real pressedPosition: 0

    function along(mouse) {
      return (bar.sideways ? mouse.x : mouse.y) / Math.max(1, bar.track)
    }

    z: 1
    enabled: bar.awake
    preventStealing: true
    cursorShape: Qt.ArrowCursor
    onPressed: function(mouse) {
      var at = lane.along(mouse)
      if (at < bar.thumbAt) {
        bar.moveTo(bar.position - bar.size)
      } else if (at > bar.thumbAt + bar.thumbSize) {
        bar.moveTo(bar.position + bar.size)
      } else {
        lane.pressedAt = at
        lane.pressedPosition = bar.position
        lane.dragging = true
      }
    }
    onPositionChanged: function(mouse) {
      if (!lane.dragging || bar.travel <= 1e-6) return
      bar.moveTo(lane.pressedPosition + (lane.along(mouse) - lane.pressedAt) * bar.spread / bar.travel)
    }
    onReleased: {
      lane.dragging = false
      bar.settle()
    }
    onCanceled: {
      lane.dragging = false
      bar.settle()
    }

    Behavior on across { NumberAnimation { duration: 140 } }

    Rectangle {
      objectName: "scrollbar-track"
      x: bar.sideways ? 0 : lane.width - lane.farSide - lane.across
      y: bar.sideways ? lane.height - lane.farSide - lane.across : 0
      width: bar.sideways ? bar.track : lane.across
      height: bar.sideways ? lane.across : bar.track
      radius: lane.across / 2
      color: Qt.alpha(lane.solid(0.10), lane.widened)
    }

    Rectangle {
      objectName: "scrollbar-thumb"
      x: bar.sideways ? bar.thumbAt * bar.track : lane.width - lane.farSide - lane.across
      y: bar.sideways ? lane.height - lane.farSide - lane.across : bar.thumbAt * bar.track
      width: bar.sideways ? bar.thumbSize * bar.track : lane.across
      height: bar.sideways ? lane.across : bar.thumbSize * bar.track
      radius: lane.across / 2
      color: lane.solid(0.45 + 0.15 * lane.widened + (lane.dark ? 0.10 : 0))
    }
  }
}
