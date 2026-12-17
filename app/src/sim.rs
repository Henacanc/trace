use egui::Vec2;

// ── Types ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct SimNode {
    pub id: String,
    pub pos: Vec2,
    pub vel: Vec2,
    pub fixed: bool,
    pub radius: f32, // world-unit radius, used for separation constraint
}

pub const MIN_ALPHA: f32 = 0.004; // floor: sim runs continuously, never fully stops

pub struct ForceSimulation {
    pub nodes: Vec<SimNode>,
    pub edges: Vec<(usize, usize)>, // indices into nodes
    pub alpha: f32,
    tick: u64,
}

impl ForceSimulation {
    /// Create a simulation from node id list and directed edge pairs.
    /// Initial positions are scattered deterministically using id hashes.
    pub fn new(node_ids: &[String], edge_pairs: &[(String, String)]) -> Self {
        let nodes: Vec<SimNode> = node_ids.iter().enumerate().map(|(i, id)| SimNode {
            id: id.clone(),
            pos: scatter_pos(id),
            // Small initial velocity kick so nodes animate visibly from first frame
            vel: Vec2::new(
                tiny_noise(7, i, 0) * 4.0,
                tiny_noise(7, i, 1) * 4.0,
            ),
            fixed: false,
            radius: 10.0,
        }).collect();
        let edges = build_edges(&nodes, edge_pairs);
        Self { nodes, edges, alpha: 1.0, tick: 0 }
    }

    /// Advance physics one step. Alpha decays to MIN_ALPHA; sim runs forever with gentle drift.
    pub fn step(&mut self) {
        // The forces below compare every pair of nodes. Past this many the layout stays as
        // placed (radial or scattered): a graph from a cloned repo can't freeze the UI.
        if self.nodes.len() > MAX_SIMULATED { return; }
        self.tick = self.tick.wrapping_add(1);
        self.alpha *= 0.98;
        if self.alpha < MIN_ALPHA { self.alpha = MIN_ALPHA; } // floor: never freeze
        let alpha = self.alpha;
        let n = self.nodes.len();

        // Repulsion: all pairs (positive = push apart)
        let mut forces = vec![Vec2::ZERO; n];
        for i in 0..n {
            for j in (i + 1)..n {
                let d = self.nodes[i].pos - self.nodes[j].pos;
                let dist = d.length().max(1.0);
                let f = 800.0 / (dist * dist) * alpha; // positive: pushes apart
                let dir = d / dist;
                if !self.nodes[i].fixed { forces[i] += dir * f; }
                if !self.nodes[j].fixed { forces[j] -= dir * f; }
            }
        }

        // Attraction: edges (spring toward natural length 90)
        let edges = self.edges.clone();
        for (i, j) in &edges {
            let d = self.nodes[*j].pos - self.nodes[*i].pos;
            let dist = d.length().max(0.001);
            let displacement = dist - 90.0;
            let f = displacement * 0.4 * alpha;
            let dir = d / dist;
            if !self.nodes[*i].fixed { forces[*i] += dir * f; }
            if !self.nodes[*j].fixed { forces[*j] -= dir * f; }
        }

        // Noise: unconditional — keeps nodes visibly drifting at steady state
        for (i, node) in self.nodes.iter_mut().enumerate() {
            if node.fixed { continue; }
            let nx = tiny_noise(self.tick, i, 0) * 2.5 * MIN_ALPHA;
            let ny = tiny_noise(self.tick, i, 1) * 2.5 * MIN_ALPHA;
            node.vel += Vec2::new(nx, ny);
        }

        // Alpha-scaled forces + center gravity + damping + integrate
        for (i, node) in self.nodes.iter_mut().enumerate() {
            if node.fixed { continue; }
            node.vel += forces[i];
            node.vel += (Vec2::ZERO - node.pos) * 0.00008; // gentle anti-drift only
            node.vel *= 0.65;
            let spd = node.vel.length();
            if spd > 30.0 { node.vel = node.vel / spd * 30.0; } // prevent runaway
            node.pos += node.vel;
        }

        // Hard separation constraint: push overlapping nodes apart
        for i in 0..n {
            for j in (i + 1)..n {
                let d = self.nodes[i].pos - self.nodes[j].pos;
                let min_dist = self.nodes[i].radius + self.nodes[j].radius + 8.0;
                let dist = d.length();
                if dist < min_dist && dist > 0.001 {
                    let push = (min_dist - dist) * 0.5;
                    let dir = d / dist;
                    if !self.nodes[i].fixed { self.nodes[i].pos += dir * push; }
                    if !self.nodes[j].fixed { self.nodes[j].pos -= dir * push; }
                }
            }
        }
    }

    /// Pin all nodes at their current positions.
    pub fn freeze_all(&mut self) {
        for n in &mut self.nodes { n.fixed = true; }
    }

    /// Add new unfrozen nodes; existing nodes keep their fixed state.
    /// Rebuilds the edge list to include any edges involving the new nodes.
    pub fn add_nodes(&mut self, new_ids: &[String]) {
        let mut have: std::collections::HashSet<String> = self.nodes.iter().map(|n| n.id.clone()).collect();
        for id in new_ids {
            if have.insert(id.clone()) {
                self.nodes.push(SimNode {
                    id: id.clone(),
                    pos: scatter_pos(id),
                    vel: Vec2::ZERO,
                    fixed: false,
                    radius: 10.0,
                });
            }
        }
    }

    /// Remove a node and its edges, renumbering the rest. Removing from `nodes` alone
    /// leaves `edges` pointing past the end (a crash on the next step).
    pub fn remove_node(&mut self, id: &str) {
        let Some(gone) = self.nodes.iter().position(|n| n.id == id) else { return };
        self.nodes.remove(gone);
        let shift = |k: usize| if k > gone { k - 1 } else { k };
        self.edges = self.edges.iter()
            .filter(|&&(i, j)| i != gone && j != gone)
            .map(|&(i, j)| (shift(i), shift(j)))
            .collect();
    }

    /// Rebuild edge index from a fresh edge-pair list (call after add_nodes).
    pub fn rebuild_edges(&mut self, edge_pairs: &[(String, String)]) {
        self.edges = build_edges(&self.nodes, edge_pairs);
    }
}

fn scatter_pos(id: &str) -> Vec2 {
    use std::hash::{Hash, Hasher};
    use std::collections::hash_map::DefaultHasher;
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    let v = h.finish();
    let x = ((v & 0xFFFF) as f32 / 65535.0 - 0.5) * 400.0;
    let y = (((v >> 16) & 0xFFFF) as f32 / 65535.0 - 0.5) * 400.0;
    Vec2::new(x, y)
}

/// The most nodes the force simulation moves; larger graphs keep their initial layout.
pub const MAX_SIMULATED: usize = 1500;

fn build_edges(nodes: &[SimNode], pairs: &[(String, String)]) -> Vec<(usize, usize)> {
    let index: std::collections::HashMap<&str, usize> =
        nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    pairs.iter().filter_map(|(src, tgt)| Some((*index.get(src.as_str())?, *index.get(tgt.as_str())?))).collect()
}

/// Deterministic hash-based noise in [-1, 1] — no external RNG needed.
fn tiny_noise(tick: u64, idx: usize, axis: u64) -> f32 {
    let v = tick
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add((idx as u64).wrapping_mul(1_442_695_040_888_963_407))
        .wrapping_add(axis.wrapping_mul(2_246_822_519));
    ((v >> 32) as f32 / u32::MAX as f32) * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    /// A graph from a cloned repo can be huge; the UI thread must stay responsive.
    #[test]
    fn a_huge_graph_never_freezes_the_ui() {
        let ids: Vec<String> = (0..20_000).map(|i| format!("node_{i:05}")).collect();
        let pairs: Vec<(String, String)> = ids.windows(2).map(|w| (w[1].clone(), w[0].clone())).collect();
        let start = Instant::now();
        let mut sim = ForceSimulation::new(&ids, &pairs);
        for _ in 0..5 { sim.step(); }
        assert_eq!(sim.edges.len(), pairs.len());
        assert!(start.elapsed() < Duration::from_secs(2), "took {:?}", start.elapsed());
    }

    #[test]
    fn removing_a_node_keeps_the_other_edges_pointing_at_the_right_nodes() {
        let ids: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let pairs = vec![("b".to_string(), "c".to_string()), ("a".to_string(), "c".to_string())];
        let mut sim = ForceSimulation::new(&ids, &pairs);
        sim.remove_node("a");
        for _ in 0..5 { sim.step(); } // used to index past the end after a delete
        let named: Vec<(String, String)> = sim.edges.iter()
            .map(|&(i, j)| (sim.nodes[i].id.clone(), sim.nodes[j].id.clone())).collect();
        assert_eq!(named, vec![("b".to_string(), "c".to_string())]);
    }

    use super::*;

    #[test]
    fn test_sim_settles_at_floor() {
        let ids: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        let edges = vec![("a".to_string(), "b".to_string()), ("b".to_string(), "c".to_string())];
        let mut sim = ForceSimulation::new(&ids, &edges);
        for _ in 0..2000 { sim.step(); }
        // Alpha decays to MIN_ALPHA and stays there (continuous sim never stops)
        assert!((sim.alpha - MIN_ALPHA).abs() < 0.0002,
            "alpha must settle at floor {MIN_ALPHA}: got {}", sim.alpha);
    }

    #[test]
    fn test_sim_zero_edges_no_panic() {
        let ids: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        let mut sim = ForceSimulation::new(&ids, &[]);
        for _ in 0..10 { sim.step(); } // must not panic
    }

    #[test]
    fn test_add_nodes_unfrozen() {
        let ids: Vec<String> = vec!["a".into()];
        let mut sim = ForceSimulation::new(&ids, &[]);
        sim.freeze_all();
        assert!(sim.nodes[0].fixed, "existing node must be fixed after freeze_all");
        sim.add_nodes(&["b".to_string()]);
        let b = sim.nodes.iter().find(|n| n.id == "b").expect("b must exist");
        assert!(!b.fixed, "newly added node must not be fixed");
        let a = sim.nodes.iter().find(|n| n.id == "a").expect("a must exist");
        assert!(a.fixed, "pre-existing node must stay fixed after add_nodes");
    }
}
