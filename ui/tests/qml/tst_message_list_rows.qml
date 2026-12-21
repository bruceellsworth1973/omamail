import QtQuick 2.15
import QtTest 1.3
import qs.Commons
import qs.Commons as Commons
import "../../components" as Mail

Item {
  width: 600
  height: 400

  QtObject {
    id: fakeService
    property var messages: []
    property bool hasMore: false
    property bool listLoading: false
    property bool listLoaded: true
    property string searchQuery: ""
    property string selectedId: ""
    property bool canArchive: true
    property string contentDirection: "auto"
    property var agentJobs: ({})
    property var agentAttentionByMessage: ({})
    function loadMore() {}
  }

  Mail.MessageList {
    id: list
    x: 220
    width: 380
    height: 400
    service: fakeService
    textColor: Commons.Color.foreground
    accentColor: Commons.Color.accent
    dimColor: Commons.Color.foreground
    urgentColor: Commons.Color.accent
    panelFontFamily: "monospace"
  }

  SignalSpy { id: started; target: list; signalName: "rowDragStarted" }
  SignalSpy { id: ended; target: list; signalName: "rowDragEnded" }

  TestCase {
    name: "MessageListRows"
    when: windowShown

    function row(id, subject) {
      return ({ id: id, threadId: "", from: { email: "x@example.com", display: "X" }, subject: subject || ("Message " + id),
        snippet: "", time: "", date: "", unread: false, starred: false, inInbox: true, labelIds: ["INBOX"] })
    }

    function rows(count) {
      var out = []
      for (var i = 1; i <= count; i++) out.push(row("m" + i))
      return out
    }

    function shownRows() {
      var found = []
      var kids = list.contentItem.children
      for (var i = 0; i < kids.length; i++)
        if (kids[i].rowId !== undefined && kids[i].visible !== false) found.push(kids[i])
      return found
    }

    function rowItem(id) {
      var at = list.shownRowIds.indexOf(id)
      return at < 0 ? null : list.itemAtIndex(at)
    }

    function visibleInView(item) {
      var top = item.y - list.contentY
      return top >= 0 && top + item.height <= list.height
    }

    function init() {
      fakeService.messages = []
      fakeService.selectedId = ""
      list.cursorId = ""
      list.positionViewAtBeginning()
      started.clear()
      ended.clear()
      wait(20)
    }

    function test_only_the_visible_area_and_its_cache_have_rows() {
      fakeService.messages = rows(2000)
      waitForRendering(list)
      compare(list.count, 2000)
      var built = shownRows().length
      verify(built > 0, "the visible rows exist")
      verify(built < 400, "rows exist only near the view, not for all 2000 messages: " + built)
      verify(rowItem("m1") !== null)
      compare(rowItem("m1").summary.id, "m1")
      compare(list.itemAtIndex(1999), null)
    }

    function test_a_changed_list_moves_rows_and_keeps_their_delegates() {
      fakeService.messages = rows(5)
      waitForRendering(list)
      var third = rowItem("m3")
      verify(third)
      var next = [row("m3", "Updated"), row("m1"), row("m2"), row("m5"), row("m6")]
      fakeService.messages = next
      waitForRendering(list)
      compare(list.shownRowIds, ["m3", "m1", "m2", "m5", "m6"])
      compare(list.count, 5)
      compare(rowItem("m3"), third, "a moved row keeps its delegate")
      compare(third.summary.subject, "Updated", "and reads its summary again by id")
      compare(rowItem("m4"), null)
      compare(rowItem("m6").summary.id, "m6")
      fakeService.messages = []
      compare(list.count, 0)
      compare(list.shownRowIds, [])
    }

    function test_revealing_a_row_scrolls_only_when_it_is_out_of_view() {
      fakeService.messages = rows(200)
      waitForRendering(list)
      list.revealRow("m3")
      compare(list.contentY, list.originY - list.topMargin, "a visible row leaves the list alone")
      list.revealRow("m120")
      waitForRendering(list)
      var target = rowItem("m120")
      verify(target)
      verify(visibleInView(target), "the revealed row is in view")
      var settled = list.contentY
      list.revealRow("m120")
      compare(list.contentY, settled)
      list.revealRow("unknown")
      compare(list.contentY, settled)
    }

    function test_dragging_a_row_sideways_reports_the_row() {
      fakeService.messages = rows(3)
      waitForRendering(list)
      var target = rowItem("m2")
      verify(target)
      var y = target.mapToItem(list, 0, target.height / 2).y
      mousePress(list, 100, y)
      mouseMove(list, 90, y, 20)
      mouseMove(list, 60, y, 20)
      mouseMove(list, 20, y + 5, 20)
      mouseRelease(list, 20, y + 5)
      compare(started.count, 1)
      compare(started.signalArguments[0][0], "m2")
      compare(ended.count, 1)
    }
  }
}
