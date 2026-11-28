//! Sparkle 2 (Objective-C framework embedded in `Contents/Frameworks`), driven through the
//! Objective-C runtime. Sparkle checks the EdDSA signature of every update against
//! `SUPublicEDKey` and refuses any update that does not match.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use block2::{DynBlock, RcBlock};
use dispatch2::MainThreadBound;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSBundle, NSDate, NSError, NSInteger, NSString};

use crate::shell::on_main;

/// Installs a postponed update (callable from any thread).
pub type InstallFn = Box<dyn FnOnce() + Send>;
/// Returns `true` when the install must wait; the app then calls the [`InstallFn`] once idle.
pub type PostponeHook = Box<dyn Fn(InstallFn) -> bool + Send + Sync>;

/// Callbacks from Sparkle into the app.
pub struct SparkleHooks {
    /// Called when an update is ready to install. Return `true` to postpone: the app must
    /// then call the given closure once it is idle (it may be called from any thread).
    pub postpone_install: PostponeHook,
    /// Called after every update check (to refresh "last checked").
    pub check_finished: Box<dyn Fn() + Send + Sync>,
}

impl std::fmt::Debug for SparkleHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SparkleHooks")
    }
}

static HOOKS: OnceLock<SparkleHooks> = OnceLock::new();
static LAST_CHECK_MS: AtomicU64 = AtomicU64::new(0);

/// A copied Objective-C block, callable once on the main thread.
struct PendingBlock(MainThreadBound<RcBlock<dyn Fn()>>);

impl PendingBlock {
    fn run(self) {
        on_main(move |mtm| {
            let block = self.0.get(mtm);
            block.call(());
        });
    }
}

fn postpone(handler: &DynBlock<dyn Fn()>, mtm: MainThreadMarker) -> bool {
    let Some(hooks) = HOOKS.get() else {
        return false;
    };
    let pending = PendingBlock(MainThreadBound::new(handler.copy(), mtm));
    let slot = std::sync::Mutex::new(Some(pending));
    (hooks.postpone_install)(Box::new(move || {
        if let Some(p) = slot.lock().ok().and_then(|mut s| s.take()) {
            p.run();
        }
    }))
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CVUpdaterDelegate"]
    struct UpdaterDelegate;

    impl UpdaterDelegate {
        /// User chose "Install and relaunch": wait if something is running.
        #[unsafe(method(updater:shouldPostponeRelaunchForUpdate:untilInvokingBlock:))]
        fn should_postpone(
            &self,
            _updater: &AnyObject,
            _item: &AnyObject,
            handler: &DynBlock<dyn Fn()>,
        ) -> Bool {
            Bool::new(postpone(handler, self.mtm()))
        }

        /// Automatic install of a silently downloaded update: install as soon as idle.
        #[unsafe(method(updater:willInstallUpdateOnQuit:immediateInstallationBlock:))]
        fn will_install_on_quit(
            &self,
            _updater: &AnyObject,
            _item: &AnyObject,
            handler: &DynBlock<dyn Fn()>,
        ) -> Bool {
            if !postpone(handler, self.mtm()) {
                handler.call(());
            }
            Bool::YES
        }

        #[unsafe(method(updater:didFinishUpdateCycleForUpdateCheck:error:))]
        fn did_finish_cycle(&self, updater: &AnyObject, _check: NSInteger, _error: Option<&NSError>) {
            store_last_check(updater);
            if let Some(h) = HOOKS.get() {
                (h.check_finished)();
            }
        }
    }
);

impl UpdaterDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: plain NSObject initialisation.
        unsafe { msg_send![super(this), init] }
    }
}

struct Sparkle {
    controller: Retained<AnyObject>,
    _delegate: Retained<UpdaterDelegate>,
}

thread_local! {
    static SPARKLE: RefCell<Option<Sparkle>> = const { RefCell::new(None) };
}

fn store_last_check(updater: &AnyObject) {
    // SAFETY: `lastUpdateCheckDate` is a documented SPUUpdater property returning NSDate?.
    let date: Option<Retained<NSDate>> = unsafe { msg_send![updater, lastUpdateCheckDate] };
    if let Some(d) = date {
        let ms = (d.timeIntervalSince1970() * 1000.0).max(0.0) as u64;
        LAST_CHECK_MS.store(ms, Ordering::Relaxed);
    }
}

fn updater(controller: &AnyObject) -> Option<Retained<AnyObject>> {
    // SAFETY: `updater` is a documented SPUStandardUpdaterController property.
    unsafe { msg_send![controller, updater] }
}

/// Errors when starting Sparkle.
#[derive(Debug, thiserror::Error)]
pub enum SparkleError {
    #[error("Sparkle.framework not found in the app bundle")]
    NotBundled,
    #[error("Sparkle.framework could not be loaded")]
    LoadFailed,
}

/// Loads Sparkle and starts the updater. Call once, from the main thread, at startup.
pub fn start(mtm: MainThreadMarker, hooks: SparkleHooks) -> Result<(), SparkleError> {
    let _ = HOOKS.set(hooks);
    let frameworks = NSBundle::mainBundle()
        .privateFrameworksPath()
        .ok_or(SparkleError::NotBundled)?;
    let path = format!("{frameworks}/Sparkle.framework");
    let bundle =
        NSBundle::bundleWithPath(&NSString::from_str(&path)).ok_or(SparkleError::NotBundled)?;
    // SAFETY: loads the signed Sparkle framework shipped inside our own bundle.
    if !unsafe { bundle.load() } {
        return Err(SparkleError::LoadFailed);
    }
    let class = AnyClass::get(c"SPUStandardUpdaterController").ok_or(SparkleError::LoadFailed)?;
    let delegate = UpdaterDelegate::new(mtm);
    // SAFETY: documented designated initialiser of SPUStandardUpdaterController; the
    // delegate is retained for the controller's lifetime (stored together below).
    let controller: Option<Retained<AnyObject>> = unsafe {
        let alloc: Allocated<AnyObject> = msg_send![class, alloc];
        msg_send![
            alloc,
            initWithStartingUpdater: Bool::YES,
            updaterDelegate: &*delegate,
            userDriverDelegate: std::ptr::null::<AnyObject>()
        ]
    };
    let controller = controller.ok_or(SparkleError::LoadFailed)?;
    if let Some(u) = updater(&controller) {
        store_last_check(&u);
    }
    SPARKLE.with(|s| {
        *s.borrow_mut() = Some(Sparkle {
            controller,
            _delegate: delegate,
        })
    });
    Ok(())
}

/// Applies the two user preferences (Settings › General).
pub fn set_preferences(auto_check: bool, auto_install: bool) {
    on_main(move |_| {
        SPARKLE.with(|s| {
            if let Some(sp) = s.borrow().as_ref()
                && let Some(u) = updater(&sp.controller)
            {
                // SAFETY: documented SPUUpdater boolean properties.
                unsafe {
                    let _: () =
                        msg_send![&*u, setAutomaticallyChecksForUpdates: Bool::new(auto_check)];
                    let _: () =
                        msg_send![&*u, setAutomaticallyDownloadsUpdates: Bool::new(auto_install)];
                }
            }
        });
    });
}

/// "Check now" button: shows Sparkle's discreet update window if an update exists.
pub fn check_now() {
    on_main(|_| {
        SPARKLE.with(|s| {
            if let Some(sp) = s.borrow().as_ref() {
                // SAFETY: documented IBAction of SPUStandardUpdaterController.
                let _: () = unsafe {
                    msg_send![&*sp.controller, checkForUpdates: std::ptr::null::<AnyObject>()]
                };
            }
        });
    });
}

/// Time of the last update check (Unix ms), if any.
pub fn last_check_ms() -> Option<u64> {
    match LAST_CHECK_MS.load(Ordering::Relaxed) {
        0 => None,
        v => Some(v),
    }
}

/// Silent check (downloads the update when automatic install is on). Used at startup by the
/// development update test (`VOICECRAFT_DEV_UPDATE_CHECK=1`).
pub fn check_in_background() {
    on_main(|_| {
        SPARKLE.with(|s| {
            if let Some(sp) = s.borrow().as_ref()
                && let Some(u) = updater(&sp.controller)
            {
                // SAFETY: documented SPUUpdater method.
                let _: () = unsafe { msg_send![&*u, checkForUpdatesInBackground] };
            }
        });
    });
}
