//! Bootstrap shared by both dedicated server entry points.
use sc_sim::authority::{self, Config, Core};
use sc_world::{
    catalog::Catalog,
    regions::SourceWorld,
    world_rules::{Mode, Rules},
};
use crate::server;
#[cfg(not(target_arch = "wasm32"))]
use crate::server_management::AdminPassword;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    net::SocketAddr,
    sync::{Arc, atomic::AtomicBool},
};

#[cfg(target_os = "android")]
pub fn find_assets() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(PathBuf::new())
}

#[cfg(not(target_os = "android"))]
pub fn find_assets() -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(path) = std::env::var_os("SC_ASSETS") {
        return Ok(PathBuf::from(path).canonicalize()?);
    }
    let mut locations = vec![std::env::current_dir()?.join("assets")];
    if let Some(path) = std::env::current_exe()?.parent() {
        locations.push(path.join("assets"));
    }
    locations.push(PathBuf::from(env!("SC_WORKSPACE_ROOT")).join("assets"));
    locations
        .into_iter()
        .find(|path| path.join("imported/BlocksData.txt").is_file())
        .ok_or_else(|| {
            "Missing original game assets. Run tools/import_content.py (see README).".into()
        })
}

#[derive(Default, PartialEq)]
pub enum AdminSource {
    #[default]
    Environment,
    Password(String),
    File(PathBuf),
}

impl AdminSource {
    pub fn set(&mut self, flag: &str, value: String) -> Result<(), String> {
        if *self != Self::Environment {
            return Err("--admin-password and --admin-password-file are mutually exclusive; specify only one".into());
        }
        *self = match flag {
            "--admin-password" => Self::Password(value),
            "--admin-password-file" => Self::File(value.into()),
            _ => return Err("Invalid admin password option".into()),
        };
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn resolve(self, env_file: Option<PathBuf>) -> Result<AdminPassword, String> {
        let read = |path| {
            std::fs::read_to_string(path)
                .map(|s| s.trim_end_matches(['\r', '\n']).to_owned())
                .map_err(|e| format!("Cannot read admin password file: {e}"))
        };
        let password = match self {
            Self::Password(value) => value,
            Self::File(path) => read(path)?,
            Self::Environment => read(env_file.ok_or(
                "A dedicated server requires --admin-password, --admin-password-file or SURVIVALCRAFT_ADMIN_PASSWORD_FILE",
            )?)?,
        };
        AdminPassword::new(&password)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load(self) -> Result<AdminPassword, String> {
        self.resolve(std::env::var_os("SURVIVALCRAFT_ADMIN_PASSWORD_FILE").map(PathBuf::from))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn for_server(
        self,
        bind: Option<SocketAddr>,
    ) -> Result<Option<(SocketAddr, AdminPassword)>, String> {
        match bind {
            Some(address) => Ok(Some((address, self.load()?))),
            None if self == Self::Environment => Ok(None),
            None => Err("Admin password options require --server".into()),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_lobby(
    save: PathBuf,
    bind: SocketAddr,
    catalog: Catalog,
    natural_spawning: bool,
    ticks: Option<u64>,
    admin: AdminPassword,
) -> Result<(), String> {
    let service = crate::server_setup::Service::open(
        save,
        bind,
        catalog,
        natural_spawning,
        Arc::new(AtomicBool::new(false)),
        ticks,
        admin,
    )?;
    eprintln!("Dedicated server endpoint: {}", service.address());
    server::run_setup(service)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_world(
    core: Core,
    lease: server::WorldLock,
    bind: SocketAddr,
    ticks: Option<u64>,
    admin: AdminPassword,
) -> Result<(), String> {
    let service = crate::server_setup::Service::from_world(
        core,
        lease,
        bind,
        Arc::new(AtomicBool::new(false)),
        ticks,
        admin,
    )?;
    server::run_setup(service)
}

pub fn open_world(
    mut config: Config,
    catalog: Catalog,
    resume: bool,
) -> Result<(Core, server::WorldLock), String> {
    let lease = server::WorldLock::acquire(&config.save)?;
    authority::edit::recover(&config.save, &lease, &catalog)?;
    if resume {
        let natural_spawning = config.natural_spawning;
        config = sc_sim::world_extensions::saved_config(&config.save)?;
        config.natural_spawning = natural_spawning;
    }
    Ok((Core::open(config, catalog)?, lease))
}

pub fn import_save_name(world: &SourceWorld) -> String {
    let identity = world
        .path
        .to_string_lossy()
        .bytes()
        .fold(2166136261u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(16777619)
        });
    format!("import-{identity:08x}-{}", world.seed)
}

#[derive(Default, PartialEq)]
pub struct RuleOverrides {
    pub mode: Option<Mode>,
    pub name: Option<String>,
    pub respawn: Option<bool>,
    pub mechanics: Option<bool>,
    pub friendly_fire: Option<bool>,
}

impl RuleOverrides {
    pub fn is_empty(&self) -> bool {
        self.mode.is_none()
            && self.name.is_none()
            && self.respawn.is_none()
            && self.mechanics.is_none()
            && self.friendly_fire.is_none()
    }

    pub fn apply(
        &self,
        core: &mut Core,
        imported: Option<&Rules>,
        normal_world: bool,
    ) -> Result<(), String> {
        let fresh = normal_world && !core.storage.save.exists();
        if imported.is_none() && self.is_empty() && !fresh {
            return Ok(());
        }
        let mut rules = imported.cloned().unwrap_or_else(|| core.rules());
        if fresh && rules.name.is_empty() {
            rules.name = "New World".into();
        }
        rules.mode = self.mode.unwrap_or(rules.mode);
        if let Some(name) = &self.name {
            rules.name.clone_from(name);
        }
        rules.adventure_respawn = self.respawn.unwrap_or(rules.adventure_respawn);
        rules.survival_mechanics = self.mechanics.unwrap_or(rules.survival_mechanics);
        rules.friendly_fire = self.friendly_fire.unwrap_or(rules.friendly_fire);
        core.apply_initial_rules(rules)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn admin_password_sources_are_exclusive_and_override_the_environment() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("password");
        let env = dir.path().join("environment");
        std::fs::write(&file, "001234 \r\n").unwrap();
        std::fs::write(&env, "abcdef\n").unwrap();
        for (flag, value, expected) in [
            ("--admin-password", "000123", "000123"),
            ("--admin-password-file", file.to_str().unwrap(), "001234 "),
        ] {
            let mut source = AdminSource::Environment;
            source.set(flag, value.into()).unwrap();
            assert!(source.set("--admin-password-file", String::new()).is_err());
            let mut admin = source.resolve(Some(env.clone())).unwrap();
            admin.authorize_management(expected).unwrap();
            admin.authorize_management(expected).unwrap();
        }
        let mut admin = AdminSource::Environment.resolve(Some(env)).unwrap();
        admin.authorize_management("abcdef").unwrap();
        assert!(AdminSource::Environment.resolve(None).is_err());
        assert!(AdminSource::Environment.for_server(None).unwrap().is_none());
        assert!(
            AdminSource::Password("short".into())
                .resolve(Some(file.clone()))
                .is_err()
        );
        std::fs::write(&file, "\n").unwrap();
        assert!(AdminSource::File(file).resolve(None).is_err());
        assert!(
            AdminSource::File(dir.path().join("missing"))
                .resolve(None)
                .is_err()
        );
    }
}

#[cfg(all(feature = "server", not(target_arch = "wasm32")))]
mod cli {
    use super::*;

    type Failure = Box<dyn std::error::Error>;

    const HELP: &str =
        "survivalcraft-server --server ADDRESS [--save-dir DIRECTORY] [--assets DIRECTORY]
  survivalcraft-server --directory ADDRESS --ports START-END
  --admin-password PW | --admin-password-file PATH (or SURVIVALCRAFT_ADMIN_PASSWORD_FILE)
  --directory ADDRESS       Run a lightweight server directory service on ADDRESS
  --ports START-END         Inclusive local port range to probe (required with --directory)
  --load-save FILE          Load a specific authority save
  --world DIRECTORY        Import an original world
  --seed UINT --flat       Configure the generator
  --mode MODE --creative --world-name NAME
  --adventure-respawn BOOL --survival-mechanics BOOL --friendly-fire BOOL
  --no-natural-spawns --server-ticks N";

    enum Command {
        Help,
        Directory { bind: SocketAddr, ports: [u16; 2] },
        Server(Options),
    }

    #[derive(Default, PartialEq)]
    struct Options {
        admin: AdminSource,
        bind: Option<SocketAddr>,
        assets: Option<PathBuf>,
        directory: Option<PathBuf>,
        save: Option<PathBuf>,
        import: Option<PathBuf>,
        seed: Option<u32>,
        flat: bool,
        creative: bool,
        rules: RuleOverrides,
        no_natural_spawns: bool,
        ticks: Option<u64>,
    }

    impl Options {
        fn has_any(&self) -> bool {
            *self != Self::default()
        }
    }

    fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Command, Failure> {
        let mut args = args.into_iter();
        let mut options = Options::default();
        let mut directory_bind: Option<SocketAddr> = None;
        let mut directory_ports: Option<[u16; 2]> = None;
        while let Some(flag) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| format!("Missing value for {flag}"))
            };
            match flag.as_str() {
                "--help" | "-h" => return Ok(Command::Help),
                "--admin-password" | "--admin-password-file" => options.admin.set(&flag, value()?)?,
                "--directory" => directory_bind = Some(value()?.parse()?),
                "--ports" => {
                    directory_ports = Some(crate::directory_service::parse_ports(&value()?)?);
                }
                "--server" | "--bind" => options.bind = Some(value()?.parse()?),
                "--assets" => options.assets = Some(value()?.into()),
                "--save-dir" => options.directory = Some(value()?.into()),
                "--load-save" => options.save = Some(value()?.into()),
                "--world" => options.import = Some(value()?.into()),
                "--seed" => options.seed = Some(value()?.parse()?),
                "--flat" => options.flat = true,
                "--mode" => options.rules.mode = Some(Mode::parse(&value()?)?),
                "--creative" => options.creative = true,
                "--world-name" => options.rules.name = Some(value()?),
                "--adventure-respawn" => options.rules.respawn = Some(value()?.parse()?),
                "--survival-mechanics" => options.rules.mechanics = Some(value()?.parse()?),
                "--friendly-fire" => options.rules.friendly_fire = Some(value()?.parse()?),
                "--no-natural-spawns" => options.no_natural_spawns = true,
                "--server-ticks" => options.ticks = Some(value()?.parse()?),
                _ => return Err(format!("Unknown option {flag}. Use --help.").into()),
            }
        }
        if directory_bind.is_some() || directory_ports.is_some() {
            if options.has_any() {
                return Err("--directory/--ports cannot be combined with server/world options".into());
            }
            let bind = directory_bind.ok_or("Missing --directory ADDRESS for --ports. Use --help.")?;
            let ports = directory_ports.ok_or("Missing --ports START-END for --directory. Use --help.")?;
            return Ok(Command::Directory { bind, ports });
        }
        Ok(Command::Server(options))
    }

    pub fn run_cli() -> Result<(), Failure> {
        match parse_args(std::env::args().skip(1))? {
            Command::Help => {
                println!("{HELP}");
                Ok(())
            }
            Command::Directory { bind, ports } => Ok(crate::directory_service::run(bind, ports)?),
            Command::Server(options) => run(options),
        }
    }

    fn run(options: Options) -> Result<(), Failure> {
        let bind = options
            .bind
            .ok_or("Missing --server ADDRESS. Use --help.")?;
        let admin = options.admin.load()?;
        if options.save.is_some() && options.import.is_some() {
            return Err("--load-save cannot be combined with --world".into());
        }
        if options
            .rules
            .name
            .as_deref()
            .is_some_and(|name| !sc_world::world_rules::valid_name(name))
        {
            return Err("World name must contain 1..14 ASCII letters/digits/spaces, beginning and ending with a letter/digit".into());
        }
        sc_world::validate_authority()?;
        let assets = options.assets.map_or_else(find_assets, Ok)?;
        let catalog = Catalog::load(&assets)?;
        let directory = match options.directory {
            Some(path) => path,
            None => directories::ProjectDirs::from("", "julyfun", "SurvivalcraftBevy")
                .ok_or("Cannot locate user data directory")?
                .data_local_dir()
                .to_owned(),
        };
        let natural_spawning = !options.no_natural_spawns;
        if options.rules.is_empty()
            && options.save.is_none()
            && options.import.is_none()
            && options.seed.is_none()
            && !options.flat
            && !options.creative
        {
            return Ok(run_lobby(
                directory.join("dedicated.server.json"),
                bind,
                catalog,
                natural_spawning,
                options.ticks,
                admin,
            )?);
        }
        let source = options
            .import
            .as_deref()
            .map(SourceWorld::open)
            .transpose()?;
        let seed = source
            .as_ref()
            .map_or(options.seed.unwrap_or(9217), |world| world.seed);
        let flat = source.as_ref().map_or(options.flat, |world| world.flat);
        let imported = source
            .as_ref()
            .map(|world| sc_world::world_rules::import_rules(&world.path))
            .transpose()?;
        let mode = imported
            .as_ref()
            .map(|rules| rules.mode)
            .or(options.rules.mode);
        let survival = mode.map_or(!options.creative, |mode| mode != Mode::Creative);
        let resume = options.save.is_some();
        let save = options.save.unwrap_or_else(|| {
            let name = source.as_ref().map_or_else(
                || format!("{}-{seed}", if flat { "flat" } else { "continent" }),
                import_save_name,
            );
            let prefix = options.rules.mode.map_or_else(
                || if survival { "survival" } else { "creative" }.to_owned(),
                |mode| mode.name().to_ascii_lowercase(),
            );
            directory.join(format!("{prefix}-{name}.server.json"))
        });
        let config = Config {
            seed,
            flat,
            survival,
            natural_spawning,
            save,
            source: source.map(|world| world.path),
        };
        let (mut core, lease) = open_world(config, catalog, resume)?;
        options.rules.apply(&mut core, imported.as_ref(), true)?;
        Ok(run_world(core, lease, bind, options.ticks, admin)?)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn parse(args: &[&str]) -> Result<Command, Failure> {
            parse_args(args.iter().map(|s| (*s).to_owned()))
        }

        #[test]
        fn game_password_options_are_exclusive_and_not_directory_options() {
            assert!(
                parse(&[
                    "--server",
                    "127.0.0.1:0",
                    "--admin-password",
                    "secret",
                    "--admin-password-file",
                    "file"
                ])
                .is_err()
            );
            assert!(
                parse(&[
                    "--directory",
                    "127.0.0.1:0",
                    "--ports",
                    "40101-40102",
                    "--admin-password",
                    "secret"
                ])
                .is_err()
            );
        }

        #[test]
        fn directory_cli_parses_and_rejects_conflicts() {
            match parse(&["--directory", "0.0.0.0:40100", "--ports", "40101-40199"]).unwrap() {
                Command::Directory { bind, ports } => {
                    assert_eq!(bind, "0.0.0.0:40100".parse::<SocketAddr>().unwrap());
                    assert_eq!(ports, [40101, 40199]);
                }
                _ => panic!("Expected Command::Directory"),
            }
            assert!(parse(&["--directory", "0.0.0.0:40100"]).is_err());
            assert!(parse(&["--ports", "40101-40199"]).is_err());
            assert!(
                parse(&[
                    "--directory",
                    "0.0.0.0:40100",
                    "--ports",
                    "40101-40199",
                    "--bind",
                    "0.0.0.0:40101"
                ])
                .is_err()
            );
            assert!(
                parse(&[
                    "--directory",
                    "0.0.0.0:40100",
                    "--ports",
                    "40101-40199",
                    "--save-dir",
                    "tmp"
                ])
                .is_err()
            );
        }
    }
}

#[cfg(all(feature = "server", not(target_arch = "wasm32")))]
pub use cli::run_cli;
