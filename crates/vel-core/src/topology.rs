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

impl Topology {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_screen(&mut self, screen: Screen) {
        self.screens.insert(screen.id, screen);
    }

    pub fn neighbour(&self, from: ScreenId, edge: Edge) -> Option<ScreenId> {
        self.screens.get(&from).and_then(|s| match edge {
            Edge::Left => s.left,
            Edge::Right => s.right,
            Edge::Top => s.top,
            Edge::Bottom => s.bottom,
        })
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
}
