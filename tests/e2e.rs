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
fn renders_sixel_with_swash() {
    check_sixel(|| agg::Renderer::Swash);
}

#[test]
fn renders_sixel_with_resvg() {
    check_sixel(|| agg::Renderer::Resvg);
}

fn check_sixel(renderer: fn() -> agg::Renderer) {
    let path = "tests/fixtures/sixel.cast";
    let sixel_config = || agg::Config {
        renderer: renderer(),
        font_size: 20,
        ..config()
    };
    let animation = render(path, sixel_config()).unwrap();

    // The Sixel event changes only the raster plane. It must survive
    // visual deduplication and produce its own frame.
    assert_eq!(decode(&animation).delays, vec![100, 100, 100, 300]);

    let frame_at = |time: &str| {
        let config = agg::Config {
            selection: time.parse().unwrap(),
            ..sixel_config()
        };
        let bytes = render(path, config).unwrap();
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(bytes.as_slice()).unwrap();
        let width = usize::from(decoder.width());
        let frame = decoder.read_next_frame().unwrap().unwrap();
        assert_eq!(frame.left, 0);
        assert_eq!(frame.top, 0);
        assert_eq!(usize::from(frame.width), width);
        let pixels = frame.buffer.to_vec();
        move |x: usize, y: usize| {
            let offset = 4 * (y * width + x);
            [pixels[offset], pixels[offset + 1], pixels[offset + 2]]
        }
    };

    let before = frame_at("0");
    let placed = frame_at("1");
    let covered = frame_at("2");
    let scrolled = frame_at("3");
    let is_red = |[r, g, b]: [u8; 3]| r > 230 && g < 25 && b < 25;

    // At font size 20 both backends use 12 x 28 px cells. With padding,
    // the cursor at column 4, row 3 anchors the image at (48, 70).
    for y in 70..88 {
        for x in 48..72 {
            assert!(is_red(placed(x, y)), "missing red pixel at ({x}, {y})");
        }
    }
    assert!(!is_red(placed(47, 70)));
    assert!(!is_red(placed(48, 69)));
    assert_eq!(placed(78, 76), before(78, 76));
    assert!(before(78, 76)[2] > before(78, 76)[0]);

    // The X removes the raster from its cell while leaving the next cell.
    let mut saw_text = false;
    for y in 70..98 {
        for x in 48..60 {
            let pixel = covered(x, y);
            assert!(!is_red(pixel));
            saw_text |= pixel.into_iter().all(|channel| channel > 180);
        }
    }
    assert!(saw_text, "missing the X");
    assert!(is_red(covered(65, 76)));

    // Scrolling moves the surviving part of the image up one row.
    assert!(is_red(scrolled(65, 48)));
    assert!(!is_red(scrolled(65, 76)));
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
