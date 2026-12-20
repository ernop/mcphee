# personalized-spelling (Firefox)

Puts personalized-spelling on form inputs you have allowed, with optional
per-form hard submit blocking (merged from the retired `extension/` Guard
add-on in v0.3.0; phrase-level Viterbi bigrams and toggleable word-origin
overlay added in v0.4.0). Product description:
[docs/personalize-spelling-mcphee.md](../docs/personalize-spelling-mcphee.md).

## Build (required before first load)

The add-on must be self-contained, so copy the library and dictionaries in:

```sh
./personalize-spelling-mcphee/build.sh
```

## Load (temporary, for development)

1. Firefox → `about:debugging` → **This Firefox** → **Load Temporary Add-on…**
2. Pick `personalize-spelling-mcphee/manifest.json`.
3. Reload the add-on there after any change (this add-on lasts until Firefox restarts).

The toolbar icon is often hidden behind Firefox's puzzle-piece button. Open that menu, find **personalized-spelling**, and pin it.

If Firefox asks whether the add-on may access data for all websites, allow it — otherwise it cannot see the page you are on.

A local test page with a textarea and an x.com-shaped contenteditable
composer is `testbed.html`. Serve the repo (`python3 -m http.server` from
the repo root) and open `/personalize-spelling-mcphee/testbed.html`.

## Allow a form (this is what makes it active)

Nothing happens in a text box until you allow that box:

1. Open the site (or the testbed).
2. Click the **personalized-spelling** toolbar icon.
3. Click **Allow personalized-spelling on a form on this page**.
4. Click the text box you write in. A banner at the top of the page confirms it.

The suggestions panel **docks beside that form** (default). A **+** on the
form's side opens it; click again to shrink it to the small control.
Allow several boxes on one page — each gets its own **+**. Switching
that site to a side-of-window drawer is remembered per site.

Field text is unread until that field is allowed. Dictionary files load
only after this origin has at least one allowed field.

The popup provides **Enabled on \<host\>** to pause or resume checking on the
current site live without losing its allowed forms or submit guards, alongside
**Enabled on all sites**. Each allowed form row shows its CSS selector and live
status (`active`, `paused`, `duplicate`, or `not on page`).

## Guard a submit button (optional, per allowed form)

For any allowed form listed in the popup:

1. Click **block submit** on that form's row.
2. Click the submit / post button on the page.

Clicks on that button and Ctrl/Cmd+Enter inside the guarded form are blocked
in the capture phase whenever misspellings remain. A toast lists the
misspelled words with `+ dict` buttons. There is no override: fix the words
or add them to the dictionary. Click **remove guard** in the popup to stop
blocking that form.

## Personal dictionary and optional sync

The personal dictionary (`mcphee_dict`), ignored words (`mcphee_ignored`),
and not-rare words (`mcphee_notrare`) live in `storage.local`, shared across
all sites in this browser profile. Clicking **Sync** in the popup lets you
configure an optional self-hosted dictionary hub URL (using the library's
`options.remote` JSON contract).

## Notes

- Selectors prefer `data-testid` / `id` / `aria-label` and are resolved
  when the box appears, so SPA re-renders (a reply modal opening) pick it
  up.
- @handles, #hashtags, and URLs are exclusion zones (plain words joined by a
  period like `hello.teh` are not treated as domains).
- If a contenteditable highlight cannot be proven to sit on the analyzed
  word, highlighting hides (fail closed). The suggestions panel still
  lists the issues.
- Listed on addons.mozilla.org (public catalog):
  https://addons.mozilla.org/firefox/addon/personalized-spelling/
