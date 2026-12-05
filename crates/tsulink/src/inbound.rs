//! Nhận kết nối vào mà không để một máy lạ làm nghẽn cổng nghe (`THREAT_MODEL.md` mục 3.1, phiếu DP-0007 N1).
//!
//! Phần mở đầu của mỗi kết nối (bắt tay TLS, tin đầu tiên) chạy trong tác vụ riêng, có trần tổng [`MAX_PENDING`] và
//! trần theo địa chỉ [`MAX_PENDING_PER_IP`]. Chạm trần thì bỏ kết nối chờ LÂU NHẤT chứ không từ chối kết nối mới: máy
//! thật bắt tay xong trong mili giây, còn kết nối treo thì đứng yên - nên kết nối treo luôn là thứ bị bỏ.

use crate::Error;
use crate::transport::check_addr;
use std::collections::VecDeque;
use std::future::Future;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{Instant, sleep_until};

/// Số kết nối đang mở đầu cùng lúc, mọi địa chỉ.
pub(crate) const MAX_PENDING: usize = 64;
/// Số kết nối đang mở đầu cùng lúc từ một địa chỉ.
pub(crate) const MAX_PENDING_PER_IP: usize = 8;

/// Các kết nối đang mở đầu. Huỷ đối tượng ⇒ đóng hết.
pub(crate) struct Inbound<T> {
    jobs: JoinSet<Option<T>>,
    pending: VecDeque<(IpAddr, AbortHandle)>,
}

impl<T: Send + 'static> Inbound<T> {
    pub(crate) fn new() -> Self {
        Self {
            jobs: JoinSet::new(),
            pending: VecDeque::new(),
        }
    }

    /// Kết nối kế tiếp có `prelude` trả `Some`; `Ok(None)` = tới `deadline`. Địa chỉ ngoài mạng nội bộ bị đóng im lặng
    /// (L1). Huỷ giữa chừng an toàn: kết nối đang mở đầu còn nguyên cho lần gọi sau.
    pub(crate) async fn next<F, Fut>(
        &mut self,
        tcp: &TcpListener,
        deadline: Instant,
        allow_loopback: bool,
        prelude: F,
    ) -> Result<Option<T>, Error>
    where
        F: Fn(TcpStream, SocketAddr) -> Fut,
        Fut: Future<Output = Option<T>> + Send + 'static,
    {
        loop {
            tokio::select! {
                // `deadline` xét TRƯỚC: kẻ dội kết nối không giữ được cổng mở quá hạn (L4).
                biased;
                () = sleep_until(deadline) => return Ok(None),
                Some(done) = self.jobs.join_next() => {
                    if let Ok(Some(t)) = done {
                        return Ok(Some(t));
                    }
                }
                conn = tcp.accept() => match conn {
                    Ok((s, addr)) if check_addr(addr, allow_loopback).is_ok() => {
                        // Như phía gọi (`transport::connect_with`): thiếu ⇒ Nagle + ACK trễ dừng ~40 ms mỗi lượt hỏi-đáp
                        // (đo N4: bắt tay 180 ms). Lỗi đặt cờ không làm hỏng kết nối - chỉ chậm hơn.
                        let _ = s.set_nodelay(true);
                        self.make_room(addr.ip());
                        let job = self.jobs.spawn(prelude(s, addr));
                        self.pending.push_back((addr.ip(), job));
                    }
                    Ok(_) => {}
                    // Bên kia bỏ ngang trước khi ta nhận: không phải lỗi của cổng nghe.
                    Err(e) if matches!(
                        e.kind(),
                        ErrorKind::ConnectionAborted | ErrorKind::ConnectionReset | ErrorKind::Interrupted
                    ) => {}
                    Err(e) => return Err(Error::Io(e.kind())),
                },
            }
        }
    }

    fn make_room(&mut self, ip: IpAddr) {
        self.pending.retain(|(_, job)| !job.is_finished());
        let same_ip = self.pending.iter().filter(|(p, _)| *p == ip).count();
        let oldest = if same_ip >= MAX_PENDING_PER_IP {
            self.pending.iter().position(|(p, _)| *p == ip)
        } else if self.pending.len() >= MAX_PENDING {
            Some(0)
        } else {
            None
        };
        if let Some((_, job)) = oldest.and_then(|i| self.pending.remove(i)) {
            job.abort();
        }
    }
}
