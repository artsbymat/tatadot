# tatadot

![Logo tatadot](assets/tatadot-logo.png)

tatadot manages dotfiles with Git from a terminal. A bare repository stores Git history and the index. The work tree is where your applications already read their configuration files, such as `$HOME` or `$HOME/.config/nvim`. You select which files to track in the TUI and edit them in place.

[English guide](docs/en.md) | [Panduan Bahasa Indonesia](docs/id.md)

![tatadot screenshot](assets/screenshot.png)

## Install from GitHub Releases

Prebuilt binaries are published for Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `aarch64`), and Windows (`x86_64` `.zip`).

> **Note:** tatadot has only been tested directly on Arch Linux. Builds for other Linux distributions, macOS, and Windows are compiled via GitHub Actions and have not been manually tested on those platforms.

For Linux and macOS (requires Git, Bash, `curl`, `tar`, and `sha256sum` or `shasum`):

```sh
curl -fsSL https://github.com/artsbymat/tatadot/releases/latest/download/install.sh | bash
```

On Windows, download the `tatadot-vX.Y.Z-x86_64-pc-windows-msvc.zip` archive from GitHub Releases, verify its checksum against `SHA256SUMS`, and extract `tatadot.exe` to a directory in your `PATH`.

The script downloads the latest release archive, verifies its SHA-256 checksum, and installs `tatadot` in `$HOME/.local/bin` without requiring sudo. If you already cloned the source from GitHub, run `bash install.sh` from the checkout.

Set `BINDIR` on the Bash side of the pipe to choose another install directory. To install a specific version, pass the repository and tag to `bash -s --`:

```sh
curl -fsSL https://github.com/artsbymat/tatadot/releases/download/v0.1.0/install.sh | BINDIR="$HOME/bin" bash -s -- artsbymat/tatadot v0.1.0
```

Run the latest release command again to update.

If `$HOME/.local/bin` is missing from your `PATH`, run:

```sh
export PATH="$HOME/.local/bin:$PATH"
tatadot --version
```

Add the export to your shell configuration to keep it for future sessions. The TUI requires an interactive terminal of at least 80 columns by 24 rows.

### Optional tools

Install `bat` for syntax-highlighted file previews. Install either `fzf` or `skim` (`sk`) to enable recursive file search with `Ctrl+F`. These tools are optional; tatadot works without them.

### Build from source

For another platform or before the first GitHub Release is published, use Git and Rust 1.88 or later with Cargo. From the source checkout, run:

```sh
cargo install --locked --path .
```

Cargo normally installs to `$HOME/.cargo/bin`. With Make installed, `make install` builds a release binary and installs it in `$HOME/.local/bin` by default.

## Start here

For a new setup, configure your Git identity and create a bare repository for your home directory:

```sh
git config --global user.name "Your Name"
git config --global user.email "you@example.com"
tatadot init -r .dotfiles -p home-dotfiles "$HOME"
tatadot -p home-dotfiles
```

Press `1` to browse files, select a file such as `.bashrc`, and press `Space` to track and stage it. Press `2` to review the diff, then `c` to commit. Enter a summary and press `Enter` or `Ctrl+S`. Press `P` to push after the first commit. If `origin` is missing, tatadot asks for its URL.

If you already have dotfiles in a remote Git repository, restore them with `tatadot clone`:

```sh
tatadot clone git@github.com:YOUR-ACCOUNT/dotfiles.git -r .dotfiles -p home-dotfiles "$HOME"
```

Replace the example URL. Clone checks out files into the chosen work tree and moves detected conflicts into a backup directory. See the guides for branch selection, backup paths, and a test restore in a separate directory.

If you already have a local bare repository and its work tree, open that pair directly. For example, when the bare repo is at `$HOME/.dotfiles`:

```sh
tatadot -r "$HOME/.dotfiles" "$HOME"
```

Use `tatadot list` to see registered projects, `tatadot --help` for command syntax, and `?` for keybindings inside the TUI. The full guides cover local Git repositories, multiple projects, daily Git operations, and troubleshooting.

## Branch switch hooks

Use Git branches for alternate dotfile setups, such as two Hyprland configurations. In the **Branches** panel, `[hook]` marks destinations with a configured script. An optional `pre_switch` script must succeed before checkout. An optional `post_switch` script runs after checkout succeeds.

See the hook configuration and test script in the [English guide](docs/en.md#branch-switch-hooks) or [panduan Bahasa Indonesia](docs/id.md#hook-perpindahan-branch).

## Publishing a release

The release workflow runs when a stable version tag such as `v0.2.1` is pushed to GitHub. It tests the tagged source, builds release archives for Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `aarch64`), and Windows (`x86_64`), and publishes them to GitHub Releases with `install.sh`, the default `config.toml`, and `SHA256SUMS`. An existing draft for the same tag is published after its assets are uploaded.

Commit the release workflow and version changes before tagging. The tag must match the version in `Cargo.toml` and `Cargo.lock`.

For version `0.1.0`, from the commit you want to release:

```sh
git tag -a v0.1.0 -m "tatadot 0.1.0"
git push origin v0.1.0
```

Check the Release workflow run in GitHub Actions. Once it succeeds, use the installer above or download the archive from GitHub Releases. For each subsequent release, use a new version and tag.
