//! Measure decoded XML nodes, then emit widgets in paint order.
use crate::screen::vector::Vector;
use crate::{
    resources::{Node, Resources, Value},
    screen::{text_advance, H, W},
};
use std::{ops::Range, sync::Arc};
#[derive(Debug, Clone)]
pub struct Widget {
    pub kind: String,
    pub id: u32,
    pub rect: [usize; 4],
    pub text: String,
    pub size: f32,
    pub color: u32,
    pub background: Option<u32>,
    pub src: Option<String>,
    pub vector: Option<Arc<Vector>>,
    pub click: Option<String>,
}
impl Widget {
    pub fn clickable(&self) -> bool {
        self.click.is_some()
            || matches!(
                self.kind.as_str(),
                "Button" | "EditText" | "FloatingActionButton"
            )
    }
}
/// One view of the layout, with siblings in paint order. Painting and hit tests
/// keep using the flat widget list, so unpainted containers exist only here.
#[derive(Clone)]
pub struct Branch {
    pub parent: Option<usize>,
    pub enabled: bool,
    pub view: Shape,
}
#[derive(Clone)]
pub enum Shape {
    /// Index in the widget list.
    Painted(usize),
    Container(Widget),
}
#[derive(Default)]
pub struct Screen {
    pub widgets: Vec<Widget>,
    pub tree: Vec<Branch>,
    /// Outer ones first.
    pub scrolls: Vec<Scroll>,
}
/// A view that scrolls along one axis. Its content is laid out in full, and
/// rectangles inside it stay as if the offset were zero.
#[derive(Clone)]
pub struct Scroll {
    pub branch: usize,
    /// What moves with it, in the tree and in the widget list.
    pub branches: Range<usize>,
    pub widgets: Range<usize>,
    pub axis: usize,
    pub view: [usize; 4],
    pub at: usize,
    pub max: usize,
}
/// How layout coordinates map to the screen below some scrolling views.
#[derive(Clone, Copy, PartialEq)]
pub struct Port {
    pub shift: [usize; 2],
    /// Visible [left, top, right, bottom], in layout coordinates.
    pub clip: [usize; 4],
}
impl Port {
    pub fn new<'a>(scrolls: impl Iterator<Item = &'a Scroll>) -> Self {
        let mut shift = [0; 2];
        // Clip stays in layout coordinates. A scroll moves the visible window
        // down by its offset, after the viewport itself has been clipped.
        let mut clip = [0, 0, W, H];
        for s in scrolls {
            for i in 0..2 {
                clip[i] = clip[i].max(s.view[i]);
                clip[i + 2] = clip[i + 2].min(s.view[i] + s.view[i + 2]);
            }
            shift[s.axis] += s.at;
            clip[s.axis] += s.at;
            clip[s.axis + 2] += s.at;
        }
        Self { shift, clip }
    }
    /// The visible part of a rectangle, still in layout coordinates.
    pub fn cut(&self, [x, y, w, h]: [usize; 4]) -> Option<[usize; 4]> {
        let [left, top, right, bottom] = self.clip;
        let (l, t) = (x.max(left), y.max(top));
        let (r, b) = ((x + w).min(right), (y + h).min(bottom));
        (l < r && t < b).then(|| [l, t, r - l, b - t])
    }
    /// The visible part of a rectangle on screen.
    pub fn show(&self, rect: [usize; 4]) -> Option<[usize; 4]> {
        let [x, y, w, h] = self.cut(rect)?;
        Some([x - self.shift[0], y - self.shift[1], w, h])
    }
}
pub const PAGER_TAG: &str = "androidx.viewpager.widget.ViewPager";

pub fn container_field(tree: &[Branch], widgets: &[Widget], id: u32, kind: &str) -> bool {
    let mut found = false;
    for branch in tree {
        let Some(view) = branch.widget(widgets) else {
            return false;
        };
        if view.id == id {
            if found || id == 0 || view.kind != kind {
                return false;
            }
            found = true;
        }
    }
    found
}
impl Branch {
    fn widget<'a>(&'a self, widgets: &'a [Widget]) -> Option<&'a Widget> {
        match &self.view {
            Shape::Container(w) => Some(w),
            Shape::Painted(i) => widgets.get(*i),
        }
    }
}

// An XML shell (even with a background or controls) is not an adapter page.
// Without a verified adapter identity, reject every pager.
pub fn pages_ready(tree: &[Branch], widgets: &[Widget]) -> bool {
    tree.iter().all(|branch| {
        branch
            .widget(widgets)
            .is_some_and(|w| w.kind != "ViewPager")
    })
}
impl Screen {
    /// The caller must have attached the adapter result to the original empty
    /// AndroidX pager. Only PAGER_TAG is normalized to ViewPager by measure.
    pub fn pages_ready_for(&self, pager_id: u32) -> bool {
        if !container_field(&self.tree, &self.widgets, pager_id, "ViewPager") {
            return false;
        }
        let mut pager = None;
        let mut page = None;
        let mut content = false;
        // Branches are emitted parent first. Keep the visible intersection and
        // page membership per branch, never crediting sibling controls.
        let mut bounds: Vec<(Option<[usize; 4]>, bool)> = Vec::new();
        for (i, branch) in self.tree.iter().enumerate() {
            let Some(widget) = branch.widget(&self.widgets) else {
                return false;
            };
            let (clip, mut inside) = match branch.parent {
                Some(p) if p < i => bounds[p],
                None if i == 0 => (Some([0, 0, W, H]), false),
                _ => return false,
            };
            if widget.kind == "ViewPager" {
                if widget.id != pager_id || pager.replace(i).is_some() {
                    return false;
                }
            } else if pager.is_some() && branch.parent == pager {
                if page.replace(i).is_some() {
                    return false;
                }
                inside = true;
            }
            let port = Port::new(self.scrolls.iter().filter(|s| s.branches.contains(&i)));
            let visible = clip.and_then(|[x, y, w, h]| {
                Port {
                    shift: [0, 0],
                    clip: [x, y, x + w, y + h],
                }
                .cut(port.show(widget.rect)?)
            });
            if inside
                && visible.is_some()
                && matches!(branch.view, Shape::Painted(_))
                && (widget.src.is_some()
                    || widget.vector.is_some()
                    || !widget.text.trim().is_empty() && widget.color >> 24 != 0)
            {
                content = true;
            }
            bounds.push((visible, inside));
        }
        content
    }

    fn add(&mut self, parent: Option<usize>, enabled: bool, view: Shape) -> Option<usize> {
        self.tree.push(Branch {
            parent,
            enabled,
            view,
        });
        Some(self.tree.len() - 1)
    }
    pub fn paint(&mut self, parent: Option<usize>, enabled: bool, widget: Widget) -> Option<usize> {
        self.widgets.push(widget);
        let view = Shape::Painted(self.widgets.len() - 1);
        self.add(parent, enabled, view)
    }
    pub fn contain(
        &mut self,
        parent: Option<usize>,
        enabled: bool,
        widget: Widget,
    ) -> Option<usize> {
        self.add(parent, enabled, Shape::Container(widget))
    }
}
struct Style<'a> {
    node: &'a Node,
    vector: &'a dyn Fn(&str) -> Option<Arc<Vector>>,
    resolve: &'a dyn Fn(u32) -> Option<Value>,
    density: f32,
    scaled: f32,
}
impl Style<'_> {
    fn get(&self, key: &str) -> Option<Value> {
        let mut value = self.node.attrs.get(key)?.clone();
        for _ in 0..16 {
            match value {
                Value::Ref(id) => value = (self.resolve)(id)?,
                _ => return Some(value),
            }
        }
        None
    }
    fn text(&self, key: &str) -> Option<String> {
        match self.get(key)? {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }
    fn color(&self, key: &str) -> Option<u32> {
        match self.get(key)? {
            Value::Color(c) => Some(c),
            Value::Int(i) => Some(i as u32),
            _ => None,
        }
    }
    fn number(&self, key: &str) -> Option<f32> {
        let n = match self.get(key)? {
            Value::Dim(n, 0) | Value::Float(n) => n,
            Value::Dim(n, 1) => n * self.density,
            Value::Dim(n, 2) => n * self.scaled,
            Value::Text(s) => match s.as_str() {
                "match_parent" | "fill_parent" => -1.,
                "wrap_content" => -2.,
                _ => s.parse::<f32>().ok()?,
            },
            Value::Int(n) => n as f32,
            _ => return None,
        };
        n.is_finite().then_some(n)
    }
    fn widget(&self) -> Widget {
        let image = self.node.name.rsplit('.').next() == Some("ImageView");
        let mut src = None;
        let mut vector = None;
        for key in ["src", "srcCompat", "background"] {
            if key == "background" && !image {
                break;
            }
            let Some(path) = self.text(key) else { continue };
            if path.ends_with(".png") {
                src = Some(path);
                break;
            }
            if image && key != "background" && path.ends_with(".xml") {
                vector = (self.vector)(&path);
                if vector.is_some() {
                    break;
                }
            }
        }
        Widget {
            kind: self.node.name.rsplit('.').next().unwrap_or_default().into(),
            id: match self.node.attrs.get("id") {
                Some(Value::Ref(id)) => *id,
                Some(Value::Int(id)) => *id as u32,
                _ => 0,
            },
            rect: [0; 4],
            text: self.text("text").unwrap_or_default(),
            size: self.number("textSize").unwrap_or(14. * self.scaled),
            color: self.color("textColor").unwrap_or(0xff212121),
            background: match self.node.attrs.get("background") {
                Some(Value::Ref(0)) => Some(0),
                _ => self.color("background"),
            },
            src,
            vector,
            click: self.text("onClick"),
        }
    }
}
pub fn inflate(
    root: &Node,
    res: &Resources,
    w: usize,
    h: usize,
    density: f32,
    font_scale: f32,
    vector: &dyn Fn(&str) -> Option<Arc<Vector>>,
) -> Option<Screen> {
    let resolve = |id| {
        res.string(id)
            .map(|s| Value::Text(s.into()))
            .or_else(|| res.value(id))
    };
    Style {
        node: root,
        vector,
        resolve: &resolve,
        density,
        scaled: density * font_scale,
    }
    .layout(w, h)
}
type Pair = [f32; 2];
#[derive(Clone, Copy, Default)]
struct Insets {
    before: Pair,
    after: Pair,
}
impl Insets {
    fn total(self, i: usize) -> f32 {
        self.before[i] + self.after[i]
    }
}
struct View {
    widget: Widget,
    children: Vec<View>,
    pad: Insets,
    margin: Insets,
    size: Pair,
    fill: [bool; 2],
    align: i32,
    axis: Option<usize>,
    weight: f32,
    gravity: i32,
    enabled: bool,
    scroll: Option<usize>,
    stretch: bool,
    hidden: bool,
    gone: bool,
    above: Option<u32>,
    wrap_height: bool,
}
impl Style<'_> {
    fn edges(&self, prefix: &str) -> Insets {
        let side = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| self.number(&format!("{prefix}{key}")))
                .unwrap_or_default()
                .max(0.)
        };
        Insets {
            before: [
                side(&["Start", "Left", "Horizontal", ""]),
                side(&["Top", "Vertical", ""]),
            ],
            after: [
                side(&["End", "Right", "Horizontal", ""]),
                side(&["Bottom", "Vertical", ""]),
            ],
        }
    }
    fn enabled(&self) -> bool {
        !matches!(self.get("enabled"), Some(Value::Int(0)))
    }
    fn gravity(&self, key: &str) -> i32 {
        match self.get(key) {
            Some(Value::Int(bits)) => bits,
            Some(Value::Text(s)) => s.split('|').fold(0, |bits, key| {
                bits | match key.trim() {
                    "center" => 0x11,
                    "center_horizontal" => 1,
                    "center_vertical" => 16,
                    "left" | "start" => 3,
                    "right" | "end" => 5,
                    "top" => 48,
                    "bottom" => 80,
                    _ => 0,
                }
            }),
            _ => 0,
        }
    }
    fn measure(&self, root: bool) -> Option<View> {
        let mut widget = self.widget();
        widget.kind = match widget.kind.as_str() {
            "ViewPager" if self.node.name == PAGER_TAG => widget.kind,
            "RadioGroup" => "LinearLayout".into(),
            "RadioButton" | "CheckBox" | "Switch" | "ToggleButton" | "ImageButton"
            | "CheckedTextView" => "Button".into(),
            "Toolbar" | "androidx.appcompat.widget.Toolbar" => "View".into(),
            "merge" | "ViewSwitcher" | "ViewFlipper" | "ViewAnimator" => "FrameLayout".into(),
            "Space" | "ProgressBar" | "SeekBar" | "WebView" | "MarkdownView" => "View".into(),
            other
                if !matches!(
                    other,
                    "View"
                        | "RelativeLayout"
                        | "LinearLayout"
                        | "FrameLayout"
                        | "TextView"
                        | "Button"
                        | "EditText"
                        | "ImageView"
                        | "ScrollView"
                        | "NestedScrollView"
                        | "HorizontalScrollView"
                        | "ListView"
                ) =>
            {
                if self.node.children.is_empty() {
                    "View".into()
                } else {
                    "FrameLayout".into()
                }
            }
            _ => widget.kind,
        };
        if !matches!(
            widget.kind.as_str(),
            "View"
                | "RelativeLayout"
                | "LinearLayout"
                | "FrameLayout"
                | "TextView"
                | "Button"
                | "EditText"
                | "ImageView"
                | "ScrollView"
                | "NestedScrollView"
                | "HorizontalScrollView"
                | "ViewPager"
                | "ListView"
        ) {
            return None;
        }
        let scroll = match widget.kind.as_str() {
            "ScrollView" | "NestedScrollView" | "ListView" => Some(1),
            "HorizontalScrollView" => Some(0),
            _ => None,
        };
        let axis = (widget.kind == "LinearLayout").then(|| {
            usize::from(
                self.node.name.ends_with("RadioGroup")
                    || matches!(self.get("orientation"), Some(Value::Int(1)))
                    || self.text("orientation").as_deref() == Some("vertical"),
            )
        });
        let pad = self.edges("padding");
        let margin = self.edges("layout_margin");
        let mut children = Vec::new();
        for node in &self.node.children {
            let style = Style { node, ..*self };
            let mut child = style.measure(false)?;
            // Keep the branch for ID lookups and later reinflation, but unlike
            // INVISIBLE, GONE contributes nothing to its parent's measurement.
            if matches!(style.get("visibility"), Some(Value::Int(2 | 8)))
                || style.text("visibility").as_deref() == Some("gone")
            {
                child.gone = true;
                child.size = [0.; 2];
                child.fill = [false; 2];
                child.margin = Insets::default();
                child.weight = 0.;
                child.wrap_height = false;
            } else if widget.kind == "ViewPager" {
                child.fill = [true; 2];
            } else if widget.kind == "RelativeLayout" {
                let flag = |key| matches!(style.get(key),Some(Value::Int(n)) if n != 0);
                let center = flag("layout_centerInParent");
                if flag("layout_alignParentEnd") || flag("layout_alignParentRight") {
                    child.align |= 5;
                } else if center || flag("layout_centerHorizontal") {
                    child.align |= 1;
                }
                if flag("layout_alignParentBottom") {
                    child.align |= 80;
                } else if center || flag("layout_centerVertical") {
                    child.align |= 16;
                }
                if let Some(Value::Ref(id)) = node.attrs.get("layout_above") {
                    child.above = Some(*id);
                }
            }
            children.push(child);
        }
        let axis = if widget.kind == "ListView" {
            children = self.rows()?;
            Some(1)
        } else {
            axis
        };
        let lines = widget.text.lines();
        let size = widget.size.clamp(1., 128.);
        let width = lines
            .clone()
            .map(|line| line.chars().map(|c| text_advance(c, size)).sum())
            .fold(0., f32::max);
        let height = lines.count().max(1) as f32 * widget.size * 1.3;
        let natural = match widget.kind.as_str() {
            "TextView" => [width, height],
            "Button" => [
                (width + 24. * self.density).max(64. * self.density),
                height.max(48. * self.density),
            ],
            "EditText" => [
                width.max(96. * self.density),
                height.max(48. * self.density),
            ],
            "ImageView" => widget
                .vector
                .as_ref()
                .map_or([48. * self.density; 2], |v| v.size),
            _ => [0.; 2],
        };
        let mut size = [0.; 2];
        let mut fill = [false; 2];
        for (i, key) in ["layout_width", "layout_height"].iter().enumerate() {
            let requested = self.number(key).unwrap_or(if root { -1. } else { -2. });
            fill[i] = requested == -1.;
            size[i] = if requested >= 0. {
                requested
            } else {
                let lengths = children.iter().map(|c| c.size[i] + c.margin.total(i));
                let content = if axis == Some(i) {
                    lengths.sum()
                } else {
                    lengths.fold(0., f32::max)
                };
                content.max(natural[i]).ceil() + pad.total(i)
            };
        }
        Some(View {
            widget,
            children,
            pad,
            margin,
            size,
            fill,
            axis,
            weight: self.number("layout_weight").unwrap_or_default().max(0.),
            gravity: self.gravity("gravity"),
            align: self.gravity("layout_gravity"),
            enabled: self.enabled(),
            scroll,
            gone: false,
            above: None,
            wrap_height: self
                .number("layout_height")
                .unwrap_or(if root { -1. } else { -2. })
                == -2.,
            hidden: matches!(self.get("visibility"), Some(Value::Int(1 | 2 | 4 | 8)))
                || matches!(
                    self.text("visibility").as_deref(),
                    Some("invisible" | "gone")
                )
                || self.number("alpha") == Some(0.),
            stretch: matches!(self.get("fillViewport"), Some(Value::Int(n)) if n != 0),
        })
    }
    /// A list filled from android:entries, which Android shows with
    /// simple_list_item_1. Lists filled by code need an adapter.
    fn rows(&self) -> Option<Vec<View>> {
        if !self.node.children.is_empty() {
            return None;
        }
        if !self.node.attrs.contains_key("entries") {
            return Some(vec![]);
        }
        let Value::List(items) = self.get("entries")? else {
            return None;
        };
        let none = Insets {
            before: [0.; 2],
            after: [0.; 2],
        };
        let row = |item: &Value| {
            let text = match item {
                Value::Ref(id) => (self.resolve)(*id)?,
                item => item.clone(),
            };
            let Value::Text(text) = text else {
                return None;
            };
            Some(View {
                widget: Widget {
                    kind: "TextView".into(),
                    id: 0x01020014,
                    rect: [0; 4],
                    text,
                    size: 16. * self.scaled,
                    color: 0xff212121,
                    background: None,
                    src: None,
                    vector: None,
                    click: None,
                },
                children: vec![],
                pad: none,
                margin: none,
                size: [0., 48. * self.density],
                fill: [true, false],
                align: 0,
                axis: None,
                weight: 0.,
                gravity: 0,
                enabled: true,
                scroll: None,
                stretch: false,
                hidden: false,
                wrap_height: false,
                gone: false,
                above: None,
            })
        };
        items.iter().map(row).collect()
    }
    // Flat, parent-aligned children with backward sibling anchors only.
    fn constraints(&self, w: usize, h: usize) -> Option<Screen> {
        let mut out = Screen::default();
        let root = Widget {
            rect: [0, 0, w, h],
            ..self.widget()
        };
        let root = out.contain(None, self.enabled(), root);
        for node in &self.node.children {
            let st = Style { node, ..*self };
            let measured = st.measure(false)?;
            let mut v = measured.widget;
            if !node.children.is_empty()
                || !matches!(
                    v.kind.as_str(),
                    "TextView" | "Button" | "EditText" | "ImageView"
                )
            {
                return None;
            }
            let parent =
                |key: &str| matches!(node.attrs.get(key), Some(Value::Int(0) | Value::Ref(0)));
            let sibling = |key: &str| {
                let Value::Ref(id) = node.attrs.get(key)? else {
                    return None;
                };
                out.widgets
                    .iter()
                    .find(|other| other.id == *id && *id != 0)
                    .map(|other| other.rect)
            };
            let m = measured.margin;
            let left = m.before[0] as usize;
            let top = m.before[1] as usize;
            let right = w.checked_sub(m.after[0] as usize)?;
            let bottom = h.checked_sub(m.after[1] as usize)?;
            let mut width = measured.size[0].ceil() as usize;
            let height =
                (measured.size[1].ceil() as usize).max(if v.kind == "EditText" { 44 } else { 1 });
            let start = parent("layout_constraintStart_toStartOf")
                || parent("layout_constraintLeft_toLeftOf");
            let end = parent("layout_constraintEnd_toEndOf")
                || parent("layout_constraintRight_toRightOf");
            let x = if let Some([x, _, sw, _]) = sibling("layout_constraintStart_toEndOf") {
                if !end || st.number("layout_width")? != 0. {
                    return None;
                }
                let x = x + sw + left;
                width = right.checked_sub(x)?;
                x
            } else if let Some([x, ..]) = sibling("layout_constraintEnd_toStartOf") {
                if !start || st.number("layout_width")? != 0. {
                    return None;
                }
                width = x.checked_sub(left + m.after[0] as usize)?;
                left
            } else {
                match (start, end) {
                    (true, true) => left + right.checked_sub(left + width)? / 2,
                    (true, false) => left,
                    (false, true) => right.checked_sub(width)?,
                    _ => return None,
                }
            };
            let y = if let Some([_, y, ..]) = sibling("layout_constraintTop_toTopOf") {
                y + top
            } else if let Some([_, y, _, height]) = sibling("layout_constraintTop_toBottomOf") {
                y + height + top
            } else {
                match (
                    parent("layout_constraintTop_toTopOf"),
                    parent("layout_constraintBottom_toBottomOf"),
                ) {
                    (true, true) => top + bottom.checked_sub(top + height)? / 2,
                    (true, false) => top,
                    (false, true) => bottom.checked_sub(height)?,
                    _ => return None,
                }
            };
            if x + width > w || y + height > h {
                return None;
            }
            if v.kind == "TextView" && width == 0 {
                width = w - x;
            }
            v.rect = [x, y, width, height];
            out.paint(root, measured.enabled, v);
        }
        Some(out)
    }
    fn layout(&self, w: usize, h: usize) -> Option<Screen> {
        if self.node.name.rsplit('.').next() == Some("ConstraintLayout") {
            return self.constraints(w, h);
        }
        let view = self.measure(true)?;
        let mut out = Screen::default();
        view.place([0.; 2], [w as f32, h as f32], None, &mut out);
        Some(out)
    }
}
fn offset(bits: i32, i: usize, space: f32) -> f32 {
    match (bits >> (4 * i)) & 7 {
        1 => space / 2.,
        5 => space,
        _ => 0.,
    }
}
impl View {
    // A wrap-content column needs its final line count before parent centering.
    fn reflow_page(&mut self, available: f32) {
        let limit = (available - self.margin.total(0)).max(0.);
        let width = if self.fill[0] {
            limit
        } else {
            limit.min(self.size[0])
        };
        let inner = (width - self.pad.total(0)).max(0.);
        for child in &mut self.children {
            child.reflow_page(inner);
        }
        if !self.wrap_height || self.fill[1] {
            return;
        }
        if self.widget.kind == "TextView" && inner > 0. {
            let size = self.widget.size.clamp(1., 128.);
            let rows =
                crate::screen::wrapped_lines(&self.widget.text, inner, |c| text_advance(c, size))
                    .len();
            self.size[1] = self.size[1].max((size * 1.3).round() * rows as f32 + self.pad.total(1));
        } else if !self.children.is_empty() {
            let heights = self.children.iter().map(|c| c.size[1] + c.margin.total(1));
            let height = if self.axis == Some(1) {
                heights.sum()
            } else {
                heights.fold(0., f32::max)
            };
            self.size[1] = height.ceil() + self.pad.total(1);
        }
    }

    fn place(mut self, mut pos: Pair, available: Pair, parent: Option<usize>, out: &mut Screen) {
        let available = if self.hidden { [0.; 2] } else { available };
        let mut inner = [0.; 2];
        for i in 0..2 {
            let limit = (available[i] - self.margin.total(i)).max(0.);
            let length = if self.fill[i] {
                limit
            } else {
                self.size[i].min(limit)
            };
            pos[i] += self.margin.before[i] + offset(self.align, i, limit - length);
            let start = pos[i].round() as usize;
            self.widget.rect[i] = start;
            self.widget.rect[i + 2] = ((pos[i] + length).round() as usize).saturating_sub(start);
            inner[i] = (length - self.pad.total(i)).max(0.);
            pos[i] += self.pad.before[i];
        }
        let plain = self.scroll.is_some()
            || matches!(self.widget.kind.as_str(), "FrameLayout" | "ViewPager");
        let painted = (self.axis.is_none() && !plain)
            || self.widget.background.is_some()
            || self.widget.click.is_some();
        let this = if painted {
            out.paint(parent, self.enabled, self.widget.clone())
        } else {
            out.contain(parent, self.enabled, self.widget.clone())
        };
        let scroll = out.scrolls.len();
        let scrolling = self.scroll.is_some();
        if let Some(axis) = self.scroll {
            let lengths = self
                .children
                .iter()
                .map(|c| c.size[axis] + c.margin.total(axis));
            let content = if self.axis.is_some() {
                lengths.sum()
            } else {
                lengths.fold(0., f32::max)
            };
            let full = if self.stretch {
                content.max(inner[axis])
            } else {
                content
            };
            for child in &mut self.children {
                child.fill[axis] = false;
                if self.stretch {
                    child.size[axis] = full - child.margin.total(axis);
                }
            }
            // Rows are as wide as the list, which wrap_content would otherwise leave empty.
            if self.widget.kind == "ListView" {
                for child in &mut self.children {
                    child.fill[0] = true;
                }
            }
            let start = pos.map(|p| p.round() as usize);
            let size = [0, 1].map(|i| (pos[i] + inner[i]).round() as usize - start[i]);
            out.scrolls.push(Scroll {
                branch: out.tree.len() - 1,
                branches: out.tree.len()..0,
                widgets: out.widgets.len()..0,
                axis,
                view: [start[0], start[1], size[0], size[1]],
                at: 0,
                max: (full - inner[axis]).max(0.).round() as usize,
            });
            inner[axis] = full;
        }
        self.arrange(pos, inner, this, out);
        if scrolling {
            let (branches, widgets) = (out.tree.len(), out.widgets.len());
            out.scrolls[scroll].branches.end = branches;
            out.scrolls[scroll].widgets.end = widgets;
        }
    }
    fn arrange(self, mut pos: Pair, mut inner: Pair, this: Option<usize>, out: &mut Screen) {
        let Some(main) = self.axis else {
            let mut anchors = std::collections::HashMap::new();
            for mut child in self.children {
                if self.widget.kind == "ViewPager" {
                    child.reflow_page(inner[0]);
                }
                let mut available = inner;
                // Resolve backward anchors against direct siblings, including
                // unpainted bars, without changing XML paint order.
                if let Some(id) = child.above.filter(|id| *id != 0) {
                    if let Some(&top) = anchors.get(&id) {
                        available[1] = (top as f32 - pos[1]).clamp(0., inner[1]);
                        child.align = (child.align & !0x70) | 80;
                    }
                }
                if !child.gone && child.widget.id != 0 {
                    // INVISIBLE retains its logical position even though paint bounds are empty.
                    let limit = (available[1] - child.margin.total(1)).max(0.);
                    let length = if child.fill[1] {
                        limit
                    } else {
                        child.size[1].min(limit)
                    };
                    let top =
                        pos[1] + child.margin.before[1] + offset(child.align, 1, limit - length);
                    anchors
                        .entry(child.widget.id)
                        .or_insert(top.round() as usize);
                }
                child.place(pos, available, this, out);
            }
            return;
        };
        let cross = 1 - main;
        let weight: f32 = self.children.iter().map(|c| c.weight).sum();
        let mut spare = inner[main];
        let mut children = self.children;
        for child in &mut children {
            if child.fill[main] {
                child.size[main] = (inner[main] - child.margin.total(main)).max(0.);
                child.fill[main] = false;
            }
            spare -= child.size[main] + child.margin.total(main);
        }
        if weight == 0. {
            pos[main] += offset(self.gravity, main, spare.max(0.));
        }
        for mut child in children {
            if child.weight > 0. {
                child.size[main] = (child.size[main] + spare * (child.weight / weight)).max(0.);
            }
            let mask = 7 << (4 * cross);
            child.align = if child.align & mask == 0 {
                self.gravity
            } else {
                child.align
            } & mask;
            let advance = child.size[main] + child.margin.total(main);
            child.place(pos, inner, this, out);
            pos[main] += advance;
            inner[main] = (inner[main] - advance).max(0.);
        }
    }
}
/// Screen rectangle of a widget, or None when scrolling has moved it out of view.
pub fn shown(scrolls: &[Scroll], index: usize, rect: [usize; 4]) -> Option<[usize; 4]> {
    Port::new(scrolls.iter().filter(|s| s.widgets.contains(&index))).show(rect)
}
fn covers(scrolls: &[Scroll], index: usize, rect: [usize; 4], x: usize, y: usize) -> bool {
    shown(scrolls, index, rect).is_some_and(|[left, top, width, height]| {
        x >= left && y >= top && x - left < width && y - top < height
    })
}
/// Topmost button, editor or explicit XML click target. Decorative views pass through.
pub fn hit(widgets: &[Widget], scrolls: &[Scroll], x: usize, y: usize) -> Option<usize> {
    widgets
        .iter()
        .enumerate()
        .rfind(|(i, w)| w.clickable() && covers(scrolls, *i, w.rect, x, y))
        .map(|(i, _)| i)
}
/// Topmost painted view under the point, clickable or not.
pub fn under(widgets: &[Widget], scrolls: &[Scroll], x: usize, y: usize) -> Option<usize> {
    widgets
        .iter()
        .enumerate()
        .rfind(|(i, w)| w.rect[2] > 0 && w.rect[3] > 0 && covers(scrolls, *i, w.rect, x, y))
        .map(|(i, _)| i)
}
#[cfg(test)]
mod tests {
    use super::{Value::*, *};
    fn node(name: &str, attrs: &[(&str, Value)], children: Vec<Node>) -> Node {
        Node {
            name: name.into(),
            attrs: attrs
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
            children,
        }
    }
    fn layout(n: &Node) -> Option<Vec<Widget>> {
        screen(n).map(|s| s.widgets)
    }
    fn screen(n: &Node) -> Option<Screen> {
        Style {
            node: n,
            vector: &|_| None,
            resolve: &|id| (id == 42).then(|| Text("res/drawable/a.png".into())),
            density: 2.,
            scaled: 3.,
        }
        .layout(120, 100)
    }
    #[test]
    fn attached_page_requires_visible_content_and_one_unique_pager() {
        let ready = |children, siblings: Vec<Node>, id| {
            let mut views = vec![node(
                PAGER_TAG,
                &[
                    ("id", Ref(7)),
                    ("layout_width", Int(-1)),
                    ("layout_height", Int(-1)),
                ],
                children,
            )];
            views.extend(siblings);
            let screen = screen(&node("FrameLayout", &[], views)).unwrap();
            assert!(!pages_ready(&screen.tree, &screen.widgets));
            screen.pages_ready_for(id)
        };
        let label = || node("TextView", &[("text", Text("Page".into()))], vec![]);
        let page = || node("FrameLayout", &[], vec![label()]);
        assert!(ready(vec![page()], vec![], 7));
        assert!(!ready(vec![page()], vec![], 0));
        assert!(!ready(vec![page()], vec![], 8));
        assert!(!ready(vec![], vec![label()], 7));
        assert!(!ready(vec![page(), page()], vec![], 7));
        assert!(!ready(vec![page()], vec![node(PAGER_TAG, &[], vec![])], 7));
        assert!(!ready(
            vec![page()],
            vec![node("View", &[("id", Ref(7))], vec![])],
            7
        ));
        assert!(!ready(
            vec![node(
                "RelativeLayout",
                &[("background", Color(0xff000000))],
                vec![]
            )],
            vec![label()],
            7
        ));
        assert!(!ready(
            vec![node(
                "FrameLayout",
                &[("visibility", Int(4))],
                vec![label()]
            )],
            vec![],
            7
        ));
        assert!(!ready(
            vec![node(
                "FrameLayout",
                &[("paddingTop", Int(101))],
                vec![label()]
            )],
            vec![],
            7
        ));
    }
    #[test]
    fn page_and_overlays_use_inner_bounds_in_paint_order() {
        let page = node(
            "RelativeLayout",
            &[("layout_width", Int(-2)), ("layout_height", Int(-2))],
            vec![node(
                "ImageView",
                &[
                    ("layout_width", Int(20)),
                    ("layout_height", Int(10)),
                    ("background", Ref(42)),
                    ("layout_centerInParent", Int(-1)),
                ],
                vec![],
            )],
        );
        let pager = node(
            PAGER_TAG,
            &[
                ("layout_width", Int(-1)),
                ("layout_height", Int(-1)),
                ("padding", Int(5)),
                ("id", Ref(7)),
            ],
            vec![page],
        );
        let bar = node(
            "LinearLayout",
            &[
                ("id", Ref(9)),
                ("layout_height", Int(15)),
                ("layout_alignParentBottom", Int(-1)),
            ],
            vec![],
        );
        let rule = node(
            "View",
            &[
                ("layout_above", Ref(9)),
                ("layout_height", Int(1)),
                ("layout_width", Int(-1)),
            ],
            vec![],
        );
        let button = node(
            "Button",
            &[
                ("layout_alignParentEnd", Int(-1)),
                ("layout_alignParentBottom", Int(-1)),
                ("layout_width", Int(25)),
                ("layout_height", Int(12)),
                ("background", Ref(0)),
            ],
            vec![],
        );
        let s = screen(&node("RelativeLayout", &[], vec![pager, bar, rule, button])).unwrap();
        assert_eq!(s.widgets[1].rect, [5, 5, 110, 90]);
        assert_eq!(s.widgets[2].rect, [50, 45, 20, 10]);
        assert_eq!(s.widgets[2].src.as_deref(), Some("res/drawable/a.png"));
        assert_eq!(s.widgets[3].rect, [0, 84, 120, 1]);
        assert_eq!(s.widgets[4].rect, [95, 88, 25, 12]);
        assert_eq!(s.widgets[4].background, Some(0));
        assert!(s.pages_ready_for(7));
    }
    #[test]
    fn wrap_content_title_fits_wide_glyphs_on_one_line() {
        let label = node(
            "TextView",
            &[("textSize", Int(30)), ("text", Text("WWW".into()))],
            vec![],
        );
        let page = node("RelativeLayout", &[], vec![label]);
        let widgets = layout(&node(PAGER_TAG, &[], vec![page])).unwrap();
        let title = &widgets[1];
        let [x, y, width, height] = title.rect;
        assert_eq!(height, 39);
        let mut frame = crate::screen::Frame::new().unwrap();
        let mut reference = title.clone();
        reference.rect = [x, y, 120, height];
        frame.draw(&[reference], &[], &Default::default()).unwrap();
        let ink = |column| {
            (y..y + height).any(|row| frame.pixels[row * W + column] == (title.color & 0xffffff))
        };
        let columns: Vec<_> = (0..120).filter(|&col| ink(col)).collect();
        assert!(width > columns.last().unwrap() - columns.first().unwrap());
    }
    #[test]
    fn page_wraps_text_before_centering_column() {
        let label = node(
            "TextView",
            &[
                ("textSize", Int(16)),
                ("text", Text("alpha beta gamma delta".into())),
                ("paddingHorizontal", Int(6)),
            ],
            vec![],
        );
        let column = node(
            "LinearLayout",
            &[("orientation", Int(1)), ("layout_centerInParent", Int(-1))],
            vec![
                label,
                node("ImageView", &[("layout_height", Int(10))], vec![]),
            ],
        );
        let s = screen(&node(
            PAGER_TAG,
            &[],
            vec![node("RelativeLayout", &[], vec![column])],
        ))
        .unwrap();
        assert_eq!(s.widgets[1].rect, [0, 24, 120, 42]);
        assert_eq!(s.widgets[2].rect[1], 66);
    }
    #[test]
    fn frame_places_image_above_button() {
        let button = node(
            "Button",
            &[("layout_width", Int(-1)), ("layout_height", Int(-1))],
            vec![],
        );
        let image = node(
            "ImageView",
            &[
                ("src", Ref(42)),
                ("layout_width", Dim(10., 1)),
                ("layout_height", Int(12)),
                ("layout_marginEnd", Int(3)),
                ("layout_gravity", Int(0x800055)),
            ],
            vec![],
        );
        let v = layout(&node(
            "FrameLayout",
            &[("padding", Dim(2., 1))],
            vec![button, image],
        ))
        .unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].rect, [4, 4, 112, 92]);
        assert_eq!(v[1].rect, [93, 84, 20, 12]);
        assert_eq!(v[1].src.as_deref(), Some("res/drawable/a.png"));
    }
    #[test]
    fn tree_keeps_containers_that_are_not_painted() {
        let size = [("layout_width", Int(20)), ("layout_height", Int(10))];
        let off = [size.as_slice(), &[("enabled", Int(0))]].concat();
        let column = node(
            "LinearLayout",
            &[("padding", Int(5))],
            vec![
                node("TextView", &size, vec![]),
                node("Button", &off, vec![]),
            ],
        );
        let s = screen(&node("FrameLayout", &[], vec![column])).unwrap();
        assert_eq!(s.widgets.len(), 2);
        let shape: Vec<_> = s
            .tree
            .iter()
            .map(|b| match &b.view {
                Shape::Painted(i) => (b.parent, s.widgets[*i].kind.as_str(), b.enabled),
                Shape::Container(w) => (b.parent, w.kind.as_str(), b.enabled),
            })
            .collect();
        let expected = [
            (None, "FrameLayout", true),
            (Some(0), "LinearLayout", true),
            (Some(1), "TextView", true),
            (Some(1), "Button", false),
        ];
        assert_eq!(shape, expected);
        assert!(matches!(&s.tree[1].view, Shape::Container(w) if w.rect == [0, 0, 50, 20]));
    }
    #[test]
    fn view_pager_is_a_container_not_a_painted_page() {
        let pager = node(
            "androidx.viewpager.widget.ViewPager",
            &[
                ("id", Ref(7)),
                ("layout_width", Int(-1)),
                ("layout_height", Int(-1)),
            ],
            vec![],
        );
        let s = screen(&node("RelativeLayout", &[], vec![pager])).unwrap();
        assert!(matches!(&s.tree[1].view, Shape::Container(w)
            if w.id == 7 && w.kind == "ViewPager" && w.rect == [0, 0, 120, 100]));
        assert!(!s.widgets.iter().any(|w| w.id == 7));
        assert!(s.scrolls.is_empty());
        assert!(container_field(&s.tree, &s.widgets, 7, "ViewPager"));
        assert!(!container_field(&s.tree, &s.widgets, 8, "ViewPager"));
        assert!(!container_field(&s.tree, &s.widgets, 7, "ScrollView"));
        for name in [PAGER_TAG, "Button"] {
            let root = node(
                "FrameLayout",
                &[],
                vec![
                    node(PAGER_TAG, &[("id", Ref(7))], vec![]),
                    node(name, &[("id", Ref(7))], vec![]),
                ],
            );
            let duplicate = screen(&root).unwrap();
            assert!(!container_field(
                &duplicate.tree,
                &duplicate.widgets,
                7,
                "ViewPager"
            ));
        }
    }

    #[test]
    fn view_pager_and_sibling_controls_are_not_a_rendered_page() {
        for attrs in [vec![], vec![("onClick", Text("click".into()))]] {
            let pager = node(PAGER_TAG, &attrs, vec![]);
            let button = node("Button", &[], vec![]);
            let s = screen(&node("RelativeLayout", &[], vec![pager, button])).unwrap();
            assert!(!pages_ready(&s.tree, &s.widgets));
        }
        let s = screen(&node("ScrollView", &[], vec![])).unwrap();
        assert!(pages_ready(&s.tree, &s.widgets));
    }

    #[test]
    fn deferred_linear_layout_and_buttons_resolve_beside_pager() {
        for tag in ["LinearLayout", "android.widget.LinearLayout"] {
            let root = node(
                "RelativeLayout",
                &[],
                vec![
                    node(PAGER_TAG, &[("id", Ref(2))], vec![]),
                    node(tag, &[("id", Ref(7))], vec![]),
                    node("Button", &[("id", Ref(8))], vec![]),
                    node("android.widget.Button", &[("id", Ref(9))], vec![]),
                ],
            );
            let s = screen(&root).unwrap();
            assert!(!s.widgets.iter().any(|w| w.id == 7));
            let resolves = |id, kind| container_field(&s.tree, &s.widgets, id, kind);
            assert!(resolves(7, "LinearLayout"));
            assert!(resolves(9, "Button"));
            assert!(resolves(8, "Button"));
            assert!(!resolves(8, "LinearLayout"));
            assert!(!resolves(10, "LinearLayout"));
            assert!(!pages_ready(&s.tree, &s.widgets));
            let mut duplicate = s.tree.clone();
            duplicate.extend(s.tree.iter().cloned());
            assert!(!container_field(&duplicate, &s.widgets, 7, "LinearLayout"));
            assert!(!container_field(&duplicate, &s.widgets, 8, "Button"));
        }
    }

    #[test]
    fn deferred_scroll_field_survives_unpainted_container() {
        let root = node(
            "ScrollView",
            &[("id", Ref(7))],
            vec![node("TextView", &[], vec![])],
        );
        let s = screen(&root).unwrap();
        assert!(!s.widgets.iter().any(|w| w.id == 7));
        assert!(container_field(&s.tree, &s.widgets, 7, "ScrollView"));
        assert!(!container_field(&s.tree, &s.widgets, 8, "ScrollView"));
        let wrong = screen(&node("FrameLayout", &[("id", Ref(7))], vec![])).unwrap();
        assert!(!container_field(
            &wrong.tree,
            &wrong.widgets,
            7,
            "ScrollView"
        ));
        let mut duplicate = s.tree.clone();
        duplicate.push(s.tree[0].clone());
        assert!(!container_field(&duplicate, &s.widgets, 7, "ScrollView"));
    }
    #[test]
    fn scrolled_content_is_clipped_and_shifted() {
        for kind in ["ScrollView", "android.support.v4.widget.NestedScrollView"] {
            let item = || {
                let size = [("layout_width", Int(-1)), ("layout_height", Int(80))];
                node("Button", &size, vec![])
            };
            let column = node(
                "LinearLayout",
                &[("orientation", Int(1))],
                vec![item(), item(), item()],
            );
            let root = node(kind, &[("padding", Int(10))], vec![column]);
            let mut s = screen(&root).unwrap();
            // 240 rows of content in a viewport of 100 - 2 * 10.
            assert_eq!(s.widgets[2].rect, [10, 170, 100, 80]);
            let area = &mut s.scrolls[0];
            assert_eq!((area.view, area.max), ([10, 10, 100, 80], 160));
            assert_eq!((&area.widgets, &area.branches), (&(0..3), &(1..5)));
            let show =
                |s: &Screen| [0, 1, 2].map(|i| Port::new(s.scrolls.iter()).show(s.widgets[i].rect));
            assert_eq!(show(&s), [Some([10, 10, 100, 80]), None, None]);
            s.scrolls[0].at = 110;
            let partly = [None, Some([10, 10, 100, 50]), Some([10, 60, 100, 30])];
            assert_eq!(show(&s), partly);
        }
    }
    #[test]
    fn nested_scrolls_clip_to_both_and_lists_make_rows() {
        let list = |items: &[&str]| {
            let items = items.iter().map(|s| Text(s.to_string())).collect();
            node(
                "ListView",
                &[
                    ("entries", List(items)),
                    ("layout_width", Int(120)),
                    ("layout_height", Int(60)),
                ],
                vec![],
            )
        };
        let wide = node(
            "LinearLayout",
            &[("layout_width", Int(300)), ("layout_height", Int(200))],
            vec![list(&["a", "b"])],
        );
        let mut s = screen(&node("HorizontalScrollView", &[], vec![wide])).unwrap();
        let (outer, inner) = (&s.scrolls[0], &s.scrolls[1]);
        assert_eq!((outer.axis, outer.max), (0, 180));
        // Two rows of 48 units at density 2.
        assert_eq!((inner.axis, inner.max), (1, 132));
        assert_eq!(s.widgets[1].text, "b");
        (s.scrolls[0].at, s.scrolls[1].at) = (0, 100);
        let port = Port::new(s.scrolls.iter());
        assert_eq!(port.show([0, 96, 40, 96]), Some([0, 0, 40, 60]));
        s.scrolls[0].at = 30;
        let port = Port::new(s.scrolls.iter());
        assert_eq!(port.show([0, 96, 40, 96]), Some([0, 0, 10, 60]));
    }
    #[test]
    fn gone_relative_anchor_is_not_a_positioning_target() {
        for (visibility, y) in [(8, 0), (4, 75)] {
            let bar = node(
                "Button",
                &[
                    ("id", Ref(9)),
                    ("visibility", Int(visibility)),
                    ("layout_height", Int(15)),
                    ("layout_alignParentBottom", Int(-1)),
                ],
                vec![],
            );
            let label = node(
                "Button",
                &[("layout_above", Ref(9)), ("layout_height", Int(10))],
                vec![],
            );
            let s = screen(&node("RelativeLayout", &[], vec![bar, label])).unwrap();
            assert_eq!(s.widgets[2].rect[3], 10);
            assert_eq!(s.widgets[2].rect[1], y);
        }
    }

    #[test]
    fn gone_button_releases_space_margin_and_weight_but_invisible_does_not() {
        for visibility in [8, 4] {
            let widgets = layout(&node(
                "LinearLayout",
                &[],
                vec![
                    node(
                        "Button",
                        &[
                            ("visibility", Int(visibility)),
                            ("layout_width", Int(20)),
                            ("layout_margin", Int(3)),
                            ("layout_weight", Int(1)),
                        ],
                        vec![],
                    ),
                    node("Button", &[("layout_width", Int(30))], vec![]),
                ],
            ))
            .unwrap();
            assert!(shown(&[], 0, widgets[0].rect).is_none());
            if visibility == 8 {
                assert_eq!(widgets[1].rect[0], 0);
                assert_eq!(hit(&widgets, &[], 0, 0), Some(1));
            } else {
                assert_eq!(widgets[1].rect[0], 90);
                assert_eq!(hit(&widgets, &[], 0, 0), None);
            }
        }
    }

    #[test]
    fn vertical_weights_share_space_after_margins() {
        let row = |weight| {
            node(
                "EditText",
                &[
                    ("layout_height", Dim(0., 1)),
                    ("layout_width", Int(20)),
                    ("layout_margin", Int(2)),
                    ("layout_weight", Int(weight)),
                ],
                vec![],
            )
        };
        let v = layout(&node(
            "LinearLayout",
            &[("orientation", Int(1)), ("gravity", Int(1))],
            vec![
                node(
                    "TextView",
                    &[("layout_height", Int(12)), ("layout_width", Int(-1))],
                    vec![],
                ),
                row(1),
                row(3),
            ],
        ))
        .unwrap();
        assert_eq!(v[0].rect, [0, 0, 120, 12]);
        assert_eq!(v[1].rect, [50, 14, 20, 20]);
        assert_eq!(v[2].rect, [50, 38, 20, 60]);
    }
    #[test]
    fn centered_horizontal_group_wraps_its_label() {
        let label = node(
            "android.widget.TextView",
            &[
                ("text", Text("OK".into())),
                ("textSize", Dim(10., 2)),
                ("padding", Int(2)),
            ],
            vec![],
        );
        let row = node(
            "LinearLayout",
            &[
                ("layout_gravity", Text("center".into())),
                ("background", Color(0xff000000)),
            ],
            vec![
                label,
                node(
                    "Button",
                    &[("layout_width", Int(30)), ("layout_height", Int(20))],
                    vec![],
                ),
            ],
        );
        let v = layout(&node("FrameLayout", &[], vec![row])).unwrap();
        assert_eq!(v[1].size, 30.);
        assert!(v[1].rect[2] >= 30);
        assert!(v[1].rect[3] >= 34);
        assert_eq!(v[0].rect[2], v[1].rect[2] + 30);
        assert_eq!(v[2].rect[0], v[1].rect[0] + v[1].rect[2]);
        assert_eq!(
            v[0].rect[0],
            ((120 - v[0].rect[2]) as f32 / 2.).round() as usize
        );
    }
    #[test]
    fn hit_prefers_top_interactive_view_with_half_open_bounds() {
        let b = node("Button", &[], vec![]);
        let mut v = layout(&b).unwrap();
        v.push(
            layout(&node(
                "TextView",
                &[
                    ("onClick", Text("go".into())),
                    ("layout_width", Int(10)),
                    ("layout_height", Int(20)),
                ],
                vec![],
            ))
            .unwrap()
            .remove(0),
        );
        v.push(layout(&node("ImageView", &[], vec![])).unwrap().remove(0));
        assert_eq!(hit(&v, &[], 0, 0), Some(1));
        assert_eq!(hit(&v, &[], 9, 19), Some(1));
        assert_eq!(hit(&v, &[], 10, 19), Some(0));
        assert_eq!(hit(&v, &[], 9, 20), Some(0));
        assert_eq!(hit(&v, &[], 120, 99), None);
    }
    #[test]
    fn constraints_place_button_below_label() {
        let label = node(
            "TextView",
            &[
                ("id", Ref(9)),
                ("layout_constraintStart_toStartOf", Int(0)),
                ("layout_constraintTop_toTopOf", Int(0)),
            ],
            vec![],
        );
        let button = node(
            "Button",
            &[
                ("layout_constraintStart_toStartOf", Int(0)),
                ("layout_constraintTop_toBottomOf", Ref(9)),
                ("layout_width", Int(80)),
                ("layout_height", Int(32)),
            ],
            vec![],
        );
        let v = layout(&node("ConstraintLayout", &[], vec![label, button])).unwrap();
        assert_eq!(v[1].rect[1], v[0].rect[3]);
    }
    #[test]
    fn unsupported_layout_does_not_silently_overlay_children() {
        assert!(layout(&node("ConstraintLayout", &[], vec![])).is_some());
    }
    #[test]
    fn fractional_horizontal_weights_cover_odd_pixel_width() {
        let item = |s: &str| {
            node(
                "Button",
                &[
                    ("layout_weight", Text(s.into())),
                    ("layout_width", Dim(0., 1)),
                    ("layout_height", Text("match_parent".into())),
                ],
                vec![],
            )
        };
        let v = layout(&node(
            "LinearLayout",
            &[("paddingStart", Int(1))],
            vec![item("0.5"), item("1.5")],
        ))
        .unwrap();
        assert_eq!(v[0].rect, [1, 0, 30, 100]);
        assert_eq!(v[1].rect, [31, 0, 89, 100]);
    }
}
