//! Reads the newest screen picture back from the GPU for the Record page's preview, scaled to
//! [`crate::look::SIZE`] on the GPU first, so only about 350 KB a picture crosses to the CPU.
use super::record::frames::{self, CameraFrame, ScreenFrame};
use super::record::gpu::{self, Converter, Gpu};
use crate::look::SIZE;
use ::windows::core::Result;
use ::windows::Win32::Graphics::Direct3D11::*;
use ::windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};
use std::sync::{Arc, Mutex, PoisonError};

struct Reader {
    converter: Converter,
    staging: ID3D11Texture2D,
}

// SAFETY: the textures live on the shared, multithread-protected device.
unsafe impl Send for Reader {}

static READER: Mutex<Option<Reader>> = Mutex::new(None);

/// The mailbox's sequence, the screen as packed NV12 at `SIZE`, and the camera.
pub fn latest() -> (u64, Option<Vec<u8>>, Option<Arc<CameraFrame>>) {
    let (sequence, screen, camera) = frames::snapshot();
    let screen = screen.and_then(|frame| read(&frame).ok());
    (sequence, screen, camera)
}

fn read(frame: &ScreenFrame) -> Result<Vec<u8>> {
    let gpu = gpu::shared().map_err(|_| ::windows::core::Error::empty())?;
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { frame.texture.GetDesc(&mut desc) };
    let source = (desc.Width, desc.Height);
    let mut reader = READER.lock().unwrap_or_else(PoisonError::into_inner);
    if reader
        .as_ref()
        .is_none_or(|r| r.converter.source_size() != source)
    {
        *reader = Some(Reader {
            converter: Converter::new(&gpu, source, SIZE, 30)?,
            staging: staging(&gpu)?,
        });
    }
    let reader = reader.as_mut().expect("made above");
    let scaled = reader.converter.convert(&frame.texture, frame.content)?;
    let (width, height) = (SIZE.0 as usize, SIZE.1 as usize);
    let mut packed = vec![0u8; width * (height + height / 2)];
    unsafe {
        gpu.context.CopyResource(&reader.staging, &scaled);
        drop(scaled);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        gpu.context
            .Map(&reader.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let pitch = mapped.RowPitch as usize;
        let base = mapped.pData as *const u8;
        // Y rows, then the interleaved UV rows, each at the mapped pitch.
        for row in 0..height + height / 2 {
            std::ptr::copy_nonoverlapping(
                base.add(row * pitch),
                packed.as_mut_ptr().add(row * width),
                width,
            );
        }
        gpu.context.Unmap(&reader.staging, 0);
    }
    Ok(packed)
}

fn staging(gpu: &Gpu) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: SIZE.0,
        Height: SIZE.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut texture = None;
    unsafe {
        gpu.device
            .CreateTexture2D(&desc, None, Some(&mut texture))?
    };
    texture.ok_or_else(::windows::core::Error::empty)
}
