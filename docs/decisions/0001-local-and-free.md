# 0001: Everything runs on the user's PC, at no cost

Status: Accepted, 2026-12-08

**Problem.** Hosted tools of this kind charge monthly and hold the user's Page access.

**Decision.** A native Windows app with a local SQLite database. Cards are drawn by the
installed Edge or Chrome, and photos go straight from the disk to Facebook. Keys and Page
tokens are encrypted before they are saved.

**Other options.** Hosting it as Echosphere does: needs servers, storage and upkeep.

**Consequences.** No bill and no server to run. Automation only works while the app is open,
and backups are up to the user.
