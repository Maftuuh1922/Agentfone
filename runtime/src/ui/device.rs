//! A headless phone for MCP: the apps it offers, and the one that is loaded.
use super::*;
use crate::mcp::{self, Failure, Key, Listing, View};
use std::path::PathBuf;

struct Entry {
    listing: Listing,
    path: PathBuf,
}
struct Running {
    package: String,
    session: Session,
    ids: HashMap<u32, String>,
}
struct Device {
    getter: Rc<TextGetter>,
    // One APK, or a directory of them.
    source: PathBuf,
    running: Option<Running>,
    // The loaded app stays in memory behind the home screen.
    home: bool,
}

pub fn serve(getter: Rc<TextGetter>, source: &Path) -> Option<()> {
    let mut device = Device {
        getter,
        source: source.into(),
        running: None,
        home: true,
    };
    if source.is_dir() {
        std::fs::read_dir(source).ok()?;
    } else {
        device.load(read(source)?)?;
    }
    mcp::serve(device, io::stdin().lock(), io::stdout().lock()).ok()
}
fn read(path: &Path) -> Option<Entry> {
    let mut z = package(path)?;
    let manifest = resources::xml(&entry(&mut z, "AndroidManifest.xml")?)?;
    let package = attr(&manifest, "package")?.to_owned();
    let application = manifest.children.iter().find(|n| n.name == "application")?;
    let label = [launcher(&manifest)?, application]
        .iter()
        .find_map(|n| n.attrs.get("label"));
    let label = match label {
        Some(Value::Text(s)) => s.clone(),
        Some(Value::Ref(id)) => Resources::parse(&entry(&mut z, "resources.arsc")?)?
            .string(*id)?
            .into(),
        _ => package.clone(),
    };
    Some(Entry {
        listing: Listing { package, label },
        path: path.into(),
    })
}
fn refuse<T>(reason: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::Refused(reason.into()))
}
const NO_FOCUS: &str = "No text field has focus. Tap one first.";

impl Running {
    fn view(
        &self,
        w: &Widget,
        index: Option<usize>,
        branch: Option<usize>,
        enabled: bool,
        bounds: [usize; 4],
        children: Vec<View>,
    ) -> View {
        let session = &self.session;
        let behind = session.app.modal.unwrap_or(0);
        let hold = session.app.holds.get(&w.id);
        View {
            class: w.kind.clone(),
            id: (w.id != 0).then(|| {
                let name = self.ids.get(&w.id).cloned();
                name.unwrap_or_else(|| format!("{:#010x}", w.id))
            }),
            text: w.text.clone(),
            bounds,
            clickable: (w.clickable() || hold.is_some_and(|h| h.click.is_some()))
                && index.is_some_and(|i| i >= behind),
            long_clickable: hold.is_some_and(|h| h.long.is_some()),
            scrollable: branch.is_some_and(|b| {
                session
                    .app
                    .scrolls
                    .iter()
                    .any(|s| s.branch == b && s.max > 0)
            }),
            enabled,
            focused: index.is_some() && index == session.focus,
            children,
        }
    }
    fn widget(&self, index: usize) -> Option<View> {
        let app = &self.session.app;
        let w = app.widgets.get(index)?;
        let bounds = layout::shown(&app.scrolls, index, w.rect).unwrap_or(w.rect);
        Some(self.view(w, Some(index), None, app.enabled(index), bounds, vec![]))
    }
    fn branches(&self, parent: Option<usize>) -> Vec<View> {
        let app = &self.session.app;
        let children = app.tree.iter().enumerate();
        children
            .filter(|(_, b)| b.parent == parent)
            .filter_map(|(at, b)| {
                let (w, index) = match &b.view {
                    Shape::Painted(i) => (app.widgets.get(*i)?, Some(*i)),
                    Shape::Container(w) => (w, None),
                };
                let bounds = self.visible(at, index, w.rect)?;
                Some(self.view(
                    w,
                    index,
                    Some(at),
                    b.enabled,
                    bounds,
                    self.branches(Some(at)),
                ))
            })
            .collect()
    }
    /// Visible screen rectangle. Views scrolled out of every viewport are left out.
    fn visible(&self, branch: usize, index: Option<usize>, rect: [usize; 4]) -> Option<[usize; 4]> {
        let scrolls = &self.session.app.scrolls;
        if let Some(i) = index {
            return layout::shown(scrolls, i, rect);
        }
        let port = layout::Port::new(scrolls.iter().filter(|s| s.branches.contains(&branch)));
        port.show(rect)
    }
    /// The Activity layout, then toasts and the dialog, which sit on top of it.
    fn roots(&self) -> Vec<View> {
        let app = &self.session.app;
        let painted = |b: &&Branch| matches!(b.view, Shape::Painted(_));
        let own = app.tree.iter().filter(painted).count();
        let end = app.widgets.len();
        let dialog = app.modal.unwrap_or(end);
        let mut roots = self.branches(None);
        roots.extend((own..dialog).filter_map(|i| self.widget(i)));
        if let Some(mut root) = self.widget(dialog) {
            root.class = "AlertDialog".into();
            root.children = (dialog + 1..end).filter_map(|i| self.widget(i)).collect();
            roots.push(root);
        }
        roots
    }
}
impl Device {
    fn load(&mut self, app: Entry) -> Option<()> {
        // Free the old app first, so that two are never in memory.
        self.running = None;
        self.home = true;
        let mut session = open(self.getter.clone(), &app.path, false)?;
        let ids = resources::id_names(&entry(&mut session.archive, "resources.arsc")?)?;
        self.running = Some(Running {
            package: app.listing.package,
            session,
            ids,
        });
        self.home = false;
        Some(())
    }
    fn catalog(&self) -> Result<Vec<Entry>, Failure> {
        let mut paths = vec![self.source.clone()];
        if self.source.is_dir() {
            let Ok(files) = std::fs::read_dir(&self.source) else {
                return refuse("Could not read the app directory");
            };
            let apk = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("apk"));
            paths = files.flatten().map(|f| f.path()).filter(apk).collect();
            paths.sort();
        }
        let mut apps: Vec<Entry> = vec![];
        for path in paths {
            match read(&path) {
                None => eprintln!("skipped {}: not a readable app", path.display()),
                Some(app)
                    if apps
                        .iter()
                        .any(|a| a.listing.package == app.listing.package) =>
                {
                    eprintln!("skipped {}: duplicate package", path.display())
                }
                Some(app) => apps.push(app),
            }
        }
        Ok(apps)
    }
    fn front(&self) -> Result<&Running, Failure> {
        match &self.running {
            Some(app) if !self.home => Ok(app),
            _ => refuse("No app is open. Call launch_app."),
        }
    }
    fn act<T>(&mut self, action: impl FnOnce(&mut Session) -> Option<T>) -> Result<T, Failure> {
        self.front()?;
        let done = self.running.as_mut().and_then(|r| action(&mut r.session));
        done.ok_or_else(|| {
            self.running = None;
            self.home = true;
            Failure::Stopped
        })
    }
}
impl mcp::Phone for Device {
    fn apps(&self) -> Result<Vec<Listing>, Failure> {
        Ok(self.catalog()?.into_iter().map(|a| a.listing).collect())
    }
    fn launch(&mut self, package: &str) -> Result<(), Failure> {
        if self.running.as_ref().is_some_and(|r| r.package == package) {
            self.home = false;
            return Ok(());
        }
        let mut apps = self.catalog()?.into_iter();
        let Some(app) = apps.find(|a| a.listing.package == package) else {
            return refuse(format!("There is no app {package}. Call list_apps."));
        };
        match self.load(app) {
            Some(()) => Ok(()),
            None => refuse(format!(
                "{package} did not start. It may use something this runtime does not support."
            )),
        }
    }
    fn foreground(&self) -> Option<String> {
        self.front().ok().map(|r| r.package.clone())
    }
    fn focused(&self) -> Option<View> {
        let app = self.front().ok()?;
        app.widget(app.session.focus?)
    }
    fn views(&self) -> Result<Vec<View>, Failure> {
        Ok(self.front()?.roots())
    }
    fn tap(&mut self, x: usize, y: usize) -> Result<Option<View>, Failure> {
        let front = self.front()?;
        let app = &front.session.app;
        let base = app.modal.unwrap_or(0);
        let hit = layout::hit(&app.widgets[base..], &app.scrolls, x, y);
        let target = hit.and_then(|i| front.widget(base + i));
        self.act(|s| s.tap(x, y))?;
        Ok(target)
    }
    fn type_text(&mut self, text: &str) -> Result<(), Failure> {
        let session = &self.front()?.session;
        let Some(field) = session.focus else {
            return refuse(NO_FOCUS);
        };
        if session.app.widgets[field].text.len() + text.len() > FIELD {
            return refuse(format!("A text field holds at most {FIELD} characters"));
        }
        self.act(|s| {
            s.app.widgets.get_mut(field)?.text.push_str(text);
            s.redraw()
        })
    }
    fn press(&mut self, key: Key) -> Result<(), Failure> {
        let focus = self.front().ok().and_then(|r| r.session.focus);
        match key {
            Key::Home => self.home = true,
            Key::Back if self.home => {}
            Key::Back => match self.act(Session::back)? {
                Back::Handled => {}
                Back::Home => self.home = true,
                Back::Gone => {
                    self.running = None;
                    self.home = true;
                }
            },
            Key::Enter | Key::Backspace => {
                self.front()?;
                let Some(field) = focus else {
                    return refuse(NO_FOCUS);
                };
                self.act(|s| match key {
                    Key::Backspace => s.key(8),
                    _ => {
                        let mut later = field + 1..s.app.widgets.len();
                        let next = later.find(|&i| {
                            let w = &s.app.widgets[i];
                            w.kind == "EditText" && w.rect[2] > 0 && s.app.enabled(i)
                        });
                        s.focus = next.or(s.focus);
                        Some(())
                    }
                })?;
            }
        }
        Ok(())
    }
    fn swipe(&mut self, from: [usize; 2], to: [usize; 2], ms: u32) -> Result<(), Failure> {
        if self.front()?.session.app.modal.is_some() {
            return refuse("Close the dialog before swiping");
        }
        self.act(|s| s.stroke(from, to, ms, false).map(|_| ()))
    }
    fn scroll(
        &mut self,
        direction: &str,
        amount: usize,
        at: [usize; 2],
    ) -> Result<(usize, usize), Failure> {
        if self.front()?.session.app.modal.is_some() {
            return refuse("Close the dialog before scrolling");
        }
        let (axis, sign) = match direction {
            "down" => (1, 1),
            "up" => (1, -1),
            "right" => (0, 1),
            "left" => (0, -1),
            _ => return refuse("direction must be up, down, left or right"),
        };
        let session = &self.front()?.session;
        let Some(index) = session.scroll_under(at[0], at[1], axis) else {
            return refuse("Nothing under that point can scroll that way");
        };
        let scroll = &session.app.scrolls[index];
        let room = if sign > 0 {
            scroll.max.saturating_sub(scroll.at)
        } else {
            scroll.at
        };
        if room == 0 {
            return refuse("That view cannot scroll further in that direction");
        }
        let moved = amount.min(room);
        self.act(|s| {
            let scroll = s.app.scrolls.get_mut(index)?;
            if sign > 0 {
                scroll.at += moved;
            } else {
                scroll.at -= moved;
            }
            s.displayed = None;
            s.redraw()?;
            Some(())
        })?;
        let left = room - moved;
        Ok((moved, left))
    }
    fn long_press(&mut self, at: [usize; 2], ms: u32) -> Result<(Option<View>, bool), Failure> {
        if self.front()?.session.app.modal.is_some() {
            return refuse("Close the dialog before a long press");
        }
        let front = self.front()?;
        let target = front
            .session
            .touch_target(at[0], at[1])
            .and_then(|i| front.widget(i));
        let handled = self.act(|s| s.stroke(at, at, ms, true))?;
        Ok((target, handled))
    }
    fn png(&self) -> Result<Vec<u8>, Failure> {
        let mut out = Vec::new();
        match self.front()?.session.frame.encode(&mut out) {
            Some(()) => Ok(out),
            None => refuse("Could not encode the screen"),
        }
    }
}
