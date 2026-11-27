mod graph;

use graph::{polynomial, Exact, Graph, EXACT_LIMIT};
use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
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
    root.set_margin_top(10);
    root.set_margin_bottom(10);
    root.set_margin_start(10);
    root.set_margin_end(10);
    window.set_child(Some(&root));
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    root.append(&toolbar);
    let mode = gtk::DropDown::from_strings(&[
        "Add vertex",
        "Toggle edge",
        "Move vertex",
        "Delete vertex",
        "Pick starting vertices",
    ]);
    mode.set_selected(0);
    toolbar.append(&gtk::Label::new(Some("Tool")));
    toolbar.append(&mode);
    let templates = gtk::DropDown::from_strings(&["Path", "Cycle", "Star", "Cycle + paths"]);
    templates.set_selected(3);
    let load_template = gtk::Button::with_label("Load example");
    templates.set_tooltip_text(Some("Choose an example graph"));
    load_template.set_tooltip_text(Some(
        "Replace the current graph with this example. Undo restores your graph.",
    ));
    toolbar.append(&templates);
    toolbar.append(&load_template);
    let undo = gtk::Button::with_label("Undo");
    let open = gtk::Button::with_label("Open…");
    let save = gtk::Button::with_label("Save…");
    let clear = gtk::Button::with_label("Clear");
    for button in [&undo, &open, &save, &clear] {
        toolbar.append(button);
    }

    let tips = gtk::Label::new(Some("Click empty space to add a vertex."));
    tips.set_xalign(0.0);
    root.append(&tips);
    let split = gtk::Paned::new(gtk::Orientation::Horizontal);
    split.set_vexpand(true);
    root.append(&split);
    let canvas = gtk::DrawingArea::new();
    canvas.set_size_request(320, 280);
    split.set_start_child(Some(&canvas));
    split.set_resize_start_child(true);
    split.set_shrink_start_child(false);

    let side = gtk::Box::new(gtk::Orientation::Vertical, 8);
    side.set_margin_start(10);
    side.set_size_request(390, -1);
    split.set_end_child(Some(&side));
    split.set_resize_end_child(false);
    split.set_shrink_end_child(false);
    side.append(&section_title("Graph properties"));
    let summary = gtk::Label::new(None);
    summary.set_xalign(0.0);
    summary.set_selectable(true);
    summary.set_wrap(true);
    side.append(&summary);

    side.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let analysis_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let analyze = gtk::Button::with_label("Compute sets and polynomials");
    let zero_forcing = section_title("Zero forcing");
    zero_forcing.set_hexpand(true);
    analysis_header.append(&zero_forcing);
    analysis_header.append(&analyze);
    side.append(&analysis_header);
    let report = gtk::TextView::new();
    report.set_editable(false);
    report.set_cursor_visible(false);
    report.set_wrap_mode(gtk::WrapMode::WordChar);
    report.set_left_margin(10);
    report.set_right_margin(10);
    report.set_top_margin(8);
    let report_scroll = gtk::ScrolledWindow::new();
    report_scroll.set_child(Some(&report));
    report_scroll.set_vexpand(true);
    side.append(&report_scroll);

    side.append(&section_title("Browse starting sets"));
    let filters = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    let category =
        gtk::DropDown::from_strings(&["All valid sets", "Connected sets", "Disconnected sets"]);
    category.set_selected(0);
    category.set_tooltip_text(Some(
        "Filter by whether the starting vertices are connected to each other within the set",
    ));
    let size = gtk::SpinButton::with_range(0.0, EXACT_LIMIT as f64, 1.0);
    size.set_tooltip_text(Some("Number of initially colored vertices"));
    let offset = gtk::SpinButton::with_range(1.0, 1.0, 1.0);
    offset.set_tooltip_text(Some("Page number"));
    category.set_hexpand(true);
    filters.append(&category);
    filters.append(&gtk::Label::new(Some("Vertices")));
    filters.append(&size);
    filters.append(&gtk::Label::new(Some("Page")));
    filters.append(&offset);
    side.append(&filters);
    let sets = gtk::DropDown::from_strings(&[]);
    let visible_masks = Rc::new(RefCell::new(Vec::<u32>::new()));
    sets.set_sensitive(false);
    let starting_set = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    sets.set_hexpand(true);
    starting_set.append(&sets);
    let pick = gtk::Button::with_label("Pick on canvas");
    starting_set.append(&pick);
    side.append(&starting_set);
    pick.connect_clicked(glib::clone!(
        #[strong]
        mode,
        move |_| mode.set_selected(4)
    ));
    sets.set_tooltip_text(Some("Choose which numbered vertices start colored"));
    side.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    side.append(&section_title("Forcing playback"));
    let playback_controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let step = gtk::Button::with_label("Step");
    let simulate = gtk::Button::with_label("Run to end");
    let reset = gtk::Button::with_label("Reset");
    step.set_tooltip_text(Some("Color one more vertex using the forcing rule"));
    reset.set_tooltip_text(Some("Return to the initial coloring"));
    for button in [&step, &simulate, &reset] {
        playback_controls.append(button);
    }
    side.append(&playback_controls);
    let legend = gtk::Label::new(Some(
        "Green: tree stem  ·  Amber: starting vertex  ·  Blue: forced vertex",
    ));
    legend.set_wrap(true);
    legend.set_xalign(0.0);
    side.append(&legend);
    let file_status = gtk::Label::new(None);
    file_status.set_xalign(0.0);
    file_status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    root.append(&file_status);
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_selectable(true);
    status.set_wrap(true);
    side.append(&status);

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
            report.buffer().set_text(&format!("Exact enumeration supports 1–{EXACT_LIMIT} vertices. Results include each polynomial and the smallest valid starting-set size."));
            canvas.queue_draw();
            drop(s);
            sets.set_selected(0);
            sets.set_model(Some(&gtk::StringList::new(&[
                "Compute results to browse sets",
            ])));
            sets.set_sensitive(false);
            filters.set_sensitive(false);
        }
    });

    canvas.set_draw_func(glib::clone!(
        #[strong]
        state,
        move |_, cr, _, _| {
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
            cr.select_font_face(
                "Sans",
                gtk::cairo::FontSlant::Normal,
                gtk::cairo::FontWeight::Bold,
            );
            cr.set_font_size(12.0);
            for (v, &(x, y)) in s.graph.vertices.iter().enumerate() {
                let color = if s.seeds[v] {
                    (1.0, 0.73, 0.31)
                } else if s.playback.as_ref().is_some_and(|run| run.blue[v]) {
                    (0.39, 0.69, 1.0)
                } else if s.stem[v] {
                    (0.30, 0.82, 0.62)
                } else {
                    (0.76, 0.84, 0.95)
                };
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
                    cr.move_to(
                        x - bounds.width() / 2.0 - bounds.x_bearing(),
                        y - bounds.height() / 2.0 - bounds.y_bearing(),
                    );
                    let _ = cr.show_text(&label);
                }
            }
        }
    ));
    mode.connect_selected_notify(glib::clone!(
        #[strong]
        state,
        #[strong]
        canvas,
        #[strong]
        tips,
        move |mode| {
            let mut s = state.borrow_mut();
            s.edge_start = None;
            s.drag = None;
            tips.set_text(match mode.selected() {
                1 => "Click two vertices to add or remove their edge.",
                2 => "Drag a vertex to reposition it.",
                3 => "Click a vertex to remove it and its incident edges.",
                4 => "Click a vertex to add or remove it from the starting set.",
                _ => "Click empty space to add a vertex.",
            });
            canvas.queue_draw();
        }
    ));
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_PRIMARY);
    click.connect_pressed(glib::clone!(
        #[strong]
        state,
        #[strong]
        history,
        #[strong]
        mode,
        #[strong]
        refresh,
        #[strong]
        status,
        #[weak]
        canvas,
        move |_, _, x, y| {
            let mut s = state.borrow_mut();
            let hit = s
                .graph
                .vertices
                .iter()
                .rposition(|&(vx, vy)| (vx - x).hypot(vy - y) <= 16.0);
            let previous = s.graph.clone();
            let changed = match (mode.selected(), hit) {
                (0, None) => {
                    s.graph.vertices.push((x, y));
                    s.seeds.push(false);
                    true
                }
                (1, Some(v)) => match s.edge_start.take() {
                    Some(a) if a != v => {
                        s.graph.toggle_edge(a, v);
                        true
                    }
                    Some(_) => false,
                    None => {
                        s.edge_start = Some(v);
                        false
                    }
                },
                (1, None) => {
                    s.edge_start = None;
                    false
                }
                (3, Some(v)) => {
                    s.graph.remove_vertex(v);
                    s.seeds.remove(v);
                    true
                }
                (4, Some(v)) => {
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
        }
    ));
    canvas.add_controller(click);

    let drag = gtk::GestureDrag::new();
    drag.set_button(gtk::gdk::BUTTON_PRIMARY);
    drag.connect_drag_begin(glib::clone!(
        #[strong]
        state,
        #[strong]
        history,
        #[strong]
        mode,
        move |gesture, x, y| {
            let mut s = state.borrow_mut();
            if mode.selected() == 2 {
                s.drag = s
                    .graph
                    .vertices
                    .iter()
                    .rposition(|&(vx, vy)| (vx - x).hypot(vy - y) <= 16.0);
                if s.drag.is_some() {
                    history.borrow_mut().push(s.graph.clone());
                    drop(s);
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    return;
                }
            }
            drop(s);
            gesture.set_state(gtk::EventSequenceState::Denied);
        }
    ));
    drag.connect_drag_update(glib::clone!(
        #[strong]
        state,
        #[weak]
        canvas,
        move |gesture, dx, dy| {
            let mut s = state.borrow_mut();
            if let (Some(v), Some((x, y))) = (s.drag, gesture.start_point()) {
                s.graph.vertices[v] = (
                    (x + dx).clamp(16.0, f64::from((canvas.width() - 16).max(16))),
                    (y + dy).clamp(16.0, f64::from((canvas.height() - 16).max(16))),
                );
                canvas.queue_draw();
            }
        }
    ));
    drag.connect_drag_end(glib::clone!(
        #[strong]
        state,
        move |_, _, _| {
            state.borrow_mut().drag = None;
        }
    ));
    canvas.add_controller(drag);

    let replace = Rc::new(glib::clone!(
        #[strong]
        state,
        #[strong]
        history,
        #[strong]
        refresh,
        move |graph| {
            let mut s = state.borrow_mut();
            history.borrow_mut().push(s.graph.clone());
            s.replace(graph);
            drop(s);
            refresh();
        }
    ));
    undo.connect_clicked(glib::clone!(
        #[strong]
        state,
        #[strong]
        history,
        #[strong]
        refresh,
        move |_| {
            if let Some(graph) = history.borrow_mut().pop() {
                state.borrow_mut().replace(graph);
                refresh();
            }
        }
    ));
    clear.connect_clicked(glib::clone!(
        #[strong]
        replace,
        move |_| replace(Graph::default())
    ));
    load_template.connect_clicked(glib::clone!(
        #[strong]
        templates,
        #[strong]
        canvas,
        #[strong]
        replace,
        move |_| {
            if let Some(kind) = templates
                .selected_item()
                .and_downcast::<gtk::StringObject>()
            {
                replace(template(
                    kind.string().as_str(),
                    f64::from(canvas.width()),
                    f64::from(canvas.height()),
                ));
            }
        }
    ));

    for (button, saving) in [(open, false), (save, true)] {
        button.connect_clicked(glib::clone!(
            #[weak]
            window,
            #[strong]
            state,
            #[strong]
            replace,
            #[strong]
            file_status,
            move |_| {
                let verb = if saving { "Save" } else { "Open" };
                let dialog = gtk::FileDialog::builder().title(verb).modal(true).build();
                let complete = glib::clone!(
                    #[strong]
                    state,
                    #[strong]
                    replace,
                    #[strong]
                    file_status,
                    move |selection: Result<gio::File, glib::Error>| {
                        let result = selection.map_err(|err| err.to_string()).and_then(|file| {
                            let path = file.path().ok_or("Choose a local graph file.")?;
                            if saving {
                                let bytes = serde_json::to_vec_pretty(&state.borrow().graph)
                                    .map_err(|err| err.to_string())?;
                                std::fs::write(&path, bytes).map_err(|err| err.to_string())?;
                            } else {
                                let bytes = std::fs::read(&path).map_err(|err| err.to_string())?;
                                let mut graph: Graph = serde_json::from_slice(&bytes)
                                    .map_err(|err| err.to_string())?;
                                graph.validate()?;
                                replace(graph);
                            }
                            Ok(path)
                        });
                        file_status.set_text(&match result {
                            Ok(path) => format!("{verb} complete · {}", path.display()),
                            Err(error) => format!("{verb} failed · {error}"),
                        });
                    }
                );
                let complete = move |selection: Result<gio::File, glib::Error>| {
                    if !selection.as_ref().is_err_and(|err| {
                        err.matches(gtk::DialogError::Dismissed)
                            || err.matches(gtk::DialogError::Cancelled)
                    }) {
                        complete(selection);
                    }
                };
                if saving {
                    dialog.set_initial_name(Some("graph.json"));
                    dialog.save(Some(&window), gio::Cancellable::NONE, complete);
                } else {
                    dialog.open(Some(&window), gio::Cancellable::NONE, complete);
                }
            }
        ));
    }

    let populate = Rc::new(glib::clone!(
        #[strong]
        state,
        #[strong]
        sets,
        #[strong]
        category,
        #[strong]
        size,
        #[strong]
        offset,
        #[strong]
        visible_masks,
        move || {
            let s = state.borrow();
            let Some(exact) = &s.exact else { return };
            let k = size.value_as_int() as usize;
            let mut masks = Vec::new();
            if k < exact.connected.len() {
                if category.selected() != 2 {
                    masks.extend_from_slice(&exact.connected[k]);
                }
                if category.selected() != 1 {
                    masks.extend_from_slice(&exact.disconnected[k]);
                }
            }
            drop(s);
            let pages = masks.len().div_ceil(100).max(1);
            offset.set_range(1.0, pages as f64);
            let page = offset.value_as_int() as usize - 1;
            let prompt = if masks.is_empty() {
                "No sets of this size".to_owned()
            } else {
                format!("Choose a set · {} matches", masks.len())
            };
            let model = gtk::StringList::new(&[&prompt]);
            let page_masks: Vec<_> = masks.into_iter().skip(page * 100).take(100).collect();
            for &mask in &page_masks {
                model.append(&names((0..EXACT_LIMIT).filter(|&v| mask & (1 << v) != 0)));
            }
            sets.set_selected(0);
            sets.set_sensitive(!page_masks.is_empty());
            *visible_masks.borrow_mut() = page_masks;
            sets.set_model(Some(&model));
        }
    ));
    category.connect_selected_notify(glib::clone!(
        #[strong]
        populate,
        move |_| populate()
    ));
    size.connect_value_changed(glib::clone!(
        #[strong]
        populate,
        move |_| populate()
    ));
    offset.connect_value_changed(glib::clone!(
        #[strong]
        populate,
        move |_| populate()
    ));
    sets.connect_selected_notify(glib::clone!(
        #[strong]
        state,
        #[strong]
        canvas,
        #[strong]
        status,
        #[strong]
        visible_masks,
        move |sets| {
            if let Some(mask) = sets
                .selected()
                .checked_sub(1)
                .and_then(|index| visible_masks.borrow().get(index as usize).copied())
            {
                let mut s = state.borrow_mut();
                for (v, seed) in s.seeds.iter_mut().enumerate() {
                    *seed = mask & (1 << v) != 0;
                }
                s.playback = None;
                show_starting_count(&status, &s.seeds);
                canvas.queue_draw();
            }
        }
    ));

    for (button, to_end) in [(step, false), (simulate, true)] {
        button.connect_clicked(glib::clone!(
            #[strong]
            state,
            #[strong]
            canvas,
            #[strong]
            status,
            move |_| {
                let mut s = state.borrow_mut();
                if s.playback.is_none() {
                    s.playback = Some(Playback::new(&s.graph, &s.seeds));
                }
                let run = s.playback.as_mut().unwrap();
                run.advance(to_end);
                let count = run.blue.iter().filter(|&&v| v).count();
                let mut message = format!(
                    "Force {}/{} · Colored {count}/{}",
                    run.applied,
                    run.forces.len(),
                    run.blue.len()
                );
                if let Some(&(from, to)) = run.forces[..run.applied].last() {
                    message.push_str(&format!(" · Last force {} → {}", from + 1, to + 1));
                }
                if run.applied == run.forces.len() {
                    message.push_str(if count == run.blue.len() && count > 0 {
                        " · Complete"
                    } else {
                        " · No further forces"
                    });
                }
                status.set_text(&message);
                let sequence = run.forces[..run.applied]
                    .iter()
                    .map(|&(a, b)| format!("{} → {}", a + 1, b + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                status.set_tooltip_text(Some(&format!("{message}\n{sequence}")));
                canvas.queue_draw();
            }
        ));
    }
    reset.connect_clicked(glib::clone!(
        #[strong]
        state,
        #[strong]
        canvas,
        #[strong]
        status,
        move |_| {
            let mut s = state.borrow_mut();
            s.playback = None;
            show_starting_count(&status, &s.seeds);
            canvas.queue_draw();
        }
    ));

    analyze.connect_clicked(glib::clone!(
        #[strong]
        state,
        #[strong]
        report,
        #[strong]
        size,
        #[strong]
        populate,
        #[strong]
        filters,
        move |button| {
            let s = state.borrow();
            let graph = s.graph.clone();
            let revision = s.revision;
            drop(s);
            button.set_sensitive(false);
            report.buffer().set_text("Finding valid starting sets…");
            let worker = std::thread::spawn(move || Exact::compute(&graph));
            let (state, report, size, populate, button, filters) = (
                state.clone(),
                report.clone(),
                size.clone(),
                populate.clone(),
                button.clone(),
                filters.clone(),
            );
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
                    report.buffer().set_text("Exact analysis failed.");
                    return glib::ControlFlow::Break;
                };
                let connected: Vec<_> = exact.connected.iter().map(Vec::len).collect();
                let disconnected: Vec<_> = exact.disconnected.iter().map(Vec::len).collect();
                let all: Vec<_> = connected
                    .iter()
                    .zip(&disconnected)
                    .map(|(a, b)| a + b)
                    .collect();
                let mut output = String::new();
                for (label, counts) in [
                    ("Ordinary zero forcing", &all),
                    ("Connected zero forcing", &connected),
                    (
                        "Zero forcing with disconnected starting sets",
                        &disconnected,
                    ),
                ] {
                    let minimum = counts
                        .iter()
                        .position(|&n| n != 0)
                        .map_or_else(|| "none".into(), |k| format!("{k}  ({} sets)", counts[k]));
                    output.push_str(&format!(
                        "{label}\nMinimum size  {minimum}\n{}\n\n",
                        polynomial(counts)
                    ));
                }
                report.buffer().set_text(&output);
                state.borrow_mut().exact = Some(exact);
                size.set_range(1.0, (all.len() - 1) as f64);
                size.set_value(all.iter().position(|&n| n != 0).unwrap_or(1) as f64);
                populate();
                filters.set_sensitive(true);
                glib::ControlFlow::Break
            });
        }
    ));

    refresh();
    window.present();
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
