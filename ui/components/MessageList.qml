import QtQuick
import QtQuick.Controls as Controls
import qs.Commons
import qs.Ui
import "../account/Model.js" as Model
import "../account/Unified.js" as Unified
import "../agent/Agent.js" as Agent

ListView {
  id: root

  required property var service
  required property color textColor
  required property color accentColor
  required property color dimColor
  required property color urgentColor
  required property string panelFontFamily
  property string cursorId: ""
  readonly property HoverGate hoverGate: HoverGate {}
  property var checkedIds: []
  property bool ctrlHeld: false
  property bool selectionActive: false
  property var shownRowIds: []
  property int loadStartCount: -1
  readonly property real gutter: Style.space(6)

  readonly property var checkedRowSet: {
    var set = Object.create(null)
    for (var i = 0; i < checkedIds.length; i++) set[checkedIds[i]] = true
    return set
  }

  signal messageActivated(string id)
  signal checkToggled(string id)
  signal checkRangeRequested(string id)
  signal agentRequested(string id, real sceneX, real sceneY)
  signal rowActionRequested(string id, string action)
  signal rowDragStarted(string id, real sceneX, real sceneY)
  signal rowDragMoved(real sceneX, real sceneY)
  signal rowDragEnded()
  signal menuRequested(string id, real sceneX, real sceneY, var ids)

  readonly property var selectionActions: actionsFor(Model.summariesById(
    root.service ? root.service.messages : [], root.checkedIds))
  readonly property var keyActions: root.selectionActive ? selectionActions
    : actionsFor(root.cursorId !== "" ? rowsOf(root.cursorId) : (root.service ? root.service.messages : []))
  readonly property var readerActions: {
    var open = root.service ? String(root.service.selectedId || "") : ""
    if (reaches(open)) return ({ archive: selectionActions.archive, trash: selectionActions.trash, keys: true })
    var target = Model.readerTarget(root.service ? root.service.conversationProjection : null, open, root.cursorId)
    var rows = rowsOf(target)
    var actions = rows.length > 0 ? actionsFor(rows)
      : actionsFor(root.service && root.service.selectedMessage ? [root.service.selectedMessage] : [],
          Model.unlistedView(root.service))
    return ({ archive: actions.archive, trash: actions.trash,
      keys: !root.selectionActive && target === root.cursorId
        && actions.archive === keyActions.archive && actions.trash === keyActions.trash })
  }

  function reaches(id) { return root.selectionActive && root.checkedRowSet[id] === true }
  function reachedIds(id) { return reaches(id) ? root.checkedIds.slice() : [id] }
  function rowsOf(id) { return Model.summariesById(root.service ? root.service.messages : [], [id]) }
  function actionsFor(rows, view) {
    var on = view || root.service
    return ({ archive: Model.keyActionFor("archive", rows, on),
      trash: Model.keyActionFor("trash", rows, on) })
  }

  function revealRow(id) {
    var at = Model.indexById(root.service ? root.service.messages : [], id)
    if (at < 0 || at >= rowModel.count) return
    root.positionViewAtIndex(at, ListView.Contain)
  }

  function syncShownRows() {
    var messages = root.service ? root.service.messages : []
    var wanted = new Array(messages.length)
    var wantedSet = new Set()
    for (var w = 0; w < messages.length; w++) {
      wanted[w] = String(messages[w] && messages[w].id !== undefined ? messages[w].id : "")
      wantedSet.add(wanted[w])
    }
    var shown = root.shownRowIds.slice()
    for (var r = shown.length - 1; r >= 0; r--) {
      if (wantedSet.has(shown[r])) continue
      rowModel.remove(r, 1)
      shown.splice(r, 1)
    }
    var shownSet = new Set(shown)
    for (var i = 0; i < wanted.length; i++) {
      if (i < shown.length && shown[i] === wanted[i]) continue
      var from = shownSet.has(wanted[i]) ? shown.indexOf(wanted[i], i + 1) : -1
      if (from > i) {
        rowModel.move(from, i, 1)
        shown.splice(i, 0, shown.splice(from, 1)[0])
      } else {
        rowModel.insert(i, { rowId: wanted[i] })
        shown.splice(i, 0, wanted[i])
        shownSet.add(wanted[i])
      }
    }
    if (shown.length > wanted.length) {
      rowModel.remove(wanted.length, shown.length - wanted.length)
      shown.length = wanted.length
    }
    root.shownRowIds = shown
  }

  function loadMoreIfAtFoot() {
    if (!root.service) return false
    if (!root.atYEnd || !root.service.hasMore || root.service.listLoading) return false
    root.service.loadMore()
    return true
  }

  function loadMoreSoon() { Qt.callLater(root.loadMoreIfAtFoot) }

  function continueAfterLoad(startCount) {
    Qt.callLater(function() {
      if (!root.service || root.service.messages.length <= startCount) return
      root.loadMoreIfAtFoot()
    })
  }

  clip: true
  spacing: Style.space(2)
  boundsBehavior: Flickable.StopAtBounds
  cacheBuffer: Math.max(0, height * 4)
  topMargin: Style.space(6)
  bottomMargin: Style.space(12)
  Controls.ScrollBar.vertical: OverlayScrollBar {}
  onAtYEndChanged: loadMoreSoon()
  Component.onCompleted: syncShownRows()

  model: ListModel { id: rowModel }

  delegate: MessageRow {
    id: row
    required property string rowId
    readonly property var listedSummary: root.service
      ? root.service.messages[Model.indexById(root.service.messages, rowId)] : undefined
    property var modelData: listedSummary || ({})
    onListedSummaryChanged: if (listedSummary) modelData = listedSummary
    x: root.gutter
    width: Math.max(0, root.width - 2 * root.gutter)
    hoverGate: root.hoverGate

    summary: modelData
    textColor: root.textColor
    accentColor: root.accentColor
    dimColor: root.dimColor
    urgentColor: root.urgentColor
    panelFontFamily: root.panelFontFamily
    agentState: Agent.glyphState(root.service.agentJobs[rowId])
    agentProgress: Agent.progressText(root.service.agentJobs[rowId])
    agentAttention: root.service.agentAttentionByMessage[rowId] === true
    hasCursor: root.cursorId === rowId
    selected: root.service.selectedId === rowId
    checked: root.checkedRowSet[rowId] === true
    selectionActive: root.checkedIds.length > 0
    ctrlHeld: root.ctrlHeld
    canArchive: root.service.canArchive
    readonly property var slotActions: root.reaches(rowId)
      ? root.selectionActions : root.actionsFor([modelData])
    archiveAction: slotActions.archive
    trashAction: slotActions.trash
    namesKeys: root.selectionActive ? root.reaches(rowId) : root.cursorId === rowId
    conversations: Unified.rowIsConversation(modelData)
    contentDirection: root.service.contentDirection
    onActivated: root.messageActivated(rowId)
    onCheckToggled: root.checkToggled(rowId)
    onCheckRangeRequested: root.checkRangeRequested(rowId)
    onAgentRequested: function(sceneX, sceneY) { root.agentRequested(rowId, sceneX, sceneY) }
    onStarToggled: root.rowActionRequested(rowId, "star")
    onArchiveRequested: root.rowActionRequested(rowId, archiveAction)
    onTrashRequested: root.rowActionRequested(rowId, trashAction)
    onDragStarted: function(sceneX, sceneY) { root.rowDragStarted(rowId, sceneX, sceneY) }
    onDragMoved: function(sceneX, sceneY) { root.rowDragMoved(sceneX, sceneY) }
    onDragEnded: root.rowDragEnded()
    onMenuRequested: function(sceneX, sceneY) {
      root.menuRequested(rowId, sceneX, sceneY, root.reachedIds(rowId))
    }
  }

  footer: Column {
    width: root.width

    ListSkeleton {
      width: parent.width
      visible: Model.showInitialListSkeleton(root.service.listLoading,
        root.service.messages.length)
      textColor: root.textColor
    }

    Item {
      width: parent.width
      visible: root.service.messages.length === 0
        && !Model.showInitialListSkeleton(root.service.listLoading, 0)
      implicitHeight: Style.space(70)
      height: visible ? implicitHeight : 0

      Text {
        anchors.centerIn: parent
        width: parent.width - Style.space(20)
        horizontalAlignment: Text.AlignHCenter
        text: root.service.listLoaded
            ? (root.service.searchQuery !== "" ? "Nothing matches that search" : "Nothing here")
            : ""
        color: root.dimColor
        font.family: root.panelFontFamily
        font.pixelSize: Style.font.bodySmall
        wrapMode: Text.WordWrap
      }
    }

    Item {
      width: parent.width
      visible: root.service.hasMore
      implicitHeight: Style.space(40)
      height: visible ? implicitHeight : 0

      Button {
        objectName: "load-more"
        anchors.right: parent.right
        anchors.rightMargin: Style.space(14)
        anchors.verticalCenter: parent.verticalCenter
        visible: root.service.hasMore
        text: root.service.listLoading ? "Loading" : "Load more"
        foreground: root.textColor
        bordered: false
        fontSize: Style.font.caption
        enabled: !root.service.listLoading
        onClicked: root.service.loadMore()
      }
    }
  }

  Connections {
    target: root.service
    function onMessagesChanged() { root.syncShownRows() }
    function onListLoadingChanged() {
      if (root.service.listLoading) {
        root.loadStartCount = root.service.messages.length
        return
      }
      var startCount = root.loadStartCount
      root.loadStartCount = -1
      if (startCount >= 0) root.continueAfterLoad(startCount)
    }
  }
}
