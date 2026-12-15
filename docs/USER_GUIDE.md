# Syndicate User Guide

This guide takes you from a fresh install to your first published post, then covers daily
use, automation and fixing common problems.

- [1. First run](#1-first-run)
- [2. Add free AI keys](#2-add-free-ai-keys)
- [3. Set up a niche](#3-set-up-a-niche)
- [4. Connect a Facebook Page](#4-connect-a-facebook-page)
- [5. Design your cards](#5-design-your-cards)
- [6. Daily use: find, write, review, publish](#6-daily-use-find-write-review-publish)
- [7. Automation](#7-automation)
- [8. Your data and backups](#8-your-data-and-backups)
- [9. Troubleshooting](#9-troubleshooting)

---

## 1. First run

Start `syndicate.exe` (or `cargo run --release` from the source folder). The **Overview**
opens with a **Get Set Up** checklist. Each unfinished step has an **Open** button that takes
you to the right screen. Work through the steps below in the same order.

Syndicate needs Microsoft Edge (built into Windows) or Google Chrome installed. It uses the
browser in the background to draw cards and to open news sites that block simple downloads.
You never see a browser window.

## 2. Add free AI keys

Drafts are written by free AI services. Syndicate tries them in this order and moves on when
one is out of quota:

1. **Groq**
2. **Google Gemini**
3. **Cloudflare Workers AI**
4. A **custom** OpenAI-compatible service, if you add one (optional)
5. Local **Ollama**, only if you run it yourself (optional, always last)

You need at least one key. Several keys for the same service are rotated, which stretches the
free quota further.

| Service | How to get a free key |
| --- | --- |
| Groq | Sign in at [console.groq.com](https://console.groq.com/keys), open **API Keys**, click **Create API Key**. No card needed. Copy the key straight away; it is shown once. |
| Google Gemini | Sign in at [aistudio.google.com](https://aistudio.google.com) with a Google account and click **Get API key**. Note: on the free tier Google may use prompts to improve its products. |
| Cloudflare Workers AI | In the Cloudflare dashboard, create an API token with **Workers AI** access and copy your **Account ID**. The free allowance is 10,000 "neurons" a day, reset at 00:00 UTC. |

Free limits change from time to time; each provider's console shows the current numbers.

**The quick way.** In Syndicate, open **AI Providers** and click **Get a Free Key** under
the service (once a key is saved, the button reads **Change or Add Key**: a second key is
rotated with the first, and you remove an old one under **Stored Keys**). Its key page opens in your browser. Sign up or sign in there (Syndicate never
sees your password), create a key and click its copy button. Syndicate notices the copied
key, checks it with the service, saves it encrypted and clears it from your clipboard. For
Cloudflare it also looks up your Account ID, so there is nothing else to copy. Use
**Stop Waiting** if you change your mind; it stops by itself after 10 minutes.

**By hand.** Under **Or Paste a Key by Hand**, pick the service, paste the key and click
**Save**. The label is optional. For Cloudflare, leave Account ID empty and Syndicate looks
it up from the token.

The **Drafting Order** panel shows which services are ready and the model each one uses.
When a key is saved, Syndicate fetches the service's current model list with it, leaves out
speech, image, embedding and safety models, and uses the best text model that answers a
short test. **Change Model** lists the others; pick one, or **Best** to go back to the
automatic choice. **Refresh Model Lists** fetches the lists again (services add and retire
models often). When a service hits its rate limit, Syndicate rests that key until the
limit resets.

**Another service.** Under **Or Paste a Key by Hand**, **Custom (OpenAI-compatible)** adds
any service with an OpenAI-style API (OpenRouter, Mistral, or a local LM Studio or
llama.cpp server): give its base URL (ending in `/v1`), its key (empty for a local server)
and optionally a model. It is tried after Groq, Gemini and Cloudflare and before local
Ollama.

## 3. Set up a niche

A niche is one topic you publish about, usually one Facebook Page. Open **Niches & Feeds**.

**Niche Details**

| Field | What it does |
| --- | --- |
| Name | Shown in the app and on the Overview. |
| Country | Two letters, such as `BD`, `IN` or `US`. Picks the local Google News edition. Click a country under the field instead of typing. |
| Description | Optional note for yourself and the AI. |
| Topic keywords | Comma separated, for example `নিয়োগ, চাকরি, job circular, বিসিএস`. A new story is kept only if its headline or opening mentions one of them, because Google News also returns loosely related stories. They also keep the AI on topic and help spot the same story from different outlets. Use real topic words, not the niche's name. |
| Writing tone | How the AI writes. Pick one of the suggestions under the field, or write your own. |
| Active | Paused niches are not searched or drafted. |

Hashtags, the source line and first-comment links are Facebook post options, set per niche
on the **Facebook** screen (see section 4).

**Languages**

- **Post in:** the language your posts are written in. The most used languages are shown;
  **More languages** lists all 50.
- **Also search in other languages:** off by default. Off, each search term is searched only
  in the language it is written in. On, each term is translated by AI (Groq, Gemini or
  Cloudflare, so you need one of their free keys) into the languages you pick under
  **Translate terms into**, and each translation is searched in that language's Google
  News edition. Pick none to translate into the posting language. The topic keywords are
  translated too, so the on-topic check works for stories in every language. Stories
  found in another language are translated when drafted.

The line under the pickers says exactly where terms are searched, for example "translated
into Bengali (BD edition), Hindi (IN edition)". Each language uses the Google News edition
of your country, or of the nearest country that has one (a Bangladesh niche searching
English uses the India edition). About 45 languages have an edition, including Chinese,
Japanese, Korean, Thai, Vietnamese, Arabic, Hebrew, most Indian and European languages.
Urdu, Nepali, Persian, Kannada, Swahili, Filipino and Danish have none: they can be posting
languages, but a term written in them is only searched through its translations.

**Search Terms**

Each term is searched separately. Google search syntax works: `"job circular"`, `OR`,
`-exclude`, `site:example.com`; translations keep it.

- The button next to a term shows the language it is written in. Syndicate guesses it from
  the alphabet and asks the AI when several languages share the alphabet (English and
  Spanish, Hindi and Marathi). If it is wrong, click it and pick the right one; your choice
  is kept.
- With other languages on, each term's translations are listed under it. A term is
  translated once, when you add it or save new languages, and the translations are reused
  on every search. **Translate Again** makes new ones, for example after editing the
  description. A language that shows "not translated yet" is skipped until an AI key works.

<p align="center">
  <img src="screenshots/niches-languages.png" width="760" alt="Languages panel with Also search in other languages on" />
  <img src="screenshots/niches.png" width="760" alt="Search terms with their language and translations" />
</p>

**Blocked News Sites**

Stories from a blocked site are skipped. Type a web address (`example.com`, which covers
`www.` and other subdomains) or an outlet's name, then click **Block for This Niche** or
**Block for All Niches**. Saved stories from the site are taken out at once. **Unblock**
lets new stories in again. You can also block a site from any article (see section 6).

Click **Save Niche** (or **Create Niche**) when done. Use **New Niche** for another topic.

## 4. Connect a Facebook Page

Syndicate posts with a **Page access token**. Facebook does not let any app create Pages or
hand out tokens on your behalf, so you click through Facebook's own screens yourself. Open
**Facebook**; the **Connect a Facebook Page** panel has three steps, and each
button opens the right Facebook screen in your browser. Syndicate picks up what you copy,
so there is nothing to type.

1. **Have a Facebook Page.** Skip this if you already run one. **Create a Page on Facebook**
   opens Facebook's Page creation screen.
2. **Your own free Meta app.** This is what keeps Page tokens from expiring. Click
   **Create a Free Meta App** (or **I Have an App** if you made one before), create an app
   with the use case for managing a Page, then go to **App settings > Basic**. Copy the
   **App ID**, click **Show** next to **App Secret** and copy that too. Syndicate checks the
   pair with Facebook and stores the secret encrypted.
3. **Get a token and connect.** Click **Get a Token and Connect My Pages**. Graph API
   Explorer opens. Pick your app, add the permissions `pages_show_list`,
   `pages_manage_posts`, `pages_read_engagement` and `pages_manage_engagement`, click
   **Generate Access Token**, allow your Pages, then copy the token. Syndicate exchanges it
   for a long-lived token with your app, finds every Page you manage, and stores each Page
   token encrypted. These Page tokens have no expiry date. New Pages are linked to your
   first niche.

**Which niche a Page posts for.** Under **Connected Facebook Pages**, each Page has a
**Posts for** row with your niches: click one to have the Page post that niche's drafts
(click it again to clear). A niche posts to one Page. The Overview's niche list shows each
niche's Page, or a **Choose a Page** button that opens this screen.

**Post options per niche.** Below the Pages, pick a niche and set:

| Option | What it does |
| --- | --- |
| Source line label | The text before outlet names on cards and in the sources comment, such as `Sources:`. |
| Default hashtags, Max hashtags | Hashtags added to posts, and the most a post may carry. Ideas built from the niche's name and keywords appear under the field; click one to add or remove it. |
| Source links in first comment | Puts article links in the first comment instead of the caption, which Facebook tends to show to more people. |

Click **Save Post Options**.

**By hand.** Under **Or Paste a Token by Hand** you can paste either a Page token (connects
that Page) or a user token (connects every Page you manage, extended first if your app is
saved).

A Page token can still stop working if you change your Facebook password, lose your admin
role on the Page, or remove the app. Use **Check Token** to test it at any time; if it fails,
run step 3 again.

## 5. Design your cards

Open **Brand Studio** and pick a niche.

- **Post Type:** Branded card (headline over the story's photo, recommended), Source photo,
  Link preview, or Text only.
- **Card Layout:** size (square, portrait or wide), the brand name shown on the card, an
  optional logo file and the headline size.
- **Card Font:** by default Bengali uses UN Bangla (for the whole headline, even when it
  mixes in English words) and other languages use the bundled Noto fonts. To change it, type
  a font name and click **Use Installed Font** for one on this PC, or **Get from Google
  Fonts** to download any font from fonts.google.com for free. **Use Default** goes back.
- **Colours:** headline, brand name, the two bars under the photo and the divider line. Use
  hex values such as `#facc15`.

Click **Render Preview** to see a card made from your newest draft (or a sample headline),
then **Save Branding**. New posts use the saved design.

## 6. Daily use: find, write, review, publish

1. **Search Now** (Overview or Niches & Feeds) fetches new stories. Saved articles appear in
   the **Article Library**, which you can search; more load as you scroll down.
   The niche buttons above the list show one niche's stories, with a count. **Newest** sorts
   by publish date, **Newly Found** by when Syndicate saved them; a search switches to
   Newly Found and adds stories as it saves them. When it ends, the message at the top names
   any search term Google News has no stories for (romanised Bengali such as
   "niyog banijya" usually finds nothing; write it in Bengali). Each card shows the
   story's photo and the first lines of text. Click anywhere on a card (or **Read
   Article**) to open the full story inside that card, with its photo, paragraphs,
   subheadings, lists and quotes; click again or **Close Article** to fold it. Stories
   saved with only a headline, or by an older version as one block of text, are read
   again automatically when you open them; **Read Again** does it on demand.
   - **Copy Link** copies the story's address; **Copy Article** copies its headline, text
     and source link.
   - **Remove** takes a story out of the library and out of drafting (useful for pages that
     only say "Access Denied"). The next search does not save it again.
   - **Block Site** stops stories from that news site, for one of the story's niches or
     for all niches. Blocks are listed under **Blocked News Sites** on the niche.
2. **Write Drafts** (Overview or Post Review) asks the AI to write posts for new stories.
3. In **Post Review**, click a draft in the queue:
   - Edit the **Headline** (used on the card) and **Caption**, then **Save Changes**.
   - **Preview Card** shows exactly the card that would be posted.
   - **Approve** queues the draft for the next posting slot. **Publish Now** posts an
     approved draft immediately. **Reject** removes it from the queue.
4. Failed drafts are marked in red with Facebook's error. Syndicate retries a failed post up
   to three times; after that, fix the cause (often the token) and click **Approve Again**.

<p align="center">
  <img src="screenshots/review.png" width="760" alt="Post Review" />
</p>

## 7. Automation

On **Settings**, **Automation → Turn On** makes Syndicate, every few minutes:

- search for new stories,
- add newly found outlets to posts that are already live,
- write drafts (if **Write drafts automatically** is on),
- post **approved** drafts one at a time, only inside your posting hours, with a minimum gap
  between posts and a daily cap.

Automation never posts anything you have not approved. Syndicate must be running for
automation to work. The **Settings** panels on the same screen control the timing; see the
[Settings Reference](SETTINGS.md).

## 8. Your data and backups

Everything is stored in one folder:

```
%LOCALAPPDATA%\syndicate\Syndicate\data
```

| Item | What it is |
| --- | --- |
| `syndicate.db` | All niches, articles, drafts, settings, encrypted keys and tokens |
| `vault.key` | The key that unlocks your encrypted AI keys and Page tokens |
| `media\` | Cached photos, rendered cards and previews |
| `logs\` | One log file per day, kept for 14 days. Keys and tokens are hidden |

To back up or move to another PC, copy the whole folder while Syndicate is closed. Keep
`vault.key` with the database: without it, stored keys and tokens cannot be decrypted and
must be added again. Keep backups private, because `vault.key` unlocks your secrets.

Advanced: set the `SYNDICATE_MASTER_KEY` environment variable to use your own vault key
instead of `vault.key`, or `SYNDICATE_DATA_DIR` to keep data in another folder.

## 9. Troubleshooting

If nothing below helps, use **Settings > Help and Feedback > Report a Problem**. It opens a
form on GitHub; nothing is sent until you submit it. **Open Logs Folder** shows the files to
attach. Look through a file first, because the form is public.

| Problem | What to do |
| --- | --- |
| Search finds nothing | Check the niche is **Active**, has active search terms, and that the language line under **Languages** lists at least one edition. Try a broader term. |
| Stories in other languages don't show up | Turn on **Also search in other languages**, check the term's translations under it, and add an AI key if they say "not translated yet". The status bar after Search Now says how many searches were skipped. |
| A term is searched in the wrong language | Click the language button next to the term and pick the right one. |
| Write Drafts does nothing | Add an AI key, or wait: all keys may be resting after a rate limit. The AI Providers screen shows each key's state. |
| Drafts are in the wrong language | Check **Post in** on the niche. |
| "No local Microsoft Edge or Google Chrome" | Install Edge or Chrome, or set **Browser for cards** in Settings to the browser's `.exe`. |
| Card text shows boxes | Syndicate bundles fonts for Latin, Greek, Cyrillic, Bengali, Devanagari, Arabic and Tamil. Other scripts (Chinese, Japanese, Korean, Thai, Hebrew, Telugu and others) use the fonts Windows has; if one shows boxes, pick a Google Font that covers it, such as Noto Sans SC, in Brand Studio > Card Font. |
| Publishing fails with error 190 | The Page token is invalid or expired. Get a new one (section 4) and connect again. |
| Publishing fails with error 200 or 10 | The token is missing a permission. Generate it again with all four permissions in section 4. |
| Nothing posts automatically | Automation must be on, Syndicate must be running, the time must be inside **Posting hours**, the daily cap not reached, and drafts must be **Approved**. The Overview shows the last automatic run. |
