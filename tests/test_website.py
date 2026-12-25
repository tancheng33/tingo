"""Offline checks for the static download pages published from docs/."""

from html.parser import HTMLParser
from pathlib import Path
from struct import unpack
from urllib.parse import urljoin
from xml.etree import ElementTree

import pytest

DOCS = Path(__file__).resolve().parents[1] / "docs"
BASE = "https://tancheng33.github.io/tingo/"
LATEST = "https://github.com/tancheng33/tingo/releases/latest"


class Page(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.meta = {}
        self.canonical = []
        self.alternates = {}
        self.links = set()
        self.installers = []
        self.scripts = set()
        self.images = []
        self.feed(path.read_text(encoding="utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "meta" and "content" in a:
            self.meta[a.get("property") or a.get("name")] = a["content"]
        if tag == "link" and a.get("rel") == "canonical":
            self.canonical.append(a["href"])
        if tag == "link" and a.get("rel") == "alternate" and "hreflang" in a:
            self.alternates[a["hreflang"]] = a["href"]
        if tag == "a" and "href" in a:
            self.links.add(a["href"])
            if "data-installer" in a:
                self.installers.append((a["data-installer"], a["href"]))
        if tag == "img" and "src" in a:
            self.images.append(a)
        if tag == "script" and "src" in a:
            self.scripts.add(a["src"])


def test_desktop_share_cards_match_language_and_png_size():
    for path in (DOCS / "index.html", DOCS / "en.html", *(DOCS / "guides").glob("*.html")):
        page = Page(path)
        language = "en" if page.canonical[0] == page.alternates["en"] else "zh"
        image = f"assets/desktop-{language}.png"
        meta = page.meta
        assert meta["og:image"] == meta["twitter:image"] == BASE + image, path
        assert meta["og:image:alt"] == meta["twitter:image:alt"], path
        assert all(platform in meta["og:image:alt"] for platform in ("Mac", "Windows")), path
        with (DOCS / image).open("rb") as f:
            header = f.read(24)
        assert header.startswith(b"\x89PNG\r\n\x1a\n") and meta["og:image:type"] == "image/png"
        assert unpack(">II", header[16:24]) == (int(meta["og:image:width"]), int(meta["og:image:height"]))


def test_sitemap_matches_pages_and_language_links():
    pages = {BASE + p.relative_to(DOCS).as_posix().removesuffix("index.html"): p for p in DOCS.rglob("*.html")}
    records = ElementTree.parse(DOCS / "sitemap.xml").getroot()
    languages = {}
    for item in records:
        url = item.findtext("{*}loc")
        assert url not in languages, url
        languages[url] = {link.get("hreflang"): link.get("href") for link in item.findall("{*}link")}
    assert languages.keys() == pages.keys()
    for url, path in pages.items():
        page = Page(path)
        assert page.canonical == [url], path
        assert url in page.alternates.values(), path
        assert page.alternates == languages[url], path
        for alternate in page.alternates.values():
            assert languages[alternate] == languages[url], path


@pytest.mark.parametrize("home,guide", [("index.html", "guides/install.html"), ("en.html", "guides/install.en.html")])
def test_installers_have_a_release_fallback(home, guide):
    assert guide in Page(DOCS / home).links
    for path in (home, guide):
        page = Page(DOCS / path)
        assert sorted(page.installers) == [("aarch64.dmg", LATEST), ("x64-setup.exe", LATEST)], path
        assert BASE + "assets/downloads.js" in {urljoin(BASE + path, src) for src in page.scripts}
    assert (DOCS / "assets/downloads.js").is_file()


@pytest.mark.parametrize("home,lang,mobile", [("index.html", "zh", "ios/"), ("en.html", "en", "ios/en/")])
def test_homepage_has_static_preview_and_direct_links(home, lang, mobile):
    page = Page(DOCS / home)
    assert mobile in page.links
    assert (DOCS / mobile / "index.html").is_file()
    demo = f"screenshots/{lang}/demo.gif"
    assert demo in page.links and (DOCS / demo).is_file()
    screenshots = [a for a in page.images if a["src"].startswith("screenshots/")]
    assert screenshots
    for image in screenshots:
        assert image["src"].startswith(f"screenshots/{lang}/")
        assert not image["src"].endswith(".gif")
        assert (DOCS / image["src"]).is_file()
        assert image.get("alt") and int(image["width"]) > 0 and int(image["height"]) > 0
