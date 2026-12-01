use std::{io, ops::Deref, time::Duration};

use compio::{compat::Adapter, runtime::Runtime};

pub struct CompioAdapter {
    runtime: Runtime,
}

impl Deref for CompioAdapter {
    type Target = Runtime;

    fn deref(&self) -> &Self::Target {
        &self.runtime
    }
}

impl Adapter for CompioAdapter {
    fn new(runtime: Runtime) -> io::Result<Self> {
        Ok(Self { runtime })
    }

    async fn wait(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.runtime.poll_with(timeout);
        Ok(())
    }

    fn clear(&self) -> io::Result<()> {
        Ok(())
    }
}
