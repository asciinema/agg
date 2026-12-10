# agg - asciinema gif generator

__agg__ is a command-line tool for generating animated GIF files from terminal
session recordings.

It supports conversion from
[asciicast](https://github.com/asciinema/asciinema/blob/master/doc/asciicast-v3.md)
files produced by [asciinema recorder](https://github.com/asciinema/asciinema).
It uses Kornel Lesiński's excellent
[gifski](https://github.com/ImageOptim/gifski) library to produce optimized,
high quality GIF output with accurate frame timing.

Example GIF file generated with agg:

![Example GIF file generated with agg](demo.gif)

Notable features:

- conversion of [asciicast](https://docs.asciinema.org/manual/asciicast/v3/)
  recordings (v1, v2, v3) to animated GIF files,
- input from local files, stdin, or HTTP(S) URLs (e.g.
  [asciinema.org](https://asciinema.org) recording links),
- high-quality, optimized GIF output with accurate frame timing via the
  [gifski](https://github.com/ImageOptim/gifski) encoder,
- multiple built-in color themes (asciinema, dracula, monokai, github-dark,
  github-light, kanagawa, nord, solarized-dark, solarized-light, gruvbox-dark,
  and more),
- custom ad-hoc themes specified as hex color triplets,
- automatic use of the recording's embedded theme when present,
- configurable [font families](https://docs.asciinema.org/manual/agg/usage/#fonts)
  with sensible cross-platform defaults and implicit fallbacks for symbols,
  including automatic Nerd Font symbols rendering,
- configurable font size and line height,
- additional font directory support via `--font-dir` for fonts outside standard
  system locations,
- color emoji rendering with support for Apple Color Emoji, Noto Color Emoji,
  and other common emoji fonts,
- two selectable rendering backends: `swash` (default) and `resvg`,
- adjustable playback speed,
- idle time limiting to skip periods of inactivity,
- frame selection by time ranges, discrete positions, markers, percentages, and
  event indexes,
- looped or single-pass playback,
- configurable FPS cap and last-frame duration,
- terminal size override (cols/rows) for re-rendering at a different geometry.

Check out the [agg docs](https://docs.asciinema.org/manual/agg/) for
installation and usage overview.

### Unicode text rendering

Both `swash` and `resvg` pass the complete text from each terminal cell to
their shapers, including combining marks, variation selectors, and emoji
sequences such as 👩‍💻 and 🐻‍❄️. Terminal cell widths determine where subsequent
text starts, independently of the font's glyph advances.

A standalone non-breaking space (`U+00A0`) renders as one blank cell in both
backends, with its background, underline, and cursor styling. Both renderers
shape combining marks attached to a non-breaking space. Swash uses the
ordinary space glyph as the base to suppress visible whitespace markers.

From this checkout, try
`--font-dir fonts --font-family "JetBrains Mono,Noto Sans CJK JP,Noto Color Emoji"`
for Latin text, wide CJK characters, and color emoji. Rendering depends on the
fonts' glyph and shaping support. Font fallback can differ by backend, and a
font without an emoji ligature may render its components. Swash tries
matching faces within the configured family before moving to the next
family. For example, it can use the bitmap Noto Color Emoji face when the
COLRv1 face of the same family cannot render a glyph. Swash falls back to
the base glyph when it cannot render the whole cluster. Shaping is per cell,
so ligatures and contextual shaping cannot span terminal cells.

## Building

To download source code, build agg binary and install it in `$HOME/.cargo/bin`
run:

```sh
cargo install --git https://github.com/asciinema/agg
```

This requires the Rust toolchain (1.86 or later) with Cargo, installed via your
system package manager or [rustup](https://rustup.rs/).

Once installed, ensure `$HOME/.cargo/bin` is in your shell's `$PATH`.

Alternatively, you can build from a local checkout. First download the source
code:

```sh
git clone https://github.com/asciinema/agg
cd agg
```

The recommended way to get the toolchain is the Nix dev shell, which provides
everything needed and just works:

```sh
nix develop
```

If you don't use Nix, you need Rust with Cargo, as above.

Then build the binary with:

```sh
cargo build --release
```

This produces an executable file in _release mode_ (`--release`) at
`target/release/agg`. There are no other build artifacts so you can copy the
binary to a directory in your `$PATH`.

This checkout temporarily pins AVT to commit
[`87649f0`](https://github.com/BDisp/avt/commit/87649f06d2bea441b3fea8bbdca2e8d13e5f0eca),
the head of [AVT PR #30](https://github.com/asciinema/avt/pull/30). Cargo fetches
that Git revision on the first build. Use `cargo test --locked` to test against
the pinned revision. Switch back to the crates.io dependency once a release
includes the grapheme-aware API.

### Building with Docker

Alternatively, if you have Docker, Podman or another Docker-compatible tool
installed you can use it to build agg container image. This doesn't require Rust
toolchain installed on your machine.

Build the image with the following command:

```sh
docker build -t agg .
```

Then run agg like this:

```sh
docker run --rm -u $(id -u):$(id -g) -v $PWD:/data agg demo.cast demo.gif
```

If you use Podman in root-less mode:

```sh
podman run --rm -v $PWD:/data agg demo.cast demo.gif
```

## Development

For toolchain setup and build instructions, see [Building](#building). Run the
test suite in debug and release mode:

```sh
cargo test --locked
cargo test --release --locked
```

Run only the GIF integration tests with `cargo test --locked --test e2e`.
These tests decode GIF output from both backends and check glyph appearance,
terminal column positions, and standalone non-breaking-space styling.

To compare the renderers visually, run this entire PowerShell block from the
repository root. Each `agg` invocation writes one GIF. The example runs both
renderers with the repository fonts and with only the bitmap Noto Color Emoji
face in the supplied font directory, producing four GIFs.

```powershell
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw 'agg build failed' }

$repo = (Get-Location).Path
$agg = Join-Path $repo 'target/release/agg.exe'
$out = Join-Path $repo ('target/rendering-check-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $out -ErrorAction Stop | Out-Null
$cast = Join-Path $out 'rendering-check.cast'
@'
{"version":2,"width":26,"height":2}
[0,"o","\u001b[?25lASCII \u65e5 e\u0301 \ud83d\udc69\u200d\ud83d\udcbb \ud83d\udc3b\u200d\u2744\ufe0f\r\n\u001b[48;2;0;255;0m\u00a0\u001b[0mX\u001b[48;2;0;255;0m \u001b[0m\u001b[4m\u00a0 \u001b[0m\u00a0\u0301"]
'@ | Set-Content -LiteralPath $cast -Encoding ascii -ErrorAction Stop

$fonts = Join-Path $repo 'fonts'
$bitmap = Join-Path $out 'bitmap-fonts'
New-Item -ItemType Directory -Path $bitmap -ErrorAction Stop | Out-Null
foreach ($file in 'JetBrainsMono-Regular.ttf', 'NotoSansCJKjp-Regular.otf', 'NotoColorEmoji.ttf') {
    Copy-Item -LiteralPath (Join-Path $fonts $file) -Destination $bitmap -ErrorAction Stop
}

$fontDirs = [ordered]@{ standard = $fonts; bitmap = $bitmap }
$family = 'JetBrains Mono,Noto Sans CJK JP,Noto Color Emoji'
foreach ($variant in $fontDirs.Keys) {
    $fontDir = $fontDirs[$variant]
    foreach ($renderer in 'swash', 'resvg') {
        $gif = Join-Path $out "$variant-$renderer.gif"
        & $agg "--renderer=$renderer" "--font-dir=$fontDir" "--font-family=$family" '--font-size=24' $cast $gif
        if ($LASTEXITCODE -ne 0) { throw "agg failed for $variant/$renderer" }
        Write-Output $gif
    }
}
```

The first row should show a wide CJK character, an accented letter, and two
composed emoji. In the second row, `X` should sit between two equally blank
green cells, followed by two underlined blank cells and a visible accent.
Swash may log a COLRv1 fallback warning when using the repository fonts.
Save any GIFs you want to keep outside `target` before running `cargo clean`.

If you'd like to propose or submit any changes, please read the
[contribution guidelines](CONTRIBUTING.md) first.

## Consulting

If you're interested in customization of agg or any other asciinema component to
for your corporate needs, check [asciinema consulting
services](https://docs.asciinema.org/consulting/).

## License

© 2022 Marcin Kulik.


All code is licensed under the GPL, v3 or later. See [LICENSE](./LICENSE) file
for details.
