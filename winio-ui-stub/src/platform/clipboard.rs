use winio_primitive::DataEntry;

use crate::{
    Data, Result,
    registry::{self, StubSignal},
};

#[derive(Debug)]
pub struct Clipboard {
    on_change: StubSignal<()>,
}

impl Clipboard {
    pub fn new() -> Result<Self> {
        let on_change = StubSignal::new();
        registry::with_registry_mut(|r| r.add_clipboard_listener(&on_change));
        Ok(Self { on_change })
    }

    pub async fn read(&mut self) -> Result<Option<Data>> {
        Ok(registry::with_registry(|r| {
            r.clipboard_entries.as_ref().map(|entries| Data {
                entries: entries.clone(),
            })
        }))
    }

    pub async fn write(&mut self, data: &Data) -> Result<()> {
        let signals = registry::with_registry_mut(|r| {
            r.clipboard_entries = Some(data.entries.clone());
            r.take_clipboard_signals()
        });
        for sig in signals {
            sig.push(());
        }
        Ok(())
    }

    pub fn clear(&mut self) -> Result<()> {
        let signals = registry::with_registry_mut(|r| {
            r.clipboard_entries = None;
            r.take_clipboard_signals()
        });
        for sig in signals {
            sig.push(());
        }
        Ok(())
    }

    pub async fn get_text() -> Result<Option<String>> {
        Ok(registry::with_registry(|r| {
            r.clipboard_entries.as_ref().and_then(|entries| {
                entries.iter().find_map(|entry| match entry {
                    DataEntry::Text(s) => Some(s.clone()),
                    _ => None,
                })
            })
        }))
    }

    pub async fn set_text(text: impl AsRef<str>) -> Result<()> {
        let text = text.as_ref().to_string();
        let signals = registry::with_registry_mut(|r| {
            r.clipboard_entries = Some(vec![DataEntry::Text(text)]);
            r.take_clipboard_signals()
        });
        for sig in signals {
            sig.push(());
        }
        Ok(())
    }

    pub async fn wait_change(&self) {
        self.on_change.wait().await
    }
}
