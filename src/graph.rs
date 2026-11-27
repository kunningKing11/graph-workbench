use serde::{Deserialize, Serialize};

pub const EXACT_LIMIT: usize = 18;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Graph {
    pub vertices: Vec<(f64, f64)>,
    pub edges: Vec<(usize, usize)>,
}

impl Graph {
    pub fn validate(&mut self) -> Result<(), String> {
        if self
            .vertices
            .iter()
            .any(|&(x, y)| !x.is_finite() || !y.is_finite())
        {
            return Err("Vertex coordinates must be finite.".into());
        }
        for (a, b) in &mut self.edges {
            if *a == *b || *a >= self.vertices.len() || *b >= self.vertices.len() {
                return Err("Invalid edge endpoints.".into());
            }
            if *a > *b {
                std::mem::swap(a, b);
            }
        }
        self.edges.sort_unstable();
        self.edges.dedup();
        Ok(())
    }

    pub fn adjacency(&self) -> Vec<Vec<usize>> {
        let mut adj = vec![vec![]; self.vertices.len()];
        for &(a, b) in &self.edges {
            adj[a].push(b);
            adj[b].push(a);
        }
        adj
    }

    pub fn toggle_edge(&mut self, a: usize, b: usize) {
        let edge = (a.min(b), a.max(b));
        if let Some(index) = self.edges.iter().position(|&e| e == edge) {
            self.edges.remove(index);
        } else {
            self.edges.push(edge);
        }
    }

    pub fn remove_vertex(&mut self, vertex: usize) {
        self.vertices.remove(vertex);
        self.edges.retain(|&(a, b)| a != vertex && b != vertex);
        for (a, b) in &mut self.edges {
            *a -= usize::from(*a > vertex);
            *b -= usize::from(*b > vertex);
        }
    }

    pub fn forcing(&self, mut blue: Vec<bool>) -> (Vec<bool>, Vec<(usize, usize)>) {
        let adj = self.adjacency();
        let mut forces = Vec::new();
        loop {
            let before = forces.len();
            for (from, neighbors) in adj.iter().enumerate() {
                if blue[from] {
                    let mut white = neighbors.iter().copied().filter(|&v| !blue[v]);
                    if let (Some(to), None) = (white.next(), white.next()) {
                        blue[to] = true;
                        forces.push((from, to));
                    }
                }
            }
            if forces.len() == before {
                return (blue, forces);
            }
        }
    }

    pub fn structure(&self) -> (usize, Vec<bool>) {
        let adj = self.adjacency();
        let mut seen = vec![false; adj.len()];
        let mut stem = vec![false; adj.len()];
        let mut degrees: Vec<_> = adj.iter().map(Vec::len).collect();
        let mut components = 0;
        for root in 0..adj.len() {
            if seen[root] {
                continue;
            }
            components += 1;
            let mut component = vec![root];
            seen[root] = true;
            let mut index = 0;
            let mut degree_sum = 0;
            while index < component.len() {
                let v = component[index];
                index += 1;
                degree_sum += adj[v].len();
                for &w in &adj[v] {
                    if !seen[w] {
                        seen[w] = true;
                        component.push(w);
                    }
                }
            }
            if degree_sum / 2 != component.len() - 1 {
                continue;
            }
            let mut leaves = Vec::new();
            for v in component {
                stem[v] = true;
                if degrees[v] <= 1 {
                    leaves.push(v);
                }
            }
            while let Some(v) = leaves.pop() {
                if adj[v].len() >= 3 {
                    continue;
                }
                stem[v] = false;
                for &w in &adj[v] {
                    if stem[w] {
                        degrees[w] -= 1;
                        if degrees[w] == 1 {
                            leaves.push(w);
                        }
                    }
                }
            }
        }
        (components, stem)
    }
}

pub struct Exact {
    pub connected: Vec<Vec<u32>>,
    pub disconnected: Vec<Vec<u32>>,
}

impl Exact {
    pub fn compute(graph: &Graph) -> Self {
        let n = graph.vertices.len();
        assert!(n <= EXACT_LIMIT);
        let adj: Vec<u32> = graph
            .adjacency()
            .iter()
            .map(|neighbors| neighbors.iter().fold(0, |mask, &v| mask | 1 << v))
            .collect();
        let mut result = Self {
            connected: vec![vec![]; n + 1],
            disconnected: vec![vec![]; n + 1],
        };
        let full = (1 << n) - 1;
        for seed in 0u32..=full {
            let mut blue = seed;
            loop {
                let before = blue;
                let mut remaining = blue;
                while remaining != 0 {
                    let v = remaining.trailing_zeros() as usize;
                    remaining &= remaining - 1;
                    let white = adj[v] & !blue;
                    if white.is_power_of_two() {
                        blue |= white;
                    }
                }
                if blue == before || blue == full {
                    break;
                }
            }
            if blue != full {
                continue;
            }
            let mut reached = 0;
            let mut pending = seed & seed.wrapping_neg();
            while pending != 0 {
                let v = pending.trailing_zeros() as usize;
                reached |= 1 << v;
                pending &= !(1 << v);
                pending |= adj[v] & seed & !reached;
            }
            let groups = if seed != 0 && reached == seed {
                &mut result.connected
            } else {
                &mut result.disconnected
            };
            groups[seed.count_ones() as usize].push(seed);
        }
        result
    }
}

pub fn polynomial(counts: &[usize]) -> String {
    let terms = counts
        .iter()
        .enumerate()
        .filter_map(|(k, &count)| {
            if count == 0 {
                return None;
            }
            Some(match k {
                0 => count.to_string(),
                1 if count == 1 => "x".into(),
                1 => format!("{count}x"),
                _ if count == 1 => format!("x^{k}"),
                _ => format!("{count}x^{k}"),
            })
        })
        .collect::<Vec<_>>();
    if terms.is_empty() {
        "0".into()
    } else {
        terms.join(" + ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(n: usize, edges: &[(usize, usize)]) -> Graph {
        Graph {
            vertices: vec![(0.0, 0.0); n],
            edges: edges.to_vec(),
        }
    }

    #[test]
    fn path_counts_and_disconnected_seeds() {
        let path = graph(3, &[(0, 1), (1, 2)]);
        let exact = Exact::compute(&path);
        assert_eq!(
            exact.connected.iter().map(Vec::len).collect::<Vec<_>>(),
            [0, 2, 2, 1]
        );
        assert_eq!(exact.disconnected[2], [0b101]);
        assert_eq!(path.structure(), (1, vec![false; 3]));
        assert_eq!(polynomial(&[0, 2, 3, 1]), "2x + 3x^2 + x^3");
        assert_eq!(
            path.forcing(vec![true, false, false]),
            (vec![true; 3], vec![(0, 1), (1, 2)])
        );
    }

    #[test]
    fn stem_spans_branch_vertices_and_skips_cyclic_components() {
        let forest_and_cycle = graph(
            10,
            &[
                (0, 1),
                (1, 2),
                (0, 3),
                (0, 4),
                (2, 5),
                (2, 6),
                (7, 8),
                (8, 9),
                (7, 9),
            ],
        );
        let (components, stem) = forest_and_cycle.structure();
        assert_eq!(components, 2);
        assert_eq!(
            stem,
            [true, true, true, false, false, false, false, false, false, false]
        );
        assert!(Exact::compute(&forest_and_cycle)
            .connected
            .iter()
            .all(Vec::is_empty));
    }

    #[test]
    fn enumeration_matches_simulation_for_every_seed_on_a_cycle_with_a_tail() {
        let graph = graph(5, &[(0, 1), (1, 2), (0, 2), (1, 3), (3, 4)]);
        let exact = Exact::compute(&graph);
        for mask in 0u32..32 {
            let seeds = (0..5).map(|v| mask & (1 << v) != 0).collect();
            let successful = graph.forcing(seeds).0.into_iter().all(|blue| blue);
            let k = mask.count_ones() as usize;
            assert_eq!(
                successful,
                exact.connected[k].contains(&mask) || exact.disconnected[k].contains(&mask)
            );
        }
    }
}
