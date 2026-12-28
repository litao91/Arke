// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! PDF pages for the preview pane and Quick Look, rendered by Windows itself (`Windows.Data.Pdf`,
//! built into Windows 10 and 11). Render directly into a worker-owned surface. The stream
//! renderer can keep its last DXGI factory until Windows.Data.Pdf unloads, when releasing it
//! raises a DXGI exception. Owning the device also saves a PNG encode and decode per page.
//! Background threads only.

use std::path::Path;

use arke_core::thumbs::Thumbnail;
use windows::Data::Pdf::{PdfDocument, PdfPage};
use windows::Storage::StorageFile;
use windows::Win32::Foundation::{E_FAIL, HMODULE, POINT, REGDB_E_CLASSNOTREG};
use windows::Win32::Graphics::Direct2D::Common::D2D_COLOR_F;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::WinRT::Pdf::{PDF_RENDER_PARAMS, PdfCreateRenderer};
use windows::core::{HSTRING, Interface};

use crate::error::PlatformError;
use crate::types::PdfRender;

const PDF_DLL: &str = "windows.data.pdf.dll";

/// Largest side rendered, whatever the caller asks for (a 4K Quick Look at 200 % stays sane).
const MAX_SIDE: u32 = 4096;

/// Pixel size that fits a `page_w` × `page_h` page (any unit) inside `max`, keeping its aspect
/// ratio. Never 0, never past [`MAX_SIDE`].
pub(crate) fn fit_page(page_w: f32, page_h: f32, max: (u32, u32)) -> (u32, u32) {
    let (mw, mh) = (
        max.0.clamp(1, MAX_SIDE) as f32,
        max.1.clamp(1, MAX_SIDE) as f32,
    );
    let (pw, ph) = (page_w.max(1.), page_h.max(1.));
    let scale = (mw / pw).min(mh / ph);
    let side = |v: f32| ((v * scale).round() as u32).clamp(1, MAX_SIDE);
    (side(pw), side(ph))
}

/// Renders one page. Opens the file through the Storage API, so it must be local content (the
/// caller skips cloud placeholders).
pub fn render_page(path: &Path, page: u32, max: (u32, u32)) -> Result<PdfRender, PlatformError> {
    if !super::dll::system_dll(PDF_DLL) {
        return Err(windows::core::Error::from(REGDB_E_CLASSNOTREG).into());
    }
    // SAFETY: this background thread's own COM init; CoUninitialize only on success.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let result = render(path, page, max);
    if com.is_ok() {
        // SAFETY: pairs with the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
    result
}

fn render(path: &Path, page: u32, max: (u32, u32)) -> Result<PdfRender, PlatformError> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
    let document = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let pages = document.PageCount()?;
    if pages == 0 {
        return Err(PlatformError::Unsupported);
    }
    let pdf_page = document.GetPage(page.min(pages - 1))?;
    // Size in device-independent pixels, already rotated
    let size = pdf_page.Size()?;
    let (width, height) = fit_page(size.Width, size.Height, max);
    // WARP is Windows' software renderer, also available without a working GPU driver.
    let pixels = rasterize(&pdf_page, width, height, D3D_DRIVER_TYPE_HARDWARE)
        .or_else(|_| rasterize(&pdf_page, width, height, D3D_DRIVER_TYPE_WARP));
    let _ = pdf_page.Close();
    Ok(PdfRender {
        pages,
        image: Thumbnail {
            width,
            height,
            rgba: pixels?,
        },
    })
}

fn texture(
    device: &ID3D11Device,
    desc: &D3D11_TEXTURE2D_DESC,
) -> windows::core::Result<ID3D11Texture2D> {
    let mut texture = None;
    // SAFETY: the descriptor and output slot are live and no initial data is read.
    unsafe { device.CreateTexture2D(desc, None, Some(&raw mut texture))? };
    texture.ok_or_else(|| E_FAIL.into())
}

fn rasterize(
    page: &PdfPage,
    width: u32,
    height: u32,
    driver: D3D_DRIVER_TYPE,
) -> windows::core::Result<Vec<u8>> {
    let (mut device, mut context) = (None, None);
    // SAFETY: the default adapter and feature levels, two local output slots.
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&raw mut device),
            None,
            Some(&raw mut context),
        )?;
    }
    let device = device.ok_or(E_FAIL)?;
    let context = context.ok_or(E_FAIL)?;
    let dxgi: IDXGIDevice = device.cast()?;
    // SAFETY: the PDF component is present and the device outlives the renderer.
    let renderer = unsafe { PdfCreateRenderer(&dxgi) }?;
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
        ..Default::default()
    };
    let target = texture(&device, &desc)?;
    let surface: IDXGISurface = target.cast()?;
    let params = PDF_RENDER_PARAMS {
        DestinationWidth: width,
        DestinationHeight: height,
        BackgroundColor: D2D_COLOR_F {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 1.,
        },
        ..Default::default()
    };
    // SAFETY: the surface belongs to this device and covers the whole destination rectangle.
    unsafe { renderer.RenderPageToSurface(page, &surface, POINT::default(), Some(&params))? };
    let staging = texture(
        &device,
        &D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..desc
        },
    )?;
    // SAFETY: same dimensions, format and device, neither texture mapped.
    unsafe { context.CopyResource(&staging, &target) };
    read_pixels(&context, &staging)
}

fn read_pixels(
    context: &ID3D11DeviceContext,
    staging: &ID3D11Texture2D,
) -> windows::core::Result<Vec<u8>> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: a valid texture and output slot. Derive the read bounds from the resource.
    unsafe { staging.GetDesc(&raw mut desc) };
    if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
        return Err(E_FAIL.into());
    }
    let row = desc.Width as usize * 4;
    let mut rgba = Vec::with_capacity(row * desc.Height as usize);
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: staging is readable and has one subresource. Map waits for the copy to finish.
    unsafe { context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&raw mut mapped))? };
    for y in 0..desc.Height as usize {
        // SAFETY: each row has width BGRA pixels followed by optional padding. Copy just
        // the pixels while mapped, including on the last row where padding may be absent.
        let src = unsafe {
            let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
            std::slice::from_raw_parts(start, row)
        };
        rgba.extend_from_slice(src);
    }
    // SAFETY: pairs with the successful Map, all borrows of the texture have ended.
    unsafe { context.Unmap(staging, 0) };
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_pdf_component_is_reported_before_calling_the_renderer() {
        crate::windows::dll::assert_not_loaded(&[PDF_DLL], "before the test");
        let _missing = crate::windows::dll::pretend_missing(&[PDF_DLL]);
        assert!(matches!(
            render_page(Path::new("sample.pdf"), 0, (100, 100)),
            Err(PlatformError::Os(error)) if error.is_class_not_registered()
        ));
        crate::windows::dll::assert_not_loaded(&[PDF_DLL], "after the gated call");
    }

    #[test]
    fn pages_fit_the_box() {
        // A4 portrait into a wide box: height-bound.
        assert_eq!(fit_page(595., 842., (1000, 500)), (353, 500));
        // Landscape into a tall box: width-bound.
        assert_eq!(fit_page(842., 595., (400, 1000)), (400, 283));
        // Degenerate input still gives a drawable size, capped at the max side.
        assert_eq!(fit_page(0., 0., (0, 0)), (1, 1));
        assert_eq!(fit_page(10., 20., (100_000, 100_000)), (2048, MAX_SIDE));
    }

    /// A minimal two-page PDF with a correct cross-reference table.
    fn tiny_pdf() -> Vec<u8> {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] /Contents 5 0 R >>",
            "<< /Length 26 >>\nstream\n1 0 0 rg 0 0 100 200 re f\nendstream",
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (ix, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", ix + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    /// The real Windows renderer, on a file in the temp folder.
    #[test]
    fn renders_pages_with_windows() {
        let tmp_dir = tempfile::tempdir().unwrap();
        let dir = tmp_dir.path().to_path_buf();
        let path = dir.join("two pages.pdf");
        std::fs::write(&path, tiny_pdf()).unwrap();
        let first = render_page(&path, 0, (400, 400)).unwrap();
        assert_eq!(first.pages, 2);
        assert_eq!((first.image.width, first.image.height), (400, 200));
        assert_eq!(first.image.rgba.len(), 400 * 200 * 4);
        // Blank page: white
        assert_eq!(&first.image.rgba[..4], &[255, 255, 255, 255]);
        // An odd width exercises padded row strides. The page is red, including the last row.
        let second = render_page(&path, 1, (199, 400)).unwrap();
        assert_eq!((second.image.width, second.image.height), (199, 398));
        assert_eq!(second.image.rgba.len(), 199 * 398 * 4);
        for y in [0, 197, 397] {
            let start = (y * 199 + 99) * 4;
            assert_eq!(&second.image.rgba[start..start + 4], &[255, 0, 0, 255]);
        }
        // Past the end: the last page
        let past = render_page(&path, 9, (400, 400)).unwrap();
        assert_eq!((past.image.width, past.image.height), (200, 400));
        // Not a PDF: an error, not a panic
        std::fs::write(dir.join("bad.pdf"), b"not a pdf").unwrap();
        assert!(render_page(&dir.join("bad.pdf"), 0, (100, 100)).is_err());
    }
}
