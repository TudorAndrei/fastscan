# scanner-pdf assets

Both files are compiled into `scanner-pdf` with `include_bytes!`.

## NotoSans-Latin.ttf

The font of the invisible OCR text layer. It is Noto Sans Regular
(`fonts/NotoSans/unhinted/ttf/NotoSans-Regular.ttf` from
[notofonts.github.io](https://github.com/notofonts/notofonts.github.io)), reduced to the
characters of the OCR languages: Basic Latin, Latin-1, Latin Extended-A, the Romanian
comma-below letters (Ș ș Ț ț), spacing accents and common punctuation, € and ™.
It is 22 KB; each PDF embeds a further subset with only the glyphs it uses.

License: SIL Open Font License 1.1 ([NotoSans-OFL.txt](NotoSans-OFL.txt)). The license
declares no Reserved Font Name.

Command used to make the subset (fonttools 4):

```sh
pyftsubset NotoSans-Regular.ttf \
  --unicodes="U+0020-007E,U+00A0-017F,U+0218-021B,U+02C6-02DD,U+2010-2027,U+2030,U+2039-203A,U+20AC,U+2122" \
  --layout-features='' --no-hinting --drop-tables+=GDEF,GPOS,GSUB,DSIG \
  --name-IDs='0,1,2,3,4,5,6' --output-file=NotoSans-Latin.ttf
```

## sRGB-v2-micro.icc

The sRGB IEC61966-2.1 ICC v2 profile of the PDF/A output intent (456 bytes), from
[Compact-ICC-Profiles](https://github.com/saucecontrol/Compact-ICC-Profiles).

License: CC0 1.0 ([sRGB-v2-micro-CC0.txt](sRGB-v2-micro-CC0.txt)).
