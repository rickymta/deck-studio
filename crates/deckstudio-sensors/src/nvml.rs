//! NVIDIA GPU stats via NVML, loaded at runtime (no link-time dependency).

use deckstudio_core::protocol::GpuStats;
use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};

/// Handle to the first NVIDIA GPU. Every query error maps to `None`.
pub struct NvmlGpu {
    nvml: Nvml,
}

impl NvmlGpu {
    /// `None` when the NVML shared library or a driver is not available
    /// (logged once at debug level).
    pub fn new() -> Option<Self> {
        match Nvml::init() {
            Ok(nvml) => match nvml.device_count() {
                Ok(n) if n > 0 => Some(Self { nvml }),
                Ok(_) => {
                    tracing::debug!("NVML loaded but no GPU present; gpu stats disabled");
                    None
                }
                Err(e) => {
                    tracing::debug!("NVML device count failed: {e}; gpu stats disabled");
                    None
                }
            },
            Err(e) => {
                tracing::debug!("NVML unavailable: {e}; gpu stats disabled");
                None
            }
        }
    }

    pub fn sample(&self) -> Option<GpuStats> {
        let dev = self.nvml.device_by_index(0).ok()?;
        let mem = dev.memory_info().ok();
        Some(GpuStats {
            name: dev.name().unwrap_or_else(|_| "NVIDIA GPU".to_string()),
            load_pct: dev.utilization_rates().ok().map(|u| u.gpu as f32),
            temp_c: dev
                .temperature(TemperatureSensor::Gpu)
                .ok()
                .map(|t| t as f32),
            hotspot_c: None,
            power_w: dev.power_usage().ok().map(|mw| mw as f32 / 1000.0),
            vram_used_mb: mem.as_ref().map(|m| m.used / 1_048_576),
            vram_total_mb: mem.as_ref().map(|m| m.total / 1_048_576),
            clock_mhz: dev.clock_info(Clock::Graphics).ok(),
        })
    }
}
