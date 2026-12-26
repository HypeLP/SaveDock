use windows::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, HBITMAP, ReleaseDC,
    },
    UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW},
};

const SIZE: i32 = 128;

/// Reads the main icon of a program or `.ico` file as PNG.
pub fn extract(path: &str) -> Option<Vec<u8>> {
    let mut name = [0u16; 260];
    let wide: Vec<u16> = path.encode_utf16().collect();
    // The API takes a fixed buffer that must stay NUL-terminated.
    name.get_mut(..wide.len()).filter(|part| part.len() < 260)?.copy_from_slice(&wide);

    let mut icons = [HICON::default()];
    // SAFETY: both buffers live through the call and their sizes are part of their types.
    let count = unsafe { PrivateExtractIconsW(&name, 0, SIZE, SIZE, Some(&mut icons), None, 0) };
    if count != 1 || icons[0].is_invalid() {
        return None;
    }
    let pixels = pixels(icons[0]);
    // SAFETY: the icon was created above and is not used afterwards.
    let _ = unsafe { DestroyIcon(icons[0]) };
    encode(&pixels?)
}

fn pixels(icon: HICON) -> Option<Vec<u8>> {
    let mut info = ICONINFO::default();
    // SAFETY: `icon` is valid. The two bitmaps it returns belong to us and are deleted below.
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let color = read_bitmap(info.hbmColor);
    let mask = read_bitmap(info.hbmMask);
    // SAFETY: both handles came from GetIconInfo and are no longer used.
    unsafe {
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
    }

    let mut pixels = color?;
    // Old icons have no alpha channel. Their mask is black where the icon is visible.
    let (colors, _) = pixels.as_chunks_mut::<4>();
    if colors.iter().all(|pixel| pixel[3] == 0) {
        for (pixel, mask) in colors.iter_mut().zip(mask?.as_chunks::<4>().0) {
            pixel[3] = if mask[0] == 0 { 255 } else { 0 };
        }
    }
    for pixel in colors {
        pixel.swap(0, 2);
    }
    Some(pixels)
}

fn read_bitmap(bitmap: HBITMAP) -> Option<Vec<u8>> {
    if bitmap.is_invalid() {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
    // SAFETY: `pixels` has room for SIZE rows of SIZE 32-bit pixels, as described by `info`.
    let rows = unsafe {
        let screen = GetDC(None);
        let buffer = Some(pixels.as_mut_ptr().cast());
        let rows = GetDIBits(screen, bitmap, 0, SIZE as u32, buffer, &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        rows
    };
    (rows == SIZE).then_some(pixels)
}

fn encode(pixels: &[u8]) -> Option<Vec<u8>> {
    let mut result = Vec::new();
    let mut encoder = png::Encoder::new(&mut result, SIZE as u32, SIZE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(pixels).ok()?;
    Some(result)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_a_program_icon() {
        let explorer = format!(r"{}\explorer.exe", std::env::var("SystemRoot").unwrap());
        assert!(super::extract(&explorer).unwrap().starts_with(b"\x89PNG"));
        assert!(super::extract(r"C:\missing.exe").is_none());
    }
}
