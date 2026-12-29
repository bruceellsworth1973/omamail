import QtQuick

QtObject {
  property bool keyboard: false
  property bool known: false
  property real pointerX: 0
  property real pointerY: 0

  function keyboardMoved() { keyboard = true }

  function pointerAt(position) {
    if (known && position.x === pointerX && position.y === pointerY) return
    var moved = known
    pointerX = position.x
    pointerY = position.y
    known = true
    if (moved) keyboard = false
  }
}
