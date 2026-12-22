//! Central application state shared by all the UI panels, plus the glue that
//! bridges egui's synchronous `update()` loop with the async `discord_core`
//! client (REST calls and Gateway events arrive on background tokio tasks and
//! get funneled back in through channels).

use discord_core::{Channel, GatewayEvent, Guild, Message, RestClient, User};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::sync::{Mutex, Semaphore};
use tokio::task::JoinHandle;

/// Download state of one CDN image (avatar, guild icon, attachment preview).
pub enum ImgState {
    Loading,
    Ready(Arc<[u8]>),
    Failed,
}

/// Stable `bytes://` URI for egui's image loaders. The `.png` suffix only
/// satisfies the loader's extension check; the real format is detected from
/// the bytes themselves.
pub fn image_uri(url: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    format!("bytes://img/{:016x}.png", h.finish())
}

/// Which of the two phone screens is open once logged in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MainView {
    /// Servers + channel list.
    Servers,
    /// A single channel's messages.
    Chat,
}

/// What the UI is currently showing.
pub enum Screen {
    Login,
    MfaCode { ticket: String },
    Main,
}

/// Messages a background task sends back to the UI thread.
pub enum AppEvent {
    LoginOk {
        token: String,
    },
    LoginNeedsMfa {
        ticket: String,
    },
    LoginFailed(String),
    MeLoaded(User),
    /// The saved token was rejected by Discord (expired / revoked).
    SessionInvalid,
    ImageLoaded {
        url: String,
        bytes: Option<Vec<u8>>,
    },
    GuildsLoaded(Vec<Guild>),
    ChannelsLoaded {
        guild_id: String,
        channels: Vec<Channel>,
    },
    MessagesLoaded {
        channel_id: String,
        messages: Vec<Message>,
    },
    Gateway(GatewayEvent),
    SendFailed(String),
}

pub struct DiscordApp {
    pub screen: Screen,
    pub view: MainView,

    // Login form state.
    pub login_input: String,
    pub password_input: String,
    pub mfa_input: String,
    pub login_error: Option<String>,

    // Logged-in state.
    pub me: Option<User>,
    pub guilds: Vec<Guild>,
    pub channels_by_guild: HashMap<String, Vec<Channel>>,
    pub selected_guild: Option<String>,
    pub selected_channel: Option<String>,
    pub messages_by_channel: HashMap<String, Vec<Message>>,
    pub compose_input: String,

    // Plumbing.
    pub(crate) rt: Arc<Runtime>,
    pub(crate) rest: Arc<Mutex<RestClient>>,
    pub(crate) event_tx: mpsc::UnboundedSender<AppEvent>,
    pub(crate) event_rx: mpsc::UnboundedReceiver<AppEvent>,
    pub(crate) gateway_started: bool,
    pub(crate) gateway_task: Option<JoinHandle<()>>,
    pub images: HashMap<String, ImgState>,
    image_slots: Arc<Semaphore>,
    /// Private app storage dir where the login token is kept between runs.
    pub(crate) data_dir: Option<PathBuf>,
}

impl DiscordApp {
    pub fn new(cc: &eframe::CreationContext<'_>, data_dir: Option<PathBuf>) -> Self {
        let rt = Arc::new(Runtime::new().expect("failed to start async runtime"));
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        egui_extras::install_image_loaders(&cc.egui_ctx);
        crate::ui::theme::apply(&cc.egui_ctx);
        let mut app = Self {
            screen: Screen::Login,
            view: MainView::Servers,
            login_input: String::new(),
            password_input: String::new(),
            mfa_input: String::new(),
            login_error: None,
            me: None,
            guilds: Vec::new(),
            channels_by_guild: HashMap::new(),
            selected_guild: None,
            selected_channel: None,
            messages_by_channel: HashMap::new(),
            compose_input: String::new(),
            rt,
            rest: Arc::new(Mutex::new(RestClient::new())),
            event_tx,
            event_rx,
            gateway_started: false,
            gateway_task: None,
            images: HashMap::new(),
            image_slots: Arc::new(Semaphore::new(6)),
            data_dir,
        };
        app.restore_session();
        app
    }

    /// Returns the image bytes if already downloaded; otherwise starts the
    /// download (once) and returns `None` until it finishes.
    pub fn image(&mut self, url: &str) -> Option<Arc<[u8]>> {
        match self.images.get(url) {
            Some(ImgState::Ready(b)) => return Some(b.clone()),
            Some(_) => return None,
            None => {}
        }
        self.images.insert(url.to_string(), ImgState::Loading);
        let tx = self.event_tx.clone();
        let slots = self.image_slots.clone();
        let url = url.to_string();
        self.rt.spawn(async move {
            let _permit = slots.acquire().await;
            let bytes = discord_core::rest::fetch_image(&url).await.ok();
            let _ = tx.send(AppEvent::ImageLoaded { url, bytes });
        });
        None
    }

    pub fn image_failed(&self, url: &str) -> bool {
        matches!(self.images.get(url), Some(ImgState::Failed))
    }

    /// Forget the saved token, stop the Gateway and return to the login screen.
    pub fn logout(&mut self) {
        self.forget_token();
        if let Some(task) = self.gateway_task.take() {
            task.abort();
        }
        self.gateway_started = false;
        self.rest = Arc::new(Mutex::new(RestClient::new()));
        self.me = None;
        self.guilds.clear();
        self.channels_by_guild.clear();
        self.selected_guild = None;
        self.selected_channel = None;
        self.messages_by_channel.clear();
        self.images.clear();
        self.compose_input.clear();
        self.password_input.clear();
        self.mfa_input.clear();
        self.login_error = None;
        self.screen = Screen::Login;
        self.view = MainView::Servers;
    }

    fn token_path(&self) -> Option<PathBuf> {
        self.data_dir.as_ref().map(|d| d.join("token"))
    }

    fn save_token(&self, token: &str) {
        if let Some(path) = self.token_path() {
            let _ = std::fs::write(path, token);
        }
    }

    fn forget_token(&self) {
        if let Some(path) = self.token_path() {
            let _ = std::fs::remove_file(path);
        }
    }

    /// If a token was saved by a previous run, skip the login screen and
    /// validate it by loading the profile (a 401 sends us back to login).
    fn restore_session(&mut self) {
        let Some(path) = self.token_path() else {
            return;
        };
        let Ok(token) = std::fs::read_to_string(path) else {
            return;
        };
        let token = token.trim().to_string();
        if token.is_empty() {
            return;
        }
        self.rest = Arc::new(Mutex::new(RestClient::with_token(token.clone())));
        self.screen = Screen::Main;
        self.load_me();
        self.load_guilds();
        self.start_gateway(token);
    }

    /// Drains whatever background-task results have arrived since the last
    /// frame and applies them to the state. Called once per `update()`.
    pub fn drain_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            self.apply_event(event);
        }
    }

    fn apply_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::LoginOk { token } => {
                self.save_token(&token);
                self.login_error = None;
                self.screen = Screen::Main;
                self.load_me();
                self.load_guilds();
                self.start_gateway(token);
            }
            AppEvent::LoginNeedsMfa { ticket } => {
                self.screen = Screen::MfaCode { ticket };
            }
            AppEvent::LoginFailed(msg) => {
                self.login_error = Some(msg);
            }
            AppEvent::ImageLoaded { url, bytes } => {
                let state = match bytes {
                    Some(b) => ImgState::Ready(Arc::from(b)),
                    None => ImgState::Failed,
                };
                self.images.insert(url, state);
            }
            AppEvent::SessionInvalid => {
                self.forget_token();
                self.rest = Arc::new(Mutex::new(RestClient::new()));
                self.screen = Screen::Login;
                self.login_error = Some("Sesja wygasła, zaloguj się ponownie".into());
            }
            AppEvent::MeLoaded(user) => {
                self.me = Some(user);
            }
            AppEvent::GuildsLoaded(guilds) => {
                self.guilds = guilds;
            }
            AppEvent::ChannelsLoaded { guild_id, channels } => {
                self.channels_by_guild.insert(guild_id, channels);
            }
            AppEvent::MessagesLoaded {
                channel_id,
                messages,
            } => {
                self.messages_by_channel.insert(channel_id, messages);
            }
            AppEvent::Gateway(GatewayEvent::MessageCreate(m)) => {
                self.messages_by_channel
                    .entry(m.channel_id.clone())
                    .or_default()
                    .push(m);
            }
            AppEvent::Gateway(GatewayEvent::GuildCreate(g)) => {
                if !self.guilds.iter().any(|existing| existing.id == g.id) {
                    self.guilds.push(g);
                }
            }
            AppEvent::Gateway(_other) => {
                // READY / Unknown / Disconnected: nothing the MVP UI needs to
                // react to directly today.
            }
            AppEvent::SendFailed(msg) => {
                self.login_error = Some(msg); // reused as a generic status line
            }
        }
    }

    pub fn submit_login(&mut self) {
        self.login_error = None;
        let login = self.login_input.clone();
        let password = self.password_input.clone();
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let mut client = rest.lock().await;
            match client.login(&login, &password).await {
                Ok(token) => {
                    let _ = tx.send(AppEvent::LoginOk { token });
                }
                Err(discord_core::Error::MfaRequired { ticket }) => {
                    let _ = tx.send(AppEvent::LoginNeedsMfa { ticket });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::LoginFailed(e.to_string()));
                }
            }
        });
    }

    pub fn submit_mfa(&mut self, ticket: String) {
        self.login_error = None;
        let code = self.mfa_input.clone();
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let mut client = rest.lock().await;
            match client.submit_mfa(&ticket, &code).await {
                Ok(token) => {
                    let _ = tx.send(AppEvent::LoginOk { token });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::LoginFailed(e.to_string()));
                }
            }
        });
    }

    fn load_me(&self) {
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            match client.get_me().await {
                Ok(user) => {
                    let _ = tx.send(AppEvent::MeLoaded(user));
                }
                Err(discord_core::Error::InvalidCredentials) => {
                    let _ = tx.send(AppEvent::SessionInvalid);
                }
                Err(_) => {}
            }
        });
    }

    fn load_guilds(&self) {
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            if let Ok(guilds) = client.get_guilds().await {
                let _ = tx.send(AppEvent::GuildsLoaded(guilds));
            }
        });
    }

    pub fn select_guild(&mut self, guild_id: String) {
        self.selected_guild = Some(guild_id.clone());
        if self.channels_by_guild.contains_key(&guild_id) {
            return;
        }
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            if let Ok(channels) = client.get_channels(&guild_id).await {
                let _ = tx.send(AppEvent::ChannelsLoaded { guild_id, channels });
            }
        });
    }

    pub fn select_channel(&mut self, channel_id: String) {
        self.selected_channel = Some(channel_id.clone());
        self.view = MainView::Chat;
        if self.messages_by_channel.contains_key(&channel_id) {
            return;
        }
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            if let Ok(mut messages) = client.get_messages(&channel_id, 50).await {
                messages.reverse(); // Discord returns newest-first; show oldest-first
                let _ = tx.send(AppEvent::MessagesLoaded {
                    channel_id,
                    messages,
                });
            }
        });
    }

    pub fn send_current_message(&mut self) {
        let Some(channel_id) = self.selected_channel.clone() else {
            return;
        };
        let content = std::mem::take(&mut self.compose_input);
        if content.trim().is_empty() {
            return;
        }
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            if let Err(e) = client.send_message(&channel_id, &content).await {
                let _ = tx.send(AppEvent::SendFailed(e.to_string()));
            }
            // The sent message also arrives back via the Gateway's
            // MESSAGE_CREATE event, so we don't need to push it into state
            // here ourselves.
        });
    }

    fn start_gateway(&mut self, token: String) {
        if self.gateway_started {
            return;
        }
        self.gateway_started = true;
        let tx = self.event_tx.clone();
        self.gateway_task = Some(self.rt.spawn(async move {
            let mut backoff = Duration::from_secs(2);
            loop {
                let (gw_tx, mut gw_rx) = mpsc::unbounded_channel();
                let fwd_tx = tx.clone();
                let forward = tokio::spawn(async move {
                    while let Some(ev) = gw_rx.recv().await {
                        let _ = fwd_tx.send(AppEvent::Gateway(ev));
                    }
                });
                let started = std::time::Instant::now();
                if let Err(e) = discord_core::gateway::connect_and_run(token.clone(), gw_tx).await {
                    log_gateway_error(&e);
                }
                forward.abort();
                // A session that lived a while means the network was fine:
                // retry quickly. Rapid failures back off up to 60s.
                if started.elapsed() > Duration::from_secs(60) {
                    backoff = Duration::from_secs(2);
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(60));
            }
        }));
    }
}

#[cfg(target_os = "android")]
fn log_gateway_error(e: &discord_core::Error) {
    log::error!("gateway error: {e}");
}

#[cfg(not(target_os = "android"))]
fn log_gateway_error(e: &discord_core::Error) {
    eprintln!("gateway error: {e}");
}
