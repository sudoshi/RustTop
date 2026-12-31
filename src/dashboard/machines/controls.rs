use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Page(Page),
    Close,
    Bars,
    Trends,
    Sort(usize),
    Prev,
    Next,
    Offer(usize),
    Edit(Field),
    Pair,
    SaveName,
    ToggleShare,
    Interval(u8),
    Discover,
    Background,
    Login,
    Tray,
    Issue,
    CancelCode,
    Forget(usize),
    Revoke(usize),
    Cancel,
    Confirm,
}

pub(super) struct Control {
    pub action: Action,
    pub area: Rect,
    pub active: bool,
}

pub(super) const ROW: f32 = 73.;
pub(super) const LIST: usize = 8;
pub(super) const LABELS: [&str; 9] = [
    "Machine", "RAM", "CPU", "GPU", "CPU temp", "GPU temp", "Storage", "Download", "Upload",
];

pub(super) fn column(size: Size, i: usize) -> Rect {
    let edges = [0., 0.16, 0.28, 0.38, 0.48, 0.565, 0.65, 0.81, 0.905, 1.];
    let width = size.width - 68.;
    let x = 34. + edges[i] * width;
    let end = 34. + edges[i + 1] * width;
    r(x, 117., end - x, 36.)
}
pub(super) fn capacity(size: Size) -> usize {
    ((size.height - 153. - 112.) / ROW).floor().max(1.) as usize
}
pub(super) fn panel_box(size: Size, right: bool) -> Rect {
    let width = size.width / 2. - 22.;
    r(
        if right { size.width / 2. + 6. } else { 16. },
        68.,
        width,
        size.height - 161.,
    )
}

impl Network {
    pub(super) fn pages(&self, size: Size) -> (usize, usize) {
        match self.page {
            Page::Board => (self.rows.len(), capacity(size)),
            Page::Add => (self.offers.len(), LIST),
            Page::Access => (
                self.state.viewers.len().max(self.state.machines.len()),
                LIST,
            ),
            Page::Share => (0, 1),
        }
    }
    fn page_by(&mut self, delta: isize, size: Size) {
        let (count, n) = self.pages(size);
        self.offset = (self.offset / n)
            .saturating_add_signed(delta)
            .min(count.saturating_sub(1) / n)
            * n;
        self.focus = None;
    }
    pub fn clamp(&mut self, size: Size) {
        let (count, n) = self.pages(size);
        self.offset = (self.offset / n).min(count.saturating_sub(1) / n) * n;
    }
    pub(super) fn controls(&self, size: Size) -> Vec<Control> {
        use Action::*;
        let mut out = Vec::with_capacity(28);
        let mut add = |action, area, enabled: bool| {
            out.push(Control {
                action,
                area,
                active: enabled && !self.working,
            })
        };
        let right = size.width - 16.;
        if self.confirm.is_some() {
            add(Cancel, r(right - 290., size.height - 64., 122., 34.), true);
            add(Confirm, r(right - 158., size.height - 64., 140., 34.), true);
            return out;
        }
        for (i, p) in [
            super::Page::Board,
            super::Page::Add,
            super::Page::Share,
            super::Page::Access,
        ]
        .into_iter()
        .enumerate()
        {
            add(
                Page(p),
                r(right - 624. + i as f32 * 132., 15., 124., 34.),
                self.profile.is_some() || p == super::Page::Board,
            );
        }
        add(Close, r(right - 96., 15., 96., 34.), true);
        let (count, n) = self.pages(size);
        if count > n {
            add(
                Prev,
                r(right - 244., size.height - 64., 108., 34.),
                self.offset > 0,
            );
            add(
                Next,
                r(right - 126., size.height - 64., 108., 34.),
                self.offset + n < count,
            );
        }
        let left = panel_box(size, false);
        let x = left.x + 23.;
        let wide = left.width - 46.;
        let y = panel_box(size, true).x + 23.;
        match self.page {
            super::Page::Board => {
                add(Bars, r(right - 233., 80., 86., 30.), true);
                add(Trends, r(right - 139., 80., 121., 30.), true);
                for i in 0..9 {
                    add(Sort(i), column(size, i), true)
                }
            }
            super::Page::Add => {
                for (j, (i, _)) in self
                    .offers
                    .iter()
                    .enumerate()
                    .skip(self.offset)
                    .take(LIST)
                    .enumerate()
                {
                    add(
                        Offer(i),
                        r(x - 6., 161. + j as f32 * 61., wide + 12., 56.),
                        true,
                    )
                }
                add(Edit(Field::Address), r(y, 197., wide, 44.), true);
                add(Edit(Field::Code), r(y, 311., wide, 44.), true);
                add(
                    Pair,
                    r(y, 411., wide, 40.),
                    lan::address(&self.address).is_ok() && lan::is_code(&self.code),
                );
            }
            super::Page::Share => {
                add(
                    ToggleShare,
                    r(x + wide - 180., 86., 180., 35.),
                    self.running || self.name == self.state.name,
                );
                add(Edit(Field::Name), r(x, 188., wide - 114., 38.), true);
                add(
                    SaveName,
                    r(x + wide - 105., 188., 105., 38.),
                    self.name != self.state.name && lan::valid_name(&self.name),
                );
                for (i, secs) in lan::INTERVALS.into_iter().enumerate() {
                    let w = (wide - 24.) / 4.;
                    add(
                        Interval(secs),
                        r(x + i as f32 * (w + 8.), 278., w, 34.),
                        true,
                    );
                }
                add(Discover, r(x, 344., wide, 42.), !self.state.loopback);
                add(
                    Background,
                    r(x, 402., wide, 42.),
                    !self.state.login && !self.running,
                );
                add(
                    Login,
                    r(x, 460., wide, 42.),
                    self.profile.as_ref().is_some_and(Profile::default_location)
                        && (self.state.login || self.running && self.state.background),
                );
                add(Tray, r(x, 518., wide, 42.), !self.running);
                add(
                    Issue,
                    r(y, 345., wide - 150., 40.),
                    self.running && self.state.viewers.len() < lan::LIMIT,
                );
                add(
                    CancelCode,
                    r(y + wide - 141., 345., 141., 40.),
                    self.running && self.state.invitation.is_some(),
                );
            }
            super::Page::Access => {
                for (side, len) in [
                    (false, self.state.machines.len()),
                    (true, self.state.viewers.len()),
                ] {
                    for (j, i) in (self.offset..len).take(LIST).enumerate() {
                        let start = if side { y } else { x };
                        add(
                            if side { Revoke(i) } else { Forget(i) },
                            r(start + wide - 103., 174. + j as f32 * 60., 103., 32.),
                            true,
                        )
                    }
                }
            }
        }
        out
    }
    pub(super) fn hit(&self, q: Point, size: Size) -> Option<Action> {
        self.controls(size)
            .into_iter()
            .find(|c| c.active && c.area.contains(q))
            .map(|c| c.action)
    }
    pub fn pointer(&self, q: Point, size: Size) -> mouse::Interaction {
        match self.hit(q, size) {
            Some(Action::Edit(_)) => mouse::Interaction::Text,
            Some(_) => mouse::Interaction::Pointer,
            _ => mouse::Interaction::default(),
        }
    }
    fn step(&mut self, size: Size) {
        let list: Vec<_> = self
            .controls(size)
            .into_iter()
            .filter(|c| c.active)
            .map(|c| c.action)
            .collect();
        if list.is_empty() {
            return;
        }
        let next = self
            .focus
            .and_then(|a| list.iter().position(|b| *b == a))
            .map_or(0, |i| (i + 1) % list.len());
        self.focus = Some(list[next]);
        self.field = match list[next] {
            Action::Edit(f) => Some(f),
            _ => None,
        };
    }
    fn type_in(&mut self, key: K<&str>) -> Option<Action> {
        let field = self.field?;
        if key == K::Named(Named::Enter) {
            return match field {
                Field::Address => Some(Action::Edit(Field::Code)),
                Field::Name => Some(Action::SaveName),
                Field::Code => Some(Action::Pair),
            };
        }
        let (text, limit): (&mut String, usize) = match field {
            Field::Address => (&mut self.address, 21),
            Field::Name => (&mut self.name, 32),
            Field::Code => (&mut self.code, 6),
        };
        let before = text.len();
        match key {
            K::Named(Named::Backspace) => {
                text.pop();
            }
            K::Named(Named::Delete) => text.clear(),
            K::Named(Named::Space) if field == Field::Name && text.len() < limit => text.push(' '),
            K::Character(s) => {
                for c in s.chars() {
                    let ok = match field {
                        Field::Address => c.is_ascii_digit() || matches!(c, ':' | '.'),
                        Field::Name => c.is_ascii_alphanumeric() || " ._-'()".contains(c),
                        Field::Code => c.is_ascii_digit(),
                    };
                    if ok && text.len() < limit {
                        text.push(c)
                    }
                }
            }
            _ => (),
        }
        if field == Field::Address && before != text.len() {
            self.expected = None;
        }
        self.feedback = None;
        None
    }
    pub(super) fn input(&mut self, msg: &Msg, size: Size) -> Task<Msg> {
        if self.working {
            return Task::none();
        }
        let action = match msg {
            Msg::Down(q) => self.hit(*q, size),
            Msg::Wheel(_, n) if self.confirm.is_none() => {
                self.page_by(n.signum() as isize, size);
                None
            }
            Msg::Key(k) => match k.as_ref() {
                K::Named(Named::Escape) if self.confirm.is_some() => Some(Action::Cancel),
                K::Named(Named::Escape) if self.field.is_some() => {
                    self.field = None;
                    self.focus = None;
                    self.name = self.state.name.clone();
                    None
                }
                K::Named(Named::Escape) if self.page != Page::Board => {
                    Some(Action::Page(Page::Board))
                }
                K::Named(Named::Escape | Named::F3) => Some(Action::Close),
                K::Named(Named::Tab) => {
                    self.step(size);
                    None
                }
                key if self.field.is_some() => self.type_in(key),
                K::Named(Named::Enter | Named::Space) => self.focus,
                K::Named(Named::PageDown) => Some(Action::Next),
                K::Named(Named::PageUp) => Some(Action::Prev),
                K::Character("1") => Some(Action::Page(Page::Board)),
                K::Character("2") => Some(Action::Page(Page::Add)),
                K::Character("3") => Some(Action::Page(Page::Share)),
                K::Character("4") => Some(Action::Page(Page::Access)),
                K::Character("t") if self.page == Page::Board => Some(if self.trends {
                    Action::Bars
                } else {
                    Action::Trends
                }),
                _ => None,
            },
            _ => None,
        };
        if let Some(action) = action.filter(|a| {
            self.controls(size)
                .iter()
                .any(|c| c.active && c.action == *a)
        }) {
            self.focus = if matches!(msg, Msg::Key(_)) {
                Some(action)
            } else {
                None
            };
            self.perform(action, size)
        } else {
            Task::none()
        }
    }
    fn edit(&mut self, op: impl FnOnce(&mut State) + Send + 'static) -> Task<Msg> {
        self.work(move |p| {
            p.change(|s| {
                op(s);
                Ok(Done::Saved("Saved"))
            })
        })
    }
    fn perform(&mut self, action: Action, size: Size) -> Task<Msg> {
        use Action::*;
        self.feedback = None;
        self.field = None;
        match action {
            Page(page) => self.change_page(page),
            Close => self.close(),
            Bars | Trends => self.trends = action == Trends,
            Sort(i) => {
                self.descending = if self.sort == Some(i) {
                    !self.descending
                } else {
                    i != 0
                };
                self.sort = Some(i);
                self.offset = 0;
            }
            Prev => self.page_by(-1, size),
            Next => self.page_by(1, size),
            Offer(i) => {
                let o = &self.offers[i];
                self.address = o.addr.to_string();
                self.expected = Some(o.host.id.clone());
                self.code = Zeroizing::default();
                self.focus = Some(Edit(Field::Code));
                self.field = Some(Field::Code);
            }
            Edit(field) => self.field = Some(field),
            Pair => {
                let Ok(addr) = lan::address(&self.address) else {
                    return Task::none();
                };
                let code = std::mem::take(&mut self.code);
                let expected = self.expected.clone();
                return self.work(move |p| {
                    let host = lan::pair(&p, addr, &code, expected.as_deref())?;
                    Ok(Done::Paired(host.name))
                });
            }
            SaveName => {
                let name = self.name.clone();
                return self.edit(move |s| s.name = name);
            }
            ToggleShare if self.running => {
                return self.work(|p| {
                    lan::stop(&p)?;
                    Ok(Done::Saved("Sharing is off"))
                })
            }
            ToggleShare => {
                if !self.state.background {
                    let Some(profile) = &self.profile else {
                        return Task::none();
                    };
                    match profile.lease("window") {
                        Ok(Some(file)) => self.window = Some(file),
                        _ => {
                            self.feedback = Some(Err("Sharing is in use by another window".into()));
                            return Task::none();
                        }
                    }
                }
                let gpu = self.gpu_allowed;
                return self.work(move |p| {
                    lan::start(&p, |s| {
                        if !gpu {
                            s.gpu = false;
                        }
                        Ok(())
                    })?;
                    Ok(Done::Saved(
                        "Sharing is on. Create a code to connect a viewer.",
                    ))
                });
            }
            Interval(i) => return self.edit(move |s| s.interval = i),
            Discover => return self.edit(|s| s.discoverable = !s.discoverable),
            Background => return self.edit(|s| s.background = !s.background),
            Login => {
                let on = !self.state.login;
                return self.work(move |p| {
                    lan::login(&p, on)?;
                    Ok(Done::Saved("Updated sign-in preference"))
                });
            }
            Tray => return self.edit(|s| s.tray = !s.tray),
            Issue => return self.work(|p| Ok(Done::Code(p.invite()?.id.clone()))),
            CancelCode => {
                self.reveal = None;
                return self.edit(|s| s.invitation = None);
            }
            Revoke(i) => {
                let v = &self.state.viewers[i];
                self.confirm = Some(Pending::Revoke(v.grant.id.clone(), v.name.clone()));
                self.focus = None;
            }
            Forget(i) => {
                let h = &self.state.machines[i].host;
                self.confirm = Some(Pending::Forget(h.id.clone(), h.name.clone()));
                self.focus = None;
            }
            Cancel => self.confirm = None,
            Confirm => match self.confirm.take() {
                Some(Pending::Forget(id, _)) => {
                    return self.work(move |p| {
                        p.forget(&id)?;
                        Ok(Done::Saved("Machine removed from this viewer"))
                    })
                }
                Some(Pending::Revoke(id, _)) => {
                    return self.work(move |p| {
                        p.revoke(&id)?;
                        Ok(Done::Saved("Viewer access revoked"))
                    })
                }
                None => (),
            },
        }
        Task::none()
    }
}
