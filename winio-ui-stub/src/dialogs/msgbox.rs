use std::future::Future;

use winio_handle::AsWindow;
use winio_primitive::{MessageBoxButton, MessageBoxResponse, MessageBoxStyle};

use crate::{
    Result,
    registry::{self, MessageBoxInvocation},
};

#[derive(Debug, Clone)]
pub struct MessageBox {
    title: String,
    message: String,
    instruction: String,
    style: MessageBoxStyle,
    buttons: MessageBoxButton,
    custom_buttons: Vec<CustomButton>,
}

impl Default for MessageBox {
    fn default() -> Self {
        Self::new()
    }
}

impl MessageBox {
    pub fn new() -> Self {
        Self {
            title: String::new(),
            message: String::new(),
            instruction: String::new(),
            style: MessageBoxStyle::None,
            buttons: MessageBoxButton::empty(),
            custom_buttons: Vec::new(),
        }
    }

    pub fn show(
        self,
        _parent: Option<impl AsWindow>,
    ) -> Result<impl Future<Output = Result<MessageBoxResponse>> + 'static> {
        let invocation = MessageBoxInvocation {
            title: self.title,
            message: self.message,
            instruction: self.instruction,
            style: self.style,
            buttons: self.buttons,
            custom_buttons: self
                .custom_buttons
                .into_iter()
                .map(|b| (b.result, b.label))
                .collect(),
        };
        let res = registry::with_registry_mut(|r| {
            r.last_message_box = Some(invocation);
            r.mock_message_box
                .pop_front()
                .unwrap_or(MessageBoxResponse::Ok)
        });
        Ok(std::future::ready(Ok(res)))
    }

    pub fn message(&mut self, msg: impl AsRef<str>) {
        self.message = msg.as_ref().to_string();
    }

    pub fn title(&mut self, title: impl AsRef<str>) {
        self.title = title.as_ref().to_string();
    }

    pub fn instruction(&mut self, instr: impl AsRef<str>) {
        self.instruction = instr.as_ref().to_string();
    }

    pub fn style(&mut self, style: MessageBoxStyle) {
        self.style = style;
    }

    pub fn buttons(&mut self, btns: MessageBoxButton) {
        self.buttons = btns;
    }

    pub fn custom_button(&mut self, btn: impl Into<CustomButton>) {
        self.custom_buttons.push(btn.into());
    }

    pub fn custom_buttons(&mut self, btns: impl IntoIterator<Item = impl Into<CustomButton>>) {
        self.custom_buttons.extend(btns.into_iter().map(Into::into));
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct CustomButton {
    pub(crate) result: u16,
    pub(crate) label: String,
}

impl CustomButton {
    pub fn new(result: u16, label: impl AsRef<str>) -> Self {
        Self {
            result,
            label: label.as_ref().to_string(),
        }
    }
}
