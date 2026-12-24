use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use russh::{
    Channel, ChannelId, MethodKind, MethodSet,
    server::{self, Auth, Msg, Session},
};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, Packet, SftpHandle, SftpString, Status,
    StatusCode, Version,
};

use crate::{
    CODE, Files, Login, USER,
    files::{Node, normalize},
};

/// The most items OpenSSH returns in a single READDIR reply.
const READDIR_BATCH: usize = 100;
/// The most bytes OpenSSH returns in a single READ reply.
const MAX_READ: u32 = 255 * 1024;

pub struct Server {
    pub files: Files,
    pub password: Arc<str>,
    pub posix_rename: bool,
    pub login: Login,
}

impl server::Server for Server {
    type Handler = SshSession;

    fn new_client(&mut self, _: Option<SocketAddr>) -> SshSession {
        SshSession {
            files: self.files.clone(),
            password: self.password.clone(),
            posix_rename: self.posix_rename,
            login: self.login,
            asked: 0,
            channels: HashMap::new(),
            shells: HashMap::new(),
        }
    }
}

pub struct SshSession {
    files: Files,
    password: Arc<str>,
    posix_rename: bool,
    login: Login,
    /// Questions asked so far.
    asked: usize,
    channels: HashMap<ChannelId, Channel<Msg>>,
    /// Open shells and their lines that have not been submitted with Enter yet.
    shells: HashMap<ChannelId, Vec<u8>>,
}

/// Like OpenSSH, names the methods again. The library would leave out the one that failed.
fn refuse(login: Login) -> Auth {
    Auth::Reject { proceed_with_methods: Some(login.methods()), partial_success: false }
}

const PROMPT: &str = "\x1b[32mdemo@server\x1b[0m:~$ ";

/// Not a real shell: it knows three commands, enough to try the terminal path. Runs nothing.
fn answer(line: &str) -> String {
    match line.split_once(' ').unwrap_or((line, "")) {
        ("", _) => String::new(),
        ("echo", rest) => format!("{rest}\r\n"),
        ("seq", count) => {
            let count: u32 = count.trim().parse().unwrap_or(0);
            (1..=count.min(1_000_000)).map(|i| format!("{i}\r\n")).collect()
        }
        (other, _) => format!("{other}: not on the demo server (echo, seq, exit)\r\n"),
    }
}

impl server::Handler for SshSession {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        let right = user == USER && password == &*self.password;
        Ok(match self.login {
            Login::Password if right => Auth::Accept,
            Login::PasswordThenCode if right => Auth::Reject {
                proceed_with_methods: Some(MethodSet::from(&[MethodKind::KeyboardInteractive][..])),
                partial_success: true,
            },
            _ => refuse(self.login),
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<server::Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let questions: &[(&'static str, &str)] = match self.login {
            Login::Password => return Ok(refuse(self.login)),
            Login::Questions => &[("Password: ", &self.password)],
            Login::QuestionsWithCode => &[("Password: ", &self.password), ("Verification code: ", CODE)],
            Login::PasswordThenCode => &[("Verification code: ", CODE)],
        };
        if let Some(mut response) = response {
            let given = response.next().unwrap_or_default();
            let wanted = self.asked.checked_sub(1).and_then(|at| questions.get(at));
            if user != USER || wanted.is_none_or(|(_, right)| given != right.as_bytes()) {
                self.asked = 0;
                return Ok(refuse(self.login));
            }
        } else {
            self.asked = 0;
        }
        let Some((text, _)) = questions.get(self.asked) else {
            return Ok(Auth::Accept);
        };
        self.asked += 1;
        Ok(Auth::Partial {
            name: "".into(),
            instructions: "".into(),
            prompts: vec![((*text).into(), false)].into(),
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        id: ChannelId,
        _: &str,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(id)
    }

    async fn shell_request(&mut self, id: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        self.channels.remove(&id);
        self.shells.insert(id, Vec::new());
        session.channel_success(id)?;
        session.data(id, PROMPT)
    }

    async fn data(&mut self, id: ChannelId, data: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        let Some(line) = self.shells.get_mut(&id) else {
            return Ok(());
        };
        let mut out = Vec::new();
        let mut exit = false;
        for &byte in data {
            match byte {
                b'\r' => {
                    let text = String::from_utf8_lossy(&std::mem::take(line)).into_owned();
                    out.extend_from_slice(b"\r\n");
                    if text.trim() == "exit" {
                        exit = true;
                        break;
                    }
                    out.extend_from_slice(answer(text.trim()).as_bytes());
                    out.extend_from_slice(PROMPT.as_bytes());
                }
                0x7f => {
                    if line.pop().is_some() {
                        out.extend_from_slice(b"\x08 \x08");
                    }
                }
                byte => {
                    line.push(byte);
                    out.push(byte);
                }
            }
        }
        session.data(id, out)?;
        if exit {
            self.shells.remove(&id);
            session.close(id)?;
        }
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        match self.channels.remove(&id) {
            Some(channel) if name == "sftp" => {
                session.channel_success(id)?;
                let sftp = SftpSession {
                    files: self.files.clone(),
                    posix_rename: self.posix_rename,
                    handles: HashMap::new(),
                    next: 0,
                };
                russh_sftp::server::run(channel.into_stream(), sftp).await;
            }
            _ => session.channel_failure(id)?,
        }
        Ok(())
    }
}

enum Open {
    File(Node),
    /// The path, and what was not sent yet.
    Dir(String, std::vec::IntoIter<(String, Node)>),
}

struct SftpSession {
    files: Files,
    posix_rename: bool,
    handles: HashMap<Vec<u8>, Open>,
    next: u32,
}

impl SftpSession {
    fn insert(&mut self, id: u32, open: Open) -> Handle {
        self.next += 1;
        let handle = self.next.to_be_bytes().to_vec();
        self.handles.insert(handle.clone(), open);
        Handle { id, handle: handle.into() }
    }

    fn attributes(&self, path: &SftpString) -> Result<FileAttributes, StatusCode> {
        let path = self.files.resolve(&normalize(&path.to_string_lossy()));
        self.files.target(&path).map(|node| self.files.attributes(&path, &node)).ok_or(StatusCode::NoSuchFile)
    }

    fn file(&self, handle: &SftpHandle) -> Result<&Node, StatusCode> {
        match self.handles.get(handle.as_bytes()) {
            Some(Open::File(node)) => Ok(node),
            _ => Err(StatusCode::Failure),
        }
    }
}

/// An SSH string (length, then bytes) and what follows it.
fn text(data: &[u8]) -> Option<(String, &[u8])> {
    let (length, rest) = data.split_first_chunk::<4>()?;
    let (text, rest) = rest.split_at_checked(u32::from_be_bytes(*length) as usize)?;
    Some((String::from_utf8_lossy(text).into_owned(), rest))
}

fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

impl russh_sftp::server::Handler for SftpSession {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn init(&mut self, _: u32, _: HashMap<String, String>) -> Result<Version, StatusCode> {
        let mut version = Version::new();
        if self.posix_rename {
            version.extensions.insert("posix-rename@openssh.com".into(), "1".into());
        }
        Ok(version)
    }

    async fn extended(&mut self, id: u32, request: String, data: Vec<u8>) -> Result<Packet, StatusCode> {
        if !self.posix_rename || request != "posix-rename@openssh.com" {
            return Err(StatusCode::OpUnsupported);
        }
        let (from, rest) = text(&data).ok_or(StatusCode::BadMessage)?;
        let (to, _) = text(rest).ok_or(StatusCode::BadMessage)?;
        self.files.replace(&normalize(&from), &normalize(&to)).map(|_| Packet::Status(ok(id)))
    }

    async fn open(
        &mut self,
        id: u32,
        filename: SftpString,
        flags: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, StatusCode> {
        let path = normalize(&filename.to_string_lossy());
        let node = match self.files.get(&path) {
            Some(Node::Dir) => return Err(StatusCode::Failure),
            Some(_) if flags.contains(OpenFlags::CREATE | OpenFlags::EXCLUDE) => {
                return Err(StatusCode::Failure);
            }
            Some(_) if flags.contains(OpenFlags::TRUNCATE) => self.files.create(&path)?,
            Some(node) => node,
            None if flags.contains(OpenFlags::CREATE) => self.files.create(&path)?,
            None => return Err(StatusCode::NoSuchFile),
        };
        Ok(self.insert(id, Open::File(node)))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, StatusCode> {
        self.handles.remove(handle.as_bytes()).map(|_| ok(id)).ok_or(StatusCode::Failure)
    }

    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, StatusCode> {
        Ok(Data { id, data: self.file(&handle)?.read(offset, len.min(MAX_READ))? })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, StatusCode> {
        let Node::Bytes(bytes) = self.file(&handle)? else {
            return Err(StatusCode::PermissionDenied);
        };
        let mut bytes = bytes.lock().unwrap();
        let start = offset as usize;
        let end = start + data.len();
        if bytes.len() < end {
            bytes.resize(end, 0);
        }
        bytes[start..end].copy_from_slice(&data);
        Ok(ok(id))
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, StatusCode> {
        Ok(Attrs { id, attrs: self.attributes(&path)? })
    }

    async fn lstat(&mut self, id: u32, path: SftpString) -> Result<Attrs, StatusCode> {
        let path = normalize(&path.to_string_lossy());
        let node = self.files.get(&path).ok_or(StatusCode::NoSuchFile)?;
        Ok(Attrs { id, attrs: self.files.attributes(&path, &node) })
    }

    async fn setstat(
        &mut self,
        id: u32,
        path: SftpString,
        attrs: FileAttributes,
    ) -> Result<Status, StatusCode> {
        self.files.change(&normalize(&path.to_string_lossy()), &attrs).map(|_| ok(id))
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, StatusCode> {
        Ok(Attrs { id, attrs: self.file(&handle)?.attributes("") })
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Result<Handle, StatusCode> {
        let path = normalize(&path.to_string_lossy());
        let children = self.files.children(&path).ok_or(StatusCode::NoSuchFile)?;
        Ok(self.insert(id, Open::Dir(self.files.resolve(&path), children.into_iter())))
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, StatusCode> {
        let Some(Open::Dir(path, rest)) = self.handles.get_mut(handle.as_bytes()) else {
            return Err(StatusCode::Failure);
        };
        let files: Vec<File> = rest
            .take(READDIR_BATCH)
            .map(|(name, node)| {
                let attrs = self.files.attributes(&format!("{}/{name}", path.trim_end_matches('/')), &node);
                File::new(name, attrs)
            })
            .collect();
        if files.is_empty() { Err(StatusCode::Eof) } else { Ok(Name { id, files }) }
    }

    async fn remove(&mut self, id: u32, path: SftpString) -> Result<Status, StatusCode> {
        self.files.remove_file(&normalize(&path.to_string_lossy())).map(|_| ok(id))
    }

    async fn rmdir(&mut self, id: u32, path: SftpString) -> Result<Status, StatusCode> {
        self.files.remove_dir(&normalize(&path.to_string_lossy())).map(|_| ok(id))
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: SftpString,
        _: FileAttributes,
    ) -> Result<Status, StatusCode> {
        self.files.make_dir(&normalize(&path.to_string_lossy())).map(|_| ok(id))
    }

    async fn realpath(&mut self, id: u32, path: SftpString) -> Result<Name, StatusCode> {
        Ok(Name { id, files: vec![File::dummy(self.files.resolve(&normalize(&path.to_string_lossy())))] })
    }

    async fn rename(
        &mut self,
        id: u32,
        from: SftpString,
        to: SftpString,
    ) -> Result<Status, StatusCode> {
        let from = normalize(&from.to_string_lossy());
        let to = normalize(&to.to_string_lossy());
        self.files.rename(&from, &to).map(|_| ok(id))
    }
}
