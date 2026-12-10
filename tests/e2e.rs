use std::fs::File;
use std::io::BufReader;

fn render(path: &str, config: agg::Config) -> anyhow::Result<Vec<u8>> {
    let input = BufReader::new(File::open(path)?);
    let mut output = Vec::new();
    agg::run(input, &mut output, config)?;

    Ok(output)
}

// Uses only the fonts bundled in the repo so results don't depend on
// fonts installed on the host.
fn config() -> agg::Config {
    agg::Config {
        font_dirs: vec!["fonts".to_string()],
        font_family: Some("JetBrains Mono".to_string()),
        show_progress_bar: false,
        ..Default::default()
    }
}

struct GifInfo {
    width: u16,
    height: u16,
    repeat: gif::Repeat,
    delays: Vec<u16>,
}

fn decode(bytes: &[u8]) -> GifInfo {
    let mut decoder = gif::DecodeOptions::new()
        .read_info(bytes)
        .expect("output is not a valid GIF");

    let mut delays = Vec::new();

    while let Some(frame) = decoder.read_next_frame().expect("failed to decode frame") {
        delays.push(frame.delay);
    }

    GifInfo {
        width: decoder.width(),
        height: decoder.height(),
        repeat: decoder.repeat(),
        delays,
    }
}

#[test]
fn renders_valid_gif_with_swash() {
    let bytes = render("tests/fixtures/e2e.cast", config()).unwrap();
    let info = decode(&bytes);

    // 24x6 grid + 1 col / 0.5 row padding per side, 9.6x22.4 px cells
    // (font size 16, line height 1.4): 26*9.6 x 7*22.4, rounded up.
    assert_eq!(info.width, 250);
    assert_eq!(info.height, 157);

    assert_eq!(info.repeat, gif::Repeat::Infinite);

    // The cast has 3 visual states 1s apart, held for the default 3s at
    // the end. gifski merges consecutive identical frames, so unmerged
    // delays also prove each state rendered visibly distinct pixels.
    assert_eq!(info.delays, vec![100, 100, 300]);
}

#[test]
fn renders_valid_gif_with_resvg() {
    let mut config = config();
    config.renderer = agg::Renderer::Resvg;

    let bytes = render("tests/fixtures/e2e.cast", config).unwrap();
    let info = decode(&bytes);

    // Same grid as the swash test; resvg rounds 249.6x156.8 down.
    assert_eq!(info.width, 249);
    assert_eq!(info.height, 156);

    assert_eq!(info.repeat, gif::Repeat::Infinite);
    assert_eq!(info.delays, vec![100, 100, 300]);
}

#[test]
fn rejects_invalid_terminal_size() {
    let cast = r#"{"version": 2, "width": 0, "height": 24}"#;
    let mut output = Vec::new();

    assert!(agg::run(cast.as_bytes(), &mut output, config()).is_err());
}

#[test]
fn renders_cursor_only_updates() {
    // Reproduce with either --renderer swash or --renderer resvg:
    // cargo run -- tests/fixtures/cursor-only.cast target/cursor-only.gif \
    //   --font-dir fonts --font-family "JetBrains Mono" --renderer swash
    for renderer in [agg::Renderer::Swash, agg::Renderer::Resvg] {
        let config = agg::Config {
            renderer,
            ..config()
        };

        let bytes = render("tests/fixtures/cursor-only.cast", config).unwrap();
        let info = decode(&bytes);

        // Text stays unchanged. Showing, moving, and hiding the cursor must each
        // survive visual deduplication and render distinct consecutive frames.
        assert_eq!(info.delays, vec![100, 100, 100, 300]);
    }
}

#[test]
fn rejects_zero_dimension_overrides_for_ranges_and_positions() {
    let cast = "{\"version\":2,\"width\":8,\"height\":3}\n[0.0,\"o\",\"text\"]\n";

    for selection in ["..", "0"] {
        for (cols, rows) in [(0, 3), (8, 0)] {
            let config = agg::Config {
                cols: Some(cols),
                rows: Some(rows),
                selection: selection.parse().unwrap(),
                ..config()
            };

            let mut output = Vec::new();
            let error = agg::run(cast.as_bytes(), &mut output, config).unwrap_err();

            assert_eq!(
                error.downcast_ref::<avt::InvalidSize>(),
                Some(&avt::InvalidSize { cols, rows })
            );

            assert!(output.is_empty());
        }
    }
}

#[test]
fn renders_standalone_non_breaking_spaces_as_blank_cells() {
    let cast = concat!(
        r#"{"version":2,"width":8,"height":1}"#,
        "\n",
        r#"[0,"o","\u001b[48;2;0;255;0m\u00a0\u001b[0mX\u001b[48;2;0;255;0m \u001b[0m\u001b[4m\u00a0 \u001b[0m\u00a0\u0301\u00a0\u001b[1;7H"]"#,
        "\n",
    );

    for (name, renderer) in [
        ("swash", agg::Renderer::Swash),
        ("resvg", agg::Renderer::Resvg),
    ] {
        let config = agg::Config {
            renderer,
            font_size: 30,
            ..config()
        };
        let mut bytes = Vec::new();
        agg::run(cast.as_bytes(), &mut bytes, config).unwrap();
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(&bytes[..]).unwrap();
        let frame = decoder.read_next_frame().unwrap().unwrap();
        assert_eq!(
            (frame.left, frame.top, frame.width, frame.height),
            (0, 0, 180, 84)
        );

        let cell_pixels = |col: usize| {
            // Probe inside cell edges to avoid subpixel rounding of SVG rectangles.
            let x = 18 + col * 18;
            (22..62).flat_map(move |y| {
                (x + 1..x + 17).map(move |x| {
                    let start = (y * 180 + x) * 4;
                    &frame.buffer[start..start + 3]
                })
            })
        };
        let green = |p: &[u8]| p[0] < 30 && p[1] > 220 && p[2] < 30;
        let bright = |p: &[u8]| p.iter().all(|&channel| channel > 110);

        assert!(
            cell_pixels(0).all(green),
            "{name}: non-breaking space painted ink"
        );
        assert!(cell_pixels(1).any(bright), "{name}: the following X moved");
        assert!(cell_pixels(2).all(green), "{name}: ordinary space control");
        assert!(
            cell_pixels(4).any(bright),
            "{name}: ordinary-space underline"
        );
        assert!(
            cell_pixels(3)
                .zip(cell_pixels(4))
                .all(|(a, b)| { a.iter().zip(b).all(|(&a, &b)| a.abs_diff(b) <= 8) }),
            "{name}: non-breaking-space underline differs"
        );
        assert!(
            cell_pixels(5).any(bright),
            "{name}: combining mark disappeared"
        );
        assert!(
            cell_pixels(6).all(|p| p.iter().all(|&c| c > 210)),
            "{name}: cursor cell contains ink"
        );
    }
}

#[test]
fn renders_grapheme_clusters_in_their_terminal_columns() {
    // Identical columns in both rows, with first-scalar controls on row 1.
    // The marker after the emoji uses a solid background to locate it after
    // GIF quantization, independently of the shape of the border glyph.
    let marker = "\x1b[48;2;0;255;0m│\x1b[0m";
    // Noto Sans CJK JP supplies a distinct glyph for 辻 with VS17.
    let output =
        format!("\x1b[?25lA日e\u{301}🙂👩‍💻 🐻‍❄️ 1️⃣ 辻\u{e0100}{marker}\r\nA日e🙂👩 🐻 1  辻{marker}");
    let cast = format!(
        "{{\"version\":2,\"width\":20,\"height\":2}}\n{}\n",
        serde_json::json!([0.0, "o", output])
    );

    for renderer in [agg::Renderer::Swash, agg::Renderer::Resvg] {
        let config = agg::Config {
            renderer: renderer.clone(),
            font_family: Some("JetBrains Mono,Noto Sans CJK JP,Noto Color Emoji".to_owned()),
            font_size: 30,
            line_height: 1.4,
            ..config()
        };

        let mut bytes = Vec::new();
        agg::run(cast.as_bytes(), &mut bytes, config).unwrap();
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(&bytes[..]).unwrap();
        let frame = decoder.read_next_frame().unwrap().unwrap();
        assert_eq!(
            (frame.left, frame.top, frame.width, frame.height),
            (0, 0, 396, 126)
        );

        let pixel = |x: usize, y: usize| {
            let start = (y * usize::from(frame.width) + x) * 4;
            &frame.buffer[start..start + 3]
        };
        let green = |p: &[u8]| p[0] < 30 && p[1] > 220 && p[2] < 30;
        let ink = |p: &[u8]| p[0].max(p[1]).max(p[2]) > 105;
        let color = |p: &[u8]| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 42;
        let cell_pixels = |row: usize, col: usize, columns: usize| {
            let y = 21 + row * 42;
            let x = 18 + col * 18;
            (y..y + 42).flat_map(move |y| (x..x + columns * 18).map(move |x| pixel(x, y)))
        };

        for row in 0..2 {
            assert!(
                green(pixel(18 + 17 * 18 + 2, 24 + row * 42)),
                "marker shifted"
            );
            for gap in [8, 11, 14] {
                assert!(
                    cell_pixels(row, gap, 1).all(|p| !ink(p)),
                    "glyph spilled into column {gap}"
                );
            }
            for (col, columns) in [(0, 1), (1, 2), (3, 1), (4, 2), (6, 2), (9, 2), (12, 2)] {
                assert!(
                    cell_pixels(row, col, columns).any(ink),
                    "missing glyph in column {col}"
                );
            }
        }

        for (col, columns) in [(3, 1), (6, 2), (9, 2), (12, 2), (15, 2)] {
            let changed = cell_pixels(0, col, columns)
                .zip(cell_pixels(1, col, columns))
                .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 40))
                .count();
            assert!(
                changed > 8,
                "cluster at column {col} matches its first scalar ({})",
                if renderer == agg::Renderer::Swash {
                    "swash"
                } else {
                    "resvg"
                }
            );
        }

        for col in [4, 6, 9, 12] {
            assert!(
                cell_pixels(0, col, 2).any(color),
                "no color emoji at column {col}"
            );
        }
    }
}
