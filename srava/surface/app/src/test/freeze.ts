// The app runs its pages with prototypes frozen (`freezePrototype`,
// `tauri.conf.json`), so the tests do too: a dependency that assigns to a
// property it inherits fails here, not only in the app.
Object.freeze(Object.prototype)
