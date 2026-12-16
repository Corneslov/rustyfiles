//! The names of a tag in the other languages: a tag the user gave a name in the language of the
//! interface keeps the other names here, and the one of the language of the interface is shown.
//!
//! WHY (the translator's layer): a tag names a context (a project, a client, a language, a state),
//! and the same context is named differently in every language it is worked in. The name of the
//! interface is the tag's own; the others are written beside it.
//!
//! Painted over the window by the workspace, like the prompt and the column chooser; one at a time.

use gpui_kit::assets::IconName as L;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;

use crate::i18n::Lang;
use crate::select_box::{Choice, select_box_fill};
use crate::t;
use crate::theme::{self, Palette};

struct Host(Option<(AnyWindowHandle, Entity<Names>, Option<FocusHandle>)>);
impl Global for Host {}

/// Opens the names of the tag `id` over the window.
pub fn open(id: u32, window: &mut Window, cx: &mut App) {
    if is_open(window, cx) {
        return;
    }
    crate::hover_tip::dismiss(cx);
    let restore = window.focused(cx);
    let view = cx.new(|cx| Names::new(id, window, cx));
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

/// The names to paint over the window (the workspace puts it last), if one is open in it.
pub fn overlay(window: &Window, cx: &App) -> Option<AnyElement> {
    let (handle, view, _) = cx.try_global::<Host>()?.0.as_ref()?;
    (*handle == window.window_handle()).then(|| view.clone().into_any_element())
}

pub fn is_open(window: &Window, cx: &App) -> bool {
    cx.try_global::<Host>().and_then(|h| h.0.as_ref()).is_some_and(|(handle, _, _)| *handle == window.window_handle())
}

struct Names {
    /// The tag the names belong to.
    id: u32,
    /// The name of the tag, in the language of the interface.
    title: String,
    /// The names it carries in other languages: the language code and the name.
    names: Vec<(String, String)>,
    /// The language a name is written for.
    lang: usize,
    /// The name in that language.
    text: Entity<InputState>,
    focus: FocusHandle,
    _sub: Subscription,
}

impl Names {
    fn new(id: u32, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.global::<crate::tags::Tags>().0.clone();
        let def = store.def(id);
        let (title, names) = match def {
            Some(d) => (crate::tags::display_name(d), d.names.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
            None => (String::new(), Vec::new()),
        };
        let text = cx.new(|cx| InputState::new(window, cx).placeholder(t!("Etiket adı")));
        let sub = cx.subscribe_in(&text, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.add(cx);
            }
        });
        Self { id, title, names, lang: 0, text, focus: cx.focus_handle(), _sub: sub }
    }

    /// The language a name is written for: the one after the last, in the list of the app's.
    fn lang_code(&self) -> &'static str {
        Lang::all().get(self.lang).map(|l| l.code()).unwrap_or("en")
    }

    /// The name written for the chosen language is added to the tag.
    fn add(&mut self, cx: &mut Context<Self>) {
        let text = self.text.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let id = self.id;
        let code = self.lang_code();
        crate::tags::update(cx, |t| t.set_name_for(id, code, &text));
        match self.names.iter_mut().find(|(k, _)| k == code) {
            Some((_, v)) => *v = text,
            None => self.names.push((code.to_string(), text)),
        }
        cx.notify();
    }

    /// A name taken away.
    fn remove(&mut self, lang: &str, cx: &mut Context<Self>) {
        let id = self.id;
        crate::tags::update(cx, |t| t.set_name_for(id, lang, ""));
        self.names.retain(|(k, _)| k != lang);
        cx.notify();
    }

    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let me = cx.entity().clone();
        let langs = Lang::all();

        let picker = select_box_fill(
            SharedString::from(format!("tn-lang-{}", self.id)),
            &p,
            langs.get(self.lang).map(|l| l.native_name()).unwrap_or("English"),
            30.,
            {
                let me = me.clone();
                move |_| {
                    langs
                        .iter()
                        .enumerate()
                        .map(|(n, l)| {
                            let me2 = me.clone();
                            Choice::new(l.native_name(), false, move |_, cx| {
                                me2.update(cx, |v, cx| {
                                    v.lang = n;
                                    cx.notify();
                                })
                            })
                        })
                        .collect()
                }
            },
        );
        let me2 = me.clone();
        let add = div()
            .id(("tn-add", self.id))
            .h(px(30.))
            .px_3()
            .flex()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .bg(p.accent)
            .text_color(p.accent_text)
            .text_sm()
            .child(t!("Ekle"))
            .on_click(move |_, window, cx| {
                let text = me2.read(cx).text.clone();
                me2.update(cx, |v, cx| v.add(cx));
                // the box is emptied for the next language
                window.defer(cx, move |window, cx| {
                    text.update(cx, |s, cx| s.set_value("", window, cx));
                });
            });
        let text = self.text.clone();

        let rows = self.names.iter().map(|(code, name)| {
            let me3 = me.clone();
            let code = code.clone();
            let id = self.id;
            h_flex()
                .gap_3()
                .items_center()
                .px_3()
                .py_2()
                .rounded(theme::RADIUS_SM)
                .bg(p.content_bg)
                .child(div().w(px(80.)).text_sm().text_color(p.text_secondary).child(code.clone()))
                .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().text_sm().child(name.clone()))
                .child(
                    div()
                        .id((ElementId::from(("tn-del", id)), code.clone()))
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme::RADIUS_SM)
                        .cursor_pointer()
                        .hover(|s| s.bg(p.danger.opacity(0.12)))
                        .child(Icon::new(L::X).size(px(13.)).text_color(p.text_tertiary))
                        .on_click(move |_, _, cx| {
                            me3.update(cx, |v, cx| v.remove(&code, cx))
                        }),
                )
        });

        v_flex()
            .id("tag-names")
            .w(px(460.))
            .max_h(relative(0.8))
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
                    .gap_2()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(self.title.clone()))
                    .child(div().text_xs().text_color(p.text_secondary).child(t!("Etiketin diğer dillerdeki adları"))),
            )
            .child(
                v_flex()
                    .id("tn-list")
                    .px_4()
                    .pb_4()
                    .gap_2()
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .children(rows)
                    .child(h_flex().gap_2().items_center().child(picker).child(crate::text_menu::input(&text).appearance(false).h(px(30.))).child(add)),
            )
            .child(
                h_flex()
                    .px_4()
                    .py_3()
                    .items_center()
                    .justify_end()
                    .bg(p.hover)
                    .border_t_1()
                    .border_color(p.divider)
                    .child(
                        div()
                            .id("tn-done")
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
                            .child(t!("Bitti"))
                            .on_click(cx.listener(|_, _, window, cx| close(window, cx))),
                    ),
            )
    }
}

impl Render for Names {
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
