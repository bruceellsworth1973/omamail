import QtQuick 2.15
import QtTest 1.3
import qs.Commons
import "../../components" as Omamail
import "../../message/Html.js" as Html

Item {
  width: 900
  height: 600

  readonly property string picture: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC"
  readonly property string senderHtml: '<body bgcolor="#ff0000"><p>Person 1 moved 4 cards.</p>'
    + '<p><img src="' + picture + '" width="120" height="80"></p>'
    + '<pre>Wide ' + "unbreakable".repeat(60) + '</pre></body>'

  readonly property var rendered: Html.sanitize(senderHtml, ({ withReader: true }))

  QtObject {
    id: mailService

    property var copied: []
    property var opened: []

    property string selectedId: "message-9"
    property var selectedMessage: ({
      id: "message-9",
      subject: "Activity on Sprint board",
      from: ({ display: "Boards", email: "boards@example.com" }),
      to: [({ display: "Reader", email: "reader@example.com" })],
      fullTime: "24 August 2026",
      starred: false
    })
    property bool detailLoading: false
    property bool detailPainted: true
    property bool selectedHasHtml: rendered.html !== ""
    property var selectedDocument: rendered.document
    property var selectedReaderDocument: rendered.reader.document
    property bool selectedReaderTooHeavy: rendered.reader.tooHeavy
    property bool selectedReaderEmpty: rendered.reader.empty
    property int selectedRemoteImages: rendered.remoteImages
    property bool remoteImagesAllowed: false
    property bool selectedTooHeavy: rendered.tooHeavy
    property string unsubscribeLabel: ""
    property string unsubscribeDetail: ""
    property bool unsubscribing: false
    property var selectedBody: ({ text: "Person 1 moved 4 cards.", source: "html" })
    property var selectedImages: []
    property var selectedInvite: null
    property string selectedResponse: ""
    property bool canRespondToInvite: false
    property bool rsvpSending: false
    property bool canArchive: true
    property bool canOpenOnWeb: false
    property var selectedAttachments: []

    function getMessage() {}
    property var copiedImages: []
    property var savedImages: []
    function copyImage(source) { copiedImages = copiedImages.concat([String(source)]) }
    function saveImage(source) { savedImages = savedImages.concat([String(source)]) }
    function showRemoteImages() {}
    function copyText(text) { copied = copied.concat([String(text)]); return true }
    function openExternal(url) { opened = opened.concat([String(url)]); return true }
  }

  Omamail.MessageReader {
    id: reader
    width: 900
    height: 600
    service: mailService
    textColor: Qt.rgba(1, 1, 1, 1)
    backgroundColor: Qt.rgba(0.06, 0.06, 0.06, 1)
    accentColor: Qt.rgba(1, 0.5, 0, 1)
    linkColor: Qt.rgba(0.3, 0.7, 1, 1)
    dimColor: Qt.rgba(0.67, 0.67, 0.67, 1)
    popupBackgroundColor: Qt.rgba(0.13, 0.13, 0.13, 1)
    popupBorderColor: Qt.rgba(0.47, 0.47, 0.47, 1)
    leadingBoundaryOverlap: 5
    dimmerColor: Qt.rgba(0.47, 0.47, 0.47, 1)
    panelFontFamily: "monospace"
    bodyMode: "original"
    onBodyModeRequested: function(mode) { reader.bodyMode = mode }
  }

  TestCase {
    name: "ReaderImageMenu"
    when: windowShown

    function found(item, type) {
      if (!item) return null
      if (item.toString().indexOf(type) === 0) return item
      var values = item.children || []
      for (var i = 0; i < values.length; i++) {
        var hit = found(values[i], type)
        if (hit) return hit
      }
      return null
    }

    function named(item, name) {
      if (!item) return null
      if (item.objectName === name) return item
      var values = item.children || []
      for (var i = 0; i < values.length; i++) {
        var hit = named(values[i], name)
        if (hit) return hit
      }
      return null
    }

    function body() {
      var edit = found(reader, "QQuickTextEdit")
      verify(edit, "the reader draws its message in a TextEdit")
      return edit
    }

    function menu() {
      var found = named(reader, "reader-text-menu")
      verify(found, "the reader owns a text menu")
      return found
    }

    function pointOf(edit, needle) {
      var plain = edit.getText(0, edit.length)
      var at = plain.indexOf(needle)
      verify(at >= 0, "the body holds " + needle)
      var rect = edit.positionToRectangle(at)
      return { x: rect.x + 3, y: rect.y + rect.height / 2 }
    }

    function init() {
      menu().close()
      body().deselect()
      mailService.copied = []
      mailService.opened = []
    }

    function cleanup() { menu().close() }

    function imagePoint(edit) {
      var at = edit.getText(0, edit.length).indexOf("\ufffc")
      verify(at >= 0, "the body draws the image")
      var from = edit.positionToRectangle(at)
      return { x: from.x + 20, y: from.y + from.height / 2 }
    }

    function openOnImage() {
      var edit = body()
      var point = imagePoint(edit)
      mouseClick(edit, point.x, point.y, Qt.RightButton)
      tryCompare(menu(), "opened", true)
      compare(menu().image, picture)
      compare(menu().copyImageRow.visible, true)
      compare(menu().saveImageRow.visible, true)
      waitForRendering(reader)
      wait(50)
    }

    function test_an_image_offers_copy() {
      mailService.copiedImages = []
      openOnImage()
      mouseClick(menu().copyImageRow)
      compare(mailService.copiedImages, [picture])
      tryCompare(menu(), "opened", false)
    }

    function test_an_image_offers_download() {
      mailService.savedImages = []
      openOnImage()
      mouseClick(menu().saveImageRow)
      compare(mailService.savedImages, [picture])
      tryCompare(menu(), "opened", false)
    }

    function test_text_beside_an_image_offers_neither() {
      var edit = body()
      var point = pointOf(edit, "Person 1")
      mouseClick(edit, point.x, point.y, Qt.RightButton)
      tryCompare(menu(), "opened", true)
      compare(menu().image, "")
      compare(menu().copyImageRow.visible, false)
      compare(menu().saveImageRow.visible, false)
      compare(menu().copyRow.visible, true)
    }

    function shades(picture, left, right, top, bottom) {
      var seen = ({})
      for (var x = left; x < right; x++)
        for (var y = top; y < bottom; y++) seen[String(picture.pixel(x, y))] = true
      return Object.keys(seen).length
    }

    function test_a_wide_message_stays_inside_the_page_gutter() {
      reader.width = 600
      var page = named(reader, "message-page")
      verify(page)
      var edit = body()
      verify(edit.contentWidth > page.width, "the sender's line is wider than the page")
      var left = page.mapToItem(reader, 0, 0).x
      var right = left + page.width
      compare(left, 2)
      compare(reader.width - right, 6)
      waitForRendering(reader)
      var middle = Math.round(edit.mapToItem(reader, 0, pointOf(edit, "Wide").y).y)
      var drawn = grabImage(reader)
      verify(shades(drawn, right - 40, right, middle - 8, middle + 8) > 1, "the line reaches the page's edge")
      compare(shades(drawn, right, reader.width, middle - 8, middle + 8), 1, "and nothing is drawn in the gutter")
      reader.width = 900
    }
  }
}
