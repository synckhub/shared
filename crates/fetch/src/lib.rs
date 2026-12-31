//! Files from the web, and what is sent there. The system carries both, with the
//! computer's own proxy and certificates.
use std::io;

/// Waits for the whole file, so never on the main thread. What a server says
/// instead of a missing file also counts as one: compare it with a checksum.
#[cfg(target_os = "macos")]
pub fn fetch(url: &str) -> io::Result<Vec<u8>> {
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{NSData, NSDataReadingOptions, NSString, NSURL};

    autoreleasepool(|_| {
        let url =
            NSURL::URLWithString(&NSString::from_str(url)).ok_or(io::ErrorKind::InvalidInput)?;
        NSData::dataWithContentsOfURL_options_error(&url, NSDataReadingOptions::empty())
            .map(|data| data.to_vec())
            .map_err(|error| io::Error::other(error.localizedDescription().to_string()))
    })
}

#[cfg(target_os = "windows")]
pub fn fetch(url: &str) -> io::Result<Vec<u8>> {
    get(url)?.ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Nothing if there is no such file.
#[cfg(target_os = "windows")]
pub fn get(url: &str) -> windows::core::Result<Option<Vec<u8>>> {
    use windows::{
        Foundation::Uri,
        Storage::Streams::DataReader,
        Web::Http::{
            Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior},
            HttpClient, HttpStatusCode,
        },
        core::HSTRING,
    };

    let filter = HttpBaseProtocolFilter::new()?;
    let cache = filter.CacheControl()?;
    cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
    cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
    let client = HttpClient::Create(&filter)?;
    let response = client
        .GetAsync(&Uri::CreateUri(&HSTRING::from(url))?)?
        .join()?;
    if response.StatusCode()? == HttpStatusCode::NotFound {
        return Ok(None);
    }
    response.EnsureSuccessStatusCode()?;
    let buffer = response.Content()?.ReadAsBufferAsync()?.join()?;
    let mut bytes = vec![0; buffer.Length()? as usize];
    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
    Ok(Some(bytes))
}

/// Sends JSON and waits for the answer, whose status it gives. Nothing else goes with it that
/// is kept from one time to the next, such as cookies.
#[cfg(target_os = "macos")]
pub fn post(url: &str, json: &str) -> io::Result<u16> {
    use std::{sync::mpsc, time::Duration};

    use block2::RcBlock;
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{
        NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURL, NSURLResponse,
        NSURLSession, NSURLSessionConfiguration,
    };

    const PATIENCE: Duration = Duration::from_secs(70);

    autoreleasepool(|_| {
        let url =
            NSURL::URLWithString(&NSString::from_str(url)).ok_or(io::ErrorKind::InvalidInput)?;
        let request = NSMutableURLRequest::requestWithURL(&url);
        request.setHTTPMethod(&NSString::from_str("POST"));
        request.setValue_forHTTPHeaderField(
            Some(&NSString::from_str("application/json")),
            &NSString::from_str("Content-Type"),
        );
        request.setHTTPBody(Some(&NSData::with_bytes(json.as_bytes())));
        let session = NSURLSession::sessionWithConfiguration(
            &NSURLSessionConfiguration::ephemeralSessionConfiguration(),
        );
        let (say, answer) = mpsc::channel();
        let done = RcBlock::new(
            move |_: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
                // SAFETY: the session gives an object or null, for as long as this runs.
                let (response, error) = unsafe { (response.as_ref(), error.as_ref()) };
                let status = response
                    .and_then(|response| response.downcast_ref::<NSHTTPURLResponse>())
                    .and_then(|response| u16::try_from(response.statusCode()).ok());
                let _ = say.send(status.ok_or_else(|| {
                    let error = error.map(|error| error.localizedDescription().to_string());
                    io::Error::other(error.unwrap_or_default())
                }));
            },
        );
        // SAFETY: the block owns all it uses, and a sender can go to another thread.
        let task = unsafe { session.dataTaskWithRequest_completionHandler(&request, &done) };
        task.resume();
        let status = answer.recv_timeout(PATIENCE).map_err(io::Error::other);
        session.finishTasksAndInvalidate();
        status?
    })
}

/// Sends JSON and waits for the answer, whose status it gives.
#[cfg(target_os = "windows")]
pub fn post(url: &str, json: &str) -> io::Result<u16> {
    use windows::{
        Foundation::Uri,
        Storage::Streams::UnicodeEncoding,
        Web::Http::{
            Filters::{HttpBaseProtocolFilter, HttpCookieUsageBehavior},
            HttpClient, HttpStringContent,
        },
        core::HSTRING,
    };

    let filter = HttpBaseProtocolFilter::new()?;
    filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
    // A window that asks for a password would come from nowhere.
    filter.SetAllowUI(false)?;
    let client = HttpClient::Create(&filter)?;
    let content = HttpStringContent::CreateFromStringWithEncodingAndMediaType(
        &HSTRING::from(json),
        UnicodeEncoding::Utf8,
        &HSTRING::from("application/json"),
    )?;
    let response = client
        .PostAsync(&Uri::CreateUri(&HSTRING::from(url))?, &content)?
        .join()?;
    Ok(response.StatusCode()?.0 as u16)
}
