# GitHub and crates.io settings

Everything here is done on the website, so it always uses the account you are signed in to
there. **Check the picture at the top right is `mizandev`** before you start. No `gh` login is
needed. Pushing is separate: it uses your SSH key, which belongs to `mizandev`.

## Repository

| Where | Set | Why |
| --- | --- | --- |
| [General](https://github.com/mizandev/syndicate/settings) > Features | Wikis off, Discussions on | The docs live in the repository. Open questions go to Discussions. |
| General > Pull Requests | Only "Allow squash merging"; "Automatically delete head branches" on | One commit on `main` per pull request, no leftover branches. |
| General > Social preview | Upload an image, 1280 by 640 | Shared links look good. |
| [Advanced Security](https://github.com/mizandev/syndicate/settings/security_analysis) | On: private vulnerability reporting, Dependabot alerts, Dependabot security updates, secret scanning, push protection | Makes the link in `SECURITY.md` work, offers fixes for vulnerable crates, and stops a push that contains a known kind of key. |
| [Actions > General](https://github.com/mizandev/syndicate/settings/actions) > Workflow permissions | Read repository contents; pull request approval off | A hijacked action can't change the repository. |
| [Pages](https://github.com/mizandev/syndicate/settings/pages) | Source: GitHub Actions | Publishes the [documentation site](https://mizandev.github.io/syndicate/) from `docs/`. |
| [Rules > Rulesets](https://github.com/mizandev/syndicate/settings/rules) | New ruleset > Import a ruleset, once for each file in `.github/rulesets` | See below. |
| Repository page > gear beside About | Topics: `rust` `gpui` `windows` `desktop-app` `facebook-pages` `rss` `google-news` `sqlite` `social-media` | People find the project. |
| [Labels](https://github.com/mizandev/syndicate/labels) | Add `needs-triage`, `idea`, `user-request`, `planned`, `dependencies`, `showcase` | The issue forms and Dependabot use them. |

`main.json` blocks force pushes to `main`, deleting it, and unsigned commits; pushing to it
directly still works. `version-tags.json` stops `v*` tags from being moved, so a version always
means the same code. You, as admin, can still delete a tag after a failed build.

CodeQL code scanning is already on, through GitHub's default setup.

## crates.io

The package is called [`syndicates`](https://crates.io/crates/syndicates), because `syndicate`
belongs to another project. The app and `syndicate.exe` keep their name.

**Once, before the first version.** crates.io needs a token for a package's first version:

1. On crates.io, confirm your email under [Profile](https://crates.io/settings/profile).
2. Under [API Tokens](https://crates.io/settings/tokens), make a token that expires in 7 days,
   with only the `publish-new` scope and the crate `syndicates`.
3. On GitHub, under [Environments](https://github.com/mizandev/syndicate/settings/environments),
   make one called `crates-io`. Limit it to tags matching `v*`, and add the token as an
   environment secret named `CARGO_REGISTRY_TOKEN`.
4. Publish a release (see [PROCESS.md](PROCESS.md)). The Publish crate workflow does the rest.

**Once, after the first version.** Switch to Trusted Publishing, which needs no stored token:

1. On crates.io, open `syndicates` > Settings > Trusted Publishing > Add > GitHub. Owner
   `mizandev`, repository `syndicate`, workflow `publish-crate.yml`, environment `crates-io`.
2. Delete the `CARGO_REGISTRY_TOKEN` secret on GitHub, and revoke the token on crates.io.
3. After the second version works, turn on the crate setting that allows Trusted Publishing only.

## Documentation site

Made from the Markdown files in `docs/`, so the guide has one copy. `docs/SUMMARY.md` is the
menu: a file that isn't listed there isn't on the site. A push to `main` that changes `docs/`
publishes it. To look at it first: `cargo install mdbook`, then `mdbook serve site --open`.

User stories arrive as issues labelled `showcase`. Add one to `docs/COMMUNITY.md` only if the
permission box is ticked, keep the person's own words and numbers, and link the issue.

## Dependabot

Small crate updates arrive as one pull request on Mondays. Breaking ones arrive one by one.
Merge when CI passes; for `gpui-kit`, also open the app and look at each screen. A release
must be a week old before it is offered, except for security fixes.

## Contribution graph

GitHub counts commits on the default branch (`main`) whose email belongs to your account.
Pushing other branches adds nothing until they are merged, and squash merging turns a
branch's commits into one. Push a branch when you want a backup, CI or a pull request.
