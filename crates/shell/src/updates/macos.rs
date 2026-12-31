//! Sparkle, inside the app bundle, finds, verifies and installs the update.
//! It shows no window of its own: `Delegate` answers for the user.
use std::{cell::RefCell, ptr::null_mut};

use block2::{DynBlock, RcBlock};
use gpui_kit::{App, Global, Task};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_foundation::{NSBundle, NSObject, ns_string};

use super::{Event, Release};

// Sparkle's SUNoUpdateError and SPUUserUpdateChoiceInstall.
const NO_UPDATE: isize = 1001;
const INSTALL: isize = 1;

struct Updater {
    updater: Retained<AnyObject>,
    delegate: Retained<Delegate>,
    _events: Task<()>,
}
impl Global for Updater {}

struct Callbacks {
    events: async_channel::Sender<Event>,
    /// Installs the staged update and opens the app again.
    install: RefCell<Option<RcBlock<dyn Fn()>>>,
}

define_class!(
    // SAFETY: NSObject permits subclassing. Sparkle calls its delegate and
    // its user driver on the main thread.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AppUpdaterDelegate"]
    #[ivars = Callbacks]
    struct Delegate;

    impl Delegate {
        #[unsafe(method(updater:willDownloadUpdate:withRequest:))]
        fn downloading(&self, _updater: &AnyObject, _item: &AnyObject, _request: &AnyObject) {
            self.report(Event::Downloading);
        }

        #[unsafe(method(updater:willInstallUpdateOnQuit:immediateInstallationBlock:))]
        fn staged(
            &self,
            _updater: &AnyObject,
            _item: &AnyObject,
            install: &DynBlock<dyn Fn()>,
        ) -> Bool {
            self.ready(install.copy());
            // The app decides when. Sparkle still installs when the app quits.
            Bool::YES
        }

        #[unsafe(method(updater:didFinishUpdateCycleForUpdateCheck:error:))]
        fn finished(&self, _updater: &AnyObject, _kind: isize, error: Option<&AnyObject>) {
            self.ivars().install.take();
            let current = error.is_some_and(|error| {
                // SAFETY: Sparkle passes an NSError.
                let code: isize = unsafe { msg_send![error, code] };
                code == NO_UPDATE
            });
            self.report(if current { Event::NotFound } else { Event::Failed });
        }

        #[unsafe(method(showUpdatePermissionRequest:reply:))]
        fn permission(&self, _request: &AnyObject, reply: &DynBlock<dyn Fn(*const AnyObject)>) {
            // SAFETY: Sparkle is loaded and documents this initializer.
            unsafe {
                let class =
                    AnyClass::get(c"SUUpdatePermissionResponse").expect("Sparkle permission response");
                let response: Allocated<AnyObject> = msg_send![class, alloc];
                let response: Retained<AnyObject> = msg_send![
                    response, initWithAutomaticUpdateChecks: Bool::YES, sendSystemProfile: Bool::NO
                ];
                reply.call((Retained::as_ptr(&response),));
            }
        }

        // Sparkle offers an update here, instead of staging it, only when
        // replacing the app needs an administrator's password. It asks for
        // it when the user restarts to update.
        #[unsafe(method(showUpdateFoundWithAppcastItem:state:reply:))]
        fn offered(&self, _item: &AnyObject, _state: &AnyObject, reply: &DynBlock<dyn Fn(isize)>) {
            let reply = reply.copy();
            self.ready(RcBlock::new(move || reply.call((INSTALL,))));
        }

        // Reached only after the user chose to install an offered update.
        #[unsafe(method(showReadyToInstallAndRelaunch:))]
        fn ready_to_install(&self, reply: &DynBlock<dyn Fn(isize)>) {
            reply.call((INSTALL,));
        }

        #[unsafe(method(showUpdateNotFoundWithError:acknowledgement:))]
        fn not_found(&self, _error: &AnyObject, acknowledge: &DynBlock<dyn Fn()>) {
            acknowledge.call(());
        }

        #[unsafe(method(showUpdaterError:acknowledgement:))]
        fn error(&self, _error: &AnyObject, acknowledge: &DynBlock<dyn Fn()>) {
            acknowledge.call(());
        }

        #[unsafe(method(showUpdateInstalledAndRelaunched:acknowledgement:))]
        fn installed(&self, _relaunched: Bool, acknowledge: &DynBlock<dyn Fn()>) {
            acknowledge.call(());
        }

        // The rest of the user driver has nothing to show or to answer.
        #[unsafe(method(showUserInitiatedUpdateCheckWithCancellation:))]
        fn checking(&self, _cancel: &DynBlock<dyn Fn()>) {}

        #[unsafe(method(showUpdateReleaseNotesWithDownloadData:))]
        fn release_notes(&self, _data: &AnyObject) {}

        #[unsafe(method(showUpdateReleaseNotesFailedToDownloadWithError:))]
        fn release_notes_failed(&self, _error: &AnyObject) {}

        #[unsafe(method(showDownloadInitiatedWithCancellation:))]
        fn download_started(&self, _cancel: &DynBlock<dyn Fn()>) {}

        #[unsafe(method(showDownloadDidReceiveExpectedContentLength:))]
        fn download_length(&self, _length: u64) {}

        #[unsafe(method(showDownloadDidReceiveDataOfLength:))]
        fn download_progress(&self, _length: u64) {}

        #[unsafe(method(showDownloadDidStartExtractingUpdate))]
        fn extracting(&self) {}

        #[unsafe(method(showExtractionReceivedProgress:))]
        fn extraction_progress(&self, _progress: f64) {}

        #[unsafe(method(showInstallingUpdateWithApplicationTerminated:retryTerminatingApplication:))]
        fn installing(&self, _terminated: Bool, _retry: &DynBlock<dyn Fn()>) {}

        #[unsafe(method(dismissUpdateInstallation))]
        fn dismiss(&self) {}
    }
);

impl Delegate {
    fn report(&self, event: Event) {
        let _ = self.ivars().events.try_send(event);
    }

    fn ready(&self, install: RcBlock<dyn Fn()>) {
        self.ivars().install.replace(Some(install));
        self.report(Event::Ready);
    }
}

pub(super) fn start(_release: Release, cx: &mut App) -> bool {
    let bundle = NSBundle::mainBundle();
    // Only a released bundle names a feed.
    if bundle
        .objectForInfoDictionaryKey(ns_string!("SUFeedURL"))
        .is_none()
    {
        return false;
    }
    let mtm = MainThreadMarker::new().expect("GPUI runs on the main thread");
    let (events, received) = async_channel::unbounded();
    let delegate = Delegate::alloc(mtm).set_ivars(Callbacks {
        events,
        install: RefCell::default(),
    });
    // SAFETY: `init` of the NSObject superclass, on the main thread.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
    let Some(updater) = load(&bundle, &delegate) else {
        eprintln!("Could not start the updater in the app bundle");
        return false;
    };
    let events = cx.spawn(async move |cx| {
        while let Ok(event) = received.recv().await {
            cx.update(|cx| super::report(event, cx));
        }
    });
    cx.set_global(Updater {
        updater,
        delegate,
        _events: events,
    });
    true
}

fn load(bundle: &NSBundle, delegate: &Delegate) -> Option<Retained<AnyObject>> {
    let location = bundle
        .privateFrameworksURL()?
        .URLByAppendingPathComponent(ns_string!("Sparkle.framework"))?;
    let framework = NSBundle::bundleWithURL(&location)?;
    // SAFETY: the signed app's own framework, used as Sparkle documents, on
    // the main thread. The updater keeps no strong reference to its delegate,
    // which `Updater` holds.
    unsafe {
        if !framework.load() {
            return None;
        }
        let updater: Allocated<AnyObject> = msg_send![AnyClass::get(c"SPUUpdater")?, alloc];
        let updater: Retained<AnyObject> = msg_send![
            updater, initWithHostBundle: bundle, applicationBundle: bundle,
            userDriver: delegate, delegate: delegate,
        ];
        let started: bool = msg_send![&*updater, startUpdater: null_mut::<*mut AnyObject>()];
        started.then_some(updater)
    }
}

pub(super) fn check(cx: &App) {
    let updater = &cx.global::<Updater>().updater;
    // SAFETY: documented SPUUpdater calls on the main thread. A check that is
    // already running answers this one.
    unsafe {
        let busy: bool = msg_send![&**updater, sessionInProgress];
        if !busy {
            let () = msg_send![&**updater, checkForUpdatesInBackground];
        }
    }
}

pub(super) fn install(cx: &App) {
    let install = cx.global::<Updater>().delegate.ivars().install.take();
    if let Some(install) = install {
        install.call(());
    }
}
