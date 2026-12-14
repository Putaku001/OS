//! Memoria paginada de Windows. Cabecera de 8 bytes y un único documento JSON.
use crate::Snapshot;
use crate::ipc::{Names, owned, raw};
use anyhow::{Context, Result, bail, ensure};
use std::os::windows::io::OwnedHandle;
use std::ptr;
use windows::Win32::Foundation::{WAIT_ABANDONED, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Memory::{
    FILE_MAP, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW,
    UnmapViewOfFile,
};
use windows::Win32::System::Threading::{
    MUTEX_MODIFY_STATE, OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
};
#[cfg(feature = "daemon")]
use windows::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::{
        Memory::{CreateFileMappingW, FILE_MAP_WRITE, PAGE_READWRITE},
        Threading::CreateMutexW,
    },
};

const CAPACITY: usize = 4096;
const MAGIC: [u8; 4] = *b"PCV1";
const HEADER: usize = 8;

struct View(MEMORY_MAPPED_VIEW_ADDRESS);

impl View {
    fn map(file: &OwnedHandle, access: FILE_MAP) -> Result<Self> {
        let view = unsafe { MapViewOfFile(raw(file), access, 0, 0, CAPACITY) };
        if view.Value.is_null() {
            return Err(windows::core::Error::from_thread()).context("MapViewOfFile");
        }
        Ok(Self(view))
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: solo se construye tras MapViewOfFile y esta vista tiene un único dueño.
        let _ = unsafe { UnmapViewOfFile(self.0) };
    }
}

struct Lock<'a>(&'a OwnedHandle);

impl Drop for Lock<'_> {
    fn drop(&mut self) {
        let _ = unsafe { ReleaseMutex(raw(self.0)) };
    }
}

fn lock(mutex: &OwnedHandle, writing: bool) -> Result<Lock<'_>> {
    match unsafe { WaitForSingleObject(raw(mutex), 500) } {
        WAIT_OBJECT_0 => Ok(Lock(mutex)),
        WAIT_ABANDONED => {
            // Windows ya nos ha transferido el mutex. Debemos soltarlo también en error.
            let guard = Lock(mutex);
            ensure!(writing, "Publicación interrumpida. Vuelve a leer el estado");
            Ok(guard)
        }
        WAIT_FAILED => Err(windows::core::Error::from_thread()).context("Mutex de telemetría"),
        WAIT_TIMEOUT => bail!("La memoria compartida está ocupada"),
        n => bail!("Resultado inesperado del mutex {n:?}"),
    }
}

#[cfg(feature = "daemon")]
pub(crate) struct Publisher {
    file: OwnedHandle,
    mutex: OwnedHandle,
}

#[cfg(feature = "daemon")]
impl Publisher {
    pub(crate) fn create(names: &Names) -> Result<Self> {
        let mutex = owned(unsafe { CreateMutexW(None, false, &names.key("lock")) }?);
        let file = owned(unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                CAPACITY as u32,
                &names.key("state"),
            )
        }?);
        Ok(Self { file, mutex })
    }

    pub(crate) fn write(&self, snapshot: &Snapshot) -> Result<()> {
        let payload = serde_json::to_vec(snapshot)?;
        ensure!(
            payload.len() <= CAPACITY - HEADER,
            "Estado de telemetría demasiado grande"
        );
        let mut page = [0u8; CAPACITY];
        page[..4].copy_from_slice(&MAGIC);
        page[4..HEADER].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        page[HEADER..HEADER + payload.len()].copy_from_slice(&payload);
        let view = View::map(&self.file, FILE_MAP_WRITE)?;
        let _lock = lock(&self.mutex, true)?;
        // SAFETY: ambos búferes son independientes, de CAPACITY bytes, bajo el mutex.
        unsafe { ptr::copy_nonoverlapping(page.as_ptr(), view.0.Value.cast(), CAPACITY) };
        Ok(())
    }
}

pub(crate) fn read(names: &Names) -> Result<Snapshot> {
    let file = owned(unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, &names.key("state")) }?);
    let mutex = owned(unsafe {
        OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE,
            false,
            &names.key("lock"),
        )
    }?);
    let view = View::map(&file, FILE_MAP_READ)?;
    let mut page = [0u8; CAPACITY];
    {
        let _lock = lock(&mutex, false)?;
        // SAFETY: copia acotada desde una vista de lectura del mismo tamaño.
        unsafe { ptr::copy_nonoverlapping(view.0.Value.cast(), page.as_mut_ptr(), CAPACITY) };
    }
    decode(&page)
}

fn decode(page: &[u8; CAPACITY]) -> Result<Snapshot> {
    ensure!(page[..4] == MAGIC, "No hay un estado PCV1 inicializado");
    let size = u32::from_le_bytes(page[4..HEADER].try_into()?) as usize;
    ensure!(
        (1..=CAPACITY - HEADER).contains(&size),
        "Longitud de estado no válida"
    );
    serde_json::from_slice(&page[HEADER..HEADER + size]).context("Estado PCV1 inválido")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_pages_are_rejected_before_deserialization() {
        let mut page = [0u8; CAPACITY];
        assert!(decode(&page).is_err());
        page[..4].copy_from_slice(&MAGIC);
        for size in [0, u32::MAX, CAPACITY as u32, 1] {
            page[4..8].copy_from_slice(&size.to_le_bytes());
            assert!(decode(&page).is_err());
        }
    }
}
