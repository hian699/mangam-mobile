fn main() {
    #[cfg(target_os = "ios")]
    hien_truyen_gpui_probe::run(gpui_kit::Application::with_platform(
        gpui_pre_ios::current_platform(false),
    ));

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    hien_truyen_gpui_probe::run(gpui_kit::application());
}
