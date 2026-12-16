//! The graph of a folder: its files and folders, the contexts they are in, and the links between
//! them.
//!
//! WHY: a file can be in several contexts at once (a project, a client, a language, a state), and
//! the folder itself says nothing about that. The graph shows it: the items on one side, the
//! contexts on the other, a link for every item that is in a context. What depends on what is
//! then a glance.
//!
//! The links are drawn on a canvas (a path each), the nodes are boxes on top of them, so the
//! names are the app's own text.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;

use rf_core::graph::{Graph, link_path, layout};

use crate::theme::{self, Palette};
use crate::t;

/// The size of a node.
const NODE: (f32, f32) = (150., 30.);
/// The room between two rows.
const GAP: f32 = 10.;
/// How many items the graph shows at most (the list is the folder's, it can be long).
const MAX_ITEMS: usize = 120;
/// The ids of the contexts are above the ids of the items.
const CONTEXT_ID: u32 = 1000;

pub struct GraphView {
    root: PathBuf,
    /// The graph of the folder: the items and the contexts among them.
    graph: Option<Arc<Graph>>,
    /// The area the graph is drawn in, measured while drawing.
    area: (f32, f32),
    _task: Option<Task<()>>,
}

impl GraphView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self { root, graph: None, area: (0., 0.), _task: None };
        this.load(cx);
        this
    }

    /// The folder is read and the graph made, off the interface thread.
    fn load(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let store = cx.global::<crate::tags::Tags>().0.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            let graph = cx
                .background_spawn(async move {
                    let mut g = Graph::default();
                    let mut contexts: Vec<u32> = Vec::new();
                    let mut items: Vec<(u32, String, PathBuf, u32)> = Vec::new();
                    let _ = rf_win::list_dir(&root, 4096, &|| false, &mut |batch| {
                        for e in batch {
                            if e.is_dir() || e.is_hidden() || e.is_system() || items.len() >= MAX_ITEMS {
                                continue;
                            }
                            let path = root.join(&*e.name);
                            let id = items.len() as u32;
                            let color = store.first_color(&path).unwrap_or(0x8E8E93);
                            items.push((id, e.name.to_string(), path.clone(), color));
                            // the contexts the file is in
                            for c in store.contexts_of(&path) {
                                let ctx_id = CONTEXT_ID + c.id;
                                if !contexts.contains(&ctx_id) {
                                    contexts.push(ctx_id);
                                    let def = store.def(c.id);
                                    let color = def.map(|d| d.color).unwrap_or(0x0A84FF);
                                    let name = def.map(|d| crate::tags::display_name(d)).unwrap_or_else(|| c.name.clone());
                                    let kind = def.map(|d| d.kind).unwrap_or(c.kind);
                                    g.add_context(ctx_id, name, color, kind);
                                }
                                g.link(id, ctx_id);
                            }
                        }
                    });
                    for (id, name, path, color) in items {
                        g.add_item(id, name, path, color);
                    }
                    g
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.graph = Some(Arc::new(graph));
                cx.notify();
            });
        }));
    }
}

impl Render for GraphView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let Some(graph) = self.graph.clone() else {
            return div().size_full().child(t!("Grafik hazırlanıyor…")).into_any_element();
        };
        let places = layout(&graph, self.area, NODE, GAP);

        // the links, drawn on a canvas under the nodes
        let graph_for_paint = graph.clone();
        let places_for_paint = places.clone();
        let me = cx.entity().clone();
        let links = canvas(
            move |bounds, window, cx| {
                let this = me.clone();
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let changed = this.update(cx, |v, cx| {
                    let ch = (v.area.0 - size.0).abs() > 0.5 || (v.area.1 - size.1).abs() > 0.5;
                    if ch {
                        v.area = size;
                    }
                    ch
                });
                if changed {
                    window.request_animation_frame();
                }
                (graph_for_paint.clone(), places_for_paint.clone())
            },
            move |_bounds, (graph, places), window, _cx| {
                for e in &graph.edges {
                    let (Some(a), Some(b)) = (index_of(&graph, e.from), index_of(&graph, e.to)) else { continue };
                    let (Some(pa), Some(pb)) = (places.get(a), places.get(b)) else { continue };
                    let curve = link_path(pa.center(), pb.center());
                    let mut path = PathBuilder::stroke(px(1.5));
                    path.move_to(point(px(curve[0].0), px(curve[0].1)));
                    path.line_to(point(px(curve[1].0), px(curve[1].1)));
                    path.line_to(point(px(curve[2].0), px(curve[2].1)));
                    path.line_to(point(px(curve[3].0), px(curve[3].1)));
                    let Ok(path) = path.build() else { continue };
                    window.paint_path(path, p.border);
                }
            },
        )
        .absolute()
        .size_full();

        // the nodes, on top of the links
        let mut nodes = v_flex().absolute().size_full();
        for (i, node) in graph.nodes.iter().enumerate() {
            let Some(place) = places.get(i) else { continue };
            let color = gpui_kit::rgb(node.color);
            let label = node.label.clone();
            let tooltip = match node.path.clone() {
                Some(path) => path.display().to_string(),
                None => match node.context {
                    Some(kind) => crate::tags::kind_label(kind).to_string(),
                    None => label.clone(),
                },
            };
            nodes = nodes.child(
                div()
                    .id(("gv-node", node.id))
                    .absolute()
                    .left(px(place.x))
                    .top(px(place.y))
                    .w(px(place.w))
                    .h(px(place.h))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(theme::RADIUS_SM)
                    .bg(p.card_bg)
                    .border_1()
                    .border_color(color)
                    .text_sm()
                    .hover(|s| s.bg(p.hover))
                    .child(div().size(px(9.)).flex_shrink_0().rounded_full().bg(color))
                    .child(div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(label))
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx)),
            );
        }

        div()
            .size_full()
            .relative()
            .child(links)
            .child(nodes)
            .child(
                h_flex()
                    .absolute()
                    .top(px(8.))
                    .left(px(8.))
                    .gap_2()
                    .items_center()
                    .px_3()
                    .py_1()
                    .rounded(theme::RADIUS_SM)
                    .bg(p.card_bg)
                    .border_1()
                    .border_color(p.border)
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child(Icon::new(L::Network).size(px(13.)))
                    .child(t!("Grafik: soldaki bağlamlar, sağdaki dosyalar")),
            )
            .into_any_element()
    }
}

/// Where the node with this id stands in the list.
fn index_of(graph: &Graph, id: u32) -> Option<usize> {
    graph.nodes.iter().position(|n| n.id == id)
}
