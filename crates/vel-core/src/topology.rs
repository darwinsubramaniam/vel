use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::message::ScreenId;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Topology {
    pub screens: HashMap<ScreenId, Screen>,
    pub primary: Option<ScreenId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Screen {
    pub id: ScreenId,
    pub name: String,
    pub left: Option<ScreenId>,
    pub right: Option<ScreenId>,
    pub top: Option<ScreenId>,
    pub bottom: Option<ScreenId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub fn opposite(self) -> Edge {
        match self {
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        }
    }
}

impl Topology {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_screen(&mut self, screen: Screen) {
        self.screens.insert(screen.id, screen);
    }

    /// Adds a screen only if not already present.
    pub fn ensure_screen(&mut self, id: ScreenId, name: &str) {
        self.screens.entry(id).or_insert_with(|| Screen {
            id,
            name: name.to_string(),
            left: None,
            right: None,
            top: None,
            bottom: None,
        });
    }

    pub fn neighbour(&self, from: ScreenId, edge: Edge) -> Option<ScreenId> {
        self.screens.get(&from).and_then(|s| match edge {
            Edge::Left => s.left,
            Edge::Right => s.right,
            Edge::Top => s.top,
            Edge::Bottom => s.bottom,
        })
    }

    /// Replaces all neighbour links with the provided set.
    /// `links` is a list of (from, edge, to) triples. Both directions must be
    /// present in the list — the caller is responsible for symmetry.
    pub fn set_links(&mut self, links: &[(ScreenId, Edge, ScreenId)]) {
        for screen in self.screens.values_mut() {
            screen.left = None;
            screen.right = None;
            screen.top = None;
            screen.bottom = None;
        }
        for &(from, edge, to) in links {
            if let Some(s) = self.screens.get_mut(&from) {
                match edge {
                    Edge::Left => s.left = Some(to),
                    Edge::Right => s.right = Some(to),
                    Edge::Top => s.top = Some(to),
                    Edge::Bottom => s.bottom = Some(to),
                }
            }
        }
    }

    pub fn remove_screen(&mut self, id: ScreenId) {
        self.screens.remove(&id);
        // clear dangling references
        for screen in self.screens.values_mut() {
            if screen.left == Some(id) { screen.left = None; }
            if screen.right == Some(id) { screen.right = None; }
            if screen.top == Some(id) { screen.top = None; }
            if screen.bottom == Some(id) { screen.bottom = None; }
        }
        if self.primary == Some(id) {
            self.primary = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn make_screen(name: &str) -> Screen {
        Screen {
            id: Uuid::new_v4(),
            name: name.to_string(),
            left: None,
            right: None,
            top: None,
            bottom: None,
        }
    }

    #[test]
    fn add_and_retrieve_neighbour() {
        let mut topo = Topology::new();
        let mut left = make_screen("left");
        let right = make_screen("right");
        left.right = Some(right.id);
        let left_id = left.id;
        let right_id = right.id;
        topo.add_screen(left);
        topo.add_screen(right);

        assert_eq!(topo.neighbour(left_id, Edge::Right), Some(right_id));
        assert_eq!(topo.neighbour(left_id, Edge::Left), None);
    }

    #[test]
    fn remove_screen_clears_references() {
        let mut topo = Topology::new();
        let mut a = make_screen("a");
        let b = make_screen("b");
        a.right = Some(b.id);
        let a_id = a.id;
        let b_id = b.id;
        topo.add_screen(a);
        topo.add_screen(b);

        topo.remove_screen(b_id);

        assert!(topo.screens.get(&b_id).is_none());
        assert_eq!(topo.screens.get(&a_id).unwrap().right, None);
    }

    #[test]
    fn neighbour_unknown_screen_returns_none() {
        let topo = Topology::new();
        assert_eq!(topo.neighbour(Uuid::new_v4(), Edge::Left), None);
    }

    #[test]
    fn ensure_screen_adds_once() {
        let mut topo = Topology::new();
        let id = Uuid::new_v4();
        topo.ensure_screen(id, "a");
        topo.ensure_screen(id, "b"); // second call should not overwrite
        assert_eq!(topo.screens[&id].name, "a");
    }

    #[test]
    fn set_links_replaces_all() {
        let mut topo = Topology::new();
        let a = make_screen("a");
        let b = make_screen("b");
        let c = make_screen("c");
        let (a_id, b_id, c_id) = (a.id, b.id, c.id);
        topo.add_screen(a);
        topo.add_screen(b);
        topo.add_screen(c);

        // Set initial: a→right→b
        topo.set_links(&[(a_id, Edge::Right, b_id), (b_id, Edge::Left, a_id)]);
        assert_eq!(topo.neighbour(a_id, Edge::Right), Some(b_id));

        // Replace: a→right→c (old link to b should be gone)
        topo.set_links(&[(a_id, Edge::Right, c_id), (c_id, Edge::Left, a_id)]);
        assert_eq!(topo.neighbour(a_id, Edge::Right), Some(c_id));
        assert_eq!(topo.neighbour(b_id, Edge::Left), None);
    }

    #[test]
    fn edge_opposite() {
        assert_eq!(Edge::Left.opposite(), Edge::Right);
        assert_eq!(Edge::Right.opposite(), Edge::Left);
        assert_eq!(Edge::Top.opposite(), Edge::Bottom);
        assert_eq!(Edge::Bottom.opposite(), Edge::Top);
    }
}
