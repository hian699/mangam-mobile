mod api;
mod art;
mod ui;

pub use ui::{launch, open_window};

parallax::android_main!(launch, open_window);
