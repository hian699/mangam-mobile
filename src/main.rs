fn main() {
    #[cfg(target_os = "ios")]
    mangam_mobile::run(gpui_kit::Application::with_platform(
        gpui_pre_ios::current_platform(false),
    ));
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    mangam_mobile::run(gpui_kit::application());
}
