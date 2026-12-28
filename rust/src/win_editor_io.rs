//! File pickers and QR paste for the native editor.
use crate::{
    model::{Account, Result},
    qr,
};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::HWND,
        System::{
            DataExchange::*,
            Memory::*,
            Ole::{CF_DIB, CF_DIBV5, CF_HDROP},
        },
        UI::{Controls::Dialogs::*, Shell::DragQueryFileW},
    },
};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum File {
    Qr,
    Import,
    Export,
}

pub(super) unsafe fn pick(owner: HWND, mode: File) -> Result<Option<PathBuf>> {
    let mut buf = vec![0u16; 32768];
    let mut dlg = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrTitle: match mode {
            File::Import => w!("Import accounts"),
            File::Export => w!("Export accounts"),
            File::Qr => w!("Open QR screenshot"),
        },
        lpstrFilter: if mode == File::Qr {
            w!("Images\0*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.tif;*.tiff;*.ico\0All files\0*.*\0")
        } else {
            w!("jAuthX transfer\0*.jauthx\0All files\0*.*\0")
        },
        nFilterIndex: 1,
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_PATHMUSTEXIST
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    let success = if mode == File::Export {
        for (unit, c) in buf.iter_mut().zip("accounts.jauthx".encode_utf16()) {
            *unit = c;
        }
        dlg.lpstrDefExt = w!("jauthx");
        dlg.Flags |= OFN_NOTESTFILECREATE;
        GetSaveFileNameW(&mut dlg)
    } else {
        dlg.Flags |= OFN_FILEMUSTEXIST;
        GetOpenFileNameW(&mut dlg)
    };
    if success == 0 {
        return if CommDlgExtendedError() == 0 {
            Ok(None)
        } else {
            Err("Cannot open the file picker.")
        };
    }
    let n = buf
        .iter()
        .position(|v| *v == 0)
        .ok_or("File name is too long.")?;
    let path = PathBuf::from(OsString::from_wide(&buf[..n]));
    if mode == File::Export && path.exists() {
        return Err("Choose a new file name. Existing files are never replaced.");
    }
    Ok(Some(path))
}

enum Paste {
    Path(PathBuf),
    Image(Zeroizing<Vec<u8>>),
}
const BAD_IMAGE: &str = "Cannot read the clipboard image.";
const MAX_BYTES: usize = 48 * 1024 * 1024;

// A packed DIB lacks the 14-byte BITMAPFILEHEADER expected by the image reader.
// Account for palette entries and any color masks outside a BITMAPINFOHEADER.
fn bmp(data: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if !(40..=MAX_BYTES - 14).contains(&data.len()) {
        return Err(BAD_IMAGE);
    }
    let dword = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
    let size = dword(0);
    if !matches!(size, 40 | 52 | 56 | 108 | 124) || size > data.len() {
        return Err(BAD_IMAGE);
    }
    let bpp = u16::from_le_bytes([data[14], data[15]]);
    let masks = match (size, dword(16)) {
        (40, 3) => 12,
        (40, 6) => 16,
        _ => 0,
    };
    let colors = match dword(32) {
        0 if (1..=8).contains(&bpp) => 1usize << bpp,
        n if n <= data.len() / 4 => n,
        _ => return Err(BAD_IMAGE),
    };
    let offset = size + masks + colors * 4;
    if offset >= data.len() {
        return Err(BAD_IMAGE);
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(data.len() + 14));
    bytes.extend_from_slice(b"BM");
    bytes.extend(((data.len() + 14) as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(((offset + 14) as u32).to_le_bytes());
    bytes.extend_from_slice(data);
    Ok(bytes)
}

unsafe fn read_clipboard(owner: HWND) -> Result<Option<Paste>> {
    let png = RegisterClipboardFormatW(w!("PNG"));
    let Some(format) = [png, CF_DIB as u32, CF_DIBV5 as u32, CF_HDROP as u32]
        .into_iter()
        .find(|&f| f != 0 && IsClipboardFormatAvailable(f) != 0)
    else {
        return Ok(None);
    };
    if OpenClipboard(owner) == 0 {
        return Err("Clipboard is busy. Try again.");
    }
    struct Open;
    impl Drop for Open {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }
    let _open = Open;
    let handle = GetClipboardData(format);
    if handle.is_null() {
        return Err(BAD_IMAGE);
    }
    if format == CF_HDROP as u32 {
        if DragQueryFileW(handle, u32::MAX, std::ptr::null_mut(), 0) != 1 {
            return Err("Copy one image file at a time.");
        }
        let len = DragQueryFileW(handle, 0, std::ptr::null_mut(), 0);
        if !(1..32768).contains(&len) {
            return Err(BAD_IMAGE);
        }
        let mut buf = vec![0u16; len as usize + 1];
        if DragQueryFileW(handle, 0, buf.as_mut_ptr(), len + 1) != len {
            return Err(BAD_IMAGE);
        }
        return Ok(Some(Paste::Path(
            OsString::from_wide(&buf[..len as usize]).into(),
        )));
    }
    let count = GlobalSize(handle);
    if !(1..=MAX_BYTES).contains(&count) {
        return Err("Crop the screenshot and try again.");
    }
    let ptr = GlobalLock(handle);
    if ptr.is_null() {
        return Err(BAD_IMAGE);
    }
    let raw = std::slice::from_raw_parts(ptr.cast::<u8>(), count);
    let image = if format == png {
        Ok(Zeroizing::new(raw.to_vec()))
    } else {
        bmp(raw)
    };
    GlobalUnlock(handle);
    image.map(|i| Some(Paste::Image(i)))
}

/// None leaves ordinary text paste to the focused edit control.
pub(super) unsafe fn paste(owner: HWND) -> Result<Option<Vec<Account>>> {
    match read_clipboard(owner)? {
        Some(Paste::Path(path)) => qr::file(&path).map(Some),
        Some(Paste::Image(bytes)) => qr::scan(&bytes).map(Some),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packed_dib_to_bmp() {
        for (header, bits, compression, offset) in [
            (40, 24, 0, 54),
            (40, 32, 3, 66),
            (124, 32, 3, 138),
            (40, 1, 0, 62),
        ] {
            let mut bytes = vec![0; offset - 14 + 4];
            bytes[0] = header;
            bytes[4] = 1;
            bytes[8] = 1;
            bytes[12] = 1;
            bytes[14] = bits;
            bytes[16] = compression;
            let image = bmp(&bytes).unwrap();
            assert_eq!(
                u32::from_le_bytes(image[10..14].try_into().unwrap()) as usize,
                offset
            );
            if bits == 24 {
                assert!(image::load_from_memory(&image).is_ok());
            }
            bytes[32..36].fill(255);
            assert!(bmp(&bytes).is_err());
        }
        assert!(bmp(&[0; 8]).is_err());
    }
}
