import QtQuick 2.15
import QtTest 1.3
import qs.Commons
import qs.Commons as Commons
import "../../components" as Mail

Item {
  width: 400
  height: 300

  QtObject {
    id: fakeService
    property var messages: []
    property bool hasMore: true
    property bool listLoading: false
    property bool listLoaded: true
    property string searchQuery: ""
    property string selectedId: ""
    property bool canArchive: true
    property string contentDirection: "auto"
    property var agentJobs: ({})
    property var agentAttentionByMessage: ({})
    property int loads: 0
    function loadMore() { loads++; listLoading = true }
  }

  Mail.MessageList {
    id: list
    anchors.fill: parent
    service: fakeService
    textColor: Commons.Color.foreground
    accentColor: Commons.Color.accent
    dimColor: Commons.Color.foreground
    urgentColor: Commons.Color.accent
    panelFontFamily: "monospace"
  }

  TestCase {
    name: "LoadMore"
    when: windowShown

    function row(id) {
      return ({ id: id, threadId: "", from: { email: "x@example.com", display: "X" }, subject: "Message " + id,
        snippet: "", time: "", date: "", unread: false, starred: false, inInbox: true, labelIds: ["INBOX"] })
    }

    function rows(first, last) {
      var out = []
      for (var i = first; i <= last; i++) out.push(row(i + ":INBOX"))
      return out
    }

    function toFoot() {
      list.contentY = list.originY + list.contentHeight + list.bottomMargin - list.height
      waitForRendering(list)
    }

    function init() {
      fakeService.hasMore = false
      fakeService.listLoading = false
      fakeService.messages = rows(1, 12)
      list.positionViewAtBeginning()
      wait(30)
      fakeService.hasMore = true
      fakeService.loads = 0
      wait(30)
    }

    function test_the_foot_asks_for_the_next_page_once() {
      verify(list.contentHeight > list.height, "the list is longer than the view")
      verify(!list.atYEnd)
      compare(fakeService.loads, 0)
      toFoot()
      tryCompare(fakeService, "loads", 1, 1000, "reaching the foot asks for the page")
      list.contentY = list.contentY - 1
      toFoot()
      wait(20)
      compare(fakeService.loads, 1)
      fakeService.listLoading = false
      fakeService.messages = rows(1, 24)
      wait(20)
      verify(!list.atYEnd, "the foot moved away")
      toFoot()
      tryCompare(fakeService, "loads", 2, 1000)
    }

    function test_a_short_page_is_followed_until_the_foot_is_out_of_view() {
      fakeService.hasMore = false
      fakeService.messages = []
      fakeService.listLoading = true
      fakeService.hasMore = true
      fakeService.messages = rows(1, 2)
      wait(30)
      verify(list.contentHeight <= list.height, "shorter than the view")
      fakeService.listLoading = false
      tryCompare(fakeService, "loads", 1, 1000, "the page that settled short is followed")
      compare(fakeService.listLoading, true)
      fakeService.messages = rows(1, 3)
      wait(30)
      fakeService.listLoading = false
      tryCompare(fakeService, "loads", 2, 1000)
      fakeService.hasMore = false
      fakeService.listLoading = false
      wait(30)
      compare(fakeService.loads, 2, "no more, no ask")
    }

    function test_no_more_means_no_ask() {
      fakeService.hasMore = false
      toFoot()
      wait(20)
      compare(fakeService.loads, 0)
      compare(list.loadMoreIfAtFoot(), false)
    }

    function test_a_failed_page_waits_for_manual_retry() {
      toFoot()
      tryCompare(fakeService, "loads", 1, 1000)
      fakeService.listLoading = false
      wait(60)
      compare(fakeService.loads, 1)
      var button = findByName(list, "load-more")
      verify(button !== null)
      button.clicked()
      compare(fakeService.loads, 2, "the explicit retry remains available")
    }

    function test_the_button_is_there_for_a_page_that_did_not_come() {
      var button = findByName(list, "load-more")
      verify(button !== null)
      compare(button.visible, true)
      button.clicked()
      compare(fakeService.loads, 1)
    }

    function findByName(item, name) {
      if (item.objectName === name) return item
      var kids = item.children || []
      for (var i = 0; i < kids.length; i++) {
        var found = findByName(kids[i], name)
        if (found) return found
      }
      if (item.contentItem && item.contentItem !== item && kids.indexOf(item.contentItem) < 0)
        return findByName(item.contentItem, name)
      return null
    }
  }
}
