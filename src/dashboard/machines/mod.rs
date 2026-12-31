//! A separate full-canvas view. Only aggregate readings reach this model.
//! Remote samples never enter local history, rules, clips or process actions.
use super::*;
use crate::lan::{self, Host, Pressure, Profile, Reading, State, Storage};
use iced::keyboard::{key::Named, Key as K};
use std::collections::VecDeque;
use zeroize::Zeroizing;

mod board;
mod controls;
mod draw;
#[cfg(test)]
mod tests;

// The dashboard shortcut hook intentionally strips Shift. LAN addresses
// and aliases need the actual typed characters (colon, uppercase, etc.).
pub(super) fn keypress(event: iced::Event, _: iced::event::Status, _: window::Id) -> Option<Msg> {
    let iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modified_key,
        modifiers,
        ..
    }) = event
    else {
        return None;
    };
    if modifiers.command() || modifiers.alt() {
        return None;
    }
    Some(Msg::Key(if matches!(modified_key, K::Character(_)) {
        modified_key
    } else {
        key
    }))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Board,
    Add,
    Share,
    Access,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Address,
    Code,
    Name,
}
#[derive(Clone, Debug)]
pub(super) struct Reply {
    generation: u64,
    id: String,
    grant: String,
    addr: lan::Address,
    data: lan::Fetch,
}
#[derive(Clone, Debug)]
pub(super) enum Event {
    Reading(Box<Reply>),
    Done(Result<Done, String>),
}
#[derive(Clone, Debug)]
pub(super) enum Done {
    Saved(&'static str),
    Paired(String),
    Code(String),
}
#[derive(Clone, PartialEq, Eq)]
enum Pending {
    Revoke(String, String),
    Forget(String, String),
}

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
enum Status {
    Online,
    Waiting,
    Stale,
    Offline,
    Paused,
}
struct Row {
    host: Host,
    local: bool,
    samples: VecDeque<(Instant, Reading)>,
    serial: Option<u64>,
    poll: Option<Instant>,
    pending: bool,
    failed: u8,
    issue: Option<lan::ReadError>,
    period: Duration,
    paused: bool,
    address: Option<lan::Address>,
}
impl Row {
    fn new(host: Host, local: bool) -> Self {
        Self {
            host,
            local,
            samples: VecDeque::new(),
            serial: None,
            poll: None,
            pending: false,
            failed: 0,
            issue: None,
            period: Duration::from_secs(2),
            paused: false,
            address: None,
        }
    }
    fn record(&mut self, at: Instant, serial: u64, reading: Reading) {
        if self.serial == Some(serial) || self.samples.back().is_some_and(|(prev, _)| *prev >= at) {
            return;
        }
        self.serial = Some(serial);
        self.samples.push_back((at, reading));
        while self.samples.len() > 242
            || self
                .samples
                .front()
                .is_some_and(|(start, _)| at.duration_since(*start) > Duration::from_secs(60))
        {
            self.samples.pop_front();
        }
    }
    fn status(&self, now: Instant) -> Status {
        if self.paused {
            return Status::Paused;
        }
        if matches!(
            self.issue,
            Some(lan::ReadError::CheckPairing | lan::ReadError::Incompatible)
        ) {
            return Status::Offline;
        }
        let Some((at, _)) = self.samples.back() else {
            return if self.failed == 0 {
                Status::Waiting
            } else {
                Status::Offline
            };
        };
        let age = now.saturating_duration_since(*at);
        if age > (self.period * 4).max(Duration::from_secs(15)) || self.failed >= 3 {
            Status::Offline
        } else if age > self.period * 2 + Duration::from_secs(1) || self.failed > 0 {
            Status::Stale
        } else {
            Status::Online
        }
    }
    fn latest(&self, now: Instant) -> Option<Reading> {
        if self.status(now) != Status::Online {
            return None;
        }
        self.samples.back().map(|(_, r)| *r)
    }
    fn connection_hint(&self) -> Option<&'static str> {
        match self.issue {
            // A busy agent can close one connection before responding.
            // Let the next poll try the discovered address before advising
            // a user to check their saved pairing.
            Some(lan::ReadError::CheckPairing) if self.failed >= 2 => Some("Check pairing"),
            Some(lan::ReadError::Incompatible) => Some("Check version"),
            _ => None,
        }
    }
    fn update(&mut self, data: lan::Fetch, addr: lan::Address) {
        self.pending = false;
        self.issue = data.as_ref().err().copied();
        match data {
            Ok(Some(snapshot)) => {
                self.failed = 0;
                self.address = Some(addr);
                self.host = snapshot.host;
                self.period = Duration::from_secs(snapshot.interval as u64);
                let at = Instant::now()
                    .checked_sub(Duration::from_millis(snapshot.age_ms))
                    .unwrap_or_else(Instant::now);
                self.record(at, snapshot.serial, snapshot.reading);
            }
            Ok(None) => {
                self.failed = 0;
                self.address = Some(addr);
                self.poll = None;
                self.samples.clear();
                self.serial = None;
            }
            Err(_) => {
                self.failed = self.failed.saturating_add(1);
                self.address = None;
            }
        }
    }
    fn due(&self) -> bool {
        let retry = match self.failed {
            0 => self.period,
            1 => Duration::from_secs(1),
            2 => Duration::from_secs(2),
            _ => Duration::from_secs(5),
        };
        !self.pending
            && self
                .poll
                .is_none_or(|t| t.elapsed() + Duration::from_millis(100) >= retry)
    }
}

pub(super) struct Network {
    pub open: bool,
    pub running: bool,
    profile: Option<Profile>,
    state: State,
    window: Option<std::fs::File>,
    page: Page,
    generation: u64,
    working: bool,
    feedback: Option<Result<String, String>>,
    sort: Option<usize>,
    descending: bool,
    trends: bool,
    offset: usize,
    rows: Vec<Row>,
    browser: Option<lan::Browser>,
    discovery_failed: bool,
    offers: Vec<lan::Offer>,
    expected: Option<String>,
    field: Option<Field>,
    address: String,
    code: Zeroizing<String>,
    reveal: Option<String>,
    loaded: bool,
    name: String,
    confirm: Option<Pending>,
    gpu_allowed: bool,
    ips: Vec<std::net::Ipv4Addr>,
    focus: Option<controls::Action>,
}
impl Network {
    pub fn new(runtime: &RuntimeOptions, cli: &Cli) -> Self {
        let profile = if cli.replay.is_some() {
            None
        } else {
            runtime.config_path.as_deref().map(Profile::new)
        };
        let mut this = Self {
            open: cli.lan,
            running: false,
            profile,
            state: State::default(),
            window: None,
            page: Page::Board,
            generation: 0,
            working: false,
            feedback: None,
            sort: None,
            descending: true,
            trends: false,
            offset: 0,
            rows: Vec::new(),
            browser: None,
            discovery_failed: false,
            offers: Vec::new(),
            expected: None,
            field: None,
            address: String::new(),
            code: Zeroizing::default(),
            reveal: None,
            loaded: false,
            name: String::new(),
            confirm: None,
            gpu_allowed: runtime.gpu_allowed,
            ips: Vec::new(),
            focus: None,
        };
        if this.open {
            this.refresh()
        } else if let Some(p) = &this.profile {
            this.running = p.running()
        }
        this
    }

    fn refresh(&mut self) {
        if let Some(profile) = &self.profile {
            self.running = profile.running();
            if !self.running && !self.working {
                self.window = None;
            }
            let exists = profile.exists();
            if exists || self.loaded || self.rows.is_empty() {
                self.loaded = exists;
                match profile.read() {
                    Ok(state) => {
                        if self.rows.is_empty()
                            || (self.field != Some(Field::Name) && self.name == self.state.name)
                        {
                            self.name = state.name.clone()
                        }
                        for row in self.rows.iter_mut().filter(|r| !r.local) {
                            let prior = self
                                .state
                                .machines
                                .iter()
                                .find(|m| m.host.id == row.host.id);
                            let next = state.machines.iter().find(|m| m.host.id == row.host.id);
                            if let Some(machine) =
                                next.filter(|m| prior.is_none_or(|p| p.grant.id != m.grant.id))
                            {
                                *row = Row::new(machine.host.clone(), false);
                            }
                        }
                        if let Some(id) = &self.reveal {
                            if !state
                                .invitation
                                .as_ref()
                                .is_some_and(|i| i.id == *id && i.open())
                            {
                                self.feedback = Some(Ok(
                                    if let Some(viewer) = state.viewers.iter().find(|v| {
                                        !self.state.viewers.iter().any(|p| p.grant.id == v.grant.id)
                                    }) {
                                        format!(
                                            "Paired with {}   ·   Viewer {}",
                                            viewer.name,
                                            &viewer.grant.id[..8]
                                        )
                                    } else {
                                        "Code no longer active. Choose Create code to try again."
                                            .into()
                                    },
                                ));
                                self.reveal = None;
                            }
                        }
                        self.state = state;
                    }
                    Err(e) => {
                        self.feedback = Some(Err(e));
                        self.state = State::default();
                    }
                }
            }
        } else {
            self.feedback = Some(Err("LAN settings are unavailable in this session".into()));
        }
        if self.rows.is_empty() {
            self.rows.push(Row::new(self.state.host(), true))
        }
        self.rows[0].host = self.state.host();
        self.rows
            .retain(|r| r.local || self.state.machines.iter().any(|m| m.host.id == r.host.id));
        for machine in &self.state.machines {
            if !self.rows.iter().any(|r| r.host.id == machine.host.id) {
                self.rows.push(Row::new(machine.host.clone(), false));
            }
        }
        if self.page == Page::Share {
            self.ips = if self.state.loopback {
                vec![std::net::Ipv4Addr::LOCALHOST]
            } else {
                lan::local_addresses()
            };
        }
    }

    fn browse(&mut self) {
        let want = self.page == Page::Add
            || self.page == Page::Board
                && self
                    .state
                    .machines
                    .iter()
                    .any(|m| !m.addr.ip().is_loopback());
        if !want {
            self.browser = None;
            self.offers.clear();
            return;
        }
        if self.browser.is_none() && !self.discovery_failed {
            match lan::Browser::open() {
                Ok(b) => self.browser = Some(b),
                Err(_) => self.discovery_failed = true,
            }
        }
        if let Some(b) = self.browser.as_mut() {
            self.offers = b.offers(&self.state.id)
        }
    }

    fn tick(&mut self) -> Task<Msg> {
        if !self.open {
            if let Some(profile) = &self.profile {
                self.running = profile.running()
            }
            return Task::none();
        }
        if !self.working {
            self.refresh()
        }
        self.browse();
        if self.page != Page::Board {
            return Task::none();
        }
        let generation = self.generation;
        let mut tasks = Vec::new();
        for row in self.rows.iter_mut().filter(|r| !r.local && r.due()) {
            let Some(m) = self
                .state
                .machines
                .iter()
                .find(|m| m.host.id == row.host.id)
                .cloned()
            else {
                continue;
            };
            let id = m.host.id.clone();
            let grant = m.grant.id.clone();
            let Some(profile) = self.profile.clone() else {
                continue;
            };
            // A changed address must authenticate with the saved credential
            // before it can replace an address that previously worked.
            let offered = self.offers.iter().find(|o| o.host.id == id).map(|o| o.addr);
            let addr = if row.failed % 2 == 1 && !m.addr.ip().is_loopback() {
                offered.unwrap_or(m.addr)
            } else {
                row.address.unwrap_or(m.addr)
            };
            row.poll = Some(Instant::now());
            row.pending = true;
            tasks.push(Task::perform(
                async move {
                    let data = tokio::task::spawn_blocking(move || {
                        let result = lan::fetch(&m, addr);
                        if let Ok(Some(snapshot)) = &result {
                            if m.addr != addr || m.host != snapshot.host {
                                let _ = profile.update_machine(&m, addr, &snapshot.host);
                            }
                        }
                        result
                    })
                    .await
                    .unwrap_or(Err(lan::ReadError::Offline));
                    Event::Reading(Box::new(Reply {
                        generation,
                        id,
                        grant,
                        addr,
                        data,
                    }))
                },
                Msg::Lan,
            ));
        }
        Task::batch(tasks)
    }

    fn local(&mut self, s: &Sample, at: Instant, period: Duration, paused: bool) {
        if !self.open || self.rows.is_empty() {
            return;
        }
        let row = &mut self.rows[0];
        row.period = period;
        row.paused = paused;
        if paused {
            return;
        }
        let (gpu, gpu_temp) = lan::accelerator(s.gpus());
        row.record(
            at,
            s.ms,
            Reading {
                ram: (s.total > 0).then_some(s.ram),
                pressure: s.pressure.as_deref().and_then(Pressure::from_label),
                cpu: (!s.threads.is_empty()).then_some(s.cpu),
                gpu,
                cpu_temp: s.cpu_temp,
                gpu_temp,
                storage: Storage::fullest(&s.disks),
                network: (!s.interfaces.is_empty()).then_some(s.network),
            },
        );
    }
    fn event(&mut self, event: Event) {
        match event {
            Event::Reading(reply) => {
                let Reply {
                    generation,
                    id,
                    grant,
                    addr,
                    data,
                } = *reply;
                if self.open
                    && generation == self.generation
                    && self
                        .state
                        .machines
                        .iter()
                        .any(|m| m.host.id == id && m.grant.id == grant)
                {
                    if let Some(row) = self.rows.iter_mut().find(|r| !r.local && r.host.id == id) {
                        row.update(data, addr)
                    }
                }
            }
            Event::Done(outcome) => {
                self.working = false;
                self.feedback = Some(outcome.map(|done| match done {
                    Done::Paired(name) => {
                        self.change_page(Page::Board);
                        format!("Paired with {name}")
                    }
                    Done::Saved(message) => message.to_owned(),
                    Done::Code(id) => {
                        self.reveal = Some(id);
                        "Enter this code on the viewing machine".into()
                    }
                }));
                self.refresh();
                if self.state.background || !self.running {
                    self.window = None;
                }
            }
        }
    }

    fn change_page(&mut self, page: Page) {
        self.page = page;
        self.focus = None;
        self.offset = 0;
        self.feedback = None;
        self.field = None;
        self.reveal = None;
        self.name = self.state.name.clone();
        self.expected = None;
        self.confirm = None;
        self.code = Zeroizing::default();
        self.address.clear();
        self.discovery_failed = false;
        self.refresh();
        self.browse();
    }
    fn close(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.open = false;
        self.browser = None;
        self.offers.clear();
        self.rows.clear();
        self.state = State::default();
        self.code = Zeroizing::default();
        self.reveal = None;
        self.name = self.state.name.clone();
        self.feedback = None;
    }

    fn work(
        &mut self,
        job: impl FnOnce(Profile) -> lan::Result<Done> + Send + 'static,
    ) -> Task<Msg> {
        let Some(p) = self.profile.clone() else {
            return Task::none();
        };
        self.working = true;
        self.feedback = None;
        Task::perform(
            async move {
                let result = tokio::task::spawn_blocking(move || job(p))
                    .await
                    .unwrap_or_else(|_| Err("The LAN operation stopped unexpectedly".into()));
                Event::Done(result)
            },
            Msg::Lan,
        )
    }
}

impl App {
    pub(super) fn open_network(&mut self, settings: bool) -> Task<Msg> {
        if self.replay.is_some() || self.mini || self.edit {
            return Task::none();
        }
        self.ending.stage = end::Stage::Idle;
        self.preview_history = false;
        self.drag = None;
        self.suppress_hover = true;
        self.filter = None;
        self.tool = None;
        self.lan.open = true;
        self.lan
            .change_page(if settings { Page::Share } else { Page::Board });
        if let Some(sample) = self.log.data.back() {
            self.lan
                .local(sample, self.received, self.interval, self.paused);
        }
        self.lan.tick()
    }
    pub(super) fn network_input(&mut self, msg: &Msg) -> Option<Task<Msg>> {
        if !self.lan.open {
            if matches!(msg, Msg::Key(K::Named(Named::F3))) && self.filter.is_none() {
                return Some(
                    self.open_network(matches!(self.tool, Some(tools::Tool::Preferences(_)))),
                );
            }
            return None;
        }
        if matches!(
            msg,
            Msg::Down(_)
                | Msg::Key(_)
                | Msg::Move(_)
                | Msg::Leave
                | Msg::Up(_)
                | Msg::Wheel(..)
                | Msg::Toggle
                | Msg::Arrange
                | Msg::Recorder
                | Msg::Pause
                | Msg::Reset
                | Msg::Pin
                | Msg::Float
        ) {
            let size = self.size();
            return Some(self.lan.input(msg, size));
        }
        None
    }
    pub(super) fn network_event(&mut self, event: Event) {
        self.lan.event(event);
        self.lan.clamp(self.size())
    }
    pub(super) fn network_tick(&mut self) -> Task<Msg> {
        if self.replay.is_some() {
            return Task::none();
        }
        let task = self.lan.tick();
        self.lan.clamp(self.size());
        task
    }
    pub(super) fn network_local(&mut self, s: &Sample) {
        self.lan.local(s, self.received, self.interval, self.paused)
    }
}
