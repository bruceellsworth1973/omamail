pragma Singleton
import QtQuick

QtObject {
  property color foreground: Qt.rgba(1, 1, 1, 1)
  readonly property color accent: Qt.rgba(1, 0.5, 0, 1)
  readonly property color background: Qt.rgba(0, 0, 0, 1)
}
