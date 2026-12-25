use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use block2::DynBlock;
use butterfile_core::{Entry, EntryKind, Result, Storage, place};
use futures_util::{StreamExt, TryStreamExt, stream};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSEvent,
    NSEventModifierFlags, NSEventType, NSFilePromiseProvider, NSFilePromiseProviderDelegate, NSView, NSWorkspace,
};
use objc2_foundation::{NSArray, NSError, NSOperationQueue, NSPoint, NSProcessInfo, NSRect, NSSize, NSString, NSURL, ns_string};
use tokio::{runtime::Handle, sync::oneshot};

use crate::{DragEvent, DragFile, OnEvent, Outcome};

/// Files of one folder that are copied at the same time; see `FILES_AT_ONCE` of the transfer queue.
const FILES_AT_ONCE: usize = 16;
const ICON: f64 = 32.0;

/// What a drag needs to download its files later. Can be moved to the UI thread.
pub struct PreparedDrag {
    remote: Remote,
    files: Vec<DragFile>,
}

pub async fn prepare(storage: Storage, files: Vec<DragFile>, on_event: OnEvent) -> Result<PreparedDrag> {
    let left = Arc::new(AtomicUsize::new(files.len()));
    let remote = Remote { storage, runtime: Handle::current(), on_event, left, ok: Arc::new(AtomicBool::new(true)) };
    Ok(PreparedDrag { remote, files })
}

thread_local! {
    /// The view does not keep the source of a drag alive. There is only one drag at a time.
    static SOURCE: RefCell<Option<Retained<Source>>> = const { RefCell::new(None) };
}

impl PreparedDrag {
    /// Starts the drag and returns at once; the receiver gets the outcome when the mouse button is
    /// released. Must be called on the main thread while the left button is down.
    pub fn run(self, view: &NSView) -> std::result::Result<oneshot::Receiver<Outcome>, &'static str> {
        let main = view.mtm();
        let window = view.window().ok_or("the window is closed")?;
        let at = window.mouseLocationOutsideOfEventStream();
        // The web view reports the mouse later than it happens, so there is no current event to use.
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            NSEventType::LeftMouseDragged,
            at,
            NSEventModifierFlags::empty(),
            NSProcessInfo::processInfo().systemUptime(),
            window.windowNumber(),
            None,
            0,
            1,
            1.0,
        )
        .ok_or("the drag could not start")?;

        let queue = NSOperationQueue::new();
        let at = view.convertPoint_fromView(at, None);
        let items: Vec<_> = self
            .files
            .into_iter()
            .map(|file| dragging_item(Promise::new(self.remote.clone(), file, queue.clone()), at))
            .collect();
        let (sender, outcome) = oneshot::channel();
        let source = Source::new(main, sender);
        view.beginDraggingSessionWithItems_event_source(
            &NSArray::from_retained_slice(&items),
            &event,
            ProtocolObject::from_ref(&*source),
        );
        SOURCE.replace(Some(source));
        Ok(outcome)
    }
}

fn dragging_item(promise: Retained<Promise>, at: NSPoint) -> Retained<NSDraggingItem> {
    let file = &promise.ivars().file;
    let folder = file.entry.kind == EntryKind::Dir;
    // Finder looks at the name for the real type; these only separate files from folders.
    let kind = if folder { ns_string!("public.folder") } else { ns_string!("public.data") };
    let extension = file.entry.name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let look = if folder { NSString::from_str("public.folder") } else { NSString::from_str(extension) };
    #[allow(deprecated)]
    let icon = NSWorkspace::sharedWorkspace().iconForFileType(&look);
    let provider = NSFilePromiseProvider::initWithFileType_delegate(
        NSFilePromiseProvider::alloc(),
        kind,
        ProtocolObject::from_ref(&*promise),
    );
    // The provider does not keep its delegate alive, but it does keep this.
    unsafe { provider.setUserInfo(Some(&promise)) };
    let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*provider));
    let corner = NSPoint::new(at.x - ICON / 2.0, at.y - ICON / 2.0);
    unsafe { item.setDraggingFrame_contents(NSRect::new(corner, NSSize::new(ICON, ICON)), Some(&icon)) };
    item
}

struct SourceIvars {
    outcome: RefCell<Option<oneshot::Sender<Outcome>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = SourceIvars]
    struct Source;

    unsafe impl NSObjectProtocol for Source {}

    unsafe impl NSDraggingSource for Source {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn allowed(&self, _: &NSDraggingSession, context: NSDraggingContext) -> NSDragOperation {
            // Drops inside the app are handled by the window itself, before the drag leaves it.
            if context == NSDraggingContext::OutsideApplication { NSDragOperation::Copy } else { NSDragOperation::None }
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _: &NSDraggingSession, _: NSPoint, operation: NSDragOperation) {
            if let Some(outcome) = self.ivars().outcome.take() {
                let _ = outcome.send(if operation.is_empty() { Outcome::Cancelled } else { Outcome::Copying });
            }
        }
    }
);

impl Source {
    fn new(main: MainThreadMarker, outcome: oneshot::Sender<Outcome>) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(SourceIvars { outcome: RefCell::new(Some(outcome)) });
        unsafe { msg_send![super(this), init] }
    }
}

struct PromiseIvars {
    remote: Remote,
    file: DragFile,
    queue: Retained<NSOperationQueue>,
}

define_class!(
    /// One dragged file or folder. Finder asks for it after the drop and says where it goes.
    #[unsafe(super(NSObject))]
    #[ivars = PromiseIvars]
    struct Promise;

    unsafe impl NSObjectProtocol for Promise {}

    unsafe impl NSFilePromiseProviderDelegate for Promise {
        #[unsafe(method_id(filePromiseProvider:fileNameForType:))]
        fn name(&self, _: &NSFilePromiseProvider, _: &NSString) -> Retained<NSString> {
            NSString::from_str(&self.ivars().file.entry.name)
        }

        /// Runs on `queue`, so waiting for the network does not freeze the window.
        #[unsafe(method(filePromiseProvider:writePromiseToURL:completionHandler:))]
        fn write(&self, _: &NSFilePromiseProvider, url: &NSURL, done: &DynBlock<dyn Fn(*mut NSError)>) {
            let PromiseIvars { remote, file, .. } = self.ivars();
            let copied = url.path().is_some_and(|path| {
                remote.runtime.block_on(remote.deliver(file, Path::new(&path.to_string())))
            });
            if copied {
                return done.call((std::ptr::null_mut(),));
            }
            // NSFileWriteUnknownError; the app shows what happened.
            let error = NSError::new(512, ns_string!("NSCocoaErrorDomain"));
            done.call((Retained::as_ptr(&error).cast_mut(),));
        }

        #[unsafe(method_id(operationQueueForFilePromiseProvider:))]
        fn queue(&self, _: &NSFilePromiseProvider) -> Retained<NSOperationQueue> {
            self.ivars().queue.clone()
        }
    }
);

impl Promise {
    fn new(remote: Remote, file: DragFile, queue: Retained<NSOperationQueue>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(PromiseIvars { remote, file, queue });
        unsafe { msg_send![super(this), init] }
    }
}

#[derive(Clone)]
struct Remote {
    storage: Storage,
    runtime: Handle,
    on_event: OnEvent,
    /// Dragged items that Finder has not received yet, and whether all went well so far.
    left: Arc<AtomicUsize>,
    ok: Arc<AtomicBool>,
}

impl Remote {
    /// Copies a dragged item to the place Finder chose, and reports how it went.
    async fn deliver(&self, file: &DragFile, to: &Path) -> bool {
        let copied = self.copy(file, to).await;
        if let Err(error) = &copied {
            self.ok.store(false, Ordering::SeqCst);
            (self.on_event)(DragEvent::Failed { remote: file.remote.clone(), message: error.to_string() });
        }
        if self.left.fetch_sub(1, Ordering::SeqCst) == 1 {
            (self.on_event)(DragEvent::Finished { ok: self.ok.load(Ordering::SeqCst) });
        }
        copied.is_ok()
    }

    async fn copy(&self, file: &DragFile, to: &Path) -> Result<()> {
        if file.entry.kind != EntryKind::Dir {
            return self.copy_file(&file.remote, &file.entry, to).await;
        }
        tokio::fs::create_dir_all(to).await?;
        let mut files = Vec::new();
        let mut used = HashSet::new();
        let mut dirs = HashMap::from([(Vec::new(), to.to_owned())]);
        for mut item in self.storage.walk(&file.remote).await? {
            // `walk` returns parents first, so the parent already has its local path.
            let Some(parent) = dirs.get(&item.relative[..item.relative.len() - 1]) else { continue };
            if item.entry.kind == EntryKind::Symlink {
                // As in the transfer queue: only links to files are followed.
                match self.storage.stat(&item.remote).await {
                    Ok(end) if end.kind == EntryKind::File => item.entry = end,
                    _ => continue,
                }
            }
            match item.entry.kind {
                EntryKind::Dir => {
                    let local = place(parent, &item.entry.name, &mut used);
                    tokio::fs::create_dir_all(&local).await?;
                    dirs.insert(item.relative, local);
                }
                EntryKind::File => {
                    let local = place(parent, &item.entry.name, &mut used);
                    files.push((item.remote, item.entry, local));
                }
                // Reading a device or a socket may never end.
                EntryKind::Other | EntryKind::Symlink => {}
            }
        }
        stream::iter(files)
            .map(|(remote, entry, local)| async move { self.copy_file(&remote, &entry, &local).await })
            .buffer_unordered(FILES_AT_ONCE)
            .try_collect()
            .await
    }

    async fn copy_file(&self, remote: &str, entry: &Entry, to: &Path) -> Result<()> {
        let report = |position| {
            let size = entry.size.max(position);
            (self.on_event)(DragEvent::Read { remote: remote.into(), position, size });
        };
        self.storage.download(remote, to, true, report).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use butterfile_core::{Auth, ConnectOptions, Connection, MemoryHostKeys, Secret};
    use butterfile_test_server::{Files, TestServer, USER};

    use super::*;

    /// What Finder does after a drop: it asks each promise to write itself to a place it chose.
    #[test]
    fn promises_write_files_and_folders() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let seen = events.clone();
        let target = std::env::temp_dir().join(format!("butterfile-promise-{}", std::process::id()));
        std::fs::create_dir_all(&target).unwrap();
        let (_server, _connection, drag) = runtime.block_on(async {
            let server = TestServer::start(Files::sample()).await.unwrap();
            let options = ConnectOptions {
                host: server.address.ip().to_string(),
                port: server.address.port(),
                user: USER.into(),
                auth: Auth::Password(Secret::new(server.password.clone())),
            };
            let connection = Connection::connect(options, Arc::new(MemoryHostKeys::new(|_| true))).await.unwrap();
            let sftp = connection.open_sftp().await.unwrap();
            let files = sftp.list("/site").await.unwrap().into_iter();
            let files = files.filter(|e| e.name == "assets" || e.name == "backup-5mb.bin");
            let files: Vec<_> = files.map(|entry| DragFile { remote: format!("/site/{}", entry.name), entry }).collect();
            assert_eq!(files.len(), 2);
            let drag = prepare(sftp.into(), files, Arc::new(move |event| seen.lock().unwrap().push(event))).await.unwrap();
            (server, connection, drag)
        });
        let queue = NSOperationQueue::new();
        for file in drag.files {
            let promise = Promise::new(drag.remote.clone(), file, queue.clone());
            let provider = NSFilePromiseProvider::new();
            let kind = ns_string!("public.data");
            let name: Retained<NSString> = unsafe { msg_send![&*promise, filePromiseProvider: &*provider, fileNameForType: kind] };
            let name = name.to_string();
            // Finder may choose another name when this one is taken.
            let url = NSURL::fileURLWithPath(&NSString::from_str(target.join(format!("{name} 2")).to_str().unwrap()));
            let failed = Arc::new(AtomicBool::new(true));
            let result = failed.clone();
            let done = block2::RcBlock::new(move |error: *mut NSError| result.store(!error.is_null(), Ordering::SeqCst));
            let _: () = unsafe {
                msg_send![&*promise, filePromiseProvider: &*provider, writePromiseToURL: &*url, completionHandler: &*done]
            };
            assert!(!failed.load(Ordering::SeqCst), "{name}: {:?}", events.lock().unwrap());
        }
        assert_eq!(std::fs::metadata(target.join("backup-5mb.bin 2")).unwrap().len(), 5 << 20);
        assert_eq!(std::fs::metadata(target.join("assets 2/icons/logo.png")).unwrap().len(), 48213);
        assert_eq!(events.lock().unwrap().last(), Some(&DragEvent::Finished { ok: true }));
        std::fs::remove_dir_all(target).unwrap();
    }
}
