//! A reader the test drives (`Reader` port): each run's sender, how many
//! runs started and how many ended (dropped or finished).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use spectra_rt::sync::mpsc::UnboundedSender;

use super::reader::{Event, Reader};

#[derive(Default)]
pub struct Driven {
    tx: Mutex<Option<UnboundedSender<Event>>>,
    pub runs: Mutex<usize>,
    /// No reader or no enrolled finger on this machine (`Reader::present`).
    pub gone: std::sync::atomic::AtomicBool,
    ended: Arc<Mutex<usize>>,
}

struct Ended(Arc<Mutex<usize>>);
impl Drop for Ended {
    fn drop(&mut self) {
        *self.0.lock().unwrap() += 1;
    }
}

impl Reader for Driven {
    fn present(&self) -> spectra_rt::BoxFuture<'static, bool> {
        let gone = self.gone.load(std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move { !gone })
    }

    fn verify(&self, tx: UnboundedSender<Event>) -> spectra_rt::BoxFuture<'static, ()> {
        *self.tx.lock().unwrap() = Some(tx);
        *self.runs.lock().unwrap() += 1;
        let ended = Ended(self.ended.clone());
        Box::pin(async move {
            let _ended = ended;
            std::future::pending::<()>().await;
        })
    }
}

impl Driven {
    /// The current run reports `e`.
    pub fn send(&self, e: Event) {
        let _ = self.tx.lock().unwrap().as_ref().expect("a run").send(e);
    }

    pub async fn ended(&self, n: usize) -> bool {
        for _ in 0..100 {
            if *self.ended.lock().unwrap() >= n {
                return true;
            }
            spectra_rt::time::sleep(Duration::from_millis(10)).await;
        }
        false
    }

    pub async fn started(&self, n: usize) -> bool {
        for _ in 0..100 {
            if *self.runs.lock().unwrap() >= n {
                return true;
            }
            spectra_rt::time::sleep(Duration::from_millis(10)).await;
        }
        false
    }
}
