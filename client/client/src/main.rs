//! Client binary: main loop, input and wiring of the client crates.
//!
//!
//! Phase 5: the window opens on the login screen; selection, creation and
//! the entry queue are screens too (`flow`). The command line can fill the
//! login and skip the screens (scripts, tests).
//!
//! ```text
//! client [--server HOST:PORT] [--account NAME [--register] [--character NAME]] [--trust-cert FILE]
//! client --dev --server 127.0.0.1:7000 --name alice   # DevLogin, no screens
//! client --dev --server 127.0.0.1:7000                # screens over plain TCP
//! ```

mod asset_sync;
mod chat;
mod effects;
mod flow;
mod game;
mod graphics;
mod hotbar;
mod interface;
mod juice;
mod scene;
mod screenshot;
mod social;
mod sound;
mod text;
mod touch;
mod touch_input;
#[cfg(target_arch = "wasm32")]
mod web;

use base::{CharacterName, EntityId, Locale, Look, TilePos};
use client_net::TlsConfig;
use client_render::{Camera, ItemDesign, Render, RenderConfig};
use client_state::WorldState;
use client_ui::{CharacterCard, CreateModel, LoginModel, PasswordModel, Screen, SelectModel, UiAction};
use flow::{Flow, Stage};
use std::sync::Arc;
use std::time::Duration;
use tracing::info;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::Ime;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// A game frame later than this after the last is logged.
const SLOW_FRAME_MS: f64 = 120.0;

/// Time spent by one game frame (see `slow frame` in the log).
#[derive(Clone, Copy, Debug, Default)]
struct FrameCost {
    msgs: usize,
    receive_ms: f64,
    frame_ms: f64,
}

/// The password comes from here (scripts) or from the login screen, never
/// from an argument (visible in the process list).
const PASSWORD_ENV: &str = "GAME_PASSWORD";
/// Server shown when neither the command line nor `login.ron` name one.
const DEFAULT_SERVER: &str = "127.0.0.1:7000";

const USAGE: &str = "usage: client [--server HOST:PORT] [--account NAME] [--register] [--character NAME]
                 [--trust-cert FILE] [--change-password] [--locale CODE] [--content DIR] [--assets DIR]
                 [--theme ID] [--screenshot-after SECS] [--record SECS] [--open WINDOW,...]
       client --dev --server HOST:PORT [--name NAME] [--locale CODE] [--content DIR] [--assets DIR]
                 [--theme ID] [--screenshot-after SECS] [--record SECS]
With --account and GAME_PASSWORD set, the login screen is filled and sent.
--dev uses plain TCP (server in --dev); with --name it skips the screens (DevLogin).
--open opens windows on entering (social, mail, market, inventory, sheet; a tab
  after a dash: social-guild, social-relations, social-bounties, social-server, market-sell, mail-new).
F12 (or --screenshot-after) saves a PNG in the user folder's screenshots/.
--record SECS saves every frame for SECS seconds (from --screenshot-after, or
  the start) in screenshots/record-<time>/, named by milliseconds, for GIFs.
CODE: en, pt-BR, zh, it, id, de, ru, es, ja, ko";

/// Closest zoom in (the wheel).
pub(crate) const MAX_ZOOM: f32 = 3.0;
/// How fast the drawn zoom catches the wheel's (ms to cover ~63%): a
/// notch glides instead of jumping 10% in one frame.
pub(crate) const ZOOM_EASE_MS: f64 = 60.0;
/// Farthest zoom out on a small window.
const MIN_ZOOM: f32 = 0.6;
/// The zoom-out limit never asks for more than this.
const MIN_ZOOM_CAP: f32 = 1.5;
/// View radius before `Welcome` says the real one.
const DEFAULT_VIEW_RADIUS: i32 = 20;

#[derive(Default)]
struct Args {
    server: Option<String>,
    dev: bool,
    name: String,
    account: Option<String>,
    register: bool,
    character: Option<String>,
    trust_cert: Option<String>,
    change_password: bool,
    locale: Option<Locale>,
    /// The game's `content/` (its interface texts are in `content/text`).
    content: String,
    /// Folder with `themes/`, `fonts/` and `text/` (default `assets`).
    assets: String,
    /// Theme to try instead of the game's (`assets/theme.ron`, set in the
    /// editor): for a designer testing a theme, not a player option.
    theme: Option<String>,
    /// Take one screenshot this many seconds after start (for docs and bug
    /// reports), as F12 would.
    screenshot_after: Option<f64>,
    /// Save every frame for this many seconds, from `screenshot_after` (for
    /// animated pictures in the docs).
    record: Option<f64>,
    /// Windows to open on entering the game (for docs screenshots):
    /// `social`, `mail`, `market`, `inventory`...
    open: Vec<String>,
}

impl Args {
    /// The command line; in a browser, the page's query string
    /// (`?server=host:7001&locale=pt-BR` reads as `--server host:7001
    /// --locale pt-BR`).
    fn parse(words: impl IntoIterator<Item = String>) -> Result<Args, String> {
        let mut args = Args {
            content: "content".into(),
            assets: "assets".into(),
            theme: None,
            ..Args::default()
        };
        let mut it = words.into_iter();
        while let Some(flag) = it.next() {
            let mut value = || it.next().ok_or(format!("{flag} needs a value"));
            match flag.as_str() {
                "--server" => args.server = Some(value()?),
                "--dev" => args.dev = true,
                "--name" => args.name = value()?,
                "--account" => args.account = Some(value()?),
                "--register" => args.register = true,
                "--character" => args.character = Some(value()?),
                "--trust-cert" => args.trust_cert = Some(value()?),
                "--change-password" => args.change_password = true,
                "--content" => args.content = value()?,
                "--assets" => args.assets = value()?,
                "--theme" => args.theme = Some(value()?),
                "--open" => args.open.extend(value()?.split(',').map(str::to_owned)),
                "--screenshot-after" => {
                    let v = value()?;
                    args.screenshot_after = Some(
                        v.parse::<f64>()
                            .ok()
                            .filter(|s| s.is_finite() && *s >= 0.0)
                            .ok_or(format!("--screenshot-after needs seconds, got {v}\n{USAGE}"))?,
                    );
                }
                "--record" => {
                    let v = value()?;
                    args.record = Some(
                        v.parse::<f64>()
                            .ok()
                            .filter(|s| s.is_finite() && *s > 0.0)
                            .ok_or(format!("--record needs seconds, got {v}\n{USAGE}"))?,
                    );
                }
                "--locale" => {
                    let code = value()?;
                    args.locale = Some(
                        code.parse()
                            .map_err(|_| format!("unknown locale {code}\n{USAGE}"))?,
                    );
                }
                "--help" | "-h" => return Err(USAGE.into()),
                other => return Err(format!("unknown argument {other}\n{USAGE}")),
            }
        }
        Ok(args)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let started = Args::parse(std::env::args().skip(1)).and_then(start);
    if let Err(e) = started {
        tracing::error!("{e}");
        std::process::exit(1);
    }
}

/// In a browser: the game's files are fetched first, then the same start.
#[cfg(target_arch = "wasm32")]
fn main() {
    web::init_logging();
    wasm_bindgen_futures::spawn_local(async {
        if let Err(e) = web::load_game().await {
            return web::fail(&e);
        }
        if let Err(e) = Args::parse(web::query_args()).and_then(start) {
            web::fail(&e);
        }
    });
}

fn start(args: Args) -> Result<(), String> {
    // A release made with `pack` ships the art as `assets.pak`.
    #[cfg(not(target_arch = "wasm32"))]
    match client_files::mount_pak(std::path::Path::new(&args.assets))? {
        0 => {}
        n => tracing::info!(files = n, "art read from {}.pak", args.assets),
    }
    // The game's interface texts, read once; without them nothing is shown.
    client_ui::set_game(
        std::path::Path::new(&args.content),
        std::path::Path::new(&args.assets),
    )?;
    let config = interface::LoginConfig::load();
    let locale = args
        .locale
        .or_else(|| config.locale.as_deref().and_then(|c| c.parse().ok()))
        // Only a language of the login list (a required one).
        .filter(|l| client_ui::language_names().iter().any(|(n, _)| n == l))
        .unwrap_or(Locale::EN);
    let server = args
        .server
        .clone()
        .or_else(|| config.servers.first().cloned())
        .unwrap_or_else(|| DEFAULT_SERVER.into());
    let name_rule = |_| "invalid name (3-16 chars of [A-Za-z0-9_])".to_string();
    let tls = if args.dev {
        None
    } else {
        let extra = match &args.trust_cert {
            Some(path) => Some(std::fs::read(path).map_err(|e| {
                format!("--trust-cert {path}: {e}; the server writes it the first time it runs without --dev")
            })?),
            None => None,
        };
        Some(TlsConfig::new(extra.as_deref()).map_err(|e| e.to_string())?)
    };
    let auto = args
        .character
        .as_deref()
        .map(CharacterName::try_from)
        .transpose()
        .map_err(name_rule)?;
    let flow = Flow::new(server.clone(), tls, locale).with_options(auto, args.change_password);

    let event_loop = EventLoop::new().map_err(|e| format!("cannot open the event loop: {e}"))?;
    let mut assets = interface::Assets::new(args.assets.clone().into(), args.theme.clone(), locale);
    let mut ui = assets.ui()?;
    ui.screens.server = server;
    // A server given on the command line, or the only configured one, is
    // not asked on the login screen.
    ui.screens.server_fixed = args.server.is_some() || config.servers.len() == 1;
    ui.screens.account = args
        .account
        .clone()
        .or(config.account.clone())
        .unwrap_or_default();
    ui.screens.remember = config.account.is_some();
    let graphics = graphics::Graphics::new(args.assets.clone().into());
    let mut app = App::new(flow, text::Texts::new(locale), ui, assets, config);
    app.graphics = graphics;
    app.asset_sync = asset_sync::AssetSync::new(args.assets.clone().into());
    app.sound = sound::Sounds::open(std::path::Path::new(&args.assets));
    app.effects = effects::Effects::open(std::path::Path::new(&args.assets));
    app.shot_at_ms = args.screenshot_after.map(|s| s * 1000.0);
    app.recording = args.record.map(|secs| {
        let from = args.screenshot_after.unwrap_or(0.0) * 1000.0;
        screenshot::Recording::new(from, from + secs * 1000.0)
    });
    app.open_on_entering = args.open.clone();
    if args.dev && !args.name.is_empty() {
        let name = CharacterName::try_from(args.name.as_str()).map_err(name_rule)?;
        app.flow.dev(name);
    } else if let (Some(account), Ok(password)) = (&args.account, std::env::var(PASSWORD_ENV)) {
        let server = app.ui.screens.server.clone();
        let device = app.config.device(&server, account);
        app.flow
            .log_in(&app.ui.text, &server, account, &password, args.register, device);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        event_loop
            .run_app(&mut app)
            .map_err(|e| format!("event loop: {e}"))?;
        app.failure.map_or(Ok(()), Err)
    }
    // The page's loop runs after this returns; failures are shown on it.
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        event_loop.spawn_app(app);
        Ok(())
    }
}

struct App {
    flow: Flow,
    state: WorldState,
    window: Option<Arc<Window>>,
    render: Option<Render>,
    /// In a browser the renderer is built asynchronously: it lands here.
    #[cfg(target_arch = "wasm32")]
    render_slot: web::RenderSlot,
    items: Vec<ItemDesign>,
    /// What the player sees, for the shaded ground.
    fog: scene::Fog,
    /// Phase 10: lights of the frame (scene), reused.
    lights: Vec<client_render::PointLight>,
    /// Chimneys in view this frame (scene), reused.
    smokes: Vec<scene::Smoke>,
    started: Instant,
    /// When the last game frame began (ms since `started`), to log hitches.
    last_frame_ms: f64,
    /// Where the previous frame spent its time: logged with a slow frame,
    /// so a hitch says whether it came from the network messages or the
    /// drawing (alpha, seam crossing).
    last_cost: FrameCost,
    cursor: (f32, f32),
    /// Zoom as drawn; it eases toward `zoom_goal`, set by the wheel.
    zoom: f32,
    zoom_goal: f32,
    /// When the zoom last eased (ms since `started`).
    zoom_ms: f64,
    center: (f32, f32),
    destination: Option<TilePos>,
    failure: Option<String>,
    texts: text::Texts,
    /// New art and sound from the server.
    asset_sync: asset_sync::AssetSync,
    /// NPC clicked from afar: `Talk` once the player is close enough.
    talk_to: Option<EntityId>,
    /// A tailor clicked from afar: its wardrobe opens on arrival.
    wardrobe_at: Option<EntityId>,
    /// Phase 8: a node clicked from afar; gathered on arrival.
    gather_at: Option<EntityId>,
    /// Phase 11: a tile that switches (a brazier) clicked from
    /// afar; used on arrival.
    use_at: Option<TilePos>,
    /// Phase 7: an NPC right-clicked from afar; its shop opens on arrival.
    shop_at: Option<EntityId>,
    /// Monster or player selected with a click: techniques go to it.
    target: Option<EntityId>,
    /// Damage numbers rising over the beings (phase 5).
    floats: Vec<interface::Float>,
    /// Game feel: camera shake, hit flashes and gliding health bars.
    juice: juice::Juice,
    /// Bursts of particles for blows, deaths, heals and techniques.
    effects: effects::Effects,
    ui: client_ui::Ui,
    assets: interface::Assets,
    /// Sprites, icons and floor looks (phase 6b).
    graphics: graphics::Graphics,
    /// What plays for each event, and the player's volumes.
    sound: sound::Sounds,
    /// `--screenshot-after`: when to take it (ms since `started`), once.
    shot_at_ms: Option<f64>,
    /// `--record`: frames saved between two moments.
    recording: Option<screenshot::Recording>,
    /// `--open`: windows to open once in the game.
    open_on_entering: Vec<String>,
    config: interface::LoginConfig,
    keys: client_ui::KeyMap,
    log: interface::Log,
    /// Input gathered between frames for the interface.
    input: client_ui::Input,
    /// Text from the IME (`Commit`) and from plain key presses this frame;
    /// with an IME both may carry the same characters, the IME wins.
    ime_text: String,
    key_text: String,
    modifiers: winit::keyboard::ModifiersState,
    /// Movement keys held: up, down, left, right.
    held: [bool; 4],
    last_step: Instant,
    /// The movement keys are what is walking now (released: `Stop`).
    key_walking: bool,
    /// A text field had the keyboard in the last frame.
    typing: bool,
    pending_click: bool,
    /// Left button held, and where the press began (drag and drop).
    mouse_down: bool,
    press_at: Option<(f32, f32)>,
    /// Fingers turned into clicks, drags, zoom and the stick.
    gestures: touch::Gestures,
    /// Touch mode: the last input was a finger (until the mouse moves).
    touch_mode: bool,
    /// When a finger last moved (ms since `started`): the mouse events a
    /// browser makes up after a touch do not leave touch mode.
    touched_ms: f64,
    /// After this frame the pointer is nowhere (a finger lifted).
    park: bool,
    /// The floating stick while held.
    stick: Option<((f32, f32), (f32, f32))>,
    /// Interface size and the stick, kept on this device.
    prefs: touch_input::Prefs,
    /// The player's hotbar layout (saved per character on this computer).
    bar: hotbar::Hotbar,
    /// Last bag, shop or recipe action still waiting for its answer, and
    /// when it was sent.
    pending: Option<(client_ui::Pending, f64)>,
}

impl App {
    fn new(
        flow: Flow,
        texts: text::Texts,
        ui: client_ui::Ui,
        assets: interface::Assets,
        config: interface::LoginConfig,
    ) -> App {
        App {
            flow,
            state: WorldState::new(),
            window: None,
            render: None,
            #[cfg(target_arch = "wasm32")]
            render_slot: web::RenderSlot::default(),
            items: Vec::new(),
            fog: scene::Fog::default(),
            lights: Vec::new(),
            smokes: Vec::new(),
            started: Instant::now(),
            last_frame_ms: 0.0,
            last_cost: FrameCost::default(),
            cursor: (0.0, 0.0),
            zoom: 1.0,
            zoom_goal: 1.0,
            zoom_ms: 0.0,
            center: (0.0, 0.0),
            destination: None,
            failure: None,
            texts,
            asset_sync: asset_sync::AssetSync::none(),
            talk_to: None,
            wardrobe_at: None,
            gather_at: None,
            use_at: None,
            shop_at: None,
            floats: Vec::new(),
            juice: juice::Juice::new(),
            effects: effects::Effects::none(),
            target: None,
            ui,
            assets,
            graphics: graphics::Graphics::empty(),
            sound: sound::Sounds::silent(),
            shot_at_ms: None,
            recording: None,
            open_on_entering: Vec::new(),
            config,
            keys: interface::key_map(),
            log: interface::Log::default(),
            input: client_ui::Input::default(),
            ime_text: String::new(),
            key_text: String::new(),
            modifiers: Default::default(),
            held: [false; 4],
            last_step: Instant::now(),
            key_walking: false,
            typing: false,
            pending_click: false,
            mouse_down: false,
            press_at: None,
            gestures: touch::Gestures::default(),
            touch_mode: false,
            touched_ms: f64::NEG_INFINITY,
            park: false,
            stick: None,
            prefs: touch_input::Prefs::load(),
            bar: hotbar::Hotbar::default(),
            pending: None,
        }
    }

    fn send(&self, msg: &protocol::ClientMsg) {
        if let Some(c) = &self.flow.conn {
            c.send(msg);
        }
    }

    /// The farthest zoom out whose screen corners stay on terrain
    /// the server sends (view radius plus `CHUNK_MARGIN`), so the unloaded
    /// black never shows. Wider screens get a closer limit.
    fn min_zoom(&self) -> f32 {
        let (size, scale) = self
            .window
            .as_ref()
            .map_or(((1, 1).into(), 1.0), |w| (w.inner_size(), w.scale_factor()));
        let (tw, th) = self
            .render
            .as_ref()
            .map_or((64.0, 32.0), |r| (r.config().tile_w, r.config().tile_h));
        let (w, h) = (
            size.width as f32 / scale as f32,
            size.height as f32 / scale as f32,
        );
        let radius = match self.state.view_radius() {
            0 => DEFAULT_VIEW_RADIUS,
            r => i32::from(r),
        };
        // Two tiles of slack: the player is anywhere in its tile, and
        // standing sprites reach above theirs.
        let reach = (radius + protocol::CHUNK_MARGIN - 2).max(1) as f32;
        // A screen corner is (w / tw + h / th) / 2 tiles away at zoom 1.
        ((w / tw + h / th) / (2.0 * reach)).clamp(MIN_ZOOM, MIN_ZOOM_CAP)
    }

    fn camera(&self) -> Camera {
        let now_ms = self.started.elapsed().as_secs_f64() * 1000.0;
        let (dx, dy) = self.juice.shake_offset(now_ms);
        let (size, scale) = self
            .window
            .as_ref()
            .map_or(((1, 1).into(), 1.0), |w| (w.inner_size(), w.scale_factor()));
        Camera {
            center: (self.center.0 + dx, self.center.1 + dy),
            // Same look on high-DPI screens: zoom 1 means 64 logical pixels
            // per tile. A window made larger may push the limit closer.
            zoom: self.zoom.max(self.min_zoom()) * scale as f32,
            // Never 0: a minimized window reports no size.
            screen: (size.width.max(1) as f32, size.height.max(1) as f32),
        }
    }

    /// Nothing to draw (minimized or suspended): keep the connection
    /// served so messages do not pile up.
    fn pump_idle(&mut self) {
        let now_ms = self.started.elapsed().as_secs_f64() * 1000.0;
        self.flow.poll(&self.ui.text);
        self.receive(now_ms);
    }

    /// The window has pixels to draw on (not minimized).
    fn drawable(&self) -> bool {
        self.window
            .as_ref()
            .is_some_and(|w| w.inner_size().width > 0 && w.inner_size().height > 0)
    }

    /// Builds the renderer on the window, at start, after the device was
    /// lost or after a suspend. The GPU copies of the atlas and the sprite
    /// sheet start empty, so both are sent again.
    fn build_render(&mut self) -> Result<(), String> {
        let Some(window) = self.window.clone() else {
            return Ok(());
        };
        let size = window.inner_size();
        let building = Render::new(
            window,
            (size.width.max(1), size.height.max(1)),
            RenderConfig::default(),
        );
        #[cfg(not(target_arch = "wasm32"))]
        {
            let render = pollster::block_on(building).map_err(|e| e.to_string())?;
            self.render_built(render);
        }
        #[cfg(target_arch = "wasm32")]
        self.render_slot.build(building);
        Ok(())
    }

    fn render_built(&mut self, render: Render) {
        self.render = Some(render);
        self.ui.fonts.invalidate_atlas();
        self.graphics.request_upload();
    }

    /// Messages of the connection: the login answers go to `flow`, the
    /// rest to `WorldState`.
    /// Returns how many messages arrived.
    /// New art and sound: asks for the server's list once logged in, takes
    /// what arrived, asks for the next batch ([`asset_sync`]).
    fn sync_assets(&mut self) {
        let logged_in = self.flow.conn.is_some()
            && !matches!(
                self.flow.stage,
                Stage::Login | Stage::Connecting(_) | Stage::AwaitSession
            );
        if !logged_in {
            self.asset_sync.reset();
            return;
        }
        if let Some(m) = self.asset_sync.ask() {
            self.send(&m);
        }
        if let Some(manifest) = self.state.take_asset_manifest() {
            self.asset_sync.on_manifest(manifest);
        }
        for f in self.state.take_asset_files() {
            self.asset_sync.on_file(f);
        }
        if let Some(m) = self.asset_sync.request() {
            self.send(&m);
        }
    }

    fn receive(&mut self, now_ms: f64) -> usize {
        let was_in_game = self.flow.in_game();
        let was_in_dungeon = self.state.dungeon().is_some();
        let was_found = self.state.finder().is_some_and(|f| f.ready.is_some());
        let mut msgs = Vec::new();
        if let Some(c) = &self.flow.conn {
            while let Some(m) = c.receive() {
                msgs.push(m);
            }
        }
        let count = msgs.len();
        for m in msgs {
            let session = matches!(m, protocol::ServerMsg::Session { .. });
            if session {
                // A new session starts from a clean mirror (also after a reconnect).
                self.state = WorldState::new();
            }
            if let Some(m) = self.flow.on_msg(&self.ui.text, m) {
                self.state.apply(m, now_ms);
            }
            if session {
                self.on_session();
            }
        }
        // The dungeon window opens on entering a run and closes on leaving it.
        let in_dungeon = self.state.dungeon().is_some();
        if in_dungeon != was_in_dungeon {
            self.ui.hud.dungeon = in_dungeon;
        }
        // A group found by the finder opens it, to accept.
        if !was_found && self.state.finder().is_some_and(|f| f.ready.is_some()) {
            self.ui.hud.dungeon = true;
        }
        if self.flow.in_game() && !was_in_game {
            self.destination = None;
            self.ui.clear_focus();
            for w in std::mem::take(&mut self.open_on_entering) {
                use client_ui::MenuWindow as W;
                // A tab after a dash: `social-guild`, `market-sell`.
                let (w, tab) = w.split_once('-').unwrap_or((w.as_str(), ""));
                let c = &mut self.ui.hud.community;
                match tab {
                    "guild" => c.tab = 1,
                    "relations" => c.tab = 2,
                    "bounties" => c.tab = 3,
                    "server" => c.tab = 4,
                    "sell" => c.market_tab = 1,
                    "mine" => c.market_tab = 2,
                    "new" => c.compose = true,
                    _ => {}
                }
                let window = match w {
                    "social" => W::Social,
                    "mail" => W::Mail,
                    "market" => W::Market,
                    "inventory" => W::Inventory,
                    "sheet" => W::Sheet,
                    other => {
                        tracing::warn!(window = other, "--open: unknown window");
                        continue;
                    }
                };
                self.toggle_window(window);
            }
        }
        if self.flow.created {
            self.flow.created = false;
            self.ui.screens.selected = self.flow.characters.len().saturating_sub(1);
        }
        count
    }

    /// Logged in: keep the account name if asked to, never the password.
    fn on_session(&mut self) {
        if self.flow.account().is_none() {
            return; // --dev: nothing to keep.
        }
        let s = &self.ui.screens;
        let mut cfg = self.config.clone();
        cfg.account = s.remember.then(|| s.account.trim().to_owned());
        // The device token for this server and account.
        if std::mem::take(&mut self.flow.device_changed)
            && let (Some(device), Some(account)) = (&self.flow.device, self.flow.account())
        {
            cfg.set_device(&self.flow.server, account.as_str(), device);
        }
        cfg.locale = Some(self.flow.locale.code().to_owned());
        if !s.server.is_empty() && !cfg.servers.contains(&s.server) {
            cfg.servers.push(s.server.clone());
        }
        if cfg != self.config {
            cfg.save();
            self.config = cfg;
        }
    }

    /// The screen for the current stage (`None` in the game).
    fn screen(&mut self) -> Option<Screen> {
        let t = &self.ui.text;
        let error = self.flow.error.clone();
        Some(match &self.flow.stage {
            Stage::Game => return None,
            Stage::Login => Screen::Login(LoginModel {
                servers: self.config.servers.clone(),
                locale: self.flow.locale,
                error,
                busy: false,
            }),
            Stage::Connecting(_) | Stage::AwaitSession => Screen::Login(LoginModel {
                servers: self.config.servers.clone(),
                locale: self.flow.locale,
                error: None,
                busy: true,
            }),
            Stage::Reconnecting { .. } => Screen::Wait {
                title: t.t("ui.game.title"),
                // An announced restart waits longer and says so.
                text: t.t(if self.flow.waiting_restart() {
                    "ui.maintenance.waiting"
                } else {
                    "ui.login.reconnecting"
                }),
            },
            Stage::Select | Stage::Entering | Stage::Deleting => Screen::Select(SelectModel {
                characters: self
                    .flow
                    .characters
                    .iter()
                    .map(|c| CharacterCard {
                        name: c.name.to_string(),
                        level: c.level,
                        figure: interface::figure_of(&self.state, &self.graphics, c.look),
                    })
                    .collect(),
                max: flow::MAX_CHARACTERS,
                error,
                busy: matches!(self.flow.stage, Stage::Entering | Stage::Deleting),
            }),
            Stage::Create | Stage::Creating => Screen::Create(CreateModel {
                lists: interface::look_lists(&self.state, &self.texts),
                preview: interface::figure_of(&self.state, &self.graphics, self.ui.screens.look)
                    .map(Box::new),
                gifts: self
                    .state
                    .gifts()
                    .iter()
                    .map(|g| client_ui::GiftRow {
                        name: self.texts.show(&base::TextRef::new(g.name)),
                        description: self.texts.show(&base::TextRef::new(g.description)),
                        icon: self.graphics.icon_uv(
                            (!g.icon.is_empty()).then_some(g.icon.as_str()),
                            if g.technique {
                                "generic_technique"
                            } else {
                                "generic_item"
                            },
                        ),
                    })
                    .collect(),
                error,
                busy: self.flow.stage == Stage::Creating,
            }),
            Stage::Queue {
                position,
                estimate_secs,
            } => Screen::Queue {
                position: *position,
                estimate_secs: *estimate_secs,
            },
            Stage::Password { required } | Stage::ChangingPassword { required } => {
                Screen::Password(PasswordModel {
                    required: *required,
                    error,
                    busy: matches!(self.flow.stage, Stage::ChangingPassword { .. }),
                })
            }
        })
    }

    fn screen_action(&mut self, a: UiAction) {
        let t = &self.ui.text;
        match a {
            UiAction::Login {
                server,
                account,
                password,
                ..
            } => {
                let device = self.config.device(&server, &account);
                self.flow.log_in(t, &server, &account, &password, false, device)
            }
            UiAction::Register {
                server,
                account,
                password,
                ..
            } => self.flow.log_in(t, &server, &account, &password, true, None),
            UiAction::SetLocale(locale) => {
                if locale == self.flow.locale {
                    return;
                }
                self.flow.locale = locale;
                self.assets.set_locale(locale, &mut self.ui);
                self.texts = text::Texts::new(locale);
                if let Some(w) = &self.window {
                    w.set_title(&self.ui.text.t("ui.game.title"));
                }
            }
            UiAction::Enter(i) => self.flow.enter(i),
            UiAction::DeleteCharacter { index, name } => {
                self.flow.delete(t, index, &name);
                self.ui.screens.selected = 0;
            }
            UiAction::OpenCreate => {
                self.ui.screens.look = Look::default();
                self.ui.screens.gift = 0;
                self.flow.open(Stage::Create);
            }
            UiAction::Create { name, look, gift } => self.flow.create(t, &name, look, gift),
            UiAction::BackToSelect => self.flow.open(Stage::Select),
            UiAction::OpenChangePassword => self.flow.open(Stage::Password { required: false }),
            UiAction::ChangePassword { new } => self.flow.change_password(t, &new),
            UiAction::CancelQueue => self.flow.cancel_queue(),
            UiAction::Quit => {}
            _ => {}
        }
    }

    /// Input of this frame for the interface.
    fn take_input(&mut self, cam: &Camera, now_ms: f64) -> client_ui::Input {
        let mut input = std::mem::take(&mut self.input);
        input.screen = cam.screen;
        input.scale = self.window.as_ref().map_or(1.0, |w| w.scale_factor() as f32)
            * f32::from(self.prefs.scale_pct)
            / 100.0;
        input.mouse = self.cursor;
        input.touch = self.touch_mode;
        input.stick = self.stick.filter(|_| self.touch_mode);
        // A lifted finger leaves no hover behind it.
        if std::mem::take(&mut self.park) {
            self.cursor = touch::NOWHERE;
        }
        input.now_ms = now_ms as u64;
        #[cfg(target_arch = "wasm32")]
        for c in web::take_typed().chars() {
            match c {
                '\u{8}' => input.backspace += 1,
                '\n' => input.enter = true,
                c => self.key_text.push(c),
            }
        }
        input.typed = if self.ime_text.is_empty() {
            std::mem::take(&mut self.key_text)
        } else {
            self.key_text.clear();
            std::mem::take(&mut self.ime_text)
        };
        input.clicked = self.pending_click;
        input.mouse_down = self.mouse_down;
        input.press_at = self.press_at;
        input.shift = self.modifiers.shift_key();
        input
    }

    /// After the interface drew: the IME follows the focused field.
    fn after_ui(&mut self, input: &client_ui::Input, out: &client_ui::FrameOut) {
        self.input.preedit = input.preedit.clone();
        if let Some(w) = self.window.as_ref() {
            if self.typing != out.typing {
                w.set_ime_allowed(out.typing);
            }
            if let Some(r) = out.ime_area {
                w.set_ime_cursor_area(
                    PhysicalPosition::new(r.x as f64, r.y as f64),
                    PhysicalSize::new(r.w.max(1.0) as f64, r.h as f64),
                );
            }
        }
        // In a browser on a phone, the page's hidden field brings up the
        // keyboard while a field of the game has the keys.
        #[cfg(target_arch = "wasm32")]
        if self.typing != out.typing && self.touch_mode {
            web::keyboard(out.typing);
        }
        // A field takes the keys: their releases will not come here, so a
        // movement key held now would stay pressed after typing.
        if out.typing && !self.typing {
            self.held = [false; 4];
        }
        self.typing = out.typing;
    }

    fn draw(&mut self, cam: &Camera, world: bool) {
        let ui: Vec<client_render::UiVertex> = self
            .ui
            .vertices()
            .iter()
            .map(|v| client_render::UiVertex {
                pos: v.pos,
                uv: v.uv,
                color: v.color,
            })
            .collect();
        let atlas = self.ui.take_atlas().map(|(size, pixels)| (size, pixels.to_vec()));
        if !world {
            self.items.clear();
        }
        if let Some(render) = self.render.as_mut() {
            render.draw(
                cam,
                &mut self.items,
                &[],
                &ui,
                atlas
                    .as_ref()
                    .map(|(size, pixels)| client_render::Atlas { size: *size, pixels }),
                self.graphics.take_upload(),
            );
            if let Some(shot) = render.take_screenshot() {
                let now_ms = self.started.elapsed().as_secs_f64() * 1000.0;
                let saved = match self.recording.as_mut() {
                    Some(rec) => rec.save(&shot, now_ms),
                    _ => screenshot::save(&shot),
                };
                match saved {
                    Ok(path) => info!(path = %path.display(), "screenshot saved"),
                    Err(e) => tracing::warn!("screenshot not saved: {e}"),
                }
            }
        }
    }

    /// Asks the renderer for a copy of the next frame (F12).
    pub(crate) fn screenshot(&mut self) {
        if let Some(render) = self.render.as_mut()
            && !render.request_screenshot()
        {
            tracing::warn!("screenshot: this window's surface cannot be copied");
        }
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        match self.render_slot.take() {
            Some(Ok(render)) => {
                if let Some(w) = &self.window {
                    let size = w.inner_size();
                    let mut render = render;
                    render.resize((size.width, size.height));
                    self.render_built(render);
                } else {
                    self.render_built(render);
                }
            }
            Some(Err(e)) => {
                web::fail(&e);
                self.failure = Some(e);
                return event_loop.exit();
            }
            None => {}
        }
        if self.render.as_ref().is_some_and(Render::is_lost) {
            tracing::warn!("rebuilding the renderer after a device loss");
            if let Err(e) = self.build_render() {
                self.failure = Some(e);
                return event_loop.exit();
            }
        }
        if self.render.is_none() || !self.drawable() {
            return self.pump_idle();
        }
        let now_ms = self.started.elapsed().as_secs_f64() * 1000.0;
        if self.shot_at_ms.is_some_and(|at| now_ms >= at) {
            self.shot_at_ms = None;
            self.screenshot();
        }
        if let Some(rec) = &self.recording {
            if rec.active(now_ms) {
                self.screenshot();
            } else if rec.done(now_ms) {
                info!("recording finished");
                self.recording = None;
            }
        }
        self.flow.poll(&self.ui.text);
        let received = self.receive(now_ms);
        self.sync_assets();
        let receive_ms = self.started.elapsed().as_secs_f64() * 1000.0 - now_ms;
        self.assets.reload_if_changed(&mut self.ui);
        self.graphics.reload_if_changed();
        if self.flow.in_game() {
            // A frame far later than the last one is a hitch the player
            // felt: logged with what the client held and where the previous
            // frame and this one spent their time (alpha, seam crossing).
            let last = std::mem::replace(&mut self.last_frame_ms, now_ms);
            let gap = now_ms - last;
            if last > 0.0 && gap > SLOW_FRAME_MS && gap < 10_000.0 {
                let p = self.last_cost;
                tracing::warn!(
                    ms = gap as u64,
                    chunks = self.state.chunk_count(),
                    entities = self.state.entities().count(),
                    prev_msgs = p.msgs,
                    prev_receive_ms = p.receive_ms as u64,
                    prev_frame_ms = p.frame_ms as u64,
                    msgs = received,
                    receive_ms = receive_ms as u64,
                    "slow frame"
                );
            }
            let frame_start = self.started.elapsed().as_secs_f64() * 1000.0;
            self.game_frame(event_loop, now_ms);
            self.last_cost = FrameCost {
                msgs: received,
                receive_ms,
                frame_ms: self.started.elapsed().as_secs_f64() * 1000.0 - frame_start,
            };
            return;
        }
        // Screens before the game, with their music (P05). The text pack
        // names the look options.
        self.sound.poll();
        self.sound.screen_music("login");
        if matches!(self.flow.stage, Stage::Select | Stage::Create)
            && let text::Need::Request(locale) = self.texts.need_before_game()
        {
            self.send(&protocol::ClientMsg::RequestTextPack { locale });
        }
        if let Some(pack) = self.state.take_text_pack() {
            let hash = pack.content_hash;
            self.texts.received(pack, hash);
        }
        let Some(screen) = self.screen() else { return };
        let cam = self.camera();
        let input = self.take_input(&cam, now_ms);
        self.pending_click = false;
        self.ui.screens.backdrop = self.graphics.backdrop();
        let out = self.ui.screen(&input, &screen);
        self.after_ui(&input, &out);
        self.draw(&cam, false);
        for a in out.actions {
            self.screen_action(a);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            // Back from a suspend: only the surface needs to return.
            if self.render.is_none()
                && let Err(e) = self.build_render()
            {
                self.failure = Some(e);
                event_loop.exit();
            }
            return;
        }
        let attrs = Window::default_attributes().with_title(self.ui.text.t("ui.game.title"));
        #[cfg(not(target_arch = "wasm32"))]
        let attrs = attrs.with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        // The game's icon on the window (X11 and Windows; Wayland takes it
        // from the desktop file).
        #[cfg(not(target_arch = "wasm32"))]
        let attrs = attrs.with_window_icon(
            self.graphics
                .game_icon()
                .and_then(|(w, h, px)| winit::window::Icon::from_rgba(px, w, h).ok()),
        );
        #[cfg(target_arch = "wasm32")]
        if let Some(png) = self.graphics.game_icon_png() {
            web::set_favicon(&png);
        }
        // The page's canvas, sized by the page.
        #[cfg(target_arch = "wasm32")]
        let attrs = {
            use winit::platform::web::WindowAttributesExtWebSys;
            attrs.with_canvas(web::canvas()).with_prevent_default(true)
        };
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.failure = Some(format!("cannot open the window: {e}"));
                return event_loop.exit();
            }
        };
        self.window = Some(window);
        if let Err(e) = self.build_render() {
            self.failure = Some(e);
            return event_loop.exit();
        }
        info!("window open");
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        // The platform takes the surface away (mobile, some Wayland setups).
        self.render = None;
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(r) = self.render.as_mut() {
                    r.resize((size.width, size.height));
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                if self.now_ms() - self.touched_ms > touch::MOUSE_AFTER_TOUCH_MS {
                    self.touch_mode = false;
                }
            }
            WindowEvent::Touch(t) => self.touch(event_loop, t),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => match button {
                // Decided in the next frame: the interface may take it.
                MouseButton::Left => {
                    self.pending_click = true;
                    self.mouse_down = true;
                    self.press_at = Some(self.cursor);
                }
                MouseButton::Right => self.input.right_clicked = true,
                _ => {}
            },
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.mouse_down = false;
                self.input.released = true;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let up = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                // A touchpad gives pixels: about 40 to a line. The frame
                // decides: a window under the mouse scrolls, the world zooms.
                let lines = match delta {
                    MouseScrollDelta::LineDelta(..) => up,
                    MouseScrollDelta::PixelDelta(_) => up / 40.0,
                };
                if self.flow.in_game() {
                    self.input.wheel += lines;
                }
            }
            // Alt+Tab with a key down: its release goes to another window.
            WindowEvent::Focused(false) => {
                self.held = [false; 4];
                self.modifiers = Default::default();
            }
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::Ime(ime) => match ime {
                Ime::Commit(text) => {
                    self.ime_text.push_str(&text);
                    self.input.preedit.clear();
                }
                Ime::Preedit(text, _) => self.input.preedit = text,
                Ime::Disabled => self.input.preedit.clear(),
                Ime::Enabled => {}
            },
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                if self.typing {
                    if pressed {
                        match code {
                            KeyCode::Enter | KeyCode::NumpadEnter => self.input.enter = true,
                            KeyCode::Escape => {
                                self.input.escape = true;
                                self.ui.hud.close_top();
                                self.ui.clear_focus();
                            }
                            KeyCode::Backspace => self.input.backspace += 1,
                            KeyCode::Tab => self.input.tab = true,
                            _ => {
                                // While composing, keys belong to the IME.
                                if self.input.preedit.is_empty()
                                    && let Some(t) = &event.text
                                {
                                    self.key_text.push_str(t);
                                }
                            }
                        }
                    }
                    return;
                }
                if !self.flow.in_game() {
                    if pressed && matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) {
                        self.input.enter = true;
                    }
                    return;
                }
                if event.repeat {
                    return;
                }
                let chord = client_ui::Chord {
                    ctrl: self.modifiers.control_key(),
                    alt: self.modifiers.alt_key(),
                    shift: self.modifiers.shift_key(),
                    key: format!("{code:?}"),
                };
                let mut actions = self.keys.actions(&chord).to_vec();
                if !pressed {
                    // Releasing a movement key counts whatever the modifiers.
                    let plain = client_ui::Chord {
                        key: chord.key.clone(),
                        ..Default::default()
                    };
                    actions.extend_from_slice(self.keys.actions(&plain));
                }
                for a in actions {
                    self.action(event_loop, a, pressed);
                }
            }
            WindowEvent::RedrawRequested => self.frame(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let held = self.gestures.tick(self.now_ms());
        self.apply_touch(event_loop, held);
        // Redraw continuously; presentation waits for vsync.
        if self.drawable() && (self.render.is_some() || cfg!(target_arch = "wasm32")) {
            event_loop.set_control_flow(ControlFlow::Wait);
            if let Some(w) = self.window.as_ref() {
                w.request_redraw();
            }
        } else {
            // Minimized or suspended: no drawing, a slow tick serves the
            // connection; a resize or resume event wakes the loop at once.
            self.pump_idle();
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(100),
            ));
        }
    }
}
