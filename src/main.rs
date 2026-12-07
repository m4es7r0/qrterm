use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use qrcode::{Color, EcLevel, QrCode};

/// Print a QR code for a link (or any text) right in the terminal.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// Link to encode. If omitted, it is read from stdin; in a terminal,
    /// qrterm asks for links interactively, offering the clipboard first.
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

/// Longest clipboard preview shown in the prompt, in characters.
const PREVIEW_LEN: usize = 60;

/// Clipboard text, if the clipboard is reachable and holds non-blank text.
fn clipboard_text() -> Option<String> {
    let text = arboard::Clipboard::new().ok()?.get_text().ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// A one-line, terminal-safe preview of `text` for the prompt.
///
/// Control characters are replaced so that clipboard contents cannot inject
/// escape sequences into the terminal.
fn preview(text: &str) -> String {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    let mut out: String = first
        .chars()
        .take(PREVIEW_LEN)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    if first.chars().count() > PREVIEW_LEN {
        out.push('…');
    }
    let more = lines.count();
    if more > 0 {
        out.push_str(&format!(" (+{more} more lines)"));
    }
    out
}

/// Prints `question` and reads one trimmed line; `None` at end of input.
fn ask(question: &str, input: &mut impl BufRead, prompt: &mut impl Write) -> Option<String> {
    write!(prompt, "{question}")
        .and_then(|_| prompt.flush())
        .ok()?;
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim().to_string()),
    }
}

/// Asks whether to encode the clipboard `text`: `Some(true)` for Enter or
/// "y", `Some(false)` for anything else, `None` at end of input (Ctrl+D).
fn confirm_clipboard(
    text: &str,
    input: &mut impl BufRead,
    prompt: &mut impl Write,
) -> Option<bool> {
    let question = format!("Clipboard:\n  {}\nUse it? [Y/n] ", preview(text));
    let answer = ask(&question, input, prompt)?;
    Some(matches!(answer.to_lowercase().as_str(), "" | "y" | "yes"))
}

/// Trims the link and rejects blank input.
fn checked(raw: &str) -> Result<&str, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("link is empty".into());
    }
    Ok(text)
}

/// Builds the QR code for `text` and renders it with the chosen options.
fn render(text: &str, cli: &Cli) -> Result<String, String> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), cli.ec.into())
        .map_err(|e| format!("cannot build QR code: {e}"))?;
    let grid = Grid::from_code(&code, cli.quiet_zone);
    Ok(if cli.ascii {
        render_ascii(&grid, cli.invert)
    } else {
        render_unicode(&grid, cli.invert)
    })
}

fn write_out(out: &mut impl Write, rendered: &str) -> Result<(), String> {
    out.write_all(rendered.as_bytes())
        .and_then(|_| out.flush())
        .map_err(|e| format!("failed to write output: {e}"))
}

/// Interactive session for a terminal: offers the clipboard first, then asks
/// for links until an empty line or end of input. A link that cannot be
/// encoded is reported without ending the session.
fn interactive(
    cli: &Cli,
    clipboard: Option<String>,
    input: &mut impl BufRead,
    prompt: &mut impl Write,
    out: &mut impl Write,
) -> Result<(), String> {
    let mut next = None;
    if let Some(text) = clipboard {
        match confirm_clipboard(&text, input, prompt) {
            Some(true) => next = Some(text),
            Some(false) => {}
            None => return Ok(()),
        }
    }
    loop {
        if let Some(link) = next.take() {
            match render(&link, cli) {
                Ok(code) => write_out(out, &code)?,
                // Best effort: if even stderr is gone, the next prompt ends the session.
                Err(e) => _ = writeln!(prompt, "qrterm: {e}"),
            }
        }
        match ask("Link (empty to quit): ", input, prompt) {
            Some(link) if !link.is_empty() => next = Some(link),
            _ => return Ok(()),
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let raw = match &cli.url {
        Some(url) => url.clone(),
        None if io::stdin().is_terminal() => {
            return interactive(
                &cli,
                clipboard_text(),
                &mut io::stdin().lock(),
                &mut io::stderr(),
                &mut io::stdout().lock(),
            );
        }
        None => {
            let mut s = String::new();
            io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| format!("failed to read stdin: {e}"))?;
            s
        }
    };
    let code = render(checked(&raw)?, &cli)?;
    write_out(&mut io::stdout().lock(), &code)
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

    fn answer(reply: &str) -> (Option<bool>, String) {
        let mut prompt = Vec::new();
        let ok = confirm_clipboard("https://example.com", &mut reply.as_bytes(), &mut prompt);
        (ok, String::from_utf8(prompt).unwrap())
    }

    #[test]
    fn clipboard_prompt_answers() {
        for yes in ["\n", "y\n", "Y\n", "yes\n", "  YES \r\n"] {
            assert_eq!(answer(yes).0, Some(true), "{yes:?} should mean yes");
        }
        for no in ["n\n", "no\n", "x\n"] {
            assert_eq!(answer(no).0, Some(false), "{no:?} should mean no");
        }
        // End of input (Ctrl+D) must not count as pressing Enter.
        assert_eq!(answer("").0, None);
        let (_, prompt) = answer("\n");
        assert!(prompt.contains("https://example.com") && prompt.ends_with("[Y/n] "));
    }

    #[test]
    fn clipboard_preview() {
        assert_eq!(preview("https://example.com"), "https://example.com");
        let long = "x".repeat(PREVIEW_LEN + 5);
        assert_eq!(preview(&long), format!("{}…", "x".repeat(PREVIEW_LEN)));
        assert_eq!(preview("a\nb\nc"), "a (+2 more lines)");
        assert_eq!(preview("a\u{1b}[31mb\tc"), "a?[31mb?c");
    }

    /// Runs an interactive session on `typed` input; returns (stdout, prompts).
    fn session(clipboard: Option<&str>, typed: &str) -> (String, String) {
        let cli = Cli::parse_from(["qrterm"]);
        let (mut prompt, mut out) = (Vec::new(), Vec::new());
        interactive(
            &cli,
            clipboard.map(String::from),
            &mut typed.as_bytes(),
            &mut prompt,
            &mut out,
        )
        .unwrap();
        (
            String::from_utf8(out).unwrap(),
            String::from_utf8(prompt).unwrap(),
        )
    }

    fn code(text: &str) -> String {
        render(text, &Cli::parse_from(["qrterm"])).unwrap()
    }

    #[test]
    fn interactive_session() {
        let clip = Some("https://clip.example");
        // Enter accepts the clipboard, the empty link line quits.
        assert_eq!(session(clip, "\n\n").0, code("https://clip.example"));
        // Declining the clipboard leads to typing links, one code per link.
        let (out, prompt) = session(clip, "n\nhttps://a.example\n https://b.example \n\n");
        assert_eq!(out, code("https://a.example") + &code("https://b.example"));
        assert_eq!(prompt.matches("Link (empty to quit): ").count(), 3);
        // Ctrl+D at any prompt quits.
        assert_eq!(session(clip, "").0, "");
        assert_eq!(
            session(None, "https://a.example\n").0,
            code("https://a.example")
        );
        // Without a clipboard the session starts at the link prompt.
        let (_, prompt) = session(None, "");
        assert_eq!(prompt, "Link (empty to quit): ");
    }

    #[test]
    fn interactive_session_survives_bad_link() {
        let too_long = "x".repeat(8000);
        let (out, prompt) = session(None, &format!("{too_long}\nhttps://a.example\n"));
        assert!(prompt.contains("qrterm: cannot build QR code"));
        assert_eq!(out, code("https://a.example"));
    }

    #[test]
    fn empty_input_rejected() {
        assert!(checked("   ").is_err());
        assert_eq!(checked(" a \n").unwrap(), "a");
    }
}
