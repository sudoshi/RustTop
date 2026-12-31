//! Attribute helpers to a parent only when both identities are present.
//! This is a process tree, not a guess based on executable names.
use super::{compare, live::Process, Key, Sample};
use std::{collections::BTreeMap, sync::Arc};

pub(super) fn parent_key(child: Key, parent: Key) -> Option<Key> {
    (parent.0 != 0 && parent.0 != child.0 && parent.1 != 0 && parent.1 <= child.1).then_some(parent)
}

pub(super) fn parent<'a>(s: &'a Sample, task: &Process) -> Option<&'a Process> {
    s.find(parent_key(task.key, task.parent?)?)
}

fn boundary(p: &Process) -> bool {
    p.key.0 <= 1
        || [
            "launchd",
            "systemd",
            "init",
            "explorer.exe",
            "services.exe",
            "wininit.exe",
            "userinit.exe",
            "loginwindow",
            "gnome-shell",
            "plasmashell",
            "sway",
            "hyprland",
            "i3",
            "xfce4-panel",
            "cinnamon",
            "mate-panel",
            "lxqt-panel",
        ]
        .iter()
        .any(|name| p.name.eq_ignore_ascii_case(name))
}

fn root(s: &Sample, task: &Process) -> Key {
    let mut p = task;
    // Bad ancestry or a cycle must never hide a process or hang the UI.
    for _ in 0..64 {
        let Some(up) = parent(s, p).filter(|p| !boundary(p)) else {
            return p.key;
        };
        if up.key == task.key {
            break;
        }
        p = up;
    }
    task.key
}

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub key: Key,
    pub name: Arc<str>,
    pub value: Option<f64>,
    pub members: usize,
    pub indented: bool,
    pub container: bool,
    pub partial: bool,
    pub state: Option<&'static str>,
}
impl Row {
    pub fn task(p: &Process, value: Option<f64>) -> Self {
        Self {
            key: p.key,
            name: p.name.clone(),
            value,
            members: 1,
            indented: false,
            container: false,
            partial: false,
            state: None,
        }
    }
    pub fn group(&self) -> bool {
        self.container || self.members > 1
    }
    pub fn id(&self) -> (bool, Key) {
        (self.group(), self.key)
    }
}
fn order(a: &Row, b: &Row) -> std::cmp::Ordering {
    b.value
        .unwrap_or(-1.)
        .total_cmp(&a.value.unwrap_or(-1.))
        .then(a.key.cmp(&b.key))
}

/// Return only measured rates. A family's total is a lower bound if any of
/// its members lacks a counter. This is not a claim of exclusive memory use.
pub(super) fn ranked(s: &Sample, metric: usize, grouped: bool, expanded: Option<Key>) -> Vec<Row> {
    rank(s, metric, grouped, false, expanded)
}

pub(super) fn containers(s: &Sample, metric: usize, expanded: Option<Key>) -> Vec<Row> {
    rank(s, metric, true, true, expanded)
}

fn rank(
    s: &Sample,
    metric: usize,
    grouped: bool,
    containers: bool,
    expanded: Option<Key>,
) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut helpers = Vec::new();
    let mut roots = BTreeMap::<Key, usize>::new();
    for p in &s.tasks {
        let value = compare::value(s, p.key, metric);
        if !grouped {
            if value.is_some() {
                rows.push(Row::task(p, value));
            }
            continue;
        }
        // Group headers have no process identity. A singleton container
        // must still expand to a real, separately selectable member.
        let root = if containers {
            let Some(alias) = p.container else { continue };
            (0, u64::from(alias))
        } else {
            root(s, p)
        };
        let i = *roots.entry(root).or_insert_with(|| {
            let mut row = Row::task(s.find(root).unwrap_or(p), None);
            if containers {
                row.key = root;
                row.container = true;
                row.name = format!("Container {}", root.1).into();
            }
            row.members = 0;
            rows.push(row);
            rows.len() - 1
        });
        let r = &mut rows[i];
        r.members += 1;
        if let Some(v) = value {
            *r.value.get_or_insert(0.) += v;
        } else {
            r.partial = true;
        }
        if Some(root) == expanded {
            let mut member = Row::task(p, value);
            member.indented = true;
            helpers.push(member);
        }
    }
    rows.retain(|r| r.value.is_some());
    rows.sort_unstable_by(order);
    if let Some(i) = rows
        .iter()
        .position(|r| Some(r.key) == expanded && r.group())
    {
        helpers.sort_unstable_by(|x, y| {
            (Some(x.key) != expanded)
                .cmp(&(Some(y.key) != expanded))
                .then_with(|| order(x, y))
        });
        rows.splice(i + 1..i + 1, helpers);
    }
    rows
}
