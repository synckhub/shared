//! Shows the print window of Windows and draws the pages for its preview and for the printer.
//! It is there for desktop apps since Windows 8, with a choice of pages since Windows 10 1803.
use std::{
    io,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui_kit::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Data::Pdf::PdfDocument,
    Foundation::{IReference, TypedEventHandler},
    Graphics::Printing::{
        IPrintDocumentSource, IPrintDocumentSource_Impl,
        OptionDetails::{IPrintItemListOptionDetails, PrintTaskOptionDetails},
        PrintManager, PrintMediaSize, PrintOrientation, PrintPageInfo, PrintTaskCompletedEventArgs,
        PrintTaskCompletion, PrintTaskOptions, PrintTaskRequestedEventArgs,
        PrintTaskSourceRequestedHandler, StandardPrintTaskOptions,
    },
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::{
        Foundation::{E_FAIL, HGLOBAL, HMODULE, HWND},
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                    D2D1_PIXEL_FORMAT,
                },
                D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
                D2D1_BITMAP_PROPERTIES1, D2D1_COLOR_SPACE_SRGB, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
                D2D1_FACTORY_TYPE_MULTI_THREADED, D2D1_PRINT_CONTROL_PROPERTIES,
                D2D1_PRINT_FONT_SUBSET_MODE_DEFAULT, D2D1CreateFactory, ID2D1Device,
                ID2D1DeviceContext, ID2D1Factory1,
            },
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIDevice, IDXGISurface,
            },
            Imaging::{CLSID_WICImagingFactory, IWICImagingFactory},
            Printing::{FinalPageCount, IPrintPreviewDxgiPackageTarget},
        },
        Storage::Xps::Printing::{IPrintDocumentPackageTarget, IPrintDocumentPackageTarget2},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage, IStream,
                STREAM_SEEK_SET, StructuredStorage::CreateStreamOnHGlobal,
            },
            WinRT::{
                Pdf::{IPdfRendererNative, PdfCreateRenderer},
                Printing::{
                    IPrintDocumentPageSource, IPrintDocumentPageSource_Impl, IPrintManagerInterop,
                    IPrintPreviewPageCollection, IPrintPreviewPageCollection_Impl,
                },
            },
        },
    },
};
use windows_core::{
    AgileReference, GUID, HSTRING, IInspectable, IUnknownImpl as _, Interface, Ref, Result,
    implement,
};
use windows_future::IAsyncOperation;

use super::{Outcome, PageSetup, PrintJob, Printable, Submission, selected_pages};
use crate::l10n::tr;

pub(super) fn print<D: Printable>(job: PrintJob<D>, window: &mut Window, cx: &App) -> Submission {
    let unavailable = || io::Error::other(tr("print-window-unavailable").to_string());
    let handle = HasWindowHandle::window_handle(window).map_err(|_| unavailable())?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err(unavailable());
    };
    let owner = HWND(handle.hwnd.get() as _);
    let scale = window.scale_factor();
    let background = cx.background_executor().clone();
    Ok(cx.foreground_executor().spawn(async move {
        let PrintJob { title, document } = job;
        // Loading the PDF waits, which the thread of a window must not.
        let source = background.spawn(async move { Source::new(&document, scale) });
        let source = source.await?;
        let title = HSTRING::from(title.as_ref());
        match show(owner, title, source).await? {
            PrintTaskCompletion::Submitted => Ok(Outcome::Printed),
            PrintTaskCompletion::Failed => Err(failed()),
            _ => Ok(Outcome::Cancelled),
        }
    }))
}

fn failed() -> io::Error {
    io::Error::other(tr("print-native-error").to_string())
}

/// What the print window asks when it opens is answered as long as this lives.
struct Answering {
    manager: PrintManager,
    token: i64,
}

impl Drop for Answering {
    fn drop(&mut self) {
        let _ = self.manager.RemovePrintTaskRequested(self.token);
    }
}

/// Shows the print window and waits until the job is sent, cancelled or failed.
async fn show(owner: HWND, title: HSTRING, source: Source) -> io::Result<PrintTaskCompletion> {
    let first = source.papers.sizes[0];
    let is_broken = source.is_broken.clone();
    let source = AgileReference::new(&IPrintDocumentSource::from(source))?;
    let (sender, receiver) = async_channel::unbounded();
    let interop: IPrintManagerInterop = windows_core::factory::<PrintManager, _>()?;
    // SAFETY: Windows checks the handle.
    let manager: PrintManager = unsafe { interop.GetForWindow(owner)? };
    let token = manager.PrintTaskRequested(&TypedEventHandler::new(
        move |_, requested: Ref<PrintTaskRequestedEventArgs>| {
            let source = source.clone();
            let given = PrintTaskSourceRequestedHandler::new(move |requested| {
                requested.ok()?.SetSource(&source.resolve()?)
            });
            let task = requested.ok()?.Request()?.CreatePrintTask(&title, &given)?;
            let sender = sender.clone();
            task.Completed(&TypedEventHandler::new(
                move |_, completed: Ref<PrintTaskCompletedEventArgs>| {
                    let _ = sender.try_send(completed.ok()?.Completion()?);
                    Ok(())
                },
            ))?;
            offer(&task.Options()?, first)
        },
    ))?;
    let _answering = Answering { manager, token };
    // SAFETY: As above.
    let shown: IAsyncOperation<bool> = unsafe { interop.ShowPrintUIForWindowAsync(owner)? };
    if !shown.await? {
        return Err(failed());
    }
    let completion = receiver.recv().await.map_err(|_| failed())?;
    // Windows calls a job that broke off sent.
    if is_broken.load(Ordering::Acquire) {
        return Err(failed());
    }
    Ok(completion)
}

/// What the window shows first: the paper of the first page, and the choices for the job.
fn offer(options: &PrintTaskOptions, first: (f32, f32)) -> Result<()> {
    let setup = PageSetup::from_pdf_size(first);
    if let Some(media) = media_of(&setup) {
        // A printer without this paper keeps its own.
        let _ = options.SetMediaSize(media);
    }
    let _ = options.SetOrientation(orientation(setup.landscape));
    let ranges = options.PageRangeOptions()?;
    ranges.SetAllowAllPages(true)?;
    ranges.SetAllowCustomSetOfPages(true)?;
    // Windows always offers the orientation too, but each page says itself how it lies.
    let shown = options.DisplayedOptions()?;
    shown.Clear()?;
    for option in [
        StandardPrintTaskOptions::Copies()?,
        StandardPrintTaskOptions::CustomPageRanges()?,
        StandardPrintTaskOptions::ColorMode()?,
        StandardPrintTaskOptions::Duplex()?,
    ] {
        shown.Append(&option)?;
    }
    Ok(())
}

fn orientation(landscape: bool) -> PrintOrientation {
    if landscape {
        PrintOrientation::Landscape
    } else {
        PrintOrientation::Portrait
    }
}

/// The papers that a page can ask for by name, upright and in points.
const PAPERS: &[(PrintMediaSize, f32, f32)] = &[
    (PrintMediaSize::NorthAmericaLetter, 612., 792.),
    (PrintMediaSize::NorthAmericaLegal, 612., 1008.),
    (PrintMediaSize::NorthAmericaTabloid, 792., 1224.),
    (PrintMediaSize::IsoA2, 1190.55, 1683.78),
    (PrintMediaSize::IsoA3, 841.89, 1190.55),
    (PrintMediaSize::IsoA4, 595.28, 841.89),
    (PrintMediaSize::IsoA5, 419.53, 595.28),
    (PrintMediaSize::IsoA6, 297.64, 419.53),
];

fn media_of(setup: &PageSetup) -> Option<PrintMediaSize> {
    let paper = PAPERS.iter().find(|(_, width, height)| {
        (setup.width - width).abs() < 1. && (setup.height - height).abs() < 1.
    });
    paper.map(|(media, ..)| *media)
}

/// The size of the pages, in points.
struct Papers {
    sizes: Vec<(f32, f32)>,
}

/// The paper of one page, its size in the 96ths of an inch that Direct2D uses.
struct Paper {
    media: PrintMediaSize,
    landscape: bool,
    size: (f32, f32),
}

impl Papers {
    /// A page lies on paper of its own size as long as the window keeps the paper of the first
    /// page and the printer has that size, else on the paper chosen in the window. The paper is
    /// always turned to suit the page.
    fn paper(&self, page: usize, options: &PrintTaskOptions, may_differ: bool) -> Result<Paper> {
        let chosen = options.MediaSize()?;
        let setup = PageSetup::from_pdf_size(self.sizes[page]);
        let is_kept =
            may_differ && media_of(&PageSetup::from_pdf_size(self.sizes[0])) == Some(chosen);
        let own = media_of(&setup).filter(|media| is_kept && *media != chosen);
        let (media, (width, height)) = match own {
            Some(media) if has_paper(options, media)? => {
                (media, (setup.width / 72. * 96., setup.height / 72. * 96.))
            }
            _ => {
                let size = options.GetPageDescription(1)?.PageSize;
                (chosen, (size.Width, size.Height))
            }
        };
        let (short, long) = (width.min(height), width.max(height));
        Ok(Paper {
            media,
            landscape: setup.landscape,
            size: if setup.landscape {
                (long, short)
            } else {
                (short, long)
            },
        })
    }
}

/// Whether the printer chosen in the window has a paper.
fn has_paper(options: &PrintTaskOptions, wanted: PrintMediaSize) -> Result<bool> {
    let details = PrintTaskOptionDetails::GetFromPrintTaskOptions(options)?.Options()?;
    let sizes = details.Lookup(&StandardPrintTaskOptions::MediaSize()?)?;
    let sizes = sizes.cast::<IPrintItemListOptionDetails>()?.Items()?;
    Ok(sizes.into_iter().any(|size| {
        let size = size.cast::<IReference<PrintMediaSize>>();
        size.and_then(|size| size.Value())
            .is_ok_and(|size| size == wanted)
    }))
}

/// The settings of a page that lies on other paper than the job.
fn ticket(options: &PrintTaskOptions, paper: &Paper) -> Result<Option<IStream>> {
    let job = options.GetPageDescription(1)?;
    let lies_as_job = paper.landscape == (job.PageSize.Width > job.PageSize.Height);
    if lies_as_job && paper.media == options.MediaSize()? {
        return Ok(None);
    }
    let page = PrintPageInfo::new()?;
    page.SetMediaSize(paper.media)?;
    page.SetPageSize(windows::Foundation::Size {
        Width: paper.size.0,
        Height: paper.size.1,
    })?;
    page.SetDpiX(job.DpiX)?;
    page.SetDpiY(job.DpiY)?;
    page.SetOrientation(orientation(paper.landscape))?;
    let ticket = options.GetPagePrintTicket(&page)?;
    // This stream cannot be copied, which the printer does, so it gets one that can.
    let mut bytes = vec![0; ticket.Size()? as usize];
    let reader = DataReader::CreateDataReader(&ticket.GetInputStreamAt(0)?)?;
    reader.LoadAsync(bytes.len() as u32)?.join()?;
    reader.ReadBytes(&mut bytes)?;
    // SAFETY: The stream is live, and the bytes are there for the whole call.
    unsafe {
        let copy = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        copy.Write(bytes.as_ptr().cast(), bytes.len() as u32, None)
            .ok()?;
        copy.Seek(0, STREAM_SEEK_SET, None)?;
        Ok(Some(copy))
    }
}

/// The scale, up to a largest one, and the place that put something in the middle of its room.
fn fit(inner: (f32, f32), room: (f32, f32), largest: f32) -> (f32, f32, f32) {
    let scale = largest.min(room.0 / inner.0).min(room.1 / inner.1);
    let middle = |inner, room| (room - inner * scale) / 2.;
    (scale, middle(inner.0, room.0), middle(inner.1, room.1))
}

/// Where the paper of a page lies.
#[derive(Clone, Copy)]
enum On {
    /// At a scale and a place.
    Place(f32, f32, f32),
    /// On a sheet of the same size that lies the other way.
    TurnedSheet,
}

/// The transform for something with a scale and a place on its paper, on a sheet that lies the
/// other way. The top of a wide page comes to the left, as printers turn it, and a high page is
/// turned back the same way.
fn turned((scale, x, y): (f32, f32, f32), (width, height): (f32, f32)) -> [f32; 6] {
    if width > height {
        [0., -scale, scale, 0., y, width - x]
    } else {
        [0., scale, -scale, 0., height - y, x]
    }
}

/// Whether all sheets of a job have the same paper and lie the same way. A printer that Windows
/// drives itself through IPP takes both from the job alone, so a page with its own ticket was cut
/// off: that is observed on a Brother, not documented. Windows 10 does not say which kind of
/// printer it is, so there it may be such a one.
fn has_equal_sheets(target: &IPrintDocumentPackageTarget) -> bool {
    let target = target.cast::<IPrintDocumentPackageTarget2>();
    // SAFETY: The target is live.
    let is_ipp = target.and_then(|target| unsafe { target.GetIsTargetIppPrinter() });
    !is_ipp.is_ok_and(|is_ipp| !is_ipp.as_bool())
}

/// Draws pages of a PDF through Direct2D, so that they are sharp at any size.
struct Artist {
    pdf: PdfDocument,
    renderer: IPdfRendererNative,
    textures: ID3D11Device,
    device: ID2D1Device,
    context: ID2D1DeviceContext,
}

// SAFETY: The factory is a multithreaded one, and a lock lets one thread at a time draw.
unsafe impl Send for Artist {}

impl Artist {
    fn new(pdf: &[u8]) -> Result<Self> {
        let bytes = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&bytes)?;
        writer.WriteBytes(pdf)?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        let pdf = PdfDocument::LoadFromStreamAsync(&bytes)?.join()?;
        let mut textures = None;
        // SAFETY: COM calls with live arguments.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut textures),
                None,
                None,
            )?;
            let textures = textures.ok_or(E_FAIL)?;
            let graphics: IDXGIDevice = textures.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
            let device = factory.CreateDevice(&graphics)?;
            Ok(Self {
                pdf,
                renderer: PdfCreateRenderer(&graphics)?,
                context: device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?,
                device,
                textures,
            })
        }
    }

    fn set_place(&self, [m11, m12, m21, m22, x, y]: [f32; 6]) {
        let mut place = Default::default();
        // SAFETY: The context is live.
        unsafe {
            self.context.GetTransform(&mut place);
            (place.M11, place.M12, place.M21, place.M22) = (m11, m12, m21, m22);
            (place.M31, place.M32) = (x, y);
            self.context.SetTransform(&place);
        }
    }

    /// Draws a page in the middle of its paper, which has a scale and a place of its own.
    fn draw(&self, page: usize, paper: (f32, f32), on: On) -> Result<()> {
        let page = self.pdf.GetPage(page as u32)?;
        let size = page.Size()?;
        let (scale, x, y) = fit((size.Width, size.Height), paper, 1.);
        self.set_place(match on {
            On::Place(zoom, left, top) => {
                let scale = scale * zoom;
                [scale, 0., 0., scale, left + x * zoom, top + y * zoom]
            }
            On::TurnedSheet => turned((scale, x, y), paper),
        });
        // SAFETY: The page and the context are live, and drawing has begun.
        unsafe {
            self.renderer
                .RenderPageToDeviceContext(&page, &self.context, None)
        }
    }

    /// A picture of a page for the preview, which must have exactly the size asked for. A page
    /// that lies the other way has its paper in the middle.
    fn picture(
        &self,
        page: usize,
        paper: (f32, f32),
        size: (f32, f32),
        dpi: f32,
    ) -> Result<IDXGISurface> {
        let pixels = |length: f32| (length * dpi / 96.).ceil() as u32;
        let form = D3D11_TEXTURE2D_DESC {
            Width: pixels(size.0),
            Height: pixels(size.1),
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let looks = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let gray = |light| D2D1_COLOR_F {
            r: light,
            g: light,
            b: light,
            a: 1.,
        };
        let (zoom, left, top) = fit(paper, size, f32::INFINITY);
        let sheet = D2D_RECT_F {
            left,
            top,
            right: left + paper.0 * zoom,
            bottom: top + paper.1 * zoom,
        };
        let mut texture = None;
        // SAFETY: COM calls with live arguments; what is begun is ended.
        unsafe {
            self.textures
                .CreateTexture2D(&form, None, Some(&mut texture))?;
            let surface: IDXGISurface = texture.ok_or(E_FAIL)?.cast()?;
            let bitmap = self
                .context
                .CreateBitmapFromDxgiSurface(&surface, Some(&looks))?;
            self.context.SetTarget(&bitmap);
            self.context.SetDpi(dpi, dpi);
            self.context.BeginDraw();
            self.set_place([1., 0., 0., 1., 0., 0.]);
            self.context.Clear(Some(&gray(0.9)));
            let white = self.context.CreateSolidColorBrush(&gray(1.), None);
            let drawn = white.and_then(|white| {
                self.context.FillRectangle(&sheet, &white);
                self.draw(page, paper, On::Place(zoom, left, top))
            });
            let ended = self.context.EndDraw(None, None);
            self.context.SetTarget(None);
            drawn.and(ended).map(|()| surface)
        }
    }
}

/// What the preview shows now.
#[derive(Default)]
struct Preview {
    target: Option<AgileReference<IPrintPreviewDxgiPackageTarget>>,
    options: Option<AgileReference<PrintTaskOptions>>,
    /// The chosen pages of the document.
    pages: Vec<usize>,
}

/// Gives the pages when Windows asks for them, on threads of Windows.
#[implement(
    IPrintDocumentSource,
    IPrintDocumentPageSource,
    IPrintPreviewPageCollection
)]
struct Source {
    papers: Papers,
    artist: Mutex<Artist>,
    preview: Mutex<Preview>,
    /// The dots per inch of the screen with the window.
    dpi: f32,
    /// The job broke off while its pages were drawn.
    is_broken: Arc<AtomicBool>,
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Source {
    fn new(document: &impl Printable, scale: f32) -> io::Result<Self> {
        let sizes: Vec<_> = (0..document.page_count())
            .map(|page| document.page_size(page))
            .collect();
        if sizes.is_empty() {
            return Err(failed());
        }
        // SAFETY: Kept for the life of the app: this thread belongs to a pool.
        unsafe { CoIncrementMTAUsage()? };
        Ok(Self {
            papers: Papers { sizes },
            artist: Mutex::new(Artist::new(document.pdf_bytes()?)?),
            preview: Mutex::default(),
            dpi: 96. * scale,
            is_broken: Arc::default(),
        })
    }

    /// The pages chosen in the window.
    fn chosen(&self, options: &PrintTaskOptions) -> Result<Vec<usize>> {
        let ranges = options.CustomPageRanges()?.into_iter();
        let ranges = ranges.map(|range| {
            let number = |number: i32| number.max(0) as u32;
            Ok((
                number(range.FirstPageNumber()?),
                number(range.LastPageNumber()?),
            ))
        });
        let ranges = ranges.collect::<Result<Vec<_>>>()?;
        Ok(selected_pages(self.papers.sizes.len() as u32, &ranges))
    }
}

impl Source {
    /// Sends the chosen pages as drawings.
    fn make(&self, options: &PrintTaskOptions, target: &IPrintDocumentPackageTarget) -> Result<()> {
        let pages = self.chosen(options)?;
        if pages.is_empty() {
            return Err(E_FAIL.into());
        }
        let has_equal_sheets = has_equal_sheets(target);
        let job = options.GetPageDescription(1)?.PageSize;
        let settings = D2D1_PRINT_CONTROL_PROPERTIES {
            fontSubset: D2D1_PRINT_FONT_SUBSET_MODE_DEFAULT,
            rasterDPI: options.GetPageDescription(1)?.DpiX as f32,
            colorSpace: D2D1_COLOR_SPACE_SRGB,
        };
        let artist = lock(&self.artist);
        let context = &artist.context;
        // SAFETY: COM calls with live arguments. The page lists are closed before the print
        // control reads them.
        unsafe {
            let imaging: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let control = artist
                .device
                .CreatePrintControl(&imaging, target, Some(&settings))?;
            context.SetDpi(96., 96.);
            for page in pages {
                let paper = self.papers.paper(page, options, !has_equal_sheets)?;
                let is_turned = has_equal_sheets && paper.landscape != (job.Width > job.Height);
                let drawing = context.CreateCommandList()?;
                context.SetTarget(&drawing);
                context.BeginDraw();
                let on = if is_turned {
                    On::TurnedSheet
                } else {
                    On::Place(1., 0., 0.)
                };
                let drawn = artist.draw(page, paper.size, on);
                context.EndDraw(None, None)?;
                drawn?;
                drawing.Close()?;
                let (mut width, mut height) = paper.size;
                if is_turned {
                    (width, height) = (height, width);
                }
                let size = D2D_SIZE_F { width, height };
                let ticket = if has_equal_sheets {
                    None
                } else {
                    ticket(options, &paper)?
                };
                control.AddPage(&drawing, size, ticket.as_ref(), None, None)?;
            }
            control.Close()
        }
    }
}

impl IPrintDocumentSource_Impl for Source_Impl {}

impl IPrintDocumentPageSource_Impl for Source_Impl {
    fn GetPreviewPageCollection(
        &self,
        target: Ref<IPrintDocumentPackageTarget>,
    ) -> Result<IPrintPreviewPageCollection> {
        /// ID_PREVIEWPACKAGETARGET_DXGI, which the `windows` crate lacks.
        const PICTURES: GUID = GUID::from_u128(0x1a6dd0ad_1e2a_4e99_a5ba_91f17818290e);
        // SAFETY: The target is live for this call.
        let target: IPrintPreviewDxgiPackageTarget =
            unsafe { target.ok()?.GetPackageTarget(&PICTURES)? };
        lock(&self.preview).target = Some(AgileReference::new(&target)?);
        Ok(self.to_interface())
    }

    fn MakeDocument(
        &self,
        options: Ref<IInspectable>,
        target: Ref<IPrintDocumentPackageTarget>,
    ) -> Result<()> {
        let target = target.ok()?;
        let made = options
            .ok()?
            .cast()
            .and_then(|options| self.make(&options, target));
        if made.is_err() {
            self.is_broken.store(true, Ordering::Release);
            // SAFETY: The target is live for this call.
            let _ = unsafe { target.Cancel() };
        }
        made
    }
}

impl IPrintPreviewPageCollection_Impl for Source_Impl {
    fn Paginate(&self, _: u32, options: Ref<IInspectable>) -> Result<()> {
        let options: PrintTaskOptions = options.ok()?.cast()?;
        let pages = self.chosen(&options)?;
        let count = pages.len() as u32;
        let mut preview = lock(&self.preview);
        preview.pages = pages;
        preview.options = Some(AgileReference::new(&options)?);
        let target = preview.target.as_ref().ok_or(E_FAIL)?.resolve()?;
        drop(preview);
        // SAFETY: The target is live.
        unsafe {
            target.SetJobPageCount(FinalPageCount, count)?;
            target.InvalidatePreview()
        }
    }

    fn MakePage(&self, wanted: u32, width: f32, height: f32) -> Result<()> {
        // JOB_PAGE_APPLICATION_DEFINED: the choice is ours.
        let number = if wanted == u32::MAX { 1 } else { wanted };
        let preview = lock(&self.preview);
        let page = preview.pages.get((number as usize).wrapping_sub(1));
        let page = *page.ok_or(E_FAIL)?;
        let target = preview.target.as_ref().ok_or(E_FAIL)?.resolve()?;
        let options = preview.options.as_ref().ok_or(E_FAIL)?.resolve()?;
        drop(preview);
        let paper = self.papers.paper(page, &options, true)?;
        let picture = lock(&self.artist).picture(page, paper.size, (width, height), self.dpi)?;
        // SAFETY: The target and the picture are live.
        unsafe { target.DrawPage(number, &picture, self.dpi, self.dpi) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_page_lies_whole_in_the_middle_of_the_preview() {
        let (scale, x, y) = fit((1120., 800.), (400., 560.), f32::INFINITY);
        assert_eq!((scale * 1120., x), (400., 0.));
        assert!((scale * 800. + 2. * y - 560.).abs() < 0.01 && y > 100.);
    }

    #[test]
    fn a_page_shrinks_to_its_paper_but_never_grows() {
        assert_eq!(fit((800., 1600.), (800., 1000.), 1.), (0.625, 150., 0.));
        assert_eq!(fit((400., 600.), (800., 1000.), 1.), (1., 200., 200.));
    }

    #[test]
    fn a_page_turned_on_its_sheet_is_whole_and_keeps_its_top() {
        for (paper, top_left) in [((1100., 800.), (0., 1100.)), ((800., 1100.), (1100., 0.))] {
            let [m11, m12, m21, m22, x, y] = turned((1., 0., 0.), paper);
            let on_sheet = |u, v| (u * m11 + v * m21 + x, u * m12 + v * m22 + y);
            assert_eq!(on_sheet(0., 0.), top_left);
            let end = on_sheet(paper.0, paper.1);
            assert_eq!(end, (paper.1 - top_left.0, paper.0 - top_left.1));
        }
    }

    #[test]
    fn papers_are_known_whichever_way_the_page_lies() {
        for size in [(595.2756, 841.8898), (841.8898, 595.2756)] {
            let media = media_of(&PageSetup::from_pdf_size(size));
            assert_eq!(media, Some(PrintMediaSize::IsoA4));
        }
        assert_eq!(media_of(&PageSetup::from_pdf_size((720., 405.))), None);
    }
}
