# Questions and answers

For error messages, see [troubleshooting](USER_GUIDE.md#9-troubleshooting).

## Cost and accounts

### Is it really free?

Yes. The app is free software, and it uses the free tiers of Groq, Google Gemini and
Cloudflare Workers AI. Those services set their own limits and can change them. When one runs
out, Syndicate moves to the next.

### What do I need?

A Windows PC with Edge or Chrome, a Facebook Page you manage, and at least one free AI key.
You also make a free Meta app, so that your Page stays connected. The guide walks you
[through it](USER_GUIDE.md#4-connect-a-facebook-page).

### Does it work on Mac, Linux or a phone?

No. It is built and tested on Windows only.

## Posting

### Can it post without me?

It never posts a draft you haven't approved. Automation can find stories, write drafts and
publish *approved* drafts during your posting hours. It can also add another outlet to the
sources of a post that is already live.

### Does my PC have to stay on?

For automatic posting, yes: the app must be running. **Publish Now** works whenever it is open.

### Can it post to Instagram, X, or a Facebook group or profile?

No, only to Facebook Pages.

### Will the AI get things wrong?

Sometimes. Check every draft against its source before you approve it. You are responsible for
what your Page publishes.

### May I use the photos from news stories?

That depends on the photo's owner and on your country's law. Crediting the source is not the
same as having permission. If you aren't sure, use the text-only or link preview post type.

## Privacy and safety

### What leaves my PC?

- Search terms go to Google News, and articles are fetched from the news sites.
- Article text goes to the AI service that writes the draft. On its free tier, Google may use
  prompts to improve its products.
- Approved posts go to Facebook.

Syndicate has no server of its own and sends no usage data.

### Where are my keys stored?

In the app's data folder, encrypted. Back up the [whole folder](USER_GUIDE.md#8-your-data-and-backups),
and keep the backup private: it also holds the file that unlocks them.

### Why does Windows warn me when I open it?

The app isn't signed with a paid certificate, so Windows doesn't recognise it. Download it only
from the [releases page](https://github.com/mizandev/syndicate/releases), which also lists a
checksum you can compare.

### Is it connected to Meta or Google?

No. It uses their public services and is not affiliated with either.

## Something else?

[Ask or report it on GitHub](https://github.com/mizandev/syndicate/issues/new/choose).
