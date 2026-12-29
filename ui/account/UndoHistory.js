.pragma library

var LIMIT = 100

function empty() {
  return { undo: [], redo: [] }
}

function bounded(list, limit) {
  var cap = Number(limit) > 0 ? Math.floor(Number(limit)) : LIMIT
  return list.length > cap ? list.slice(list.length - cap) : list
}

function validStep(step) {
  return !!step && String(step.accountId || "") !== "" && Array.isArray(step.items)
    && step.items.length > 0
}

function record(history, step, limit) {
  var current = history || empty()
  if (!validStep(step)) return current
  return { undo: bounded(current.undo.concat([step]), limit), redo: [] }
}

function canUndo(history) { return !!history && history.undo.length > 0 }
function canRedo(history) { return !!history && history.redo.length > 0 }

function nextUndo(history) { return canUndo(history) ? history.undo[history.undo.length - 1] : null }
function nextRedo(history) { return canRedo(history) ? history.redo[history.redo.length - 1] : null }

function undone(history, reverse, limit) {
  var current = history || empty()
  var undo = current.undo.slice(0, Math.max(0, current.undo.length - 1))
  var redo = validStep(reverse) ? bounded(current.redo.concat([reverse]), limit) : current.redo
  return { undo: undo, redo: redo }
}

function redone(history, reverse, limit) {
  var current = history || empty()
  var redo = current.redo.slice(0, Math.max(0, current.redo.length - 1))
  var undo = validStep(reverse) ? bounded(current.undo.concat([reverse]), limit) : current.undo
  return { undo: undo, redo: redo }
}

function reverseOf(step, before, results) {
  var items = []
  var located = Array.isArray(before) ? before : []
  var placed = Array.isArray(results) ? results : []
  for (var i = 0; i < step.items.length; i++) {
    var was = located[i]
    var now = placed[i]
    if (!was || !now || now.error || was.error || !was.place) continue
    if (String(was.id || "") !== String(step.items[i].id)) continue
    if (String(now.id || "") !== String(step.items[i].id)) continue
    var id = String(now.newId || "")
    if (id === "") continue
    items.push({ id: id, place: was.place })
  }
  return { accountId: step.accountId, label: step.label, items: items }
}

function failures(results) {
  var placed = Array.isArray(results) ? results : []
  var count = 0
  for (var i = 0; i < placed.length; i++) if (!placed[i] || placed[i].error) count++
  return count
}

function withoutAccount(history, accountId) {
  var current = history || empty()
  var id = String(accountId || "")
  function keep(step) { return String(step.accountId) !== id }
  return { undo: current.undo.filter(keep), redo: current.redo.filter(keep) }
}

function stepItems(located, failedTargets) {
  var failed = Array.isArray(failedTargets) ? failedTargets : []
  var places = Array.isArray(located) ? located : []
  var items = []
  for (var i = 0; i < places.length; i++) {
    var entry = places[i]
    if (!entry || entry.error || !entry.place) continue
    if (failed.indexOf(String(entry.id)) >= 0) continue
    items.push({ id: String(entry.id), place: entry.place })
  }
  return items
}

function recordsMove(action) {
  var verb = String(action || "")
  return ["archive", "unarchive", "trash", "untrash", "spam"].indexOf(verb) >= 0
    || (verb.indexOf("label:") === 0 && verb.length > "label:".length)
}
