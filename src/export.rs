use std::collections::BTreeMap;
use std::{
    io::{self, Write},
    path::Path,
};
#[derive(Debug, Clone, Copy, clap::ValueEnum, Default)]
pub enum Format {
    #[default]
    Shell,
    Mise,
    Json,
}

// Keep profiles, credentials, startup scripts and toolchains in place.
const PROTECTED: &str =
  "HOME PATH ZDOTDIR ZSH OSH VIMINIT GVIMINIT PYTHONSTARTUP XAUTHORITY XINITRC
   XSERVERRC CLAUDE_CONFIG_DIR CODEX_HOME PI_CODING_AGENT_DIR T3CODE_HOME
   AZURE_CONFIG_DIR AWS_VAULT_FILE_DIR BOTO_CONFIG FLY_CONFIG_DIR JFROG_CLI_HOME_DIR
   KAGGLE_CONFIG_DIR NUGET_PACKAGES TALOSCONFIG IPFS_PATH WINEPREFIX VAGRANT_HOME
   RIPGREP_CONFIG_PATH IRBRC R_PROFILE_USER OCTAVE_SITE_INITFILE ICEAUTHORITY
   SDKMAN_DIR PYENV_ROOT RBENV_ROOT VOLTA_HOME NODENV_ROOT FNM_DIR JULIAUP_DEPOT_PATH
   ANDROID_HOME ANDROID_AVD_HOME ANDROID_USER_HOME ASDF_DATA_DIR ASDF_CONFIG_FILE
   MACHINE_STORAGE_PATH TRAVIS_CONFIG_PATH KREW_ROOT KIT_DOTENV_PATH R_HOME_USER BASH_ENV ENV SHELL CDPATH SSH_AUTH_SOCK GNUPGHOME HISTFILE LD_PRELOAD LD_LIBRARY_PATH DYLD_INSERT_LIBRARIES";

fn literal(raw: &str) -> Option<String> {
    let mut value = raw.trim_end().to_owned();
    if value.starts_with('"') {
        let end = value[1..].find('"')? + 1;
        value.remove(end);
        value.remove(0);
    }
    let (prefix, path) = value.split_once('/')?;
    let var = prefix.strip_prefix('$')?;
    let root = var
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(var);
    if !matches!(
        root,
        "XDG_CACHE_HOME" | "XDG_CONFIG_HOME" | "XDG_DATA_HOME" | "XDG_STATE_HOME"
    ) || path.is_empty()
        || path.split('/').any(|part| part == "..")
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./+-".contains(&b))
    {
        return None;
    }
    Some(format!("${{{root}}}/{path}"))
}

fn mappings<'a>(
    lines: impl Iterator<Item = &'a str>,
    exclude: &[String],
) -> BTreeMap<&'a str, String> {
    let mut entries = BTreeMap::new();
    for line in lines {
        let Some(rest) = line
            .trim_start()
            .strip_prefix("export")
            .filter(|s| s.starts_with([' ', '\t']))
        else {
            continue;
        };
        let Some((name, raw)) = rest.trim_start().split_once('=') else {
            continue;
        };
        if name.is_empty()
            || name.as_bytes()[0].is_ascii_digit()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || PROTECTED.split_whitespace().any(|s| s == name)
            || name.starts_with("XDG_")
            || name.starts_with("DYLD_")
            || name.starts_with("LD_")
            || exclude.iter().any(|s| s == name)
        {
            continue;
        }
        // Any invalid or contradictory example permanently disqualifies this name.
        let value = literal(raw);
        entries
            .entry(name)
            .and_modify(|old| {
                if *old != value {
                    *old = None;
                }
            })
            .or_insert(value);
    }
    entries
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
}

fn resolve_paths(vars: &mut BTreeMap<&str, String>) -> io::Result<()> {
    let mut roots = BTreeMap::new();
    for (key, fallback) in [
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_STATE_HOME", ".local/state"),
        (
            "XDG_CACHE_HOME",
            if cfg!(target_os = "macos") {
                "Library/Caches"
            } else {
                ".cache"
            },
        ),
    ] {
        let root = match std::env::var_os(key).filter(|s| !s.is_empty()) {
            Some(value) => value.into(),
            None => std::path::PathBuf::from(
                std::env::var_os("HOME")
                    .ok_or_else(|| io::Error::other("HOME required for XDG defaults"))?,
            )
            .join(fallback),
        };
        if !root.is_absolute() {
            return Err(io::Error::other(format!("{key} must be absolute")));
        }
        roots.insert(key, root);
    }
    for value in vars.values_mut() {
        let (key, suffix) = value
            .split_once("}/")
            .ok_or_else(|| io::Error::other("invalid XDG path"))?;
        let root = roots
            .get(key.trim_start_matches("${"))
            .ok_or_else(|| io::Error::other("unknown XDG root"))?;
        *value = root
            .join(suffix.trim_start_matches('/'))
            .into_os_string()
            .into_string()
            .map_err(|_| io::Error::other("XDG path is not UTF-8"))?;
    }
    Ok(())
}

pub fn catalog<'a>(programs: &'a [super::Spec], exclude: &[String]) -> BTreeMap<&'a str, String> {
    let lines = programs
        .iter()
        .flat_map(|p| &p.files)
        .filter(|f| f.movable)
        .flat_map(|f| f.help.lines());
    mappings(lines, exclude)
}

#[cfg(target_os = "macos")]
pub fn apply_launchd(vars: &mut BTreeMap<&str, String>) -> io::Result<()> {
    resolve_paths(vars)?;
    if vars.is_empty() {
        return Err(io::Error::other("empty launchd export"));
    }
    let status = std::process::Command::new("/bin/launchctl")
        .arg("setenv")
        .args(
            vars.iter()
                .flat_map(|(&name, value)| [name, value.as_str()]),
        )
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "launchctl setenv failed: {status}"
        )));
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn apply_launchd(_: &mut BTreeMap<&str, String>) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "--apply-launchd requires macOS",
    ))
}

pub fn write_catalog(
    vars: &mut BTreeMap<&str, String>,
    format: Format,
    resolve: bool,
    output: Option<&Path>,
) -> io::Result<()> {
    if resolve {
        if !matches!(format, Format::Json) {
            return Err(io::Error::other("--resolve requires --format json"));
        }
        resolve_paths(vars)?;
    }
    let Some(path) = output else {
        return render(&mut io::stdout().lock(), format, vars);
    };
    replace(path, |file| {
        if vars.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "empty export"));
        }
        render(file, format, vars)
    })
}

fn replace(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    write(tmp.as_file_mut())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o644))?;
    }
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

fn render(out: &mut impl Write, format: Format, vars: &BTreeMap<&str, String>) -> io::Result<()> {
    match format {
        Format::Json => {
            serde_json::to_writer_pretty(&mut *out, vars)?;
            writeln!(out)?;
        }
        Format::Shell => {
            for (name, value) in vars {
                writeln!(out, "export {name}=\"{value}\"")?;
            }
        }
        Format::Mise => {
            writeln!(out, "[env]")?;
            for (name, value) in vars {
                let (root, path) = value.split_once('/').ok_or(io::ErrorKind::InvalidData)?;
                let key = root[2..root.len() - 1].to_ascii_lowercase();
                writeln!(out, "{name} = \"{{{{ {key} }}}}/{path}\"")?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_literal_paths() {
        for bad in [
            "$XDG_DATA_HOME/../a",
            "$XDG_DATA_HOME/$(id)",
            "$XDG_DATA_HOME/x;id",
            "$XDG_CONFIG_HOME/$HOME",
            "$HOME/a",
            "$XDG_DATA_HOME/x`id`",
        ] {
            assert_eq!(literal(bad), None);
        }
        assert_eq!(
            literal("\"$XDG_DATA_HOME\"/a"),
            literal("${XDG_DATA_HOME}/a")
        );
    }
    #[test]
    fn conflicts_and_order() {
        let lines = [
            "export Z=$XDG_DATA_HOME/z",
            "export A=$XDG_DATA_HOME/a",
            "export X=$XDG_DATA_HOME/x",
            "export X=$XDG_DATA_HOME/y",
            "export B=$XDG_STATE_HOME/b",
            "export B=unsafe",
            "export C=$XDG_DATA_HOME/c",
            "export D=$XDG_DATA_HOME/d",
        ];
        let omit = ["C".into(), "D".into()];
        let vars = mappings(lines.into_iter(), &omit);
        assert_eq!(vars, mappings(lines.into_iter().rev(), &omit));
        assert_eq!(vars.into_keys().collect::<Vec<_>>(), ["A", "Z"]);
    }
    #[test]
    fn protects_profiles() {
        for key in [
            "HOME",
            "CODEX_HOME",
            "CLAUDE_CONFIG_DIR",
            "ZDOTDIR",
            "PATH",
            "BASH_ENV",
            "HISTFILE",
            "GNUPGHOME",
            "XDG_CONFIG_HOME",
            "LD_PRELOAD",
            "DYLD_TEST",
        ] {
            assert!(mappings(format!("export {key}=$XDG_CONFIG_HOME/x").lines(), &[]).is_empty());
        }
    }
    #[test]
    fn failure_preserves_destination() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("defaults");
        std::fs::write(&path, "original").unwrap();
        assert!(
            replace(&path, |file| {
                file.write_all(b"partial")?;
                Err(io::Error::other("interrupted"))
            })
            .is_err()
        );
        assert!(write_catalog(&mut BTreeMap::new(), Format::Mise, false, Some(&path)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
