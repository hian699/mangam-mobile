use gpui_kit::{
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants as _},
    },
    *,
};

#[derive(Default)]
struct Probe {
    tapped: bool,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .gap_4()
            .px_4()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Hiên Truyện"),
            )
            .child(if self.tapped {
                "Đã nhận thao tác"
            } else {
                "GPUI Kit 0.13.0"
            })
            .child(
                Button::new("probe-tap")
                    .primary()
                    .label("Kiểm tra thao tác")
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.tapped = !view.tapped;
                        cx.notify();
                    })),
            )
    }
}

pub fn run(application: Application) {
    application.with_assets(gpui_kit::assets::Assets).run(|cx| {
        // Kit probes desktop font families during init. Android's Roboto is
        // not in GPUI's fallback stack, so register a known fallback first.
        #[cfg(target_os = "android")]
        if let Err(error) =
            cx.text_system()
                .add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!(
                    "../assets/NotoSans-Regular.ttf"
                ))])
        {
            log::error!("Could not load the bundled Noto Sans fallback: {error:#}");
            return;
        }
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Probe::default())
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    use gpui_mobile::android::jni;

    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("HienTruyenProbe"),
    );
    jni::install_panic_hook();
    jni::init_platform(&app);
    let Some(platform) = jni::shared_platform() else {
        log::error!("Android platform did not initialize");
        return;
    };
    run(Application::with_platform(platform.into_rc()));
}
