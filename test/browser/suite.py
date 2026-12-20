"""Real-browser suite (Playwright + demo.html): the things the Node tests
cannot see — overlay visibility, wrap-parity integrity, wrap points at
fractional widths, hover highlighting, panel section order, in-progress-word
hiding, panel navigation, Control-tap correction, first-suggestion alignment,
suggestion acceptance, and an integrity check that never moves the page
(Chromium and Firefox).

Geometry is never asserted with pixel math on marks. The library's own
integrity self-check is the primary oracle: if the overlay stays visible,
content and wrap parity held; if it hides itself or warns, the test fails.
One exception, because the self-check is provably blind to it: wrap-point
divergence that keeps the line count unchanged. That is asserted by
comparing which characters land on which line against a reference mirror
sized at the textarea's exact fractional width (see WRAP_POINT_JS).

Run: python test/browser/suite.py
Requires: pip install playwright && playwright install chromium firefox
Optional: a prod_bodies.json beside this file ([{"id":..,"body":".."}]) adds
real article bodies to the content matrix. It is never committed.
"""
import functools
import http.server
import json
import os
import threading

from playwright.sync_api import sync_playwright

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
PORT = 8763
FAILURES = 0


def ok(cond, label):
    global FAILURES
    print(("ok    " if cond else "FAIL  ") + label)
    if not cond:
        FAILURES += 1


def serve():
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=ROOT)
    handler.log_message = lambda *a, **k: None
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd


# Compares the backdrop's wrap points (which characters land on which line)
# against a reference mirror sized at the textarea's exact fractional width.
# The reference carries no marks, so it also verifies that mark elements do
# not perturb line breaking. Also builds a second mirror sized the way the
# overlay was sized before v3.9.1 (integer clientWidth): its diff count shows
# whether the current width would have diverged under the old sizing.
WRAP_POINT_JS = """() => {
    const ta = document.querySelector('.mcphee-textarea');
    const backdrop = document.querySelector('.mcphee-backdrop');
    const cs = getComputedStyle(ta);

    function lineTexts(el) {
        const lines = []; let curY = null, cur = '';
        const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
        let node;
        while ((node = walker.nextNode())) {
            const s = node.nodeValue;
            for (let i = 0; i < s.length; i++) {
                const r = document.createRange();
                r.setStart(node, i); r.setEnd(node, i + 1);
                const y = Math.round(r.getBoundingClientRect().top);
                if (curY === null) curY = y;
                if (Math.abs(y - curY) > 2) { lines.push(cur); cur = ''; curY = y; }
                cur += s[i];
            }
        }
        if (cur) lines.push(cur);
        return lines;
    }

    function makeMirror(widthPx) {
        const d = document.createElement('div');
        for (const p of ['fontFamily','fontSize','fontWeight','fontStyle',
            'letterSpacing','lineHeight','textTransform','wordSpacing','textIndent',
            'whiteSpace','overflowWrap','wordBreak','tabSize','direction',
            'paddingTop','paddingRight','paddingBottom','paddingLeft',
            'borderTopWidth','borderRightWidth','borderBottomWidth',
            'borderLeftWidth']) d.style[p] = cs[p];
        d.style.whiteSpace = 'pre-wrap';
        d.style.overflowWrap = 'break-word';
        d.style.boxSizing = 'border-box';
        d.style.borderStyle = 'solid';
        d.style.borderColor = 'transparent';
        d.style.position = 'absolute';
        d.style.visibility = 'hidden';
        d.style.width = widthPx + 'px';
        d.textContent = ta.value + '\\n';
        document.body.appendChild(d);
        return d;
    }

    const bl = parseFloat(cs.borderLeftWidth) || 0;
    const br = parseFloat(cs.borderRightWidth) || 0;
    const ref = makeMirror(ta.getBoundingClientRect().width);
    const rounded = makeMirror(ta.clientWidth + bl + br);
    const refLines = lineTexts(ref);
    const roundedLines = lineTexts(rounded);
    const bdLines = lineTexts(backdrop);
    ref.remove();
    rounded.remove();

    function diffLines(a, b) {
        const out = [];
        for (let i = 0; i < Math.max(a.length, b.length); i++) {
            if (a[i] !== b[i]) out.push(i);
        }
        return out;
    }
    const diffs = diffLines(refLines, bdLines);
    return {
        diffCount: diffs.length,
        roundedDiffCount: diffLines(refLines, roundedLines).length,
        firstDiff: diffs.length ? {
            line: diffs[0],
            reference: refLines[diffs[0]],
            backdrop: bdLines[diffs[0]],
        } : null,
    };
}"""

# Chooses a host width that plants a word boundary INSIDE the clientWidth
# rounding gap: the first line's word prefix is measured at full precision,
# then the width is set so the prefix fits the true fractional client width
# but not the integer-rounded one. Deterministic by construction — no
# scanning for an unlucky width, no font assumptions.
AIM_JS = """() => {
    const ta = document.querySelector('.mcphee-textarea');
    const cs = getComputedStyle(ta);
    // The probe is styled with the same property list the mirror uses, so
    // its measured width is the width the mirror will lay the text out at —
    // sub-pixel identical, no shorthand approximations.
    const probe = document.createElement('div');
    for (const p of ['fontFamily','fontSize','fontWeight','fontStyle',
        'letterSpacing','lineHeight','textTransform','wordSpacing','textIndent',
        'wordBreak','tabSize','direction']) probe.style[p] = cs[p];
    probe.style.whiteSpace = 'pre';
    probe.style.position = 'absolute';
    probe.style.visibility = 'hidden';
    document.body.appendChild(probe);

    const padL = parseFloat(cs.paddingLeft) || 0;
    const padR = parseFloat(cs.paddingRight) || 0;
    const bl = parseFloat(cs.borderLeftWidth) || 0;
    const br = parseFloat(cs.borderRightWidth) || 0;

    // Walk successive word prefixes (starting near a 450px line) until one
    // measures a client width whose fraction sits inside (0.03, 0.27). For
    // that prefix, client = floor + 0.3 means: the exact fractional content
    // width fits the prefix, while the integer-rounded clientWidth does not
    // — the wrap point sits inside the rounding gap by construction.
    // Returned as the CSS width to set on the TEXTAREA itself, converted
    // for its box-sizing (the demo textarea is content-box).
    const words = ta.value.split(' ');
    let prefix = words[0];
    for (let i = 1; i < words.length; i++) {
        prefix += ' ' + words[i];
        probe.textContent = prefix;
        const P = probe.getBoundingClientRect().width;
        if (P < 450) continue;
        const f = (P + padL + padR) % 1;
        if (f > 0.03 && f < 0.27) {
            probe.remove();
            const client = Math.floor(P + padL + padR) + 0.3;
            return cs.boxSizing === 'border-box'
                ? client + bl + br
                : client - padL - padR;
        }
    }
    probe.remove();
    return null;
}"""


def overlay_state(page):
    return page.evaluate("""() => {
        const backdrop = document.querySelector(".mcphee-backdrop");
        return {
            visibility: backdrop ? getComputedStyle(backdrop).visibility : null,
            marks: backdrop ? backdrop.querySelectorAll("mark").length : 0,
        };
    }""")


def set_text_and_settle(page, body):
    # fill() fires real input events, like typing; the overlay AND the panel
    # both react. (A bare .value write only reaches the overlay's poll.)
    page.fill(".mcphee-textarea", body)
    page.wait_for_timeout(1800)  # 700ms poll + render + one self-repair round


# Scrolls the page so the view's bottom edge sits `below` px past the
# textarea's bottom edge (negative: above it), blurs the textarea, and
# returns a click point on a visible line of it. The click focuses the
# textarea and moves the caret to another word, so the overlay renders and
# runs its integrity check.
AIM_CLICK_JS = """async below => {
    const ta = document.querySelector('.mcphee-textarea');
    ta.blur();
    const rect = ta.getBoundingClientRect();
    const wanted = Math.round(rect.bottom + scrollY - innerHeight + below);
    window.scrollTo(0, wanted);
    await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
    const now = ta.getBoundingClientRect();
    return {
        wanted, y0: Math.round(scrollY),
        x: now.left + now.width / 2,
        y: Math.min(innerHeight / 2, now.bottom - 100),
    };
}"""

COUNT_RENDERS_JS = """() => {
    window.__renders = 0;
    window.__renderObserver = new MutationObserver(() => { window.__renders++; });
    window.__renderObserver.observe(document.querySelector('.mcphee-backdrop'), { childList: true });
}"""

READ_RENDERS_JS = """() => {
    window.__renderObserver.disconnect();
    return { y1: Math.round(scrollY), renders: window.__renders };
}"""


# The integrity check collapses the textarea to measure its content height.
# These checks cover what that measurement must not do, in both engines:
# before 3.12.2 Firefox clamped the page's scroll position on every check
# while the view reached past the textarea's bottom edge, so clicking into
# the lower part of a tall textarea jumped the page up.
def measurement_checks(p, engine):
    browser = getattr(p, engine).launch()
    page = browser.new_page(viewport={"width": 1280, "height": 800})
    warnings = []
    page.on("console", lambda m: warnings.append(m.text) if m.type in ("warning", "error") else None)
    page.goto(f"http://127.0.0.1:{PORT}/demo.html")
    page.wait_for_selector(".mcphee-panel-item", timeout=15000)
    page.wait_for_timeout(800)

    # A textarea as tall as its text, as an auto-growing host makes it, so
    # the page scrolls instead of the textarea.
    page.evaluate("""() => {
        const ta = document.querySelector('.mcphee-textarea');
        ta.value = Array.from({ length: 60 }, (_, i) =>
            `Line ${i + 1}: the river ran past the old mill and the town was quiet that day.`).join('\\n');
        ta.style.height = '0px';
        ta.style.height = (ta.scrollHeight + 40) + 'px';
        ta.dispatchEvent(new Event('input', { bubbles: true }));
    }""")
    page.wait_for_timeout(1500)
    for label, below in (("the view inside the textarea", -300),
                         ("the view past the textarea's bottom edge", 200)):
        aim = page.evaluate(AIM_CLICK_JS, below)
        ok(aim["y0"] == aim["wanted"],
           f"{engine}: the page scrolls to {label} ({aim['y0']} of {aim['wanted']})")
        page.evaluate(COUNT_RENDERS_JS)
        page.mouse.click(aim["x"], aim["y"])
        page.wait_for_timeout(400)
        res = page.evaluate(READ_RENDERS_JS)
        ok(res["renders"] > 0, f"{engine}: clicking another word re-renders the overlay ({label})")
        ok(res["y1"] == aim["y0"],
           f"{engine}: the integrity check does not move the page with {label} "
           f"(moved {res['y1'] - aim['y0']}px)")
    ok(not any("integrity" in w for w in warnings), f"{engine}: no integrity warnings in a tall textarea")

    # A flex host that grows the textarea: height:0 alone does not collapse
    # a flex-grown textarea, so the measurement read its box, not its text.
    page.evaluate("document.querySelector('.mcphee-textarea').style.height = ''")
    flex = page.add_style_tag(content=
        ".mcphee-host { display: flex; flex-direction: column; height: 420px; }"
        " .mcphee-textarea { flex: 1 1 auto; height: auto; }")
    warnings.clear()
    set_text_and_settle(page, "the quick brown fox jumps over teh lazy dog.")
    st = overlay_state(page)
    ok(st["visibility"] == "visible" and not any("integrity" in w for w in warnings),
       f"{engine}: integrity holds in a flex host that grows the textarea")
    flex.evaluate("e => e.remove()")

    # An empty textarea shows its placeholder, which the backdrop does not
    # render; that is not a misaligned mark.
    page.evaluate("""() => {
        document.querySelector('.mcphee-textarea').placeholder =
            'Describe the scene in as much detail as you like. '.repeat(12);
    }""")
    warnings.clear()
    set_text_and_settle(page, "")
    st = overlay_state(page)
    ok(st["visibility"] == "visible" and not any("integrity" in w for w in warnings),
       f"{engine}: an empty textarea with a long placeholder passes the integrity check")
    browser.close()


def content_matrix():
    cases = [
        ("emoji + CJK", "The fox 🦊 jumped over 日本語のテキスト and kept going. " * 40),
        ("long unbroken line", "x" * 5000 + " teh end."),
        ("tabs and indentation", ("\tindented code line\n    four-space line\nnormal teh line\n") * 50),
        ("many blank lines", ("word\n\n\n\n" * 200) + "final teh."),
        ("unusual separators", "line one.\u2028odd separators\u00a0nbsp teh here. " * 30),
    ]
    prod = os.path.join(os.path.dirname(__file__), "prod_bodies.json")
    if os.path.exists(prod):
        with open(prod, encoding="utf-8") as f:
            for c in json.load(f):
                cases.insert(0, (f"local body {c['id']} ({len(c['body'])} chars)", c["body"]))
    return cases


def main():
    httpd = serve()
    warnings = []
    with sync_playwright() as p:
        browser = p.chromium.launch()
        page = browser.new_page()
        page.on("console", lambda m: warnings.append(m.text) if m.type in ("warning", "error") else None)
        page.goto(f"http://127.0.0.1:{PORT}/demo.html")
        page.wait_for_selector(".mcphee-panel-item", timeout=15000)
        page.wait_for_timeout(1200)

        # --- overlay basics ---
        st = overlay_state(page)
        ok(st["visibility"] == "visible", "overlay visible on load")
        ok(st["marks"] > 0, "marks rendered")
        ok(not any("integrity" in w for w in warnings), "no integrity warnings on load")

        # --- marks actually PAINT: every category mark has a non-transparent
        # computed background (classes and geometry alone once passed while a
        # specificity bug blanked every color) ---
        paint = page.evaluate("""() => {
            const bad = [];
            document.querySelectorAll(".mcphee-backdrop mark").forEach(m => {
                const bg = getComputedStyle(m).backgroundColor;
                if (bg === "rgba(0, 0, 0, 0)" || bg === "transparent") bad.push(m.className);
            });
            return bad.slice(0, 5);
        }""")
        ok(len(paint) == 0, f"every mark paints a visible background ({paint})")

        # --- hover highlight: solid color change, instant on/off, no motion ---
        page.locator(".mcphee-panel-item").first.hover()
        page.wait_for_timeout(150)
        hov = page.evaluate("""() => {
            const marks = document.querySelectorAll(".mcphee-mark-hover");
            const cs = marks[0] ? getComputedStyle(marks[0]) : null;
            return {
                count: marks.length,
                background: cs ? cs.backgroundColor : null,
                animation: cs ? cs.animationName : null,
                transition: cs ? cs.transitionDuration : null,
            };
        }""")
        ok(hov["count"] >= 1, "hovering a row highlights its mark(s)")
        ok(hov["background"] == "rgb(255, 176, 32)",
           f"hover paints the solid amber background ({hov['background']})")
        ok(hov["animation"] == "none", f"no animation on the hover highlight ({hov['animation']})")
        ok(hov["transition"] in ("0s", None) or all(t.strip() == "0s" for t in (hov["transition"] or "").split(",")),
           f"no transition on the hover highlight ({hov['transition']})")
        page.mouse.move(0, 0)
        page.wait_for_timeout(150)
        ok(page.evaluate("document.querySelectorAll('.mcphee-mark-hover').length") == 0,
           "leaving the row clears the highlight instantly")

        # --- repeat rows highlight EVERY occurrence at once ---
        repeat_row = page.locator(
            ".mcphee-panel-item:has(.mcphee-panel-word-obscure), "
            ".mcphee-panel-item:has(.mcphee-panel-word-echo)").first
        repeat_row.hover()
        page.wait_for_timeout(150)
        ok(page.evaluate("document.querySelectorAll('.mcphee-mark-hover').length") >= 2,
           "hovering a repeat row highlights both/all uses")
        page.mouse.move(0, 0)

        # --- "not rare" permanently exempts a frequency-list gap ---
        obscure_rows = page.locator(".mcphee-panel-item:has(.mcphee-panel-word-obscure)")
        before = obscure_rows.count()
        if before:
            obscure_rows.first.locator("button", has_text="not rare").click()
            page.wait_for_timeout(400)
            ok(obscure_rows.count() < before, "'not rare' removes the obscure row")
        else:
            ok(False, "demo has an obscure row to mark not rare")

        # --- panel section order: one color block per issue type ---
        order = page.evaluate("""() => {
            const rank = { misspelled: 0, unknown: 1, culture: 2, echo: 3,
                           obscure: 4, capitalization: 5, punctuation: 6, caps: 7, doublespace: 8 };
            const rows = [...document.querySelectorAll(".mcphee-panel-item .mcphee-panel-word")];
            return rows.map(w => {
                const cls = [...w.classList].find(c => c.startsWith("mcphee-panel-word-"));
                return rank[cls ? cls.replace("mcphee-panel-word-", "") : ""] ?? -1;
            });
        }""")
        ok(all(a <= b for a, b in zip(order, order[1:])),
           f"panel rows grouped by section, never interleaved (ranks {order})")

        # --- phrase echo uses full, correctly aligned spans ---
        set_text_and_settle(page, "I do not care at all whether this works at all today.")
        phrase_row = page.locator(".mcphee-panel-word-echo", has_text="at all").first
        ok(phrase_row.count() == 1, "repeated phrase gets one panel row")
        phrase_marks = page.evaluate("""() =>
            [...document.querySelectorAll(".mcphee-mark-echo")]
                .map(m => m.textContent)
                .filter(t => t === "at all")
        """)
        ok(len(phrase_marks) == 2, "both full phrase spans are marked")
        phrase_row.locator("..").locator("..").hover()
        page.wait_for_timeout(150)
        ok(page.evaluate("document.querySelectorAll('.mcphee-mark-hover').length") == 2,
           "hovering a phrase row highlights both full phrases")
        page.mouse.move(0, 0)

        # --- host-page mark styling must not perturb wrap parity ---
        # (Bootstrap's reboot pads `mark`; with hundreds of marks the drift
        # once compounded into extra wraps and the overlay fail-closed.)
        page.add_style_tag(content="mark { padding: 0 0.1875em; border: 1px solid red; }")
        warnings.clear()
        set_text_and_settle(page, "Thsi is a wierd littel sentence with teh errors. " * 120)
        st = overlay_state(page)
        ok(st["visibility"] == "visible" and not any("integrity" in w for w in warnings),
           "overlay survives host-page mark styling on many-mark content")

        # --- content matrix: integrity must hold on every body ---
        for name, body in content_matrix():
            warnings.clear()
            set_text_and_settle(page, body)
            st = overlay_state(page)
            ok(st["visibility"] == "visible" and not any("integrity" in w for w in warnings),
               f"integrity holds: {name}")

        # --- wrap-point parity at fractional widths ---
        # The integrity self-check compares scrollHeights, which is blind to
        # a divergence that moves one word to the next line without changing
        # the line count (the v3.9.1 sub-pixel width bug did exactly this:
        # the backdrop was sized from integer-rounded clientWidth while the
        # textarea wrapped at its true fractional width, and every mark
        # below the flipped wrap point displayed shifted by one word). So
        # wrap points are checked directly: which words land on which line,
        # backdrop vs a reference mirror sized at the textarea's exact
        # fractional width.
        prose = ("the quick brown fox jumps over the lazy dog while teh "
                 "narrator keeps describing scenery, weather, altitude and "
                 "vegetation in long meandering sentences that wrap across "
                 "many lines. every additional clause nudges the wrap points "
                 "around, and a word boundary occasionally lands within a "
                 "fraction of a pixel of the edge, which is exactly the "
                 "situation this matrix exists to exercise. wierd spellings "
                 "and repeated repeated words give the overlay marks to "
                 "render, since marks themselves must never perturb where "
                 "any line breaks.")
        # A proportional font is required here: the demo's monospace has
        # integer character advances, so line widths never carry a fraction
        # and the rounding gap contains no word boundary to catch. (This is
        # also why the bug never surfaced in the demo — it was found in a
        # host app with a 22px proportional font.) The font swap is picked
        # up by the overlay's self-repair on the next render.
        page.add_style_tag(content=
            ".mcphee-textarea { font: 22px/1.4 system-ui, sans-serif !important; }")
        warnings.clear()
        set_text_and_settle(page, prose)
        for tenth in (1, 3, 5, 7, 9):
            page.add_style_tag(
                content=f".mcphee-host {{ width: {697 + tenth / 10}px !important; }}")
            page.wait_for_timeout(300)  # ResizeObserver -> syncGeometry
            res = page.evaluate(WRAP_POINT_JS)
            st = overlay_state(page)
            ok(st["visibility"] == "visible" and res["diffCount"] == 0
               and not any("integrity" in w for w in warnings),
               f"wrap points match the textarea's exact width at 697.{tenth}px "
               f"(diverging lines: {res['diffCount']}, first: {res['firstDiff']})")
        # The aimed case: a word boundary planted inside the rounding gap.
        aimed = page.evaluate(AIM_JS)
        ok(aimed is not None, "found a word prefix with a usable width fraction")
        page.add_style_tag(
            content=f".mcphee-textarea {{ width: {aimed}px !important; }}")
        page.wait_for_timeout(300)
        res = page.evaluate(WRAP_POINT_JS)
        ok(res["roundedDiffCount"] > 0,
           f"canary at {aimed:.3f}px: integer-rounded sizing diverges here, "
           f"so this case has teeth ({res['roundedDiffCount']} lines)")
        ok(res["diffCount"] == 0,
           f"wrap points survive a word boundary inside the clientWidth "
           f"rounding gap (diverging lines: {res['diffCount']}, "
           f"first: {res['firstDiff']})")
        page.add_style_tag(content=".mcphee-host { width: 100% !important; }")
        page.add_style_tag(content=
            ".mcphee-textarea { width: 100% !important;"
            " font: 15px/1.5 monospace !important; }")

        # --- a render that throws fails closed, then recovers ---
        # The state audit found lastRendered was assigned before the render:
        # an analyzer exception left stale marks visible AND believed-current,
        # so even the poll never repaired them. Now a render that does not
        # complete is an integrity failure: the overlay hides, and the poll
        # retries until a full render verifies again.
        crash = page.evaluate("""async () => {
            const m = await McPhee.create({
                affUrl: "vendor/typo/en_US.aff",
                dicUrl: "vendor/typo/en_US.dic",
                freqUrl: "vendor/wordfreq/en-30k.txt",
            });
            const ta = document.createElement("textarea");
            document.body.appendChild(ta);
            ta.value = "first teh text";
            const ctl = m.attach(ta);
            const backdrop = ta.closest(".mcphee-host").querySelector(".mcphee-backdrop");
            const visibleBefore = getComputedStyle(backdrop).visibility;
            const marksBefore = backdrop.querySelectorAll("mark").length;
            m.renderHtml = () => { throw new Error("injected analyzer crash"); };
            ta.value = "second wierd text";
            ta.dispatchEvent(new Event("input", { bubbles: true }));
            const visibleDuring = getComputedStyle(backdrop).visibility;
            delete m.renderHtml;
            await new Promise(r => setTimeout(r, 1600));  // > one 700ms poll
            const visibleAfter = getComputedStyle(backdrop).visibility;
            const parityAfter = backdrop.textContent === ta.value + "\\n";
            ctl.detach();
            ta.remove();
            return { visibleBefore, marksBefore, visibleDuring, visibleAfter, parityAfter };
        }""")
        ok(crash["visibleBefore"] == "visible" and crash["marksBefore"] > 0,
           "crash test baseline: overlay visible with marks")
        ok(crash["visibleDuring"] == "hidden",
           f"a throwing render hides the overlay instead of showing stale marks "
           f"({crash['visibleDuring']})")
        ok(crash["visibleAfter"] == "visible" and crash["parityAfter"],
           f"the poll re-renders and re-verifies once the analyzer heals "
           f"(visibility {crash['visibleAfter']}, parity {crash['parityAfter']})")
        warnings.clear()  # the injected crash legitimately warned once

        # --- the word being typed is not marked misspelled ---
        set_text_and_settle(page, "teh cat ran.")
        page.evaluate("""() => {
            const ta = document.querySelector('.mcphee-textarea');
            ta.focus();
            ta.setSelectionRange(3, 3);
        }""")
        page.wait_for_timeout(900)
        in_word = page.evaluate("""() => {
            const marks = [...document.querySelectorAll('.mcphee-backdrop .mcphee-mark-misspelled')];
            return {
                values: marks.map(m => m.textContent),
                panelHasTeh: [...document.querySelectorAll('.mcphee-panel-word-misspelled')]
                    .some(w => w.textContent.replace(/\\s.*/, '') === 'teh'),
            };
        }""")
        ok("teh" not in in_word["values"],
           f"in-progress teh is not overlay-marked ({in_word['values']})")
        ok(not in_word["panelHasTeh"], "in-progress teh is not in the panel")
        page.evaluate("""() => {
            const ta = document.querySelector('.mcphee-textarea');
            ta.setSelectionRange(ta.value.length, ta.value.length);
        }""")
        page.wait_for_timeout(900)
        left_word = page.evaluate("""() =>
            [...document.querySelectorAll('.mcphee-backdrop .mcphee-mark-misspelled')]
                .map(m => m.textContent)
        """)
        ok("teh" in left_word, f"teh is marked once the caret leaves it ({left_word})")

        # --- panel navigation: hover only highlights; a click selects the word
        # and centers it, and the view stays there with the word's mark and row
        # through the re-render that follows (rows rebuild under the pointer) ---
        filler = "The river ran past the old mill and the town was quiet that day."
        typos = {4: "recieve", 16: "definately", 28: "seperate", 39: "occured"}
        set_text_and_settle(page, "\n\n".join(
            f"{filler} We {typos[i]} it." if i in typos else filler for i in range(42)))
        misspelled_rows = page.locator(".mcphee-panel-item:has(.mcphee-panel-word-misspelled)")
        ta_box = page.locator(".mcphee-textarea").bounding_box()

        def park_in_text():
            page.evaluate("""() => {
                const ta = document.querySelector('.mcphee-textarea');
                ta.blur();
                ta.setSelectionRange(0, 0);
                ta.scrollTop = 0;
                window.scrollTo(0, 0);
            }""")
            page.mouse.move(ta_box["x"] + 40, ta_box["y"] + 40)
            page.wait_for_timeout(300)

        def nav_state():
            return page.evaluate("""() => {
                const ta = document.querySelector('.mcphee-textarea');
                const backdrop = document.querySelector('.mcphee-backdrop');
                const walker = document.createTreeWalker(backdrop, NodeFilter.SHOW_TEXT);
                let node, remaining = ta.selectionStart, y = null;
                while ((node = walker.nextNode())) {
                    if (remaining <= node.nodeValue.length) {
                        const r = document.createRange();
                        r.setStart(node, remaining);
                        r.collapse(true);
                        y = r.getBoundingClientRect().top - backdrop.getBoundingClientRect().top
                            + backdrop.scrollTop - ta.scrollTop;
                        break;
                    }
                    remaining -= node.nodeValue.length;
                }
                return {
                    top: ta.scrollTop,
                    selected: ta.value.slice(ta.selectionStart, ta.selectionEnd),
                    y: y, half: ta.clientHeight / 2,
                    visible: y !== null && y >= 0 && y <= ta.clientHeight - 10,
                    marked: !!backdrop.querySelector('mark[data-start="' + ta.selectionStart + '"]'),
                    pageY: window.scrollY,
                };
            }""")

        park_in_text()
        ok(misspelled_rows.count() == 4, f"four misspelling rows ({misspelled_rows.count()})")
        for i in range(misspelled_rows.count()):
            misspelled_rows.nth(i).hover()
            page.wait_for_timeout(120)
        ok(nav_state()["top"] == 0, "hovering rows never scrolls the text")

        park_in_text()
        misspelled_rows.nth(2).locator(".mcphee-panel-word").click()
        page.wait_for_timeout(100)
        first = nav_state()
        page.wait_for_timeout(1500)  # caret debounce, panel re-render, overlay poll
        later = nav_state()
        ok(first["selected"] == "seperate" and first["visible"],
           f"clicking a row selects its word and brings it into view ({first})")
        ok(abs(first["y"] - first["half"]) <= 30, f"the clicked word is centered ({first['y']} vs {first['half']})")
        ok(later["top"] == first["top"] and later["selected"] == "seperate",
           f"the view stays on the clicked word after the panel re-renders ({first['top']} -> {later['top']})")
        ok(later["marked"], "the selected word keeps its mark")
        ok(any(t.startswith("seperate") for t in misspelled_rows.all_text_contents()),
           "the selected word keeps its panel row")
        ok(later["pageY"] == 0, f"navigating does not scroll the page ({later['pageY']})")

        park_in_text()
        page.locator(".mcphee-textarea").click(position={"x": 40, "y": 15})
        misspelled_rows.nth(1).hover()
        page.evaluate("document.querySelector('.mcphee-textarea').scrollTop = 0")
        page.keyboard.type("abc ", delay=40)
        page.wait_for_timeout(1500)  # the panel rebuilds under the resting pointer
        ok(nav_state()["top"] == 0, "typing with the pointer resting on the panel does not scroll the text")

        page.click("#toggle")
        park_in_text()
        misspelled_rows.nth(3).locator(".mcphee-panel-word").click()
        page.wait_for_timeout(300)
        off = nav_state()
        ok(off["selected"] == "occured" and off["visible"], f"navigation works with highlights off ({off})")
        page.click("#toggle")

        # --- Control tap: naive-correct nearest misspelling behind the caret ---
        set_text_and_settle(page, "The dog sat. teh cat ran.")
        page.locator(".mcphee-textarea").focus()
        page.keyboard.press("Control")
        page.wait_for_timeout(500)
        after_ctrl = page.evaluate("document.querySelector('.mcphee-textarea').value")
        ok("teh" not in after_ctrl and "the cat" in after_ctrl,
           f"Control tap corrected teh ({after_ctrl!r})")

        set_text_and_settle(page, "The dog sat. teh cat ran.")
        page.locator(".mcphee-textarea").focus()
        page.keyboard.press("ControlRight")
        page.wait_for_timeout(500)
        after_right = page.evaluate("document.querySelector('.mcphee-textarea').value")
        ok("teh" not in after_right and "the cat" in after_right,
           f"right Control tap corrected teh ({after_right!r})")

        set_text_and_settle(page, "The dog sat. teh cat ran.")
        page.locator(".mcphee-textarea").focus()
        after_ime = page.evaluate("""() => {
            const ta = document.querySelector('.mcphee-textarea');
            ta.focus();
            ta.setSelectionRange(ta.value.length, ta.value.length);
            const opts = { bubbles: true, cancelable: true };
            window.dispatchEvent(new KeyboardEvent('keydown', Object.assign({
                key: 'Control', code: 'ControlRight', location: 2, ctrlKey: true,
            }, opts)));
            window.dispatchEvent(new KeyboardEvent('keydown', Object.assign({
                key: 'Process', code: 'ControlRight', location: 2, ctrlKey: true,
            }, opts)));
            window.dispatchEvent(new KeyboardEvent('keyup', Object.assign({
                key: 'Control', code: 'ControlRight', location: 2, ctrlKey: false,
            }, opts)));
            return ta.value;
        }""")
        ok("teh" not in after_ime and "the cat" in after_ime,
           f"Control tap still applies when IME injects Process with physical Control code ({after_ime!r})")

        set_text_and_settle(page, "The dog sat. teh cat ran.")
        page.locator(".mcphee-textarea").focus()
        after_uncertain_ime = page.evaluate("""() => {
            const ta = document.querySelector('.mcphee-textarea');
            ta.focus();
            ta.setSelectionRange(ta.value.length, ta.value.length);
            const opts = { bubbles: true, cancelable: true };
            window.dispatchEvent(new KeyboardEvent('keydown', Object.assign({
                key: 'Control', code: 'ControlRight', location: 2, ctrlKey: true,
            }, opts)));
            window.dispatchEvent(new KeyboardEvent('keydown', Object.assign({
                key: 'Process', code: '', ctrlKey: true,
            }, opts)));
            window.dispatchEvent(new KeyboardEvent('keyup', Object.assign({
                key: 'Control', code: 'ControlRight', location: 2, ctrlKey: false,
            }, opts)));
            return ta.value;
        }""")
        ok(after_uncertain_ime == "The dog sat. teh cat ran.",
           f"uncertain IME Process without physical Control code cancels tap ({after_uncertain_ime!r})")

        set_text_and_settle(page, "The dog sat. teh cat ran.")
        page.locator(".mcphee-textarea").focus()
        after_chord = page.evaluate("""() => {
            const ta = document.querySelector('.mcphee-textarea');
            ta.focus();
            ta.setSelectionRange(ta.value.length, ta.value.length);
            const opts = { bubbles: true, cancelable: true };
            window.dispatchEvent(new KeyboardEvent('keydown', Object.assign({
                key: 'Control', code: 'ControlLeft', location: 1,
            }, opts)));
            window.dispatchEvent(new KeyboardEvent('keydown', Object.assign({
                key: 'x', code: 'KeyX',
            }, opts)));
            window.dispatchEvent(new KeyboardEvent('keyup', Object.assign({
                key: 'Control', code: 'ControlLeft', location: 1,
            }, opts)));
            return ta.value;
        }""")
        ok(after_chord == "The dog sat. teh cat ran.",
           f"a Control chord does not trigger the tap fixer ({after_chord!r})")

        set_text_and_settle(page, "i fi")
        page.locator(".mcphee-textarea").focus()
        page.keyboard.press("Control")
        page.wait_for_timeout(500)
        after_region = page.evaluate("document.querySelector('.mcphee-textarea').value")
        ok(after_region == "if I",
           f"Control tap rewrites i fi as the local pair if I ({after_region!r})")

        # --- Viterbi contextual Control-tap and spelling-only boundary ---
        for before_txt, want_txt, label in (
            ("I am going ot sleep.", "I am going to sleep.", "bigram context fixes 'going ot sleep'"),
            ("She went out ot town.", "She went out of town.", "bigram context fixes 'out ot town'"),
            ("We met inthemiddle of the road.", "We met in the middle of the road.", "Viterbi splits 'inthemiddle'"),
            ("He  walked in japanese style.", "He  walked in japanese style.", "Control tap stays spelling-only"),
        ):
            set_text_and_settle(page, before_txt)
            page.locator(".mcphee-textarea").focus()
            page.keyboard.press("Control")
            page.wait_for_timeout(500)
            got_txt = page.evaluate("document.querySelector('.mcphee-textarea').value")
            ok(got_txt == want_txt, f"Control tap: {label} ({got_txt!r})")

        # --- first suggestion buttons share a vertical line ---
        set_text_and_settle(page, "teh cat. wierd dog. recieve mail.")
        align = page.evaluate("""() => {
            const rows = [...document.querySelectorAll(
                '.mcphee-panel-item:has(.mcphee-panel-word-misspelled)')];
            const xs = rows.map(r => {
                const s = r.querySelector('.mcphee-panel-suggestion');
                return s ? Math.round(s.getBoundingClientRect().left) : null;
            }).filter(x => x !== null);
            if (xs.length < 2) return { ok: false, reason: 'need 2+ rows', xs };
            const spread = Math.max(...xs) - Math.min(...xs);
            return { ok: spread <= 1, spread, xs };
        }""")
        ok(align.get("ok"),
           f"first suggestion of each misspelled row aligns (spread {align.get('spread')}px, xs={align.get('xs')})")

        # --- accepting a suggestion keeps the overlay honest ---
        set_text_and_settle(page, "The dog sat. teh cat ran fast here.")
        rows_before = page.locator(".mcphee-panel-item").count()
        sugg = page.locator(".mcphee-panel-suggestion").first
        if sugg.count():
            warnings.clear()
            sugg.click()
            page.wait_for_timeout(1200)
            changed = page.evaluate("document.querySelector('.mcphee-textarea').value")
            ok("teh" not in changed, "suggestion click rewrites the text")
            ok(page.locator(".mcphee-panel-item").count() < rows_before, "acted-on row leaves the panel")
            ok(not any("integrity" in w for w in warnings), "no integrity warnings after acceptance")
        else:
            ok(False, "found a suggestion button to click")

        # --- caps block: characterize, apply all, undo/redo, review one by one ---
        def ta_value():
            return page.evaluate("document.querySelector('.mcphee-textarea').value")

        def caps_btn(line_selector, label):
            return page.locator(line_selector).locator("button", has_text=label).first

        mixed = "The dog sat.  the cat ran. Then it rained. So it goes."
        set_text_and_settle(page, mixed)
        ok(page.locator(".mcphee-caps").count() == 1, "caps block is shown")
        ok(page.locator(".mcphee-caps-verdict").inner_text() == "mixed",
           "mixed text reads as mixed")
        percents = page.locator(".mcphee-caps-style .mcphee-caps-percent").all_inner_texts()
        ok(percents == ["71%", "57%", "25%"], f"each style shows its match percent ({percents})")
        ok(page.locator(".mcphee-panel-word-caps").count() == 2,
           "the minority start and the minority gap each get a caps row")

        warnings.clear()
        caps_btn(".mcphee-caps-style:has-text('traditional')", "apply all").click()
        page.wait_for_timeout(600)
        ok(ta_value() == "The dog sat. The cat ran. Then it rained. So it goes.",
           f"apply all converts to traditional ({ta_value()!r})")
        ok(page.locator(".mcphee-caps-verdict").inner_text() == "consistent",
           "after apply all the text reads as consistent")
        caps_btn(".mcphee-caps-head", "undo").click()
        page.wait_for_timeout(600)
        ok(ta_value() == mixed, f"undo restores the original ({ta_value()!r})")
        caps_btn(".mcphee-caps-head", "redo").click()
        page.wait_for_timeout(600)
        ok(ta_value() == "The dog sat. The cat ran. Then it rained. So it goes.",
           "redo reapplies the conversion")
        ok(not any("integrity" in w for w in warnings), "no integrity warnings across caps edits")

        set_text_and_settle(page, "The dog sat. The cat ran. Then it rained.")
        caps_btn(".mcphee-caps-style:has-text('lcstyle')", "preview").click()
        page.wait_for_timeout(300)
        ok(page.locator(".mcphee-caps-change").count() == 3, "lcstyle preview lists every change")
        ok(ta_value() == "The dog sat. The cat ran. Then it rained.", "preview does not edit the text")
        page.locator(".mcphee-caps-change").nth(1).locator("button", has_text="skip").click()
        page.wait_for_timeout(300)
        ok(page.locator(".mcphee-caps-change").count() == 2, "a skipped change leaves the list")
        page.locator(".mcphee-caps-change").first.locator("button", has_text="apply").click()
        page.wait_for_timeout(600)
        ok(ta_value() == "the dog sat. The cat ran. Then it rained.",
           f"approving one change edits only that sentence start ({ta_value()!r})")
        ok(page.locator(".mcphee-caps-change").count() == 1, "the approved change leaves the list")
        caps_btn(".mcphee-caps-reviewhead", "apply all remaining").click()
        page.wait_for_timeout(600)
        ok(ta_value() == "the dog sat. The cat ran. then it rained.",
           f"apply all remaining keeps the skipped change unapplied ({ta_value()!r})")

        set_text_and_settle(page, "The dog sat. The cat ran. the bird flew. Then it rained.")
        caps_row = page.locator(".mcphee-panel-item:has(.mcphee-panel-word-caps)")
        ok(caps_row.count() == 1, "one caps departure row")
        caps_row.first.locator(".mcphee-panel-suggestion").click()
        page.wait_for_timeout(600)
        ok(ta_value() == "The dog sat. The cat ran. The bird flew. Then it rained.",
           f"the row's fix applies the majority form ({ta_value()!r})")

        # --- traditional (2 sp) global sentence-gap conversion + undo ---
        set_text_and_settle(page, "The dog sat. The cat ran. Then it rained.")
        caps_btn(".mcphee-caps-style:has-text('traditional (2 sp)')", "apply all").click()
        page.wait_for_timeout(500)
        ok(ta_value() == "The dog sat.  The cat ran.  Then it rained.",
           f"traditional (2 sp) converts sentence gaps to two spaces ({ta_value()!r})")
        caps_btn(".mcphee-caps-head", "undo").click()
        page.wait_for_timeout(500)
        ok(ta_value() == "The dog sat. The cat ran. Then it rained.",
           f"undo reverses traditional (2 sp) conversion ({ta_value()!r})")

        # --- issue-category filter bar ---
        set_text_and_settle(page, "teh cat sat in japanese style  today.")
        ok(page.locator(".mcphee-filter-bar").count() == 1, "category filter bar shows with 2+ issue categories")
        page.locator(".mcphee-filter-pill", has_text="spelling").click()
        page.wait_for_timeout(300)
        ok(page.locator(".mcphee-panel-word-misspelled").count() == 1
           and page.locator(".mcphee-panel-word-culture").count() == 0
           and page.locator(".mcphee-panel-word-doublespace").count() == 0,
           "spelling filter pill hides non-spelling rows")
        page.locator(".mcphee-filter-pill", has_text="all").click()
        page.wait_for_timeout(300)
        ok(page.locator(".mcphee-panel-word-misspelled").count() == 1
           and page.locator(".mcphee-panel-word-culture").count() == 1
           and page.locator(".mcphee-panel-word-doublespace").count() == 1,
           "all filter pill restores every category row")

        # --- word-origins block, toggleable overlay, family chips, Anglo-Saxon swap ---
        warnings.clear()
        set_text_and_settle(page, "The teh house will commence democracy to protect liberty.")
        ok(page.locator(".mcphee-origins").count() == 1, "origins block renders when originsUrl is loaded")
        ok("% Germanic" in page.locator(".mcphee-origins-summary").inner_text(),
           "origins summary reports Germanic share")
        ok(page.evaluate("document.querySelectorAll('.mcphee-backdrop .mcphee-mark-origin').length") == 0,
           "origin overlay marks stay off by default")

        page.locator(".mcphee-origins-toggle").click()
        page.wait_for_timeout(700)
        orig_marks = page.evaluate("""() => ({
            oe: document.querySelectorAll('.mcphee-backdrop .mcphee-mark-origin-oe').length,
            fr: document.querySelectorAll('.mcphee-backdrop .mcphee-mark-origin-fr').length,
            gr: document.querySelectorAll('.mcphee-backdrop .mcphee-mark-origin-gr').length,
            miss: [...document.querySelectorAll('.mcphee-backdrop .mcphee-mark-misspelled')].map(m => m.textContent),
            vis: getComputedStyle(document.querySelector('.mcphee-backdrop')).visibility,
        })""")
        ok(orig_marks["oe"] >= 2 and orig_marks["fr"] >= 2 and orig_marks["gr"] >= 1
           and "teh" in orig_marks["miss"] and orig_marks["vis"] == "visible"
           and not any("integrity" in w for w in warnings),
           f"origin overlay paints family marks without overwriting spelling marks ({orig_marks})")

        page.locator(".mcphee-origin-chip-fr").click()
        page.wait_for_timeout(500)
        fr_only = page.evaluate("""() => ({
            oe: document.querySelectorAll('.mcphee-backdrop .mcphee-mark-origin-oe').length,
            fr: document.querySelectorAll('.mcphee-backdrop .mcphee-mark-origin-fr').length,
        })""")
        ok(fr_only["fr"] >= 2 and fr_only["oe"] == 0,
           f"clicking French chip filters overlay marks to French only ({fr_only})")
        page.locator(".mcphee-origin-chip", has_text="all").click()
        page.wait_for_timeout(500)

        commence_row = page.locator(".mcphee-origin-row", has_text="commence").first
        commence_row.locator(".mcphee-panel-suggestion", has_text="begin").click()
        page.wait_for_timeout(600)
        ok(ta_value() == "The teh house will begin democracy to protect liberty.",
           f"clicking Anglo-Saxon alternative replaces commence with begin ({ta_value()!r})")
        ok(not any("integrity" in w for w in warnings), "no integrity warnings after origin replacement")

        page.locator(".mcphee-origins-toggle").click()
        page.wait_for_timeout(400)
        ok(page.evaluate("document.querySelectorAll('.mcphee-backdrop .mcphee-mark-origin').length") == 0,
           "toggling origin overlay off clears origin marks cleanly")

        # --- formality chooser updates the overlay and causes zero layout shift ---
        set_text_and_settle(page, "Helbro went to japanese temple without end")
        first_row_y_before = page.locator(".mcphee-panel-item").first.bounding_box()["y"]
        page.locator(".mcphee-formality-btn", has_text="casual").click()
        page.wait_for_timeout(500)
        casual_counts = page.evaluate("""() => ({
            panelCulture: document.querySelectorAll('.mcphee-panel-word-culture').length,
            markCulture: document.querySelectorAll('.mcphee-backdrop .mcphee-mark-culture').length,
            panelUnknown: document.querySelectorAll('.mcphee-panel-word-unknown').length,
            markUnknown: document.querySelectorAll('.mcphee-backdrop .mcphee-mark-unknown').length,
        })""")
        ok(casual_counts == {"panelCulture": 0, "markCulture": 0, "panelUnknown": 0, "markUnknown": 0},
           f"clicking casual removes culture and unknown marks from overlay too ({casual_counts})")
        page.locator(".mcphee-formality-btn", has_text="formal").click()
        page.wait_for_timeout(500)
        formal_counts = page.evaluate("""() => ({
            panelPunct: document.querySelectorAll('.mcphee-panel-note').length,
            markPunct: document.querySelectorAll('.mcphee-backdrop .mcphee-mark-punctuation').length,
        })""")
        ok(formal_counts == {"panelPunct": 1, "markPunct": 1},
           f"clicking formal paints terminal punctuation mark in overlay too ({formal_counts})")
        page.locator(".mcphee-formality-btn", has_text="normal").click()
        page.wait_for_timeout(400)
        first_row_y_after = page.locator(".mcphee-panel-item").first.bounding_box()["y"]
        ok(abs(first_row_y_after - first_row_y_before) <= 1,
           f"toggling formality does not shift panel layout ({first_row_y_before} -> {first_row_y_after})")

        # --- textarea CSS margins never silently drift highlights ---
        margin_style = page.add_style_tag(
            content=".mcphee-textarea { margin-top: 20px !important; margin-left: 15px !important; }")
        warnings.clear()
        set_text_and_settle(page, "teh cat sat.")
        margin_res = page.evaluate("""() => {
            const ta = document.querySelector('.mcphee-textarea').getBoundingClientRect();
            const bd = document.querySelector('.mcphee-backdrop').getBoundingClientRect();
            return {
                visibility: getComputedStyle(document.querySelector('.mcphee-backdrop')).visibility,
                dx: Math.abs(ta.left - bd.left),
                dy: Math.abs(ta.top - bd.top),
            };
        }""")
        ok(margin_res["visibility"] == "visible" and margin_res["dx"] <= 1.5 and margin_res["dy"] <= 1.5
           and not any("integrity" in w for w in warnings),
           f"overlay tracks textarea CSS margins with zero drift ({margin_res})")
        margin_style.evaluate("e => e.remove()")

        # --- accepting a suggestion does not jump textarea or panel scroll ---
        long_lines = "\n\n".join(
            f"Paragraph {i}: the quiet river ran past the old mill."
            + (" It had teh typo." if i in (2, 18, 35) else "")
            for i in range(42))
        set_text_and_settle(page, long_lines)
        page.evaluate("""() => {
            const ta = document.querySelector('.mcphee-textarea');
            ta.focus();
            ta.setSelectionRange(0, 0);
            ta.scrollTop = 420;
        }""")
        page.wait_for_timeout(300)
        scroll_before = page.evaluate("document.querySelector('.mcphee-textarea').scrollTop")
        page.locator(".mcphee-panel-suggestion", has_text="the").first.click()
        page.wait_for_timeout(500)
        scroll_after = page.evaluate("document.querySelector('.mcphee-textarea').scrollTop")
        ok(abs(scroll_after - scroll_before) <= 2,
           f"accepting a suggestion preserves textarea scroll position ({scroll_before} -> {scroll_after})")

        # --- Ctrl+Space word-origin synonym chooser (lazy-load, single-occurrence, undo, bare Control preserved) ---
        chooser_text = "Britain was conquered by Rome. Later they conquered Gaul."
        set_text_and_settle(page, chooser_text)
        page.evaluate("""() => {
            const ta = document.querySelector('.mcphee-textarea');
            ta.focus();
            ta.setSelectionRange(15, 15);  // inside first 'conquered'
        }""")
        page.keyboard.press("Control+Space")
        page.wait_for_selector(".mcphee-chooser-chip", timeout=10000)
        chooser_info = page.evaluate("""() => ({
            meta: document.querySelector('.mcphee-chooser-meta')?.textContent || '',
            germ: Array.from(document.querySelectorAll('.mcphee-chooser-chip-germanic')).map(e => e.textContent),
            rom: Array.from(document.querySelectorAll('.mcphee-chooser-chip-romance')).map(e => e.textContent),
        })""")
        ok("Old French" in chooser_info["meta"] and "Latin" in chooser_info["meta"],
           f"Ctrl+Space chooser shows etymology ancestry ({chooser_info['meta']})")
        ok("overrun" in chooser_info["germ"] and "subdued" in chooser_info["rom"],
           f"Ctrl+Space chooser groups inflected Germanic & Romance synonyms ({chooser_info})")
        page.locator(".mcphee-chooser-chip-germanic", has_text="overrun").first.click()
        page.wait_for_timeout(300)
        after_pick = page.evaluate("document.querySelector('.mcphee-textarea').value")
        ok(after_pick == "Britain was overrun by Rome. Later they conquered Gaul.",
           f"chooser replaces only the targeted occurrence ({after_pick!r})")
        ok(page.evaluate("document.querySelectorAll('.mcphee-chooser').length") == 0,
           "chooser closes after applying replacement")
        page.keyboard.press("Control+z")
        page.wait_for_timeout(300)
        after_undo = page.evaluate("document.querySelector('.mcphee-textarea').value")
        ok(after_undo == chooser_text,
           f"Ctrl+Z undoes chooser replacement ({after_undo!r})")

        browser.close()

        # --- merged personalized-spelling extension testbed (contenteditable + submit guard) ---
        ext_browser = p.chromium.launch()
        ext_page = ext_browser.new_page(viewport={"width": 1280, "height": 800})
        ext_errors = []
        ext_page.on("pageerror", lambda e: ext_errors.append(str(e)))
        ext_page.goto(f"http://127.0.0.1:{PORT}/personalize-spelling-mcphee/testbed.html")
        ext_page.add_style_tag(url=f"http://127.0.0.1:{PORT}/personalize-spelling-mcphee/mcphee.css")
        ext_page.add_style_tag(url=f"http://127.0.0.1:{PORT}/personalize-spelling-mcphee/page.css")
        ext_page.evaluate(f"""() => {{
            const store = {{
                mcphee_spelling_enabled: true,
                mcphee_dict: [],
                mcphee_spelling_targets: {{
                    [location.origin]: [{{
                        field: '[data-testid="tweetTextarea_0"]',
                        note: 'x.com composer',
                        created: Date.now(),
                        guardButton: '[data-testid="tweetButton"]',
                    }}],
                }},
            }};
            const changeListeners = [];
            const msgListeners = [];
            window.browser = {{
                runtime: {{
                    getURL: (p) => `http://127.0.0.1:{PORT}/personalize-spelling-mcphee/${{p}}`,
                    onMessage: {{ addListener: (fn) => msgListeners.push(fn) }},
                }},
                storage: {{
                    local: {{
                        get: (keys) => {{
                            const out = {{}};
                            const list = Array.isArray(keys) ? keys : (typeof keys === 'string' ? [keys] : Object.keys(store));
                            list.forEach(k => {{ if (k in store) out[k] = JSON.parse(JSON.stringify(store[k])); }});
                            return Promise.resolve(out);
                        }},
                        set: (obj) => {{
                            const changes = {{}};
                            Object.keys(obj).forEach(k => {{
                                const oldVal = store[k];
                                store[k] = JSON.parse(JSON.stringify(obj[k]));
                                changes[k] = {{ oldValue: oldVal, newValue: store[k] }};
                            }});
                            changeListeners.forEach(fn => fn(changes, 'local'));
                            return Promise.resolve();
                        }},
                    }},
                    onChanged: {{ addListener: (fn) => changeListeners.push(fn) }},
                }},
            }};
            window.__extStore = store;
        }}""")
        for script_path in (
            "personalize-spelling-mcphee/vendor/typo/typo.min.js",
            "personalize-spelling-mcphee/mcphee.js",
            "personalize-spelling-mcphee/editable.js",
            "personalize-spelling-mcphee/content.js",
        ):
            ext_page.add_script_tag(url=f"http://127.0.0.1:{PORT}/{script_path}")
        ext_page.wait_for_selector(".mcphee-ce-box", timeout=15000)
        ext_page.wait_for_timeout(600)

        ce_state = ext_page.evaluate("""() => ({
            misspelledBoxes: document.querySelectorAll('.mcphee-ce-box-misspelled').length,
            capsBoxes: document.querySelectorAll('.mcphee-ce-box-caps').length,
            originsBlock: document.querySelectorAll('.mcphee-origins').length,
            dockWidth: document.querySelector('.mcphee-ext-dock')?.getBoundingClientRect().width || 0,
        })""")
        ok(ce_state["misspelledBoxes"] >= 1, f"extension highlights contenteditable misspellings ({ce_state})")
        ok(ce_state["capsBoxes"] >= 1, f"extension renders khaki caps highlight on contenteditable ({ce_state})")
        ok(ce_state["originsBlock"] == 1, f"extension loads word-origin block in inline dock ({ce_state})")
        ok(ce_state["dockWidth"] >= 380, f"extension inline dock is wide enough for rows ({ce_state['dockWidth']}px)")

        # Hard submit guard blocks Post click while misspelled word exists
        ext_page.click('[data-testid="tweetButton"]')
        ext_page.wait_for_timeout(300)
        guard_click = ext_page.evaluate("""() => ({
            feedCount: document.querySelectorAll('#feed li').length,
            toastVisible: !!document.querySelector('.mcphee-guard-toast'),
            toastText: document.querySelector('.mcphee-guard-toast')?.textContent || '',
        })""")
        ok(guard_click["feedCount"] == 0 and guard_click["toastVisible"] and "multilpe" in guard_click["toastText"],
           f"merged guard blocks Post click on misspelling ({guard_click})")

        # Hard submit guard also blocks Ctrl+Enter
        ext_page.locator('[data-testid="tweetTextarea_0"]').click()
        ext_page.keyboard.press("Control+Enter")
        ext_page.wait_for_timeout(300)
        ok(ext_page.evaluate("document.querySelectorAll('#feed li').length") == 0,
           "merged guard blocks Ctrl+Enter on misspelling")

        # + dict in guard toast writes to the ONE shared storage.local dictionary and unblocks Post
        ext_page.locator('.mcphee-guard-toast-btn', has_text="+ dict").first.click()
        ext_page.wait_for_timeout(400)
        shared_dict = ext_page.evaluate("window.__extStore.mcphee_dict")
        ok("multilpe" in shared_dict, f"+ dict in guard toast updates shared dictionary ({shared_dict})")
        ext_page.click('[data-testid="tweetButton"]')
        ext_page.wait_for_timeout(300)
        ok(ext_page.evaluate("document.querySelectorAll('#feed li').length") == 1,
           "after adding word to shared dictionary, Post succeeds")

        # Missing space after period ('hello.teh') is NOT swallowed as a domain
        ext_page.evaluate("""() => {
            const ce = document.querySelector('[data-testid="tweetTextarea_0"]');
            ce.textContent = 'hello.teh';
            ce.dispatchEvent(new Event('input', { bubbles: true }));
        }""")
        ext_page.wait_for_timeout(800)
        ok(ext_page.evaluate("document.querySelectorAll('.mcphee-ce-box-misspelled').length") >= 1,
           "extension does not treat hello.teh as an excluded domain")
        ok(len(ext_errors) == 0, f"extension testbed raised no page errors ({ext_errors})")
        ext_browser.close()

        # --- Firefox SPA load, editable-root filtering, and selector hardening ---
        ff_ext_browser = p.firefox.launch()
        ff_page = ff_ext_browser.new_page(viewport={"width": 1280, "height": 800})
        ff_errors = []
        ff_warnings = []
        ff_dict_fetches = []
        ff_page.on("pageerror", lambda e: ff_errors.append(str(e)))
        ff_page.on("console", lambda m: ff_warnings.append(m.text) if m.type == "warning" else None)
        ff_page.on("request", lambda r: ff_dict_fetches.append(r.url) if "/vendor/typo/en_US" in r.url else None)
        ff_page.goto(f"http://127.0.0.1:{PORT}/personalize-spelling-mcphee/testbed.html")
        ff_page.add_style_tag(url=f"http://127.0.0.1:{PORT}/personalize-spelling-mcphee/mcphee.css")
        ff_page.add_style_tag(url=f"http://127.0.0.1:{PORT}/personalize-spelling-mcphee/page.css")
        ff_page.evaluate(f"""() => {{
            // Seed orphaned extension UI from a simulated prior add-on version
            // on documentElement so startup cleanup is exercised directly.
            ['mcphee-ext-toggle', 'mcphee-ext-dock', 'mcphee-ce-layer'].forEach(cls => {{
                const orphan = document.createElement('div');
                orphan.className = cls;
                orphan.dataset.orphan = '1';
                document.documentElement.appendChild(orphan);
            }});
            document.body.innerHTML = `
              <div id="react-root">
                <div><div><div><div><div><div id="app-shell">
                  <div id="feed-wrap">
                    <article><div><div><div><div><div><div><p>Readonly feed text with badwrod and mispelled slang.</p></div></div></div></div></div></div></article>
                  </div>
                </div></div></div></div></div></div>
              </div>
              <div style="height: 1600px"></div>
            `;
            const store = {{
                mcphee_spelling_enabled: true,
                mcphee_dict: [],
                mcphee_spelling_targets: {{
                    [location.origin]: [
                        {{ field: '[data-testid="tweetTextarea_0"]', note: '(1) Home / X', created: 1 }},
                        {{ field: 'div:nth-of-type(1) > div:nth-of-type(1) > div:nth-of-type(1) > div:nth-of-type(1) > div:nth-of-type(1) > div:nth-of-type(1)', note: 'Home / X', created: 2 }},
                    ],
                }},
                mcphee_spelling_ui: {{
                    [location.origin]: {{ mode: 'drawer', collapsed: {{}} }},
                }},
            }};
            const changeListeners = [];
            const msgListeners = [];
            window.__ffSendMsg = (msg) => {{
                let resp = null;
                msgListeners.forEach(fn => fn(msg, {{}}, (r) => {{ resp = r; }}));
                return resp;
            }};
            window.browser = {{
                runtime: {{
                    getURL: (p) => `http://127.0.0.1:{PORT}/personalize-spelling-mcphee/${{p}}`,
                    onMessage: {{ addListener: (fn) => msgListeners.push(fn) }},
                }},
                storage: {{
                    local: {{
                        get: (keys) => {{
                            const out = {{}};
                            const list = Array.isArray(keys) ? keys : (typeof keys === 'string' ? [keys] : Object.keys(store));
                            list.forEach(k => {{ if (k in store) out[k] = JSON.parse(JSON.stringify(store[k])); }});
                            return Promise.resolve(out);
                        }},
                        set: (obj) => {{
                            const changes = {{}};
                            Object.keys(obj).forEach(k => {{
                                const oldVal = store[k];
                                store[k] = JSON.parse(JSON.stringify(obj[k]));
                                changes[k] = {{ oldValue: oldVal, newValue: store[k] }};
                            }});
                            changeListeners.forEach(fn => fn(changes, 'local'));
                            return Promise.resolve();
                        }},
                    }},
                    onChanged: {{ addListener: (fn) => changeListeners.push(fn) }},
                }},
            }};
            window.__ffStore = store;
        }}""")
        for script_path in (
            "personalize-spelling-mcphee/vendor/typo/typo.min.js",
            "personalize-spelling-mcphee/mcphee.js",
            "personalize-spelling-mcphee/editable.js",
            "personalize-spelling-mcphee/content.js",
        ):
            ff_page.add_script_tag(url=f"http://127.0.0.1:{PORT}/{script_path}")
        ff_page.wait_for_timeout(700)

        readonly_state = ff_page.evaluate("""() => ({
            adapted: Array.from(document.querySelectorAll('*')).filter(e => e.__mcpheeAdapted).length,
            toggles: document.querySelectorAll('.mcphee-ext-toggle').length,
            docks: document.querySelectorAll('.mcphee-ext-dock').length,
            boxes: document.querySelectorAll('.mcphee-ce-box').length,
            orphans: document.querySelectorAll('[data-orphan="1"]').length,
            matchedCounts: window.__ffSendMsg({ type: 'mcphee-spelling-state' }).targets.filter(t => t.matched).length,
        })""")
        ok(len(ff_dict_fetches) == 0,
           f"Firefox extension skips dictionary fetch when no allowed editable exists ({ff_dict_fetches})")
        ok(readonly_state == {"adapted": 0, "toggles": 0, "docks": 0, "boxes": 0, "orphans": 0, "matchedCounts": 0},
           f"Firefox extension cleans orphaned UI and ignores non-editable structural div matches ({readonly_state})")

        # Dynamically mount an x.com-shaped composer inside nested first-child divs
        ff_page.evaluate("""() => {
            const shell = document.getElementById('app-shell');
            const host = document.createElement('div');
            host.innerHTML = '<div><div><div><div><div><div id="composer-1" data-testid="tweetTextarea_0" contenteditable="true" role="textbox" spellcheck="true" style="min-height:40px;width:400px"><div data-contents="true"><div data-block="true"><span>This has a badwrod inside.</span></div></div></div></div></div></div></div></div>';
            shell.insertBefore(host, shell.firstChild);
        }""")
        ff_page.wait_for_selector(".mcphee-ce-box-misspelled", timeout=15000)
        ff_page.wait_for_timeout(400)

        mounted_state = ff_page.evaluate("""() => {
            const adapted = Array.from(document.querySelectorAll('*')).filter(e => e.__mcpheeAdapted);
            const c1 = document.getElementById('composer-1');
            return {
                adaptedIds: adapted.map(e => e.id),
                spellcheckWhileMounted: c1.spellcheck,
                toggles: document.querySelectorAll('.mcphee-ext-toggle').length,
                docks: document.querySelectorAll('.mcphee-ext-dock').length,
                boxes: document.querySelectorAll('.mcphee-ce-box-misspelled').length,
                state: window.__ffSendMsg({ type: 'mcphee-spelling-state' }),
            };
        }""")
        ok(len(ff_dict_fetches) >= 1, "Firefox extension loads dictionaries once an allowed composer enters the DOM")
        ok(mounted_state["adaptedIds"] == ["composer-1"]
           and mounted_state["spellcheckWhileMounted"] is False
           and mounted_state["toggles"] == 1
           and mounted_state["docks"] == 1
           and mounted_state["boxes"] >= 1
           and mounted_state["state"]["siteEnabled"] is True
           and mounted_state["state"]["targets"][0]["mounted"] is True
           and mounted_state["state"]["targets"][0]["duplicate"] is False
           and mounted_state["state"]["targets"][1]["mounted"] is False
           and mounted_state["state"]["targets"][1]["duplicate"] is True,
           f"Firefox extension mounts once on editable root and flags overlapping legacy rule as duplicate ({mounted_state})")

        # Per-site disable detaches live, restores contenteditable spellcheck, and preserves saved targets
        ff_page.evaluate("""() => window.browser.storage.local.set({
            mcphee_spelling_disabled_origins: { [location.origin]: true },
        })""")
        ff_page.wait_for_timeout(300)
        paused_state = ff_page.evaluate("""() => {
            const c1 = document.getElementById('composer-1');
            return {
                adapted: !!c1.__mcpheeAdapted,
                spellcheck: c1.spellcheck,
                spellcheckAttr: c1.getAttribute('spellcheck'),
                toggles: document.querySelectorAll('.mcphee-ext-toggle').length,
                docks: document.querySelectorAll('.mcphee-ext-dock').length,
                layers: document.querySelectorAll('.mcphee-ce-layer').length,
                state: window.__ffSendMsg({ type: 'mcphee-spelling-state' }),
            };
        }""")
        ok(paused_state["adapted"] is False
           and paused_state["spellcheck"] is True
           and paused_state["spellcheckAttr"] == "true"
           and paused_state["toggles"] == 0
           and paused_state["docks"] == 0
           and paused_state["layers"] == 0
           and paused_state["state"]["siteEnabled"] is False
           and paused_state["state"]["targets"][0]["matched"] is True
           and paused_state["state"]["targets"][0]["mounted"] is False,
           f"per-site disable detaches live, restores spellcheck, and keeps saved targets ({paused_state})")

        # Re-enabling the site re-mounts immediately without a page reload
        ff_page.evaluate("""() => window.browser.storage.local.set({
            mcphee_spelling_disabled_origins: {},
        })""")
        ff_page.wait_for_selector(".mcphee-ce-box-misspelled", timeout=10000)
        ff_page.wait_for_timeout(300)
        resumed_state = ff_page.evaluate("""() => ({
            spellcheck: document.getElementById('composer-1').spellcheck,
            toggles: document.querySelectorAll('.mcphee-ext-toggle').length,
            docks: document.querySelectorAll('.mcphee-ext-dock').length,
            boxes: document.querySelectorAll('.mcphee-ce-box-misspelled').length,
            state: window.__ffSendMsg({ type: 'mcphee-spelling-state' }),
        })""")
        ok(resumed_state["spellcheck"] is False
           and resumed_state["toggles"] == 1
           and resumed_state["docks"] == 1
           and resumed_state["boxes"] >= 1
           and resumed_state["state"]["siteEnabled"] is True
           and resumed_state["state"]["targets"][0]["mounted"] is True,
           f"per-site re-enable re-mounts cleanly without page reload ({resumed_state})")

        # Hiding and re-showing the composer must not trigger false integrity warnings
        ff_page.evaluate("""() => {
            document.getElementById('composer-1').style.display = 'none';
            window.scrollTo(0, 100);
        }""")
        ff_page.wait_for_timeout(300)
        ff_page.evaluate("""() => {
            document.getElementById('composer-1').style.display = 'block';
            window.scrollTo(0, 0);
        }""")
        ff_page.wait_for_timeout(400)
        reappeared_boxes = ff_page.evaluate("document.querySelectorAll('.mcphee-ce-box-misspelled').length")
        ok(reappeared_boxes >= 1 and len(ff_warnings) == 0,
           f"hidden composer restores highlights cleanly without integrity warnings (boxes={reappeared_boxes}, warnings={ff_warnings})")

        # Teaching a second identical composer (no static id, like x.com reply modal)
        # keeps [data-testid="tweetTextarea_0"] instead of degrading to a structural div chain.
        ff_page.evaluate("""() => {
            const modal = document.createElement('div');
            modal.setAttribute('role', 'dialog');
            modal.innerHTML = '<div><div><div><div><div><div data-fixture="composer-2" data-testid="tweetTextarea_0" contenteditable="true" role="textbox" style="min-height:40px;width:400px"><span id="composer-2-inner">Reply box</span></div></div></div></div></div></div>';
            document.body.appendChild(modal);
            window.__ffSendMsg({ type: 'mcphee-spelling-teach' });
        }""")
        ff_page.locator("#composer-2-inner").click()
        ff_page.wait_for_timeout(300)
        targets_after_dup = ff_page.evaluate("window.__ffStore.mcphee_spelling_targets[location.origin].map(t => t.field)")
        ok(len(targets_after_dup) == 2,
           f"teaching a second duplicate tweetTextarea_0 deduplicates to semantic selector ({targets_after_dup})")

        # Teaching an anonymous contenteditable div yields an anchored selector qualified with [contenteditable]
        ff_page.evaluate("""() => {
            const wrap = document.createElement('div');
            wrap.id = 'anon-wrap';
            wrap.innerHTML = '<div><div><div contenteditable="true" style="min-height:40px;width:300px"><span id="anon-inner">Anon box</span></div></div></div>';
            document.body.appendChild(wrap);
            window.__ffSendMsg({ type: 'mcphee-spelling-teach' });
        }""")
        ff_page.locator("#anon-inner").click()
        ff_page.wait_for_timeout(300)
        anon_check = ff_page.evaluate("""() => {
            const list = window.__ffStore.mcphee_spelling_targets[location.origin];
            const sel = list[list.length - 1].field;
            const matches = Array.from(document.querySelectorAll(sel));
            return {
                selector: sel,
                matchCount: matches.length,
                allEditableRoots: matches.length > 0 && matches.every(el => window.McPheeEditable.isEditableRoot(el)),
            };
        }""")
        ok(anon_check["selector"].startswith("#anon-wrap")
           and "[contenteditable=" in anon_check["selector"]
           and anon_check["matchCount"] == 1
           and anon_check["allEditableRoots"],
           f"anonymous structural selector is anchored and editable-qualified ({anon_check})")
        ok(len(ff_errors) == 0, f"Firefox SPA extension test raised no page errors ({ff_errors})")

        # --- Firefox extension popup: per-site switch, selector/status rows, and sync permission button ---
        popup_page = ff_ext_browser.new_page(viewport={"width": 400, "height": 500})
        popup_errors = []
        popup_page.on("pageerror", lambda e: popup_errors.append(str(e)))
        popup_page.add_init_script("""(() => {
            const origin = 'https://x.com';
            const store = {
                mcphee_spelling_enabled: true,
                mcphee_spelling_disabled_origins: {},
                mcphee_dict: ['mcphee'],
            };
            let hasPerm = false;
            const permRequests = [];
            function snapshot() {
                const enabled = store.mcphee_spelling_enabled !== false;
                const siteEnabled = !(store.mcphee_spelling_disabled_origins || {})[origin];
                const on = enabled && siteEnabled;
                return {
                    origin,
                    enabled,
                    siteEnabled,
                    targets: [
                        { field: '[data-testid="tweetTextarea_0"]', note: '(1) Home / X', matched: true, duplicate: false, mounted: on },
                        { field: 'div:nth-of-type(1) > div:nth-of-type(1)', note: 'Home / X', matched: true, duplicate: true, mounted: false },
                        { field: '#missing-box', note: 'Missing box', matched: false, duplicate: false, mounted: false },
                    ],
                };
            }
            window.__popupTest = { store, permRequests };
            window.browser = {
                tabs: {
                    query: () => Promise.resolve([{ id: 7, url: 'https://x.com/home' }]),
                    sendMessage: (tabId, msg) => {
                        if (msg.type === 'mcphee-spelling-state' || msg.type === 'mcphee-spelling-reload-state') {
                            return Promise.resolve(snapshot());
                        }
                        return Promise.resolve({ ok: true });
                    },
                },
                runtime: {
                    sendMessage: (msg) => Promise.resolve({ ok: true }),
                },
                permissions: {
                    contains: () => Promise.resolve(hasPerm),
                    request: (req) => {
                        permRequests.push(req);
                        hasPerm = true;
                        return Promise.resolve(true);
                    },
                },
                storage: {
                    local: {
                        get: (keys) => {
                            const out = {};
                            const list = Array.isArray(keys) ? keys : (typeof keys === 'string' ? [keys] : Object.keys(store));
                            list.forEach(k => { if (k in store) out[k] = JSON.parse(JSON.stringify(store[k])); });
                            return Promise.resolve(out);
                        },
                        set: (obj) => {
                            Object.keys(obj).forEach(k => { store[k] = JSON.parse(JSON.stringify(obj[k])); });
                            return Promise.resolve();
                        },
                    },
                },
            };
        })();""")
        popup_page.goto(f"http://127.0.0.1:{PORT}/personalize-spelling-mcphee/popup.html")
        popup_page.wait_for_selector(".row", timeout=5000)
        popup_init = popup_page.evaluate("""() => ({
            siteLabel: document.getElementById('site-enabled-text').textContent,
            siteChecked: document.getElementById('site-enabled').checked,
            globalChecked: document.getElementById('enabled').checked,
            grantVisible: !document.getElementById('grant-host').classList.contains('hidden'),
            permRequestsBeforeClick: window.__popupTest.permRequests.length,
            sels: Array.from(document.querySelectorAll('.row .sel')).map(e => e.textContent),
            badges: Array.from(document.querySelectorAll('.row .badge')).map(e => e.textContent),
        })""")
        ok(popup_init["siteLabel"] == "Enabled on x.com"
           and popup_init["siteChecked"] is True
           and popup_init["globalChecked"] is True
           and popup_init["grantVisible"] is True
           and popup_init["permRequestsBeforeClick"] == 0
           and popup_init["sels"] == ['[data-testid="tweetTextarea_0"]', 'div:nth-of-type(1) > div:nth-of-type(1)', '#missing-box']
           and popup_init["badges"] == ["active", "duplicate", "not on page"],
           f"popup renders per-site toggle, explicit selectors, status badges, and waits for click to request permission ({popup_init})")

        popup_page.click("#grant-host")
        popup_page.wait_for_timeout(150)
        grant_after = popup_page.evaluate("""() => ({
            grantVisible: !document.getElementById('grant-host').classList.contains('hidden'),
            permRequests: window.__popupTest.permRequests.length,
        })""")
        ok(grant_after["grantVisible"] is False and grant_after["permRequests"] == 1,
           f"clicking grant-host requests <all_urls> from a user click and hides button ({grant_after})")

        popup_page.click("#site-enabled")
        popup_page.wait_for_timeout(150)
        popup_paused = popup_page.evaluate("""() => ({
            disabledMap: window.__popupTest.store.mcphee_spelling_disabled_origins,
            badges: Array.from(document.querySelectorAll('.row .badge')).map(e => e.textContent),
            originText: document.getElementById('origin').textContent,
        })""")
        ok(popup_paused["disabledMap"] == {"https://x.com": True}
           and popup_paused["badges"] == ["paused", "duplicate", "not on page"]
           and "paused on this site" in popup_paused["originText"],
           f"unchecking Enabled on x.com stores disabled origin and updates badge to paused ({popup_paused})")

        popup_page.click("#site-enabled")
        popup_page.wait_for_timeout(150)
        popup_resumed = popup_page.evaluate("""() => ({
            disabledMap: window.__popupTest.store.mcphee_spelling_disabled_origins,
            badges: Array.from(document.querySelectorAll('.row .badge')).map(e => e.textContent),
        })""")
        ok(popup_resumed["disabledMap"] == {}
           and popup_resumed["badges"] == ["active", "duplicate", "not on page"],
           f"re-checking Enabled on x.com clears disabled origin and restores active badge ({popup_resumed})")
        ok(len(popup_errors) == 0, f"extension popup raised no page errors ({popup_errors})")
        ff_ext_browser.close()

        for engine in ("chromium", "firefox"):
            measurement_checks(p, engine)
    httpd.shutdown()
    print("\n" + (f"{FAILURES} FAILURES" if FAILURES else "ALL PASS"))
    raise SystemExit(1 if FAILURES else 0)


if __name__ == "__main__":
    main()
