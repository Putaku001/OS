//! Muestreo agregado del host. El orquestador controla el reloj y la activación.

mod display;
mod gpu;

use std::time::Duration;

use anyhow::{Context, Result, ensure};
use sysinfo::{MemoryRefreshKind, System};

pub(crate) const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

use crate::Metrics;

impl Metrics {
    fn validate(&self) -> Result<()> {
        ensure!(self.logical_cpus > 0, "No se detectaron CPU lógicas");
        ensure!(
            (0.0..=100.0).contains(&self.cpu_percent),
            "Porcentaje de CPU inválido ({})",
            self.cpu_percent
        );
        ensure!(
            self.total_memory_bytes > 0 && self.used_memory_bytes <= self.total_memory_bytes,
            "Lectura de RAM inválida ({} de {} bytes)",
            self.used_memory_bytes,
            self.total_memory_bytes
        );
        Ok(())
    }
}

pub(crate) struct Sampler {
    system: System,
    gpu: gpu::Gpu,
}

impl Sampler {
    /// Cada activación toma una referencia nueva para excluir el tiempo en pausa.
    pub(crate) fn start() -> Result<Self> {
        let mut system = System::new().context("No se pudo iniciar la telemetría del host")?;
        system.refresh_cpu_usage();
        Ok(Self {
            system,
            gpu: gpu::Gpu::start(),
        })
    }

    /// El llamador espera SAMPLE_INTERVAL entre lecturas, incluida la primera.
    pub(crate) fn sample(&mut self) -> Result<Metrics> {
        self.system.refresh_cpu_usage();
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        let metrics = Metrics {
            gpu_percent: self.gpu.sample(),
            fps: None,
            refresh_hz: display::refresh_hz(),
            cpu_percent: self.system.global_cpu_usage(),
            used_memory_bytes: self.system.used_memory(),
            total_memory_bytes: self.system.total_memory(),
            logical_cpus: self
                .system
                .cpus()
                .len()
                .try_into()
                .context("Demasiadas CPU lógicas")?,
        };
        metrics.validate()?;
        Ok(metrics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_idle_and_saturated_hosts_and_rejects_invalid_counters() {
        let mut metrics = Metrics {
            gpu_percent: None,
            fps: None,
            refresh_hz: None,
            cpu_percent: 0.0,
            used_memory_bytes: 0,
            total_memory_bytes: 1 << 34,
            logical_cpus: 8,
        };
        assert!(metrics.validate().is_ok());
        metrics.cpu_percent = 100.0;
        metrics.used_memory_bytes = metrics.total_memory_bytes;
        assert!(metrics.validate().is_ok());
        for cpu_percent in [f32::NAN, f32::INFINITY, -1.0, 101.0] {
            assert!(
                Metrics {
                    cpu_percent,
                    ..metrics
                }
                .validate()
                .is_err()
            );
        }
        metrics.used_memory_bytes += 1;
        assert!(metrics.validate().is_err());
        metrics.used_memory_bytes = 0;
        metrics.total_memory_bytes = 0;
        assert!(metrics.validate().is_err());
    }

    #[test]
    fn sampling_never_loads_processes() -> Result<()> {
        assert!(SAMPLE_INTERVAL >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let mut sampler = Sampler::start()?;
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let metrics = sampler.sample()?;
        if let Some(gpu) = metrics.gpu_percent {
            assert!((0.0..=100.0).contains(&gpu));
        }
        if let Some(hz) = metrics.refresh_hz {
            assert!(hz.is_finite() && hz > 1.0);
        }
        assert_eq!(metrics.fps, None);
        assert!(sampler.system.processes().is_empty());
        Ok(())
    }
}
