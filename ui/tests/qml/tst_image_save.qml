import QtQuick
import QtTest
import "../../account" as Account

Item {
  id: scene
  readonly property string shown: "file:///run/user/1000/omamail/images/" + "a".repeat(64) + ".jpg"
  readonly property string original: "/run/user/1000/omamail/images/original/" + "a".repeat(64) + ".jpg"
  readonly property string embedded: "data:image/png;base64,iVBORw0KGgo="

  QtObject {
    id: backend
    property bool ready: true
    property var calls: []
    property string refusal: ""
    signal notification(string method, var params)
    function call(method, params, callback) {
      calls = calls.concat([{ method: method, params: params }])
      if (refusal !== "") callback(null, { message: refusal })
      else if (method === "attachment.read") callback({ data: "T1JJR0lOQUw=" }, null)
      else callback({ path: params.open ? "/run/private/image.png" : "/home/reader/Downloads/image.jpg" }, null)
      return null
    }
  }
  QtObject {
    id: host
    property var copied: []
    property var answer: ({ ok: true })
    function copyImageFile(type, path, callback) { copied = copied.concat([[type, path]]); callback(answer) }
  }
  Component { id: factory; Account.MailAccount { pluginDir: "/synthetic/plugin" } }

  TestCase {
    name: "ImageSave"
    property var account: null

    function init() {
      account = createTemporaryObject(factory, scene)
      verify(account)
      account.backend = backend
      account.platform = host
      backend.calls = []
      backend.refusal = ""
      host.copied = []
      host.answer = ({ ok: true })
    }

    function test_download_stores_the_original() {
      account.saveImage(shown)
      compare(backend.calls.length, 2)
      compare(backend.calls[0].method, "attachment.read")
      compare(backend.calls[0].params.path, original)
      compare(backend.calls[1].method, "attachment.store")
      compare(backend.calls[1].params.filename, "image.jpg")
      compare(backend.calls[1].params.data, "T1JJR0lOQUw=")
      compare(backend.calls[1].params.open, false)
      compare(account.actionStatus, "Saved image.jpg to /home/reader/Downloads")
    }

    function test_download_stores_an_embedded_image() {
      account.saveImage(embedded)
      compare(backend.calls.length, 1)
      compare(backend.calls[0].params.filename, "image.png")
      compare(backend.calls[0].params.data, "iVBORw0KGgo=")
    }

    function test_copy_hands_over_the_original() {
      account.copyImage(shown)
      compare(host.copied, [["image/jpeg", original]])
      compare(account.actionStatus, "Image copied")
    }

    function test_copy_of_an_embedded_image_goes_through_a_private_file() {
      account.copyImage(embedded)
      compare(backend.calls[0].params.open, true)
      compare(host.copied, [["image/png", "/run/private/image.png"]])
    }

    function test_a_remote_address_is_never_stored() {
      account.saveImage("https://example.com/pixel.png")
      compare(backend.calls.length, 0)
      compare(account.lastError, "That image is not available")
    }

    function test_an_image_too_large_says_so() {
      ignoreWarning("omamail: image download: attachment_too_large")
      backend.refusal = "attachment_too_large"
      account.saveImage(shown)
      compare(account.lastError, "That image is larger than 20 MB")
    }
  }
}
