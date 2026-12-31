use std::{ffi::c_void, io, ptr::NonNull};

use gpui_kit::{App, Window};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
    sel,
};
use objc2_app_kit::{
    NSPaperOrientation, NSPrintCancelJob, NSPrintInfo, NSPrintOperation, NSPrintPanelOptions,
    NSView, NSWindow,
};
use objc2_foundation::{NSData, NSObject, NSSize, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{Outcome, PageSetup, PrintJob, Printable, Submission};
use crate::l10n::tr;

#[link(name = "Quartz", kind = "framework")]
unsafe extern "C" {}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn PMSessionError(session: NonNull<c_void>) -> i32;
}

// PDFDocument.h and PMDefinitions.h in the macOS SDK.
const PDF_PRINT_PAGE_SHRINK_TO_FIT: isize = 2;
const PM_CANCEL: i32 = 0x0080;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = async_channel::Sender<io::Result<Outcome>>]
    struct PrintCompletion;

    impl PrintCompletion {
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn completed(&self, operation: &NSPrintOperation, success: Bool, _: *mut c_void) {
            let result = if success.as_bool() {
                Ok(Outcome::Printed)
            } else {
                let info = operation.printInfo();
                // SAFETY: NSPrintInfo owns the live PMPrintSession and the job disposition.
                let cancelled = unsafe {
                    *info.jobDisposition() == *NSPrintCancelJob
                        || PMSessionError(info.PMPrintSession()) == PM_CANCEL
                };
                if cancelled {
                    Ok(Outcome::Cancelled)
                } else {
                    Err(io::Error::other(tr("print-native-error").to_string()))
                }
            };
            let _ = self.ivars().try_send(result);
        }
    }
);

pub(super) fn print<D: Printable>(job: PrintJob<D>, window: &mut Window, cx: &App) -> Submission {
    let unavailable = || io::Error::other(tr("print-window-unavailable").to_string());
    let handle = HasWindowHandle::window_handle(window).map_err(|_| unavailable())?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return Err(unavailable());
    };
    let mtm = MainThreadMarker::new().ok_or_else(unavailable)?;
    // SAFETY: GPUI's AppKit handle points to its NSView for the life of the borrow.
    let view = unsafe { &*handle.ns_view.cast::<NSView>().as_ptr() };
    let window = view.window().ok_or_else(unavailable)?;
    Ok(cx
        .foreground_executor()
        .spawn(async move { print_sheet(job, &window, mtm).await }))
}

fn print_info(setup: PageSetup) -> Retained<NSPrintInfo> {
    let info = NSPrintInfo::new();
    info.setPaperSize(NSSize::new(f64::from(setup.width), f64::from(setup.height)));
    info.setOrientation(if setup.landscape {
        NSPaperOrientation::Landscape
    } else {
        NSPaperOrientation::Portrait
    });
    info.setScalingFactor(1.);
    // The exported pages already include the document's margins.
    info.setLeftMargin(0.);
    info.setRightMargin(0.);
    info.setTopMargin(0.);
    info.setBottomMargin(0.);
    info
}

fn pdf_operation(
    bytes: &[u8],
    info: &NSPrintInfo,
) -> io::Result<(Retained<AnyObject>, Retained<NSPrintOperation>)> {
    let failed = || io::Error::other(tr("print-native-error").to_string());
    let data = NSData::with_bytes(bytes);
    // SAFETY: PDFKit declares initWithData: as a nullable initialiser taking NSData.
    let pdf: Retained<AnyObject> = unsafe {
        let allocated: objc2::rc::Allocated<AnyObject> = msg_send![class!(PDFDocument), alloc];
        let pdf: Option<_> = msg_send![allocated, initWithData: &*data];
        pdf.ok_or_else(failed)?
    };

    // SAFETY: The PDFKit selector takes NSPrintInfo, an NSInteger enum and BOOL.
    let operation: Retained<NSPrintOperation> = unsafe {
        let operation: Option<_> = msg_send![
            &*pdf,
            printOperationForPrintInfo: info,
            scalingMode: PDF_PRINT_PAGE_SHRINK_TO_FIT,
            autoRotate: Bool::YES
        ];
        operation.ok_or_else(failed)?
    };
    Ok((pdf, operation))
}

async fn print_sheet(
    job: PrintJob<impl Printable>,
    window: &NSWindow,
    mtm: MainThreadMarker,
) -> io::Result<Outcome> {
    let failed = || io::Error::other(tr("print-native-error").to_string());
    if window.attachedSheet().is_some() || NSPrintOperation::currentOperation(mtm).is_some() {
        return Err(failed());
    }
    let info = print_info(PageSetup::from_pdf_size(job.document.page_size(0)));
    let (pdf, operation) = pdf_operation(job.document.pdf_bytes()?, &info)?;
    operation.setJobTitle(Some(&NSString::from_str(&job.title)));
    let panel = operation.printPanel();
    panel.setOptions(
        NSPrintPanelOptions::ShowsCopies
            | NSPrintPanelOptions::ShowsPageRange
            | NSPrintPanelOptions::ShowsPreview,
    );
    let (sender, receiver) = async_channel::bounded(1);
    let delegate = PrintCompletion::alloc(mtm).set_ivars(sender);
    // SAFETY: The selector has AppKit's completion signature. The task retains the
    // delegate, print operation and source PDF until the completion callback runs.
    let delegate: Retained<PrintCompletion> = unsafe { msg_send![super(delegate), init] };
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            window,
            Some(&delegate),
            Some(sel!(printOperationDidRun:success:contextInfo:)),
            std::ptr::null_mut(),
        );
    }
    let result = receiver.recv().await.map_err(|_| failed())?;
    drop((delegate, operation, pdf));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appkit_preserves_pdf_page_size_orientation_and_scale() {
        for ((width, height), orientation) in [
            ((595.2756, 841.8898), NSPaperOrientation::Portrait),
            ((792., 612.), NSPaperOrientation::Landscape),
        ] {
            let info = print_info(PageSetup::from_pdf_size((width, height)));
            let paper = info.paperSize();
            assert!((paper.width - f64::from(width)).abs() < 0.5);
            assert!((paper.height - f64::from(height)).abs() < 0.5);
            assert_eq!(info.orientation(), orientation);
            assert_eq!(info.scalingFactor(), 1.);
            assert_eq!(info.leftMargin(), 0.);
            assert_eq!(info.topMargin(), 0.);
        }
    }
}
