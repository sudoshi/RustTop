use std::cmp::Ordering;

use sysinfo::System;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortField {
    Pid,
    Name,
    Cpu,
    Memory,
    Status,
}

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory: u64,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct ProcessMetrics {
    pub processes: Vec<ProcessInfo>,
    pub total_count: usize,
    pub running_count: usize,
    pub sleeping_count: usize,
    pub sort_field: SortField,
    pub sort_ascending: bool,
}

impl ProcessMetrics {
    pub fn new(sort_field: SortField, sort_ascending: bool) -> Self {
        Self {
            processes: Vec::new(),
            total_count: 0,
            running_count: 0,
            sleeping_count: 0,
            sort_field,
            sort_ascending,
        }
    }

    pub fn update(&mut self, sys: &System) {
        self.processes = sys
            .processes()
            .iter()
            .map(|(pid, proc_info)| {
                let status_str = format!("{:?}", proc_info.status());
                ProcessInfo {
                    pid: pid.as_u32(),
                    name: proc_info.name().to_string_lossy().to_string(),
                    cpu_usage: proc_info.cpu_usage(),
                    memory: proc_info.memory(),
                    status: status_str,
                }
            })
            .collect();

        self.total_count = self.processes.len();
        self.running_count = self
            .processes
            .iter()
            .filter(|p| p.status.contains("Run"))
            .count();
        self.sleeping_count = self
            .processes
            .iter()
            .filter(|p| p.status.contains("Sleep"))
            .count();

        self.sort_processes();
    }

    fn sort_processes(&mut self) {
        let ascending = self.sort_ascending;
        let field = self.sort_field.clone();
        self.processes
            .sort_by(|a, b| compare_processes(a, b, &field, ascending));
    }
}

fn compare_processes(
    a: &ProcessInfo,
    b: &ProcessInfo,
    field: &SortField,
    ascending: bool,
) -> Ordering {
    let ordering = match field {
        SortField::Pid => a.pid.cmp(&b.pid),
        SortField::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        SortField::Cpu => a
            .cpu_usage
            .partial_cmp(&b.cpu_usage)
            .unwrap_or(Ordering::Equal),
        SortField::Memory => a.memory.cmp(&b.memory),
        SortField::Status => a.status.cmp(&b.status),
    };

    if ascending {
        ordering
    } else {
        ordering.reverse()
    }
}

#[cfg(test)]
mod tests {
    use super::{ProcessInfo, ProcessMetrics, SortField};

    #[test]
    fn sorting_honors_field_and_direction() {
        for (field, ascending, expected) in [
            (SortField::Pid, true, [1, 2, 3]),
            (SortField::Cpu, false, [2, 3, 1]),
            (SortField::Name, true, [3, 1, 2]),
        ] {
            let mut metrics = ProcessMetrics::new(field, ascending);
            metrics.processes = vec![
                process(3, "alpha", 20.0),
                process(1, "Beta", 10.0),
                process(2, "gamma", 30.0),
            ];

            metrics.sort_processes();

            let pids: Vec<u32> = metrics.processes.iter().map(|p| p.pid).collect();
            assert_eq!(pids, expected);
        }
    }

    fn process(pid: u32, name: &str, cpu_usage: f32) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.to_string(),
            cpu_usage,
            memory: 0,
            status: "Run".to_string(),
        }
    }
}
