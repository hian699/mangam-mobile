use super::{BrowseSource, Cover, List, Reader, Screen};
use crate::api::{Failure, PublicGroup, PublicMember};
use parallax::{
    gpui::{SharedString, img},
    prelude::*,
    widgets::{ControlSize, Heading, Text},
};

pub(super) struct Profile {
    group: PublicGroup,
    loaded: Option<Result<(), Failure>>,
}

pub(super) struct Members {
    id: String,
    name: String,
    rows: Option<Result<Vec<PublicMember>, Failure>>,
}

impl Reader {
    pub(super) fn open_groups(&mut self, cx: &mut Context<Self>) {
        self.push(Screen::Groups(List::default()), cx);
        self.load_groups(0, cx);
    }

    fn load_groups(&mut self, page: usize, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Groups(list)) = self.find(id) else {
            return;
        };
        if list.busy {
            return;
        }
        list.busy = true;
        list.error = None;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.groups(page) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(Screen::Groups(list)) = this.find(id) else {
                    return;
                };
                list.busy = false;
                match result {
                    Ok((rows, next)) => {
                        let art: Vec<_> = rows
                            .iter()
                            .filter_map(|row| row.avatar_url.clone())
                            .collect();
                        list.rows.extend(rows);
                        list.next = next;
                        this.fetch_art(art.iter().map(String::as_str), false, cx);
                    }
                    Err(error) => list.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn open_group(&mut self, group: PublicGroup, cx: &mut Context<Self>) {
        self.push(
            Screen::GroupProfile(Profile {
                group,
                loaded: None,
            }),
            cx,
        );
        self.load_group(cx);
    }

    fn load_group(&mut self, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::GroupProfile(view)) = self.find(id) else {
            return;
        };
        view.loaded = None;
        let group_id = view.group.id.clone();
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.group(&group_id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(Screen::GroupProfile(view)) = this.find(id) else {
                    return;
                };
                match result {
                    Ok(mut group) => {
                        group.manga_count = view.group.manga_count;
                        let avatar = group.avatar_url.clone();
                        view.group = group;
                        view.loaded = Some(Ok(()));
                        this.fetch_art(avatar.as_deref(), true, cx);
                    }
                    Err(error) => view.loaded = Some(Err(error)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn open_members(&mut self, group: &PublicGroup, cx: &mut Context<Self>) {
        self.push(
            Screen::GroupMembers(Members {
                id: group.id.clone(),
                name: group.name.clone(),
                rows: None,
            }),
            cx,
        );
        self.load_members(cx);
    }

    fn load_members(&mut self, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::GroupMembers(view)) = self.find(id) else {
            return;
        };
        let group_id = view.id.clone();
        view.rows = None;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.group_members(&group_id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Screen::GroupMembers(view)) = this.find(id) {
                    view.rows = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn group_identity(&self, group: &PublicGroup, cx: &Context<Self>) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let art = group
            .avatar_url
            .as_ref()
            .and_then(|url| match self.covers.get(url) {
                Some(Cover::Loaded(art)) => Some(art.clone()),
                _ => None,
            });
        let counts = group.manga_count.map_or_else(
            || format!("{} thành viên", group.member_count),
            |count| format!("{} thành viên · {count} truyện", group.member_count),
        );
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .size(px(52.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_lg()
                    .overflow_hidden()
                    .bg(colors.surface)
                    .child(if let Some(art) = art {
                        img(art)
                            .size_full()
                            .object_fit(super::ObjectFit::Cover)
                            .into_any_element()
                    } else {
                        super::icon("users")
                            .size(px(24.))
                            .color(colors.muted_foreground)
                            .into_any_element()
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_w_0()
                    .child(Heading::h3(group.name.clone()))
                    .child(Text::caption(counts))
                    .when(group.is_recruiting, |d| {
                        d.child(Text::muted("Đang tuyển thành viên"))
                    }),
            )
    }

    pub(super) fn groups_view(
        &self,
        list: &List<PublicGroup>,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut body = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(Heading::h1("Nhóm dịch"));
        body = body.child(
            div()
                .grid()
                .grid_cols(if width >= 850. {
                    3
                } else if width >= 560. {
                    2
                } else {
                    1
                })
                .gap_2()
                .children(list.rows.iter().map(|row| {
                    let group = row.clone();
                    Button::new(SharedString::from(format!("group-{}", row.id)))
                        .variant(ButtonVariant::Outline)
                        .size(ControlSize::Large)
                        .accessibility_label(row.name.clone())
                        .child(div().w_full().py_2().child(self.group_identity(row, cx)))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_group(group.clone(), cx)),
                        )
                })),
        );
        if let Some(error) = list.error {
            let page = list.next.unwrap_or_default();
            body.child(self.status("Không tải được nhóm dịch", error.text()))
                .child(self.action(
                    "retry-groups",
                    "Thử lại",
                    move |this, _, cx| this.load_groups(page, cx),
                    cx,
                ))
        } else if list.busy {
            body.child(Text::muted("Đang tải nhóm dịch…"))
        } else if list.rows.is_empty() {
            body.child(Text::muted("Chưa có nhóm dịch nào."))
        } else if let Some(page) = list.next {
            body.child(self.action(
                "more-groups",
                "Xem thêm nhóm",
                move |this, _, cx| this.load_groups(page, cx),
                cx,
            ))
        } else {
            body
        }
    }

    pub(super) fn group_profile_view(
        &self,
        view: &Profile,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let group = &view.group;
        let body = div().flex().flex_col().gap_5();
        match view.loaded {
            None => body.child(Text::muted("Đang tải thông tin nhóm…")),
            Some(Err(error)) => body
                .child(self.status("Không mở được nhóm", error.text()))
                .child(self.action(
                    "retry-group",
                    "Thử lại",
                    |this, _, cx| this.load_group(cx),
                    cx,
                )),
            Some(Ok(())) => {
                let roster = group.clone();
                let id = group.id.clone();
                let title = format!("Truyện của {}", group.name);
                body.child(self.group_identity(group, cx))
                    .when_some(
                        group
                            .description
                            .as_deref()
                            .map(str::trim)
                            .filter(|text| !text.is_empty()),
                        |d, text| d.child(div().max_w(px(640.)).child(Text::body(text.to_owned()))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                Button::new("group-manga")
                                    .label("Xem truyện")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Large)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_catalog(
                                            title.clone(),
                                            BrowseSource::Group(id.clone()),
                                            cx,
                                        )
                                    })),
                            )
                            .child(
                                self.action(
                                    "group-members",
                                    "Thành viên",
                                    move |this, _, cx| this.open_members(&roster, cx),
                                    cx,
                                )
                                .size(ControlSize::Large),
                            ),
                    )
            }
        }
    }

    pub(super) fn group_members_view(
        &self,
        view: &Members,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(Heading::h1("Thành viên"))
            .child(Text::muted(view.name.clone()));
        match &view.rows {
            None => body.child(Text::muted("Đang tải thành viên…")),
            Some(Err(error)) => body
                .child(self.status("Không tải được thành viên", error.text()))
                .child(self.action(
                    "retry-members",
                    "Thử lại",
                    |this, _, cx| this.load_members(cx),
                    cx,
                )),
            Some(Ok(rows)) if rows.is_empty() => {
                body.child(Text::muted("Chưa có thành viên công khai."))
            }
            Some(Ok(rows)) => body.children(rows.iter().map(|row| {
                let role = match row.role.as_str() {
                    "leader" => "Trưởng nhóm",
                    "co_leader" => "Phó nhóm",
                    _ => "Thành viên",
                };
                div()
                    .id(SharedString::from(format!("member-{}", row.user_id)))
                    .border_b_1()
                    .border_color(cx.theme().colors.border)
                    .py_3()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Text::body(
                        row.display_name
                            .as_deref()
                            .filter(|name| !name.is_empty())
                            .unwrap_or("Thành viên Hiên Truyện")
                            .to_owned(),
                    ))
                    .child(Text::caption(role))
            })),
        }
    }
}
