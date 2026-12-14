use super::*;
use std::time::{Duration, Instant};
use windows::{
    core::{GUID, PCWSTR, PROPVARIANT},
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
    },
};

struct Session;
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

pub(super) fn run(path: &Path, shared: &Shared, ctx: &Context) -> Result<(), String> {
    if !path.is_file() {
        return Err("No se encontró el archivo del fondo.".into());
    }
    unsafe {
        decode(path, shared, ctx)
            .map_err(|error| format!("No se pudo reproducir el vídeo: {error}"))
    }
}

unsafe fn decode(path: &Path, shared: &Shared, ctx: &Context) -> windows::core::Result<()> {
    CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    if let Err(error) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
        CoUninitialize();
        return Err(error);
    }
    let _session = Session;
    let mut attributes = None;
    MFCreateAttributes(&mut attributes, 3)?;
    let attributes = attributes.unwrap();
    attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
    attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
    let url = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let reader = MFCreateSourceReaderFromURL(PCWSTR(url.as_ptr()), &attributes)?;
    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
    reader.SetStreamSelection(stream, true)?;
    let output = MFCreateMediaType()?;
    output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
    if let Some([max_width, max_height]) = shared.preview_size {
        let source = reader.GetNativeMediaType(stream, 0)?;
        let dimensions = source.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (width, height) = ((dimensions >> 32) as u32, dimensions as u32);
        let scale = (max_width as f64 / width.max(1) as f64)
            .min(max_height as f64 / height.max(1) as f64)
            .min(1.0);
        // The source reader scales gallery frames before CPU readback/upload.
        let width = ((width as f64 * scale).round() as u32).max(2) & !1;
        let height = ((height as f64 * scale).round() as u32).max(2) & !1;
        output.SetUINT64(&MF_MT_FRAME_SIZE, ((width as u64) << 32) | height as u64)?;
    }
    reader.SetCurrentMediaType(stream, None, &output)?;
    let mut clock: Option<(Instant, i64)> = None;
    #[cfg(debug_assertions)]
    let mut decoded = 0u64;
    #[cfg(debug_assertions)]
    let measured = Instant::now();
    while !shared.stopped.load(Ordering::Acquire) {
        let mut paused_at = None;
        while shared
            .controls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .paused
            && !shared.stopped.load(Ordering::Acquire)
        {
            paused_at.get_or_insert_with(Instant::now);
            std::thread::sleep(Duration::from_millis(8));
        }
        if let (Some(paused), Some((start, _))) = (paused_at, clock.as_mut()) {
            *start += paused.elapsed();
        }
        if shared.stopped.load(Ordering::Acquire) {
            break;
        }
        let (mut flags, mut timestamp, mut sample) = (0, 0, None);
        reader.ReadSample(
            stream,
            0,
            None,
            Some(&mut flags),
            Some(&mut timestamp),
            Some(&mut sample),
        )?;
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64))?;
            clock = None;
            continue;
        }
        let Some(sample) = sample else {
            continue;
        };
        let (start, first) = *clock.get_or_insert((Instant::now(), timestamp));
        let due = start + Duration::from_nanos(timestamp.saturating_sub(first).max(0) as u64 * 100);
        while Instant::now() < due && !shared.stopped.load(Ordering::Acquire) {
            std::thread::sleep((due - Instant::now().min(due)).min(Duration::from_millis(2)));
        }
        let media = reader.GetCurrentMediaType(stream)?;
        let dimensions = media.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (width, height) = ((dimensions >> 32) as usize, dimensions as u32 as usize);
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut pointer, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut pointer, None, Some(&mut length))?;
        let stride = media
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .unwrap_or((width * 4) as u32) as i32;
        let pitch = stride.unsigned_abs() as usize;
        let image =
            if width > 0 && height > 0 && pitch >= width * 4 && (length as usize) >= pitch * height
            {
                let bytes = std::slice::from_raw_parts(pointer, length as usize);
                let mut pixels = Vec::with_capacity(width * height);
                for y in 0..height {
                    let row = if stride < 0 { height - 1 - y } else { y };
                    for bgr in bytes[row * pitch..row * pitch + width * 4].chunks_exact(4) {
                        pixels.push(eframe::egui::Color32::from_rgb(bgr[2], bgr[1], bgr[0]));
                    }
                }
                Some(ColorImage {
                    size: [width, height],
                    pixels,
                })
            } else {
                None
            };
        buffer.Unlock()?;
        if let Some(image) = image {
            publish(shared, ctx, Ok(image));
            #[cfg(debug_assertions)]
            {
                decoded += 1;
            }
        }
    }
    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg.starts_with("--mbs-wallpaper-check=")) {
        eprintln!(
            "MBS_NATIVE_VIDEO frames={decoded} elapsed={:.3} decode_fps={:.2}",
            measured.elapsed().as_secs_f64(),
            decoded as f64 / measured.elapsed().as_secs_f64()
        );
    }
    Ok(())
}
