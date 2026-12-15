# 0005: No telemetry; users send logs themselves

Status: Accepted, 2026-12-15

**Problem.** Fixing a user's problem needs details from their PC.

**Decision.** Logs stay in the data folder for 14 days. Report a Problem opens a GitHub form
with only the app and Windows versions filled in, and the user attaches a log if they want
to. Keys and tokens are hidden as the log is written.

**Other options.** Automatic crash reports: need a server and the user's trust. Putting the
log's path in the report, as first planned: it would publish the user's Windows name.

**Consequences.** Nothing leaves the PC unasked. Some reports will lack detail, and
reporting needs a GitHub account.
