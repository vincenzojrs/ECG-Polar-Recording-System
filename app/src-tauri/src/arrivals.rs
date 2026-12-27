//! Ora di ricezione delle notifiche, presa appena arrivano.

use futures::channel::mpsc::{unbounded, UnboundedReceiver};
use futures::{Stream, StreamExt};
use tauri::async_runtime::{spawn, JoinHandle};

/// Un'attività a parte legge la sorgente e segna l'ora di ogni elemento: chi li
/// elabora può restare in attesa di un comando senza spostare gli orari.
pub struct Arrivals<T> {
    receiver: UnboundedReceiver<(i64, T)>,
    task: JoinHandle<()>,
}

impl<T: Send + 'static> Arrivals<T> {
    pub fn new(
        mut source: impl Stream<Item = T> + Send + Unpin + 'static,
        now: impl Fn() -> i64 + Send + 'static,
    ) -> Self {
        let (sender, receiver) = unbounded();
        let task = spawn(async move {
            while let Some(item) = source.next().await {
                if sender.unbounded_send((now(), item)).is_err() {
                    break;
                }
            }
        });
        Self { receiver, task }
    }

    /// Si può interrompere senza perdere elementi, quindi va bene in `select!`.
    pub async fn next(&mut self) -> Option<(i64, T)> {
        self.receiver.next().await
    }
}

impl<T> Drop for Arrivals<T> {
    fn drop(&mut self) {
        self.task.abort();
    }
}
