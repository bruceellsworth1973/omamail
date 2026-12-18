import QtQuick
import "Cache.js" as Cache

Item {
  id: root

  visible: false
  width: 0
  height: 0

  property string cacheName: "calendar"
  property var store: Cache.emptyStore()
  property bool loaded: false
  property var backend: null
  property int epoch: 0

  signal restored()
  signal saved()

  function get(scope, startMs, endMs, sourceIds) {
    return Cache.eventsFor(store, scope, startMs, endMs, sourceIds)
  }

  function put(scope, startMs, endMs, events, refreshedSourceIds) {
    var fetchedAt = Date.now()
    store = Cache.putRange(store, scope, startMs, endMs, events, fetchedAt, refreshedSourceIds)
    if (!loaded || !backend || !backend.ready) return
    var range = { name: cacheName, scope: String(scope || ""), startMs: Math.floor(Number(startMs) || 0),
      endMs: Math.floor(Number(endMs) || 0), at: fetchedAt, events: Array.isArray(events) ? events : [] }
    if (Array.isArray(refreshedSourceIds)) range.refreshedSourceIds = refreshedSourceIds
    backend.call("cache.calendarPut", range, function(result, error) {
      if (error) console.warn("Calendar cache " + root.cacheName + " could not be saved: " + JSON.stringify(error))
      else root.saved()
    })
  }

  function restore() {
    var mine = ++epoch
    loaded = false
    store = Cache.emptyStore()
    if (!backend || !backend.ready) return
    backend.call("cache.calendarRead", { name: cacheName }, function(value,error) {
      if (!root || root.epoch !== mine) return
      root.store = error || !value ? Cache.emptyStore() : value
      root.loaded = true
      root.restored()
    })
  }
  Component.onCompleted: restore()
  onBackendChanged: restore()
  onCacheNameChanged: restore()
  Connections {
    target: root.backend
    ignoreUnknownSignals: true
    function onReadyChanged() { root.restore() }
  }

}
