"""Adds English and French release-notes links to every item of a Sparkle appcast."""
import re
import sys

path, prefix = sys.argv[1], sys.argv[2]
xml = open(path, encoding="utf-8").read()


def add_links(match):
    item = match.group(0)
    version = re.search(r"<sparkle:shortVersionString>([^<]+)<", item)
    if not version or "releaseNotesLink" in item:
        return item
    name = f"VoiceCraft-{version.group(1)}"
    links = "".join(
        f'\n            <sparkle:releaseNotesLink xml:lang="{lang}">{prefix}{name}.{lang}.html</sparkle:releaseNotesLink>'
        for lang in ("en", "fr")
    )
    # Drop any embedded description generated from the .html files, keep the links.
    item = re.sub(r"\s*<description>.*?</description>", "", item, flags=re.S)
    return item.replace("</title>", "</title>" + links, 1)


xml = re.sub(r"<item>.*?</item>", add_links, xml, flags=re.S)
open(path, "w", encoding="utf-8").write(xml)
