//! Gửi sự kiện về Dart đúng thứ tự mà không chặn luồng gọi.
#![forbid(unsafe_code)]

use flutter_rust_bridge::DartFnFuture;
use tokio::sync::mpsc;
use tsulink::node;

/// Bọc callback Dart thành hàm gửi không chờ. Một tác vụ duy nhất gọi Dart lần lượt: mỗi sự kiện một tác vụ riêng thì
/// runtime nhiều luồng có thể giao đảo thứ tự (tiến độ giật lùi).
pub(crate) fn sender<T: Send + 'static>(
    call: impl Fn(T) -> DartFnFuture<()> + Send + Sync + 'static,
) -> impl Fn(T) + Send + Sync + 'static {
    let (tx, mut rx) = mpsc::unbounded_channel();
    if let Ok(rt) = node::runtime() {
        rt.spawn(async move {
            while let Some(event) = rx.recv().await {
                // Tác vụ con: callback Dart ném lỗi (panic) không làm mất các sự kiện sau.
                let _ = tokio::spawn(call(event)).await;
            }
        });
    }
    move |event| {
        let _ = tx.send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc as std_mpsc;
    use std::time::Duration;

    #[test]
    fn giu_thu_tu_ke_ca_khi_lan_goi_truoc_cham_hoac_panic() {
        let (tx, rx) = std_mpsc::channel();
        let send = sender(move |i: u64| {
            let tx = tx.clone();
            Box::pin(async move {
                // Sự kiện chẵn chậm hơn sự kiện lẻ kế tiếp: gửi song song chắc chắn đảo thứ tự.
                if i.is_multiple_of(2) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                assert!(i != 7, "callback hỏng");
                tx.send(i).unwrap();
            })
        });
        (0..20).for_each(&send);
        drop(send);
        let got: Vec<u64> = rx.iter().collect();
        assert_eq!(got, (0..20).filter(|i| *i != 7).collect::<Vec<_>>());
    }
}
