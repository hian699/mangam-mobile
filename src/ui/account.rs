use super::*;
use crate::api::{Library, LibraryRow, Notification};
use gpui_kit::component::input::{Input, InputState};
use std::path::PathBuf;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum AppearanceChoice {
    #[default]
    System,
    Light,
    Dark,
}
static DATA_DIRECTORY: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
#[cfg(target_os = "android")]
pub(crate) fn set_data_directory(path: PathBuf) {
    let _ = DATA_DIRECTORY.set(path);
}
fn preference_file() -> Option<PathBuf> {
    let folder = DATA_DIRECTORY.get().cloned().or_else(|| {
        #[cfg(windows)]
        {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .map(|p| p.join("HienTruyen"))
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join("Library/Application Support/HienTruyen"))
        }
        #[cfg(not(any(windows, target_os = "macos", target_os = "ios")))]
        {
            None
        }
    })?;
    Some(folder.join("appearance"))
}
impl AppearanceChoice {
    pub(super) fn load() -> Self {
        match preference_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .as_deref()
        {
            Some("light") => Self::Light,
            Some("dark") => Self::Dark,
            _ => Self::System,
        }
    }
    fn save(self) -> std::io::Result<()> {
        let file = preference_file().ok_or(std::io::ErrorKind::NotFound)?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(
            file,
            match self {
                Self::System => "system",
                Self::Light => "light",
                Self::Dark => "dark",
            },
        )
    }
}

pub(super) struct Login {
    identifier: Entity<InputState>,
    password: Entity<InputState>,
    error: Option<&'static str>,
}
#[derive(Default)]
pub(super) struct InboxView {
    rows: Vec<Notification>,
    next: Option<String>,
    busy: bool,
    error: Option<Failure>,
}

impl Reader {
    pub(super) fn open_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.account_busy || self.account.is_some() {
            return;
        }
        let identifier =
            cx.new(|cx| InputState::new(window, cx).placeholder("Email hoặc tên người dùng"));
        let password = cx.new(|cx| InputState::new(window, cx).masked(true));
        self.push(
            Screen::Login(Login {
                identifier,
                password,
                error: None,
            }),
            cx,
        );
    }
    fn login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.account_busy {
            return;
        }
        let id = self.top().id;
        let Some(Screen::Login(view)) = self.find(id) else {
            return;
        };
        let identifier = view.identifier.read(cx).value().trim().to_owned();
        let password = view.password.read(cx).value().to_string();
        if !(3..=255).contains(&identifier.len()) || password.is_empty() || password.len() > 1024 {
            view.error = Some("Kiểm tra tên đăng nhập và mật khẩu.");
            cx.notify();
            return;
        }
        view.error = None;
        view.password
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.account_busy = true;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.login(&identifier, &password) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.account_busy = false;
                match result {
                    Ok(account) => {
                        let limited = account.must_change_password;
                        this.account = Some(account);
                        if this.top().id == id {
                            this.back(cx);
                        }
                        if limited && !matches!(this.top().screen, Screen::Settings) {
                            this.push(Screen::Settings, cx);
                        } else if !limited {
                            if matches!(this.top().screen, Screen::Reading(_)) {
                                this.retry_reader_entry(cx);
                            } else if matches!(this.top().screen, Screen::Detail(_)) {
                                this.refresh_follow(cx);
                                this.load_detail_resume(cx);
                            }
                        }
                    }
                    Err(error) => {
                        if let Some(Screen::Login(view)) = this.find(id) {
                            view.error = Some(match error {
                                Failure::SignIn => "Tên đăng nhập hoặc mật khẩu không đúng.",
                                Failure::Restricted => {
                                    "Kiểm tra xác nhận email hoặc trạng thái tài khoản trên web."
                                }
                                _ => error.text(),
                            });
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn logout(&mut self, cx: &mut Context<Self>) {
        if self.account_busy {
            return;
        }
        self.account_busy = true;
        self.account_error = None;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.logout() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.account_busy = false;
                match result {
                    Ok(()) => {
                        this.account = None;
                        this.follow_state.clear();
                        this.clear_private_readers(cx);
                        this.push(Screen::Settings, cx);
                    }
                    Err(error) => this.account_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn login_view(&self, view: &Login, cx: &Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .max_w(px(440.))
            .mx_auto()
            .py_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(Heading::h1("Đăng nhập"))
            .child(CopyText::body(
                "Đăng nhập để đồng bộ truyện theo dõi và lịch sử đọc.",
            ))
            .child(field(
                "Email hoặc tên người dùng",
                Input::new(&view.identifier).disabled(self.account_busy),
            ))
            .child(field(
                "Mật khẩu",
                Input::new(&view.password).disabled(self.account_busy),
            ))
            .when_some(view.error, |d, error| {
                d.child(CopyText::body(error).text_color(cx.theme().danger))
            })
            .child(
                Button::new("login-submit")
                    .primary()
                    .with_size(px(48.))
                    .disabled(self.account_busy)
                    .label(if self.account_busy {
                        "Đang đăng nhập…"
                    } else {
                        "Đăng nhập"
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.login(window, cx))),
            )
            .child(self.action(
                "login-recovery",
                "Đăng ký hoặc đặt lại mật khẩu",
                |this, _, cx| this.open_site(&["auth"], cx),
                cx,
            ))
    }
    pub(super) fn open_site(&self, path: &[&str], cx: &App) {
        if let Ok(gateway) = &self.gateway
            && let Ok(url) = gateway.site(path)
        {
            cx.open_url(url.as_str());
        }
    }
    pub(super) fn settings_view(&self, cx: &Context<Self>) -> impl IntoElement {
        let palette = [
            ("system", "Theo thiết bị", AppearanceChoice::System),
            ("light", "Sáng", AppearanceChoice::Light),
            ("dark", "Tối", AppearanceChoice::Dark),
        ];
        let appearance =
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(Heading::h2("Giao diện"))
                .child(div().flex().flex_wrap().gap_2().children(palette.map(
                    |(id, label, choice)| {
                        Button::new(id)
                            .with_size(px(48.))
                            .label(label)
                            .when(self.appearance_choice == choice, |b| b.primary())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.appearance_choice = choice;
                                this.preference_error = choice.save().is_err();
                                apply_theme(window, cx, choice);
                                window.refresh();
                                cx.notify();
                            }))
                    },
                )))
                .when(self.preference_error, |d| {
                    d.child(
                        CopyText::body("Không lưu được lựa chọn cho lần mở sau.")
                            .text_color(cx.theme().danger),
                    )
                });
        let mut account = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(Heading::h2("Tài khoản"));
        if let Some(user) = &self.account {
            account = account.child(CopyText::body(
                user.display_name
                    .as_ref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&user.username)
                    .clone(),
            ));
            if user.must_change_password {
                account = account
                    .child(CopyText::body(
                        "Đổi mật khẩu trên Hiên Truyện để tiếp tục dùng tài khoản.",
                    ))
                    .child(self.action(
                        "change-password",
                        "Mở Hiên Truyện",
                        |this, _, cx| this.open_site(&["auth"], cx),
                        cx,
                    ));
            } else {
                for (id, kind) in [
                    ("following", Library::Following),
                    ("history", Library::History),
                ] {
                    account = account.child(self.action(
                        id,
                        kind.title(),
                        move |this, _, cx| this.open_library(kind, cx),
                        cx,
                    ));
                }
            }
            account = account.child(
                self.action(
                    "logout",
                    if self.account_busy {
                        "Đang đăng xuất…"
                    } else {
                        "Đăng xuất"
                    },
                    |this, _, cx| this.logout(cx),
                    cx,
                )
                .disabled(self.account_busy),
            );
        } else {
            account = account
                .child(CopyText::body("Bạn đang đọc với tư cách khách."))
                .child(
                    self.action(
                        "login",
                        "Đăng nhập",
                        |this, window, cx| this.open_login(window, cx),
                        cx,
                    )
                    .disabled(self.account_busy),
                );
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(560.))
            .mx_auto()
            .py_6()
            .gap_6()
            .child(Heading::h1("Cài đặt"))
            .child(appearance)
            .child(account.border_t_1().border_color(cx.theme().border).pt_5())
            .when_some(self.account_error, |d, error| {
                d.child(CopyText::body(error.text()).text_color(cx.theme().danger))
            })
    }
    fn open_library(&mut self, kind: Library, cx: &mut Context<Self>) {
        self.push(Screen::Library(kind, List::default()), cx);
        self.load_library(0, cx);
    }
    fn load_library(&mut self, offset: usize, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Library(kind, list)) = self.find(id) else {
            return;
        };
        if list.busy {
            return;
        }
        list.busy = true;
        list.error = None;
        let kind = *kind;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.library(kind, offset) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Screen::Library(_, list)) = this.find(id) {
                    list.busy = false;
                    match result {
                        Ok((rows, next)) => {
                            list.rows.extend(rows);
                            list.next = next;
                        }
                        Err(error) => list.error = Some(error),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn library_view(
        &self,
        kind: Library,
        list: &List<LibraryRow>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut body = div()
            .flex()
            .flex_col()
            .gap_3()
            .py_5()
            .child(Heading::h1(kind.title()));
        for row in &list.rows {
            let manga = row.manga.clone();
            let id: SharedString = format!("library-{}", manga.id).into();
            let title = manga.title.clone();
            let manga_id = manga.id.clone();
            let mut item = div()
                .flex()
                .flex_col()
                .items_start()
                .gap_2()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(Button::new(id).label(title).with_size(px(48.)).on_click(
                    cx.listener(move |this, _, _, cx| this.open_detail(manga.clone(), cx)),
                ));
            if let Some(chapter) = &row.chapter {
                let chapter: Chapter = chapter.clone().into();
                let page = row.last_page.unwrap_or(1).max(1);
                let id: SharedString = format!("resume-{}", chapter.id).into();
                item = item.child(
                    Button::new(id)
                        .label(format!("Đọc tiếp · {} · Trang {page}", chapter.label()))
                        .with_size(px(48.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_reader(chapter.clone(), manga_id.clone(), page, cx);
                        })),
                );
            }
            body = body.child(item);
        }
        if list.busy {
            body = body.child(CopyText::body("Đang tải…"));
        } else if let Some(error) = list.error {
            body = body.child(CopyText::body(error.text()));
        } else if list.rows.is_empty() {
            body = body.child(CopyText::body("Chưa có truyện nào trong danh sách này."));
        }
        if !list.busy && (list.error.is_some() || list.next.is_some()) {
            let offset = list.next.unwrap_or(0);
            body = body.child(self.action(
                "library-more",
                if list.error.is_some() {
                    "Thử lại"
                } else {
                    "Xem thêm"
                },
                move |this, _, cx| this.load_library(offset, cx),
                cx,
            ));
        }
        body
    }
    pub(super) fn refresh_follow(&mut self, cx: &mut Context<Self>) {
        if let Screen::Detail(detail) = &self.top().screen {
            self.update_follow(detail.manga.key().to_owned(), None, cx);
        }
    }
    fn update_follow(&mut self, key: String, desired: Option<bool>, cx: &mut Context<Self>) {
        if self.account_busy
            || !self
                .account
                .as_ref()
                .is_some_and(|a| !a.must_change_password)
        {
            return;
        }
        let origin = self.top().id;
        self.follow_state.remove(&key);
        let gateway = self.gateway.clone();
        let slug = key.clone();
        let task = cx.background_spawn(async move { gateway?.follow(&slug, desired) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.account.is_some() && this.find(origin).is_some() {
                    this.follow_state.insert(key, result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn follow_button(&self, key: &str, cx: &Context<Self>) -> impl IntoElement {
        let row = div().flex().flex_wrap().gap_2();
        let slug = key.to_owned();
        match (self.account.as_ref(), self.follow_state.get(key).copied()) {
            (None, _) => row.child(self.action(
                "follow-sign-in",
                "Đăng nhập để theo dõi",
                |this, window, cx| this.open_login(window, cx),
                cx,
            )),
            (Some(account), _) if account.must_change_password => row,
            (_, Some(Ok(following))) => row.child(self.action(
                "follow",
                if following {
                    "Bỏ theo dõi"
                } else {
                    "Theo dõi"
                },
                move |this, _, cx| this.update_follow(slug.clone(), Some(!following), cx),
                cx,
            )),
            (_, Some(Err(error))) => row.child(CopyText::body(error.text())).child(self.action(
                "follow-retry",
                "Tải lại trạng thái theo dõi",
                move |this, _, cx| this.update_follow(slug.clone(), None, cx),
                cx,
            )),
            _ => row.child(CopyText::body("Đang tải trạng thái theo dõi…")),
        }
    }
    pub(super) fn open_inbox(&mut self, cx: &mut Context<Self>) {
        self.push(Screen::Inbox(InboxView::default()), cx);
        self.load_inbox(None, None, cx);
    }
    fn load_inbox(&mut self, cursor: Option<String>, mark: Option<String>, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Inbox(view)) = self.find(id) else {
            return;
        };
        if view.busy {
            return;
        }
        view.busy = true;
        view.error = None;
        let replace = cursor.is_none();
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move {
            let gateway = gateway?;
            if let Some(id) = mark {
                gateway.read_notification(&id)?;
            }
            gateway.notifications(cursor.as_deref())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Screen::Inbox(view)) = this.find(id) {
                    view.busy = false;
                    match result {
                        Ok(inbox) => {
                            if replace {
                                view.rows = inbox.items;
                            } else {
                                view.rows.extend(inbox.items);
                            }
                            view.next = inbox.next_cursor;
                        }
                        Err(error) => view.error = Some(error),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn inbox_view(&self, view: &InboxView, cx: &Context<Self>) -> impl IntoElement {
        let mut body = div()
            .flex()
            .flex_col()
            .gap_3()
            .py_5()
            .child(Heading::h1("Thông báo"));
        for item in &view.rows {
            let mut row = div()
                .flex()
                .flex_col()
                .gap_2()
                .py_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(Heading::h3(item.title.clone()))
                .child(CopyText::body(item.body.clone()));
            if self
                .account
                .as_ref()
                .is_some_and(|a| !a.must_change_password)
                && !item.is_global
                && !item.is_read
            {
                let key = item.id.clone();
                let id: SharedString = format!("read-{key}").into();
                row = row.child(
                    Button::new(id)
                        .label("Đánh dấu đã đọc")
                        .with_size(px(48.))
                        .disabled(view.busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.load_inbox(None, Some(key.clone()), cx)
                        })),
                );
            }
            body = body.child(row);
        }
        if view.busy {
            body = body.child(CopyText::body("Đang tải thông báo…"));
        } else if let Some(error) = view.error {
            body = body.child(CopyText::body(error.text())).child(self.action(
                "retry-inbox",
                "Tải lại",
                |this, _, cx| this.load_inbox(None, None, cx),
                cx,
            ));
        } else if view.rows.is_empty() {
            body = body.child(CopyText::body("Bạn chưa có thông báo nào."));
        }
        if let Some(next) = view
            .next
            .clone()
            .filter(|_| !view.busy && view.error.is_none())
        {
            body = body.child(self.action(
                "inbox-more",
                "Xem thêm",
                move |this, _, cx| this.load_inbox(Some(next.clone()), None, cx),
                cx,
            ));
        }
        body
    }
}

pub(super) struct Verify {
    code: Entity<InputState>,
    verifier: Option<String>,
    busy: bool,
    error: Option<&'static str>,
}

impl Reader {
    pub(super) fn open_verify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = cx.new(|cx| InputState::new(window, cx).placeholder("Dán mã từ trình duyệt"));
        self.push(
            Screen::Verify(Verify {
                code,
                verifier: None,
                busy: false,
                error: None,
            }),
            cx,
        );
    }
    fn launch_verification(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.top().id;
        let handoff = self
            .gateway
            .as_ref()
            .map_err(|e| *e)
            .and_then(Gateway::human_handoff);
        let Some(Screen::Verify(view)) = self.find(id) else {
            return;
        };
        if view.busy {
            return;
        }
        match handoff {
            Ok((url, verifier)) => {
                view.error = None;
                view.verifier = Some(verifier);
                view.code
                    .update(cx, |code, cx| code.set_value("", window, cx));
                cx.open_url(url.as_str());
            }
            Err(e) => view.error = Some(e.text()),
        }
        cx.notify();
    }
    fn submit_verification(&mut self, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Verify(view)) = self.find(id) else {
            return;
        };
        if view.busy {
            return;
        }
        let code = view.code.read(cx).value().trim().to_ascii_lowercase();
        let Some(verifier) = &view.verifier else {
            return;
        };
        if code.len() != 32 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
            view.error = Some("Dán đủ mã xác minh đã sao chép.");
            cx.notify();
            return;
        }
        let verifier = verifier.clone();
        view.busy = true;
        view.error = None;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.verify_human(&code, &verifier) });
        cx.spawn(async move |entity, cx| {
            let result = task.await;
            let _ = entity.update(cx, |this, cx| {
                let Some(Screen::Verify(view)) = this.find(id) else {
                    return;
                };
                view.busy = false;
                match result {
                    Ok(()) if this.top().id == id => {
                        this.back(cx);
                        this.retry_reader_entry(cx);
                    }
                    Err(error) => {
                        if let Some(Screen::Verify(view)) = this.find(id) {
                            view.error = Some(if error == Failure::Invalid {
                                "Mã không hợp lệ hoặc đã hết hạn. Mở lại trình duyệt để lấy mã mới."
                            } else {
                                error.text()
                            });
                        }
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn verify_view(&self, view: &Verify, cx: &Context<Self>) -> impl IntoElement {
        div().w_full().max_w(px(440.)).mx_auto().py_6().flex().flex_col().gap_4()
            .child(Heading::h1("Xác minh để đọc"))
            .child(CopyText::body("Hoàn tất xác minh trên Hiên Truyện trong trình duyệt. Sao chép mã, quay lại đây và dán mã để mở chương."))
            .child(self.action("verify-browser", if view.verifier.is_some() { "Lấy mã mới" } else { "Mở trang xác minh" }, |this, window, cx| this.launch_verification(window, cx), cx).disabled(view.busy))
            .when(view.verifier.is_some(), |body| body
                .child(field("Mã xác minh", Input::new(&view.code).disabled(view.busy)))
                .child(Button::new("verify-submit").primary().with_size(px(48.)).label(if view.busy { "Đang kiểm tra…" } else { "Xác minh và đọc tiếp" }).disabled(view.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.submit_verification(cx)))))
            .when_some(view.error, |d, error| d.child(CopyText::body(error).text_color(cx.theme().danger)))
    }
}
