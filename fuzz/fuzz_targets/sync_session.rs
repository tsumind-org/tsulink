//! Một phiên đồng bộ trọn vẹn (`sync::run`) với máy kia gửi byte tuỳ ý: khung độ dài + JSON, lô bản ghi, tin Automerge,
//! bảng khối và khối tệp. Mô phỏng thiết bị đã ghép đôi nhưng hỏng/độc (mTLS đã qua, nội dung không tin được).
//! Byte đầu chọn vai và có xin tệp hay không; phần còn lại là luồng máy kia gửi tới, hết luồng = máy kia đóng kết nối.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::OnceLock;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tsulink::devices::Access;
use tsulink::sync::automerge::AutoCommit;
use tsulink::sync::table::{InMemoryRowStore, Replica};
use tsulink::sync::{self, Role, SyncConfig, SyncData};

/// Đọc từ dữ liệu fuzz, ghi vào hư không.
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

fn scratch() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("tsulink-fuzz-{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("thư mục tạm");
        d
    })
}

fuzz_target!(|data: &[u8]| {
    let Some((&flags, stream)) = data.split_first() else {
        return;
    };
    let role = if flags & 1 == 0 {
        Role::Initiator
    } else {
        Role::Responder
    };
    let cfg = SyncConfig {
        app: "vn.tsumind.fuzz".into(),
        schema_version: 1,
    };
    let replica = Replica::new("A".repeat(64), InMemoryRowStore::new().expect("kho"));
    let mut docs = BTreeMap::from([("d1".to_owned(), AutoCommit::new())]);
    let files = |_: &str| -> Option<PathBuf> { None };
    let mut wanted = Vec::new();
    if flags & 2 != 0 {
        let dest = scratch().join("nhan.bin");
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_file(scratch().join("nhan.bin.tsulink-part"));
        wanted.push(("0".repeat(64), dest));
    }
    // Bit 2-3: quyền của máy kia (ADR-0008) - phủ cả nhánh bỏ bản ghi và tài liệu nháp.
    let access = match (flags >> 2) & 3 {
        0 => Access::ReadWrite,
        1 => Access::ReadOnly,
        _ => Access::Limited {
            tables: vec!["t".into()],
            docs: vec!["d1".into()],
        },
    };
    let mut peer = Peer(Cursor::new(stream));
    let mut progress = |_: &str, _: u64, _: u64| {};
    let _ = runtime().block_on(sync::run(
        &mut peer,
        role,
        &cfg,
        &"B".repeat(64),
        SyncData {
            replica: &replica,
            docs: &mut docs,
            files: &files,
            wanted,
            access,
        },
        1_800_000_000_000,
        &mut progress,
    ));
});
