fn main() -> Result<(), parallax::Error> {
    parallax::run(|cx| {
        mangam_mobile::launch(cx);
        mangam_mobile::open_window(cx);
    })
}
