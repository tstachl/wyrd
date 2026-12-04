// Preview-only affordance: `shots.html?open=1` renders every
// disclosure open so captures show the content without driving
// clicks. ⋯ menus stay shut (the capture opens one per dialog
// shot instead). Product defaults stay closed — the flag is false
// everywhere unless the URL carries it, so the app bundle behaves
// exactly as before.
export const previewOpenAll: boolean =
  typeof location !== "undefined" && new URLSearchParams(location.search).has("open");
