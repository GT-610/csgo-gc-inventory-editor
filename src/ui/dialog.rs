//! A modal dialog layer.
//!
//! iced has no `Modal` widget, so a dialog is a [`Stack`]: the scrim covers the
//! window and swallows clicks (otherwise the grid underneath would react to a
//! click that was meant to dismiss the dialog), and the panel floats above it.
//!
//! Only destructive or irreversible confirmations belong here. Anything the
//! user can undo in place stays inline, so the flow does not keep stopping.

use iced::widget::{button, center, column, container, mouse_area, opaque, row, text};
use iced::{Background, Border, Color, Element, Fill, Length};

/// The visible frame of a dialog: a title, a message, and the action row.
pub(crate) struct Dialog<'a, Message> {
    pub title: String,
    pub message: String,
    pub confirm: String,
    pub cancel: String,
    /// Rendered with the danger style; used for destructive actions.
    pub destructive: bool,
    pub on_confirm: Message,
    pub on_cancel: Message,
    /// Extra detail lines, shown under the message in a dimmer colour.
    pub details: Vec<String>,
    /// Replaces the message text when a dialog needs richer content.
    custom_body: Option<Element<'a, Message>>,
}

impl<'a, Message: Clone + 'a> Dialog<'a, Message> {
    pub(crate) fn new(
        title: impl Into<String>,
        message: impl Into<String>,
        confirm: impl Into<String>,
        cancel: impl Into<String>,
        on_confirm: Message,
        on_cancel: Message,
    ) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            confirm: confirm.into(),
            cancel: cancel.into(),
            destructive: false,
            on_confirm,
            on_cancel,
            details: Vec::new(),
            custom_body: None,
        }
    }

    pub(crate) fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub(crate) fn details(mut self, details: Vec<String>) -> Self {
        self.details = details;
        self
    }

    /// Replaces the plain message with a custom body, keeping the action row.
    pub(crate) fn body(mut self, body: Element<'a, Message>) -> Self {
        self.custom_body = Some(body);
        self
    }

    fn panel(self) -> Element<'a, Message> {
        let mut body = column![text(self.title).size(20)].spacing(12);
        body = body.push(match self.custom_body {
            Some(custom) => custom,
            None => text(self.message)
                .size(14)
                .color(Color::from_rgb8(206, 211, 220))
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .into(),
        });
        if !self.details.is_empty() {
            let details = column(self.details.into_iter().map(|line| {
                text(line)
                    .size(13)
                    .color(Color::from_rgb8(150, 155, 164))
                    .into()
            }))
            .spacing(4);
            body = body.push(details);
        }
        let confirm = if self.destructive {
            button(text(self.confirm)).style(button::danger)
        } else {
            button(text(self.confirm)).style(button::primary)
        };
        body = body.push(
            row![
                button(text(self.cancel))
                    .style(button::secondary)
                    .on_press(self.on_cancel),
                confirm.on_press(self.on_confirm),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        );

        container(body)
            .width(Length::Fixed(420.0))
            .padding(20)
            .style(|_theme| container::Style {
                background: Some(Background::Color(Color::from_rgb8(40, 44, 52))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// Stacks the dialog over `content`.
    pub(crate) fn show_over(self, content: Element<'a, Message>) -> Element<'a, Message> {
        let scrim = mouse_area(
            container(text(""))
                .width(Fill)
                .height(Fill)
                .style(|_theme| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.55))),
                    ..container::Style::default()
                }),
        )
        // Clicking the scrim cancels, which is what users expect from a dialog.
        .on_press(self.on_cancel.clone());

        iced::widget::stack![content, scrim, opaque(center(opaque(self.panel()))),].into()
    }
}
