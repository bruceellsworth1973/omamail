import QtQuick
import QtQuick.Controls
import QtTest
import "../../components" as Omamail

Rectangle {
  width: 300
  height: 300
  color: Qt.rgba(0, 0, 0, 1)

  ListView {
    id: messages
    anchors.fill: parent
    model: 40
    ScrollBar.vertical: Omamail.OverlayScrollBar { id: bar }
    delegate: Item {
      required property int index
      property bool pointed: rowHover.hovered
      property int presses: 0
      width: 300
      height: 30
      Rectangle { x: 6; width: 288; height: 30; color: Qt.rgba(0.925, 0.925, 0.925, 1) }
      HoverHandler { id: rowHover }
      MouseArea { anchors.fill: parent; onClicked: parent.presses++ }
    }
  }

  TestCase {
    name: "OverlayScrollBar"
    when: windowShown

    function init() {
      messages.contentY = 0
      messages.itemAtIndex(0).presses = 0
      mouseMove(messages, 60, 50)
      mouseMove(messages, 60, 45)
      tryCompare(bar.background, "across", 4, 2500)
      tryCompare(bar, "opacity", 1)
    }

    function test_it_doubles_under_the_pointer_and_narrows_after() {
      mouseMove(messages, 290, 40)
      tryCompare(bar.background, "across", 8, 1000)
      mouseMove(messages, 60, 45)
      tryCompare(bar.background, "across", 4, 2500)
    }

    function test_rows_keep_their_hover_and_clicks() {
      compare(messages.itemAtIndex(1).pointed, true)
      messages.itemAtIndex(1).presses = 0
      mouseClick(messages, 60, 45)
      compare(messages.itemAtIndex(1).presses, 1)
    }

    function test_dragging_the_thumb_scrolls() {
      mousePress(messages, 294, 10)
      mouseMove(messages, 294, 60)
      mouseMove(messages, 294, 85)
      mouseRelease(messages, 294, 85)
      compare(messages.contentY, 300)
      compare(messages.itemAtIndex(10).presses, 0)
    }

    function test_a_press_on_the_track_moves_a_page() {
      mouseClick(messages, 294, 280)
      compare(messages.contentY, 300)
    }

    function test_it_shows_for_a_second_after_a_scroll() {
      mouseMove(messages, -20, -20)
      tryCompare(bar, "opacity", 0, 2500)
      messages.contentY = 90
      tryCompare(bar, "opacity", 1, 500)
      tryCompare(bar, "opacity", 0, 2500)
    }

    function test_it_is_one_shade_over_the_page_and_beside_it() {
      mouseMove(messages, 290, 40)
      tryCompare(bar.background, "across", 8, 1000)
      var drawn = grabImage(messages)
      var over = drawn.pixel(291, 40)
      verify(Qt.colorEqual(over, drawn.pixel(296, 40)))
      verify(over.r < 0.8, "the thumb stands out on the light page")
    }
  }
}
