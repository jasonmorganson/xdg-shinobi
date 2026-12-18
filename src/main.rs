use clap::Parser;
use crossterm::style::Stylize;
use pulldown_cmark_mdcat::{
    Environment, Settings, TerminalProgram, TerminalSize, Theme, push_tty,
    resources::FileResourceHandler,
};
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

enum XdgEnvVars {
    DataHome,
    ConfigHome,
    StateHome,
    CacheHome,
    RuntimeDir,
}

impl XdgEnvVars {
    const fn as_str_with_rec(&self) -> (&'static str, &'static str) {
        match self {
            Self::DataHome => ("XDG_DATA_HOME", "$HOME/.local/share"),
            Self::ConfigHome => ("XDG_CONFIG_HOME", "$HOME/.config"),
            Self::StateHome => ("XDG_STATE_HOME", "$HOME/.local/state"),
            Self::CacheHome => ("XDG_CACHE_HOME", "$HOME/.cache"),
            Self::RuntimeDir => ("XDG_RUNTIME_DIR", "/run/user/$UID"),
        }
    }

    // this is subpar, since if i ever wanna add another variable i'll have to do it in two places.
    // the fact that drift could occur can be partially mitigated by a compiletime check via
    // std::mem::variant_count<XdgEnvVars>(), but that function is not yet available in stable rust
    const ALL: [Self; 5] = [
        Self::DataHome,
        Self::ConfigHome,
        Self::StateHome,
        Self::CacheHome,
        Self::RuntimeDir,
    ];

    fn iter() -> impl Iterator<Item = Self> {
        Self::ALL.into_iter()
    }

    pub fn check_vars() {
        Self::iter().for_each(|xdg| {
            let (x, r) = xdg.as_str_with_rec();
            if env::var(x).is_err() {
                let msg_warn = format!("The ${x} environment variable is not set, make sure to add it to your shell's configuration before setting any of the other environment variables!");
                let msg_rec = format!("     ⤷ The recommended value is: {r}");

                println!("{}", msg_warn.cyan().bold());
                println!("{}", msg_rec.cyan().bold());
            }
        });

        println!();
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Spec {
    pub name: String,
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct FileEntry {
    pub path: String,
    pub movable: bool,
    pub help: String,
}

#[derive(rust_embed::RustEmbed)]
#[folder = "programs/"]
struct Programs;

fn get_progs_inbuilt(p: &mut Vec<Spec>) {
    Programs::iter().for_each(|entry| {
        let content = Programs::get(&entry).unwrap();
        p.push(serde_json::from_slice(&content.data).unwrap());
    });
}

fn get_progs_user(prog_vec: &mut Vec<Spec>, prog_dir: &String) -> Result<(), std::io::Error> {
    // we cannot use unwrap here because we don't know if the user passed program directory
    // actually contains valid files. in that case, we instead exit with an error
    Path::new(&prog_dir)
        .read_dir()?
        .flatten()
        .for_each(|entry| {
            let path = entry.path();

            if !(path.ends_with(".json") || path.ends_with(".jsonc")) {
                return;
            }

            let content = fs::read_to_string(&path).unwrap_or_else(|_| {
                eprintln!("Couldn't read files in provided directory '{prog_dir}'.");
                std::process::exit(1);
            });
            prog_vec.push(serde_json::from_str(&content).unwrap_or_else(|_| {
            eprintln!(
                "Couldn't parse file {} in provided directory '{}'. Make sure it is valid JSON.",
                path.display(),
                prog_dir
            );
            std::process::exit(1);
        }));
        });

    return Ok(());
}

fn check_programs(env_vars: EnvVars, args: &Args) -> Result<(), std::io::Error> {
    let progs: Vec<Spec> = {
        let mut p: Vec<Spec> = Vec::new();

        if let Some(prog_dir) = env_vars.xn_prog_dir {
            get_progs_user(&mut p, &prog_dir)?;
            #[rustfmt::skip]
            if env_vars.xn_append_progs.is_some() { get_progs_inbuilt(&mut p) };
        } else {
            get_progs_inbuilt(&mut p);
        }

        p
    };

    let cfg_dir = env::var_os("XDG_CONFIG_HOME")
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "XDG_CONFIG_HOME is unset")
        })?
        .into_string()
        .map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Not UTF-8: {}", e.display()),
            )
        })?;
    let ignorefile_path = PathBuf::from(format!("{cfg_dir}/xdg-ninja/ignore"));

    let ignored_progs: Vec<String> = {
        if let Some(ignorefile_path) = env_vars.xn_ignorefile {
            BufReader::new(File::open(ignorefile_path)?)
                .lines()
                .collect::<Result<_, _>>()?
        } else if let Some(ignorefile) = ignorefile_path.is_file().then_some(ignorefile_path) {
            BufReader::new(File::open(ignorefile)?)
                .lines()
                .collect::<Result<_, _>>()?
        } else {
            Vec::<String>::new()
        }
    };

    let termsize = TerminalSize::detect().unwrap_or_default();
    let settings = Settings {
        terminal_capabilities: TerminalProgram::detect().capabilities(),
        terminal_size: TerminalSize {
            columns: termsize.columns / 2,
            ..termsize
        },
        #[allow(clippy::default_trait_access)]
        syntax_set: &Default::default(),
        theme: Theme::default(),
        syntax_theme: None,
    };

    let env = Environment::for_local_directory(&env::current_dir()?)?;
    let resource_handler = FileResourceHandler::new(1024 * 1024);
    let mut handle = std::io::stdout().lock();

    fs::read_dir(&env_vars.home_dir)?
        .flatten()
        .for_each(|entry| {
            let path = entry.path().to_string_lossy().to_string();
            let subpath = path
                .strip_prefix(format!("{}/", env_vars.home_dir).as_str())
                .unwrap();

            let spec = progs.iter().find(|&q| {
                q.files.iter().any(|f| {
                    f.path == format!("$HOME/{subpath}")
                        || f.path == format!("$HOME/{}", subpath.to_lowercase())
                })
            });

            if let Some(spec) = spec {
                let file: &FileEntry = spec
                    .files
                    .iter()
                    .find(|&f| {
                        f.path == format!("$HOME/{subpath}")
                            || f.path == format!("$HOME/{}", subpath.to_lowercase())
                    })
                    .unwrap();

                if args.skip_unsupported && !file.movable {
                    return;
                }

                if ignored_progs.contains(&subpath.to_string()) {
                    return;
                }

                let spec_name = spec.name.clone();

                #[rustfmt::skip]
                println!(
                    "[{}]: {}",
                    if file.movable { spec_name.red() } else { spec_name.yellow() },
                    file.path.clone().bold()
                );

                println!();

                let parser = pulldown_cmark::Parser::new(&file.help);
                push_tty(&settings, &env, &resource_handler, &mut handle, parser).unwrap_or_else(
                    |err| {
                        eprintln!("An error has occurred while checking programs: {err}");
                        std::process::exit(1);
                    },
                );

                println!();
            }
        });

    return Ok(());
}

struct EnvVars {
    home_dir: String,
    xn_prog_dir: Option<String>,
    xn_append_progs: Option<String>,
    xn_ignorefile: Option<String>,
}

impl EnvVars {
    pub const fn new(
        home_dir: String,
        xn_prog_dir: Option<String>,
        xn_append_progs: Option<String>,
        xn_ignorefile: Option<String>,
    ) -> Self {
        Self {
            home_dir,
            xn_prog_dir,
            xn_append_progs,
            xn_ignorefile,
        }
    }
}

#[derive(Parser, Debug)]
#[command(version)]
#[command(group(clap::ArgGroup::new("catalog").args(["export_env", "apply_launchd"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Clap maps independent command-line switches to booleans"
)]
struct Args {
    /// Print XDG defaults from the complete bundled catalog instead of auditing HOME
    #[arg(long, conflicts_with = "skip_unsupported")]
    export_env: bool,
    /// Publish resolved catalog paths to future processes in this macOS launchd session
    #[arg(long, conflicts_with_all = ["export_env", "skip_unsupported", "format", "output", "resolve"])]
    apply_launchd: bool,
    /// Output syntax (default shell)
    #[arg(long, value_enum, requires = "export_env")]
    format: Option<export::Format>,
    /// Expand XDG roots to absolute paths (JSON only)
    #[arg(long, requires = "export_env")]
    resolve: bool,
    /// Omit a variable by name (repeatable)
    #[arg(long, requires = "catalog")]
    exclude: Vec<String>,
    /// Atomically replace FILE with the export instead of printing to stdout
    #[arg(long, requires = "export_env", value_name = "FILE")]
    output: Option<PathBuf>,
    /// Don't display anything for files that do not have fixes available
    #[clap(long)]
    skip_unsupported: bool,
}

mod export;

fn main() {
    let args = Args::parse();
    if args.export_env || args.apply_launchd {
        let mut programs = Vec::new();
        get_progs_inbuilt(&mut programs);
        let mut vars = export::catalog(&programs, &args.exclude);
        let result = if args.apply_launchd {
            export::apply_launchd(&mut vars)
        } else {
            export::write_catalog(
                &mut vars,
                args.format.unwrap_or_default(),
                args.resolve,
                args.output.as_deref(),
            )
        };
        if let Err(error) = result {
            eprintln!("Export failed: {error}");
            std::process::exit(1);
        }
        return;
    }

    XdgEnvVars::check_vars();

    println!(
        "{} {}{}",
        "Starting to check your".bold(),
        "$HOME".cyan().bold(),
        ".".bold()
    );
    println!();

    let env_vars = EnvVars::new(
        env::var("HOME").expect("Should've been able to read $HOME environment variable"),
        env::var("XN_PROGRAMS_DIR").ok(),
        env::var("XN_APPEND_PROGRAMS").ok(),
        env::var("XN_IGNOREFILE").ok(),
    );

    if let Err(e) = check_programs(env_vars, &args) {
        eprintln!("{e}");
    }

    println!(
        "{} {}{}",
        "Done checking your".bold(),
        "$HOME".cyan().bold(),
        ".".bold()
    );
    println!();
    println!(
        "{} {} {}",
        "If you have files in your".italic(),
        "$HOME".dark_cyan().italic(),
        "that shouldn't be there, but weren't recognised by xdg-shinobi, please consider creating a configuration file for it and opening a pull request on xdg-ninja's GitHub.".italic()
    );
    println!();
}
