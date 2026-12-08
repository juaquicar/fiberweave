#!/usr/bin/env python3
"""Build docs/index.html from template.html.

Bilingual text is written inline as [[English||Español]] and expanded to a
pair of spans; the page shows one of them. Pass --video-en / --video-es with
YouTube ids to embed the film.
"""
import pathlib, re, sys

here = pathlib.Path(__file__).resolve().parent
root = here.parent.parent
html = (here / "template.html").read_text()
arg = lambda k: sys.argv[sys.argv.index(k) + 1] if k in sys.argv else ""
ids = {"en": arg("--video-en"), "es": arg("--video-es")}
if ids["en"] or ids["es"]:
    frames = "".join(
        f'<iframe lang="{l}" src="https://www.youtube-nocookie.com/embed/{ids[l] or ids["en"] or ids["es"]}" title="fiberweave" loading="lazy" '
        'allow="accelerometer; encrypted-media; gyroscope; picture-in-picture" allowfullscreen></iframe>'
        for l in ("en", "es"))
    html = html.replace("<!--VIDEO-->", f'<div class="video">{frames}</div>')
else:
    html = re.sub(r"<!--VIDEO_SECTION-->.*?<!--/VIDEO_SECTION-->", "", html, flags=re.S)
html = re.sub(r"\[\[(.*?)\|\|(.*?)\]\]", r'<span lang="en">\1</span><span lang="es">\2</span>', html, flags=re.S)
(root / "docs" / "index.html").write_text(html)
print("docs/index.html", len(html), "bytes")
