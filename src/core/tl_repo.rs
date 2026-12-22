use std::{collections::HashSet, fs, io::{Read, Write, Cursor}, path::{Path, PathBuf}, sync::{atomic::{self, AtomicUsize, AtomicBool}, mpsc, Arc, Mutex}, thread, cmp::max};

use arc_swap::ArcSwap;
use fnv::FnvHashMap;
use rust_i18n::t;
use serde::{Deserialize, Serialize};
use size::{Base, Size};
use thread_priority::{ThreadBuilderExt, ThreadPriority};

use crate::core::game::Region;
use super::{gui::{NotificationGuard, SimpleYesNoDialog}, hachimi::LocalizedData, http::{self, ureq_config, AsyncRequest}, utils, Error, Gui, Hachimi};
use once_cell::sync::Lazy;

#[derive(Deserialize)]
pub struct RepoInfo {
    pub name: String,
    pub index: String,
    pub short_desc: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub region: Region,
    #[serde(default)]
    pub index_mod: Option<String>,
}

impl RepoInfo {
    pub fn is_recommended(&self, current_lang_str: &str) -> bool {
        let Some(repo_tag) = self.language.as_deref() else { return false };
        let repo_tag = repo_tag.to_lowercase();
        let target = current_lang_str.to_lowercase();

        if repo_tag == target || repo_tag.starts_with(&target) {
            return true;
        }

        let sys = sys_locale::get_locale().as_deref().unwrap_or("en").to_lowercase();
        repo_tag.starts_with(&sys) || sys.starts_with(&repo_tag)
    }
}

pub fn new_meta_index_request() -> AsyncRequest<Vec<RepoInfo>> {
    let meta_index_url = &Hachimi::instance().config.load().meta_index_url;

    let req = ureq::http::Request::builder()
        .uri(meta_index_url)
        .method("GET")
        .body(ureq::Body::builder().reader(std::io::empty()))
        .expect("Failed to build meta index request");

    AsyncRequest::with_json_response(req)
}

#[derive(Deserialize)]
struct RepoIndex {
    base_url: String,
    zip_url: String,
    zip_dir: String,
    files: Vec<RepoFile>
}

#[derive(Deserialize, Clone)]
struct RepoFile {
    path: String,
    hash: String,
    size: usize
}

impl RepoFile {
    fn get_fs_path(&self, root_dir: &Path) -> PathBuf {
        // Modern Windows versions support forward slashes anyways but it doesn't hurt to do something so trivial
        #[cfg(target_os = "windows")]
        return root_dir.join(&self.path.replace("/", "\\"));

        #[cfg(not(target_os = "windows"))]
        return root_dir.join(&self.path);
    }
    fn verify_integrity(&self, full_path: &Path) -> bool {
        let Ok(mut file) = fs::File::open(full_path) else { return false };
        let mut hasher = blake3::Hasher::new();
        let mut buffer = vec![0u8; 8192];

        while let Ok(n) = file.read(&mut buffer) {
            if n == 0 { break; }
            hasher.update(&buffer[..n]);
        }

        hasher.finalize().to_hex().as_str() == self.hash
    }
}

#[derive(Clone)]
struct UpdateInfo {
    base_url: String,
    zip_url: String,
    zip_dir: String,
    files: Vec<RepoFile>, // only contains files needed for update
    is_new_repo: bool,
    cached_files: FnvHashMap<String, String>, // from repo cache
    size: usize,
    // New fields for better user communication, idk why it complains about these never being read
    update_size: usize,      // Size of changed files only
    #[allow(dead_code)]
    total_size: usize,       // Total size of all files (for ZIP downloads)
    will_use_zip: bool,      // Whether ZIP download will be used
}

#[derive(Clone)]
struct ModUpdateInfo {
    base_url: String,
    zip_url: String,
    zip_dir: String,
    files: Vec<RepoFile>,
    cached_files: FnvHashMap<String, String>,
    size: usize,
    #[allow(dead_code)]
    update_size: usize,
    #[allow(dead_code)]
    total_size: usize,
    will_use_zip: bool,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePhase {
    #[default]
    Checking,
    Downloading,
    Extracting
}

#[derive(Default, Clone)]
pub struct UpdateProgress {
    pub current: usize,
    pub total: usize,
    pub phase: UpdatePhase
}

impl UpdateProgress {
    pub fn new(current: usize, total: usize, phase: UpdatePhase) -> UpdateProgress {
        UpdateProgress {
            current,
            total,
            phase
        }
    }
}

const REPO_CACHE_FILENAME: &str = ".tl_repo_cache";
const REPO_CACHE_MOD_FILENAME: &str = ".tl_repo_cache_mod";
#[derive(Serialize, Deserialize, Default)]
struct RepoCache {
    base_url: String,
    files: FnvHashMap<String, String> // path: hash
}
const REPO_EXCLUDES_FILENAME: &str = "excludes.txt";

#[derive(Default)]
pub struct Updater {
    update_check_mutex: Mutex<()>,
    new_update: ArcSwap<Option<UpdateInfo>>,
    progress: ArcSwap<Option<UpdateProgress>>,
    new_mod_update: ArcSwap<Option<ModUpdateInfo>>,
    mod_progress: ArcSwap<Option<UpdateProgress>>,
}

const LOCALIZED_DATA_DIR: &str = "localized_data";
const CHUNK_SIZE: usize = 8192; // 8KiB
static NUM_THREADS: Lazy<usize> = Lazy::new(|| {
    let parallelism = thread::available_parallelism().unwrap().get();
    max(1, parallelism / 2)
});

const INCREMENTAL_UPDATE_LIMIT_GITHUB: usize = 55; 
const INCREMENTAL_UPDATE_LIMIT_GITLAB: usize = 250; 
const MOD_INCREMENTAL_UPDATE_LIMIT: usize = 100;
const INCREMENTAL_SIZE_RATIO_THRESHOLD: f64 = 0.8;
const ZIP_SIZE_WARNING_RATIO: f64 = 1.2;  // Warn if ZIP is 1.2x larger than changes

const MIN_CHUNK_SIZE: u64 = 1024 * 1024 * 5;

struct DownloadJob {
    agent: ureq::Agent,
    hasher: blake3::Hasher,
    buffer: Vec<u8>
}

impl DownloadJob {
    fn new(agent1: ureq::Agent) -> DownloadJob {
        DownloadJob {
            agent: agent1,
            hasher: blake3::Hasher::new(),
            buffer: vec![0u8; CHUNK_SIZE]
        }
    }
}

impl Updater {
    pub fn check_for_updates(self: Arc<Self>, pedantic: bool) {
        std::thread::spawn(move || {
            if let Err(e) = self.check_for_updates_internal(pedantic) {
                if let Some(mutex) = Gui::instance() {
                    mutex.lock().unwrap().show_notification(&format!("{}", e));
                }
                info!("{}", e);
            }
        });
    }

    fn is_github_hosted(url: &str) -> bool {
        url.contains("github.com") || 
        url.contains("githubusercontent.com") ||
        url.contains("github.io")
    }

    fn is_gitlab_hosted(url: &str) -> bool {
        url.contains("gitlab.com") || url.contains("gitlab.io")
    }

    fn should_use_zip_download(file_count: usize, update_size: usize, total_size: usize, base_url: &str) -> bool {
        // if it's on GitHub and the update has > 55 files, use ZIP to avoid 403 errors
        if Self::is_github_hosted(base_url) && file_count > INCREMENTAL_UPDATE_LIMIT_GITHUB {
            return true;
        }

        // for GitLab, 250 file limit is a safe safe buffer below the raw endpoint cap of 300
        if Self::is_gitlab_hosted(base_url) && file_count > INCREMENTAL_UPDATE_LIMIT_GITLAB {
            return true;
        }

        // as long as the update is less than 80% of the total size of the repo, keep it incremental
        if (update_size as f64) < (total_size as f64 * INCREMENTAL_SIZE_RATIO_THRESHOLD) {
            return false; 
        }

        // if the update >80% of the repo size, just grab the ZIP
        true
    }

    // get the content length or return None if nothing
    fn fetch_zip_content_length(zip_url: &str) -> Option<usize> {
        let agent = ureq::Agent::new_with_config(ureq_config());
        let res = match agent.head(zip_url).call() {
            Ok(r) => r,
            Err(_) => {
                return None;
            }
        };

        let headers = res.headers();

        headers.get("Content-Length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&size| size > 0)
    }

    fn check_for_updates_internal(&self, pedantic: bool) -> Result<(), Error> {
        // Prevent multiple update checks running at the same time
        let Ok(_guard) = self.update_check_mutex.try_lock() else {
            return Ok(());
        };

        let hachimi = Hachimi::instance();
        let config = hachimi.config.load();
        let Some(index_url) = &config.translation_repo_index else {
            return Ok(());
        };
        let ld_dir_path = config.localized_data_dir.as_ref().map(|p| hachimi.get_data_path(p));

        let checking_msg = if pedantic {
            t!("notification.checking_tl_integrity")
        } else {
            t!("notification.checking_for_tl_updates")
        };
        let checking_notif_id = if let Some(mutex) = Gui::instance() {
            Some(mutex.lock().unwrap().show_persistent_notification(&checking_msg))
        } else {
            None
        };
        let _guard = checking_notif_id.map(NotificationGuard);

        let index: RepoIndex = http::get_json(index_url)?;

        let cache_path = hachimi.get_data_path(REPO_CACHE_FILENAME);
        let repo_cache = if fs::metadata(&cache_path).is_ok() {
            let json = fs::read_to_string(&cache_path)?;
            serde_json::from_str(&json)?
        }
        else {
            RepoCache::default()
        };

        let excludes_path = hachimi.get_data_path(REPO_EXCLUDES_FILENAME);
        let excludes: HashSet<String> = if excludes_path.exists() {
            fs::read_to_string(&excludes_path)
                .unwrap_or_default()
                .lines()
                .map(|l| l.trim().replace("\\", "/")) // normalize to match repo format
                .filter(|l| !l.is_empty())
                .collect()
        } else {
            HashSet::new()
        };

        // load the mod cache to identify files managed by the addon repo
        let mod_managed_paths: HashSet<String> = if !config.disable_mod_downloads && config.translation_repo_index_mod.is_some() {
            let mod_cache_path = hachimi.get_data_path(REPO_CACHE_MOD_FILENAME);
            if fs::metadata(&mod_cache_path).is_ok() {
                let json = fs::read_to_string(&mod_cache_path).unwrap_or_default();
                let mod_cache: RepoCache = serde_json::from_str(&json).unwrap_or_default();
                mod_cache.files.keys().cloned().collect()
            } else {
                HashSet::new()
            }
        } else {
            HashSet::new()
        };

        let is_new_repo = index.base_url != repo_cache.base_url;
        let mut update_files: Vec<RepoFile> = Vec::new();
        let mut update_size: usize = 0;
        let mut total_size: usize = 0;
        for file in index.files.iter() {
            if file.path.contains("..") || Path::new(&file.path).has_root() {
                warn!("File path '{}' sanitized", file.path);
                continue;
            }

            // skip files managed by the addon repo to avoid overwriting mod changes
            if mod_managed_paths.contains(&file.path) {
                total_size += file.size;
                continue;
            }

            let updated = if is_new_repo {
                // redownload every single file because the directory will be deleted
                true
            } else if !pedantic && config.lazy_translation_updates {
                // lazy auto update, just compare index hash with cache hash
                if let Some(hash) = repo_cache.files.get(&file.path) {
                    hash != &file.hash
                } else {
                    true
                }
            } else {
                let path = ld_dir_path.as_ref().map(|p| p.join(&file.path));
                let exists = path.as_ref().map(|p| p.is_file()).unwrap_or(false);

                if !pedantic && exists && excludes.contains(&file.path) {
                    // skip excluded file unless pedantic update or the file doesn't exist in the system
                    false
                } else if let Some(hash) = repo_cache.files.get(&file.path) {
                    if let Some(path) = path { // get path or force download if path is invalid
                        // file doesn't exist -> download
                        if !exists {
                            true
                        } else {
                            if hash != &file.hash {
                                true // index hash changed -> update
                            } else if fs::metadata(&path).map(|m| m.len() as usize != file.size).unwrap_or(true) {
                                true // size mismatch -> redownload
                            } else if pedantic {
                                // full blake3 integrity check if user requested pedantic update
                                !file.verify_integrity(&path)
                            } else {
                                false // everything matches -> skip
                            }
                        }
                    } else {
                        true // path invalid -> download
                    }
                } else {
                    // file doesn't exist in cache at all -> download it
                    true
                }
            };

            if updated {
                update_files.push(file.clone());
                update_size += file.size;
            }
            total_size += file.size;
        }

        if !update_files.is_empty() {

            // Determine download strategy
            let will_use_zip = Self::should_use_zip_download(
                update_files.len(),
                update_size,
                total_size,
                &index.base_url
            );

            // Calculate actual download size — prefer real ZIP Content-Length when available
            let mut actual_download_size = if will_use_zip { total_size } else { update_size };
            if will_use_zip {
                if let Some(zip_size) = Self::fetch_zip_content_length(&index.zip_url) {
                    actual_download_size = zip_size;
                }
            }

            // Store update info with all relevant sizes
            self.new_update.store(Arc::new(Some(UpdateInfo {
                is_new_repo,
                base_url: index.base_url,
                zip_url: index.zip_url,
                zip_dir: index.zip_dir,
                files: update_files,
                cached_files: repo_cache.files,
                size: actual_download_size,
                update_size,
                total_size,
                will_use_zip,
            })));

            if let Some(mutex) = Gui::instance() {
                // Determine the dialog message based on download strategy
                let dialog_message = if will_use_zip && update_size > 0 {
                    let size_ratio = total_size as f64 / update_size.max(1) as f64;

                    if size_ratio >= ZIP_SIZE_WARNING_RATIO {
                        // Warn user about larger ZIP download
                        debug!(
                            "ZIP download warning: changed={} MB, total={} MB, ratio={:.2}x",
                            update_size / (1024 * 1024),
                            total_size / (1024 * 1024),
                            size_ratio
                        );

                        t!(
                            "tl_update_dialog.content_zip_warning",
                            changed_size = Size::from_bytes(update_size).format().with_base(Base::Base10),
                            download_size = Size::from_bytes(total_size).format().with_base(Base::Base10)
                        )
                    } else {
                        // ZIP is being used but size difference is not significant
                        t!("tl_update_dialog.content", size = Size::from_bytes(actual_download_size).format().with_base(Base::Base10))
                    }
                } else {
                    // Incremental update or no warning needed
                    t!("tl_update_dialog.content", size = Size::from_bytes(actual_download_size).format().with_base(Base::Base10))
                };

                mutex.lock().unwrap().show_window(Box::new(SimpleYesNoDialog::new(
                    &t!("tl_update_dialog.title"),
                    &dialog_message,
                    |ok| {
                        if !ok { return; }
                        Hachimi::instance().tl_updater.clone().run();
                    }
                )));
            }
        }
        else {
            let mut mod_updates_found = false;
            // only cascade to mod check on non-pedantic runs, pedantic mod check has its own button
            if !pedantic && !config.disable_mod_downloads {
                if let Some(mod_index_url) = &config.translation_repo_index_mod {
                    mod_updates_found = self.check_for_mod_updates(mod_index_url, false, &config, &ld_dir_path)?;
                }
            }
            if !mod_updates_found {
                if let Some(mutex) = Gui::instance() {
                    let msg = if pedantic {
                        t!("notification.nothing_to_repair")
                    } else {
                        t!("notification.no_tl_updates")
                    };
                    mutex.lock().unwrap().show_notification(&msg);
                }
            }
        }

        Ok(())
    }

    fn check_for_mod_updates(
        &self,
        mod_index_url: &str,
        pedantic: bool,
        config: &crate::core::hachimi::Config,
        ld_dir_path: &Option<PathBuf>,
    ) -> Result<bool, Error> {
        let hachimi = Hachimi::instance();

        let mod_index: RepoIndex = match http::get_json(mod_index_url) {
            Ok(idx) => idx,
            Err(e) => {
                warn!("Failed to fetch mod index: {}", e);
                return Ok(false);
            }
        };

        let mod_cache_path = hachimi.get_data_path(REPO_CACHE_MOD_FILENAME);
        let mod_cache: RepoCache = if fs::metadata(&mod_cache_path).is_ok() {
            let json = fs::read_to_string(&mod_cache_path)?;
            serde_json::from_str(&json)?
        } else {
            RepoCache::default()
        };

        let excludes_path = hachimi.get_data_path(REPO_EXCLUDES_FILENAME);
        let excludes: HashSet<String> = if excludes_path.exists() {
            fs::read_to_string(&excludes_path)
                .unwrap_or_default()
                .lines()
                .map(|l| l.trim().replace("\\", "/"))
                .filter(|l| !l.is_empty())
                .collect()
        } else {
            HashSet::new()
        };

        let is_new_mod = mod_index.base_url != mod_cache.base_url;
        let mut update_files: Vec<RepoFile> = Vec::new();
        let mut update_size: usize = 0;
        let mut total_size: usize = 0;

        for file in mod_index.files.iter() {
            if file.path.contains("..") || Path::new(&file.path).has_root() {
                warn!("Mod file path '{}' sanitized", file.path);
                continue;
            }

            let updated = if is_new_mod {
                true
            } else if !pedantic && config.lazy_translation_updates {
                if let Some(hash) = mod_cache.files.get(&file.path) {
                    hash != &file.hash
                } else {
                    true
                }
            } else {
                let path = ld_dir_path.as_ref().map(|p| p.join(&file.path));
                let exists = path.as_ref().map(|p| p.is_file()).unwrap_or(false);

                if !pedantic && exists && excludes.contains(&file.path) {
                    false
                } else if let Some(hash) = mod_cache.files.get(&file.path) {
                    if let Some(path) = path {
                        if !exists {
                            true
                        } else if hash != &file.hash {
                            true
                        } else if fs::metadata(&path).map(|m| m.len() as usize != file.size).unwrap_or(true) {
                            true
                        } else if pedantic {
                            !file.verify_integrity(&path)
                        } else {
                            false
                        }
                    } else {
                        true
                    }
                } else {
                    true
                }
            };

            if updated {
                update_files.push(file.clone());
                update_size += file.size;
            }
            total_size += file.size;
        }

        if !update_files.is_empty() {

            let will_use_zip = update_files.len() > MOD_INCREMENTAL_UPDATE_LIMIT
                || Self::should_use_zip_download(
                    update_files.len(),
                    update_size,
                    total_size,
                    &mod_index.base_url,
                );
            let mut actual_download_size = if will_use_zip { total_size } else { update_size };
            if will_use_zip {
                if let Some(zip_size) = Self::fetch_zip_content_length(&mod_index.zip_url) {
                    actual_download_size = zip_size;
                }
            }

            self.new_mod_update.store(Arc::new(Some(ModUpdateInfo {
                base_url: mod_index.base_url,
                zip_url: mod_index.zip_url,
                zip_dir: mod_index.zip_dir,
                files: update_files,
                cached_files: mod_cache.files,
                size: actual_download_size,
                update_size,
                total_size,
                will_use_zip,
            })));

            if let Some(mutex) = Gui::instance() {
                let dialog_message = t!("tl_update_dialog.content_mod", size = Size::from_bytes(actual_download_size).format().with_base(Base::Base10));

                mutex.lock().unwrap().show_window(Box::new(SimpleYesNoDialog::new(
                    &t!("tl_update_dialog.title_mod"),
                    &dialog_message,
                    |ok| {
                        if !ok { return; }
                        Hachimi::instance().tl_updater.clone().run_mod();
                    }
                )));
            }
            return Ok(true);
        }

        Ok(false)
    }

    pub fn check_for_mod_updates_only(self: Arc<Self>, pedantic: bool) {
        std::thread::spawn(move || {
            if let Err(e) = self.check_for_mod_updates_only_internal(pedantic) {
                if let Some(mutex) = Gui::instance() {
                    mutex.lock().unwrap().show_notification(&format!("{}", e));
                }
                info!("{}", e);
            }
        });
    }

    fn check_for_mod_updates_only_internal(&self, pedantic: bool) -> Result<(), Error> {
        let Ok(_guard) = self.update_check_mutex.try_lock() else {
            return Ok(());
        };

        let hachimi = Hachimi::instance();
        let config = hachimi.config.load();
        let Some(mod_index_url) = &config.translation_repo_index_mod else {
            return Ok(());
        };
        let ld_dir_path = config.localized_data_dir.as_ref().map(|p| hachimi.get_data_path(p));

        let checking_msg = if pedantic {
            t!("notification.checking_tlmod_integrity")
        } else {
            t!("notification.checking_for_tlmod_updates")
        };
        let checking_notif_id = if let Some(mutex) = Gui::instance() {
            Some(mutex.lock().unwrap().show_persistent_notification(&checking_msg))
        } else {
            None
        };
        let _guard = checking_notif_id.map(NotificationGuard);

        let found = self.check_for_mod_updates(mod_index_url, pedantic, &config, &ld_dir_path)?;
        if !found {
            if let Some(mutex) = Gui::instance() {
                let msg = if pedantic {
                    t!("notification.nothing_to_repair")
                } else {
                    t!("notification.no_tlmod_updates")
                };
                mutex.lock().unwrap().show_notification(&msg);
            }
        }

        Ok(())
    }

    pub fn run(self: Arc<Self>) {
        std::thread::Builder::new()
            .name("tl_repo_updater".into())
            .stack_size(8 * 1024 * 1024) // increase stack size to 8MB to prevent 0xc0000409 (Stack Buffer Overrun) during single-threaded downloads
            .spawn(move || {
                if let Err(e) = self.clone().run_internal() {
                    error!("{}", e);
                    self.progress.store(Arc::new(None));
                    Hachimi::instance().load_localized_data();
                    if let Some(mutex) = Gui::instance() {
                        mutex.lock().unwrap().show_notification(&t!("notification.update_failed", reason = e.to_string()));
                    }
                }
            })
            .expect("Failed to spawn updater thread");
    }

    fn run_internal(self: Arc<Self>) -> Result<(), Error> {
        let Some(update_info) = (**self.new_update.load()).clone() else {
            return Ok(());
        };
        self.new_update.store(Arc::new(None));

        self.progress.store(Arc::new(Some(UpdateProgress::new(0, update_info.size, UpdatePhase::Downloading))));
        if let Some(mutex) = Gui::instance() {
            mutex.lock().unwrap().update_progress_visible = true;
        }

        // Empty the localized data so files couldnt be accessed while update is in progress
        let hachimi = Hachimi::instance();
        hachimi.localized_data.store(Arc::new(LocalizedData::default()));

        // Clear the localized data if downloading from a new repo
        let localized_data_dir = hachimi.get_data_path(LOCALIZED_DATA_DIR);
        if update_info.is_new_repo {
            // rm -rf
            if let Ok(meta) = fs::metadata(&localized_data_dir) {
                if meta.is_dir() {
                    fs::remove_dir_all(&localized_data_dir)?;
                }
            }
        }

        fs::create_dir_all(&localized_data_dir)?;

        // Download the files - use the pre-determined strategy
        let cached_files = Arc::new(Mutex::new(update_info.cached_files.clone()));
        let error_count = if update_info.will_use_zip {
            self.clone().download_zip(&update_info, &localized_data_dir, cached_files.clone())
        }
        else {
            self.clone().download_incremental(&update_info, &localized_data_dir, cached_files.clone())
        }?;

        // Modify the config if needed
        if hachimi.config.load().localized_data_dir.is_none() {
            let mut config = (**hachimi.config.load()).clone();
            config.localized_data_dir = Some(LOCALIZED_DATA_DIR.to_owned());
            hachimi.save_and_reload_config(config)?;
        }

        // Drop the download state
        self.progress.store(Arc::new(None));

        // Reload the localized data
        hachimi.load_localized_data();

        // Save the repo cache (done last so if any of the previous fails, the entire update would be voided)
        let repo_cache = RepoCache {
            base_url: update_info.base_url.clone(),
            files: cached_files.lock().unwrap().clone()
        };
        let cache_path = hachimi.get_data_path(REPO_CACHE_FILENAME);
        utils::write_json_file(&repo_cache, &cache_path)?;

        if let Some(mutex) = Gui::instance() {
            let mut gui = mutex.lock().unwrap();
            gui.show_notification(&t!("notification.update_completed"));
            if error_count > 0 {
                gui.show_notification(&t!("notification.errors_during_update", count = error_count));
            }
        }

        // after main tl update completes, check now for addon updates
        let config = hachimi.config.load();
        if !config.disable_mod_downloads {
            if let Some(mod_index_url) = &config.translation_repo_index_mod {
                let ld_dir_path = config.localized_data_dir.as_ref().map(|p| hachimi.get_data_path(p));
                if let Err(e) = self.check_for_mod_updates(mod_index_url, false, &config, &ld_dir_path) {
                    warn!("Failed to check for mod updates: {}", e);
                }
            }
        }

        Ok(())
    }

    pub fn run_mod(self: Arc<Self>) {
        std::thread::Builder::new()
            .name("tl_repo_mod_updater".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                if let Err(e) = self.clone().run_mod_internal() {
                    error!("{}", e);
                    self.progress.store(Arc::new(None));
                    Hachimi::instance().load_localized_data();
                    if let Some(mutex) = Gui::instance() {
                        mutex.lock().unwrap().show_notification(&t!("notification.update_failed", reason = e.to_string()));
                    }
                }
            })
            .expect("Failed to spawn mod updater thread");
    }

    fn run_mod_internal(self: Arc<Self>) -> Result<(), Error> {
        let Some(mod_info) = (**self.new_mod_update.load()).clone() else {
            return Ok(());
        };
        self.new_mod_update.store(Arc::new(None));

        let update_info = UpdateInfo {
            base_url: mod_info.base_url.clone(),
            zip_url: mod_info.zip_url.clone(),
            zip_dir: mod_info.zip_dir.clone(),
            files: mod_info.files.clone(),
            is_new_repo: false,
            cached_files: mod_info.cached_files.clone(),
            size: mod_info.size,
            update_size: mod_info.update_size,
            total_size: mod_info.total_size,
            will_use_zip: mod_info.will_use_zip,
        };

        self.progress.store(Arc::new(Some(UpdateProgress::new(0, update_info.size, UpdatePhase::Downloading))));
        if let Some(mutex) = Gui::instance() {
            mutex.lock().unwrap().update_progress_visible = true;
        }

        let hachimi = Hachimi::instance();
        hachimi.localized_data.store(Arc::new(LocalizedData::default()));

        let localized_data_dir = hachimi.get_data_path(LOCALIZED_DATA_DIR);
        fs::create_dir_all(&localized_data_dir)?;

        let cached_files = Arc::new(Mutex::new(update_info.cached_files.clone()));
        let error_count = if update_info.will_use_zip {
            self.clone().download_zip(&update_info, &localized_data_dir, cached_files.clone())
        } else {
            self.clone().download_incremental(&update_info, &localized_data_dir, cached_files.clone())
        }?;

        self.progress.store(Arc::new(None));

        hachimi.load_localized_data();

        let mod_cache = RepoCache {
            base_url: mod_info.base_url.clone(),
            files: cached_files.lock().unwrap().clone()
        };
        let mod_cache_path = hachimi.get_data_path(REPO_CACHE_MOD_FILENAME);
        utils::write_json_file(&mod_cache, &mod_cache_path)?;

        if let Some(mutex) = Gui::instance() {
            let mut gui = mutex.lock().unwrap();
            gui.show_notification(&t!("notification.mod_update_completed"));
            if error_count > 0 {
                gui.show_notification(&t!("notification.errors_during_update", count = error_count));
            }
        }
        Ok(())
    }

    fn download_incremental(
        self: Arc<Self>,
        update_info: &UpdateInfo,
        localized_data_dir: &Path,
        cached_files: Arc<Mutex<FnvHashMap<String, String>>>
    ) -> Result<usize, Error> {
        let total_size = update_info.size;
        let current_bytes = Arc::new(AtomicUsize::new(0));
        let non_fatal_error_count = Arc::new(AtomicUsize::new(0));
        let fatal_error = Arc::new(Mutex::new(None::<Error>));
        let stop_signal = Arc::new(AtomicBool::new(false));

        let shared_agent: ureq::Agent = ureq::Agent::new_with_config(ureq_config());

        let (sender, receiver) = mpsc::channel::<RepoFile>();
        let receiver = Arc::new(Mutex::new(receiver));

        let mut handles = Vec::with_capacity(*NUM_THREADS);
        for _ in 0..*NUM_THREADS {
            let updater = self.clone();
            let localized_data_dir_clone = localized_data_dir.to_path_buf();
            let base_url_clone = update_info.base_url.clone();
            let cached_files_clone = Arc::clone(&cached_files);
            let current_bytes_clone = Arc::clone(&current_bytes);
            let non_fatal_error_count_clone = Arc::clone(&non_fatal_error_count);
            let fatal_error_clone = Arc::clone(&fatal_error);
            let stop_signal_clone = Arc::clone(&stop_signal);
            let receiver_clone = Arc::clone(&receiver);

            let thread_agent = shared_agent.clone();

            let handle = thread::Builder::new()
                .name("incremental_downloader".into())
                .stack_size(8 * 1024 * 1024)
                .spawn_with_priority(ThreadPriority::Min, move |result| {
                    if result.is_err() {
                        warn!("Failed to set background thread priority for incremental downloader.");
                    }
                    let mut job = DownloadJob::new(thread_agent);

                    while let Ok(repo_file) = receiver_clone.lock().unwrap().recv() {
                        if stop_signal_clone.load(atomic::Ordering::Relaxed) { break; }

                        let file_path = repo_file.get_fs_path(&localized_data_dir_clone);
                        let url = utils::concat_unix_path(&base_url_clone, &repo_file.path);

                        let execute_result = (|| -> Result<String, Error> {
                            if let Some(parent) = Path::new(&file_path).parent() {
                                fs::create_dir_all(parent)?;
                            }
                            let mut part_path = file_path.clone().into_os_string();
                            part_path.push(".part");
                            let part_path = PathBuf::from(part_path);

                            let download = (|| -> Result<(), Error> {
                                let mut file = fs::File::create(&part_path)?;
                                let res = job.agent.get(&url).call()?;

                                http::download_file_buffered(res, &mut file, &mut job.buffer, |bytes| {
                                    job.hasher.update(bytes);
                                    let prev_size = current_bytes_clone.fetch_add(bytes.len(), atomic::Ordering::SeqCst);
                                    updater.progress.store(Arc::new(Some(UpdateProgress::new(prev_size + bytes.len(), total_size, UpdatePhase::Downloading))));
                                })
                            })();

                            let hash = job.hasher.finalize().to_hex().to_string();
                            job.hasher.reset();

                            if let Err(e) = download {
                                let _ = fs::remove_file(&part_path);
                                return Err(e);
                            }
                            if hash != repo_file.hash {
                                let _ = fs::remove_file(&part_path);
                                return Err(Error::FileHashMismatch(file_path.to_str().unwrap_or("").to_string()));
                            }
                            if let Err(e) = fs::rename(&part_path, &file_path) {
                                let _ = fs::remove_file(&part_path);
                                return Err(e.into());
                            }
                            Ok(hash)
                        })();

                        match execute_result {
                            Ok(hash) => {
                                cached_files_clone.lock().unwrap().insert(repo_file.path.clone(), hash);
                            },
                            Err(e) => {
                                if matches!(e, Error::OutOfDiskSpace | Error::FileHashMismatch(_)) {
                                    error!("Fatal error during incremental download: {}", e);
                                    *fatal_error_clone.lock().unwrap() = Some(e);
                                    stop_signal_clone.store(true, atomic::Ordering::Relaxed);
                                    return;
                                } else {
                                    error!("Non-fatal error during incremental download: {}", e);
                                    non_fatal_error_count_clone.fetch_add(1, atomic::Ordering::SeqCst);
                                }
                            }
                        }
                    }
                }).unwrap();
            handles.push(handle);
        }

        for repo_file in update_info.files.iter() {
            if sender.send(repo_file.clone()).is_err() { break; }
        }
        drop(sender);

        for handle in handles {
            handle.join().unwrap();
        }

        if let Some(err) = fatal_error.lock().unwrap().take() {
            return Err(err);
        }

        Ok(non_fatal_error_count.load(atomic::Ordering::Relaxed))
    }

    fn download_zip(
        self: Arc<Self>,
        update_info: &UpdateInfo,
        localized_data_dir: &Path,
        cached_files: Arc<Mutex<FnvHashMap<String, String>>>
    ) -> Result<usize, Error> {
        let zip_path = localized_data_dir.join(".tmp.zip");
        // idk compiler going monkey mode unless i add this
        #[allow(unused_assignments)]
        let mut error_count = 0;

        {
            // Use UpdateInfo.size for progress — already resolved to Content-Length in check phase
            let progress_total = update_info.size;

            let downloaded = Arc::new(AtomicUsize::new(0));
            let self_clone = self.clone();
            let downloaded_clone = downloaded.clone();

            let progress_bar = Arc::new(move |bytes_read: usize| {
                let prev_size = downloaded_clone.fetch_add(bytes_read, atomic::Ordering::Relaxed);
                let current = prev_size + bytes_read;
                self_clone.progress.store(Arc::new(Some(UpdateProgress::new(current, progress_total, UpdatePhase::Downloading))));
            });

            http::download_file_parallel(
                &update_info.zip_url,
                &zip_path,
                *NUM_THREADS,
                MIN_CHUNK_SIZE,
                CHUNK_SIZE,
                progress_bar
            )?;

            let files_to_extract = Arc::new(
                update_info.files.iter()
                    .map(|f| (utils::concat_unix_path(&update_info.zip_dir, &f.path), f.clone()))
                    .collect::<FnvHashMap<_, _>>()
            );

            let zip_file = fs::File::open(&zip_path)?;
            let mmap = Arc::new(unsafe { memmap2::Mmap::map(&zip_file)? });

            let total_size = update_info.update_size;
            let current_bytes = Arc::new(AtomicUsize::new(0));
            let non_fatal_error_count = Arc::new(AtomicUsize::new(0));
            let fatal_error = Arc::new(Mutex::new(None::<Error>));
            let stop_signal = Arc::new(AtomicBool::new(false));

            let (sender, receiver) = mpsc::channel::<usize>();
            let receiver = Arc::new(Mutex::new(receiver));
            let mut handles = Vec::with_capacity(*NUM_THREADS);

            for _ in 0..*NUM_THREADS {
                let updater = self.clone();
                let mmap_thread = Arc::clone(&mmap);
                let files_to_extract_clone = Arc::clone(&files_to_extract);
                let localized_data_dir_clone = localized_data_dir.to_path_buf();
                let cached_files_clone = Arc::clone(&cached_files);
                let current_bytes_clone = Arc::clone(&current_bytes);
                let non_fatal_error_count_clone = Arc::clone(&non_fatal_error_count);
                let fatal_error_clone = Arc::clone(&fatal_error);
                let stop_signal_clone = Arc::clone(&stop_signal);
                let receiver_clone = Arc::clone(&receiver);

                let handle = thread::Builder::new()
                    .name("zip_extractor".into())
                    .stack_size(8 * 1024 * 1024)
                    .spawn_with_priority(ThreadPriority::Min, move |result| {
                        if result.is_err() {
                            warn!("Failed to set background thread priority for zip extractor.");
                        }

                        let mut archive = match zip::ZipArchive::new(Cursor::new(&mmap_thread[..])) {
                            Ok(a) => a,
                            Err(_) => return,
                        };

                        let mut buffer = vec![0u8; CHUNK_SIZE];
                        let mut hasher = blake3::Hasher::new();

                        while let Ok(i) = receiver_clone.lock().unwrap().recv() {
                            if stop_signal_clone.load(atomic::Ordering::Relaxed) { break; }

                            let mut zip_entry = match archive.by_index(i) {
                                Ok(entry) => entry,
                                Err(_) => {
                                    non_fatal_error_count_clone.fetch_add(1, atomic::Ordering::SeqCst);
                                    continue;
                                }
                            };

                            let repo_file = match files_to_extract_clone.get(zip_entry.name()) {
                                Some(file) => file.clone(),
                                None => continue,
                            };

                            let path = repo_file.get_fs_path(&localized_data_dir_clone);
                            if let Some(parent) = path.parent() {
                                if fs::create_dir_all(parent).is_err() {
                                    non_fatal_error_count_clone.fetch_add(1, atomic::Ordering::SeqCst);
                                    continue;
                                }
                            }

                            let mut part_path = path.clone().into_os_string();
                            part_path.push(".part");
                            let part_path = PathBuf::from(part_path);

                            let mut out_file = match fs::File::create(&part_path) {
                                Ok(file) => file,
                                Err(_) => {
                                    non_fatal_error_count_clone.fetch_add(1, atomic::Ordering::SeqCst);
                                    continue;
                                }
                            };

                            let mut entry_ok = true;
                            loop {
                                match zip_entry.read(&mut buffer) {
                                    Ok(0) => break,
                                    Ok(read_bytes) => {
                                        let data_slice = &buffer[..read_bytes];
                                        if out_file.write_all(data_slice).is_err() {
                                            let _ = fs::remove_file(&part_path);
                                            *fatal_error_clone.lock().unwrap() = Some(Error::OutOfDiskSpace);
                                            stop_signal_clone.store(true, atomic::Ordering::Relaxed);
                                            return;
                                        }
                                        hasher.update(data_slice);
                                        let prev_size = current_bytes_clone.fetch_add(read_bytes, atomic::Ordering::SeqCst);
                                        updater.progress.store(Arc::new(Some(UpdateProgress::new(prev_size + read_bytes, total_size, UpdatePhase::Extracting))));
                                    }
                                    Err(_) => {
                                        non_fatal_error_count_clone.fetch_add(1, atomic::Ordering::SeqCst);
                                        entry_ok = false;
                                        break;
                                    }
                                }
                            }

                            let hash = hasher.finalize().to_hex().to_string();
                            hasher.reset();

                            if !entry_ok {
                                let _ = fs::remove_file(&part_path);
                                continue;
                            }
                            if hash != repo_file.hash {
                                let path_str = path.to_str().unwrap_or("").to_string();
                                let _ = fs::remove_file(&part_path);
                                *fatal_error_clone.lock().unwrap() = Some(Error::FileHashMismatch(path_str));
                                stop_signal_clone.store(true, atomic::Ordering::Relaxed);
                                return;
                            }
                            if fs::rename(&part_path, &path).is_err() {
                                let _ = fs::remove_file(&part_path);
                                non_fatal_error_count_clone.fetch_add(1, atomic::Ordering::SeqCst);
                                continue;
                            }

                            cached_files_clone.lock().unwrap().insert(repo_file.path.clone(), hash);
                        }
                    }).unwrap();
                handles.push(handle);
            }

            let zip_len = zip::ZipArchive::new(Cursor::new(&mmap[..]))?.len();
            for i in 0..zip_len {
                if sender.send(i).is_err() { break; }
            }
            drop(sender);

            for handle in handles {
                handle.join().unwrap();
            }

            if let Some(err) = fatal_error.lock().unwrap().take() { return Err(err); }
            error_count = non_fatal_error_count.load(atomic::Ordering::Relaxed);
        }

        if let Err(e) = fs::remove_file(&zip_path) {
            error!("Failed to remove temporary file '{}': {}", zip_path.display(), e);
            error_count += 1;
        }

        Ok(error_count)
    }

    pub fn progress(&self) -> Option<UpdateProgress> {
        (**self.progress.load()).clone()
    }

    pub fn mod_progress(&self) -> Option<UpdateProgress> {
        (**self.mod_progress.load()).clone()
    }
}
