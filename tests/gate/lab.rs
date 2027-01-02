//! One Akasha of its own for each test, in this process.

use crate::desk::Browser;
use crate::hub::{self, Hub};
use crate::run::{ASKED, Run};
use crate::sweep;
use crate::wire;
use akasha::outside::Key;
use akasha::places::Places;
use akasha::serve;
use akasha_gate::testing::{Board, Described};
use akasha_gate::{Connector, Gate, KeySource, MasterKey, Settings, Web};
use serde_json::json;
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Below it is all the tests write. Each Akasha goes on until this process
/// ends, so none of it can be removed before.
static ALL: LazyLock<PathBuf> = LazyLock::new(|| {
    // The system limits the length of a socket's path.
    let all = tempfile::tempdir_in("/tmp").unwrap().keep();
    sweep::after_this(&all);
    // Nothing here may find what the person has: neither their agents, nor
    // their Cortex.
    let home = all.join("home");
    std::fs::create_dir(&home).unwrap();
    // SAFETY: every test waits here before it starts a thread, and none reads
    // the environment before.
    unsafe {
        std::env::set_var("HOME", home);
        std::env::set_var("PATH", "/usr/bin:/bin");
    }
    all
});

pub struct Lab {
    pub board: Board,
    pub places: Places,
    pub port: u16,
    seen: Cell<i64>,
}

/// What stands in for a service besides the board, each with one account.
pub enum Beside {
    /// GitHub, with the account `hub`.
    Hub(Hub),
    /// A service whose description comes with Gate, with an account called as it is.
    Described { service: &'static str, port: u16 },
}

impl Beside {
    fn connector(&self) -> Connector {
        match self {
            Self::Hub(hub) => hub.service().connector(),
            Self::Described { service, port } => Described::at(service, *port).connector(),
        }
    }

    async fn connect(&self, gate: &Gate) {
        let connected = match self {
            Self::Hub(hub) => hub.service().connect(gate, "hub", hub::TOKEN).await,
            Self::Described { service, port } => {
                let described = Described::at(service, *port);
                described.connect(gate, service, "a key").await
            }
        };
        connected.unwrap();
    }
}

/// Waits for something that has to come.
pub fn until<T>(what: &str, look: impl Fn() -> Option<T>) -> T {
    until_within(Duration::from_secs(30), what, look)
}

pub fn until_within<T>(patience: Duration, what: &str, look: impl Fn() -> Option<T>) -> T {
    let begun = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(begun.elapsed() < patience, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl Lab {
    /// Akasha with the account `studio` on the board.
    pub fn new() -> Self {
        Self::with("")
    }

    /// The same with these settings besides.
    pub fn with(settings: &str) -> Self {
        Self::beside(settings, &[])
    }

    /// The same with these services besides.
    pub fn beside(settings: &str, others: &[Beside]) -> Self {
        let dir = tempfile::tempdir_in(&*ALL).unwrap().keep();
        let places = Places::at(dir.join("data")).unwrap();
        std::fs::create_dir_all(places.component("gate")).unwrap();
        let port = {
            let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            free.local_addr().unwrap().port()
        };
        std::fs::create_dir_all(places.config().parent().unwrap()).unwrap();
        // A report would come at some time of the day, whenever the tests run.
        let config = format!(
            "models.secretary.kind = \"claude\"\nreports = {{ at = [], daily = [] }}\nweb.port = {port}\n{settings}"
        );
        std::fs::write(places.config(), config).unwrap();

        let (board, key) = (Board::new(), MasterKey::generate());
        let key = || MasterKey::parse(&key).unwrap();
        connect(&places, &board, others, key());
        {
            let (places, services) = (places.clone(), connectors(&board, others));
            let key = Key::Given(key());
            std::thread::spawn(move || serve::serve(&places, key, services).unwrap());
        }
        let lab = Self {
            board,
            places,
            port,
            seen: Cell::new(0),
        };
        until("Gate runs", || {
            std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
            let asked = wire::rpc(port, None, "tools/list", json!({}));
            (asked.status == 401).then_some(())
        });
        lab
    }

    pub fn desk(&self) -> Browser {
        Browser::of(&self.places, self.port)
    }

    /// Returns once a model is asked.
    pub fn asks_model(&self) {
        until("a model is asked", || {
            self.places.root().join(ASKED).exists().then_some(())
        });
    }

    /// The next run Akasha starts.
    pub fn run(&self) -> Run {
        let next = self.seen.get() + 1;
        let run = until("a run began", || Run::of(&self.places, next));
        self.seen.set(next);
        run
    }
}

fn connectors(board: &Board, others: &[Beside]) -> Vec<Connector> {
    let others = others.iter().map(Beside::connector);
    let described = akasha_gate::connectors().into_iter();
    let described = described.filter(Connector::takes_description);
    let made_up = [board.connector()].into_iter().chain(others);
    made_up.chain(described).collect()
}

/// Gate runs before Akasha does, so that there is an account from the start.
fn connect(places: &Places, board: &Board, others: &[Beside], key: MasterKey) {
    let settings = Settings {
        dir: places.component("gate"),
        key: KeySource::Given(key),
        connectors: connectors(board, others),
        hooks: Vec::new(),
        receivers: Vec::new(),
        web: Web {
            origin: "http://localhost:4173".into(),
            grant_page: "/ask".into(),
        },
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let gate = Gate::start(settings).await.unwrap();
        board.connect(&gate, "studio").await.unwrap();
        for other in others {
            other.connect(&gate).await;
        }
        gate.stop().await;
    });
}
