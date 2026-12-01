use futures_util::Stream;
use winio_primitive::{DataEntry, DataFormat};

use crate::{Image, Result};

#[derive(Debug, Default, Clone)]
pub struct Data {
    pub(crate) entries: Vec<DataEntry<Image>>,
}

impl Data {
    pub fn new() -> Result<Self> {
        Ok(Self {
            entries: Vec::new(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub async fn insert(&mut self, entry: DataEntry<Image>) -> Result<()> {
        self.entries.push(entry);
        Ok(())
    }

    pub fn formats(&self) -> Result<impl Iterator<Item = DataFormat> + '_> {
        Ok(self.entries.iter().map(DataEntry::format))
    }

    pub fn into_stream(self) -> impl Stream<Item = Result<DataEntry<Image>>> + Unpin {
        futures_util::stream::iter(self.entries.into_iter().map(Ok))
    }
}
