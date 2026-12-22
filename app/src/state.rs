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
    /// Voice/video call preview screen.
    Call,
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
#[allow(clippy::large_enum_variant)]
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
    GuildsFailed(String),
    OlderLoaded {
        channel_id: String,
        messages: Vec<Message>,
        exhausted: bool,
    },
    GatewayError(String),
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

/// Local state of the call screen. There is no real voice transport yet, so
/// this only drives the preview UI.
pub struct CallState {
    pub muted: bool,
    pub deafened: bool,
    pub camera: bool,
    pub started: std::time::Instant,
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
    /// Gateway heartbeat round-trip in ms, `None` while not connected.
    pub ping_ms: Option<u64>,
    pub gateway_online: bool,
    /// Per channel: (unread messages, of which mention me). Counted from
    /// events received during this session only.
    pub unread: HashMap<String, (u32, u32)>,
    pub reply_to: Option<Message>,
    /// (channel id, message id) of the message being edited.
    pub editing: Option<(String, String)>,
    pub status: String,
    pub call: Option<CallState>,
    pub toast: Option<(String, std::time::Instant)>,
    /// Channels whose full history has been loaded / that are loading more.
    pub history_done: std::collections::HashSet<String>,
    pub history_loading: std::collections::HashSet<String>,
    pub guilds_loading: bool,
    /// Why the server list could not be loaded (shown until a retry works).
    pub guilds_error: Option<String>,
    pub gateway_error: Option<String>,
    /// Who is typing, per channel: (user id, when we heard it).
    pub typing: HashMap<String, Vec<(String, std::time::Instant)>>,

    // Plumbing.
    pub(crate) rt: Arc<Runtime>,
    pub(crate) rest: Arc<Mutex<RestClient>>,
    pub(crate) event_tx: mpsc::UnboundedSender<AppEvent>,
    pub(crate) event_rx: mpsc::UnboundedReceiver<AppEvent>,
    pub(crate) gateway_started: bool,
    pub(crate) gateway_task: Option<JoinHandle<()>>,
    pub images: HashMap<String, ImgState>,
    image_slots: Arc<Semaphore>,
    #[cfg(target_os = "android")]
    pub(crate) android: Option<android_activity::AndroidApp>,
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
            ping_ms: None,
            gateway_online: false,
            unread: HashMap::new(),
            reply_to: None,
            editing: None,
            status: "online".into(),
            call: None,
            toast: None,
            history_done: Default::default(),
            history_loading: Default::default(),
            guilds_loading: false,
            guilds_error: None,
            gateway_error: None,
            typing: HashMap::new(),
            rt,
            rest: Arc::new(Mutex::new(RestClient::new())),
            event_tx,
            event_rx,
            gateway_started: false,
            gateway_task: None,
            images: HashMap::new(),
            image_slots: Arc::new(Semaphore::new(6)),
            #[cfg(target_os = "android")]
            android: None,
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
        self.unread.clear();
        self.history_done.clear();
        self.history_loading.clear();
        self.guilds_loading = false;
        self.guilds_error = None;
        self.gateway_error = None;
        self.typing.clear();
        self.reply_to = None;
        self.editing = None;
        self.call = None;
        self.ping_ms = None;
        self.gateway_online = false;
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
            AppEvent::OlderLoaded {
                channel_id,
                messages,
                exhausted,
            } => {
                self.history_loading.remove(&channel_id);
                if exhausted {
                    self.history_done.insert(channel_id.clone());
                }
                let list = self.messages_by_channel.entry(channel_id).or_default();
                let mut merged: Vec<Message> = messages
                    .into_iter()
                    .filter(|m| !list.iter().any(|x| x.id == m.id))
                    .collect();
                merged.append(list);
                *list = merged;
            }
            AppEvent::GuildsFailed(msg) => {
                self.guilds_loading = false;
                self.guilds_error = Some(msg);
            }
            AppEvent::GatewayError(msg) => {
                self.gateway_online = false;
                self.ping_ms = None;
                self.gateway_error = Some(msg);
            }
            AppEvent::GuildsLoaded(guilds) => {
                self.guilds_loading = false;
                self.guilds_error = None;
                for g in guilds {
                    match self.guilds.iter_mut().find(|x| x.id == g.id) {
                        Some(existing) => *existing = g,
                        None => self.guilds.push(g),
                    }
                }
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
            AppEvent::Gateway(GatewayEvent::Typing {
                channel_id,
                user_id,
            }) => {
                if self.me.as_ref().is_some_and(|u| u.id == user_id) {
                    return;
                }
                let list = self.typing.entry(channel_id).or_default();
                list.retain(|(id, _)| *id != user_id);
                list.push((user_id, std::time::Instant::now()));
            }
            AppEvent::Gateway(GatewayEvent::MessageCreate(m)) => {
                if let Some(list) = self.typing.get_mut(&m.channel_id) {
                    list.retain(|(id, _)| *id != m.author.id);
                }
                let my_id = self.me.as_ref().map(|u| u.id.clone());
                let viewing = self.view == MainView::Chat
                    && self.selected_channel.as_deref() == Some(m.channel_id.as_str());
                if !viewing && my_id.as_deref() != Some(m.author.id.as_str()) {
                    let entry = self.unread.entry(m.channel_id.clone()).or_default();
                    entry.0 += 1;
                    if my_id.is_some_and(|id| m.mentions.iter().any(|u| u.id == id)) {
                        entry.1 += 1;
                    }
                }
                self.messages_by_channel
                    .entry(m.channel_id.clone())
                    .or_default()
                    .push(m);
            }
            AppEvent::Gateway(GatewayEvent::MessageUpdate {
                id,
                channel_id,
                content,
                edited_timestamp,
            }) => {
                if let Some(msg) = self.find_message(&channel_id, &id) {
                    if let Some(c) = content {
                        msg.content = c;
                    }
                    if edited_timestamp.is_some() {
                        msg.edited_timestamp = edited_timestamp;
                    }
                }
            }
            AppEvent::Gateway(GatewayEvent::MessageDelete { id, channel_id }) => {
                if let Some(list) = self.messages_by_channel.get_mut(&channel_id) {
                    list.retain(|m| m.id != id);
                }
                if self.editing.as_ref().is_some_and(|(_, m)| *m == id) {
                    self.editing = None;
                    self.compose_input.clear();
                }
                if self.reply_to.as_ref().is_some_and(|m| m.id == id) {
                    self.reply_to = None;
                }
            }
            AppEvent::Gateway(GatewayEvent::Reaction {
                channel_id,
                message_id,
                user_id,
                emoji,
                added,
            }) => {
                let mine = self.me.as_ref().is_some_and(|u| u.id == user_id);
                if let Some(msg) = self.find_message(&channel_id, &message_id) {
                    match msg.reactions.iter().position(|r| r.emoji == emoji) {
                        Some(i) => {
                            let r = &mut msg.reactions[i];
                            if added {
                                r.count += 1;
                            } else {
                                r.count = r.count.saturating_sub(1);
                            }
                            if mine {
                                r.me = added;
                            }
                            if r.count == 0 {
                                msg.reactions.remove(i);
                            }
                        }
                        None if added => msg.reactions.push(discord_core::Reaction {
                            emoji,
                            count: 1,
                            me: mine,
                        }),
                        None => {}
                    }
                }
            }
            AppEvent::Gateway(GatewayEvent::Latency(ms)) => {
                self.ping_ms = Some(ms);
                self.gateway_online = true;
            }
            AppEvent::Gateway(GatewayEvent::Ready { guilds, .. }) => {
                self.gateway_online = true;
                self.gateway_error = None;
                for g in guilds {
                    if !self.guilds.iter().any(|x| x.id == g.id) {
                        self.guilds.push(g);
                    }
                }
            }
            AppEvent::Gateway(GatewayEvent::Disconnected) => {
                self.gateway_online = false;
                self.ping_ms = None;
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
                self.toast = Some((msg, std::time::Instant::now()));
            }
        }
    }

    fn find_message(&mut self, channel_id: &str, id: &str) -> Option<&mut Message> {
        self.messages_by_channel
            .get_mut(channel_id)?
            .iter_mut()
            .find(|m| m.id == id)
    }

    /// "Kasia pisze…" text for a channel, or `None` if nobody is typing.
    pub fn typing_text(&self, channel_id: &str) -> Option<String> {
        let now = std::time::Instant::now();
        let ids: Vec<&str> = self
            .typing
            .get(channel_id)?
            .iter()
            .filter(|(_, at)| now.duration_since(*at) < Duration::from_secs(8))
            .map(|(id, _)| id.as_str())
            .collect();
        if ids.is_empty() {
            return None;
        }
        let name = |id: &str| -> String {
            self.messages_by_channel
                .get(channel_id)
                .into_iter()
                .flatten()
                .find(|m| m.author.id == id)
                .map(|m| m.author.display_name().to_string())
                .unwrap_or_else(|| "Ktoś".into())
        };
        Some(match ids.as_slice() {
            [one] => format!("{} pisze…", name(one)),
            [a, b] => format!("{} i {} piszą…", name(a), name(b)),
            _ => "Kilka osób pisze…".to_string(),
        })
    }

    /// Unread totals for a server: (messages, mentions).
    pub fn guild_unread(&self, guild_id: &str) -> (u32, u32) {
        self.channels_by_guild
            .get(guild_id)
            .into_iter()
            .flatten()
            .filter_map(|c| self.unread.get(&c.id))
            .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    }

    #[cfg(target_os = "android")]
    pub fn set_android(&mut self, app: android_activity::AndroidApp) {
        self.android = Some(app);
    }

    /// Height (in egui points) of the system status bar and navigation bar
    /// that the app window is drawn underneath: (top, bottom).
    #[cfg(target_os = "android")]
    pub fn system_insets(&self, pixels_per_point: f32) -> (f32, f32) {
        let measured = self.android.as_ref().and_then(|app| {
            let win = app.native_window()?;
            let r = app.content_rect();
            let top = r.top.max(0) as f32;
            let bottom = (win.height() as f32 - r.bottom as f32).max(0.0);
            Some((top / pixels_per_point, bottom / pixels_per_point))
        });
        match measured {
            Some((t, b)) if t > 1.0 || b > 1.0 => (t, b),
            // The system didn't report anything: assume a status bar and a
            // 3-button navigation bar.
            _ => (30.0, 48.0),
        }
    }

    #[cfg(not(target_os = "android"))]
    pub fn system_insets(&self, _pixels_per_point: f32) -> (f32, f32) {
        (0.0, 0.0)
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

    pub fn load_guilds(&mut self) {
        self.guilds_loading = true;
        self.guilds_error = None;
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            match client.get_guilds().await {
                Ok(guilds) => {
                    let _ = tx.send(AppEvent::GuildsLoaded(guilds));
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::GuildsFailed(e.to_string()));
                }
            }
        });
    }

    /// Loads one more page of older messages for the channel.
    pub fn load_older(&mut self, channel_id: &str) {
        if self.history_loading.contains(channel_id) || self.history_done.contains(channel_id) {
            return;
        }
        let Some(first) = self
            .messages_by_channel
            .get(channel_id)
            .and_then(|m| m.first())
            .map(|m| m.id.clone())
        else {
            return;
        };
        self.history_loading.insert(channel_id.to_string());
        let channel_id = channel_id.to_string();
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            match client.get_messages(&channel_id, 50, Some(&first)).await {
                Ok(mut messages) => {
                    messages.reverse();
                    let exhausted = messages.len() < 50;
                    let _ = tx.send(AppEvent::OlderLoaded {
                        channel_id,
                        messages,
                        exhausted,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::SendFailed(e.to_string()));
                    let _ = tx.send(AppEvent::OlderLoaded {
                        channel_id,
                        messages: Vec::new(),
                        exhausted: false,
                    });
                }
            }
        });
    }

    /// `"@me"` is the pseudo-server holding direct messages.
    pub fn select_guild(&mut self, guild_id: String) {
        self.selected_guild = Some(guild_id.clone());
        let is_dm_list = guild_id == "@me";
        if !is_dm_list && self.channels_by_guild.contains_key(&guild_id) {
            return;
        }
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            let result = if is_dm_list {
                client.get_dm_channels().await
            } else {
                client.get_channels(&guild_id).await
            };
            match result {
                Ok(channels) => {
                    let _ = tx.send(AppEvent::ChannelsLoaded { guild_id, channels });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::SendFailed(e.to_string()));
                }
            }
        });
    }

    pub fn select_channel(&mut self, channel_id: String) {
        self.selected_channel = Some(channel_id.clone());
        self.view = MainView::Chat;
        self.unread.remove(&channel_id);
        self.reply_to = None;
        self.editing = None;
        self.compose_input.clear();
        if self.messages_by_channel.contains_key(&channel_id) {
            return;
        }
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            match client.get_messages(&channel_id, 50, None).await {
                Ok(mut messages) => {
                    messages.reverse(); // Discord returns newest-first; show oldest-first
                    let _ = tx.send(AppEvent::MessagesLoaded {
                        channel_id,
                        messages,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::SendFailed(e.to_string()));
                }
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
        let editing = self.editing.take();
        let reply_to = self.reply_to.take().map(|m| m.id);
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            let result = match editing {
                Some((chan, msg)) => client.edit_message(&chan, &msg, &content).await,
                None => client
                    .send_message(&channel_id, &content, reply_to.as_deref())
                    .await
                    .map(|_| ()),
            };
            if let Err(e) = result {
                let _ = tx.send(AppEvent::SendFailed(e.to_string()));
            }
            // The result also arrives via the Gateway (MESSAGE_CREATE /
            // MESSAGE_UPDATE), so state is updated there.
        });
    }

    pub fn start_edit(&mut self, message: &Message) {
        self.reply_to = None;
        self.compose_input = message.content.clone();
        self.editing = Some((message.channel_id.clone(), message.id.clone()));
    }

    pub fn cancel_compose_mode(&mut self) {
        if self.editing.take().is_some() {
            self.compose_input.clear();
        }
        self.reply_to = None;
    }

    pub fn delete_message(&self, channel_id: String, message_id: String) {
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            if let Err(e) = client.delete_message(&channel_id, &message_id).await {
                let _ = tx.send(AppEvent::SendFailed(e.to_string()));
            }
        });
    }

    /// Adds the reaction, or removes it if it is already mine.
    pub fn toggle_reaction(&self, message: &Message, emoji: discord_core::Emoji) {
        let have = message.reactions.iter().any(|r| r.emoji == emoji && r.me);
        let (channel_id, message_id) = (message.channel_id.clone(), message.id.clone());
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            if let Err(e) = client
                .set_reaction(&channel_id, &message_id, &emoji, !have)
                .await
            {
                let _ = tx.send(AppEvent::SendFailed(e.to_string()));
            }
        });
    }

    pub fn set_status(&mut self, status: &str) {
        self.status = status.to_string();
        let rest = self.rest.clone();
        let tx = self.event_tx.clone();
        let status = status.to_string();
        self.rt.spawn(async move {
            let client = rest.lock().await;
            if let Err(e) = client.set_status(&status).await {
                let _ = tx.send(AppEvent::SendFailed(e.to_string()));
            }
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
                    let _ = tx.send(AppEvent::GatewayError(e.to_string()));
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
