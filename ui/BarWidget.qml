import QtQuick
import Quickshell
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "components"
import "bar"
import "bar/Bridge.js" as BarBridge

// The bar's job is one number and one click. Everything the widget knows comes
// from the shared service, which keeps running whether or not the window is
// open — that is the whole reason the unread count can be trusted.
BarWidget {
  id: root

  moduleName: "omamail"

  readonly property var directService: bar && bar.shell
    ? bar.shell.serviceFor("omamail") : null
  readonly property var gmail: directService
    || (bridgeApi && bridgeState ? bridgedStatus : null)
  property var bridgeApi: null
  property var bridgeState: null
  property string bridgeStateText: ""

  function syncBridge() {
    var api = BarBridge.current()
    var state = api ? api.snapshot() : null
    var serialized = JSON.stringify(state)
    // Leave preview delegates in place when their contents have not changed.
    if (serialized !== bridgeStateText) {
      bridgeStateText = serialized
      bridgeState = state
    }
    bridgeApi = api
  }

  // A replacement bar gets the same preview and actions without a reference
  // to the service, its authentication managers, or its account models.
  QtObject {
    id: bridgedStatus
    readonly property bool ready: !!root.bridgeState && root.bridgeState.ready
    readonly property bool windowOpen: !!root.bridgeState && root.bridgeState.windowOpen
    readonly property bool showBarIcon: !root.bridgeState || root.bridgeState.showBarIcon
    readonly property int unreadTotal: root.bridgeState ? root.bridgeState.unreadTotal : 0
    readonly property string barTooltip: root.bridgeState ? root.bridgeState.barTooltip : "Omamail"
    readonly property string contentDirection: root.bridgeState ? root.bridgeState.contentDirection : ""
    readonly property var barMessages: root.bridgeState ? root.bridgeState.barMessages : []
    readonly property var barEvents: root.bridgeState ? root.bridgeState.barEvents : []
    function applySettings(values) {
      if (root.bridgeApi) root.bridgeApi.applySettings(values)
    }
    function refresh() {
      if (root.bridgeApi) root.bridgeApi.refresh()
    }
    function refreshCalendarPreview() {
      if (root.bridgeApi) root.bridgeApi.refreshCalendarPreview()
    }
  }

  property var bridgeUnsubscribe: null

  function followBridge() {
    if (root.directService || root.bridgeUnsubscribe) return
    root.bridgeUnsubscribe = BarBridge.subscribe(root.syncBridge)
    root.syncBridge()
  }

  onDirectServiceChanged: {
    if (!root.directService) root.followBridge()
    else if (root.bridgeUnsubscribe) { root.bridgeUnsubscribe(); root.bridgeUnsubscribe = null }
  }
  Component.onDestruction: if (root.bridgeUnsubscribe) root.bridgeUnsubscribe()

  // `barForeground` belongs to qs.Ui.Panel, not to BarWidget: reading it here
  // yields undefined, and assigning undefined to a colour leaves the icon
  // unpainted. The bar itself is the source.
  readonly property color foreground: bar ? bar.barForeground : Commons.Color.foreground
  property bool previewOpen: false
  property bool popoutSwitchClosing: false

  function close() { previewOpen = false }
  function closeForPopoutSwitch() {
    popoutSwitchClosing = true
    close()
    Qt.callLater(function() { root.popoutSwitchClosing = false })
  }

  // The service is a singleton shared with the window, and the shell hands
  // plugin settings to the bar widget rather than to the service, so the
  // widget is what pushes them across.
  function pushSettings() {
    if (gmail && typeof gmail.applySettings === "function") gmail.applySettings(settings)
  }

  onSettingsChanged: pushSettings()
  onGmailChanged: pushSettings()
  onBridgeApiChanged: if (!directService) pushSettings()
  onPreviewOpenChanged: {
    if (previewOpen && gmail && typeof gmail.refreshCalendarPreview === "function")
      root.gmail.refreshCalendarPreview()
  }
  Component.onCompleted: {
    root.followBridge()
    syncBridge()
    pushSettings()
  }

  function openWindow() {
    close()
    if (!bar || !bar.shell) return
    if (typeof bar.shell.toggle === "function") bar.shell.toggle("omamail", "{}")
    else if (typeof bar.shell.summon === "function") bar.shell.summon("omamail", "{}")
  }

  function openMessage(accountId, messageId) {
    close()
    if (!bar || !bar.shell) return
    var payload = JSON.stringify({ accountId: accountId, messageId: messageId })
    if (typeof bar.shell.summon === "function") bar.shell.summon("omamail", payload)
    else if (typeof bar.shell.toggle === "function") bar.shell.toggle("omamail", payload)
  }

  function openEvent(eventData) {
    close()
    if (!bar || !bar.shell) return
    var event = eventData || ({})
    var payload = JSON.stringify({
      view: "calendar", eventId: String(event.uid || ""),
      eventStart: event.start ? Number(event.start.ms) : 0
    })
    if (typeof bar.shell.summon === "function") bar.shell.summon("omamail", payload)
    else if (typeof bar.shell.toggle === "function") bar.shell.toggle("omamail", payload)
  }

  // Whether this draws anything. The widget itself stays: it is the only thing
  // that hands plugin settings to the service, so a widget removed from the
  // bar layout instead of hidden here would leave the service running on
  // defaults — the refresh interval, the notification and every other stored
  // answer quietly replaced by the one in the manifest.
  //
  // Off, it is not merely invisible but takes no width either, so the bar
  // closes over the gap rather than leaving a hole where the envelope was.
  readonly property bool drawsIcon: !gmail || gmail.showBarIcon

  // zeus: a theme whose [icons] style is "color" ships a colour tile per bar
  // widget in its icons.path; this one shows mail.png, mail-unread.png while
  // mail waits and mail-offline.png while the account is not connected, so
  // the state is in the tile. Without one, the stock envelope glyph is drawn.
  readonly property string iconStyle: Commons.Color.pick("icons.style", "mono")
  readonly property string iconDir: Commons.Color.pick("icons.path", "")
  readonly property string iconSource: iconStyle === "color" && iconDir !== ""
    ? "file://" + iconDir + "/" + (!button.connected ? "mail-offline.png"
      : button.hasUnread ? "mail-unread.png" : "mail.png")
    : ""

  visible: drawsIcon
  implicitWidth: drawsIcon ? button.implicitWidth : 0
  implicitHeight: drawsIcon ? button.implicitHeight : 0

  BarIconButton {
    id: button
    visible: root.drawsIcon
    anchors.fill: parent
    bar: root.bar
    tooltipText: root.gmail ? root.gmail.barTooltip : "Omamail"

    // Read from inside `iconComponent`. Both BarIconButton and GmailIcon name
    // their own root object `root`, so nothing inside a Component declared
    // here refers to `root` — it would be ambiguous about which one it meant.
    readonly property bool connected: !!root.gmail && root.gmail.ready
    // A trigger holds a selected style for as long as what it opened is on
    // screen, which is what answers "which of these opened that window". The
    // service is what knows: it outlives the window and is told either way.
    readonly property bool windowOpen: root.previewOpen
      || (!!root.gmail && root.gmail.windowOpen)
    readonly property color glyphColor: connected
      ? root.foreground
      : Qt.darker(root.foreground, 1.55)
    readonly property bool hasUnread: !!root.gmail && root.gmail.unreadTotal > 0
    readonly property string tileSource: root.iconSource

    iconComponent: root.iconSource !== "" ? colorIcon : glyphIcon

    Component {
      id: colorIcon
      Item {
        Image {
          anchors.centerIn: parent
          width: Math.round(parent.width * Number(Commons.Color.pick("icons.scale", "1.25")))
          height: width
          sourceSize.width: Math.round(width * Screen.devicePixelRatio)
          sourceSize.height: Math.round(height * Screen.devicePixelRatio)
          fillMode: Image.PreserveAspectFit
          source: button.tileSource
        }
      }
    }

    Component {
      id: glyphIcon
      Item {
        GmailIcon {
          anchors.centerIn: parent
          iconSize: Style.space(12)
          color: button.glyphColor
          markColor: Commons.Color.accent
          // The dot is simply whether unread mail is waiting. It used to mean
          // "something arrived since you last looked", which was a different
          // question from the one anyone asks of a mail icon, and it could not
          // be answered honestly while the count included every categorised
          // message. Now that the count is Primary-scoped it reaches zero, so
          // the dot can just follow it.
          dot: button.hasUnread
          crossed: !button.connected
        }
      }
    }

    onPressed: function(buttonCode) {
      // The primary action stays opening Omamail. The preview is an extra view,
      // so it lives on the secondary button instead of replacing the only way
      // to reach the application window. Middle-click still checks for mail.
      if (buttonCode === Qt.LeftButton) {
        root.openWindow()
        return
      }
      if (buttonCode === Qt.MiddleButton) {
        if (root.gmail) root.gmail.refresh()
        return
      }
      root.previewOpen = !root.previewOpen
    }
  }

  // The shell draws this same accent line for its own open popouts. Omamail's
  // application window is routed separately, so the widget mirrors that mark
  // at the bar's inner edge instead of inventing a different selected shape.
  Rectangle {
    id: openIndicator
    readonly property bool vertical: !!root.bar && root.bar.vertical
    visible: button.windowOpen
    color: Commons.Color.accent
    radius: Math.min(width, height) / 2
    width: vertical ? Style.space(2) : Style.space(10)
    height: vertical ? Style.space(10) : Style.space(2)
    x: vertical
      ? (root.bar.position === "left" ? root.width - width - Style.space(2) : Style.space(2))
      : Math.round((root.width - width) / 2)
    y: vertical
      ? Math.round((root.height - height) / 2)
      : (root.bar && root.bar.position === "top"
        ? root.height - height - Style.space(2) : Style.space(2))
  }

  KeyboardPanel {
    id: previewPanel
    anchorItem: button
    owner: root
    bar: root.bar
    open: root.previewOpen
    contentWidth: fittedContentWidth(Style.space(360))
    contentHeight: fittedContentHeight(preview.implicitHeight, Style.space(540))

    BarPreview {
      id: preview
      width: parent ? parent.width : 0
      messages: root.gmail ? root.gmail.barMessages : []
      events: root.gmail ? root.gmail.barEvents : []
      textColor: Commons.Color.popups.text
      backgroundColor: Commons.Color.popups.background
      accentColor: Commons.Color.accent
      dimColor: Qt.rgba(Commons.Color.popups.text.r, Commons.Color.popups.text.g,
        Commons.Color.popups.text.b, 0.62)
      panelFontFamily: Style.font.family
      contentDirection: root.gmail ? root.gmail.contentDirection : ""
      onMessageRequested: function(accountId, messageId) {
        root.openMessage(accountId, messageId)
      }
      onCallRequested: function(url) {
        root.close()
        Qt.openUrlExternally(url)
      }
      onEventRequested: function(eventData) { root.openEvent(eventData) }
    }
  }
}
