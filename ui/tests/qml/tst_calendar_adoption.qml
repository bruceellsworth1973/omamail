import QtQuick 2.15
import QtTest 1.3
import "../../calendar" as Omamail

Item {
  width: 400
  height: 300

  QtObject {
    id: mailService
    property var settings: ({})
    function persistSetting(_name, _value) {}
    property bool backendCanDiscoverCalendars: true
    property bool backendCanGoogleCalendars: false
    property bool unifiedCalendarView: false
    property var discoveries: []
    property var configWrites: []
    property var otherRequests: []
    property var backend: ({ ready: true, apiVersion: 10, call: function(method, params, callback) {
      if (method === "calendar.discover") {
        mailService.discoveries = mailService.discoveries.concat([{ accountId: params.accountId, callback: callback }])
        return
      }
      mailService.otherRequests = mailService.otherRequests.concat([method])
      callback({ body: "{}", status: 200 }, null)
    } })
    property var accountDirectory: [
      { id: "imap:work@example.com", email: "work@example.com", provider: "imap", signedIn: true },
      { id: "outlook:one@example.com", calendarProvider: "microsoft", signedIn: true },
      { id: "outlook:two@example.com", calendarProvider: "microsoft", signedIn: true },
      { id: "outlook:away@example.com", calendarProvider: "microsoft", signedIn: false }
    ]
    function writeConfig(name, payload, callback) {
      configWrites = configWrites.concat([{ name: name, payload: payload, callback: callback }])
    }
  }

  Omamail.CalendarController {
    id: controller
    service: mailService
    pluginDir: "/tmp/omamail-test"
    accountId: "outlook:one@example.com"
    sourceList: ({ version: 1, sources: [] })
  }

  SignalSpy { id: discoverySpy; target: controller; signalName: "discoveryFinished" }

  TestCase {
    name: "CalendarAdoption"
    when: windowShown

    function calendars(accountId, names) {
      return { provider: "microsoft", accountId: accountId, calendars: names.map(function(name) {
        return { sourceId: "microsoft:" + accountId + ":" + name, calendarId: name, name: name, readOnly: false }
      }) }
    }

    function sourceIds() {
      return controller.sourceList.sources.map(function(source) { return source.id }).sort()
    }

    function init() {
      mailService.discoveries = []
      mailService.configWrites = []
      discoverySpy.clear()
    }

    function test_a_changed_calendar_list_is_discovered_and_saved_one_account_at_a_time() {
      controller.adoptAccountCalendars("imap:work@example.com")
      controller.adoptAccountCalendars("outlook:away@example.com")
      compare(mailService.discoveries.length, 0, "only signed-in accounts with discoverable calendars are asked")
      controller.adoptAccountCalendars("outlook:one@example.com")
      controller.adoptAccountCalendars("outlook:two@example.com")
      controller.adoptAccountCalendars("outlook:one@example.com")
      compare(mailService.discoveries.length, 1, "one discovery at a time")
      compare(mailService.discoveries[0].accountId, "outlook:one@example.com")
      mailService.discoveries[0].callback(calendars("outlook:one@example.com", ["main", "shared"]), null)
      compare(mailService.configWrites.length, 1)
      compare(mailService.configWrites[0].name, "calendars.json")
      compare(JSON.parse(mailService.configWrites[0].payload).sources.length, 2)
      compare(mailService.discoveries.length, 1, "the next account waits for the save")
      mailService.configWrites[0].callback(true, "")
      compare(sourceIds(), ["microsoft:outlook:one@example.com:main", "microsoft:outlook:one@example.com:shared"])
      tryVerify(function() { return mailService.discoveries.length === 2 })
      compare(mailService.discoveries[1].accountId, "outlook:two@example.com")
      mailService.discoveries[1].callback(null, { code: -32000, message: "calendar_auth_refused" })
      wait(20)
      compare(mailService.configWrites.length, 1, "a failed discovery saves nothing")
      tryVerify(function() { return mailService.discoveries.length === 3 })
      compare(mailService.discoveries[2].accountId, "outlook:one@example.com",
        "a change announced while its account was being discovered is discovered again")
      mailService.discoveries[2].callback(calendars("outlook:one@example.com", ["main", "shared"]), null)
      wait(20)
      compare(mailService.configWrites.length, 1)
      compare(mailService.discoveries.length, 3, "and the queue is empty")
      compare(discoverySpy.count, 0, "automatic adoption reports no Settings discovery")
    }

    function test_an_unchanged_calendar_list_saves_nothing() {
      controller.adoptAccountCalendars("outlook:one@example.com")
      mailService.discoveries[0].callback(calendars("outlook:one@example.com", ["solo"]), null)
      if (mailService.configWrites.length > 0) mailService.configWrites[0].callback(true, "")
      var before = JSON.stringify(controller.sourceList)
      mailService.configWrites = []
      controller.adoptAccountCalendars("outlook:one@example.com")
      tryVerify(function() { return mailService.discoveries.length === 2 })
      mailService.discoveries[1].callback(calendars("outlook:one@example.com", ["solo"]), null)
      wait(20)
      compare(mailService.configWrites.length, 0)
      compare(JSON.stringify(controller.sourceList), before)
    }

    function test_a_removed_calendar_leaves_the_saved_list() {
      controller.adoptAccountCalendars("outlook:one@example.com")
      mailService.discoveries[0].callback(calendars("outlook:one@example.com", ["main"]), null)
      compare(mailService.configWrites.length, 1)
      mailService.configWrites[0].callback(true, "")
      compare(sourceIds(), ["microsoft:outlook:one@example.com:main"])
    }
  }
}
