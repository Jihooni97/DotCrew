//! Pictures of the page beside a chat. WebView2 takes all of its keys by itself.

use crate::hand::Slot;
use webview2_com::CapturePreviewCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG;
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{IStream, STREAM_SEEK_END, STREAM_SEEK_SET};
use wry::WebViewExtWindows;

pub fn pass_on_keys() {}

fn all_of(stream: &IStream) -> windows::core::Result<Vec<u8>> {
    // SAFETY: the pointers are to memory of ours that lives during the calls, and the length is that of the memory.
    unsafe {
        let mut end = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut end))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0u8; end as usize];
        let mut read = 0;
        stream.Read(bytes.as_mut_ptr().cast(), bytes.len() as u32, Some(&mut read)).ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

/// What the page shows now, as a JPEG.
pub fn picture(view: &wry::WebView, answer: Slot<Result<Vec<u8>, String>>) {
    let take = || -> windows::core::Result<()> {
        // SAFETY: called on the thread that made the view, as WebView2 wants it.
        unsafe {
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let (to, filled) = (answer.clone(), stream.clone());
            let done = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                *to.lock().unwrap() = Some(result.and_then(|()| all_of(&filled)).map_err(|e| e.to_string()));
                Ok(())
            }));
            view.webview().CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, &stream, &done)
        }
    };
    if let Err(e) = take() {
        *answer.lock().unwrap() = Some(Err(e.to_string()));
    }
}
