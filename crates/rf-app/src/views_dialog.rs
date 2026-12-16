//! The dialog of a saved view: its name, the folder it is about and the questions it asks.
//!
//! WHY a dialog of its own: a view is a rule without an action, and the rules' editor is built
//! around moving files around. The questions here are the rules' own, so a view can ask what a
//! rule asks: the name, the extension, the kind, the size, the age, the context the file is in,
//! how many contexts it is in, its state, whether it has any context at all, and when it was
//! changed.
//!
//! Painted over the window by the workspace, like the prompt and the column chooser; one at a time.

use std::path::PathBuf;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use rf_core::organize::{Cmp, Condition, Join};
use rf_core::views::View;

use crate::i18n::Lang;
use crate::select_box::{Choice, select_box_fill};
use crate::t;
use crate::theme::{self, Palette};

/// The questions a view can ask.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CondKind {
    /// The file is in the context with this name.
    Context,
    /// The file's state is this one.
    State,
    /// The file is in that many contexts or more.
    ContextCount,
    /// The file is in no context at all.
    Orphan,
    /// The file was changed on or after this day.
    Changed,
    /// The file is bigger than this.
    Size,
    /// The file was changed more than this many days ago.
    Age,
    /// The file's extension is one of these.
    Extension,
    /// The file's name holds this.
    Name,
}

impl CondKind {
    const ALL: [CondKind; 9] = [
        CondKind::Context,
        CondKind::State,
        CondKind::ContextCount,
        CondKind::Orphan,
        CondKind::Changed,
        CondKind::Size,
        CondKind::Age,
        CondKind::Extension,
        CondKind::Name,
    ];

    fn label(self) -> &'static str {
        match self {
            CondKind::Context => t!("Bağlam"),
            CondKind::State => t!("Durum"),
            CondKind::ContextCount => t!("Bağlam sayısı"),
            CondKind::Orphan => t!("Bağlamı olmayan"),
            CondKind::Changed => t!("Değiştirilme"),
            CondKind::Size => t!("Boyut"),
            CondKind::Age => t!("Değiştirme tarihi"),
            CondKind::Extension => t!("Uzantı"),
            CondKind::Name => t!("Ad"),
        }
    }

    /// What the box beside it asks for; `None` when the question needs nothing.
    fn hint(self) -> Option<&'static str> {
        match self {
            CondKind::Context => Some("Project Atlas"),
            CondKind::State => Some("Approved"),
            CondKind::ContextCount => Some("3"),
            CondKind::Orphan => None,
            CondKind::Changed => Some("2026-11-05"),
            CondKind::Size => Some("10"),
            CondKind::Age => Some("30"),
            CondKind::Extension => Some("jpg, png"),
            CondKind::Name => Some("report"),
        }
    }

    /// The question the row is, with what is written in its box.
    fn condition(self, value: &str) -> Result<Condition, String> {
        let value = value.trim();
        match self {
            CondKind::Context => {
                if value.is_empty() {
                    return Err(t!("Bağlam için bir ad yazın").to_string());
                }
                Ok(Condition::Context { name: value.to_string(), op: Cmp::Greater })
            }
            CondKind::State => {
                if value.is_empty() {
                    return Err(t!("Durum için bir ad yazın").to_string());
                }
                Ok(Condition::State { name: value.to_string() })
            }
            CondKind::ContextCount => {
                let n: u32 = value.parse().map_err(|_| t!("Bağlam sayısı için bir tam sayı yazın").to_string())?;
                Ok(Condition::ContextCount { cmp: Cmp::Greater, n })
            }
            CondKind::Orphan => Ok(Condition::Orphan),
            CondKind::Changed => {
                let since = rf_core::format::date_iso_ms(value).ok_or_else(|| t!("Geçerli bir tarih yazın (YYYY-AA-GG)").to_string())?;
                Ok(Condition::Changed { since })
            }
            CondKind::Size => {
                let n: u64 = value.parse().map_err(|_| t!("Boyut için bir sayı yazın").to_string())?;
                Ok(Condition::Size { cmp: Cmp::Greater, bytes: n * 1024 * 1024 })
            }
            CondKind::Age => {
                let days: u32 = value.parse().map_err(|_| t!("Gün sayısı için bir tam sayı yazın").to_string())?;
                Ok(Condition::Age { field: rf_core::organize::TimeField::Modified, cmp: Cmp::Greater, days })
            }
            CondKind::Extension => {
                let list: Vec<String> = value.split([',', ';', ' ']).map(|e| e.trim().trim_start_matches('.').to_lowercase()).filter(|e| !e.is_empty()).collect();
                if list.is_empty() {
                    return Err(t!("Uzantı için bir uzantı yazın").to_string());
                }
                Ok(Condition::Extension { list })
            }
            CondKind::Name => {
                if value.is_empty() {
                    return Err(t!("Ad için bir metin yazın").to_string());
                }
                Ok(Condition::Name { op: rf_core::organize::NameOp::Contains, text: value.to_string() })
            }
        }
    }
}

/// One row of the dialog: the question and what is written in its box.
struct Cond {
    kind: CondKind,
    value: Entity<InputState>,
}

struct Host(Option<(AnyWindowHandle, Entity<Dialog>, Option<FocusHandle>)>);
impl Global for Host {}

/// Opens the dialog for the view `id` (None for a new one) over the window.
pub fn open(id: Option<u32>, folder: Option<PathBuf>, window: &mut Window, cx: &mut App) {
    if is_open(window, cx) {
        return;
    }
    crate::hover_tip::dismiss(cx);
    let restore = window.focused(cx);
    let view = cx.new(|cx| Dialog::new(id, folder, window, cx));
    cx.set_global(Host(Some((window.window_handle(), view, restore))));
    window.refresh();
}

pub fn close(window: &mut Window, cx: &mut App) {
    let Some(Some((_, _, restore))) = cx.try_global::<Host>().map(|h| h.0.clone()) else { return };
    cx.set_global(Host(None));
    if let Some(f) = restore {
        window.focus(&f, cx);
    }
    window.refresh();
}

/// The dialog to paint over the window (the workspace puts it last), if one is open in it.
pub fn overlay(window: &Window, cx: &App) -> Option<AnyElement> {
    let (handle, view, _) = cx.try_global::<Host>()?.0.as_ref()?;
    (*handle == window.window_handle()).then(|| view.clone().into_any_element())
}

pub fn is_open(window: &Window, cx: &App) -> bool {
    cx.try_global::<Host>().and_then(|h| h.0.as_ref()).is_some_and(|(handle, _, _)| *handle == window.window_handle())
}

struct Dialog {
    /// The view being edited (None for a new one).
    id: Option<u32>,
    name: Entity<InputState>,
    folder: Option<PathBuf>,
    conds: Vec<Cond>,
    /// All the conditions hold (or any of them).
    join: Join,
    error: Option<String>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
    _task: Option<Task<()>>,
}

impl Dialog {
    fn new(id: Option<u32>, folder: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let existing = id.and_then(|i| crate::views::view(cx, i));
        let name = cx.new(|cx| {
            let v = existing.as_ref().map(|v| v.name.clone()).unwrap_or_default();
            InputState::new(window, cx).placeholder(t!("Görünümün adı")).default_value(v)
        });
        let folder = folder.or_else(|| existing.as_ref().map(|v| v.folder.clone()));
        let join = existing.as_ref().map(|v| v.join).unwrap_or(Join::All);
        let mut conds = Vec::new();
        let mut subs = Vec::new();
        for c in existing.map(|v| v.conditions).unwrap_or_default() {
            let (kind, value) = match c {
                Condition::Context { name, .. } => (CondKind::Context, name),
                Condition::State { name } => (CondKind::State, name),
                Condition::ContextCount { n, .. } => (CondKind::ContextCount, n.to_string()),
                Condition::Orphan => (CondKind::Orphan, String::new()),
                Condition::Changed { since } => (CondKind::Changed, rf_core::format::date_iso(since)),
                Condition::Size { bytes, .. } => (CondKind::Size, (bytes / 1024 / 1024).to_string()),
                Condition::Age { days, .. } => (CondKind::Age, days.to_string()),
                Condition::Extension { list } => (CondKind::Extension, list.join(", ")),
                Condition::Name { text, .. } => (CondKind::Name, text),
                _ => continue,
            };
            let value = cx.new(|cx| InputState::new(window, cx).placeholder(kind.hint().unwrap_or("")).default_value(value));
            subs.push(cx.subscribe_in(&value, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.error = None;
                    cx.notify();
                }
            }));
            conds.push(Cond { kind, value });
        }
        subs.push(cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.error = None;
                cx.notify();
            }
        }));
        Self {
            id,
            name,
            folder,
            conds,
            join,
            error: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            _subs: subs,
            _task: None,
        }
    }

    /// The questions, with what is written in their boxes.
    fn conditions(&self, cx: &App) -> Result<Vec<Condition>, String> {
        let mut out = Vec::new();
        for c in &self.conds {
            let value = c.value.read(cx).value().to_string();
            out.push(c.kind.condition(&value)?);
        }
        Ok(out)
    }

    /// The view as it is filled in, or what is wrong with it.
    fn build(&self, cx: &App) -> Result<View, String> {
        let name = self.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return Err(t!("Bir ad yazın").to_string());
        }
        let folder = self.folder.clone().ok_or_else(|| t!("Bir klasör seçin").to_string())?;
        Ok(View { id: self.id.unwrap_or(0), name, folder, subfolders: true, join: self.join, conditions: self.conditions(cx)? })
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = match self.build(cx) {
            Ok(v) => v,
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                return;
            }
        };
        crate::views::update(cx, |f| {
            f.put(view);
        });
        close(window, cx);
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        let (tx, rx) = futures::channel::oneshot::channel::<Option<PathBuf>>();
        let title = t!("Görünümün klasörünü seçin");
        rf_win::sta::run(move |owner| {
            let _ = tx.send(rf_win::dialogs::pick(owner, title, rf_win::dialogs::Pick::Folder));
        });
        self._task = Some(cx.spawn(async move |this, cx| {
            let Ok(Some(path)) = rx.await else { return };
            let _ = this.update(cx, |v, cx| {
                v.folder = Some(path);
                v.error = None;
                cx.notify();
            });
        }));
    }

    fn add_cond(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kind = CondKind::Context;
        let value = cx.new(|cx| InputState::new(window, cx).placeholder(kind.hint().unwrap_or("")));
        self.conds.push(Cond { kind, value });
        cx.notify();
    }

    fn remove_cond(&mut self, i: usize, cx: &mut Context<Self>) {
        if i < self.conds.len() {
            self.conds.remove(i);
        }
        cx.notify();
    }

    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let me = cx.entity().clone();

        // the questions, one row each
        let mut rows = v_flex().gap_2();
        for i in 0..self.conds.len() {
            let kind = self.conds[i].kind;
            let value = self.conds[i].value.clone();
            let me2 = me.clone();
            let kind_box = select_box_fill(
                SharedString::from(format!("vd-kind-{i}")),
                &p,
                kind.label(),
                28.,
                move |_| {
                    CondKind::ALL
                        .iter()
                        .map(|k| {
                            let me3 = me2.clone();
                            let k = *k;
                            Choice::new(k.label(), k == kind, move |_, cx| {
                                me3.update(cx, |v, cx| {
                                    if let Some(row) = v.conds.get_mut(i) {
                                        row.kind = k;
                                    }
                                    v.error = None;
                                    cx.notify();
                                })
                            })
                        })
                        .collect()
                },
            );
            let me3 = me.clone();
            let del = div()
                .id(("vd-del", i))
                .size(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SM)
                .cursor_pointer()
                .hover(|s| s.bg(p.danger.opacity(0.12)))
                .child(Icon::new(L::X).size(px(13.)).text_color(p.text_tertiary))
                .on_click(move |_, _, cx| {
                    me3.update(cx, |v, cx| v.remove_cond(i, cx))
                });
            rows = rows.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(170.)).flex_shrink_0().child(kind_box))
                    .child(div().flex_1().min_w_0().child(crate::text_menu::input(&value).appearance(false).h(px(28.))))
                    .child(del),
            );
        }
        let me4 = me.clone();
        let add = div()
            .id("vd-add")
            .h(px(28.))
            .px_3()
            .flex()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .bg(p.hover)
            .border_1()
            .border_color(p.border)
            .text_sm()
            .child(t!("Koşul ekle"))
            .on_click(move |_, window, cx| {
                me4.update(cx, |v, cx| v.add_cond(window, cx))
            });

        // the name and the folder
        let name = self.name.clone();
        let folder_text = self.folder.as_ref().map(|f| f.display().to_string()).unwrap_or_else(|| t!("Bir klasör seçin").to_string());
        let me5 = me.clone();
        let pick = div()
            .id("vd-pick")
            .h(px(30.))
            .px_3()
            .flex()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .bg(p.hover)
            .border_1()
            .border_color(p.border)
            .text_sm()
            .child(t!("Seç…"))
            .on_click(move |_, _, cx| {
                me5.update(cx, |v, cx| v.pick_folder(cx))
            });

        let me6 = me.clone();
        let save = div()
            .id("vd-save")
            .min_w(px(96.))
            .h(px(32.))
            .px_4()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::RADIUS_SM)
            .text_sm()
            .bg(p.accent)
            .text_color(p.accent_text)
            .hover(|s| s.opacity(0.9))
            .child(t!("Kaydet"))
            .on_click(move |_, window, cx| {
                me6.update(cx, |v, cx| v.save(window, cx))
            });

        v_flex()
            .id("view-dialog")
            .w(px(560.))
            .max_h(relative(0.85))
            .rounded(theme::RADIUS)
            .bg(p.card_bg)
            .border_1()
            .border_color(p.border)
            .shadow_lg()
            .overflow_hidden()
            .text_color(p.text)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                v_flex()
                    .p_4()
                    .gap_3()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(if self.id.is_none() { t!("Yeni filtre") } else { t!("Filtreyi düzenle") }))
                    .child(
                        v_flex()
                            .gap_1()
                            .child(div().text_xs().text_color(p.text_secondary).child(t!("Ad")))
                            .child(crate::text_menu::input(&name).appearance(false).h(px(30.))),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(div().text_xs().text_color(p.text_secondary).child(t!("Klasör")))
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(30.))
                                            .px_3()
                                            .flex()
                                            .items_center()
                                            .rounded(theme::RADIUS_SM)
                                            .bg(p.content_bg)
                                            .border_1()
                                            .border_color(p.border)
                                            .text_sm()
                                            .text_color(if self.folder.is_some() { p.text } else { p.text_tertiary })
                                            .child(div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(folder_text)),
                                    )
                                    .child(pick),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .id("vd-conds")
                    .px_4()
                    .pb_4()
                    .gap_2()
                    .max_h(px(260.))
                    .overflow_y_scroll()
                    .child(div().text_xs().text_color(p.text_secondary).child(t!("Koşullar")))
                    .child(rows)
                    .child(add),
            )
            .child(
                v_flex()
                    .px_4()
                    .py_3()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .bg(p.hover)
                    .border_t_1()
                    .border_color(p.divider)
                    .child(div().text_xs().text_color(p.danger).child(self.error.clone().unwrap_or_default()))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .id("vd-cancel")
                                    .h(px(32.))
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .rounded(theme::RADIUS_SM)
                                    .text_sm()
                                    .child(t!("Vazgeç"))
                                    .on_click(cx.listener(|_, _, window, cx| close(window, cx))),
                            )
                            .child(save),
                    ),
            )
    }
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(0., 0., 0., 0.35))
            .occlude()
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, window, cx| close(window, cx)))
            .capture_key_down(cx.listener(|_, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    close(window, cx);
                }
            }))
            .child(self.render(window, cx))
    }
}

/// The names of the languages the app knows, for the texts of the dialog.
pub fn languages() -> Vec<Lang> {
    Lang::all()
}
