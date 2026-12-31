//! Recording library. Expensive I/O runs off the UI thread. Opening a recording
//! suspends the live subscription, keeping its ring buffer separate for return.
use super::{
    archive::{Recording, EXT},
    tools::Tool,
    *,
};
use iced::keyboard::{key::Named, Key as K};

#[derive(Default)]
pub(super) struct Library {
    files: Vec<PathBuf>,
    selected: usize,
    busy: bool,
    accept_open: bool,
    status: Option<Result<String, String>>,
}

pub(super) struct Replay {
    pub name: String,
    pub live: Option<History>,
    watches: watch::Watchlist,
    paused: bool,
    recorder: bool,
}

#[derive(Clone, Debug)]
pub(super) enum Completed {
    Saved(PathBuf),
    Opened(PathBuf, Arc<Recording>),
}

fn list(dir: &std::path::Path) -> std::io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut files = vec![];
    for item in entries {
        let item = item?;
        if item.path().extension().is_some_and(|x| x == EXT) && item.file_type()?.is_file() {
            files.push(item.path());
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    Ok(files)
}

fn filename(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn save_rect(b: Rect) -> Rect {
    r(b.x + 18., b.y + 54., 194., 32.)
}
fn open_rect(b: Rect) -> Rect {
    r(b.x + b.width - 160., b.y + b.height - 49., 142., 34.)
}
fn row(b: Rect, index: usize) -> Rect {
    r(
        b.x + 14.,
        b.y + 154. + index as f32 * 35.,
        b.width - 28.,
        32.,
    )
}
const PAGE: usize = 7;

fn work(action: impl FnOnce() -> std::io::Result<Completed> + Send + 'static) -> Task<Msg> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(action)
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())
        },
        Msg::FileDone,
    )
}

impl App {
    pub(super) fn library_open(&mut self) {
        self.library.status = None;
        // A dismissed load cannot take over a later visit to the library.
        self.library.accept_open = false;
        self.refresh_files();
        self.show_tool(Tool::Library);
    }

    fn refresh_files(&mut self) {
        self.library.selected = 0;
        match list(&self.data_dir("recordings")) {
            Ok(files) => self.library.files = files,
            Err(e) => {
                self.library.files.clear();
                self.library.status = Some(Err(e.to_string()));
            }
        }
    }

    pub(super) fn file_done(&mut self, result: Result<Completed, String>) {
        self.library.busy = false;
        match result {
            Ok(Completed::Saved(path)) => {
                self.library.status = Some(Ok(format!("Saved  ·  {}", filename(&path))));
                self.refresh_files();
                if let Some(i) = self
                    .library
                    .files
                    .iter()
                    .position(|p| std::path::absolute(p).ok().as_ref() == Some(&path))
                {
                    self.library.selected = i;
                }
            }
            Ok(Completed::Opened(path, recording)) => {
                if self.library.accept_open && matches!(self.tool, Some(Tool::Library)) {
                    self.enter_archive(&path, Arc::unwrap_or_clone(recording), false);
                } else {
                    self.library.status = Some(Ok("Open cancelled".into()));
                }
                self.library.accept_open = false;
            }
            Err(e) => self.library.status = Some(Err(e)),
        }
    }

    pub(super) fn enter_archive(
        &mut self,
        path: &std::path::Path,
        recording: Recording,
        standalone: bool,
    ) {
        self.companion.cancel();
        let loaded = recording.into_history();
        let old = std::mem::replace(&mut self.log, loaded);
        let watches = std::mem::take(&mut self.watches);
        let state = self.replay.get_or_insert_with(|| Replay {
            watches,
            name: String::new(),
            live: (!standalone).then_some(old),
            paused: self.paused,
            recorder: self.recorder,
        });
        state.name = filename(path);
        self.paused = false;
        self.recorder = true;
        self.reset_timeline();
    }

    fn reset_timeline(&mut self) {
        self.tool = None;
        self.detail = None;
        self.filter = None;
        self.anchor = None;
        self.drag = None;
        self.offset = 0;
        self.thread_offset = 0;
        self.disk_offset = 0;
        self.tween = None;
        self.select(None);
        self.return_live();
    }

    pub(super) fn exit_archive(&mut self) {
        if self.replay.as_ref().is_none_or(|a| a.live.is_none()) {
            // A file opened at startup is permanently offline.
            self.return_live();
            return;
        }
        if let Some(Replay {
            live: Some(mut live),
            watches,
            paused,
            recorder,
            ..
        }) = self.replay.take()
        {
            live.interrupt();
            self.log = live;
            self.watches = watches;
            self.paused = paused;
            self.recorder = recorder;
            self.resume_after = Some(self.origin.elapsed().as_millis() as u64);
            self.reset_timeline();
        }
    }

    pub(super) fn library_input(&mut self, msg: &Msg) -> Task<Msg> {
        if self.library.busy {
            return Task::none();
        }
        let b = self.processes();
        let click = |area: Rect| matches!(msg,Msg::Down(q) if area.contains(*q));
        let key = if let Msg::Key(k) = msg {
            Some(k.as_ref())
        } else {
            None
        };
        if self.replay.is_none() && (click(save_rect(b)) || key == Some(K::Character("s"))) {
            self.library.busy = true;
            self.library.status = None;
            let dir = self.data_dir("recordings");
            let snapshot = Recording::capture(&self.log);
            return work(move || snapshot.save(&dir).map(Completed::Saved));
        }
        let files = &mut self.library;
        if files.files.is_empty() {
            return Task::none();
        }
        let n = files.files.len();
        if key == Some(K::Named(Named::Enter)) || click(open_rect(b)) {
            let path = files.files[files.selected].clone();
            files.busy = true;
            files.accept_open = true;
            files.status = None;
            return work(move || {
                Recording::load(&path).map(|r| Completed::Opened(path, Arc::new(r)))
            });
        }
        let by = match (key, msg) {
            (Some(K::Named(Named::ArrowUp)), _) => -1,
            (Some(K::Named(Named::ArrowDown)), _) => 1,
            (_, Msg::Wheel(_, delta)) => *delta,
            _ => 0,
        };
        files.selected = files.selected.saturating_add_signed(by as isize).min(n - 1);
        let start = files.selected.saturating_sub(PAGE - 1);
        if let Some(i) = (0..PAGE.min(n - start)).find(|&i| click(row(b, i))) {
            files.selected = start + i;
        }
        Task::none()
    }

    pub(super) fn library_pointer(&self, q: Point) -> bool {
        let b = self.processes();
        !self.library.busy
            && ((save_rect(b).contains(q) && self.replay.is_none())
                || !self.library.files.is_empty() && open_rect(b).contains(q)
                || (0..self.library.files.len().min(PAGE)).any(|i| row(b, i).contains(q)))
    }

    pub(super) fn draw_library(&self, f: &mut Frame) {
        let b = self.processes();
        let x = b.x + 18.;
        let y = b.y;
        let files = &self.library;
        title(f, x, y + 29., "Recordings");
        button(f, drawer::close_rect(b), "Close", false);
        if let Some(replay) = &self.replay {
            label(
                f,
                x,
                y + 70.,
                format!("Read-only   ·   {}", charts::short(&replay.name, 46)),
                14.,
                PU,
            );
        } else {
            button(f, save_rect(b), "S   Save recording", !files.busy);
            label(
                f,
                x + 208.,
                y + 70.,
                format!(
                    "{} samples   ·   {} events",
                    self.log.data.len(),
                    self.log.events.len()
                ),
                13.,
                WH,
            );
        }
        label(
            f,
            x,
            y + 105.,
            "Includes process names, PIDs, disk paths and interface names.",
            12.5,
            OR,
        );
        label(
            f,
            x,
            y + 132.,
            charts::short(
                &self.data_dir("recordings").display().to_string(),
                ((b.width - 42.) / 8.) as usize,
            ),
            12.,
            MUT,
        );
        if files.files.is_empty() {
            center(
                f,
                b.center_x(),
                b.center_y() + 12.,
                "No saved recordings",
                15.,
                MUT,
            );
        }
        let start = files.selected.saturating_sub(PAGE - 1);
        for (j, file) in files.files.iter().enumerate().skip(start).take(PAGE) {
            let area = row(b, j - start);
            let selected = j == files.selected;
            f.fill(
                &shape(area, 6.),
                c(
                    if selected { CY } else { WH },
                    if selected { 0.19 } else { 0.04 },
                ),
            );
            label(
                f,
                area.x + 10.,
                area.center_y(),
                if selected { "›" } else { "" },
                16.,
                CY,
            );
            label(
                f,
                area.x + 30.,
                area.center_y(),
                charts::short(&filename(file), ((area.width - 54.) / 8.) as usize),
                13.,
                WH,
            );
        }
        let (msg, col) = if files.busy {
            ("Working…", OR)
        } else {
            match &files.status {
                Some(Ok(msg)) => (msg.as_str(), GN),
                Some(Err(err)) => (err.as_str(), RED),
                None if self.replay.is_some() => {
                    ("Offline replay. Choose another recording to open it.", MUT)
                }
                None => ("Opening a recording pauses live sampling.", MUT),
            }
        };
        label(
            f,
            x,
            b.y + b.height - 70.,
            charts::short(msg, ((b.width - 40.) / 8.) as usize),
            12.5,
            col,
        );
        if !files.files.is_empty() {
            label(
                f,
                x,
                b.y + b.height - 32.,
                format!(
                    "↑ / ↓   Select    {} of {}",
                    files.selected + 1,
                    files.files.len()
                ),
                13.,
                MUT,
            );
            button(f, open_rect(b), "Enter   Open", !files.busy);
        }
    }
}
