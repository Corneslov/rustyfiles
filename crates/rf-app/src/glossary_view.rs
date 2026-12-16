//! The glossary of a file: the terms of a table, the contexts the file is in, and the files that
//! share a context with it.
//!
//! WHY (the translator's layer): a glossary is a file like any other, but it is read as a table of
//! terms — the word in the source language, the word in the target one, a note about it and its
//! state. The page shows the terms, where the glossary is used (the contexts it is in) and the
//! files that belong with it (the ones in the same contexts).
//!
//! The terms are read only: the file is the team's, and the state of a term is written in it by
//! the one who owns it. The page can say what is wrong with it (the validation) and write it out
//! again (the export).

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use rf_core::glossary::{Glossary, Problem};

use crate::theme::{self, Palette};
use crate::t;

/// The pages of the glossary.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    /// The terms of the table.
    Terms,
    /// The contexts the glossary is in, and the files in them.
    Usages,
    /// The files that share a context with it.
    Related,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Terms => t!("Terimler"),
            Tab::Usages => t!("Kullanımlar"),
            Tab::Related => t!("İlgili dosyalar"),
        }
    }
}

/// A context the glossary is in.
struct Ctx {
    id: u32,
    name: String,
    color: u32,
}

pub struct GlossaryView {
    path: PathBuf,
    /// The glossary read from the file.
    glossary: Option<Arc<Glossary>>,
    /// What the validation found.
    problems: Vec<Problem>,
    /// The contexts the file is in.
    contexts: Vec<Ctx>,
    /// The files that share a context with it.
    related: Vec<PathBuf>,
    tab: Tab,
    /// A line under the page (what the export did).
    note: Option<String>,
    scroll: UniformListScrollHandle,
    _task: Option<Task<()>>,
}

impl GlossaryView {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self { path, glossary: None, problems: Vec::new(), contexts: Vec::new(), related: Vec::new(), tab: Tab::Terms, note: None, scroll: UniformListScrollHandle::new(), _task: None };
        this.load(cx);
        this
    }

    /// The file is read and the table made, off the interface thread.
    fn load(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let store = cx.global::<crate::tags::Tags>().0.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            let (glossary, contexts, related) = cx
                .background_spawn(async move {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    let glossary = Glossary::read(&text);
                    // the contexts the file is in
                    let mut contexts: Vec<Ctx> = Vec::new();
                    let mut related: Vec<PathBuf> = Vec::new();
                    for c in store.contexts_of(&path) {
                        let Some(def) = store.def(c.id) else { continue };
                        contexts.push(Ctx { id: c.id, name: crate::tags::display_name(def), color: def.color });
                        // the files in the same context
                        for other in store.paths_with(c.id) {
                            if other != path && !related.contains(&other) {
                                related.push(other);
                            }
                        }
                    }
                    (glossary, contexts, related)
                })
                .await;
            let problems = glossary.validate();
            let _ = this.update(cx, |v, cx| {
                v.glossary = Some(Arc::new(glossary));
                v.problems = problems;
                v.contexts = contexts;
                v.related = related;
                cx.notify();
            });
        }));
    }

    /// The table written out again (the export), next to the file.
    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.glossary.clone() else { return };
        let path = self.path.with_extension("csv");
        let text = g.to_csv();
        let _ = window;
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |v, cx| {
                let ok = std::fs::write(&path, text).is_ok();
                v.note = Some(if ok { t!("Glosary yazıldı").to_string() } else { t!("Glosary yazılamadı").to_string() });
                cx.notify();
            });
        });
    }
}

impl Render for GlossaryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let Some(g) = self.glossary.clone() else {
            return div().size_full().child(t!("Glosary okunuyor…")).into_any_element();
        };

        // ---- the header: the file, the count, the buttons
        let name = self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let me = cx.entity().clone();
        let export = div()
            .id("gl-export")
            .h(px(28.))
            .px_3()
            .flex()
            .items_center()
            .gap_1()
            .rounded(theme::RADIUS_SM)
            .bg(p.hover)
            .border_1()
            .border_color(p.border)
            .text_sm()
            .child(Icon::new(L::Download).size(px(13.)))
            .child(t!("Dışa aktar"))
            .on_click(move |_, window, cx| {
                let me = me.clone();
                me.update(cx, |v, cx| v.export(window, cx));
            });
        let problems = self.problems.len();
        let validate = div()
            .id("gl-validate")
            .h(px(28.))
            .px_3()
            .flex()
            .items_center()
            .gap_1()
            .rounded(theme::RADIUS_SM)
            .bg(p.hover)
            .border_1()
            .border_color(if problems > 0 { p.danger } else { p.border })
            .text_sm()
            .child(Icon::new(L::ShieldCheck).size(px(13.)))
            .child(t!("Denetle"))
            .on_click(cx.listener(|v, _, _, cx| {
                v.note = None;
                cx.notify();
            }));

        // ---- the tabs
        let tabs = [(Tab::Terms, g.terms.len()), (Tab::Usages, self.contexts.len()), (Tab::Related, self.related.len())];
        let mut seg = h_flex().p_0p5().gap_0p5().rounded(theme::RADIUS).bg(p.hover);
        for (t, n) in tabs {
            let label = format!("{} ({})", t.label(), n);
            seg = seg.child(
                div()
                    .id(("gl-tab", t as usize))
                    .px_3()
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .rounded(theme::RADIUS_SM)
                    .text_sm()
                    .when(self.tab == t, |d| d.bg(p.selection).text_color(p.text))
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.tab = t;
                        cx.notify();
                    })),
            );
        }

        // ---- the page
        let body = match self.tab {
            Tab::Terms => self.render_terms(&g, &p, cx),
            Tab::Usages => self.render_usages(&p),
            Tab::Related => self.render_related(&p),
        };

        v_flex()
            .size_full()
            .gap_3()
            .p_4()
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(Icon::new(L::FileText).size(px(18.)).text_color(p.accent))
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(div().text_sm().text_color(p.text_secondary).child(format!("{} {}", g.terms.len(), t!("terim"))))
                    .child(div().flex_1())
                    .child(validate)
                    .child(export),
            )
            .child(h_flex().gap_2().items_center().child(seg).child(div().flex_1()).child(
                div().text_xs().text_color(if problems > 0 { p.danger } else { p.text_tertiary }).child(match problems {
                    0 => t!("Sorun yok").to_string(),
                    n => format!("{} {}", n, t!("sorun")),
                }),
            ))
            .child(body)
            .child(
                v_flex()
                    .px_3()
                    .py_2()
                    .rounded(theme::RADIUS_SM)
                    .bg(p.hover)
                    .text_sm()
                    .text_color(p.text_secondary)
                    .child(self.note.clone().unwrap_or_else(|| self.path.display().to_string())),
            )
            .into_any_element()
    }
}

impl GlossaryView {
    /// The table of terms.
    fn render_terms(&mut self, g: &Arc<Glossary>, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let problems: Vec<usize> = self.problems.iter().map(|pr| pr.row()).collect();
        let head = h_flex()
            .px_3()
            .py_2()
            .gap_3()
            .text_xs()
            .text_color(p.text_secondary)
            .border_b_1()
            .border_color(p.divider)
            .child(div().w(px(200.)).child(t!("Kaynak")))
            .child(div().w(px(200.)).child(t!("Hedef")))
            .child(div().flex_1().child(t!("Not")))
            .child(div().w(px(140.)).child(t!("Durum")));
        let rows = g.terms.clone();
        let list = uniform_list(
            "gl-terms",
            rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, window, _cx| {
                let p = Palette::for_window(window);
                range
                    .map(|i| {
                        let t = &rows[i];
                        let bad = problems.contains(&t.row);
                        h_flex()
                            .px_3()
                            .py_2()
                            .gap_3()
                            .text_sm()
                            .when(bad, |d| d.bg(p.danger.opacity(0.10)))
                            .child(div().w(px(200.)).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(t.source.clone()))
                            .child(div().w(px(200.)).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(t.target.clone()))
                            .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().text_color(p.text_secondary).child(t.note.clone()))
                            .child(div().w(px(140.)).flex_shrink_0().child(div().px_2().py_1().rounded(theme::RADIUS_SM).bg(p.hover).text_xs().child(t.status.clone())))
                    })
                    .collect()
            }),
        );
        v_flex().flex_1().min_h_0().rounded(theme::RADIUS).border_1().border_color(p.border).overflow_hidden().child(head).child(list.flex_1()).into_any_element()
    }

    /// The contexts the glossary is in, and the files in them.
    fn render_usages(&self, p: &Palette) -> AnyElement {
        let mut list = v_flex().gap_2().p_3();
        for c in &self.contexts {
            list = list.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .px_3()
                    .py_2()
                    .rounded(theme::RADIUS_SM)
                    .bg(p.hover)
                    .child(div().size(px(10.)).rounded_full().bg(gpui_kit::rgb(c.color)))
                    .child(div().text_sm().child(c.name.clone()))
                    .child(div().flex_1())
                    .child(div().text_xs().text_color(p.text_tertiary).child(format!("{} {}", t!("bağlam"), c.id))),
            );
        }
        if self.contexts.is_empty() {
            list = list.child(div().text_sm().text_color(p.text_tertiary).child(t!("Bu glosary hiçbir bağlamda değil")));
        }
        list.into_any_element()
    }

    /// The files that share a context with it.
    fn render_related(&self, p: &Palette) -> AnyElement {
        let mut list = v_flex().gap_1().p_3();
        for path in &self.related {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            list = list.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .px_3()
                    .py_2()
                    .rounded(theme::RADIUS_SM)
                    .hover(|s| s.bg(p.hover))
                    .child(Icon::new(L::File).size(px(15.)).text_color(p.text_secondary))
                    .child(div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().text_sm().child(name))
                    .child(div().flex_1())
                    .child(div().text_xs().text_color(p.text_tertiary).child(path.display().to_string())),
            );
        }
        if self.related.is_empty() {
            list = list.child(div().text_sm().text_color(p.text_tertiary).child(t!("Bağlamı olan başka dosya yok")));
        }
        list.into_any_element()
    }
}
