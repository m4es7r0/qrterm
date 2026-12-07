use std::io::{self, IsTerminal, Read, Write};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use qrcode::{Color, EcLevel, QrCode};

/// Print a QR code for a link (or any text) right in the terminal.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// Link to encode. If omitted, it is read from stdin.
    url: Option<String>,

    /// Error correction level.
    #[arg(short, long, value_enum, ignore_case = true, default_value_t = Level::M)]
    ec: Level,

    /// Swap colors: use on terminals with a light background.
    #[arg(short, long)]
    invert: bool,

    /// Use plain ASCII ("##") instead of Unicode block characters.
    #[arg(short, long)]
    ascii: bool,

    /// Width of the blank border around the code, in modules.
    #[arg(short, long, default_value_t = 2)]
    quiet_zone: usize,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum Level {
    L,
    M,
    Q,
    H,
}

impl From<Level> for EcLevel {
    fn from(l: Level) -> Self {
        match l {
            Level::L => EcLevel::L,
            Level::M => EcLevel::M,
            Level::Q => EcLevel::Q,
            Level::H => EcLevel::H,
        }
    }
}

/// A square grid of modules; `true` means the module is dark.
struct Grid {
    width: usize,
    cells: Vec<bool>,
}

impl Grid {
    fn from_code(code: &QrCode, quiet_zone: usize) -> Self {
        let inner = code.width();
        let width = inner + 2 * quiet_zone;
        let mut cells = vec![false; width * width];
        for (i, color) in code.to_colors().into_iter().enumerate() {
            let (x, y) = (i % inner, i / inner);
            cells[(y + quiet_zone) * width + x + quiet_zone] = color == Color::Dark;
        }
        Grid { width, cells }
    }

    fn dark(&self, x: usize, y: usize) -> bool {
        y < self.width && self.cells[y * self.width + x]
    }
}

/// Renders two module rows per text line using half-block characters.
///
/// By default dark modules are drawn as blank space and light modules as
/// filled blocks, which scans correctly on the usual dark terminal theme.
fn render_unicode(grid: &Grid, invert: bool) -> String {
    let mut out = String::new();
    for y in (0..grid.width).step_by(2) {
        for x in 0..grid.width {
            // A line past the bottom edge counts as quiet zone (light).
            let top = grid.dark(x, y) == invert;
            let bottom = if y + 1 < grid.width {
                grid.dark(x, y + 1) == invert
            } else {
                false
            };
            out.push(match (top, bottom) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        out.push('\n');
    }
    out
}

/// Renders one module as two ASCII characters, for terminals without
/// Unicode block glyphs.
fn render_ascii(grid: &Grid, invert: bool) -> String {
    let mut out = String::new();
    for y in 0..grid.width {
        for x in 0..grid.width {
            out.push_str(if grid.dark(x, y) == invert {
                "##"
            } else {
                "  "
            });
        }
        out.push('\n');
    }
    out
}

fn read_input(arg: Option<String>) -> Result<String, String> {
    let raw = match arg {
        Some(s) => s,
        None => {
            if io::stdin().is_terminal() {
                return Err("no link given; pass it as an argument or via stdin".into());
            }
            let mut s = String::new();
            io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| format!("failed to read stdin: {e}"))?;
            s
        }
    };
    let text = raw.trim().to_string();
    if text.is_empty() {
        return Err("link is empty".into());
    }
    Ok(text)
}

fn run(cli: Cli) -> Result<(), String> {
    let text = read_input(cli.url)?;
    let code = QrCode::with_error_correction_level(text.as_bytes(), cli.ec.into())
        .map_err(|e| format!("cannot build QR code: {e}"))?;
    let grid = Grid::from_code(&code, cli.quiet_zone);
    let rendered = if cli.ascii {
        render_ascii(&grid, cli.invert)
    } else {
        render_unicode(&grid, cli.invert)
    };
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(rendered.as_bytes())
        .and_then(|_| stdout.flush())
        .map_err(|e| format!("failed to write output: {e}"))
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("qrterm: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(text: &str, qz: usize) -> Grid {
        let code = QrCode::new(text).unwrap();
        Grid::from_code(&code, qz)
    }

    #[test]
    fn quiet_zone_is_light() {
        let g = grid("https://example.com", 2);
        for i in 0..g.width {
            assert!(!g.dark(i, 0) && !g.dark(0, i));
            assert!(!g.dark(i, g.width - 1) && !g.dark(g.width - 1, i));
        }
        // Top-left finder pattern starts right after the quiet zone.
        assert!(g.dark(2, 2));
    }

    #[test]
    fn unicode_output_size() {
        let g = grid("https://example.com", 2);
        let out = render_unicode(&g, false);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), g.width.div_ceil(2));
        assert!(lines.iter().all(|l| l.chars().count() == g.width));
    }

    #[test]
    fn ascii_output_size() {
        let g = grid("https://example.com", 1);
        let out = render_ascii(&g, true);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), g.width);
        assert!(lines.iter().all(|l| l.len() == g.width * 2));
    }

    /// Turns rendered text back into a pixel bitmap (true = dark) and decodes
    /// it with an independent QR reader.
    fn decode_rendered(rendered: &str, ascii: bool, invert: bool) -> String {
        // Each module row: `filled` says whether a glyph cell is drawn.
        let mut rows: Vec<Vec<bool>> = Vec::new();
        for line in rendered.lines() {
            if ascii {
                let b = line.as_bytes();
                rows.push((0..b.len() / 2).map(|i| b[2 * i] == b'#').collect());
            } else {
                let (mut top, mut bottom) = (Vec::new(), Vec::new());
                for c in line.chars() {
                    let (t, b) = match c {
                        '█' => (true, true),
                        '▀' => (true, false),
                        '▄' => (false, true),
                        _ => (false, false),
                    };
                    top.push(t);
                    bottom.push(b);
                }
                rows.push(top);
                rows.push(bottom);
            }
        }
        // A filled glyph is a light module by default, dark when inverted.
        let dark = |x: usize, y: usize| rows[y][x] == invert;
        const SCALE: usize = 4;
        let (w, h) = (rows[0].len(), rows.len());
        let mut img = rqrr::PreparedImage::prepare_from_bitmap(w * SCALE, h * SCALE, |x, y| {
            dark(x / SCALE, y / SCALE)
        });
        let grids = img.detect_grids();
        assert_eq!(grids.len(), 1, "expected exactly one QR code");
        grids[0].decode().unwrap().1
    }

    #[test]
    fn rendered_codes_decode_back() {
        let url = "https://example.com/path?q=привет&x=1";
        for qz in [1, 2, 4] {
            let g = grid(url, qz);
            for invert in [false, true] {
                assert_eq!(
                    decode_rendered(&render_unicode(&g, invert), false, invert),
                    url
                );
                assert_eq!(
                    decode_rendered(&render_ascii(&g, invert), true, invert),
                    url
                );
            }
        }
    }

    #[test]
    fn empty_input_rejected() {
        assert!(read_input(Some("   ".into())).is_err());
        assert_eq!(read_input(Some(" a \n".into())).unwrap(), "a");
    }
}
