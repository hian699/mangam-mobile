mod api;
mod art;
mod ui;

use gpui_kit::Application;

pub fn run(application: Application) {
    application.with_assets(gpui_kit::assets::Assets).run(|cx| {
        #[cfg(target_os = "android")]
        if let Err(error) =
            cx.text_system()
                .add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!(
                    "../assets/NotoSans-Regular.ttf"
                ))])
        {
            log::error!("Unable to register Android fallback font: {error:#}");
            return;
        }
        gpui_kit::init(cx);
        ui::open_window(cx);
    });
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    use gpui_mobile::android::jni;
    android_logger::init_once(android_logger::Config::default().with_tag("HienTruyen"));
    if let Some(path) = app.internal_data_path() {
        ui::set_data_directory(path);
    }
    jni::install_panic_hook();
    jni::init_platform(&app);
    if let Some(platform) = jni::shared_platform() {
        run(Application::with_platform(platform.into_rc()));
    } else {
        log::error!("Android GPUI platform did not initialize");
    }
}
