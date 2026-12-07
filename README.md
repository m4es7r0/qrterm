# qrterm

A CLI tool that takes a link and prints its QR code right in the terminal.
Works on Linux, macOS and Windows.

## Install

On Linux and macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/m4es7r0/qrterm/main/install.sh | sh
```

The script picks the right build for your OS and CPU from the latest
[release](https://github.com/m4es7r0/qrterm/releases), puts `qrterm` into
`~/.local/bin` and tells you how to add that directory to `PATH` if it is
not there yet. Run it again to update. Without `curl` it uses `wget`.

Options are passed as environment variables:

```bash
# A specific version
curl -fsSL https://raw.githubusercontent.com/m4es7r0/qrterm/main/install.sh | QRTERM_VERSION=v0.2.0 sh

# Another directory, e.g. system-wide
curl -fsSL https://raw.githubusercontent.com/m4es7r0/qrterm/main/install.sh | sudo QRTERM_INSTALL_DIR=/usr/local/bin sh
```

On Windows, download `qrterm-<version>-x86_64-pc-windows-msvc.zip` from the
[releases page](https://github.com/m4es7r0/qrterm/releases), unpack
`qrterm.exe` and put it in a folder that is in `PATH`.

To uninstall, delete the binary: `rm ~/.local/bin/qrterm`.

## Usage

```bash
qrterm https://example.com
```

The link can also come from stdin:

```bash
echo https://example.com | qrterm
```

### Interactive mode

Run `qrterm` in a terminal without a link and it turns into a dialog. It
first offers what is in the clipboard, then asks for links one by one:

```text
$ qrterm
Clipboard:
  https://example.com/some/long/link
Use it? [Y/n]
█████████████████████████████
...
Link (empty to quit): https://github.com
█████████████████████████████
...
Link (empty to quit):
$
```

- Enter or `y` encodes the clipboard, `n` lets you type a link instead.
- An empty line, Ctrl+D or Ctrl+C quits.
- A link that cannot be encoded (e.g. too long) prints an error and the
  dialog goes on.
- If the clipboard is empty or unavailable (e.g. over SSH without X11), the
  dialog starts right at the `Link` prompt.
- Options apply here too: `qrterm -i -a` draws every code in that style.

Options:

| Flag | Purpose |
|------|---------|
| `-i`, `--invert` | Swap colors, for terminals with a light background |
| `-a`, `--ascii` | Draw with `##` instead of Unicode blocks, if the terminal font lacks them |
| `-e`, `--ec <l\|m\|q\|h>` | Error correction level (default `m`) |
| `-q`, `--quiet-zone <N>` | Width of the blank border around the code, in modules (default 2) |

Colors are tuned for a dark terminal theme by default. If the code does not
scan on a light background, add `--invert`.

## Building

Requires Rust 1.85+ (edition 2024).

```bash
cargo build --release
```

The binary ends up in `target/release/qrterm` (`qrterm.exe` on Windows).
To install it into `~/.cargo/bin`:

```bash
cargo install --path .
```

### With make

On Linux and macOS the common commands are collected in the `Makefile`
(`make` with no arguments lists them):

```bash
make run URL=https://example.com              # build and print a QR code
make run URL=https://example.com ARGS="-i -a" # with options
echo https://example.com | make run           # link from stdin
make run                                      # interactive mode
make demo                                     # sample code in every style
make check                                    # fmt, clippy and tests, as in CI
make install                                  # install into ~/.cargo/bin
```

## Releases

Pushing a `v*` tag makes GitHub Actions build binaries for Linux (x86_64,
aarch64, static musl), macOS (Intel and Apple Silicon) and Windows (x86_64)
and attach them to the release.
