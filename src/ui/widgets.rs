use gpui_kit::{
    component::{Icon, input::Input},
    *,
};

pub(super) use gpui_kit::component::{
    ActiveTheme, Disableable, Sizable,
    button::{Button, ButtonVariants},
};
pub(super) use gpui_kit::prelude::FluentBuilder;

pub(super) fn icon(name: &str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg"))
}

pub(super) struct AppBar {
    leading: Option<AnyElement>,
    title: Option<AnyElement>,
    action: Option<AnyElement>,
    background: Option<Background>,
}

impl AppBar {
    pub(super) fn new() -> Self {
        Self {
            leading: None,
            title: None,
            action: None,
            background: None,
        }
    }
    pub(super) fn leading(mut self, control: impl IntoElement) -> Self {
        self.leading = Some(control.into_any_element());
        self
    }
    pub(super) fn title(self, title: impl Into<SharedString>) -> Self {
        self.title_content(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
    }
    pub(super) fn title_content(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }
    pub(super) fn action(mut self, control: impl IntoElement) -> Self {
        self.action = Some(control.into_any_element());
        self
    }
    pub(super) fn bg(mut self, color: impl Into<Background>) -> Self {
        self.background = Some(color.into());
        self
    }
    pub(super) fn when(self, condition: bool, edit: impl FnOnce(Self) -> Self) -> Self {
        if condition { edit(self) } else { self }
    }
    pub(super) fn render(self, cx: &App) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .min_h(px(56.))
            .items_center()
            .gap_2()
            .px_4()
            .bg(self
                .background
                .unwrap_or_else(|| cx.theme().background.into()))
            .border_b_1()
            .border_color(cx.theme().border)
            .children(self.leading)
            .child(div().min_w_0().flex_1().children(self.title))
            .children(self.action)
    }
}

pub(super) struct Heading;
impl Heading {
    pub(super) fn h1(title: impl Into<SharedString>) -> Div {
        div()
            .text_2xl()
            .font_weight(FontWeight::SEMIBOLD)
            .child(title.into())
    }
    pub(super) fn h3(title: impl Into<SharedString>) -> Div {
        div()
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .child(title.into())
    }
    pub(super) fn h2(title: impl Into<SharedString>) -> Div {
        div()
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD)
            .child(title.into())
    }
}

pub(super) struct CopyText;
impl CopyText {
    pub(super) fn body(value: impl Into<SharedString>) -> Div {
        div().text_base().child(value.into())
    }
    pub(super) fn caption(value: impl Into<SharedString>) -> Div {
        div().text_sm().child(value.into())
    }
    pub(super) fn muted(value: impl Into<SharedString>) -> Div {
        Self::body(value)
    }
}

pub(super) fn field(label: &'static str, input: Input) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(label),
        )
        .child(input.with_size(px(48.)).aria_label(label))
}
