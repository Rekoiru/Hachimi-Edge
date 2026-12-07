use std::{fs, path::{Path, PathBuf}, process, sync::{atomic::{self, AtomicBool, AtomicI32}, Arc, Mutex}};
use arc_swap::ArcSwap;
use fnv::{FnvHashMap, FnvHashSet};
use once_cell::sync::OnceCell;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{core::{plugin_api::Plugin, updater}, gui_impl, hachimi_impl, il2cpp::{self, hook::umamusume::{CySpringController::SpringUpdateMode, GameSystem}, sql::CharacterData}};

use super::{game::{Game, Region}, ipc, plurals, template, template_filters, tl_repo, utils, Error, Interceptor};

pub const REPO_PATH: &str = "Rekoiru/Hachimi-Edge";
pub const GITHUB_API: &str = "https://api.github.com/repos";
pub const CODEBERG_API: &str = "https://codeberg.org/api/v1/repos";
pub const WEBSITE_URL: &str = "https://hachimi.noccu.art";
pub const UMAPATCHER_UPDATER_DEEPLINK: &str = "umapatcher-edge://update-hachimi";

pub static CONFIG_LOAD_ERROR: AtomicBool = AtomicBool::new(false);

pub struct Hachimi {
    // Hooking stuff
    pub interceptor: Interceptor,
    pub hooking_finished: AtomicBool,
    pub plugins: Mutex<Vec<Plugin>>,
    pub plugin_init_callbacks: Mutex<Vec<(usize, usize)>>,
    #[cfg(target_os = "windows")]
    pub present_callbacks: Mutex<Vec<(usize, usize)>>,

    // Localized data
    pub localized_data: ArcSwap<LocalizedData>,
    pub tl_updater: Arc<tl_repo::Updater>,

    // Character data
    pub chara_data: ArcSwap<CharacterData>,

    // Shared properties
    pub game: Game,
    pub config: ArcSwap<Config>,
    pub template_parser: template::Parser,

    /// -1 = default
    pub target_fps: AtomicI32,

    #[cfg(target_os = "windows")]
    pub vsync_count: AtomicI32,

    #[cfg(target_os = "windows")]
    pub window_always_on_top: AtomicBool,

    #[cfg(target_os = "windows")]
    pub discord_rpc: AtomicBool,

    pub updater: Arc<updater::Updater>
}

static INSTANCE: OnceCell<Arc<Hachimi>> = OnceCell::new();

impl Hachimi {
    pub fn init() -> bool {
        if INSTANCE.get().is_some() {
            warn!("Hachimi should be initialized only once");
            return true;
        }

        let instance = match Self::new() {
            Ok(v) => v,
            Err(e) => {
                super::log::init(false, false); // early init to log error
                error!("Init failed: {}", e);
                return false;
            }
        };

        let config = instance.config.load();
        if config.disable_gui_once {
            let mut config = config.as_ref().clone();
            config.disable_gui_once = false;
            _ = instance.save_config(&config);

            config.disable_gui = true;
            instance.config.store(Arc::new(config));
        }

        super::log::init(config.debug_mode, config.enable_file_logging);

        info!("Hachimi {}", env!("HACHIMI_DISPLAY_VERSION"));
        info!("Game region: {}", instance.game.region);
        instance.load_localized_data();

        INSTANCE.set(Arc::new(instance)).is_ok()
    }

    pub fn instance() -> Arc<Hachimi> {
        INSTANCE.get().unwrap_or_else(|| {
            error!("FATAL: Attempted to get Hachimi instance before initialization");
            process::exit(1);
        }).clone()
    }

    pub fn is_initialized() -> bool {
        INSTANCE.get().is_some()
    }

    fn new() -> Result<Hachimi, Error> {
        let game = Game::init();
        let config = Self::load_config(&game.data_dir, &game.region)?;

        config.language.set_locale();

        Ok(Hachimi {
            interceptor: Interceptor::default(),
            hooking_finished: AtomicBool::new(false),
            plugins: Mutex::default(),
            plugin_init_callbacks: Mutex::default(),
            #[cfg(target_os = "windows")]
            present_callbacks: Mutex::default(),

            // Don't load localized data initially since it might fail, logging the error is not possible here
            localized_data: ArcSwap::default(),
            tl_updater: Arc::default(),

            // Same with these
            chara_data: ArcSwap::default(),

            game,
            template_parser: template::Parser::new(&template_filters::LIST),

            target_fps: AtomicI32::new(config.target_fps.unwrap_or(-1)),

            #[cfg(target_os = "windows")]
            vsync_count: AtomicI32::new(config.windows.vsync_count),

            #[cfg(target_os = "windows")]
            window_always_on_top: AtomicBool::new(config.windows.window_always_on_top),

            #[cfg(target_os = "windows")]
            discord_rpc: AtomicBool::new(config.windows.discord_rpc),

            updater: Arc::default(),

            config: ArcSwap::new(Arc::new(config))
        })
    }

    // region param is unused?
    fn load_config(data_dir: &Path, _region: &Region) -> Result<Config, Error> {
        let config_path = data_dir.join("config.json");
        if fs::metadata(&config_path).is_ok() {
            let json = fs::read_to_string(&config_path)?;
            match serde_json::from_str::<Config>(&json) {
                Ok(config) => Ok(config),
                Err(e) => {
                    eprintln!("Failed to parse config: {}", e);
                    CONFIG_LOAD_ERROR.store(true, std::sync::atomic::Ordering::Release);
                    Ok(Config::default())
                }
            }
        }else {
            Ok(Config::default())
        }
    }

    pub fn reload_config(&self) {
        let new_config = match Self::load_config(&self.game.data_dir, &self.game.region) {
            Ok(v) => v,
            Err(e) => {
                error!("Failed to reload config: {}", e);
                return;
            }
        };

        new_config.language.set_locale();
        self.config.store(Arc::new(new_config));
    }

    pub fn save_config(&self, config: &Config) -> Result<(), Error> {
        fs::create_dir_all(&self.game.data_dir)?;
        let config_path = self.get_data_path("config.json");
        utils::write_json_file(config, &config_path)?;

        Ok(())
    }

    pub fn save_and_reload_config(&self, config: Config) -> Result<(), Error> {
        self.save_config(&config)?;

        config.language.set_locale();
        self.config.store(Arc::new(config));
        Ok(())
    }

    pub fn load_localized_data(&self) {
        if self.tl_updater.progress().is_some() {
            warn!("Update in progress, not loading localized data");
            return;
        }
        let new_data = match LocalizedData::new(&self.config.load(), &self.game.data_dir) {
            Ok(v) => v,
            Err(e) => {
                error!("Failed to load localized data: {}", e);
                return;
            }
        };
        self.localized_data.store(Arc::new(new_data));
    }

    pub fn init_character_data(&self) {
        if self.chara_data.load().chara_ids.is_empty() {
            let data = CharacterData::load_from_db();
            self.chara_data.store(Arc::new(data));
            info!("Character database loaded successfully.");
        }
    }

    pub fn on_dlopen(&self, filename: &str, handle: usize) -> bool {
        let filename_lower = filename.to_lowercase();
        #[cfg(target_os = "windows")]
        if filename_lower.contains("libnative.dll") {
            crate::il2cpp::sql::hook_sqlite(&self.interceptor, handle);
        }
        #[cfg(target_os = "android")]
        if filename_lower.contains("libnative.so") {
            crate::il2cpp::sql::hook_sqlite(&self.interceptor, handle);
        }

        // Prevent double initialization
        if self.hooking_finished.load(atomic::Ordering::Relaxed) { return false; }

        if hachimi_impl::is_il2cpp_lib(filename) {
            info!("Got il2cpp handle");
            il2cpp::symbols::set_handle(handle);
            false
        }
        else if hachimi_impl::is_criware_lib(filename) {
            self.on_hooking_finished();
            true
        }
        else {
            false
        }
    }

    pub fn on_hooking_finished(&self) {
        self.hooking_finished.store(true, atomic::Ordering::Relaxed);

        info!("GameAssembly finished loading");
        il2cpp::symbols::init();
        il2cpp::hook::init();

        // By the time it finished hooking the game will have already finished initializing
        GameSystem::on_game_initialized();

        let config = self.config.load();
        if !config.disable_gui {
            gui_impl::init();
        }

        if config.enable_ipc {
            ipc::start_http(config.ipc_listen_all);
        }

        hachimi_impl::on_hooking_finished(self);

        for plugin in self.plugins.lock().unwrap().iter() {
            info!("Initializing plugin: {}", plugin.name);
            let res = plugin.init();
            if !res.is_ok() {
                info!("Plugin init failed");
            }
        }
    }

    pub fn get_data_path<P: AsRef<Path>>(&self, rel_path: P) -> PathBuf {
        self.game.data_dir.join(rel_path)
    }

    pub fn run_auto_update_check(&self) {
        if !self.config.load().disable_auto_update_check {
            // Check for hachimi updates first, then translations
            // Don't auto check for tl updates if it's not up to date
            self.updater.clone().check_for_updates(|new_update| {
                let hachimi = Hachimi::instance();
                if !new_update && !hachimi.config.load().translator_mode {
                    hachimi.tl_updater.clone().check_for_updates(false);
                }
            });
        }
    }

    pub fn get_localized_data_dirs(&self) -> Vec<String> {
        let mut dirs = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.game.data_dir) {
            for entry in entries.flatten() {
                if let Ok(file_type) = entry.file_type() {
                    if file_type.is_dir() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if name.starts_with("localized_data") {
                            dirs.push(name);
                        }
                    }
                }
            }
        }
        if !dirs.contains(&"localized_data".to_string()) {
            dirs.push("localized_data".to_string());
        }
        dirs.sort();
        dirs
    }
}

fn default_serde_instance<'a, T: Deserialize<'a>>() -> Option<T> {
    let empty_data = std::iter::empty::<((), ())>();
    let empty_deserializer = serde::de::value::MapDeserializer::<_, serde::de::value::Error>::new(empty_data);
    T::deserialize(empty_deserializer).ok()
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub debug_mode: bool,
    #[serde(default)]
    pub enable_file_logging: bool,
    #[serde(default)]
    pub apply_atlas_workaround: bool,
    #[serde(default)]
    pub disable_outdated_asset_notif: bool,
    #[serde(default)]
    pub translator_mode: bool,
    #[serde(default)]
    pub disable_gui: bool,
    #[serde(default)]
    pub disable_gui_once: bool,
    #[serde(default)]
    pub text_debug: bool,
    #[serde(default)]
    pub text_log: bool,
    #[serde(default)]
    pub text_property_dump: bool,
    #[serde(default)]
    pub text_localize_dump: bool,
    #[serde(default)]
    pub text_position_debug: bool,
    #[serde(default)]
    pub text_path_debug: bool,
    pub localized_data_dir: Option<String>,
    pub target_fps: Option<i32>,
    #[serde(default = "Config::default_open_browser_url")]
    pub open_browser_url: String,
    #[serde(default = "Config::default_virtual_res_mult")]
    pub virtual_res_mult: f32,
    pub translation_repo_index: Option<String>,
    pub translation_repo_index_mod: Option<String>,
    #[serde(default)]
    pub disable_mod_downloads: bool,
    #[serde(default)]
    pub skip_first_time_setup: bool,
    #[serde(default)]
    pub lazy_translation_updates: bool,
    #[serde(default)]
    pub disable_auto_update_check: bool,
    #[serde(default)]
    pub disable_translations: bool,
    #[serde(default = "Config::default_gui_scale")]
    pub gui_scale: f32,
    #[serde(default = "Config::default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default = "Config::default_render_scale")]
    pub render_scale: f32,
    #[serde(default)]
    pub msaa: crate::il2cpp::hook::umamusume::GraphicSettings::MsaaQuality,
    #[serde(default)]
    pub aniso_level: crate::il2cpp::hook::UnityEngine_CoreModule::Texture::AnisoLevel,
    #[serde(default)]
    pub shadow_resolution: crate::il2cpp::hook::umamusume::CameraData::ShadowResolution,
    #[serde(default)]
    pub graphics_quality: crate::il2cpp::hook::umamusume::GraphicSettings::GraphicsQuality,
    #[serde(default = "Config::default_story_choice_auto_select_delay")]
    pub story_choice_auto_select_delay: f32,
    #[serde(default = "Config::default_story_tcps_multiplier")]
    pub story_tcps_multiplier: f32,
    #[serde(default)]
    pub enable_ipc: bool,
    #[serde(default)]
    pub ipc_listen_all: bool,
    #[serde(default)]
    pub force_allow_dynamic_camera: bool,
    #[serde(default)]
    pub live_theater_allow_same_chara: bool,
    #[serde(default = "Config::default_live_vocals_swap")]
    pub live_vocals_swap: [i32; 6],
    #[serde(default)]
    pub homescreen_bgseason: crate::il2cpp::hook::umamusume::TimeUtil::BgSeason,
    pub sugoi_url: Option<String>,
    #[serde(default)]
    pub auto_translate_stories: bool,
    #[serde(default)]
    pub auto_translate_localize: bool,
    #[serde(default)]
    pub disable_skill_name_translation: bool,
    #[serde(default)]
    pub hide_ingame_ui_hotkey: bool,
    #[serde(default)]
    pub language: Language,
    #[serde(default = "Config::default_meta_index_url")]
    pub meta_index_url: String,
    #[serde(default)]
    pub ipv4_only: bool,
    pub physics_update_mode: Option<SpringUpdateMode>,
    #[serde(default = "Config::default_ui_animation_scale")]
    pub ui_animation_scale: f32,
    #[serde(default)]
    pub disabled_hooks: FnvHashSet<String>,

    // theme settings
    #[serde(default = "Config::default_ui_accent")]
    pub ui_accent_color: egui::Color32,
    #[serde(default = "Config::default_window_fill")]
    pub ui_window_fill: egui::Color32,
    #[serde(default = "Config::default_panel_fill")]
    pub ui_panel_fill: egui::Color32,
    #[serde(default = "Config::default_extreme_bg")]
    pub ui_extreme_bg_color: egui::Color32,
    #[serde(default = "Config::default_text_color")]
    pub ui_text_color: egui::Color32,
    #[serde(default = "Config::default_window_rounding")]
    pub ui_window_rounding: f32,

    #[cfg(target_os = "windows")]
    #[serde(flatten)]
    pub windows: hachimi_impl::Config,

    #[cfg(target_os = "android")]
    #[serde(flatten)]
    pub android: hachimi_impl::Config
}

impl Config {
    fn default_open_browser_url() -> String { "https://www.google.com/".to_owned() }
    fn default_virtual_res_mult() -> f32 { 1.0 }
    fn default_ui_scale() -> f32 { 1.0 }
    fn default_render_scale() -> f32 { 1.0 }
    fn default_gui_scale() -> f32 { 1.0 }
    fn default_story_choice_auto_select_delay() -> f32 { 1.2 }
    fn default_story_tcps_multiplier() -> f32 { 3.0 }
    fn default_meta_index_url() -> String { "https://gitlab.com/umatl/hachimi-meta/-/raw/main/meta.json".to_owned() }
    fn default_ui_animation_scale() -> f32 { 1.0 }
    fn default_live_vocals_swap() -> [i32; 6] { [0; 6] }
    pub fn default_ui_accent() -> egui::Color32 { egui::Color32::from_rgb(100, 150, 240) }
    pub fn default_window_fill() -> egui::Color32 { egui::Color32::from_rgba_premultiplied(27, 27, 27, 220) }
    pub fn default_panel_fill() -> egui::Color32 { egui::Color32::from_rgba_premultiplied(27, 27, 27, 220) }
    pub fn default_extreme_bg() -> egui::Color32 { egui::Color32::from_rgb(15, 15, 15) }
    pub fn default_text_color() -> egui::Color32 { egui::Color32::from_gray(170) }
    pub fn default_window_rounding() -> f32 { 10.0 }
}

impl Default for Config {
    fn default() -> Self {
        default_serde_instance().expect("default instance")
    }
}

#[derive(Deserialize, Default, Clone)]
pub struct OsOption<T> {
    #[cfg(target_os = "android")]
    android: Option<T>,

    #[cfg(target_os = "windows")]
    windows: Option<T>
}

impl<T> OsOption<T> {
    pub fn as_ref(&self) -> Option<&T> {
        #[cfg(target_os = "android")]
        return self.android.as_ref();

        #[cfg(target_os = "windows")]
        return self.windows.as_ref();
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Deserialize, Serialize)]
#[allow(non_camel_case_types)]
pub enum Language {
    #[serde(rename = "en")]
    English,

    #[serde(rename = "zh-tw")]
    TChinese,

    #[serde(rename = "zh-cn")]
    SChinese,

    #[serde(rename = "vi")]
    Vietnamese,

    #[serde(rename = "id")]
    Indonesian,

    #[serde(rename = "es")]
    Spanish,

    #[serde(rename = "pt-br")]
    BPortuguese,

    #[serde(rename = "fil")]
    Filipino,

    #[serde(rename = "ko")]
    Korean,

    #[serde(rename = "ru")]
    Russian
}

impl Default for Language {
    fn default() -> Self {
        let locale = sys_locale::get_locale().as_deref().unwrap_or("en").to_lowercase();
        if locale.contains("zh-hk") || locale.contains("zh-tw") || locale.contains("zh-hant") {
            Self::TChinese
        } else if locale.contains("zh") {
            Self::SChinese
        } else if locale.starts_with("vi") {
            Self::Vietnamese
        } else if locale.starts_with("id") {
            Self::Indonesian
        } else if locale.starts_with("es") {
            Self::Spanish
        } else if locale.starts_with("pt-br") {
            Self::BPortuguese
        } else if locale.starts_with("fil") {
            Self::Filipino
        } else if locale.starts_with("ko") {
            Self::Korean
        } else if locale.starts_with("ru") {
            Self::Russian
        } else {
            Self::English
        }
    }
}

impl Language {
    pub const CHOICES: &[(Self, &'static str)] = &[
        Self::English.choice(),
        Self::TChinese.choice(),
        Self::SChinese.choice(),
        Self::Vietnamese.choice(),
        Self::Indonesian.choice(),
        Self::Spanish.choice(),
        Self::BPortuguese.choice(),
        Self::Filipino.choice(),
        Self::Korean.choice(),
        Self::Russian.choice()
    ];

    pub fn set_locale(&self) {
        rust_i18n::set_locale(self.locale_str());
    }

    pub const fn locale_str(&self) -> &'static str {
        match self {
            Language::English => "en",
            Language::TChinese => "zh-tw",
            Language::SChinese => "zh-cn",
            Language::Vietnamese => "vi",
            Language::Indonesian => "id",
            Language::Spanish => "es",
            Language::BPortuguese => "pt-br",
            Language::Filipino => "fil",
            Language::Korean => "ko",
            Language::Russian => "ru"
        }
    }

    pub const fn name(&self) -> &'static str {
        match self {
            Language::English => "English",
            Language::TChinese => "繁體中文",
            Language::SChinese => "简体中文",
            Language::Vietnamese => "Tiếng Việt",
            Language::Indonesian => "Bahasa Indonesia",
            Language::Spanish => "Español (ES)",
            Language::BPortuguese => "Português (Brasil)",
            Language::Filipino => "Filipino",
            Language::Korean => "한국어",
            Language::Russian => "Русский"
        }
    }

    pub const fn choice(self) -> (Self, &'static str) {
        (self, self.name())
    }

    pub fn from_index(index: usize) -> Self {
        Self::CHOICES.get(index).map(|&(l, _)| l).unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::CHOICES.iter().position(|&(l, _)| l == self).unwrap_or(0)
    }
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct CommonOverrides {
    pub font_size: Option<i32>,
    pub line_spacing: Option<f32>,
    pub horizontal_overflow: Option<i32>,
    pub vertical_overflow: Option<i32>,
    pub best_fit: Option<bool>,
    pub min_size: Option<i32>,
    pub max_size: Option<i32>,
    pub update_bounds: Option<bool>,
    pub generate_out_of_bounds: Option<bool>,
    pub align_by_geometry: Option<bool>,
    pub extents_x: Option<f32>,
    pub extents_y: Option<f32>,
    pub rich_text: Option<bool>,
    pub scale_factor: Option<f32>,
    pub font_style: Option<i32>,
    pub text_anchor: Option<i32>,
    pub pivot_x: Option<f32>,
    pub pivot_y: Option<f32>,
    pub anchor_min_x: Option<f32>,
    pub anchor_min_y: Option<f32>,
    pub anchor_max_x: Option<f32>,
    pub anchor_max_y: Option<f32>,
    pub offset_min_x: Option<f32>,
    pub offset_min_y: Option<f32>,
    pub offset_max_x: Option<f32>,
    pub offset_max_y: Option<f32>,
    pub sizedelta_x: Option<f32>,
    pub sizedelta_y: Option<f32>,
    pub anchored_position_x: Option<f32>,
    pub anchored_position_y: Option<f32>,
    pub position_offset_x: Option<f32>,
    pub position_offset_y: Option<f32>,
    pub text_override: Option<String>,
    pub content_size_fitter: Option<bool>,
    pub auto_narrow: Option<bool>,
}

impl CommonOverrides {
    pub fn has_transform_overrides(&self) -> bool {
        self.pivot_x.is_some()
            || self.pivot_y.is_some()
            || self.anchored_position_x.is_some()
            || self.anchored_position_y.is_some()
            || self.position_offset_x.is_some()
            || self.position_offset_y.is_some()
            || self.sizedelta_x.is_some()
            || self.sizedelta_y.is_some()
            || self.anchor_min_x.is_some()
            || self.anchor_min_y.is_some()
            || self.anchor_max_x.is_some()
            || self.anchor_max_y.is_some()
            || self.offset_min_x.is_some()
            || self.offset_min_y.is_some()
            || self.offset_max_x.is_some()
            || self.offset_max_y.is_some()
            || self.font_size.is_some()
            || self.content_size_fitter.is_some()
    }
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct SiblingOverride {
    pub name: String,
    pub target_ancestor: Option<u32>,
    #[serde(flatten)]
    pub properties: CommonOverrides,
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct TextPropertyOverrides {
    #[serde(flatten)]
    pub common: CommonOverrides,
    pub position_target_ancestor: Option<u32>,

    pub sibling_name: Option<String>,
    pub sibling_offset_x: Option<f32>,
    pub sibling_offset_y: Option<f32>,
    pub sibling_target_ancestor: Option<u32>,

    pub siblings: Option<Vec<SiblingOverride>>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TextSettings {
    #[serde(default = "TextSettings::default_font_scale")]
    pub font_scale: f32,
    #[serde(default)]
    pub auto_narrow: bool,
    #[serde(default)]
    pub font_overrides: FnvHashMap<String, i32>,
    #[serde(default)]
    pub text_properties_overrides: FnvHashMap<String, TextPropertyOverrides>,
}

impl TextSettings {
    fn default_font_scale() -> f32 { 1.0 }
}

impl Default for TextSettings {
    fn default() -> Self {
        Self {
            font_scale: 1.0,
            auto_narrow: false,
            font_overrides: Default::default(),
            text_properties_overrides: Default::default(),
        }
    }
}

#[derive(Default)]
pub struct LocalizedData {
    pub config: LocalizedDataConfig,
    pub text_settings: ArcSwap<TextSettings>,
    path: Option<PathBuf>,

    pub localize_dict: FnvHashMap<String, String>,
    pub hashed_dict: FnvHashMap<u64, String>,
    pub text_data_dict: FnvHashMap<i32, FnvHashMap<i32, String>>, // {"category": {"index": "text"}}
    pub character_system_text_dict: FnvHashMap<i32, FnvHashMap<i32, String>>, // {"character_id": {"voice_id": "text"}}
    pub race_jikkyo_comment_dict: FnvHashMap<i32, String>, // {"id": "text"}
    pub race_jikkyo_message_dict: FnvHashMap<i32, String>, // {"id": "text"}
    assets_path: Option<PathBuf>,

    pub plural_form: plurals::Resolver,
    pub ordinal_form: plurals::Resolver
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct CustomRubyBlock {
    pub block_index: i32,
    pub rubies: Vec<CustomRubyDef>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct CustomRubyDef {
    pub char_x: f32,
    pub char_y: f32,
    pub ruby_text: String,
}

impl LocalizedData {
    fn new(config: &Config, data_dir: &Path) -> Result<LocalizedData, Error> {
        if config.disable_translations {
            return Ok(LocalizedData::default());
        }

        let path: Option<PathBuf>;
        let config: LocalizedDataConfig = if let Some(ld_dir) = &config.localized_data_dir {
            let ld_path = Path::new(data_dir).join(ld_dir);

            // Create .nomedia
            #[cfg(target_os = "android")]
            { _ = fs::OpenOptions::new().create_new(true).write(true).open(ld_path.join(".nomedia")); }

            let ld_config_path = ld_path.join("config.json");
            path = Some(ld_path);

            if fs::metadata(&ld_config_path).is_ok() {
                let json = fs::read_to_string(&ld_config_path)?;
                serde_json::from_str(&json)?
            }
            else {
                warn!("Localized data config not found");
                LocalizedDataConfig::default()
            }
        }
        else {
            path = None;
            LocalizedDataConfig::default()
        };

        let plural_form = Self::parse_plural_form_or_default(&config.plural_form)?;
        let ordinal_form = Self::parse_plural_form_or_default(&config.ordinal_form)?;



        Ok(LocalizedData {
            localize_dict: Self::load_dict_static(&path, config.localize_dict.as_ref()).unwrap_or_default(),
            hashed_dict: Self::load_dict_static(&path, config.hashed_dict.as_ref()).unwrap_or_default(),
            text_data_dict: Self::load_dict_static(&path, config.text_data_dict.as_ref()).unwrap_or_default(),
            character_system_text_dict: Self::load_dict_static(&path, config.character_system_text_dict.as_ref()).unwrap_or_default(),
            race_jikkyo_comment_dict: Self::load_dict_static(&path, config.race_jikkyo_comment_dict.as_ref()).unwrap_or_default(),
            race_jikkyo_message_dict: Self::load_dict_static(&path, config.race_jikkyo_message_dict.as_ref()).unwrap_or_default(),
            assets_path: path.as_ref()
                .map(|p| config.assets_dir.as_ref()
                    .map(|dir| p.join(dir))
                )
                .unwrap_or_default(),

            plural_form,
            ordinal_form,

            text_settings: {
                let settings: TextSettings = Self::load_dict_static(&path, config.text_config.as_ref()).unwrap_or_default();
                info!("Loaded {} text overrides.", settings.text_properties_overrides.len());
                ArcSwap::new(Arc::new(settings))
            },

            config,
            path
        })
    }

    fn load_dict_static_ex<T: DeserializeOwned, P: AsRef<Path>>(ld_path_opt: &Option<PathBuf>, rel_path_opt: Option<P>, silent_fs_error: bool) -> Option<T> {
        let Some(ld_path) = ld_path_opt else {
            return None;
        };
        let Some(rel_path) = rel_path_opt else {
            return None;
        };

        let path = ld_path.join(rel_path);
        let json = match fs::read_to_string(&path) {
            Ok(v) => v,
            Err(e) => {
                if !silent_fs_error {
                    error!("Failed to read '{}': {}", path.display(), e);
                }
                return None;
            }
        };

        let dict = match serde_json::from_str::<T>(&json) {
            Ok(v) => v,
            Err(e) => {
                error!("Failed to parse '{}': {}", path.display(), e);
                return None;
            }
        };

        Some(dict)
    }

    fn load_dict_static<T: DeserializeOwned, P: AsRef<Path>>(ld_path_opt: &Option<PathBuf>, rel_path_opt: Option<P>) -> Option<T> {
        Self::load_dict_static_ex(ld_path_opt, rel_path_opt, false)
    }

    pub fn load_dict<T: DeserializeOwned, P: AsRef<Path>>(&self, rel_path_opt: Option<P>) -> Option<T> {
        Self::load_dict_static(&self.path, rel_path_opt)
    }

    pub fn load_assets_dict<T: DeserializeOwned, P: AsRef<Path>>(&self, rel_path_opt: Option<P>) -> Option<T> {
        Self::load_dict_static_ex(&self.assets_path, rel_path_opt, true)
    }

    fn parse_plural_form_or_default(opt: &Option<String>) -> Result<plurals::Resolver, Error> {
        if let Some(plural_form) = opt {
            Ok(plurals::Resolver::Expr(plurals::Ast::parse(plural_form)?))
        }
        else {
            Ok(plurals::Resolver::Function(|_| 0))
        }
    }



    pub fn get_assets_path<P: AsRef<Path>>(&self, rel_path: P) -> Option<PathBuf> {
        self.assets_path.as_ref().map(|p| p.join(rel_path))
    }

    pub fn get_data_path<P: AsRef<Path>>(&self, rel_path: P) -> Option<PathBuf> {
        self.path.as_ref().map(|p| p.join(rel_path))
    }

    pub fn load_asset_metadata<P: AsRef<Path>>(&self, rel_path: P) -> AssetMetadata {
        let mut path = rel_path.as_ref().to_owned();
        path.set_extension("json");
        self.load_assets_dict(Some(path)).unwrap_or_else(|| AssetInfo::<()>::default()).metadata()
    }

    pub fn load_asset_info<P: AsRef<Path>, T: DeserializeOwned>(&self, rel_path: P) -> AssetInfo<T> {
        let mut path = rel_path.as_ref().to_owned();
        path.set_extension("json");
        self.load_assets_dict(Some(path)).unwrap_or_else(|| AssetInfo::default())
    }

    pub fn load_custom_story_ruby(&self, ast_ruby_name: &str) -> Option<Vec<CustomRubyBlock>> {
        let filename = ast_ruby_name.split('/').last().unwrap_or(ast_ruby_name);

        let filename_no_ext = filename.strip_suffix(".asset").unwrap_or(filename);

        let id_str = filename_no_ext.strip_prefix("ast_ruby_")?;

        if id_str.len() < 6 { return None; }

        let category_id = &id_str[0..2];
        let story_id = &id_str[2..6];

        let path = format!("story/data/{}/{}/{}.json", category_id, story_id, filename_no_ext);

        self.load_assets_dict(Some(path))
    }
}

#[derive(Deserialize, Clone)]
pub struct LocalizedDataConfig {
    pub localize_dict: Option<String>,
    pub hashed_dict: Option<String>,
    pub text_data_dict: Option<String>,
    pub character_system_text_dict: Option<String>,
    pub race_jikkyo_comment_dict: Option<String>,
    pub race_jikkyo_message_dict: Option<String>,
    pub assets_dir: Option<String>,
    pub text_config: Option<String>,
    #[serde(default)]
    pub extra_asset_bundle: OsOption<String>,
    pub replacement_font_name: Option<String>,

    pub plural_form: Option<String>,
    pub ordinal_form: Option<String>,
    #[serde(default)]
    pub ordinal_types: Vec<String>,
    #[serde(default)]
    pub months: Vec<String>,
    pub month_text_format: Option<String>,
    pub year_month_text_format: Option<String>,

    #[serde(default)]
    pub use_text_wrapper: bool,
    // Predefined line widths are counts of cjk characters.
    // 1 cjk char = 2 columns, so setting this value to 2 replicates the default behaviour.
    pub line_width_multiplier: Option<f32>,

    #[serde(default)]
    pub auto_adjust_story_clip_length: bool,
    pub story_line_count_offset: Option<i32>,
    pub text_frame_line_spacing_multiplier: Option<f32>,
    pub text_frame_font_size_multiplier: Option<f32>,
    pub story_choice_multi_line: Option<UITextConfig>,
    pub story_event_title: Option<UITextConfig>,
    pub skill_list_item_desc_font_size_multiplier: Option<f32>,
    #[serde(default)]
    pub text_common_allow_overflow: bool,
    #[serde(default)]
    pub now_loading_comic_title_ellipsis: bool,
    #[serde(default)]
    pub race_entry_landscape_disable_tategaki: bool,

    #[serde(default)]
    pub remove_ruby: bool,
    pub character_note_top_gallery_button: Option<UITextConfig>,
    pub character_note_top_talk_gallery_button: Option<UITextConfig>,

    pub home_buttons_override: Option<ButtonOverrides>,
    pub gacha_buttons_override: Option<GachaButtonOverrides>,

    pub news_url: Option<String>,

    // RESERVED
    #[serde(default)]
    pub _debug: i32
}

#[derive(Deserialize, Clone)]
pub struct GachaButtonOverrides {
    #[serde(default)]
    pub auto_adjust_layout: bool,
    pub gacha_button_default: Option<UITextConfig>,
    pub gacha_button_daily: Option<UITextConfig>,
    pub gacha_button_free: Option<UITextConfig>,
    pub gacha_button_paid: Option<UITextConfig>,
}

#[derive(Deserialize, Clone)]
pub struct ButtonOverrides {
    #[serde(default)]
    pub disable_top_text: bool,
    pub root_trainee_button: Option<UITextConfig>,
    pub root_support_card_button: Option<UITextConfig>,
    pub root_veteran_button: Option<UITextConfig>,
    pub root_veteran_short_button: Option<UITextConfig>,
    pub root_legacies_button: Option<UITextConfig>,
    pub trainee_list_button: Option<UITextConfig>,
    pub trainee_potential_lvl_up_button: Option<UITextConfig>,
    pub trainee_hint_lvl_up_button: Option<UITextConfig>,
    pub trainee_star_unlock_button: Option<UITextConfig>,
    pub trainee_star_piece_storage_button: Option<UITextConfig>,
    pub support_card_deck_button: Option<UITextConfig>,
    pub support_card_storage_button: Option<UITextConfig>,
    pub support_card_list_button: Option<UITextConfig>,
    pub support_lvl_up_button: Option<UITextConfig>,
    pub support_uncap_button: Option<UITextConfig>,
    pub veteran_list_button: Option<UITextConfig>,
    pub veteran_edit_team_button: Option<UITextConfig>,
    pub veteran_transfer_requests_button: Option<UITextConfig>,
    pub legacies_scout_button: Option<UITextConfig>,
    pub legacies_list_button: Option<UITextConfig>,
}

#[derive(Deserialize, Clone)]
pub struct UITextConfig {
    pub text: Option<String>,
    pub text_top: Option<String>,
    pub font_size: Option<i32>,
    pub line_spacing: Option<f32>,
    pub horizontal_overflow: Option<i32>,
    pub vertical_overflow: Option<i32>,
    pub best_fit: Option<bool>,
    pub min_size: Option<i32>,
    pub max_size: Option<i32>,
    pub text_anchor: Option<i32>,
    pub content_size_fitter: Option<bool>,
    pub sizedelta_x: Option<f32>,
    pub sizedelta_y: Option<f32>,
    pub anchored_position_x: Option<f32>,
    pub anchored_position_y: Option<f32>,
    pub anchor_min_x: Option<f32>,
    pub anchor_min_y: Option<f32>,
    pub anchor_max_x: Option<f32>,
    pub anchor_max_y: Option<f32>,
    pub pivot_x: Option<f32>,
    pub pivot_y: Option<f32>,
    pub offset_min_x: Option<f32>,
    pub offset_min_y: Option<f32>,
    pub offset_max_x: Option<f32>,
    pub offset_max_y: Option<f32>,
    pub position_offset_x: Option<f32>,
    pub position_offset_y: Option<f32>,
    pub position_offset_x_top: Option<f32>,
    pub position_offset_y_top: Option<f32>,
}

impl Default for LocalizedDataConfig {
    fn default() -> Self {
        default_serde_instance().expect("default instance")
    }
}

#[derive(Deserialize)]
pub struct AssetInfo<T> {
    #[cfg(target_os = "android")]
    #[serde(default)]
    android: AssetMetadata,

    #[cfg(target_os = "windows")]
    #[serde(default)]
    windows: AssetMetadata,

    pub data: Option<T>
}

// Can't derive(Default), see rust-lang/rust#26925
impl<T> Default for AssetInfo<T> {
    fn default() -> Self {
        Self {
            #[cfg(target_os = "android")]
            android: Default::default(),

            #[cfg(target_os = "windows")]
            windows: Default::default(),

            data: None
        }
    }
}

impl<T> AssetInfo<T> {
    pub fn metadata(self) -> AssetMetadata {
        #[cfg(target_os = "android")]
        return self.android;

        #[cfg(target_os = "windows")]
        return self.windows;
    }

    pub fn metadata_ref(&self) -> &AssetMetadata {
        #[cfg(target_os = "android")]
        return &self.android;

        #[cfg(target_os = "windows")]
        return &self.windows;
    }
}

#[derive(Deserialize, Clone, Default)]
pub struct AssetMetadata {
    pub bundle_name: Option<String>
}

