//! The graph of a listing: its files and folders, the contexts they are in, and the links
//! between them.
//!
//! WHY: a file can be in several contexts at once (a project, a client, a language, a state), and
//! a folder says nothing about that. The graph shows it: the items on one side, the contexts on
//! the other, a link for every item that is in a context. What depends on what is then a glance.
//!
//! The layout is a pure function of the graph and the box it is drawn in, so it can be tested
//! without a window; the drawing is the app's.

use std::path::PathBuf;

use crate::tags::ContextKind;

/// What a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// A file or a folder of the listing.
    Item,
    /// A context (a tag with a kind) the items are in.
    Context,
}

/// One node of the graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: u32,
    pub kind: NodeKind,
    /// The name it is shown by.
    pub label: String,
    /// The file or the folder it stands for (None for a context).
    pub path: Option<PathBuf>,
    /// The colour it is drawn with (0xRRGGBB).
    pub color: u32,
    /// The kind of the context (what it is a label of).
    pub context: Option<ContextKind>,
}

/// One link: an item is in a context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    /// The item.
    pub from: u32,
    /// The context it is in.
    pub to: u32,
}

/// The graph of a listing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

impl Graph {
    /// Adds an item (a file or a folder of the listing).
    pub fn add_item(&mut self, id: u32, label: impl Into<String>, path: PathBuf, color: u32) {
        self.nodes.push(Node { id, kind: NodeKind::Item, label: label.into(), path: Some(path), color, context: None });
    }

    /// Adds a context (a tag with a kind) and returns its id.
    pub fn add_context(&mut self, id: u32, label: impl Into<String>, color: u32, kind: ContextKind) {
        self.nodes.push(Node { id, kind: NodeKind::Context, label: label.into(), path: None, color, context: Some(kind) });
    }

    /// Links an item to a context.
    pub fn link(&mut self, item: u32, context: u32) {
        if !self.edges.iter().any(|e| e.from == item && e.to == context) {
            self.edges.push(Edge { from: item, to: context });
        }
    }

    /// The node with this id.
    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The items of the graph.
    pub fn items(&self) -> impl Iterator<Item = &Node> + '_ {
        self.nodes.iter().filter(|n| n.kind == NodeKind::Item)
    }

    /// The contexts of the graph.
    pub fn contexts(&self) -> impl Iterator<Item = &Node> + '_ {
        self.nodes.iter().filter(|n| n.kind == NodeKind::Context)
    }
}

/// Where a node stands, in the box of the graph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Placement {
    /// The middle of the node.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
}

/// Lays the graph out: the contexts in a column on the left, the items in a column on the right,
/// the links between them. The columns are as tall as the taller one and each row in it is the
/// same distance from the next.
///
/// The box is the space the graph is drawn in; the node is the size of one node; the gap is the
/// room between two rows. The graph is taller than the box when there are many rows: the caller
/// scrolls it.
pub fn layout(graph: &Graph, size: (f32, f32), node: (f32, f32), gap: f32) -> Vec<Placement> {
    let mut out = vec![Placement { x: 0., y: 0., w: node.0, h: node.1 }; graph.nodes.len()];
    let contexts: Vec<usize> = graph.nodes.iter().enumerate().filter(|(_, n)| n.kind == NodeKind::Context).map(|(i, _)| i).collect();
    let items: Vec<usize> = graph.nodes.iter().enumerate().filter(|(_, n)| n.kind == NodeKind::Item).map(|(i, _)| i).collect();
    let step = node.1 + gap;
    let (cw, ch) = (node.0, (contexts.len() as f32 * step - gap).max(0.));
    let (iw, ih) = (node.0, (items.len() as f32 * step - gap).max(0.));
    // the room the two columns do not fill: a quarter on each side and half between them
    let free = (size.0 - cw - iw).max(0.);
    let left = free / 4.;
    let between = free / 2.;
    let top_c = (size.1 - ch).max(0.) / 2.;
    let top_i = (size.1 - ih).max(0.) / 2.;
    for (n, i) in contexts.iter().enumerate() {
        out[*i] = Placement { x: left, y: top_c + n as f32 * step, w: cw, h: node.1 };
    }
    for (n, i) in items.iter().enumerate() {
        out[*i] = Placement { x: left + cw + between, y: top_i + n as f32 * step, w: iw, h: node.1 };
    }
    out
}

/// The curve of a link, from one node's middle to the other's: a bend that leaves the first node
/// to the right and comes to the second one from the left, so the links of a pair do not lie on
/// top of each other.
pub fn link_path(from: (f32, f32), to: (f32, f32)) -> [(f32, f32); 4] {
    let mid = (from.0 + to.0) / 2.;
    [(from.0, from.1), (mid, from.1), (mid, to.1), (to.0, to.1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph() -> Graph {
        let mut g = Graph::default();
        g.add_item(1, "a.png", PathBuf::from(r"C:\W\a.png"), 0xFF453A);
        g.add_item(2, "b.png", PathBuf::from(r"C:\W\b.png"), 0x30D158);
        g.add_context(10, "Atlas", 0x0A84FF, ContextKind::Project);
        g.add_context(11, "Approved", 0xFFD60A, ContextKind::State);
        g.link(1, 10);
        g.link(2, 10);
        g.link(2, 11);
        g
    }

    #[test]
    fn the_graph_holds_the_items_and_the_contexts_and_the_links() {
        let g = graph();
        assert_eq!(g.items().count(), 2);
        assert_eq!(g.contexts().count(), 2);
        assert_eq!(g.edges.len(), 3);
        assert_eq!(g.node(10).unwrap().label, "Atlas");
        assert_eq!(g.node(10).unwrap().context, Some(ContextKind::Project));
        assert!(g.node(10).unwrap().path.is_none());
        assert!(g.node(1).unwrap().path.is_some());
        // the same link twice is one link
        let mut g = g;
        g.link(1, 10);
        assert_eq!(g.edges.len(), 3);
    }

    #[test]
    fn the_layout_puts_the_contexts_on_the_left_and_the_items_on_the_right() {
        let g = graph();
        let p = layout(&g, (600., 400.), (120., 32.), 12.);
        assert_eq!(p.len(), g.nodes.len());
        let ctx = p[g.node(10).unwrap().id as usize - 10]; // the contexts are the third and fourth nodes
        let _ = ctx;
        // the contexts (nodes 2 and 3 in the list) are left of the items (nodes 0 and 1)
        assert!(p[2].x < p[0].x, "the contexts are on the left");
        assert!(p[3].x < p[1].x);
        // every node is the size it was told to be
        assert_eq!((p[0].w, p[0].h), (120., 32.));
        // the rows do not lie on top of each other
        assert!(p[2].y != p[3].y);
        assert!((p[3].y - p[2].y).abs() >= 32.);
    }

    #[test]
    fn the_graph_is_taller_than_the_box_when_there_are_many_rows() {
        let mut g = Graph::default();
        for i in 0..20 {
            g.add_item(i, format!("f{i}"), PathBuf::from(format!(r"C:\W\{i}")), 0xFF453A);
        }
        g.add_context(100, "Atlas", 0x0A84FF, ContextKind::Project);
        let p = layout(&g, (600., 200.), (120., 32.), 12.);
        assert!(p[19].y + p[19].h > 200., "the caller scrolls it");
        // the two columns stand in the middle of the box, a quarter from each side
        let left = p[20].x;
        let right = p[0].x + p[0].w;
        assert!((left - (600. - right)).abs() < 1., "the columns are in the middle: {left} {right}");
    }

    #[test]
    fn a_link_leaves_the_first_node_and_comes_to_the_second() {
        let curve = link_path((0., 10.), (100., 90.));
        assert_eq!(curve[0], (0., 10.));
        assert_eq!(curve[3], (100., 90.));
        assert_eq!(curve[1].0, curve[2].0, "the bend is in the middle");
    }
}
