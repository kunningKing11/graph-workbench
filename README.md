# Graph Workbench

A Rust desktop editor for finite, simple, undirected graphs. Install Rust and
GTK 4.10 or newer, including its development libraries (`gtk4-devel` on
Fedora or `libgtk-4-dev` on Debian/Ubuntu), then run:

```sh
cargo run --release
```

Use the editing menu to add, move, or delete vertices. In **Toggle edge**
mode, click two vertices to add or remove the edge between them. Load a
template to start with a path, cycle, star, or unicyclic graph with pendant
paths. **Save** and **Open** store and restore the graph and its layout in JSON.

## Analysis

- **Compute sets and polynomials** enumerates seed sets for graphs with 1–18 vertices.
  Each coefficient of x^k counts the successful seed sets of size k. Ordinary
  zero forcing counts all successful sets. Connected zero forcing requires the
  seeds to induce a connected subgraph. The disconnected-seed polynomial counts
  the remaining successful sets.
- The set browser filters by category and size. Use the page control to browse
  beyond the first 100 results. Choosing a set marks its vertices on the canvas.
  **Pick starting vertices** also lets you choose a set manually. **Step** applies one
  force, **Run to end** applies the remaining forces, and **Reset** restores the
  initial coloring. The status shows progress and the latest force.
- A tree stem is the minimal subtree spanning the vertices of degree at least
  three. The canvas highlights stems independently in each tree component.
  Paths and isolated vertices have empty stems. Cyclic components are outside
  the scope of this definition.
- The structural summary shows vertex and edge counts, connected components,
  leaves, and cycle rank.
