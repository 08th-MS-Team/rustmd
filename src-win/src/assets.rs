//! Web assets embedded in the exe as RCDATA (generated table: OUT_DIR/assets_table.rs).

use windows::core::PCWSTR;
use windows::Win32::Storage::Compression::{
    CloseDecompressor, CreateDecompressor, Decompress, COMPRESS_ALGORITHM, DECOMPRESSOR_HANDLE,
};
use windows::Win32::System::LibraryLoader::{
    FindResourceW, GetModuleHandleW, LoadResource, LockResource, SizeofResource,
};

/// (path, resource id, COMPRESS_ALGORITHM_* or 0 when stored as is)
static ASSETS: &[(&str, u16, u32)] = include!(concat!(env!("OUT_DIR"), "/assets_table.rs"));

/// License texts embedded next to the web assets (src-win/build.rs).
pub const NOTICES_RESOURCE: u16 = 900; // THIRD-PARTY-NOTICES.txt
pub const WEBVIEW2_LICENSE_RESOURCE: u16 = 901; // LICENSE.txt of the WebView2 SDK

#[derive(Clone, Copy)]
pub struct Asset {
    pub data: &'static [u8],
    /// COMPRESS_ALGORITHM_* of the Windows Compression API the data is compressed with, 0 when stored as is;
    /// see `unpack_asset`.
    pub packed: u32,
}

/// None when the exe has no RCDATA resource with this id.
pub fn find_resource_data(id: u16) -> Option<&'static [u8]> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        // RT_RCDATA is MAKEINTRESOURCE(10).
        let res = FindResourceW(
            Some(module),
            PCWSTR(id as usize as *const u16),
            PCWSTR(10 as *const u16),
        );
        if res.is_invalid() {
            return None;
        }
        let handle = LoadResource(Some(module), res).ok()?;
        let size = SizeofResource(Some(module), res) as usize;
        let data = LockResource(handle);
        if data.is_null() {
            return (size == 0).then_some(&[][..]);
        }
        // Resources stay mapped for the lifetime of the process.
        Some(std::slice::from_raw_parts(data as *const u8, size))
    }
}

/// None when no asset has this path ("index.html", "main.js", ...).
pub fn find_asset(path: &str) -> Option<Asset> {
    let &(_, id, packed) = ASSETS.iter().find(|(p, _, _)| *p == path)?;
    Some(Asset {
        data: find_resource_data(id)?,
        packed,
    })
}

/// Decompresses a packed asset. None when the data is corrupt.
pub fn unpack_asset(asset: &Asset) -> Option<Vec<u8>> {
    unsafe {
        let mut handle = DECOMPRESSOR_HANDLE::default();
        CreateDecompressor(COMPRESS_ALGORITHM(asset.packed), None, &mut handle).ok()?;
        // Buffer mode stores the original size in a header; a null output buffer asks for it.
        let mut size = 0usize;
        let _ = Decompress(
            handle,
            Some(asset.data.as_ptr().cast()),
            asset.data.len(),
            None,
            0,
            Some(&mut size),
        );
        let mut out = None;
        if size > 0 {
            let mut buffer = vec![0u8; size];
            if Decompress(
                handle,
                Some(asset.data.as_ptr().cast()),
                asset.data.len(),
                Some(buffer.as_mut_ptr().cast()),
                buffer.len(),
                Some(&mut size),
            )
            .is_ok()
            {
                buffer.truncate(size);
                out = Some(buffer);
            }
        }
        let _ = CloseDecompressor(handle);
        out
    }
}
