mod graph;

use graph::{polynomial, Exact, Graph, EXACT_LIMIT};
use gtk::{gdk, glib, prelude::*};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Default)]
struct State {
    graph: Graph,
    seeds: Vec<bool>,
    stem: Vec<bool>,
    playback: Option<Playback>,
    edge_start: Option<usize>,
    drag: Option<usize>,
    exact: Option<Exact>,
    revision: u64,
}

struct Playback {
    blue: Vec<bool>,
    forces: Vec<(usize, usize)>,
    applied: usize,
}

impl Playback {
    fn new(graph: &Graph, seeds: &[bool]) -> Self {
        let blue = seeds.to_vec();
        let (_, forces) = graph.forcing(blue.clone());
        Self {
            blue,
            forces,
            applied: 0,
        }
    }

    fn advance(&mut self, to_end: bool) {
        let next = if to_end {
            self.forces.len()
        } else {
            (self.applied + 1).min(self.forces.len())
        };
        for &(_, target) in &self.forces[self.applied..next] {
            self.blue[target] = true;
        }
        self.applied = next;
    }
}

impl State {
    fn changed(&mut self) -> usize {
        self.revision += 1;
        self.exact = None;
        self.playback = None;
        let (components, stem) = self.graph.structure();
        self.stem = stem;
        components
    }

    fn replace(&mut self, graph: Graph) {
        self.seeds = vec![false; graph.vertices.len()];
        self.graph = graph;
        self.edge_start = None;
        self.drag = None;
    }
}

fn template(kind: &str, width: f64, height: f64) -> Graph {
    let n = if kind == "Cycle + paths" { 9 } else { 7 };
    let radius = (width.min(height) * 0.29).max(55.0);
    let (cx, cy) = (width / 2.0, height / 2.0);
    let mut graph = Graph::default();
    for i in 0..n {
        let angle = std::f64::consts::TAU * i as f64 / n as f64;
        graph
            .vertices
            .push((cx + radius * angle.cos(), cy + radius * angle.sin()));
    }
    match kind {
        "Path" => {
            for (i, point) in graph.vertices.iter_mut().enumerate() {
                *point = (width * (i + 1) as f64 / (n + 1) as f64, cy);
            }
            graph.edges.extend((1..n).map(|i| (i - 1, i)));
        }
        "Star" => {
            graph.vertices[0] = (cx, cy);
            graph.edges.extend((1..n).map(|i| (0, i)));
        }
        "Cycle + paths" => {
            for (i, point) in graph.vertices.iter_mut().enumerate() {
                let angle = std::f64::consts::TAU * (i % 4) as f64 / 4.0;
                let r = radius
                    * if i < 4 {
                        0.55
                    } else if i < 8 {
                        1.0
                    } else {
                        1.45
                    };
                *point = (cx + r * angle.cos(), cy + r * angle.sin());
            }
            graph.edges.extend([
                (0, 1),
                (1, 2),
                (2, 3),
                (0, 3),
                (0, 4),
                (1, 5),
                (2, 6),
                (3, 7),
                (4, 8),
            ]);
        }
        _ => {
            graph.edges.extend((1..n).map(|i| (i - 1, i)));
            graph.edges.push((0, n - 1));
        }
    }
    graph
}

fn names(vertices: impl Iterator<Item = usize>) -> String {
    let list: Vec<_> = vertices.map(|v| (v + 1).to_string()).collect();
    format!("{{{}}}", list.join(", "))
}

fn show_starting_count(status: &gtk::Label, seeds: &[bool]) {
    let count = seeds.iter().filter(|&&seed| seed).count();
    status.set_text(&format!("Starting vertices selected: {count}"));
    status.set_tooltip_text(None);
}

fn section_title(title: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_markup(&format!("<b>{}</b>", glib::markup_escape_text(title)));
    label.set_xalign(0.0);
    label
}

fn build(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Graph Workbench")
        .default_width(1120)
        .default_height(740)
        .build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_border_width(10);
    window.add(&root);
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    root.pack_start(&toolbar, false, false, 0);
    let mode = gtk::ComboBoxText::new();
    for name in [
        "Add vertex",
        "Toggle edge",
        "Move vertex",
        "Delete vertex",
        "Pick starting vertices",
    ] {
        mode.append_text(name);
    }
    mode.set_active(Some(0));
    toolbar.pack_start(&gtk::Label::new(Some("Tool")), false, false, 0);
    toolbar.pack_start(&mode, false, false, 0);
    let templates = gtk::ComboBoxText::new();
    for name in ["Path", "Cycle", "Star", "Cycle + paths"] {
        templates.append_text(name);
    }
    templates.set_active(Some(3));
    let load_template = gtk::Button::with_label("Load example");
    templates.set_tooltip_text(Some("Choose an example graph"));
    load_template.set_tooltip_text(Some(
        "Replace the current graph with this example. Undo restores your graph.",
    ));
    toolbar.pack_start(&templates, false, false, 0);
    toolbar.pack_start(&load_template, false, false, 0);
    let undo = gtk::Button::with_label("Undo");
    let open = gtk::Button::with_label("Open…");
    let save = gtk::Button::with_label("Save…");
    let clear = gtk::Button::with_label("Clear");
    for button in [&undo, &open, &save, &clear] {
        toolbar.pack_start(button, false, false, 0);
    }

    let tips = gtk::Label::new(Some("Click empty space to add a vertex."));
    tips.set_xalign(0.0);
    root.pack_start(&tips, false, false, 0);
    let split = gtk::Paned::new(gtk::Orientation::Horizontal);
    root.pack_start(&split, true, true, 0);
    let canvas = gtk::DrawingArea::new();
    canvas.set_size_request(320, 280);
    split.pack1(&canvas, true, false);

    let side = gtk::Box::new(gtk::Orientation::Vertical, 8);
    side.set_margin_start(10);
    side.set_size_request(390, -1);
    split.pack2(&side, false, false);
    side.pack_start(&section_title("Graph properties"), false, false, 0);
    let summary = gtk::Label::new(None);
    summary.set_xalign(0.0);
    summary.set_selectable(true);
    summary.set_line_wrap(true);
    side.pack_start(&summary, false, false, 0);

    side.pack_start(
        &gtk::Separator::new(gtk::Orientation::Horizontal),
        false,
        false,
        0,
    );
    let analysis_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let analyze = gtk::Button::with_label("Compute sets and polynomials");
    analysis_header.pack_start(&section_title("Zero forcing"), true, true, 0);
    analysis_header.pack_end(&analyze, false, false, 0);
    side.pack_start(&analysis_header, false, false, 0);
    let report = gtk::TextView::new();
    report.set_editable(false);
    report.set_cursor_visible(false);
    report.set_wrap_mode(gtk::WrapMode::WordChar);
    report.set_left_margin(10);
    report.set_right_margin(10);
    report.set_top_margin(8);
    let report_scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    report_scroll.add(&report);
    side.pack_start(&report_scroll, true, true, 0);

    side.pack_start(&section_title("Browse starting sets"), false, false, 0);
    let filters = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    let category = gtk::ComboBoxText::new();
    for label in ["All valid sets", "Connected sets", "Disconnected sets"] {
        category.append_text(label);
    }
    category.set_active(Some(0));
    category.set_tooltip_text(Some(
        "Filter by whether the starting vertices are connected to each other within the set",
    ));
    let size = gtk::SpinButton::with_range(0.0, EXACT_LIMIT as f64, 1.0);
    size.set_tooltip_text(Some("Number of initially colored vertices"));
    let offset = gtk::SpinButton::with_range(1.0, 1.0, 1.0);
    offset.set_tooltip_text(Some("Page number"));
    filters.pack_start(&category, true, true, 0);
    filters.pack_start(&gtk::Label::new(Some("Vertices")), false, false, 0);
    filters.pack_start(&size, false, false, 0);
    filters.pack_start(&gtk::Label::new(Some("Page")), false, false, 0);
    filters.pack_start(&offset, false, false, 0);
    side.pack_start(&filters, false, false, 0);
    let sets = gtk::ComboBoxText::new();
    sets.set_sensitive(false);
    let starting_set = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    starting_set.pack_start(&sets, true, true, 0);
    let pick = gtk::Button::with_label("Pick on canvas");
    starting_set.pack_end(&pick, false, false, 0);
    side.pack_start(&starting_set, false, false, 0);
    pick.connect_clicked(glib::clone!(@strong mode => move |_| mode.set_active(Some(4))));
    sets.set_tooltip_text(Some("Choose which numbered vertices start colored"));
    side.pack_start(
        &gtk::Separator::new(gtk::Orientation::Horizontal),
        false,
        false,
        0,
    );
    side.pack_start(&section_title("Forcing playback"), false, false, 0);
    let playback_controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let step = gtk::Button::with_label("Step");
    let simulate = gtk::Button::with_label("Run to end");
    let reset = gtk::Button::with_label("Reset");
    step.set_tooltip_text(Some("Color one more vertex using the forcing rule"));
    reset.set_tooltip_text(Some("Return to the initial coloring"));
    for button in [&step, &simulate, &reset] {
        playback_controls.pack_start(button, false, false, 0);
    }
    side.pack_start(&playback_controls, false, false, 0);
    let legend = gtk::Label::new(Some(
        "Green: tree stem  ·  Amber: starting vertex  ·  Blue: forced vertex",
    ));
    legend.set_line_wrap(true);
    legend.set_xalign(0.0);
    side.pack_start(&legend, false, false, 0);
    let file_status = gtk::Label::new(None);
    file_status.set_xalign(0.0);
    file_status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    root.pack_start(&file_status, false, false, 0);
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_selectable(true);
    status.set_line_wrap(true);
    side.pack_start(&status, false, false, 0);

    let state = Rc::new(RefCell::new(State::default()));
    let history = Rc::new(RefCell::new(Vec::<Graph>::new()));
    let refresh = Rc::new({
        let (state, canvas, summary, report, sets, analyze, status) = (
            state.clone(),
            canvas.clone(),
            summary.clone(),
            report.clone(),
            sets.clone(),
            analyze.clone(),
            status.clone(),
        );
        let filters = filters.clone();
        move || {
            status.set_text("Choose a starting set or use Pick on canvas.");
            status.set_tooltip_text(None);
            let mut s = state.borrow_mut();
            let components = s.changed();
            let n = s.graph.vertices.len();
            let m = s.graph.edges.len();
            let stem = names(
                s.stem
                    .iter()
                    .enumerate()
                    .filter(|&(_, &inside)| inside)
                    .map(|(v, _)| v),
            );
            let leaves = names(
                s.graph
                    .adjacency()
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.len() == 1)
                    .map(|(v, _)| v),
            );
            summary.set_text(&format!("{n} vertices   ·   {m} edges   ·   {components} components\nCycle rank {}   ·   Leaves {leaves}\nTree-component stems {stem}", m + components - n));
            analyze.set_sensitive((1..=EXACT_LIMIT).contains(&n));
            report.buffer().unwrap().set_text(&format!("Exact enumeration supports 1–{EXACT_LIMIT} vertices. Results include each polynomial and the smallest valid starting-set size."));
            canvas.queue_draw();
            drop(s);
            sets.remove_all();
            sets.append_text("Compute results to browse sets");
            sets.set_active(Some(0));
            sets.set_sensitive(false);
            filters.set_sensitive(false);
        }
    });

    canvas.connect_draw(glib::clone!(@strong state => move |_, cr| {
        let s = state.borrow();
        cr.set_source_rgb(0.055, 0.085, 0.13);
        let _ = cr.paint();
        for &(a, b) in &s.graph.edges {
            let (x1, y1) = s.graph.vertices[a];
            let (x2, y2) = s.graph.vertices[b];
            if s.stem[a] && s.stem[b] {
                cr.set_source_rgb(0.30, 0.82, 0.62);
                cr.set_line_width(3.0);
            } else {
                cr.set_source_rgb(0.37, 0.48, 0.62);
                cr.set_line_width(2.0);
            }
            cr.move_to(x1, y1);
            cr.line_to(x2, y2);
            let _ = cr.stroke();
        }
        cr.select_font_face("Sans", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Bold);
        cr.set_font_size(12.0);
        for (v, &(x, y)) in s.graph.vertices.iter().enumerate() {
            let color = if s.seeds[v] { (1.0, 0.73, 0.31) }
                else if s.playback.as_ref().is_some_and(|run| run.blue[v]) { (0.39, 0.69, 1.0) }
                else if s.stem[v] { (0.30, 0.82, 0.62) }
                else { (0.76, 0.84, 0.95) };
            cr.new_path();
            cr.arc(x, y, 15.0, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(color.0, color.1, color.2);
            let _ = cr.fill_preserve();
            if s.edge_start == Some(v) {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_line_width(3.0);
                let _ = cr.stroke();
            } else {
                cr.new_path();
            }
            cr.set_source_rgb(0.05, 0.08, 0.12);
            let label = (v + 1).to_string();
            if let Ok(bounds) = cr.text_extents(&label) {
                cr.move_to(x - bounds.width() / 2.0 - bounds.x_bearing(), y - bounds.height() / 2.0 - bounds.y_bearing());
                let _ = cr.show_text(&label);
            }
        }
        glib::Propagation::Proceed
    }));
    mode.connect_changed(
        glib::clone!(@strong state, @strong canvas, @strong tips => move |mode| {
            let mut s = state.borrow_mut();
            s.edge_start = None;
            s.drag = None;
            tips.set_text(match mode.active() {
                Some(1) => "Click two vertices to add or remove their edge.",
                Some(2) => "Drag a vertex to reposition it.",
                Some(3) => "Click a vertex to remove it and its incident edges.",
                Some(4) => "Click a vertex to add or remove it from the starting set.",
                _ => "Click empty space to add a vertex.",
            });
            canvas.queue_draw();
        }),
    );
    canvas.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::BUTTON1_MOTION_MASK,
    );
    canvas.connect_button_press_event(glib::clone!(@strong state, @strong history, @strong mode, @strong refresh, @strong status => move |canvas, event| {
        if event.button() != 1 { return glib::Propagation::Proceed; }
        let mut s = state.borrow_mut();
        let (x, y) = event.position();
        let hit = s.graph.vertices.iter().rposition(|&(vx, vy)| (vx - x).hypot(vy - y) <= 16.0);
        let previous = s.graph.clone();
        let changed = match (mode.active(), hit) {
            (Some(0), None) => {
                s.graph.vertices.push((x, y));
                s.seeds.push(false);
                true
            }
            (Some(1), Some(v)) => match s.edge_start.take() {
                Some(a) if a != v => { s.graph.toggle_edge(a, v); true }
                Some(_) => false,
                None => { s.edge_start = Some(v); false }
            },
            (Some(1), None) => { s.edge_start = None; false }
            (Some(2), Some(v)) => {
                history.borrow_mut().push(previous.clone());
                s.drag = Some(v);
                false
            }
            (Some(3), Some(v)) => {
                s.graph.remove_vertex(v);
                s.seeds.remove(v);
                true
            }
            (Some(4), Some(v)) => {
                s.seeds[v] = !s.seeds[v];
                show_starting_count(&status, &s.seeds);
                s.playback = None;
                false
            }
            _ => false,
        };
        drop(s);
        if changed {
            history.borrow_mut().push(previous);
            refresh();
        }
        canvas.queue_draw();
        glib::Propagation::Stop
    }));
    canvas.connect_motion_notify_event(glib::clone!(@strong state => move |canvas, event| {
        let mut s = state.borrow_mut();
        if let Some(v) = s.drag {
            let (x, y) = event.position();
            s.graph.vertices[v] = (x.clamp(16.0, f64::from(canvas.allocated_width() - 16)), y.clamp(16.0, f64::from(canvas.allocated_height() - 16)));
            canvas.queue_draw();
        }
        glib::Propagation::Proceed
    }));
    canvas.connect_button_release_event(glib::clone!(@strong state => move |_, _| {
        state.borrow_mut().drag = None;
        glib::Propagation::Proceed
    }));

    let replace = Rc::new(
        glib::clone!(@strong state, @strong history, @strong refresh => move |graph| {
            let mut s = state.borrow_mut();
            history.borrow_mut().push(s.graph.clone());
            s.replace(graph);
            drop(s);
            refresh();
        }),
    );
    undo.connect_clicked(
        glib::clone!(@strong state, @strong history, @strong refresh => move |_| {
            if let Some(graph) = history.borrow_mut().pop() {
                state.borrow_mut().replace(graph);
                refresh();
            }
        }),
    );
    clear.connect_clicked(glib::clone!(@strong replace => move |_| replace(Graph::default())));
    load_template.connect_clicked(glib::clone!(@strong templates, @strong canvas, @strong replace => move |_| {
        if let Some(kind) = templates.active_text() {
            replace(template(kind.as_str(), f64::from(canvas.allocated_width()), f64::from(canvas.allocated_height())));
        }
    }));

    for (button, action) in [
        (open, gtk::FileChooserAction::Open),
        (save, gtk::FileChooserAction::Save),
    ] {
        button.connect_clicked(glib::clone!(@weak window, @strong state, @strong replace, @strong file_status => move |_| {
            let saving = action == gtk::FileChooserAction::Save;
            let verb = if saving { "Save" } else { "Open" };
            let chooser = gtk::FileChooserNative::new(Some(verb), Some(&window), action, Some(verb), Some("Cancel"));
            if saving {
                chooser.set_current_name("graph.json");
                chooser.set_do_overwrite_confirmation(true);
            }
            if chooser.run() == gtk::ResponseType::Accept {
                if let Some(path) = chooser.filename() {
                    let result = if saving {
                        serde_json::to_vec_pretty(&state.borrow().graph).map_err(|e| e.to_string())
                            .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()))
                    } else {
                        std::fs::read(&path).map_err(|e| e.to_string()).and_then(|bytes| {
                            let mut graph: Graph = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                            graph.validate()?;
                            replace(graph);
                            Ok(())
                        })
                    };
                    file_status.set_text(&match result {
                        Ok(()) => format!("{verb} complete · {}", path.display()),
                        Err(error) => format!("{verb} failed · {error}"),
                    });
                }
            }
        }));
    }

    let populate = Rc::new(
        glib::clone!(@strong state, @strong sets, @strong category, @strong size, @strong offset => move || {
            let s = state.borrow();
            let Some(exact) = &s.exact else { return };
            let k = size.value_as_int() as usize;
            let mut masks = Vec::new();
            if k < exact.connected.len() {
                if category.active() != Some(2) { masks.extend_from_slice(&exact.connected[k]); }
                if category.active() != Some(1) { masks.extend_from_slice(&exact.disconnected[k]); }
            }
            drop(s);
            let pages = masks.len().div_ceil(100).max(1);
            offset.set_range(1.0, pages as f64);
            let page = offset.value_as_int() as usize - 1;
            sets.remove_all();
            sets.set_sensitive(!masks.is_empty());
            for &mask in masks.iter().skip(page * 100).take(100) {
                let label = names((0..EXACT_LIMIT).filter(|&v| mask & (1 << v) != 0));
                sets.append(Some(&mask.to_string()), &label);
            }
            if masks.is_empty() {
                sets.append_text("No sets of this size");
            } else {
                sets.append_text(&format!("Choose a set · {} matches", masks.len()));
            }
            sets.set_active(Some(masks.len().saturating_sub(page * 100).min(100) as u32));
        }),
    );
    category.connect_changed(glib::clone!(@strong populate => move |_| populate()));
    size.connect_value_changed(glib::clone!(@strong populate => move |_| populate()));
    offset.connect_value_changed(glib::clone!(@strong populate => move |_| populate()));
    sets.connect_changed(
        glib::clone!(@strong state, @strong canvas, @strong status => move |sets| {
            if let Some(mask) = sets.active_id().and_then(|id| id.parse::<u32>().ok()) {
                let mut s = state.borrow_mut();
                for (v, seed) in s.seeds.iter_mut().enumerate() {
                    *seed = mask & (1 << v) != 0;
                }
                s.playback = None;
                show_starting_count(&status, &s.seeds);
                canvas.queue_draw();
            }
        }),
    );

    for (button, to_end) in [(step, false), (simulate, true)] {
        button.connect_clicked(glib::clone!(@strong state, @strong canvas, @strong status => move |_| {
            let mut s = state.borrow_mut();
            if s.playback.is_none() {
                s.playback = Some(Playback::new(&s.graph, &s.seeds));
            }
            let run = s.playback.as_mut().unwrap();
            run.advance(to_end);
            let count = run.blue.iter().filter(|&&v| v).count();
            let mut message = format!("Force {}/{} · Colored {count}/{}", run.applied, run.forces.len(), run.blue.len());
            if let Some(&(from, to)) = run.forces[..run.applied].last() {
                message.push_str(&format!(" · Last force {} → {}", from + 1, to + 1));
            }
            if run.applied == run.forces.len() {
                message.push_str(if count == run.blue.len() && count > 0 { " · Complete" } else { " · No further forces" });
            }
            status.set_text(&message);
            let sequence = run.forces[..run.applied].iter()
                .map(|&(a, b)| format!("{} → {}", a + 1, b + 1)).collect::<Vec<_>>().join(", ");
            status.set_tooltip_text(Some(&format!("{message}\n{sequence}")));
            canvas.queue_draw();
        }));
    }
    reset.connect_clicked(
        glib::clone!(@strong state, @strong canvas, @strong status => move |_| {
            let mut s = state.borrow_mut();
            s.playback = None;
            show_starting_count(&status, &s.seeds);
            canvas.queue_draw();
        }),
    );

    analyze.connect_clicked(glib::clone!(@strong state, @strong report, @strong size, @strong populate, @strong filters => move |button| {
        let s = state.borrow();
        let graph = s.graph.clone();
        let revision = s.revision;
        drop(s);
        button.set_sensitive(false);
        report.buffer().unwrap().set_text("Finding valid starting sets…");
        let worker = std::thread::spawn(move || Exact::compute(&graph));
        let (state, report, size, populate, button, filters) = (state.clone(), report.clone(), size.clone(), populate.clone(), button.clone(), filters.clone());
        let mut worker = Some(worker);
        glib::timeout_add_local(Duration::from_millis(30), move || {
            if !worker.as_ref().unwrap().is_finished() {
                return glib::ControlFlow::Continue;
            }
            let finished = worker.take().unwrap().join();
            if state.borrow().revision != revision {
                return glib::ControlFlow::Break;
            }
            button.set_sensitive(true);
            let Ok(exact) = finished else {
                report.buffer().unwrap().set_text("Exact analysis failed.");
                return glib::ControlFlow::Break;
            };
            let connected: Vec<_> = exact.connected.iter().map(Vec::len).collect();
            let disconnected: Vec<_> = exact.disconnected.iter().map(Vec::len).collect();
            let all: Vec<_> = connected.iter().zip(&disconnected).map(|(a, b)| a + b).collect();
            let mut output = String::new();
            for (label, counts) in [("Ordinary zero forcing", &all), ("Connected zero forcing", &connected), ("Zero forcing with disconnected starting sets", &disconnected)] {
                let minimum = counts.iter().position(|&n| n != 0)
                    .map_or_else(|| "none".into(), |k| format!("{k}  ({} sets)", counts[k]));
                output.push_str(&format!("{label}\nMinimum size  {minimum}\n{}\n\n", polynomial(counts)));
            }
            report.buffer().unwrap().set_text(&output);
            state.borrow_mut().exact = Some(exact);
            size.set_range(1.0, (all.len() - 1) as f64);
            size.set_value(all.iter().position(|&n| n != 0).unwrap_or(1) as f64);
            populate();
            filters.set_sensitive(true);
            glib::ControlFlow::Break
        });
    }));

    refresh();
    window.show_all();
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("io.graphworkbench.Desktop")
        .build();
    app.connect_activate(build);
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_and_run_to_end_share_the_same_sequence() {
        let graph = Graph {
            vertices: vec![(0.0, 0.0); 4],
            edges: vec![(0, 1), (1, 2), (2, 3)],
        };
        let seeds = [true, false, false, false];
        let mut run = Playback::new(&graph, &seeds);
        run.advance(false);
        assert_eq!(run.applied, 1);
        assert_eq!(run.blue, [true, true, false, false]);
        run.advance(true);
        assert_eq!(run.applied, 3);
        assert_eq!(run.blue, graph.forcing(seeds.to_vec()).0);
        run.advance(false);
        assert_eq!(run.applied, 3);
    }
}
