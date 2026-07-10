# rustcli

Ultra-advanced Rust-based AI CLI.

## Installation

### Quick install (Linux / macOS)

```bash
curl -fsSL https://raw.githubusercontent.com/dehs05606-dotcom/rustcli/main/install.sh | bash
```

This downloads the correct prebuilt binary for your platform from the
[latest release](https://github.com/dehs05606-dotcom/rustcli/releases/latest)
and installs it to `~/.local/bin`.

Make sure `~/.local/bin` is on your `PATH`:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

#### Install options

```bash
# Install a specific version
RUSTCLI_VERSION=v1.0.0 curl -fsSL https://raw.githubusercontent.com/dehs05606-dotcom/rustcli/main/install.sh | bash

# Install to a custom directory
RUSTCLI_INSTALL=/usr/local/bin curl -fsSL https://raw.githubusercontent.com/dehs05606-dotcom/rustcli/main/install.sh | bash
```

### Build from source

Requires the [Rust toolchain](https://rustup.rs/).

```bash
cargo install --git https://github.com/dehs05606-dotcom/rustcli
```

Or clone and build manually:

```bash
git clone https://github.com/dehs05606-dotcom/rustcli
cd rustcli
cargo build --release
# binary at target/release/rustcli
```

## Usage

```bash
rustcli --help
```

## Supported platforms

| OS      | Architecture      |
| ------- | ----------------- |
| Linux   | x86_64, aarch64   |
| macOS   | x86_64, aarch64   |

## License

See [LICENSE](LICENSE).
