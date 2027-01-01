//! Window loop for the no-argument Agentfone launcher and the lite home screen.
use crate::launcher::{self, Engine};
use crate::library;
#[cfg(not(target_os = "macos"))]
use crate::screen::W;
use crate::screen::{Frame, H};
use crate::ui::{self, Phone};

pub enum Next {
    Quit,
    Vm,
}

pub fn run(force: Option<Engine>, skip_picker: bool) -> Option<Next> {
    let mut frame = Frame::new()?;
    let mut window = Host::open()?;
    let mut remember = launcher::remembered().is_some();
    let mut engine = if skip_picker {
        force.or_else(launcher::remembered)
    } else {
        force
    };
    let mut hover = None;
    loop {
        let chosen = match engine {
            Some(Engine::Vm) | Some(Engine::Auto) if launcher::vm_ready() => {
                return Some(Next::Vm);
            }
            Some(Engine::Vm) => {
                eprintln!("VM belum terpasang");
                engine = None;
                continue;
            }
            Some(Engine::Auto) | Some(Engine::Lite) => Engine::Lite,
            None => {
                launcher::paint_picker(&mut frame, hover, remember, launcher::tick())?;
                match window.next(&frame)? {
                    Input::Move(x, y) => {
                        hover = launcher::hit_picker(x, y);
                        continue;
                    }
                    Input::Tap(x, y) if launcher::hit_remember(x, y) => {
                        remember = !remember;
                        if !remember {
                            launcher::remember(None);
                        }
                        continue;
                    }
                    Input::Tap(x, y) => {
                        let Some(choice) = launcher::hit_picker(x, y) else {
                            continue;
                        };
                        if choice == Engine::Vm && !launcher::vm_ready() {
                            continue;
                        }
                        if remember {
                            launcher::remember(Some(choice));
                        }
                        engine = Some(choice);
                        continue;
                    }
                    Input::Key(_) => continue,
                    Input::Close => return Some(Next::Quit),
                }
            }
        };
        if chosen == Engine::Lite {
            match lite(&mut frame, &mut window)? {
                Lite::Switch => {
                    engine = None;
                    hover = None;
                }
                Lite::Quit => return Some(Next::Quit),
            }
        }
    }
}

enum Lite {
    Switch,
    Quit,
}

fn lite(frame: &mut Frame, window: &mut Host) -> Option<Lite> {
    let jar = launcher::framework();
    let getter = jar.as_deref().and_then(ui::getter);
    let mut note = if getter.is_none() {
        "framework.jar belum ada".to_owned()
    } else {
        String::new()
    };
    let mut apps = library::list();
    let mut phone: Option<Phone> = None;
    loop {
        if let Some(open) = phone.as_mut() {
            let mut pixels = open.pixels().to_vec();
            launcher::paint_switch(&mut pixels);
            frame.pixels.copy_from_slice(&pixels);
            frame.damage = Some([0, H]);
        } else {
            launcher::paint_home(frame, &apps, &note, launcher::tick())?;
        }
        match window.next(frame)? {
            Input::Move(_, _) => {}
            Input::Close => return Some(Lite::Quit),
            Input::Key(key) => {
                if let Some(open) = phone.as_mut() {
                    open.key(key)?;
                }
            }
            Input::Tap(x, y) if phone.is_some() && launcher::hit_switch_app(x, y) => {
                return Some(Lite::Switch);
            }
            Input::Tap(x, y) => {
                if let Some(open) = phone.as_mut() {
                    open.tap(x, y)?;
                    continue;
                }
                if launcher::hit_switch(x, y) {
                    return Some(Lite::Switch);
                }
                if let Some(index) = launcher::hit_app(apps.len(), x, y) {
                    let Some(getter) = getter.clone() else {
                        note = "framework.jar belum ada".into();
                        continue;
                    };
                    match ui::open_phone(getter, &apps[index].path) {
                        Some(open) => phone = Some(open),
                        None => note = "aplikasi ini belum didukung".into(),
                    }
                }
            }
        }
        if phone.is_none() {
            apps = library::list();
        }
    }
}

enum Input {
    Tap(usize, usize),
    Move(usize, usize),
    Key(usize),
    Close,
}

struct Host {
    #[cfg(not(target_os = "macos"))]
    window: crate::native::Window,
}

impl Host {
    fn open() -> Option<Self> {
        #[cfg(target_os = "macos")]
        {
            Some(Self {})
        }
        #[cfg(not(target_os = "macos"))]
        {
            Some(Self {
                window: crate::native::Window::open("Agentfone", W, H)?,
            })
        }
    }

    fn next(&mut self, frame: &Frame) -> Option<Input> {
        #[cfg(target_os = "macos")]
        {
            let (code, x, y) = ui::pump(frame)?;
            Some(match code {
                1 => Input::Tap(x, y),
                2 => Input::Key(x),
                3 => Input::Move(x, y),
                0 => Input::Close,
                _ => return None,
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            use crate::native::Event;
            Some(match self.window.next(&frame.pixels, frame.damage)? {
                Event::Tap(x, y) => Input::Tap(x, y),
                Event::Move(x, y) => Input::Move(x, y),
                Event::Key(key) => Input::Key(key),
                Event::Close => Input::Close,
            })
        }
    }
}

pub fn launch_vm() -> Option<()> {
    let bin = launcher::vm_binary()?;
    let apps = library::ensure()?;
    let status = std::process::Command::new(bin)
        .env("AGENTFONE_APPS", apps)
        .status()
        .ok()?;
    status.success().then_some(())
}
