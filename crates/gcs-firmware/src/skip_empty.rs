//! A serial port whose empty reads are left out.

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{Sleep, sleep};

/// This many empty reads in a row are read over at once, so that a flash of
/// thousands of answers isn't slowed down.
const QUICK_RETRIES: u32 = 10;
/// Before each further one, so that a port which only gives empty reads can't
/// keep a processor busy.
const PAUSE: Duration = Duration::from_millis(20);

/// Windows can end a serial read without any bytes while the port is fine. A
/// reader takes that for the end of the stream, which would stop a flash after
/// the erase. With `skip` such a read is done again. A port that is gone gives
/// an error on Windows, and every step of a flash has its own time limit.
#[derive(Debug)]
pub struct SkipEmpty<S> {
    inner: S,
    skip: bool,
    empty_reads: u32,
    pause: Option<Pin<Box<Sleep>>>,
}

impl<S> SkipEmpty<S> {
    pub fn new(inner: S, skip: bool) -> Self {
        Self {
            inner,
            skip,
            empty_reads: 0,
            pause: None,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for SkipEmpty<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        loop {
            if let Some(pause) = &mut self.pause {
                ready!(pause.as_mut().poll(cx));
                self.pause = None;
            }
            let before = buf.filled().len();
            ready!(Pin::new(&mut self.inner).poll_read(cx, buf))?;
            if buf.filled().len() > before {
                self.empty_reads = 0;
                return Poll::Ready(Ok(()));
            }
            if !self.skip || buf.remaining() == 0 {
                return Poll::Ready(Ok(()));
            }
            self.empty_reads = self.empty_reads.saturating_add(1);
            if self.empty_reads > QUICK_RETRIES {
                self.pause = Some(Box::pin(sleep(PAUSE)));
            }
        }
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for SkipEmpty<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
