//! Shared APK folder used by the lite home screen and the command line.
use crate::resources::{self, Resources, Value};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};
use zip::ZipArchive;

pub struct App {
    pub package: String,
    pub label: String,
    pub path: PathBuf,
    pub icon: Option<Vec<u8>>,
}

pub fn dir() -> PathBuf {
    crate::launcher::data_dir().join("apps")
}

pub fn ensure() -> Option<PathBuf> {
    let dir = dir();
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

pub fn install(apk: &Path) -> Option<PathBuf> {
    let name = apk.file_name()?.to_str()?;
    if !name.ends_with(".apk") || !apk.is_file() {
        return None;
    }
    // Reject files that are not packages before they enter the library.
    read(apk)?;
    let dest = ensure()?.join(name);
    fs::copy(apk, &dest).ok()?;
    Some(dest)
}

pub fn remove(path: &Path) -> Option<()> {
    fs::remove_file(path).ok()
}

pub fn list() -> Vec<App> {
    let Ok(entries) = fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut apps: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("apk"))
        .filter_map(|p| read(&p))
        .collect();
    apps.sort_by(|a, b| a.label.cmp(&b.label).then(a.package.cmp(&b.package)));
    apps
}

pub fn read(path: &Path) -> Option<App> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > 32 << 20 {
        return None;
    }
    let mut zip = ZipArchive::new(file).ok()?;
    let manifest = resources::xml(&entry(&mut zip, "AndroidManifest.xml")?)?;
    let package = text_attr(&manifest, "package")?.to_owned();
    let application = manifest.children.iter().find(|n| n.name == "application")?;
    let res = Resources::parse(&entry(&mut zip, "resources.arsc")?);
    let label = label_of(application, res.as_ref()).unwrap_or_else(|| package.clone());
    let icon = res
        .as_ref()
        .and_then(|res| icon_png(&mut zip, application, res));
    Some(App {
        package,
        label,
        path: path.into(),
        icon,
    })
}

fn text_attr<'a>(node: &'a resources::Node, key: &str) -> Option<&'a str> {
    match node.attrs.get(key)? {
        Value::Text(s) => Some(s),
        _ => None,
    }
}

fn label_of(application: &resources::Node, res: Option<&Resources>) -> Option<String> {
    match application.attrs.get("label")? {
        Value::Text(s) => Some(s.clone()),
        Value::Ref(id) => Some(res?.string(*id)?.to_owned()),
        _ => None,
    }
}

fn icon_png(
    zip: &mut ZipArchive<File>,
    application: &resources::Node,
    res: &Resources,
) -> Option<Vec<u8>> {
    let id = match application.attrs.get("icon")? {
        Value::Ref(id) => *id,
        _ => return None,
    };
    png_for(zip, res, id, 0)
}

fn png_for(zip: &mut ZipArchive<File>, res: &Resources, id: u32, depth: u8) -> Option<Vec<u8>> {
    if depth > 4 {
        return None;
    }
    let path = res.string(id)?;
    if path.ends_with(".png") {
        return entry(zip, path);
    }
    if !path.ends_with(".xml") {
        return None;
    }
    let xml = resources::xml(&entry(zip, path)?)?;
    let child = xml
        .children
        .iter()
        .find(|n| n.name == "foreground")
        .or_else(|| xml.children.iter().find(|n| n.name == "background"))?;
    let next = match child.attrs.get("drawable")? {
        Value::Ref(id) => *id,
        _ => return None,
    };
    png_for(zip, res, next, depth + 1)
}

fn entry(zip: &mut ZipArchive<File>, name: &str) -> Option<Vec<u8>> {
    let file = zip.by_name(name).ok()?;
    let size = file.size();
    if size > 4 << 20 {
        return None;
    }
    let mut data = Vec::with_capacity(size as usize);
    file.take(size + 1).read_to_end(&mut data).ok()?;
    (data.len() == size as usize).then_some(data)
}
