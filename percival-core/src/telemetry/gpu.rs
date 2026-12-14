//! Una consulta PDH por sesión de muestreo. No se enumeran procesos ni se
//! cargan SDK del fabricante. La ausencia de WDDM/PDH no interrumpe CPU y RAM.
use std::collections::HashMap;
use std::mem::{size_of, size_of_val};
use std::time::{Duration, Instant};

use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W as Item,
    PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::core::{PCWSTR, w};

pub(super) struct Gpu {
    query: Option<Query>,
    retry: Instant,
}

impl Gpu {
    pub(super) fn start() -> Self {
        Self {
            query: Query::open(),
            retry: Instant::now() + Duration::from_secs(10),
        }
    }

    pub(super) fn sample(&mut self) -> Option<f32> {
        let value = self.query.as_mut().and_then(Query::sample);
        // Intentar recuperar un controlador reiniciado, sin abrir una consulta
        // en cada lectura en equipos sin proveedor de GPU.
        if value.is_none() && Instant::now() >= self.retry {
            *self = Self::start();
        }
        value
    }
}

struct Query {
    handle: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buffer: Vec<Item>,
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: Query es la única propietaria de la consulta y sus contadores.
        unsafe { PdhCloseQuery(self.handle) };
    }
}

impl Query {
    fn open() -> Option<Self> {
        let mut handle = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) } != 0 {
            return None;
        }
        let mut query = Self {
            handle,
            counter: PDH_HCOUNTER::default(),
            buffer: Vec::new(),
        };
        // La ruta inglesa también se resuelve en instalaciones localizadas.
        // El comodín conserva los motores que aparezcan tras la primera muestra.
        let status = unsafe {
            PdhAddEnglishCounterW(
                handle,
                w!(r"\GPU Engine(*)\Utilization Percentage"),
                0,
                &mut query.counter,
            )
        };
        if status != 0 {
            return None;
        }
        // Establecer la línea base para el contador de porcentaje.
        unsafe { PdhCollectQueryData(handle) };
        Some(query)
    }

    fn sample(&mut self) -> Option<f32> {
        if unsafe { PdhCollectQueryData(self.handle) } != 0 {
            return None;
        }
        // Reutilizar el búfer alineado. Si crece el conjunto de instancias,
        // PDH exige consultar de nuevo el tamaño con una longitud inicial de 0.
        for _ in 0..3 {
            let mut bytes = u32::try_from(size_of_val(self.buffer.as_slice())).ok()?;
            let mut count = 0;
            let dest = (bytes != 0).then_some(self.buffer.as_mut_ptr());
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut bytes,
                    &mut count,
                    dest,
                )
            };
            match status {
                0 => {
                    let rows = self.buffer.get(..count as usize)?;
                    return busiest(rows.iter().filter_map(read_item));
                }
                PDH_MORE_DATA if dest.is_some() => self.buffer.clear(),
                PDH_MORE_DATA if (1..=16 * 1024 * 1024).contains(&bytes) => {
                    self.buffer.resize(
                        (bytes as usize).div_ceil(size_of::<Item>()),
                        Item::default(),
                    );
                }
                _ => return None,
            }
        }
        None
    }
}

fn read_item(item: &Item) -> Option<(&[u16], f64)> {
    if item.szName.is_null()
        || !matches!(
            item.FmtValue.CStatus,
            PDH_CSTATUS_NEW_DATA | PDH_CSTATUS_VALID_DATA
        )
    {
        return None;
    }
    // SAFETY: PDH_FMT_DOUBLE seleccionó doubleValue. PDH devuelve nombres
    // UTF-16 terminados en cero en el mismo búfer, válido durante la reducción.
    unsafe { Some((item.szName.as_wide(), item.FmtValue.Anonymous.doubleValue)) }
}

fn busiest<'a>(samples: impl Iterator<Item = (&'a [u16], f64)>) -> Option<f32> {
    let mut engines = HashMap::new();
    for (name, percent) in samples {
        if !percent.is_finite() || percent < 0.0 {
            continue;
        }
        // pid_<PID>_luid_<alto>_<bajo>_phys_<adaptador>_eng_<motor>_engtype_<tipo>
        // Los sufijos y el PID no identifican al motor físico. No combinar
        // motores homónimos de dos GPU, ni sumar motores que trabajan en paralelo.
        let mut fields = name.split(|&c| c == u16::from(b'_'));
        let (Some(hi), Some(lo), Some(physical), Some(engine)) =
            (fields.nth(3), fields.next(), fields.nth(1), fields.nth(1))
        else {
            continue;
        };
        *engines.entry((hi, lo, physical, engine)).or_insert(0.0) += percent;
    }
    engines
        .into_values()
        .reduce(f64::max)
        .map(|n| n.min(100.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_processes_per_engine_then_picks_the_busiest_across_adapters() {
        let names = [
            "pid_10_luid_0x00_0x01_phys_0_eng_2_engtype_3D",
            "pid_20_luid_0x00_0x01_phys_0_eng_2_engtype_3D#1",
            "pid_10_luid_0x00_0x01_phys_0_eng_3_engtype_Copy",
            "pid_10_luid_0x00_0x02_phys_0_eng_2_engtype_3D",
            "pid_10_luid_0x00_0x01_phys_1_eng_2_engtype_3D",
        ]
        .map(|s| s.encode_utf16().collect::<Vec<_>>());
        let measure = |values: [f64; 5]| busiest(names.iter().map(Vec::as_slice).zip(values));
        assert_eq!(measure([12.0, 45.0, 53.0, 50.0, 3.0]), Some(57.0));
        assert_eq!(measure([65.0, 36.0, 5.0, 80.0, 0.0]), Some(100.0));
        assert_eq!(
            measure([0.0, f64::NAN, -1.0, f64::INFINITY, 0.0]),
            Some(0.0)
        );
        assert_eq!(measure([f64::NAN; 5]), None);
        assert_eq!(busiest(std::iter::once((&[][..], 50.0))), None);
    }
}
