//! Keyboard access to the same rows, sort order, layout slots and history
//! ranges used by pointer input. Keep process focus tied to a full identity.
use super::*;
use iced::keyboard::{key::Named, Key as K};

impl App {
    pub(super) fn row_start(&self, rows: &[usize], at: u64) -> usize {
        let page = self.page().max(1);
        let start = self.offset.min(rows.len().saturating_sub(page));
        if !self.keyboard_row {
            return start;
        }
        let sample = self.log.get(at);
        let pos = rows
            .iter()
            .position(|&i| Some(sample.tasks[i].key) == self.selected);
        pos.map_or(start, |i| start.clamp((i + 1).saturating_sub(page), i))
    }

    fn focus_row(&mut self, key: Key, rows: &[usize]) {
        self.preview_history = false;
        self.suppress_hover = true;
        self.select(Some(key));
        self.keyboard_row = true;
        self.offset = self.row_start(rows, self.held());
    }

    pub(super) fn accept_filter(&mut self, key: Key) {
        self.filter = None;
        let rows = self.rows_at(self.held());
        self.focus_row(key, &rows);
    }

    pub(super) fn sort_column(&mut self, column: usize) {
        self.desc = if self.sort == column {
            !self.desc
        } else {
            column != 0
        };
        self.sort = column;
        self.offset = 0;
    }

    pub(super) fn navigate(&mut self, key: K<&str>) -> bool {
        if self.mini {
            return false;
        }
        if self.edit {
            return self.arrange_key(key);
        }
        if self.filter.is_none()
            && self.recorder
            && self.replay.is_none()
            && key == K::Character("y")
        {
            let i = history::WINDOWS
                .iter()
                .position(|w| *w == self.log.span)
                .unwrap_or(0);
            self.recorder_range((i + 1) % history::WINDOWS.len());
            return true;
        }
        if self.detail.is_some() || self.drawer().is_some() {
            return false;
        }
        if self.filter.is_none() && matches!(key, K::Character("s" | "v")) {
            let column = if key == K::Character("s") {
                (self.sort + 1) % 4
            } else {
                self.sort
            };
            self.sort_column(column);
            self.suppress_hover = true;
            self.preview_history = false;
            return true;
        }
        let K::Named(action) = key else { return false };
        if action == Named::Enter && self.filter.is_some() {
            let rows = self.rows_at(self.held());
            let s = self.log.get(self.held());
            let target = rows
                .iter()
                .find(|&&i| Some(s.tasks[i].key) == self.selected)
                .or_else(|| rows.first());
            if let Some(&i) = target {
                self.accept_filter(s.tasks[i].key);
            }
            return true;
        }
        if !matches!(
            action,
            Named::ArrowUp
                | Named::ArrowDown
                | Named::Home
                | Named::End
                | Named::PageUp
                | Named::PageDown
        ) {
            return false;
        }
        let at = self.held();
        let rows = self.rows_at(at);
        if rows.is_empty() {
            return true;
        }
        let s = self.log.get(at);
        let position = rows
            .iter()
            .position(|&i| Some(s.tasks[i].key) == self.selected);
        let start = self.row_start(&rows, at);
        let page = self.page().max(1);
        let last = rows.len() - 1;
        let i = match action {
            Named::ArrowUp => position.map_or(start + page - 1, |i| i.saturating_sub(1)),
            Named::ArrowDown => position.map_or(start, |i| i + 1),
            Named::Home => 0,
            Named::End => last,
            Named::PageUp => position.unwrap_or(start).saturating_sub(page),
            Named::PageDown => position.unwrap_or(start) + page,
            _ => return false,
        }
        .min(last);
        self.focus_row(s.tasks[rows[i]].key, &rows);
        true
    }

    fn arrange_key(&mut self, key: K<&str>) -> bool {
        let delta = match key {
            K::Named(Named::Tab) => {
                self.layout_focus = Some(self.layout_focus.map_or(0, |i| (i + 1) % 8));
                return true;
            }
            K::Named(Named::Backspace) => {
                let _ = self.update(Msg::Reset);
                return true;
            }
            K::Named(Named::ArrowLeft | Named::ArrowUp) => -1,
            K::Named(Named::ArrowRight | Named::ArrowDown) => 1,
            _ => return false,
        };
        let i = self.layout_focus.unwrap_or(0);
        self.drag = None;
        self.layout_focus = Some(match i {
            0..=3 => {
                let j = i.saturating_add_signed(delta).min(3);
                self.tiles.swap(i, j);
                j
            }
            4..=6 => {
                let j = i.saturating_add_signed(delta).clamp(4, 6);
                self.cards.swap(i - 4, j - 4);
                j
            }
            _ => {
                self.split = (self.split + delta as f32 * 5.).clamp(MIN_SPLIT, MAX_SPLIT);
                7
            }
        });
        true
    }

    pub(super) fn draw_layout_focus(&self, f: &mut Frame) {
        if let Some(i) = self.layout_focus.filter(|_| self.edit) {
            let b = match i {
                0..=3 => self.tile(i),
                4..=6 => self.card(i - 4),
                _ => r(self.rail() - 4., TOP, 8., self.base_y() - TOP),
            };
            f.stroke(
                &shape(b, 7.),
                Stroke::default().with_width(2.).with_color(c(CY, 1.)),
            );
        }
    }
}
