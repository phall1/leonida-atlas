"""Names the theme's Archivo subsets after the theme's faces, so the family inside each file is
the family the theme asks for ("Atlas Text", "Atlas Display"). Rune matches a face by the family
in the file (name ID 16, then 1); the browser by the @font-face name. Both now agree.

Archivo is SIL OFL 1.1 with no Reserved Font Name; a renamed subset stays under the OFL, with
its copyright and licence records kept and `static/fonts/Archivo-OFL.txt` beside it.

    uv run --with fonttools --with brotli python -I pipeline/fonts/name.py \
        atlas-text-1.woff2 static/fonts/atlas-text-2.woff2 "Atlas Text" SemiBold
    uv run --with fonttools --with brotli python -I pipeline/fonts/name.py \
        atlas-display-1.woff2 static/fonts/atlas-display-2.woff2 "Atlas Display" ExtraBold

The style is the default instance's (the text file is variable, 400-700, default 600; the
display file is static 800, condensed). Bump the file's number when its bytes change: /fonts/*
is served immutable.
"""

import sys

from fontTools.ttLib import TTFont


def rename(src: str, out: str, family: str, style: str) -> None:
    font = TTFont(src)
    ps = family.replace(" ", "")
    names = font["name"]
    fixed = {
        1: f"{family} {style}",
        2: "Regular",
        3: f"{font['head'].fontRevision:.3f};OMNI;{ps}-{style}",
        4: f"{family} {style}",
        6: f"{ps}-{style}",
        16: family,
        17: style,
        25: ps,
    }
    for record in list(names.names):
        if record.nameID in fixed:
            names.setName(fixed[record.nameID], record.nameID, record.platformID, record.platEncID, record.langID)
        elif record.nameID >= 256 and "-" in (text := record.toUnicode()):
            # A named instance's PostScript name (ArchivoRoman-Bold).
            names.setName(f"{ps}-{text.split('-', 1)[1]}", record.nameID, record.platformID, record.platEncID, record.langID)
    font.flavor = "woff2"
    font.save(out)


if __name__ == "__main__":
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    rename(*sys.argv[1:])
