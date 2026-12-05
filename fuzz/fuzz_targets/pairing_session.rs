//! B4 - tin ghép đôi `tsulink-pair/1` (Hello, Reply, Commit, Reveal, Confirm) từ máy chưa ghép đôi đã qua TLS: cả bốn
//! vai (máy hiện QR, máy quét QR, máy được gọi so mã số, máy gọi so mã số). Byte đầu chọn vai, phần còn lại là luồng
//! máy kia gửi tới. Bất biến: không panic, không lưu quá một thiết bị.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::Cursor;
use std::pin::Pin;
use std::sync::OnceLock;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

struct Peer<'a>(Cursor<&'a [u8]>);

impl AsyncRead for Peer<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Peer<'_> {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Poll::Ready(Ok(buf.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("runtime")
    })
}

fuzz_target!(|data: &[u8]| {
    let Some((&role, stream)) = data.split_first() else {
        return;
    };
    let mut peer = Peer(Cursor::new(stream));
    runtime().block_on(tsulink::fuzzing::pairing(&mut peer, role, 1_800_000_000));
});
