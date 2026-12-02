# Using tatadot

[README](../README.md) | [Bahasa Indonesia](id.md)

## Installation

> **Note:** tatadot has only been tested directly on Arch Linux. Prebuilt binaries for other Linux distributions, macOS (`x86_64`, `aarch64`), and Windows (`x86_64`) are built via GitHub Actions and have not been manually tested on those platforms.

You can install a prebuilt binary from GitHub Releases (Linux and macOS via `install.sh`, or Windows via the `.zip` archive), or build from source. To build from source, you need Git, Rust 1.88 or later with Cargo, and an interactive terminal at least 80 columns by 24 rows. From the root of the tatadot source repository:

```sh
git --version
cargo --version
cargo install --locked --path .
tatadot --version
```

Cargo normally puts the binary in `$HOME/.cargo/bin`. For Bash or another POSIX-style shell, run `export PATH="$HOME/.cargo/bin:$PATH"` if the command is unavailable. Add that line to your shell configuration to retain it in new sessions. If you prefer Make, `make install` uses `$HOME/.local/bin` by default and accepts a custom directory, for example `make install BINDIR="$HOME/bin"`. You can also build with `cargo build --release --locked` and run `./target/release/tatadot` from the repository.

## How the files are organized

- The **work tree** contains the files your applications read. It can be your home directory, an application config directory, or a separate directory for testing a restore.
- The **bare repository** stores Git history, branches, and the index used to stage changes. For a home work tree, `-r .dotfiles` puts it at `$HOME/.dotfiles`.
- A **project** is a named pair of work tree and bare repository in tatadot's local `config.toml`. The alias is local to the machine and can be reused on another machine.

Commands in this guide use a POSIX-style shell. Replace example paths, names, emails, and remote URLs with your own values. The sections below describe separate starting points. Use the one that matches where your files and Git history live.

## Start with files that Git does not manage yet

### Set your Git identity

```sh
git config --global user.name "Your Name"
git config --global user.email "you@example.com"
```

Both `init` and `clone` check the Git identity. To set it only for the new bare repository, pass `-n "Your Name" -e "you@example.com"` to either command. You can supply either flag individually if the other value is already configured. Git identity is the author name and email for commits. Remote access uses your SSH key or HTTPS credentials.

### Create and open a project

```sh
tatadot init -r .dotfiles -p home-dotfiles "$HOME"
tatadot -p home-dotfiles
```

The work tree must already exist for `init`. A relative `-r` path is resolved inside the work tree. Use an unused path for the bare repository. If you omit `-b`, `init` derives a branch name from the machine, such as `linux-laptop`. Pass `-b laptop` to choose a specific name. Without a work-tree argument the CLI uses the current directory.

The short form `tatadot -r .dotfiles "$HOME"` opens an existing bare repo. If the path is missing and no setup options are given, it asks before initializing. Use `init` when you intend to create a repository.

### Track files and make your first commit

1. In **File Manager** (`1`), select a file such as `.bashrc` and press `Space`. This adds it to the index, so it is already staged. Select files individually when a directory contains a mixture of settings, caches, and credentials.
2. In **Working Directory** (`2`), check the staged files and their diffs. Press `Enter` to focus the diff and `Esc` to return. Untracked files stay out of the Working Directory panel, so use File Manager to find them.
3. Press `c`, enter a summary such as `Track shell configuration`, and press `Enter` from the summary field or `Ctrl+S` from either field. Use `Tab` to enter an optional description.

Review diffs for passwords, tokens, and private keys before committing or pushing. Removing a file later leaves its earlier contents in Git history.

### Publish to a remote

Create an empty repository on your Git hosting service. From any TUI panel, press uppercase `P` after your first commit. When asked for `origin`, enter the repository URL. tatadot adds the remote and attempts to push. The first successful push for a branch without an upstream sets one on `origin`.

You can also set `origin` at initialization by adding `-u git@github.com:YOUR-ACCOUNT/dotfiles.git` to the `tatadot init` command. If the remote already contains the dotfiles history you want to keep, use the restore workflow below.

## Restore an existing Git repository

### Restore from a remote

Use this on another machine or when your dotfiles are already committed to a Git remote. The source can be a regular hosted Git repository. tatadot creates a **local bare clone** and checks out files into the work tree.

```sh
tatadot clone git@github.com:YOUR-ACCOUNT/dotfiles.git \
  -r .dotfiles -p home-dotfiles "$HOME"
tatadot -p home-dotfiles
```

- Without `-b`, clone uses the source repository's default branch.
- Add `-b laptop` to restore an existing `laptop` branch. If that branch does not exist, tatadot creates it locally from the default branch. Check the CLI summary to see which branch was used.
- The bare destination must be unused. Clone can create a missing work-tree directory.
- Existing files at paths being checked out are moved to `<work-tree>/.dotfiles-backup/<timestamp>/` when conflicts are detected. The original relative paths are kept inside the backup. To choose a location, add `--backup-dir "$HOME/dotfiles-restore-backup"` to the clone command and use a fresh directory. Relative backup paths are resolved from the work tree.

To inspect a restore before applying it to your home directory, use a separate work tree and alias:

```sh
tatadot clone git@github.com:YOUR-ACCOUNT/dotfiles.git \
  -r .dotfiles -p restore-test "$HOME/dotfiles-restore-test"
tatadot -p restore-test
```

Inspect both the files and the clone summary before repeating the command with your actual work tree. After restoring into a populated work tree, compare the backup files with the checked-out versions and merge any local settings you want to retain. For example, if `.bashrc` was backed up, compare it with the new file using `diff -u` and the exact backup path printed by clone.

### Restore from a local regular Git repository

Pass the absolute path of the source repository to `clone`. This is useful if you previously kept your configuration in a standard checkout.

```sh
tatadot clone "$HOME/src/dotfiles" \
  -r .dotfiles -p restored-dotfiles "$HOME/dotfiles-restore-test"
```

Commit the changes you want to bring over first. Clone reads committed Git history and sets the local source path as `origin`. If the source repository stores files under paths such as `bash/.bashrc`, those paths are reproduced as-is. Check the layout before using your home directory as the work tree. To push to a hosted remote later, update the URL in the bare repo:

```sh
git --git-dir="$HOME/dotfiles-restore-test/.dotfiles" remote set-url origin \
  git@github.com:YOUR-ACCOUNT/dotfiles.git
```

### Open an existing local bare repository

Use this if your files are already in the intended work tree and you already have its bare Git repository, for example from a manual bare-dotfiles setup:

```sh
git --git-dir="$HOME/.dotfiles" rev-parse --is-bare-repository
tatadot -r "$HOME/.dotfiles" "$HOME"
```

The first command should print `true`. Opening an existing pair uses its current Git index and work tree. To restore files from a bare repo that you only have as a backup, pass that repo's absolute path to `tatadot clone` and choose a separate bare destination, as in the local restore example above.

To add an existing pair to `tatadot list` and open it by alias, add a `[[repos]]` entry as shown under [Configuration](#configuration). Confirm the paths before staging changes.

## Configuration

tatadot splits static UI preferences from dynamic per-machine repository registrations into two files:

- **UI config (`config.toml`)**: `$XDG_CONFIG_HOME/tatadot/config.toml` (defaults to `~/.config/tatadot/config.toml`). Stores `[ui]`, `[ui.theme]`, and `[ui.keybinds]`. tatadot never modifies this file, so it is safe to track in your dotfiles repository. Override with `TATADOT_CONFIG`.
- **Registered repos (`repos.toml`)**: `$XDG_STATE_HOME/tatadot/repos.toml` (defaults to `~/.local/state/tatadot/repos.toml` on Linux, local app data on macOS/Windows). Stores `[[repos]]` and `branch_hooks`, updated automatically by `init`, `clone`, and `remove`. Override with `TATADOT_REPOS` (or automatically derived alongside `TATADOT_CONFIG` when that is set). Existing `[[repos]]` entries in a legacy `config.toml` still load automatically until `repos.toml` is created.

`config.toml`:

```toml
[ui]
show_hidden = true
recursive_search = "auto"
recursive_search_scope = "root"
```

`repos.toml` (use absolute paths; TOML values do not expand shell variables or `~`):

```toml
[[repos]]
name = "home-dotfiles"
work_tree = "/home/alex"
bare_repo = "/home/alex/.dotfiles"

[[repos]]
name = "nvim-config"
work_tree = "/home/alex/.config/nvim"
bare_repo = "/home/alex/.local/share/tatadot/nvim.git"
default_branch = "laptop"
```

`show_hidden` defaults to `true`. `default_branch` is optional and appears in the project list when set. Opening a project keeps the branch currently checked out in Git.

```sh
tatadot list
tatadot -p home-dotfiles
tatadot -p nvim-config
tatadot "$HOME/.config/nvim"
```

Open a project by alias with `-p`, by an explicit pair with `-r PATH WORK_TREE`, or by its exact work-tree path. With no path, tatadot uses the current directory. If multiple registered projects share a work tree, choose one with `-p` or `-r`. With no matching registration, tatadot looks for `.dotfiles` in the selected work tree.

To create a separate project for Neovim, assuming its config directory already exists:

```sh
tatadot init -r "$HOME/.local/share/tatadot/nvim.git" \
  -p nvim-config "$HOME/.config/nvim"
```

To unregister that project, run `tatadot remove nvim-config`. Its files, history, and bare repo stay on disk. Run `tatadot list` to confirm which aliases are registered.

### Custom colorscheme

All TUI colors can be customized under `[ui.theme]` in `config.toml`. Every field is optional; omitted keys fall back to the base palette under `[ui.theme]`, and then to terminal-native ANSI defaults (`reset` keeps terminal transparency).

Supported color values:

- Hex RGB: `"#rrggbb"` or `"#rgb"` (e.g. `"#a6e3a1"`, `"#f0a"`)
- ANSI names: `"reset"`, `"black"`, `"red"`, `"green"`, `"yellow"`, `"blue"`, `"magenta"`, `"cyan"`, `"gray"`, `"dark_gray"`, `"light_red"`, `"light_green"`, `"light_yellow"`, `"light_blue"`, `"light_magenta"`, `"light_cyan"`, `"white"`
- 256-color index: `"0"`..`"255"`

```toml
[ui.theme]
# Base surface, text, borders, selection, and semantic accents
bg = "reset"
fg = "reset"
muted = "dark_gray"
dim = "dark_gray"
white = "white"
border_active = "green"
border_inactive = "dark_gray"
title_active = "green"
title_inactive = "yellow"
counter_active = "green"
counter_inactive = "dark_gray"
selection_bg = "dark_gray"
# selection_fg = "white"
selection_inactive_bg = "reset"
# selection_inactive_fg = "gray"
green = "green"
yellow = "yellow"
cyan = "cyan"
blue = "blue"
red = "red"
magenta = "magenta"

[ui.theme.header]
# bg, logo, separator, text, branch, sync, remote, stash, busy

[ui.theme.footer]
# bg, hint, meta, toast_ok, toast_error, switch_status

[ui.theme.file_manager]
# subbar_bg, search_bg, search_query, subbar_text, dir, file, ignored, symlink,
# badge_tracked, badge_modified, badge_staged, badge_untracked, badge_nested_git

[ui.theme.working_dir]
# subbar_bg, subbar_text, clean, index_status, worktree_status,
# path, path_staged, path_deleted, additions, deletions, new_label

[ui.theme.branches]
# current, other, hook_badge, upstream, sync_clean, sync_ahead, sync_behind, empty

[ui.theme.commits]
# hash_pushed, hash_unpushed, cherry_pick, subject, empty_title, empty_hint,
# graph = ["#f38ba8", "#f9e2af", "#89dceb", "#a6e3a1", "#cba6f7", "#89b4fa"],
# authors = ["#f38ba8", "#f9e2af", "#89dceb", "#cba6f7", "#a6e3a1"]

[ui.theme.diff]
# bg, added, removed, hunk, header, file_header, meta, context, line_number,
# preview_header, preview_dir, preview_file, preview_notice, scrollbar_thumb, scrollbar_track

[ui.theme.modal]
# bg, fg, border, border_unfocused, border_info, border_warning, border_error, border_accent,
# hint, prompt, input_prefix, input_hint, command_preview, confirm_ok, confirm_cancel,
# summary_warn, summary_over, help_global, help_file_manager, help_working_dir, help_git
```

### Custom keybinds

All TUI keybinds can be customized under `[ui.keybinds]` in `config.toml`. Every key is optional and falls back to its default. Each value accepts a single key string (`"q"`), a list of keys (`["j", "down"]`), or an empty list (`[]`) to disable the action.

Supported key names:

- Printable characters (case-sensitive): `"j"`, `"G"`, `"?"`, `"/"`, `"~"`, `"+"`
- Modifiers: `"ctrl+..."`, `"alt+..."`, `"shift+..."` (e.g. `"ctrl+f"`, `"shift+tab"`, `"alt+j"`)
- Special keys: `"space"`, `"enter"`, `"esc"`, `"tab"`, `"shift+tab"` (`"backtab"`), `"backspace"`, `"delete"`, `"insert"`, `"up"`, `"down"`, `"left"`, `"right"`, `"home"`, `"end"`, `"pageup"`, `"pagedown"`, `"f1"`..`"f24"`

```toml
[ui.keybinds.global]
# quit = "q", force_quit = "ctrl+c", help = "?", hook_output = "O",
# panel_1 = "1", panel_2 = "2", panel_3 = "3", panel_4 = "4", panel_5 = "5",
# next_panel = "tab", prev_panel = "shift+tab",
# column_left = "H", column_right = "L",
# refresh = ["R", "f5"], fetch = "f", pull = "p", push = "P"

[ui.keybinds.navigation]
# down = ["j", "down"], up = ["k", "up"], top = ["g", "home"], bottom = ["G", "end"]

[ui.keybinds.file_manager]
# open = "enter", enter_dir = ["l", "right"], parent = ["backspace", "h", "left"],
# root = "~", toggle_hidden = ".", search = "/", clear_search = "esc",
# search_confirm = "enter", search_cancel = "esc", recursive_search = "ctrl+f",
# track = ["space", "a"], untrack = "u", edit = "e"

[ui.keybinds.working_dir]
# inspect_diff = "enter", toggle_stage = "space", toggle_stage_all = "a",
# commit = "c", commit_editor = "C", amend = "A", discard = "d",
# stash_push = "s", stash_manager = "S", edit = "e"

[ui.keybinds.branches]
# checkout = ["space", "enter"], new = "n", rename = "r",
# delete = "d", force_delete = "D", merge = "M", rebase = "b"

[ui.keybinds.commits]
# inspect_diff = "enter", checkout = "space", copy_hash = "y",
# cherry_pick_copy = "c", cherry_pick_paste = "v", cherry_pick_clear = "esc",
# rebase_interactive = "i", revert = "t", drop = "d"

[ui.keybinds.diff]
# back = "esc", half_page_down = "ctrl+d", half_page_up = "ctrl+u",
# page_down = "pagedown", page_up = "pageup",
# scroll_left = ["h", "left"], scroll_right = ["l", "right"]

[ui.keybinds.modal]
# close = ["esc", "enter", "q", "?"],
# confirm_yes = ["y", "Y", "enter"], confirm_no = ["n", "N", "esc"],
# input_confirm = "enter", input_cancel = "esc",
# commit_submit = "ctrl+s", commit_submit_summary = "enter",
# commit_toggle_field = ["tab", "shift+tab"], commit_close = "esc",
# stash_close = ["esc", "q"], stash_apply = "space", stash_pop = "g", stash_drop = "d",
# hook_close = ["esc", "O", "q"], hook_page_up = "pageup", hook_page_down = "pagedown",
# hook_left = ["h", "left"], hook_right = ["l", "right"]
```

### Branch switch hooks

Add this table under the appropriate `[[repos]]` entry in `repos.toml`. Tatadot matches the destination branch by its exact name.

```toml
[repos.branch_hooks."cachyos-lenovo/hyprland-minimalist"]
pre_switch = "/home/alex/.config/tatadot/hooks/check-minimalist.sh"
post_switch = "/home/alex/.config/tatadot/hooks/reload-hyprland.sh"
```

The **Branches** panel shows `[hook]` when either script is configured. When you switch with Enter, Space, or a double-click, Tatadot runs each script in the work-tree with the source branch as its first argument (empty for detached HEAD) and the destination as its second. Tatadot waits for `pre_switch` to succeed before checking out and runs `post_switch` after a successful checkout. The active branch indicator updates as soon as checkout succeeds, while `post_switch` can still be running. If `post_switch` fails, the destination branch stays active.

Use absolute paths to trusted executable scripts that are untracked on every branch. Because `repos.toml` lives in the local state directory outside your dotfiles, hook definitions stay machine-local. Changes take effect after restarting Tatadot.

Scripts run without interactive input or a timeout. While Tatadot waits, the footer spinner shows the current stage and the time since that stage started. Redirect stdout and stderr if a hook starts a long-running background process such as Waybar.

Press uppercase `O` to open **Hook output** during or after the switch. The popup keeps the latest 256 lines from the most recent hooked switch, including stderr. Use the arrow keys or mouse wheel to scroll, `End` to follow new output, and `Esc` to close. You can still navigate the panels while the hook runs. Operations that can change the repo become available again after the switch finishes.

For a quick test, save this script as `~/.config/tatadot/hooks/test-post-switch.sh`. Set `post_switch` to its absolute path. Omit `pre_switch` if you only want to test the post-switch hook.

```sh
#!/bin/sh
set -eu

cache_dir=${XDG_CACHE_HOME:-"$HOME/.cache"}/tatadot
mkdir -p "$cache_dir"
printf 'post-switch %s -> %s\n' "${1:-detached HEAD}" "$2" | tee -a "$cache_dir/switch-test.log"
```

```sh
chmod +x "$HOME/.config/tatadot/hooks/test-post-switch.sh"
tail -F "${XDG_CACHE_HOME:-$HOME/.cache}/tatadot/switch-test.log"
```

Switch to the configured branch. The log should show the source and destination. Switch to a branch without a hook and the log should stay unchanged.

## Using the TUI

Keys are case-sensitive. Press `1` through `5` to focus a panel, `Tab` or `Shift+Tab` to cycle between panels, and `H` or `L` to move between columns. In lists, use `j` and `k` or the arrow keys. `g` and `G` jump to the top and bottom. Press `?` for help, `R` or `F5` to refresh after changes outside the TUI, and `q` or `Ctrl+C` to quit.

### File Manager (1)

| Key                    | Action                                                                                             |
| ---------------------- | -------------------------------------------------------------------------------------------------- |
| `Enter`, `l`, Right    | Open the selected directory. On a file, `Enter` focuses its preview.                               |
| `Backspace`, `h`, Left | Go up one directory, stopping at the work-tree root.                                               |
| `~`                    | Go to the work-tree root.                                                                          |
| `/`, `Enter`, `Esc`    | Start filtering the current directory, keep the filter, or clear it.                               |
| `Ctrl+F`               | Open recursive search with the configured scope.                                                   |
| `.`                    | Toggle hidden files.                                                                               |
| `Space`, `a`           | Track and stage a file or directory.                                                               |
| `u`                    | Remove a path from the Git index while keeping it on disk. Commit the staged removal to record it. |
| `e`                    | Open the selected file in the editor chosen by `VISUAL`, then `EDITOR`, then `vi`.                 |

The File Manager hides the active bare repo. When tracking a directory, inspect its contents before confirming. For machine-specific files that should stay local, add patterns to the bare repo's `info/exclude`. Use a tracked `.gitignore` if you want to share the patterns across machines. Ignore rules apply to untracked files.

For recursive search, install `fzf` or skim (the `sk` executable). Under `[ui]` in `config.toml`, set `recursive_search = "auto"` (the default), `"fzf"`, `"skim"`, or `"disabled"`. Auto tries `fzf` first, then `sk` if `fzf` is missing. Press `Ctrl+F` to search, `Enter` to jump to the selected file and preview it, or `Esc` to return. The picker respects the current hidden-file setting and skips `.git`, the active bare repo, and symlinks. Use `/` to filter the current directory without a picker.

Set `recursive_search_scope = "root"` to search the whole work tree (the default), or `"current"` to search recursively from the directory open in File Manager. Both scopes use the same exclusions.

### Working Directory (2)

| Key      | Action                                                                                                                              |
| -------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `Space`  | Stage or unstage the selected file. Unstaging a newly added file can ask for confirmation and keeps the file on disk.               |
| `a`      | Stage all tracked changes if any are unstaged. If all are already staged, unstage them.                                             |
| `Enter`  | Focus the selected file's diff.                                                                                                     |
| `c`, `C` | Commit staged changes using the TUI form or Git's external editor.                                                                  |
| `A`      | Amend the last commit after confirmation. Amend changes its commit ID.                                                              |
| `d`      | Discard unstaged edits after confirmation. For a newly added file, the action removes it from the index and keeps the file on disk. |
| `s`, `S` | Stash tracked changes or open Stash Manager.                                                                                        |
| `e`      | Open the file in the external editor.                                                                                               |

In Stash Manager, use `Space` to apply and keep a stash, `g` to pop it, `d` to drop it after confirmation, and `Esc` to close. A stash requires an initial commit. Untracked files are excluded from the stash.

### Branches (3), Commits (4), and Diff (5)

| Panel    | Key                                             | Action                                                                                                                                                                  |
| -------- | ----------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Branches | `Enter`, `Space`                                | Check out the selected branch.                                                                                                                                          |
| Branches | `n`, `r`                                        | Create and switch to a branch from HEAD, or rename the selected branch.                                                                                                 |
| Branches | `d`, `D`                                        | Delete a branch, or force-delete it even if it has unmerged commits.                                                                                                    |
| Branches | `M`, `b`                                        | Merge the selected branch into HEAD, or rebase the current branch onto the selected branch (aborts cleanly on conflict).                                                |
| Commits  | `Enter`, `y`                                    | Focus the commit diff or copy its hash.                                                                                                                                 |
| Commits  | `Space`                                         | Check out the selected commit in detached HEAD. Use Branches to return to a branch.                                                                                     |
| Commits  | `c`, `v`, `Esc`                                 | Copy/toggle commit(s) for cherry-pick, apply copied commit(s) onto the current branch (aborts cleanly on conflict), or clear the selection.                             |
| Commits  | `i`                                             | Start an interactive rebase (`git rebase -i`) from the selected commit in `$EDITOR`.                                                                                    |
| Commits  | `t`, `d`                                        | Revert with a new commit, or drop the selected commit by rewriting history. The initial commit cannot be dropped. Prefer revert for undoing changes on a shared branch. |
| Diff     | `j`/`k`, `Ctrl+D`/`Ctrl+U`, `PageDown`/`PageUp` | Scroll vertically by a line or a larger step.                                                                                                                           |
| Diff     | `h`/`l`, `g`/`G`, `Esc`                         | Scroll horizontally, jump to the top or bottom, or return to the previous panel.                                                                                        |

### Sync with another machine

Press `f` to fetch remote refs without changing your files, `p` to pull updates for the current branch, or `P` to push. These operations run in the background. Pull uses the upstream and respects Git's configured pull strategy. When none is configured, tatadot uses merge-based pull. To share the same dotfiles between machines, check out the same branch on both and get the latest changes before editing. For machine-specific versions, use separate branches and merge changes you want to share.

## Troubleshooting

| Problem                                      | What to check                                                                                                                                                                                                                             |
| -------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tatadot` is missing or shows an old version | Run `command -v tatadot` and `tatadot --version`. Check the install directory and its order in `PATH`.                                                                                                                                    |
| Git identity is missing                      | Set both global Git identity values or pass `-n` and `-e` to `init` or `clone`.                                                                                                                                                           |
| The project cannot be found                  | Run `tatadot list` with the same config environment. Open by alias or pass both bare repo and work-tree paths. Check whether `TATADOT_CONFIG` selects a different file.                                                                   |
| The bare destination already exists          | Open the existing bare repo with `-r` or choose a new destination for `init` or `clone`.                                                                                                                                                  |
| A file is missing from Working Directory     | Find the file in File Manager, check hidden files and the active filter, then stage it. Clean tracked files and untracked files are omitted from Working Directory.                                                                       |
| Push or pull cannot authenticate             | Test the remote with `git ls-remote REMOTE_URL`. Load your key into the SSH agent with `ssh-add`, configure `SSH_ASKPASS`, or set up a Git credential helper for HTTPS. Background operations cannot ask for credentials in the terminal. |
| Pull reports no upstream                     | Push with `P` to publish a local branch and set its upstream, or set the upstream to an existing remote branch using Git.                                                                                                                 |
| Pull, merge, or checkout is blocked          | Read the Git error, then commit or stash conflicting local changes if needed. For a merge conflict, use Git to inspect and resolve it, then refresh tatadot with `R`.                                                                     |
| The TUI says the terminal is too small       | Enlarge it to at least 80 columns by 24 rows.                                                                                                                                                                                             |

When using Git directly, specify **both** paths so the command uses the same index and work tree as tatadot. For the home example:

```sh
git -C "$HOME" --git-dir="$HOME/.dotfiles" --work-tree="$HOME" status
git --git-dir="$HOME/.dotfiles" remote -v
```

Get the full command syntax from `tatadot --help`, `tatadot init --help`, and `tatadot clone --help`. To uninstall a Cargo installation, run `cargo uninstall tatadot`. For a Make installation, run `make uninstall` with the same `BINDIR` you used at install time. The project config, work trees, and bare repositories are stored separately from the binary.
