<div align="center">
    <h1>xdg-shinobi</h1>
</div>

## Overview

`xdg-shinobi` is a reimplementation of [xdg-ninja](https://github.com/b3nj5m1n/xdg-ninja) I made out of curiosity.

It should work as a drop-in replacement for the original, in case it doesn't please open an issue.

## Installation
### From Source
Clone the repository and build the project with cargo.
```bash
git clone https://tangled.org/itsyunaya.app/xdg-shinobi && cd xdg-shinobi
cargo build --release
```

Optionally, use `cargo install`:
```bash
cargo install --path .
```

### Nix
#### Nix run
```bash
nix run git+https://tangled.org/itsyunaya.app/xdg-shinobi
```

#### Installation via Flakes
1. Add the project to your Flake inputs
```nix
inputs = {
    xdg-shinobi = {
        url = "git+https://tangled.org/itsyunaya.app/xdg-shinobi";
        inputs.nixpkgs.follows = "nixpkgs";
    };
};
```

2. Add it to your package list
```nix
environment.systemPackages = with pkgs; [
    inputs.xdg-shinobi.packages.${pkgs.stdenv.hostPlatform.system}.default
]; 
```

3. Rebuild

## Usage

When ran without any arguments or environment variables, `xdg-shinobi` will simply scan your $HOME directory for potentially unwanted data.

For more information, you can run `xdg-shinobi -h`.

It is possible to override the list of programs `xdg-shinobi` checks against, by providing the `$XN_PROGRAMS_DIR` environment variable with a valid path to a directory of JSON files following the correct [schema](https://github.com/b3nj5m1n/xdg-ninja/blob/main/json-schema/program.json).

If it is desired to simply append new programs to the scan list with `$XN_PROGRAMS_DIR` instead of overriding the old one entirely, the `$XN_APPEND_PROGRAMS` environment variable can be set (to anything). 

Just like with `xdg-ninja`, you can place an ignore file at `$XDG_CONFIG_HOME/xdg-ninja/ignore`, or provide a custom path to one via `$XN_IGNOREFILE` to exclude certain entries from being reported.
Said file could look something like this:
```
.gnupg
.steam
.ssh
```

## Comparison to xdg-ninja

Pros:
- Considerably faster
- No external dependencies needed

Cons:
- Possibly bug-prone due to being a less mature project
- Not packaged for any platform besides Nix
- Larger binary size

## Why remake xdg-ninja?

Although `xdg-ninja` is an amazing program, I feel like the fact that it is implemented entirely as a shell script holds it back in a way. It's a bit slow, requires external dependencies to some extent, and just doesn't offer the flexibility I'd want from it.

Also noticeable might be the language I chose to implement it in, which is Rust. Although there is a movement centered around rewriting existing programs and tools in Rust just for the sake of it, I personally chose it because it's the language I'm most comfortable with.

## Additional info

The data that's used to source information about XDG-noncompliant programs has been taken from upstream `xdg-ninja` verbatim, and is the only directly forked part of it.

In case of any issues or complaints about this program, please refrain from contacting upstream, and rather open an issue in this repository.

## Environment export (v0.5.0 fork)

Developed on [Tangled](https://tangled.org/jason.morganson.me/xdg-shinobi)
from [itsyunaya.app's GPL-3.0 project](https://tangled.org/itsyunaya.app/xdg-shinobi).
GitHub mirrors main and release tags. Run without arguments for the original audit.

```sh
xdg-shinobi --export-env
xdg-shinobi --export-env --format mise --exclude GOPATH --exclude CARGO_HOME
xdg-shinobi --export-env --format json
xdg-shinobi --export-env --format json --resolve
xdg-shinobi --export-env --format mise --output generated.toml
```

Export reads movable entries from the bundled catalog only. It keeps literal
paths under the config, data, cache and state roots, skips ambiguous names
and protects selected profile and startup variables (see src/export.rs).
Shell and JSON retain variable references by default. For absolute paths use
`--format json --resolve`. This reads the four XDG home variables and falls
back to HOME defaults, including Library/Caches on macOS. Mise output uses native templates.
Review before adoption. Changing a path does not migrate existing files.

The hosted Spindle uses the repository secret GITHUB_DEPLOY_KEY for a
write deploy key scoped to the GitHub mirror. Push main before tagging.

Use `--output FILE` with any export format to replace a file atomically.
The parent directory must exist. A failed write or empty catalog leaves the
previous file intact. On Unix the new file has mode 0644. Without this option
the export goes to stdout. Repeat `--exclude NAME` to omit individual names.

### macOS login sessions

Run `xdg-shinobi --apply-launchd` as the logged-in user to publish the same
paths shown by `--export-env --format json --resolve` to the current launchd
session. Review the JSON first. This can change configuration and credential
paths for future apps. Repeat `--exclude NAME` to skip specific variables.
Excluded names and existing files are left alone. To clear a previously
published name use `launchctl unsetenv NAME` or log out.

Restart running applications to inherit the changes. For persistence, run the
command from a user LaunchAgent at login. Apps started earlier, or those that
reset their environment, can still use their own defaults.
