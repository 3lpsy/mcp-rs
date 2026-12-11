use std::{
    future::Future,
    sync::{Arc, Mutex},
};

use tokio_util::{
    sync::CancellationToken,
    task::{TaskTracker, task_tracker::TaskTrackerToken},
};

#[derive(Clone, Default)]
pub struct Lifecycle {
    admission: Arc<Mutex<bool>>,
    tasks: TaskTracker,
    cancellation: CancellationToken,
}

impl Lifecycle {
    pub fn token(&self) -> CancellationToken {
        self.cancellation.clone()
    }

    pub fn track(&self) -> Option<TaskTrackerToken> {
        let closed = self
            .admission
            .lock()
            .unwrap_or_else(|value| value.into_inner());
        (!*closed).then(|| self.tasks.token())
    }

    pub async fn run_with<F: Future>(
        &self,
        future: F,
        request: CancellationToken,
    ) -> Option<F::Output> {
        let scope = self.track()?;
        let mut future = Box::pin(future);
        let result = tokio::select! {
            biased;
            _ = self.cancellation.cancelled() => None,
            _ = request.cancelled() => None,
            result = &mut future => Some(result),
        };
        // Owned span contexts must end before tracker completion admits exporter shutdown.
        drop(future);
        drop(scope);
        result
    }

    pub(crate) fn spawn<F>(&self, future: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let Some(scope) = self.track() else { return };
        let cancellation = self.cancellation.clone();
        tokio::spawn(async move {
            let mut future = Box::pin(future);
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => {},
                _ = &mut future => {},
            }
            drop(future);
            drop(scope);
        });
    }

    pub(crate) fn cancel(&self) {
        *self
            .admission
            .lock()
            .unwrap_or_else(|value| value.into_inner()) = true;
        self.tasks.close();
        self.cancellation.cancel();
    }

    pub(crate) async fn wait(&self) {
        self.tasks.close();
        self.tasks.wait().await;
    }

    pub fn pending(&self) -> usize {
        self.tasks.len()
    }
}

impl<F> hyper::rt::Executor<F> for Lifecycle
where
    F: Future + Send + 'static,
    F::Output: Send,
{
    fn execute(&self, future: F) {
        self.spawn(async move {
            let _ = future.await;
        });
    }
}
