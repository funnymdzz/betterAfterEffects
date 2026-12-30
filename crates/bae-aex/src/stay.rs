//! General plug-ins that stay while BAE runs ([`bae_aex_host::stay`]): FX Console and others
//! that ask AE for idle time. Which ones do is known once each was started; what they asked
//! for is kept with the file's stamp, so that of the others none is started again, and
//! somebody without such a plug-in has no process more.
//!
//! They start once BAE's window is there, on the thread that read the plug-in folders. One
//! that crashes is gone until BAE starts again, and says so once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use bae_aex_host::ipc::{PluginScript, Runner, RunnerError, ScriptOutcome};
use bae_aex_host::stay::{Now, Resident, Serves, Stays};
use bae_plugin::{Notice, NoticeKind, Notices};
use bae_render::effect::CompFacts;
use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};

use crate::catalog::stamp;
use crate::effect::comp_info;

/// What is known of a general plug-in's file from when it was started.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Known {
    /// The file's stamp then.
    stamp: (u64, u64),
    /// The runner it was started in.
    runner: (u64, u64),
    /// What it asked for, or why it did not start.
    stays: Result<Stays, String>,
    /// How often in a row it did not start, or crashed soon.
    #[serde(default)]
    crashes: u32,
}

/// Of these is none started any more until its file or BAE changes.
const CRASHES_BEFORE_GIVING_UP: u32 = 3;
/// One that crashes later did not crash "soon".
const SOON: Duration = Duration::from_secs(600);

const ADOBES: &str = "one of Adobe's own";

/// The file that is kept in.
#[derive(Default)]
struct Kept {
    path: PathBuf,
    files: BTreeMap<PathBuf, Known>,
}

impl Kept {
    fn save(&self) {
        let saved = serde_json::to_vec(&self.files)
            .map_err(std::io::Error::other)
            .and_then(|bytes| bae_platform::settings::write_atomic(&self.path, &bytes));
        if let Err(e) = saved {
            tracing::warn!("What the AE plug-ins that stay asked for is not kept: {e}");
        }
    }
}

/// Whether a plug-in is started, going by what is known of it. (One of Adobe's never is.)
fn is_started(known: Option<&Known>, runner: (u64, u64)) -> bool {
    let Some(known) = known else {
        return true;
    };
    let wants = match &known.stays {
        Ok(stays) => stays.idle,
        Err(why) => why != ADOBES,
    };
    wants && (known.runner != runner || known.crashes < CRASHES_BEFORE_GIVING_UP)
}

/// BAE as the plug-ins see it.
#[derive(Default)]
struct Bae {
    /// Its main window ([`tell`]), once it is there.
    owner: Option<usize>,
    /// What `now` was made of: in front, the active comp's id, the project's stamp, in Chinese.
    of: Option<(bool, Option<u32>, u64, bool)>,
    now: Now,
    residents: Vec<(u64, Resident)>,
}

static BAE: Mutex<Bae> = Mutex::new(Bae {
    owner: None,
    of: None,
    now: Now {
        front: false,
        active_comp: None,
        stamp: 0,
        chinese: false,
    },
    residents: Vec::new(),
});
/// BAE's window is there.
static THERE: Condvar = Condvar::new();
/// There are plug-ins that stay, or that may: they want to know what [`tell`] says.
static WANTED: AtomicBool = AtomicBool::new(false);

/// What BAE's window does, before each time it waits for the user: whether it is the one in
/// front, the active comp, and the project's stamp. `owner` is its handle on Windows. What
/// changed goes to the plug-ins that stay.
pub fn tell(owner: usize, front: bool, active_comp: Option<&CompFacts>, stamp: u64) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !WANTED.load(Ordering::Acquire) && SAID.load(Ordering::Relaxed) {
        return;
    }
    let mut bae = BAE.lock();
    if bae.owner.replace(owner).is_none() {
        SAID.store(true, Ordering::Relaxed);
        THERE.notify_all();
    }
    let chinese = bae_i18n::lang() == bae_i18n::Lang::Zh;
    let of = Some((front, active_comp.map(|c| c.ae_id), stamp, chinese));
    if bae.of == of {
        return;
    }
    bae.of = of;
    bae.now = Now {
        front,
        active_comp: active_comp.map(|c| comp_info(c, 1.0)),
        stamp,
        chinese,
    };
    for (_, resident) in &bae.residents {
        resident.tell(bae.now.clone());
    }
}

/// The processes of the plug-ins that stay.
pub fn processes() -> Vec<u32> {
    let bae = BAE.lock();
    bae.residents.iter().map(|(_, r)| r.process()).collect()
}

/// Starts those of the general plug-ins in `files` that stay, once BAE's window is there;
/// what they ask for is kept at `kept`.
pub(crate) fn start(files: Vec<PathBuf>, runner_exe: &Path, kept: &Path, notices: &Notices) {
    static KEPT: OnceLock<Arc<Mutex<Kept>>> = OnceLock::new();
    let runner = stamp(runner_exe);
    let known = std::fs::read(kept)
        .ok()
        .and_then(|b| bae_model::read_json::<BTreeMap<PathBuf, Known>>(&b).ok());
    let mut known = known.unwrap_or_default();
    known.retain(|path, known| files.contains(path) && known.stamp == stamp(path));
    let kept = KEPT.get_or_init(|| {
        Arc::new(Mutex::new(Kept {
            path: kept.to_owned(),
            files: known,
        }))
    });
    let mut files = files;
    files.dedup();
    files.retain(|path| {
        let mut kept = kept.lock();
        if !is_started(kept.files.get(path), runner) {
            return false;
        }
        let adobes = !kept.files.contains_key(path) && bae_aex_host::scan::is_adobes(path);
        if adobes {
            let known = Known {
                stamp: stamp(path),
                runner,
                stays: Err(ADOBES.into()),
                crashes: 0,
            };
            kept.files.insert(path.clone(), known);
        }
        !adobes
    });
    kept.lock().save();
    if files.is_empty() {
        return;
    }
    WANTED.store(true, Ordering::Release);
    // (BAE may be waiting for the user since nobody wanted to know.)
    crate::effect::scripts::wake();
    let owner = {
        let mut bae = BAE.lock();
        while bae.owner.is_none() {
            THERE.wait(&mut bae);
        }
        bae.owner.unwrap_or_default()
    };
    for path in files {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let began = Instant::now();
        // What one opens that stays is for the user. (Of those not known yet most do not.)
        let known = (kept.lock().files.get(&path)).is_some_and(|k| k.stays.is_ok());
        let started = started(runner_exe, &path, owner, known);
        let (stays, left) = match started {
            Ok((stays, runner)) => (Ok(stays), Some(runner)),
            Err(e) => (Err(e), None),
        };
        match &stays {
            Ok(stays) => tracing::info!(
                "AE plug-in {name} started in {:?}: idle time {}, commands {:?}",
                began.elapsed(),
                stays.idle,
                stays.commands
            ),
            Err(e) => tracing::warn!("AE plug-in {name} did not start: {e}"),
        }
        let stays_on = stays.as_ref().is_ok_and(|s| s.idle);
        {
            let mut kept = kept.lock();
            let before = kept.files.get(&path).filter(|known| known.runner == runner);
            let crashes = before.map_or(0, |known| known.crashes) + u32::from(stays.is_err());
            let known = Known {
                stamp: stamp(&path),
                runner,
                stays: stays.map_err(|e| e.to_string()),
                crashes,
            };
            kept.files.insert(path.clone(), known);
            kept.save();
        }
        let Some(left) = left.filter(|_| stays_on) else {
            continue;
        };
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let host = Host {
            number,
            name: name.into_owned(),
            path,
            began: Instant::now(),
            kept: kept.clone(),
            notices: notices.clone(),
        };
        // (Under the lock: what BAE says from here on reaches it, and its end finds it.)
        let mut bae = BAE.lock();
        match Resident::new(left, host) {
            Ok(resident) => {
                resident.tell(bae.now.clone());
                bae.residents.push((number, resident));
            }
            Err(e) => tracing::warn!("an AE plug-in cannot stay: {e}"),
        }
    }
    let nobody = BAE.lock().residents.is_empty();
    if nobody {
        WANTED.store(false, Ordering::Release);
    }
}

/// The plug-in file `path`, started: what it asks for, and its process, which is one whose
/// windows the user sees if it stays, or is `known` to.
fn started(
    runner_exe: &Path,
    path: &Path,
    owner: usize,
    known: bool,
) -> Result<(Stays, Runner), RunnerError> {
    let start = |seen: bool| {
        let mut runner = match seen {
            true => Runner::start_for_user(runner_exe, path)?,
            false => Runner::start_for(runner_exe, path)?,
        };
        let owner = match runner.is_unseen() {
            true => bae_aex_host::windows::unseen_owner(),
            false => owner,
        };
        Ok((runner.stay(path, owner)?, runner))
    };
    match start(known) {
        Ok((stays, runner)) if stays.idle && runner.is_unseen() => {
            drop(runner);
            start(true)
        }
        // It asks something, and the user wants to see it.
        Err(RunnerError::Unseen) => start(false),
        done => done,
    }
}

/// BAE for one of them.
struct Host {
    number: u64,
    name: String,
    path: PathBuf,
    began: Instant,
    kept: Arc<Mutex<Kept>>,
    notices: Notices,
}

impl Serves for Host {
    fn script(&mut self, asked: &PluginScript) -> ScriptOutcome {
        crate::effect::scripts::run(&self.name, asked)
    }

    fn in_front(&mut self, process: u32, window: usize) {
        bae_platform::process::bring_forward(process, window);
    }

    fn ended(self, why: RunnerError) {
        let owner = {
            let mut bae = BAE.lock();
            bae.residents.retain(|(n, _)| *n != self.number);
            bae.owner
        };
        // (It may have had a window open that BAE's waited for.)
        bae_platform::process::take_input_again(owner.unwrap_or_default());
        let mut kept = self.kept.lock();
        if let Some(known) = kept.files.get_mut(&self.path) {
            let soon = self.began.elapsed() < SOON;
            known.crashes = if soon { known.crashes + 1 } else { 1 };
            kept.save();
        }
        self.notices.post(Notice {
            kind: NoticeKind::Disabled,
            plugin: self.name,
            detail: why.to_string(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One is started to see what it asks for, then only if it asks for idle time, and not
    /// one that crashes every time.
    #[test]
    fn those_that_ask_for_idle_time_are_started() {
        let bae = (1, 1);
        let known = |stays, runner, crashes| Known {
            stamp: (0, 0),
            runner,
            stays,
            crashes,
        };
        let idle = |idle| {
            Ok(Stays {
                idle,
                commands: Vec::new(),
            })
        };
        assert!(is_started(None, bae));
        assert!(is_started(Some(&known(idle(true), bae, 2)), bae));
        assert!(!is_started(Some(&known(idle(false), bae, 0)), bae));
        assert!(!is_started(Some(&known(idle(true), bae, 3)), bae));
        // Another BAE: what failed is tried again, what it asks for stays known.
        assert!(is_started(Some(&known(idle(true), (2, 2), 3)), bae));
        assert!(!is_started(Some(&known(idle(false), (2, 2), 0)), bae));
        let failed = || Err("it crashed".to_owned());
        assert!(is_started(Some(&known(failed(), bae, 1)), bae));
        assert!(!is_started(Some(&known(failed(), bae, 3)), bae));
        assert!(is_started(Some(&known(failed(), (2, 2), 3)), bae));
        assert!(!is_started(
            Some(&known(Err(ADOBES.into()), (2, 2), 0)),
            bae
        ));
    }
}
