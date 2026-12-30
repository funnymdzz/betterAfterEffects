//! ExtendScript a plug-in runs while a person uses it (AEGP_ExecuteScript in a click on
//! its own control, for a changed parameter, in its dialog): the thread that waits for
//! the plug-in hands it to the one the project is on, as AE runs them on its main thread.

use std::sync::OnceLock;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use bae_aex_host::ipc::{PluginScript, ScriptOutcome, UndoStep};
use bae_model::UndoGroup;
use parking_lot::Mutex;

/// A script that waits to be run.
struct Asked {
    number: u64,
    plugin: String,
    script: PluginScript,
    answer: Sender<ScriptOutcome>,
}

static ASKED: Mutex<Vec<Asked>> = Mutex::new(Vec::new());

/// The thread that runs them ([`serve`]), and how it is woken.
static RUNS: OnceLock<(ThreadId, Box<dyn Fn() + Send + Sync>)> = OnceLock::new();

/// How long a script waits for that thread to come by: it may wait for something itself.
const TAKEN_WITHIN: Duration = Duration::from_secs(10);

/// This thread gives plug-ins idle time ([`super::idle`]), where their scripts run;
/// `wake` has it do so soon.
pub fn run_here(wake: impl Fn() + Send + Sync + 'static) {
    let _ = RUNS.set((std::thread::current().id(), Box::new(wake)));
}

/// Has that thread come by.
pub(crate) fn wake() {
    if let Some((_, wake)) = RUNS.get() {
        wake();
    }
}

/// Runs `script` for `plugin` and waits for what it gives.
pub(crate) fn run(plugin: &str, script: &PluginScript) -> ScriptOutcome {
    static NUMBER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let refused = |why: &str| (Err(why.to_owned()), 0);
    let Some((thread, wake)) = RUNS.get() else {
        return refused("BAE runs no scripts here");
    };
    if *thread == std::thread::current().id() {
        return refused("BAE waits for the plug-in and cannot run a script now");
    }
    let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (answer, answered) = channel();
    ASKED.lock().push(Asked {
        number,
        plugin: plugin.to_owned(),
        script: script.clone(),
        answer,
    });
    wake();
    let since = Instant::now();
    loop {
        match answered.recv_timeout(Duration::from_millis(200)) {
            Ok(outcome) => return outcome,
            Err(RecvTimeoutError::Disconnected) => return refused("the script was not finished"),
            Err(RecvTimeoutError::Timeout) if since.elapsed() > TAKEN_WITHIN => {
                // (One that runs may take its time.)
                let mut asked = ASKED.lock();
                if let Some(at) = asked.iter().position(|a| a.number == number) {
                    asked.remove(at);
                    return refused("BAE did not come to run the script");
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// Whether a plug-in waits for one of its scripts.
pub fn waiting() -> bool {
    !ASKED.lock().is_empty()
}

/// Runs the scripts that wait: `script` gets the plug-in's name and what it asked for.
pub(super) fn serve(script: &mut dyn FnMut(&str, &PluginScript) -> ScriptOutcome) {
    loop {
        // (Without the lock while one runs.)
        let Some(asked) = ({
            let mut all = ASKED.lock();
            (!all.is_empty()).then(|| all.remove(0))
        }) else {
            return;
        };
        let _ = asked.answer.send(script(&asked.plugin, &asked.script));
    }
}

/// The group of undo steps that `step` of `plugin` is: the same for all its scripts.
pub fn undo_group(plugin: &str, step: &UndoStep) -> UndoGroup {
    /// The steps last seen, one a plug-in.
    static LAST: Mutex<Vec<(String, UndoStep, UndoGroup)>> = Mutex::new(Vec::new());
    let mut last = LAST.lock();
    let known = last.iter().position(|(of, ..)| of == plugin);
    if let Some((_, _, group)) = known.map(|i| &last[i]).filter(|(_, was, _)| was == step) {
        return *group;
    }
    let group = UndoGroup::new();
    let new = (plugin.to_owned(), step.clone(), group);
    match known {
        Some(i) => last[i] = new,
        None => last.push(new),
    }
    group
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_runs_on_the_thread_that_serves() {
        let (woken, wakes) = channel();
        let woken = Mutex::new(woken);
        run_here(move || woken.lock().send(()).unwrap());
        // The one that runs them cannot wait for one.
        let script = |source: &str| PluginScript {
            source: source.to_owned(),
            step: None,
        };
        assert!(run("Here", &script("1")).0.is_err());

        let clicked = std::thread::spawn(move || run("Effect", &script("app.version")));
        wakes.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(waiting());
        serve(&mut |plugin, asked| (Ok(format!("{plugin} ran {}", asked.source)), 7));
        assert!(!waiting());
        let outcome = clicked.join().unwrap();
        assert_eq!(outcome, (Ok("Effect ran app.version".into()), 7));
        serve(&mut |_, _| unreachable!("it ran once"));
    }
    /// What a plug-in does between AEGP_StartUndoGroup and AEGP_EndUndoGroup is one step.
    #[test]
    fn the_scripts_of_a_step_are_one() {
        let step = |number| UndoStep {
            number,
            name: "Apply".into(),
        };
        let first = undo_group("One", &step(1));
        let other = undo_group("Two", &step(1));
        assert_eq!(undo_group("One", &step(1)), first);
        assert_ne!(first, other);
        assert_ne!(undo_group("One", &step(2)), first);
    }
}
