//! Runs a window's state on nsh's engine, with no view and a clock that
//! only moves when a test moves it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

use nsh_core::prelude::*;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;

use crate::entity::{App, Context, Entity, act};
use crate::state;
use crate::state::app::{SearchApp, TabsOpening};
use crate::state::windows::{Host, Opening};

type Job = Box<dyn FnOnce(&Entity<SearchApp>, &mut App) + Send>;

/// How long background work may take.
const PATIENCE: Duration = Duration::from_secs(20);

/// What each stage takes up as it starts, by its folder: props only hold what
/// scripts can.
static JOBS: Mutex<BTreeMap<String, async_channel::Receiver<Job>>> = Mutex::new(BTreeMap::new());

#[derive(Clone, PartialEq, Props)]
struct StageProps {
    config: Prop<String>,
}

#[component]
fn Stage(props: StageProps) -> impl IntoElement {
    let config = props.config.get_untracked();
    let jobs = JOBS.lock().unwrap().remove(&config).unwrap();
    let config = PathBuf::from(config);
    spawn(async move {
        let app = act(|cx| {
            let host = Host {
                search: |_, _| None,
                devtools: |_| None,
            };
            state::init(config, host, cx);
            cx.new(|cx| SearchApp::new(0, Opening::empty(), TabsOpening::default(), cx))
        });
        while let Ok(job) = jobs.recv().await {
            act(|cx| job(&app, cx));
        }
    });
    view()
}

pub struct Bench {
    engine: Headless,
    jobs: async_channel::Sender<Job>,
    _config: tempfile::TempDir,
}

impl Bench {
    pub fn start() -> Self {
        let config = tempfile::tempdir().unwrap();
        let (jobs, received) = async_channel::unbounded::<Job>();
        let folder = config.path().to_string_lossy().into_owned();
        JOBS.lock().unwrap().insert(folder.clone(), received);
        let engine = Headless::start(EngineConfig {
            clock: Clock::manual(SystemTime::now()),
            ..EngineConfig::new(Root::new::<Stage>(move || StageProps {
                config: folder.clone().into(),
            }))
        })
        .unwrap();
        Self {
            engine,
            jobs,
            _config: config,
        }
    }

    /// `f` on the window's state, and what it set off at once.
    pub fn act<R: Send + 'static>(
        &mut self,
        f: impl FnOnce(&mut SearchApp, &mut Context<SearchApp>) -> R + Send + 'static,
    ) -> R {
        let (sender, reply) = mpsc::channel();
        self.jobs
            .send_blocking(Box::new(move |app, cx| {
                sender.send(app.update(cx, f)).unwrap();
            }))
            .unwrap();
        let deadline = Instant::now() + PATIENCE;
        loop {
            self.engine.settle();
            match reply.recv_timeout(Duration::from_millis(5)) {
                Ok(value) => return value,
                Err(_) if Instant::now() < deadline => {}
                Err(error) => panic!("the app never answered: {error}"),
            }
        }
    }

    pub fn read<R: Send + 'static>(
        &mut self,
        f: impl FnOnce(&SearchApp) -> R + Send + 'static,
    ) -> R {
        self.act(|app, _| f(app))
    }

    /// Let background work, and the short waits around it, make `done` true.
    pub fn until(&mut self, what: &str, done: fn(&SearchApp) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !self.read(done) {
            assert!(Instant::now() < deadline, "{what} never happened");
            std::thread::sleep(Duration::from_millis(5));
            self.pass(Duration::from_millis(20));
        }
    }

    pub fn pass(&mut self, time: Duration) {
        self.engine.run_for(time).unwrap();
        self.engine.settle();
    }

    /// Make the window search `folder`.
    pub fn add_folder(&mut self, folder: &Path) {
        let folder = folder.to_path_buf();
        self.act(|app, cx| {
            let ids = app
                .hub
                .update(cx, |hub, _| hub.register(&[folder], false))
                .unwrap();
            app.set_members(ids, cx);
        });
    }
}
