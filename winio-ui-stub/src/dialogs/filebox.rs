use std::{ffi::OsString, future::Future};

use winio_handle::AsWindow;

use crate::{
    Result,
    registry::{self, FileBoxInvocation},
};

#[derive(Debug, Default, Clone)]
pub struct FileBox {
    title: String,
    filename: String,
    filters: Vec<FileFilter>,
}

impl FileBox {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(&mut self, title: impl AsRef<str>) {
        self.title = title.as_ref().to_string();
    }

    pub fn filename(&mut self, filename: impl AsRef<str>) {
        self.filename = filename.as_ref().to_string();
    }

    pub fn filters(&mut self, filters: impl IntoIterator<Item = FileFilter>) {
        self.filters = filters.into_iter().collect();
    }

    pub fn add_filter(&mut self, filter: impl Into<FileFilter>) {
        self.filters.push(filter.into());
    }

    fn record_invocation(&self) {
        let invocation = FileBoxInvocation {
            title: self.title.clone(),
            filename: self.filename.clone(),
            filters: self
                .filters
                .iter()
                .map(|f| (f.name.clone(), f.pattern.clone()))
                .collect(),
        };
        registry::with_registry_mut(|r| {
            r.last_file_box = Some(invocation);
        });
    }

    pub fn open(
        self,
        _parent: Option<impl AsWindow>,
    ) -> Result<impl Future<Output = Result<Option<OsString>>> + 'static> {
        self.record_invocation();
        let res = registry::with_registry_mut(|r| r.mock_file_open.pop_front().flatten());
        Ok(std::future::ready(Ok(res)))
    }

    pub fn open_multiple(
        self,
        _parent: Option<impl AsWindow>,
    ) -> Result<impl Future<Output = Result<Vec<OsString>>> + 'static> {
        self.record_invocation();
        let res = registry::with_registry_mut(|r| {
            r.mock_file_open_multiple.pop_front().unwrap_or_default()
        });
        Ok(std::future::ready(Ok(res)))
    }

    pub fn open_folder(
        self,
        _parent: Option<impl AsWindow>,
    ) -> Result<impl Future<Output = Result<Option<OsString>>> + 'static> {
        self.record_invocation();
        let res = registry::with_registry_mut(|r| r.mock_file_open_folder.pop_front().flatten());
        Ok(std::future::ready(Ok(res)))
    }

    pub fn save(
        self,
        _parent: Option<impl AsWindow>,
    ) -> Result<impl Future<Output = Result<Option<OsString>>> + 'static> {
        self.record_invocation();
        let res = registry::with_registry_mut(|r| r.mock_file_save.pop_front().flatten());
        Ok(std::future::ready(Ok(res)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFilter {
    pub(crate) name: String,
    pub(crate) pattern: String,
}

impl FileFilter {
    pub fn new(name: impl AsRef<str>, pattern: impl AsRef<str>) -> Self {
        Self {
            name: name.as_ref().to_string(),
            pattern: pattern.as_ref().to_string(),
        }
    }
}
