use sysinfo::Components;

#[derive(Debug, Clone)]
pub struct SensorInfo {
    pub id: String,
    pub label: String,
    pub temperature: Option<f32>,
    pub critical: Option<f32>,
}

pub struct SensorMetrics {
    pub components: Vec<SensorInfo>,
    components_handle: Components,
    #[cfg(windows)]
    zones: Option<super::pdh::Query>,
}

impl std::fmt::Debug for SensorMetrics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SensorMetrics")
            .field("components", &self.components)
            .finish()
    }
}

impl SensorMetrics {
    pub fn hottest(&self, keys: &[&str]) -> Option<f32> {
        self.components
            .iter()
            .filter(|s| keys.iter().any(|k| s.label.to_lowercase().contains(k)))
            .filter_map(|s| s.temperature)
            .filter(|t| (0.0..=130.).contains(t))
            .max_by(f32::total_cmp)
    }

    pub fn cpu_temperature(&self) -> Option<f32> {
        self.hottest(&["cpu", "processor", "package id", "pacc mtr", "eacc mtr"])
    }

    pub fn new() -> Self {
        let components_handle = Components::new_with_refreshed_list();
        let mut metrics = Self {
            components: Vec::new(),
            components_handle,
            #[cfg(windows)]
            zones: super::pdh::Query::open(&[r"\Thermal Zone Information(*)\Temperature"]),
        };
        metrics.sync_components();
        metrics
    }

    pub fn update(&mut self) {
        self.components_handle.refresh(true);
        self.sync_components();
    }

    fn sync_components(&mut self) {
        self.components = self
            .components_handle
            .iter()
            .map(|component| SensorInfo {
                id: String::new(),
                label: component.label().to_string(),
                temperature: finite_temperature(component.temperature()),
                critical: finite_temperature(component.critical()),
            })
            .collect();
        #[cfg(windows)]
        if let Some(query) = &mut self.zones {
            if query.sample() {
                for (zone, kelvin) in query.values(0) {
                    let celsius = (kelvin - 273.15) as f32;
                    if (0. ..=150.).contains(&celsius) {
                        self.components.push(SensorInfo {
                            id: String::new(),
                            label: format!("ACPI zone {zone}"),
                            temperature: Some(celsius),
                            critical: None,
                        });
                    }
                }
            }
        }
        assign_ids(&mut self.components);
        self.components.sort_by(|a, b| {
            b.temperature
                .partial_cmp(&a.temperature)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
}

// Use provider order before sorting by temperature. Equal labels must
// never share an alert timer, even when the hottest sensor changes.
fn assign_ids(components: &mut [SensorInfo]) {
    let mut counts = std::collections::HashMap::new();
    for c in components {
        let ordinal = counts.entry(c.label.as_str()).or_insert(0);
        *ordinal += 1;
        c.id = format!("{}:{ordinal}", c.label);
    }
}

fn finite_temperature(temperature: Option<f32>) -> Option<f32> {
    temperature.filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::finite_temperature;

    #[test]
    fn finite_temperature_drops_nan_values() {
        assert_eq!(finite_temperature(Some(f32::NAN)), None);
        assert_eq!(finite_temperature(Some(42.0)), Some(42.0));
    }
}

#[test]
fn identical_sensor_labels_have_independent_alert_keys() {
    let mut sensors = vec![
        SensorInfo {
            id: String::new(),
            label: "Package".into(),
            temperature: Some(35.),
            critical: None
        };
        2
    ];
    sensors[0].temperature = Some(90.);
    assign_ids(&mut sensors);
    assert_ne!(sensors[0].id, sensors[1].id);
}
