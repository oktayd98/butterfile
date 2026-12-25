use std::{
    ffi::c_void,
    ptr,
    sync::{
        Arc, Mutex, Once, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use butterfile_core::{Entry, EntryKind, RemoteFile, Storage, windows_safe_name};
use tokio::runtime::Handle;
use windows::{
    Win32::{
        Foundation::{
            DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, DV_E_FORMATETC,
            DV_E_LINDEX, E_NOTIMPL, E_POINTER, FILETIME, GlobalFree, HGLOBAL,
            OLE_E_ADVISENOTSUPPORTED, S_FALSE, S_OK, STG_E_ACCESSDENIED, STG_E_INVALIDFUNCTION,
            STG_E_READFAULT,
        },
        Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL},
        System::{
            Com::{
                CoIncrementMTAUsage, DATADIR_GET, DVASPECT_CONTENT, FORMATETC, IAdviseSink, IBindCtx,
                IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, ISequentialStream_Impl,
                IStream, IStream_Impl, LOCKTYPE, STATFLAG, STATSTG, STGC, STGMEDIUM, STGMEDIUM_0,
                STGTY_STREAM, STREAM_SEEK, STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
                TYMED_HGLOBAL, TYMED_ISTREAM,
            },
            DataExchange::RegisterClipboardFormatW,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::{
                DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, IDropSource,
                IDropSource_Impl, OleInitialize,
            },
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::Shell::{
            CFSTR_FILECONTENTS, CFSTR_FILEDESCRIPTORW, CFSTR_PREFERREDDROPEFFECT, FD_ATTRIBUTES,
            FD_FILESIZE, FD_PROGRESSUI, FD_UNICODE, FD_WRITESTIME, FILEDESCRIPTORW,
            IDataObjectAsyncCapability, IDataObjectAsyncCapability_Impl, SHCreateStdEnumFmtEtc,
        },
    },
    core::{AgileReference, BOOL, Error, HRESULT, PCWSTR, Ref, Result, implement},
};

use crate::{DragEvent, DragFile, OnEvent, Outcome};

/// A data object prepared for dragging; can be moved to the UI thread.
pub struct PreparedDrag {
    object: AgileReference<IDataObject>,
    copying: Arc<AtomicBool>,
}

/// Creates the data object in the multithreaded COM apartment (MTA).
///
/// If the object were created on the UI thread, every read by Explorer would run on that thread and
/// freeze the window while waiting for the network.
pub async fn prepare(storage: Storage, files: Vec<DragFile>, on_event: OnEvent) -> Result<PreparedDrag> {
    static KEEP_MTA: Once = Once::new();
    // Kept for the whole process so that threads without an apartment count as part of the MTA.
    KEEP_MTA.call_once(|| drop(unsafe { CoIncrementMTAUsage() }));

    let runtime = Handle::current();
    let copying = Arc::new(AtomicBool::new(false));
    let shared = copying.clone();
    let object = tokio::task::spawn_blocking(move || {
        let object: IDataObject = RemoteData {
            remote: Remote { storage, runtime, on_event },
            files,
            items: OnceLock::new(),
            copying: shared,
        }
        .into();
        AgileReference::new(&object)
    })
    .await
    .expect("could not create the data object")?;
    Ok(PreparedDrag { object, copying })
}

impl PreparedDrag {
    /// Starts the drag and waits until the drop. Must be called on the window's thread while the
    /// left mouse button is down; window messages are still processed while waiting.
    pub fn run(self) -> Result<Outcome> {
        unsafe {
            OleInitialize(None)?;
            let object = self.object.resolve()?;
            let source: IDropSource = DropSource.into();
            let mut effect = DROPEFFECT_NONE;
            let result = DoDragDrop(&object, &source, DROPEFFECT_COPY, &mut effect);
            result.ok()?;
            Ok(if result != DRAGDROP_S_DROP {
                Outcome::Cancelled
            } else if self.copying.load(Ordering::SeqCst) {
                Outcome::Copying
            } else if effect == DROPEFFECT_NONE {
                Outcome::Cancelled
            } else {
                Outcome::Copied
            })
        }
    }

    /// A data object usable on the current thread; for the clipboard and tests.
    pub fn data_object(&self) -> Result<IDataObject> {
        self.object.resolve()
    }
}

#[implement(IDropSource)]
struct DropSource;

impl IDropSource_Impl for DropSource_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys & MK_LBUTTON == MODIFIERKEYS_FLAGS(0) {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[derive(Clone)]
struct Remote {
    storage: Storage,
    runtime: Handle,
    on_event: OnEvent,
}

impl Remote {
    fn fail(&self, remote: &str, error: &butterfile_core::Error) -> Error {
        (self.on_event)(DragEvent::Failed { remote: remote.into(), message: error.to_string() });
        let code = match error {
            butterfile_core::Error::PermissionDenied(_) => STG_E_ACCESSDENIED,
            _ => STG_E_READFAULT,
        };
        Error::new(code, error.to_string())
    }
}

struct Item {
    remote: String,
    relative: String,
    entry: Entry,
}

/// `Agile = false`: the object reaches other threads through a proxy, so calls run in the MTA.
#[implement(IDataObject, IDataObjectAsyncCapability, Agile = false)]
struct RemoteData {
    remote: Remote,
    files: Vec<DragFile>,
    items: OnceLock<Vec<Item>>,
    copying: Arc<AtomicBool>,
}

fn format(name: PCWSTR) -> u16 {
    unsafe { RegisterClipboardFormatW(name) as u16 }
}

fn supported() -> [FORMATETC; 3] {
    let entry = |name, tymed| FORMATETC {
        cfFormat: format(name),
        ptd: ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed,
    };
    [
        entry(CFSTR_FILEDESCRIPTORW, TYMED_HGLOBAL.0 as u32),
        entry(CFSTR_FILECONTENTS, TYMED_ISTREAM.0 as u32),
        entry(CFSTR_PREFERREDDROPEFFECT, TYMED_HGLOBAL.0 as u32),
    ]
}

/// A movable memory block holding the `header` bytes followed by the `items` array.
fn global<T: Copy>(header: &[u8], items: &[T]) -> Result<STGMEDIUM> {
    unsafe {
        let handle: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, header.len() + size_of_val(items))?;
        let target = GlobalLock(handle).cast::<u8>();
        if target.is_null() {
            let error = Error::from_thread();
            let _ = GlobalFree(Some(handle));
            return Err(error);
        }
        ptr::copy_nonoverlapping(header.as_ptr(), target, header.len());
        ptr::copy_nonoverlapping(
            items.as_ptr().cast::<u8>(),
            target.add(header.len()),
            size_of_val(items),
        );
        let _ = GlobalUnlock(handle);
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: handle },
            pUnkForRelease: Default::default(),
        })
    }
}

impl RemoteData {
    /// Scans folders when first asked; starting a drag does not wait for the network.
    fn items(&self) -> Result<&[Item]> {
        if let Some(items) = self.items.get() {
            return Ok(items);
        }
        let start = Instant::now();
        let mut items = Vec::new();
        for file in &self.files {
            let name = windows_safe_name(&file.entry.name);
            if file.entry.kind == EntryKind::Dir {
                let children = self
                    .remote
                    .runtime
                    .block_on(self.remote.storage.walk(&file.remote))
                    .map_err(|e| self.remote.fail(&file.remote, &e))?;
                items.push(Item {
                    remote: file.remote.clone(),
                    relative: name.clone(),
                    entry: file.entry.clone(),
                });
                items.extend(children.into_iter().map(|child| {
                    let parts = child.relative.iter().map(|part| windows_safe_name(part));
                    let relative =
                        std::iter::once(name.clone()).chain(parts).collect::<Vec<_>>().join("\\");
                    Item { remote: child.remote, relative, entry: child.entry }
                }));
            } else {
                items.push(Item {
                    remote: file.remote.clone(),
                    relative: name,
                    entry: file.entry.clone(),
                });
            }
        }
        // If two threads scanned at the same time, the first result stays and `lindex` values
        // remain consistent.
        let items = self.items.get_or_init(|| items);
        (self.remote.on_event)(DragEvent::Described {
            items: items.len(),
            millis: start.elapsed().as_millis() as u64,
        });
        Ok(items)
    }

    fn descriptors(&self) -> Result<STGMEDIUM> {
        let items = self.items()?;
        let descriptors =
            items.iter().map(descriptor).collect::<Result<Vec<FILEDESCRIPTORW>>>()?;
        global(&(items.len() as u32).to_ne_bytes(), &descriptors)
    }

    fn contents(&self, index: i32) -> Result<STGMEDIUM> {
        let item = usize::try_from(index)
            .ok()
            .and_then(|index| self.items().ok()?.get(index))
            .filter(|item| item.entry.kind != EntryKind::Dir)
            .ok_or(DV_E_LINDEX)?;
        let stream: IStream = RemoteStream {
            remote: self.remote.clone(),
            path: item.remote.clone(),
            size: item.entry.size,
            state: Mutex::default(),
        }
        .into();
        Ok(STGMEDIUM {
            tymed: TYMED_ISTREAM.0 as u32,
            u: STGMEDIUM_0 { pstm: std::mem::ManuallyDrop::new(Some(stream)) },
            pUnkForRelease: Default::default(),
        })
    }
}

fn descriptor(item: &Item) -> Result<FILEDESCRIPTORW> {
    let mut name = [0u16; 260];
    let wide: Vec<u16> = item.relative.encode_utf16().collect();
    if wide.len() >= name.len() {
        // The format is limited to 259 characters. A truncated name could overwrite another file,
        // so refuse explicitly.
        return Err(Error::new(STG_E_INVALIDFUNCTION, format!("the path is too long: {}", item.relative)));
    }
    name[..wide.len()].copy_from_slice(&wide);

    let is_dir = item.entry.kind == EntryKind::Dir;
    let mut flags = FD_ATTRIBUTES.0 | FD_PROGRESSUI.0 | FD_UNICODE.0;
    let mut written = FILETIME::default();
    if let Some(seconds) = item.entry.modified {
        flags |= FD_WRITESTIME.0;
        let ticks = (u64::from(seconds) + 11_644_473_600) * 10_000_000;
        written = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    }
    if !is_dir {
        flags |= FD_FILESIZE.0;
    }
    Ok(FILEDESCRIPTORW {
        dwFlags: flags as u32,
        dwFileAttributes: if is_dir { FILE_ATTRIBUTE_DIRECTORY.0 } else { FILE_ATTRIBUTE_NORMAL.0 },
        ftLastWriteTime: written,
        nFileSizeHigh: (item.entry.size >> 32) as u32,
        nFileSizeLow: item.entry.size as u32,
        cFileName: name,
        ..Default::default()
    })
}

impl IDataObject_Impl for RemoteData_Impl {
    fn GetData(&self, requested: *const FORMATETC) -> Result<STGMEDIUM> {
        self.QueryGetData(requested).ok()?;
        let requested = unsafe { &*requested };
        if requested.cfFormat == format(CFSTR_FILEDESCRIPTORW) {
            self.descriptors()
        } else if requested.cfFormat == format(CFSTR_FILECONTENTS) {
            self.contents(requested.lindex)
        } else {
            global(&[], &[DROPEFFECT_COPY.0])
        }
    }

    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
        Err(DV_E_FORMATETC.into())
    }

    fn QueryGetData(&self, requested: *const FORMATETC) -> HRESULT {
        let Some(requested) = (unsafe { requested.as_ref() }) else { return E_POINTER };
        let matches = supported().iter().any(|format| {
            format.cfFormat == requested.cfFormat
                && format.tymed & requested.tymed != 0
                && requested.dwAspect == DVASPECT_CONTENT.0
        });
        if matches { S_OK } else { DV_E_FORMATETC }
    }

    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        if let Some(out) = unsafe { out.as_mut() } {
            out.ptd = ptr::null_mut();
        }
        E_NOTIMPL
    }

    fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
        if direction != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        unsafe { SHCreateStdEnumFmtEtc(&supported()) }
    }

    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _: u32) -> Result<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

/// This interface lets Explorer copy on its own background thread.
impl IDataObjectAsyncCapability_Impl for RemoteData_Impl {
    fn SetAsyncMode(&self, _: BOOL) -> Result<()> {
        Ok(())
    }

    fn GetAsyncMode(&self) -> Result<BOOL> {
        Ok(true.into())
    }

    fn StartOperation(&self, _: Ref<IBindCtx>) -> Result<()> {
        self.copying.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn InOperation(&self) -> Result<BOOL> {
        Ok(self.copying.load(Ordering::SeqCst).into())
    }

    fn EndOperation(&self, result: HRESULT, _: Ref<IBindCtx>, _: u32) -> Result<()> {
        self.copying.store(false, Ordering::SeqCst);
        (self.remote.on_event)(DragEvent::Finished { ok: result.is_ok() });
        Ok(())
    }
}

#[derive(Default)]
struct StreamState {
    file: Option<RemoteFile>,
    /// The position the target wants to read.
    position: u64,
    /// The position of the open remote file.
    at: u64,
}

#[implement(IStream, Agile = false)]
struct RemoteStream {
    remote: Remote,
    path: String,
    size: u64,
    state: Mutex<StreamState>,
}

impl RemoteStream {
    fn read(&self, buffer: &mut [u8]) -> butterfile_core::Result<usize> {
        let mut state = self.state.lock().unwrap();
        let state = &mut *state;
        self.remote.runtime.block_on(async {
            // The file is opened only when it is really going to be read.
            let file = match &mut state.file {
                Some(file) => file,
                none => none.insert(self.remote.storage.open_read(&self.path).await?),
            };
            if state.at != state.position {
                file.seek(state.position).await?;
                state.at = state.position;
            }
            let read = file.read(buffer).await?;
            state.at += read as u64;
            state.position = state.at;
            Ok(read)
        })
    }
}

impl ISequentialStream_Impl for RemoteStream_Impl {
    fn Read(&self, target: *mut c_void, len: u32, read: *mut u32) -> HRESULT {
        if target.is_null() {
            return E_POINTER;
        }
        let buffer = unsafe { std::slice::from_raw_parts_mut(target.cast::<u8>(), len as usize) };
        let result = RemoteStream::read(self, buffer);
        if let Some(read) = unsafe { read.as_mut() } {
            *read = result.as_ref().map_or(0, |n| *n as u32);
        }
        match result {
            Ok(n) => {
                (self.remote.on_event)(DragEvent::Read {
                    remote: self.path.clone(),
                    position: self.state.lock().unwrap().position,
                    size: self.size,
                });
                if n == buffer.len() { S_OK } else { S_FALSE }
            }
            Err(error) => self.remote.fail(&self.path, &error).code(),
        }
    }

    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

impl IStream_Impl for RemoteStream_Impl {
    fn Seek(&self, offset: i64, origin: STREAM_SEEK, position: *mut u64) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        let base = match origin {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => state.position,
            STREAM_SEEK_END => self.size,
            _ => return Err(STG_E_INVALIDFUNCTION.into()),
        };
        state.position = base.checked_add_signed(offset).ok_or(STG_E_INVALIDFUNCTION)?;
        if let Some(position) = unsafe { position.as_mut() } {
            *position = state.position;
        }
        Ok(())
    }

    fn Stat(&self, stat: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        let stat = unsafe { stat.as_mut() }.ok_or(E_POINTER)?;
        *stat = STATSTG { r#type: STGTY_STREAM.0 as u32, cbSize: self.size, ..Default::default() };
        Ok(())
    }

    fn SetSize(&self, _: u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }

    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }

    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }

    fn Clone(&self) -> Result<IStream> {
        Err(E_NOTIMPL.into())
    }
}
