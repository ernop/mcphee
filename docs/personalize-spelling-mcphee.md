# personalized-spelling

A Firefox add-on that puts personalized-spelling on form inputs you have
allowed — and on no others.

Motivating case: a reply composer in Firefox with egregious typos, no
warning at all, and still offering to submit.

## What it does

- You choose **certain form inputs on certain sites**. personalized-spelling
  is not watching the web. It may see and know about a form only after you
  allow that form.
- Once you opt in, that form gets the **regular personalized-spelling
  spellcheck** — the same checks, the same one-click fixes, the same
  personal dictionary. Nothing else about the site changes.
- Optionally, for any allowed form, you can attach a **hard submit guard**
  from the popup (`block submit` → click the submit/post button). While a
  guard is active on that form, clicking the guarded button or pressing
  Ctrl/Cmd+Enter refuses submission if misspellings remain; fix the words
  or click `+ dict` in the toast to unblock. No override, no escape hatch.
- It docks beside the form you allowed (the default). A little **+** on
  that form's side opens the suggestions; click again to make it small
  on the side. Several allowed forms on one page each have their own
  **+**. You can switch that site to a side-of-window sidebar instead;
  personalized-spelling remembers the choice per site.
- It does personalized-spelling's **traditional highlighting** on the words
  in the form.

Allow a form from the toolbar icon on that page. Attach or remove a submit
guard, or remove an allowed form, the same way. A per-site switch pauses
checking on the current site, and a global switch pauses checking everywhere,
both without forgetting which forms you allowed.

The personal dictionary is shared across all sites in this browser, and an
optional Sync setting in the popup can sync it with a self-hosted dictionary
hub.

## Toolbar and on-page wording

These strings are used as the add-on's visible text:

- Add-on name: `personalized-spelling`
- Allow a form: **Allow personalized-spelling on a form on this page**
- While choosing a form: **Click the form input personalized-spelling may see (Esc cancels)**
- After allowing: **Allowed — personalized-spelling will check this form.**
- Attach submit guard (per allowed form): **block submit** / **remove guard**
- While choosing a submit button: **Click the submit / post button to block when this form has misspellings (Esc cancels)**
- Empty list: **No forms on this page are allowed yet.**
- Privacy line: **Only forms you allow are seen or checked. Ctrl+Space opens word-origin synonyms.**
- Per-site switch: **Enabled on \<host\>**
- Global switch: **Enabled on all sites**
- Optional sync toggle: **Sync** / **Dictionary hub URL (optional)**
