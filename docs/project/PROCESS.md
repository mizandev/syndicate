# How work is tracked

Light Scrum for one person: a board, one-week sprints, and a short review. It should cost
under an hour a week. If a step stops being useful, drop it.

| Question | Where the answer is |
| --- | --- |
| What am I doing now, and next? | [BOARD.md](BOARD.md) |
| Where is this going? | [ROADMAP.md](ROADMAP.md) |
| What happened, and what did I learn? | [docs/devlog](../devlog) |
| Why is it built this way? | [docs/decisions](../decisions) |
| What changed for users? | [CHANGELOG.md](../../CHANGELOG.md) |

## Life of a task

1. **Inbox:** write it down in one line and carry on. Say who it came from.
2. **Backlog:** it is wanted. Give it a type and a size.
3. **Ready:** it has a "Done when". If you can't write one, it isn't ready.
4. **In progress:** fill in Est and Started. Keep to **one** task, two at most.
5. **Review / test:** built, and tests pass. Check it in the real app.
6. **Done:** fill in Finished and Actual, add a changelog line if users will notice.

Won't do it? Move it to Dropped with a reason, so it isn't proposed again.

## The week

| When | What | Time |
| --- | --- | --- |
| Monday | Empty the Inbox. Write the sprint goal, pick up to five rows from Ready, estimate them. | 20 min |
| Each working day | Two or three lines in the day's devlog: what, why, what broke. | 5 min |
| Friday | Move finished rows to Done with Actual hours. Write three lines in the devlog: what went well, what didn't, one thing to change. | 20 min |

Plan about 70% of the hours you have. Bugs and surprises take the rest.

## Tracking time

WakaTime measures; the board remembers.

1. In Zed, open Extensions and install **WakaTime**.
2. Put your key in `%USERPROFILE%\.wakatime.cfg`, not in this repository:

   ```ini
   [settings]
   api_key = YOUR_API_KEY
   ```

3. Zed only sees what you do in Zed. [WakaTime for Claude Code](https://wakatime.com/claude-code)
   covers the rest, with the same key. Restart Claude Code after installing it:

   ```powershell
   claude plugin marketplace add https://github.com/wakatime/claude-code-wakatime.git
   claude plugin install claude-code-wakatime@wakatime
   ```

4. **Every Friday, copy the hours into Actual.** The free plan is reported to show only
   about the last week on its dashboard, so later is too late to look it up easily.

WakaTime counts per project and branch, not per task. A branch per task, such as
`syn-004-search-builder`, gives you the hours per feature. Testing, reading and planning
outside the editor are not counted, so add them by hand.

After ten finished tasks, compare Actual with Est. If tasks take twice as long as you
guess, double your guesses. WakaTime sends file and branch names to its servers; its
`hide_file_names` and `hide_branch_names` settings turn that off.

## Feedback from users

**Settings > Help and Feedback** opens the forms in `.github/ISSUE_TEMPLATE`. Once a week,
answer each new issue and give it one of these labels, removing `needs-triage`:

- `planned`: add a board row with the issue number.
- `wontfix`: say why, kindly, and close it.
- No label yet: ask for what is missing.

Count requests. Three people asking for the same thing beats one good idea of your own.

## Releasing

Versions are `0.minor.patch`: minor for new features, patch for fixes.

1. Everything for the version is in Done, and the checks in `AGENTS.md` pass.
2. Set `version` in `Cargo.toml`, and rename Unreleased in the changelog to the version and date.
3. Commit, push `main`, and wait for CI to pass.
4. Tag and push the tag:

   ```powershell
   git tag -s v0.6.0 -m "Syndicate 0.6.0"
   git push origin v0.6.0
   ```

5. The Release workflow tests, builds and drafts a release with the zip, its checksum and the
   changelog section. Download the zip, run it, then click **Publish release** on the draft.

To try the build without a release, use **Actions > Release > Run workflow**. Windows warns
about the download ("Windows protected your PC") because the app isn't signed with a paid
certificate; say so on the release page.

### GitHub Packages

Not used: it hosts npm, Maven, NuGet, RubyGems and container packages, and has no registry
for Rust crates. The download belongs on the Releases page.

### crates.io

Clicking **Publish release** also publishes the `syndicates` package, through the Publish crate
workflow. The first time needs the steps in [GITHUB_SETUP.md](GITHUB_SETUP.md). **A published
version can never be deleted**, only marked as "yanked", so run the zip before you click.
Releases marked as pre-release are not sent to crates.io.

Keep the `include` list in `Cargo.toml`: Cargo can't read `.gitignore` in a SHA-256 repository,
so without it private notes and saved news pages would be packed.

## Moving to GitHub Projects

Keep the board here until the repository is on GitHub and other people report issues. Then
use one or the other, not both: two boards go out of step. The labels and
other settings are in [GITHUB_SETUP.md](GITHUB_SETUP.md). To move, with the GitHub CLI signed in (`gh auth login`, then `gh auth refresh -s project`):

```powershell
gh project create --owner "@me" --title "Syndicate"
```

`gh project create` prints the project's number. With `1` as an example:

```powershell
gh project field-create 1 --owner "@me" --name "Type" --data-type SINGLE_SELECT --single-select-options "Feature,Bug,Idea,Chore,Docs"
gh project field-create 1 --owner "@me" --name "Estimate" --data-type NUMBER
gh project field-create 1 --owner "@me" --name "Actual" --data-type NUMBER
gh project field-create 1 --owner "@me" --name "Started" --data-type DATE
gh project field-create 1 --owner "@me" --name "Finished" --data-type DATE
```

The Iteration field (sprints) and the Status columns can only be set up on the website, in
the project's settings. Then make an issue for each open row, and replace `BOARD.md` with a
link.
