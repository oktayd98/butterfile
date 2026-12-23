use bytes::{Bytes, BytesMut};
use futures_util::FutureExt;
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, client};

use crate::{Connection, Error, Result};

/// Small packets that arrive back to back are delivered as one chunk up to this size.
const BATCH: usize = 64 * 1024;

/// The writing end of an open shell.
pub struct Terminal {
    channel: ChannelWriteHalf<client::Msg>,
}

/// Output of the shell. The server stops too while it is not read, so very fast output does not
/// pile up in memory.
pub struct TerminalOutput {
    channel: ChannelReadHalf,
    early: BytesMut,
    closed: bool,
}

impl Connection {
    /// Opens an interactive shell on the same connection as the file operations.
    pub async fn open_terminal(&self, columns: u32, rows: u32) -> Result<(Terminal, TerminalOutput)> {
        let (mut read, write) = self.session_channel().await?.split();
        write.request_pty(true, "xterm-256color", columns, rows, 0, 0, &[]).await?;
        write.request_shell(true).await?;

        let mut early = BytesMut::new();
        let mut accepted = 0;
        while accepted < 2 {
            match read.wait().await {
                Some(ChannelMsg::Success) => accepted += 1,
                Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                    early.extend_from_slice(&data);
                }
                Some(ChannelMsg::Failure | ChannelMsg::Close) | None => return Err(Error::TerminalDenied),
                Some(_) => {}
            }
        }
        Ok((Terminal { channel: write }, TerminalOutput { channel: read, early, closed: false }))
    }
}

impl Terminal {
    pub async fn write(&self, data: impl Into<Bytes>) -> Result<()> {
        Ok(self.channel.data_bytes(data).await?)
    }

    pub async fn resize(&self, columns: u32, rows: u32) -> Result<()> {
        Ok(self.channel.window_change(columns, rows, 0, 0).await?)
    }

    pub async fn close(&self) -> Result<()> {
        Ok(self.channel.close().await?)
    }
}

impl TerminalOutput {
    /// The next output; `None` once the shell closes.
    pub async fn next(&mut self) -> Option<Bytes> {
        let mut batch = std::mem::take(&mut self.early);
        while batch.is_empty() {
            if self.closed {
                return None;
            }
            match self.channel.wait().await? {
                ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                    batch.extend_from_slice(&data);
                }
                ChannelMsg::Close => return None,
                _ => {}
            }
        }
        // Also take packets that are already here, without waiting for more.
        while batch.len() < BATCH {
            match self.channel.wait().now_or_never() {
                Some(Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. })) => {
                    batch.extend_from_slice(&data);
                }
                Some(Some(ChannelMsg::Close) | None) => {
                    self.closed = true;
                    break;
                }
                None => break,
                Some(Some(_)) => {}
            }
        }
        Some(batch.freeze())
    }
}
