//! Client launch options shared by normal play and the validation runner.
use crate::{
    authority, catalog, client_options, dedicated, parse_present_mode, regions, world_rules,
};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct ClientArgs {
    pub seed: Option<u32>,
    pub flat: bool,
    pub creative: bool,
    pub rules: dedicated::RuleOverrides,
    pub play: bool,
    pub source: Option<regions::SourceWorld>,
    pub load_save: Option<PathBuf>,
    pub save_directory: Option<PathBuf>,
    assets: Option<PathBuf>,
    pub presentation_pack: Option<PathBuf>,
    pub server_address: Option<SocketAddr>,
    pub host_address: Option<SocketAddr>,
    pub connect_address: Option<SocketAddr>,
    pub server_ticks: Option<u64>,
    pub admin: dedicated::AdminSource,
    pub disable_natural_spawning: bool,
    pub player_name: String,
    pub locale: Option<String>,
    pub ui_scale: Option<f32>,
    pub precache_icons: bool,
    pub present_mode: Option<bevy::window::PresentMode>,
}

impl ClientArgs {
    pub fn new() -> Self {
        Self {
            player_name: "Player".into(),
            ..Self::default()
        }
    }

    // Leave unrecognized flags and their arguments to the caller.
    pub fn consume(
        &mut self,
        flag: &str,
        args: &mut impl Iterator<Item = String>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("Missing value for {flag}"))
        };
        match flag {
            "--seed" => self.seed = Some(value()?.parse()?),
            "--flat" => self.flat = true,
            "--creative" => self.creative = true,
            "--survival" => self.creative = false,
            "--mode" => self.rules.mode = Some(world_rules::Mode::parse(&value()?)?),
            "--world-name" => self.rules.name = Some(value()?),
            "--adventure-respawn" | "--respawn" => self.rules.respawn = Some(value()?.parse()?),
            "--survival-mechanics" | "--mechanics" => {
                self.rules.mechanics = Some(value()?.parse()?)
            }
            "--friendly-fire" => self.rules.friendly_fire = Some(value()?.parse()?),
            "--play" => self.play = true,
            "--load-save" => self.load_save = Some(value()?.into()),
            "--save-dir" => self.save_directory = Some(value()?.into()),
            "--assets" => self.assets = Some(value()?.into()),
            "--asset-pack" => self.presentation_pack = Some(value()?.into()),
            "--world" | "--source" => {
                self.source = Some(regions::SourceWorld::open(Path::new(&value()?))?)
            }
            "--admin-password" | "--admin-password-file" => self.admin.set(flag, value()?)?,
            "--server" => self.server_address = Some(value()?.parse()?),
            "--host" => self.host_address = Some(value()?.parse()?),
            "--connect" => self.connect_address = Some(value()?.parse()?),
            "--server-ticks" => self.server_ticks = Some(value()?.parse()?),
            "--no-natural-spawns" | "--no-natural-spawning" => self.disable_natural_spawning = true,
            "--name" => self.player_name = value()?,
            "--locale" => self.locale = Some(value()?),
            "--ui-scale" => self.ui_scale = Some(value()?.parse()?),
            "--precache-item-icons" | "--precache-icons" => self.precache_icons = true,
            "--present-mode" => self.present_mode = Some(parse_present_mode(&value()?)?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if [self.server_address, self.host_address, self.connect_address]
            .into_iter()
            .flatten()
            .count()
            > 1
        {
            return Err("Choose only one of --server, --host or --connect");
        }
        if self.server_ticks.is_some() && self.server_address.is_none() {
            return Err("--server-ticks requires --server");
        }
        if self
            .ui_scale
            .is_some_and(|scale| !(0.5..=1.).contains(&scale))
        {
            return Err("UI scale must be between 0.5 and 1");
        }
        if self
            .rules
            .name
            .as_deref()
            .is_some_and(|name| !world_rules::valid_name(name))
        {
            return Err(world_rules::INVALID_NAME);
        }
        if self.load_save.is_some() && (self.source.is_some() || self.connect_address.is_some()) {
            return Err("--load-save cannot be combined with --world or --connect");
        }
        if self.connect_address.is_some() && !self.rules.is_empty() {
            return Err("Remote world rules belong to its server");
        }
        Ok(())
    }

    pub fn assets(&self) -> Result<PathBuf, Box<dyn std::error::Error>> {
        match &self.assets {
            Some(path) => Ok(path.canonicalize()?),
            None => dedicated::find_assets(),
        }
    }

    pub fn directories(&self) -> Result<(PathBuf, PathBuf), &'static str> {
        #[cfg(target_os = "android")]
        let (config, save) = {
            let files = bevy::android::ANDROID_APP
                .get()
                .and_then(|activity| activity.internal_data_path())
                .ok_or("Cannot locate app storage")?;
            (files.join("config"), Some(files))
        };
        #[cfg(not(target_os = "android"))]
        let (config, save) = (
            directories::ProjectDirs::from("", "julyfun", "SurvivalcraftBevy")
                .ok_or("Cannot locate config directory")?
                .config_dir()
                .to_owned(),
            directories::UserDirs::new().map(|user| {
                user.document_dir()
                    .map_or_else(|| user.home_dir().join("Documents"), ToOwned::to_owned)
                    .join("SurvivalcraftBevy")
            }),
        );
        Ok((
            config,
            self.save_directory
                .clone()
                .or(save)
                .ok_or("Cannot locate Documents; specify --save-dir")?,
        ))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn lobby(&self) -> bool {
        self.source.is_none()
            && self.load_save.is_none()
            && self.rules.is_empty()
            && !self.flat
            && !self.creative
            && self.seed.is_none()
    }

    pub fn options(&self, config: &Path) -> Result<client_options::Options, String> {
        let directory = self.save_directory.as_deref().unwrap_or(config);
        Ok(
            client_options::Options::load(&directory.join("client-options.json"))?
                .with_view_distance(config.join("view-distance.json")),
        )
    }

    fn survival(&self) -> bool {
        self.rules
            .mode
            .map_or(!self.creative, |mode| mode != world_rules::Mode::Creative)
    }

    pub fn open_world(
        &self,
        assets: &Path,
        root: &Path,
        course: Option<String>,
    ) -> Result<(authority::Core, sc_server::server::WorldLock), String> {
        let imported = self
            .source
            .as_ref()
            .map(|s| world_rules::import_rules(&s.path))
            .transpose()?;
        let normal_world = course.is_none();
        let natural_spawning = normal_world && !self.disable_natural_spawning;
        let config = if let Some(save) = &self.load_save {
            authority::Config {
                natural_spawning,
                ..sc_sim::world_extensions::saved_config(save)?
            }
        } else {
            let seed = self
                .source
                .as_ref()
                .map_or(self.seed.unwrap_or(9217), |s| s.seed);
            let flat = self.source.as_ref().map_or(self.flat, |s| s.flat);
            let survival = imported.as_ref().map_or_else(
                || self.survival(),
                |rules| rules.mode != world_rules::Mode::Creative,
            );
            let name = match (&self.source, course) {
                (Some(src), _) => dedicated::import_save_name(src),
                (_, Some(name)) => name,
                _ => format!("{}-{seed}", if flat { "flat" } else { "continent" }),
            };
            let prefix = self.rules.mode.map_or_else(
                || if survival { "survival" } else { "creative" }.to_owned(),
                |mode| mode.name().to_ascii_lowercase(),
            );
            authority::Config {
                natural_spawning,
                seed,
                flat,
                survival,
                save: root.join(format!("{prefix}-{name}.server.json")),
                source: self.source.as_ref().map(|s| s.path.clone()),
            }
        };
        let catalog = catalog::Catalog::load(assets).map_err(|e| e.to_string())?;
        let (mut core, lease) = dedicated::open_world(config, catalog, self.load_save.is_some())?;
        self.rules
            .apply(&mut core, imported.as_ref(), normal_world)?;
        Ok((core, lease))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(flags: &str) -> Result<ClientArgs, Box<dyn std::error::Error>> {
        let mut cli = ClientArgs::new();
        let mut args = flags.split_whitespace().map(str::to_owned);
        while let Some(flag) = args.next() {
            if !cli.consume(&flag, &mut args)? {
                return Err(flag.into());
            }
        }
        cli.validate()?;
        Ok(cli)
    }

    #[test]
    fn common_options_preserve_explicit_choices() {
        let cli = parse(
            "--assets assets --mode Creative --survival --no-natural-spawning --precache-icons",
        )
        .unwrap();
        assert!(!cli.survival());
        assert!(cli.disable_natural_spawning && cli.precache_icons);
        assert_eq!(cli.assets.as_deref(), Some(Path::new("assets")));
        assert!(parse("--creative --mode Survival").unwrap().survival());
        assert!(parse("--creative --survival").unwrap().survival());
        #[cfg(not(target_arch = "wasm32"))]
        {
            assert!(parse("--server 127.0.0.1:0").unwrap().lobby());
            assert!(!parse("--server 127.0.0.1:0 --seed 9217").unwrap().lobby());
        }
    }

    #[test]
    fn creative_launch_and_resume_use_the_same_inventory_mode() {
        let dir = tempfile::tempdir().unwrap();
        let assets = Path::new("assets");
        let cli = parse("--play --mode Creative --seed 42 --flat").unwrap();
        let (core, lease) = cli.open_world(assets, dir.path(), None).unwrap();
        assert_eq!(core.mode(), world_rules::Mode::Creative);
        let save = dir.path().join("creative-flat-42.server.json");
        assert_eq!(core.storage.save, save);
        core.save().unwrap();
        drop((core, lease));
        let mut resume = ClientArgs::new();
        resume.load_save = Some(save);
        let (mut core, _lease) = resume.open_world(assets, dir.path(), None).unwrap();
        let (id, _) = core.join("Player".into(), None).unwrap();
        assert!(core.player(id).unwrap().view.inventory.creative);
    }

    #[test]
    fn invalid_launch_options_fail_before_loading() {
        for flags in [
            "--assets",
            "--seed",
            "--ui-scale NaN",
            "--server-ticks 1",
            "--host 127.0.0.1:1 --connect 127.0.0.1:2",
            "--connect 127.0.0.1:1 --mechanics true",
            "--load-save world.json --connect 127.0.0.1:1",
        ] {
            assert!(parse(flags).is_err(), "{flags}");
        }
    }
}
