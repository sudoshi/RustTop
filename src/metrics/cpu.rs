use sysinfo::System;

#[derive(Debug, Clone)]
pub struct CpuMetrics {
    pub global_usage: f32,
    pub per_core_usage: Vec<f32>,
    pub core_count: usize,
    pub brand: String,
    pub frequency_mhz: u64,
}

impl CpuMetrics {
    pub fn new() -> Self {
        Self {
            global_usage: 0.0,
            per_core_usage: Vec::new(),
            core_count: 0,
            brand: String::new(),
            frequency_mhz: 0,
        }
    }

    pub fn update(&mut self, sys: &System) {
        let cpus = sys.cpus();
        self.core_count = cpus.len();
        self.global_usage = sys.global_cpu_usage();

        if !cpus.is_empty() {
            self.brand = cpus[0].brand().to_string();
            self.frequency_mhz = cpus[0].frequency();
        }

        self.per_core_usage = cpus.iter().map(|cpu| cpu.cpu_usage()).collect();
    }
}
