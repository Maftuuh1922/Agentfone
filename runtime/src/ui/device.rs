//! A headless phone for MCP: the apps it offers, and the one that is loaded.
use super::*;
use crate::mcp::{self, collect_id, Failure, Key, Listing, Phone, View};
use std::collections::HashMap;
use std::path::PathBuf;

struct Entry {
    listing: Listing,
    path: PathBuf,
}
struct Running {
    package: String,
    path: PathBuf,
    session: Session,
    ids: HashMap<u32, String>,
}
type Caller = (App, Images, i32);
type ObjectRef = Rc<RefCell<Object>>;

// One identity map per capture or restore, shared by both activities. Never
// rebind a field in the original object: a saved shot can be restored again.
#[derive(Default)]
struct ActivityCopy {
    stores: HashMap<*const RefCell<HashMap<String, bool>>, BoolStore>,
    editors: HashMap<*const PreferenceEditor, Rc<PreferenceEditor>>,
    objects: HashMap<*const RefCell<Object>, ObjectRef>,
    arrays: HashMap<*const RefCell<Vec<i32>>, Rc<RefCell<Vec<i32>>>>,
    text_views: HashMap<*const TextViewSlots, Rc<TextViewSlots>>,
    unvisited: Vec<ObjectRef>,
}

impl ActivityCopy {
    fn store(&mut self, store: &BoolStore) -> BoolStore {
        self.stores
            .entry(Rc::as_ptr(store))
            .or_insert_with(|| Rc::new(RefCell::clone(store)))
            .clone()
    }

    fn detach(&mut self, value: &mut Reg) {
        match value {
            Reg::TextViewArray(array) => {
                *array = self
                    .text_views
                    .entry(Rc::as_ptr(array))
                    .or_insert_with(|| Rc::new(RefCell::clone(array)))
                    .clone();
            }
            Reg::IntArray(array) => {
                *array = self
                    .arrays
                    .entry(Rc::as_ptr(array))
                    .or_insert_with(|| Rc::new(RefCell::clone(array)))
                    .clone();
            }
            Reg::Preferences(store) => *store = self.store(store),
            Reg::Editor(editor) => {
                let store = self.store(&editor.store);
                *editor = self
                    .editors
                    .entry(Rc::as_ptr(editor))
                    .or_insert_with(|| {
                        Rc::new(PreferenceEditor {
                            store,
                            pending: editor.pending.clone(),
                        })
                    })
                    .clone();
            }
            Reg::Object(object) => {
                // Register before following fields to handle cycles and deep chains.
                *object = self
                    .objects
                    .entry(Rc::as_ptr(object))
                    .or_insert_with(|| {
                        let copy = Rc::new(RefCell::clone(object));
                        self.unvisited.push(copy.clone());
                        copy
                    })
                    .clone();
            }
            _ => {}
        }
    }

    fn roots(&mut self, app: &mut App) {
        for value in app
            .objects
            .values_mut()
            .chain(app.pager.iter_mut().flat_map(|pager| {
                std::iter::once(&mut pager.adapter).chain(&mut pager.page_listeners)
            }))
            .chain(app.statics.values_mut())
            .chain(app.holders.values_mut())
            .chain(&mut app.listeners)
            .chain(&mut app.dialog_yes)
            .chain(&mut app.dialog_no)
        {
            self.detach(value);
        }
        for hold in app.holds.values_mut() {
            for value in hold
                .click
                .iter_mut()
                .chain(&mut hold.long)
                .chain(&mut hold.touch)
            {
                self.detach(value);
            }
        }
    }
}

pub(super) fn clone_activities(app: &App, caller: &Option<Caller>) -> (App, Option<Caller>) {
    let mut copy = ActivityCopy::default();
    let mut app = app.clone();
    let mut caller = caller.clone();
    let stores = app
        .preferences
        .borrow()
        .iter()
        .map(|(name, store)| (name.clone(), copy.store(store)))
        .collect();
    app.preferences = Rc::new(RefCell::new(stores));
    copy.roots(&mut app);
    if let Some((parent, _, _)) = &mut caller {
        parent.preferences = app.preferences.clone();
        copy.roots(parent);
    }
    while let Some(object) = copy.unvisited.pop() {
        for field in object.borrow_mut().fields.values_mut() {
            copy.detach(field);
        }
    }
    (app, caller)
}

#[derive(Clone)]
struct Shot {
    package: Option<String>,
    path: Option<PathBuf>,
    home: bool,
    focus: Option<usize>,
    clock: u32,
    app: Option<App>,
    caller: Option<Caller>,
    ids: HashMap<u32, String>,
    radio: crate::radio::Cursor,
}
struct Step {
    tool: String,
    arguments: serde_json::Value,
    effects: serde_json::Value,
    crash: Option<String>,
}
struct Device {
    getter: Rc<TextGetter>,
    // One APK, or a directory of them.
    source: PathBuf,
    running: Option<Running>,
    // The loaded app stays in memory behind the home screen.
    home: bool,
    watch: watch::Watch,
    last: Option<serde_json::Value>,
    steps: Vec<Step>,
    branches: Vec<Vec<Step>>,
    shots: Vec<(usize, Shot)>,
    screen_before: Vec<View>,
    replaying: bool,
    crash_code: Vec<String>,
    crash_logs: Vec<String>,
    crash_state: Vec<serde_json::Value>,
    stopped: bool,
    saved: HashMap<String, Shot>,
    last_logs: Vec<String>,
}

pub fn serve(getter: Rc<TextGetter>, source: &Path, watch: watch::Watch) -> Option<()> {
    let mut device = Device {
        getter,
        source: source.into(),
        running: None,
        home: true,
        watch,
        last: None,
        steps: Vec::new(),
        branches: Vec::new(),
        shots: Vec::new(),
        screen_before: Vec::new(),
        replaying: false,
        crash_code: Vec::new(),
        crash_logs: Vec::new(),
        crash_state: Vec::new(),
        stopped: false,
        saved: HashMap::new(),
        last_logs: Vec::new(),
    };
    if source.is_dir() {
        std::fs::read_dir(source).ok()?;
    } else {
        device.load(read(source)?)?;
    }
    device.shots.push((0, device.shot()));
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
        let mut session = open_with(
            self.getter.clone(),
            &app.path,
            false,
            watch::Watch::start(self.watch.on, self.watch.deterministic, self.watch.seed),
        )?;
        let ids = resources::id_names(&entry(&mut session.archive, "resources.arsc")?)?;
        self.running = Some(Running {
            package: app.listing.package,
            path: app.path,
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
            if let Some(running) = self.running.as_ref() {
                let app = &running.session.app;
                self.crash_code = app.watch.code(true);
                self.crash_logs = app.watch.logs().to_vec();
                self.crash_state = app.watch.state(&running.session.dexes[0], &app.fields);
            }
            self.running = None;
            self.home = true;
            Failure::Stopped
        })
    }
    fn screen(&self) -> Vec<View> {
        if self.home {
            Vec::new()
        } else {
            self.running
                .as_ref()
                .map(Running::roots)
                .unwrap_or_default()
        }
    }
    fn begin(&mut self) {
        let before = self
            .running
            .as_ref()
            .map(|r| r.session.app.fields.clone())
            .unwrap_or_default();
        if let Some(running) = self.running.as_mut() {
            running.session.app.watch.begin(&before);
        }
    }
    fn finish(&mut self, before: &[View], crash: Option<String>) -> serde_json::Value {
        let after = self.screen();
        let (code, state, logs, truncated) = if let Some(running) = self.running.as_ref() {
            let app = &running.session.app;
            (
                app.watch.code(false),
                app.watch.state(&running.session.dexes[0], &app.fields),
                app.watch.logs().to_vec(),
                app.watch.truncated(),
            )
        } else {
            let code = self.crash_code.iter().take(16).cloned().collect();
            (
                code,
                self.crash_state.clone(),
                self.crash_logs.clone(),
                self.crash_code.len() > 16,
            )
        };
        let mut logs = logs;
        logs.extend(crate::radio::take_logs());
        let effects = serde_json::json!({
            "ui_diff": watch::diff(before, &after),
            "code": code,
            "code_truncated": truncated,
            "state": state,
            "logs": logs,
            "exception": crash,
        });
        self.last = Some(effects.clone());
        self.last_logs = effects["logs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        effects
    }
    fn remember(
        &mut self,
        tool: &str,
        arguments: serde_json::Value,
        effects: serde_json::Value,
        crash: Option<String>,
    ) {
        if !self.watch.on {
            return;
        }
        self.steps.push(Step {
            tool: tool.into(),
            arguments,
            effects,
            crash,
        });
        if self.steps.len() % 8 == 0 || catalog_step(tool) || tool == "snapshot_restore" {
            self.shots.push((self.steps.len(), self.shot()));
        }
    }
    fn shot(&self) -> Shot {
        let (app, caller) = match &self.running {
            Some(r) => {
                let (app, caller) = clone_activities(&r.session.app, &r.session.caller);
                (Some(app), caller)
            }
            None => (None, None),
        };
        Shot {
            package: self.running.as_ref().map(|r| r.package.clone()),
            path: self.running.as_ref().map(|r| r.path.clone()),
            home: self.home,
            focus: self.running.as_ref().and_then(|r| r.session.focus),
            clock: self.running.as_ref().map(|r| r.session.clock).unwrap_or(0),
            app,
            caller,
            ids: self
                .running
                .as_ref()
                .map(|r| r.ids.clone())
                .unwrap_or_default(),
            radio: crate::radio::cursor(),
        }
    }
    fn restore(&mut self, shot: &Shot) -> Result<(), Failure> {
        self.home = shot.home;
        crate::radio::restore(shot.radio);
        let Some(path) = &shot.path else {
            self.running = None;
            return Ok(());
        };
        let Some(entry) = read(path) else {
            return refuse("The saved APK is no longer readable.");
        };
        if shot.package.as_deref() != Some(entry.listing.package.as_str()) {
            return refuse("The saved APK no longer matches its package.");
        }
        let mut session = open_with(
            self.getter.clone(),
            path,
            false,
            watch::Watch::start(self.watch.on, self.watch.deterministic, self.watch.seed),
        )
        .ok_or_else(|| Failure::Refused("Could not reopen the app for rewind".into()))?;
        if let Some(app) = &shot.app {
            (session.app, session.caller) = clone_activities(app, &shot.caller);
            // Reopening loads the initial page, not necessarily the saved page.
            if session.app.pager.is_some() {
                session.images = load_images(&session.app, &mut session.archive)
                    .ok_or_else(|| Failure::Refused("Could not reload saved page images".into()))?;
            }
        }
        session.focus = shot.focus;
        session.clock = shot.clock;
        session.displayed = None;
        session
            .redraw()
            .ok_or_else(|| Failure::Refused("Could not redraw after rewind".into()))?;
        self.running = Some(Running {
            package: shot.package.clone().unwrap_or_default(),
            path: path.clone(),
            session,
            ids: shot.ids.clone(),
        });
        Ok(())
    }
    fn replay_one(
        &mut self,
        tool: &str,
        args: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<(), Failure> {
        use mcp::Phone;
        let num = |key: &str| args.get(key).and_then(|v| v.as_u64()).map(|n| n as usize);
        match tool {
            "launch_app" => {
                let package = args.get("package").and_then(|v| v.as_str()).unwrap_or("");
                Phone::launch(self, package)
            }
            "tap" => Phone::tap(self, num("x").unwrap_or(0), num("y").unwrap_or(0)).map(|_| ()),
            "type_text" => {
                let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
                Phone::type_text(self, text)
            }
            "press_key" => {
                let key = match args.get("key").and_then(|v| v.as_str()) {
                    Some("back") => Key::Back,
                    Some("home") => Key::Home,
                    Some("enter") => Key::Enter,
                    Some("backspace") => Key::Backspace,
                    _ => return refuse("key must be one of: back, home, enter, backspace"),
                };
                Phone::press(self, key)
            }
            "swipe" => Phone::swipe(
                self,
                [num("x1").unwrap_or(0), num("y1").unwrap_or(0)],
                [num("x2").unwrap_or(0), num("y2").unwrap_or(0)],
                num("duration_ms").unwrap_or(0) as u32,
            ),
            "scroll" => {
                let direction = args.get("direction").and_then(|v| v.as_str()).unwrap_or("");
                Phone::scroll(
                    self,
                    direction,
                    num("amount").unwrap_or(0),
                    [num("x").unwrap_or(180), num("y").unwrap_or(320)],
                )
                .map(|_| ())
            }
            "tap_element" => {
                let id = args.get("id").and_then(|v| v.as_str());
                let text = args.get("text").and_then(|v| v.as_str());
                Phone::tap_element(self, id, text).map(|_| ())
            }
            "stop_app" => Phone::stop_app(self).map(|_| ()),
            "reload" => {
                let keep = args
                    .get("keep_state")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                Phone::reload(self, keep).map(|_| ())
            }
            "install_apk" => {
                let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                Phone::install_apk(self, path).map(|_| ())
            }
            "uninstall_app" => {
                let package = args.get("package").and_then(|v| v.as_str()).unwrap_or("");
                Phone::uninstall_app(self, package).map(|_| ())
            }
            "long_press" => {
                let ms = num("duration_ms").unwrap_or(500) as u32;
                let at = if let Some(id) = args.get("id").and_then(|v| v.as_str()) {
                    let roots = Phone::views(self)?;
                    let mut hits = Vec::new();
                    for root in &roots {
                        collect_id(root, id, &mut hits);
                    }
                    let [view] = hits.as_slice() else {
                        return refuse("long_press id is missing or ambiguous");
                    };
                    let [x, y, w, h] = view.bounds;
                    [x + w / 2, y + h / 2]
                } else {
                    [num("x").unwrap_or(0), num("y").unwrap_or(0)]
                };
                Phone::long_press(self, at, ms).map(|_| ())
            }
            _ => refuse("That step cannot be replayed."),
        }
    }
    fn awake(&self) -> Result<(), Failure> {
        if self.stopped {
            refuse("The phone is stopped. Call phone_start.")
        } else {
            Ok(())
        }
    }
    fn stop_phone(&mut self) -> Result<serde_json::Value, Failure> {
        self.running = None;
        self.home = true;
        self.stopped = true;
        Ok(serde_json::json!({"stopped": true}))
    }
    fn status(&self) -> Result<serde_json::Value, Failure> {
        Ok(serde_json::json!({
            "engine": "lite",
            "ready": !self.stopped,
            "deterministic": self.watch.deterministic,
            "seed": self.watch.seed,
            "trace": self.watch.on,
            "foreground": self.foreground(),
            "rss_kib": rss_kib(),
        }))
    }
    fn reset_phone(&mut self) -> Result<serde_json::Value, Failure> {
        self.start_phone("lite", self.watch.deterministic, self.watch.seed)
    }
    fn snapshot_save(&mut self, name: &str) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        self.saved.insert(name.into(), self.shot());
        Ok(serde_json::json!({"name": name}))
    }
    fn snapshot_restore(&mut self, name: &str) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        let Some(shot) = self.saved.get(name).cloned() else {
            return refuse(format!("There is no snapshot {name}."));
        };
        let checkpoint = self.shot();
        if let Err(error) = self.restore(&shot) {
            let _ = self.restore(&checkpoint);
            return Err(error);
        }
        Ok(serde_json::json!({
            "name": name,
            "foreground": self.foreground(),
        }))
    }
    fn install_apk(&mut self, path: &str) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        if !self.source.is_dir() {
            return refuse("install_apk needs an apps directory.");
        }
        let src = Path::new(path);
        let Ok(meta) = std::fs::symlink_metadata(src) else {
            return refuse("That file is not a readable app.");
        };
        if !meta.file_type().is_file() {
            return refuse("install_apk needs a regular APK file.");
        }
        let Some(app) = read(src) else {
            return refuse("That file is not a readable app.");
        };
        let package = app.listing.package.clone();
        let existing = self
            .catalog()?
            .into_iter()
            .find(|entry| entry.listing.package == package);
        let dest = existing
            .as_ref()
            .map(|entry| entry.path.clone())
            .unwrap_or_else(|| self.source.join(format!("{package}.apk")));
        if let Ok(dest_meta) = std::fs::symlink_metadata(&dest) {
            if dest_meta.file_type().is_symlink() || !dest_meta.file_type().is_file() {
                return refuse("The catalog entry is not a regular file.");
            }
            if let Some(owner) = read(&dest) {
                if owner.listing.package != package {
                    return refuse("That catalog file belongs to another package.");
                }
            }
        }
        let same = match (src.canonicalize(), dest.canonicalize()) {
            (Ok(from), Ok(to)) => from == to,
            _ => false,
        };
        if !same {
            let stage = self.source.join(format!(".{package}.apk.part"));
            if std::fs::symlink_metadata(&stage)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                return refuse("The catalog staging file is a symlink.");
            }
            if std::fs::copy(src, &stage).is_err() {
                return refuse("Could not copy the APK.");
            }
            let Some(staged) = read(&stage) else {
                let _ = std::fs::remove_file(&stage);
                return refuse("The copied APK is not readable.");
            };
            if staged.listing.package != package {
                let _ = std::fs::remove_file(&stage);
                return refuse("The copied APK does not match its package.");
            }
            if std::fs::rename(&stage, &dest).is_err() {
                let _ = std::fs::remove_file(&stage);
                return refuse("Could not replace the catalog APK.");
            }
            if self
                .running
                .as_ref()
                .is_some_and(|running| running.package == package)
            {
                self.running = None;
                self.home = true;
            }
        }
        Ok(serde_json::json!({
            "package": package,
            "label": app.listing.label,
        }))
    }
    fn uninstall_app(&mut self, package: &str) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        if !self.source.is_dir() {
            return refuse("uninstall_app needs an apps directory.");
        }
        let Some(app) = self
            .catalog()?
            .into_iter()
            .find(|a| a.listing.package == package)
        else {
            return refuse(format!("There is no app {package}. Call list_apps."));
        };
        if self.running.as_ref().is_some_and(|r| r.package == package) {
            self.running = None;
            self.home = true;
        }
        if std::fs::remove_file(&app.path).is_err() {
            return refuse("Could not remove the APK.");
        }
        Ok(serde_json::json!({"package": package}))
    }
    fn note_location(&mut self) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let session = &mut running.session;
        let _ = session
            .app
            .note_location(&session.dexes, &mut session.archive);
        let _ = session.redraw();
    }
    fn stop_app(&mut self) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        self.running = None;
        self.home = true;
        Ok(serde_json::json!({"foreground": null}))
    }
    fn reload(&mut self, keep_state: bool) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        let Some(running) = self.running.as_ref() else {
            return refuse("No app is open. Call launch_app.");
        };
        let path = running.path.clone();
        let package = running.package.clone();
        let shot = keep_state.then(|| self.shot());
        let Some(app) = read(&path) else {
            return refuse("The open APK is no longer readable.");
        };
        if self.load(app).is_none() {
            return refuse(format!("{package} did not start."));
        }
        if let Some(shot) = shot {
            self.restore(&shot)?;
        }
        Ok(serde_json::json!({"foreground": self.foreground()}))
    }
    fn logs(&self) -> Result<serde_json::Value, Failure> {
        let exception = self
            .last
            .as_ref()
            .and_then(|e| e.get("exception"))
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let code = if let Some(running) = self.running.as_ref() {
            running.session.app.watch.code(true)
        } else {
            self.crash_code.clone()
        };
        Ok(serde_json::json!({
            "logs": self.last_logs,
            "code": code,
            "exception": exception,
        }))
    }
    fn find_view(&self, id: Option<&str>, text: Option<&str>) -> Result<View, Failure> {
        let roots = self.front()?.roots();
        let mut hits = Vec::new();
        for root in &roots {
            collect_match(root, id, text, &mut hits);
        }
        match hits.as_slice() {
            [view] => Ok(view.clone()),
            [] => refuse("No visible view matches."),
            _ => refuse("More than one view matches."),
        }
    }
    fn tap_element(
        &mut self,
        id: Option<&str>,
        text: Option<&str>,
    ) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        let view = self.find_view(id, text)?;
        let [x, y, w, h] = view.bounds;
        let target = Phone::tap(self, x + w / 2, y + h / 2)?;
        Ok(serde_json::json!({"target": target.as_ref().map(view_json)}))
    }
    fn wait_for(
        &mut self,
        id: Option<&str>,
        text: Option<&str>,
        timeout_ms: u64,
    ) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        let start = std::time::Instant::now();
        loop {
            if let Ok(view) = self.find_view(id, text) {
                return Ok(serde_json::json!({"view": view_json(&view)}));
            }
            if self.watch.deterministic || start.elapsed().as_millis() as u64 >= timeout_ms {
                return refuse("The view did not appear.");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    fn build_and_run(&mut self, project: &str) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        if !self.source.is_dir() {
            return refuse("build_and_run needs an apps directory.");
        }
        let dir = Path::new(project);
        let gradlew = dir.join("gradlew");
        if !gradlew.is_file() {
            return refuse("project must contain gradlew.");
        }
        let output = run_build(&gradlew, dir)?;
        if !output.0 {
            return refuse(output.1);
        }
        let Some(apk) = debug_apk(dir) else {
            return refuse("The build produced no debug APK.");
        };
        let installed = self.install_apk(apk.to_str().unwrap_or(""))?;
        let package = installed["package"].as_str().unwrap_or("").to_owned();
        if self
            .running
            .as_ref()
            .is_some_and(|running| running.package == package)
        {
            self.running = None;
            self.home = true;
        }
        Phone::launch(self, &package)?;
        Ok(serde_json::json!({
            "package": package,
            "foreground": self.foreground(),
        }))
    }
}
impl mcp::Phone for Device {
    fn apps(&self) -> Result<Vec<Listing>, Failure> {
        Ok(self.catalog()?.into_iter().map(|a| a.listing).collect())
    }
    fn launch(&mut self, package: &str) -> Result<(), Failure> {
        self.awake()?;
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
        self.awake()?;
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
        if session.app.widgets[field].text.chars().count() + text.chars().count() > FIELD {
            return refuse(format!("A text field holds at most {FIELD} characters"));
        }
        self.act(|s| {
            s.app.widgets.get_mut(field)?.text.push_str(text);
            s.redraw()
        })
    }
    fn press(&mut self, key: Key) -> Result<(), Failure> {
        self.awake()?;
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
    fn begin(&mut self) {
        self.screen_before = self.screen();
        Device::begin(self);
    }
    fn finish(&mut self, crash: Option<String>) -> Option<serde_json::Value> {
        if !self.watch.on {
            return None;
        }
        let before = std::mem::take(&mut self.screen_before);
        Some(Device::finish(self, &before, crash))
    }
    fn explain(&self) -> Result<serde_json::Value, Failure> {
        let Some(last) = &self.last else {
            return refuse("No action has been recorded.");
        };
        let mut full = last.clone();
        if let Some(running) = self.running.as_ref() {
            full["code"] = serde_json::json!(running.session.app.watch.code(true));
            full["code_truncated"] = false.into();
        } else if !self.crash_code.is_empty() {
            full["code"] = serde_json::json!(self.crash_code);
            full["code_truncated"] = false.into();
        }
        Ok(full)
    }
    fn timeline(&self) -> Result<serde_json::Value, Failure> {
        if !self.watch.on {
            return refuse("timeline needs tracing.");
        }
        let steps: Vec<_> = self
            .steps
            .iter()
            .enumerate()
            .map(|(i, step)| {
                serde_json::json!({
                    "step": i + 1,
                    "tool": step.tool,
                    "arguments": step.arguments,
                    "effects": step.effects,
                    "crash": step.crash,
                })
            })
            .collect();
        let branches: Vec<_> = self
            .branches
            .iter()
            .map(|branch| {
                branch
                    .iter()
                    .map(|step| serde_json::json!({"tool": step.tool, "arguments": step.arguments}))
                    .collect::<Vec<_>>()
            })
            .collect();
        Ok(serde_json::json!({"steps": steps, "branches": branches}))
    }
    fn rewind(&mut self, step: usize) -> Result<serde_json::Value, Failure> {
        self.awake()?;
        if !self.watch.deterministic {
            return refuse("rewind needs deterministic mode.");
        }
        if step > self.steps.len() {
            return refuse("step is past the end of the timeline.");
        }
        if self.steps[step..]
            .iter()
            .any(|item| catalog_step(&item.tool) || item.tool == "snapshot_restore")
        {
            return refuse(
                "rewind cannot cross an install, uninstall, build, or snapshot restore.",
            );
        }
        let checkpoint = self.shot();
        let found = self
            .shots
            .iter()
            .rev()
            .find(|(at, _)| *at <= step)
            .map(|(at, shot)| (*at, shot.clone()));
        let from = if let Some((at, shot)) = found {
            if self.restore(&shot).is_err() {
                let _ = self.restore(&checkpoint);
                return refuse("Could not restore the timeline snapshot.");
            }
            at
        } else {
            self.running = None;
            self.home = true;
            0
        };
        // The kept prefix is replayed from the snapshot so the restored state
        // matches the first visit, including the clock and the random stream.
        let replay: Vec<_> = self.steps[from..step]
            .iter()
            .filter(|item| !catalog_step(&item.tool) && item.tool != "snapshot_restore")
            .map(|s| (s.tool.clone(), s.arguments.clone()))
            .collect();
        self.replaying = true;
        for (tool, arguments) in replay {
            let args = arguments.as_object().cloned().unwrap_or_default();
            if self.replay_one(&tool, &args).is_err() {
                self.replaying = false;
                let _ = self.restore(&checkpoint);
                return refuse("Could not replay the timeline.");
            }
        }
        self.replaying = false;
        if step < self.steps.len() {
            self.branches.push(self.steps.split_off(step));
        }
        self.shots.retain(|(at, _)| *at <= step);
        Ok(serde_json::json!({
            "step": step,
            "foreground": self.foreground(),
        }))
    }
    fn rewind_to_crash(&mut self) -> Result<serde_json::Value, Failure> {
        let Some(at) = self.steps.iter().rposition(|s| s.crash.is_some()) else {
            return refuse("No crash has been recorded.");
        };
        let crash = self.steps[at].crash.clone();
        let effects = self.steps[at].effects.clone();
        let before = at; // step numbers are 1-based; index `at` is the crash, so rewind to `at` steps means state before it
        self.rewind(before)?;
        Ok(serde_json::json!({
            "step": before,
            "crash": crash,
            "effects": effects,
            "foreground": self.foreground(),
        }))
    }
    fn start_phone(
        &mut self,
        engine: &str,
        deterministic: bool,
        seed: u64,
    ) -> Result<serde_json::Value, Failure> {
        if engine == "vm" || engine == "auto" {
            return refuse("The VM engine is not available.");
        }
        if engine != "lite" {
            return refuse("engine must be lite, vm or auto.");
        }
        self.running = None;
        self.home = true;
        crate::radio::set_deterministic(deterministic);
        self.watch = watch::Watch::start(self.watch.on, deterministic, seed);
        self.stopped = false;
        self.saved.clear();
        self.steps.clear();
        self.branches.clear();
        self.shots.clear();
        self.last = None;
        self.last_logs.clear();
        self.crash_code.clear();
        self.crash_logs.clear();
        self.crash_state.clear();
        if self.source.is_file() {
            if let Some(app) = read(&self.source) {
                let _ = self.load(app);
            }
        }
        self.shots.push((0, self.shot()));
        Ok(serde_json::json!({
            "engine": "lite",
            "deterministic": deterministic,
            "seed": seed,
            "trace": self.watch.on,
        }))
    }
    fn record_step(&mut self, tool: &str, arguments: &serde_json::Map<String, serde_json::Value>) {
        if self.replaying || !self.watch.on {
            return;
        }
        let crash = self
            .last
            .as_ref()
            .and_then(|e| e.get("exception"))
            .and_then(|e| e.as_str())
            .map(str::to_owned);
        let effects = self.last.clone().unwrap_or(serde_json::Value::Null);
        self.remember(
            tool,
            serde_json::Value::Object(arguments.clone()),
            effects,
            crash,
        );
    }
    fn stop_phone(&mut self) -> Result<serde_json::Value, Failure> {
        Device::stop_phone(self)
    }
    fn status(&self) -> Result<serde_json::Value, Failure> {
        Device::status(self)
    }
    fn reset_phone(&mut self) -> Result<serde_json::Value, Failure> {
        Device::reset_phone(self)
    }
    fn snapshot_save(&mut self, name: &str) -> Result<serde_json::Value, Failure> {
        Device::snapshot_save(self, name)
    }
    fn snapshot_restore(&mut self, name: &str) -> Result<serde_json::Value, Failure> {
        Device::snapshot_restore(self, name)
    }
    fn install_apk(&mut self, path: &str) -> Result<serde_json::Value, Failure> {
        Device::install_apk(self, path)
    }
    fn uninstall_app(&mut self, package: &str) -> Result<serde_json::Value, Failure> {
        Device::uninstall_app(self, package)
    }
    fn note_location(&mut self) {
        Device::note_location(self);
    }
    fn stop_app(&mut self) -> Result<serde_json::Value, Failure> {
        Device::stop_app(self)
    }
    fn reload(&mut self, keep_state: bool) -> Result<serde_json::Value, Failure> {
        Device::reload(self, keep_state)
    }
    fn logs(&self) -> Result<serde_json::Value, Failure> {
        Device::logs(self)
    }
    fn tap_element(
        &mut self,
        id: Option<&str>,
        text: Option<&str>,
    ) -> Result<serde_json::Value, Failure> {
        Device::tap_element(self, id, text)
    }
    fn wait_for(
        &mut self,
        id: Option<&str>,
        text: Option<&str>,
        timeout_ms: u64,
    ) -> Result<serde_json::Value, Failure> {
        Device::wait_for(self, id, text, timeout_ms)
    }
    fn build_and_run(&mut self, project: &str) -> Result<serde_json::Value, Failure> {
        Device::build_and_run(self, project)
    }
}

fn view_json(view: &View) -> serde_json::Value {
    let [x, y, width, height] = view.bounds;
    serde_json::json!({
        "class": view.class,
        "id": view.id,
        "text": view.text,
        "bounds": {"x": x, "y": y, "width": width, "height": height},
        "clickable": view.clickable,
        "long_clickable": view.long_clickable,
        "scrollable": view.scrollable,
        "enabled": view.enabled,
        "focused": view.focused,
    })
}
fn collect_match(view: &View, id: Option<&str>, text: Option<&str>, out: &mut Vec<View>) {
    let id_ok = id.is_none_or(|want| view.id.as_deref() == Some(want));
    let text_ok = text.is_none_or(|want| view.text == want);
    if id_ok && text_ok && (id.is_some() || text.is_some()) {
        let mut copy = view.clone();
        copy.children.clear();
        out.push(copy);
    }
    for child in &view.children {
        collect_match(child, id, text, out);
    }
}
fn rss_kib() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    text.lines().find_map(|line| {
        line.strip_prefix("VmRSS:")
            .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
    })
}
fn catalog_step(tool: &str) -> bool {
    matches!(tool, "install_apk" | "uninstall_app" | "build_and_run")
}
fn debug_apk(project: &Path) -> Option<PathBuf> {
    let mut dirs = vec![
        project.join("app/build/outputs/apk/debug"),
        project.join("build/outputs/apk/debug"),
    ];
    if let Ok(entries) = std::fs::read_dir(project) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path.join("build/outputs/apk/debug"));
            }
        }
    }
    let mut found = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.file_type().is_file()
                || !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
            {
                continue;
            }
            if !found.iter().any(|seen| seen == &path) {
                found.push(path);
            }
        }
    }
    match found.as_slice() {
        [apk] => Some(apk.clone()),
        _ => None,
    }
}
fn run_build(gradlew: &Path, dir: &Path) -> Result<(bool, String), Failure> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(gradlew)
        .arg("assembleDebug")
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Failure::Refused("Could not start gradlew.".into()))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out = std::thread::spawn(move || read_cap(stdout, 64 * 1024));
    let err = std::thread::spawn(move || read_cap(stderr, 64 * 1024));
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > std::time::Duration::from_secs(120) => {
                let _ = child.kill();
                let _ = child.wait();
                return refuse("The build ran longer than 120 seconds.");
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => return refuse("Could not wait for the build."),
        }
    };
    let mut text = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    text.push_str(&String::from_utf8_lossy(&err.join().unwrap_or_default()));
    Ok((status.success(), text))
}
fn read_cap<R: std::io::Read>(file: Option<R>, cap: usize) -> Vec<u8> {
    let Some(mut file) = file else {
        return Vec::new();
    };
    let mut buf = Vec::new();
    let mut tmp = [0; 4096];
    while let Ok(n) = file.read(&mut tmp) {
        if n == 0 {
            break;
        }
        let room = cap.saturating_sub(buf.len());
        if room > 0 {
            buf.extend_from_slice(&tmp[..n.min(room)]);
        }
    }
    buf
}
