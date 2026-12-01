use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
    time::Duration,
};

use futures_util::future::{Either, select};

use crate::Result;

#[derive(Debug)]
struct TimerInner {
    enabled: Cell<bool>,
    generation: Cell<u64>,
    next_waiter_id: Cell<usize>,
    wakers: RefCell<Vec<(usize, Waker)>>,
}

impl TimerInner {
    fn bump(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        let wakers = std::mem::take(&mut *self.wakers.borrow_mut());
        for (_, w) in wakers {
            w.wake();
        }
    }
}

struct GenChangeFuture {
    inner: Rc<TimerInner>,
    seen_gen: u64,
    waiter_id: usize,
}

impl Future for GenChangeFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.inner.generation.get() != self.seen_gen {
            self.inner
                .wakers
                .borrow_mut()
                .retain(|(id, _)| *id != self.waiter_id);
            Poll::Ready(())
        } else {
            let mut wakers = self.inner.wakers.borrow_mut();
            if let Some((_, slot)) = wakers.iter_mut().find(|(id, _)| *id == self.waiter_id) {
                slot.clone_from(cx.waker());
            } else {
                wakers.push((self.waiter_id, cx.waker().clone()));
            }
            Poll::Pending
        }
    }
}

impl Drop for GenChangeFuture {
    fn drop(&mut self) {
        if let Ok(mut wakers) = self.inner.wakers.try_borrow_mut() {
            wakers.retain(|(id, _)| *id != self.waiter_id);
        }
    }
}

#[derive(Debug)]
pub struct Timer {
    duration: Duration,
    inner: Rc<TimerInner>,
}

impl Timer {
    pub fn new(duration: Duration) -> Result<Self> {
        Ok(Self {
            duration,
            inner: Rc::new(TimerInner {
                enabled: Cell::new(false),
                generation: Cell::new(0),
                next_waiter_id: Cell::new(1),
                wakers: RefCell::new(Vec::new()),
            }),
        })
    }

    pub fn start(&mut self) -> Result<()> {
        if !self.inner.enabled.replace(true) {
            self.inner.bump();
        }
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        if self.inner.enabled.replace(false) {
            self.inner.bump();
        }
        Ok(())
    }

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.inner.enabled.get())
    }

    fn wait_generation_change(&self, seen_gen: u64) -> GenChangeFuture {
        let waiter_id = self.inner.next_waiter_id.get();
        self.inner
            .next_waiter_id
            .set(waiter_id.wrapping_add(1).max(1));
        GenChangeFuture {
            inner: self.inner.clone(),
            seen_gen,
            waiter_id,
        }
    }

    pub async fn wait(&self) {
        loop {
            let gen_now = self.inner.generation.get();
            if !self.inner.enabled.get() {
                self.wait_generation_change(gen_now).await;
                continue;
            }
            let sleep = std::pin::pin!(compio::time::sleep(self.duration));
            let changed = std::pin::pin!(self.wait_generation_change(gen_now));
            match select(sleep, changed).await {
                Either::Left(((), _)) => {
                    if self.inner.enabled.get() && self.inner.generation.get() == gen_now {
                        return;
                    }
                }
                Either::Right(((), _)) => {
                    // Timer was stopped or restarted; re-evaluate state.
                }
            }
        }
    }
}
