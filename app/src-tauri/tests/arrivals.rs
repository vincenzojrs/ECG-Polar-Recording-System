use futures::channel::mpsc::unbounded;
use polarpap::arrivals::Arrivals;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Chi legge può essere occupato (un comando in attesa di risposta): l'ora di una
/// notifica resta quella del suo arrivo, non quella della lettura.
#[test]
fn l_ora_e_quella_di_arrivo_anche_se_si_legge_dopo() {
    tauri::async_runtime::block_on(async {
        let (sender, source) = unbounded();
        let clock = Arc::new(AtomicI64::new(100));
        let read = clock.clone();
        let mut arrivals = Arrivals::new(source, move || read.load(Ordering::SeqCst));
        let pause = || tokio::time::sleep(Duration::from_millis(50));

        sender.unbounded_send("primo").unwrap();
        pause().await;
        clock.store(200, Ordering::SeqCst);
        sender.unbounded_send("secondo").unwrap();
        pause().await;
        clock.store(9_000, Ordering::SeqCst);

        assert_eq!(arrivals.next().await, Some((100, "primo")));
        assert_eq!(arrivals.next().await, Some((200, "secondo")));
        drop(sender);
        assert_eq!(arrivals.next().await, None);
    });
}
