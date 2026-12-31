use std::{
    io,
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
    time::Duration,
};

use async_channel::{Receiver, TryRecvError};
use gpui_kit::BackgroundExecutor;

/// Poll completion from GPUI's scheduler. Completing a channel receive on
/// the writer thread would wake the foreground scheduler from that thread.
pub(crate) async fn receive<T>(result: Receiver<T>, executor: &BackgroundExecutor) -> Option<T> {
    loop {
        match result.try_recv() {
            Ok(value) => return Some(value),
            Err(TryRecvError::Closed) => return None,
            Err(TryRecvError::Empty) => executor.timer(Duration::from_millis(25)).await,
        }
    }
}

struct Queue<T> {
    pending: Option<T>,
    writing: bool,
    closed: bool,
}

/// One writer per profile file. The lock protects only the pending value,
/// so submission never waits for the file system.
pub(crate) struct Writer<T> {
    queue: Arc<(Mutex<Queue<T>>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> Writer<T> {
    pub(crate) fn new(mut write: impl FnMut(T) + Send + 'static) -> io::Result<Self> {
        let queue = Arc::new((
            Mutex::new(Queue {
                pending: None,
                writing: false,
                closed: false,
            }),
            Condvar::new(),
        ));
        let worker_queue = queue.clone();
        let worker = thread::Builder::new()
            .name("profile-writer".into())
            .spawn(move || {
                let (queue, wake) = &*worker_queue;
                let mut state = queue.lock().unwrap();
                loop {
                    if let Some(pending) = state.pending.take() {
                        state.writing = true;
                        drop(state);
                        write(pending);
                        state = queue.lock().unwrap();
                        state.writing = false;
                        wake.notify_all();
                    } else if state.closed {
                        break;
                    } else {
                        state = wake.wait(state).unwrap();
                    }
                }
            })?;
        Ok(Self {
            queue,
            worker: Some(worker),
        })
    }

    pub(crate) fn submit(&self, value: T, merge: impl FnOnce(&mut T, T)) {
        let (queue, wake) = &*self.queue;
        let mut state = queue.lock().unwrap();
        if let Some(pending) = &mut state.pending {
            merge(pending, value);
        } else {
            state.pending = Some(value);
        }
        wake.notify_one();
    }

    pub(crate) fn flush(&self) {
        let (queue, wake) = &*self.queue;
        drop(
            wake.wait_while(queue.lock().unwrap(), |state| {
                state.writing || state.pending.is_some()
            })
            .unwrap(),
        );
    }
}

impl<T> Drop for Writer<T> {
    fn drop(&mut self) {
        let (queue, wake) = &*self.queue;
        queue.lock().unwrap().closed = true;
        wake.notify_one();
        self.worker.take().unwrap().join().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::mpsc};

    use super::*;

    #[test]
    fn coalesces_pending_values_behind_a_slow_write_and_drains_in_order() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("recent.json");
        let (started, writes) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let destination = path.clone();
        let writer = Writer::new(move |value| {
            started.send(value).unwrap();
            if value == 1 {
                blocked.recv().unwrap();
            }
            crate::fs::write_json(&destination, &value).unwrap();
        })
        .unwrap();
        let enqueue = |value| writer.submit(value, |pending, next| *pending = next);

        enqueue(1);
        assert_eq!(writes.recv().unwrap(), 1);
        enqueue(2);
        enqueue(3);
        assert!(writes.try_recv().is_err());
        release.send(()).unwrap();
        drop(writer);

        assert_eq!(writes.into_iter().collect::<Vec<_>>(), [3]);
        assert_eq!(fs::read_to_string(path).unwrap(), "3\n");
    }
}
