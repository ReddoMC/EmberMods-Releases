use super::*;
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use zip::write::SimpleFileOptions;

// Only native discovery and the system folder picker can supply source paths.
static SOURCES: Mutex<Vec<(usize, PathBuf)>> = Mutex::new(Vec::new());

fn profile_data(dir: &Path) -> Result<(Vec<V>, Vec<String>)> {
    let path = dir.join("mods.yml");
    let info = fs::symlink_metadata(&path)?;
    ensure!(info.is_file() && info.len() <= 16_777_216, "Invalid mods.yml");
    let rows: Vec<V> = serde_yaml_ng::from_slice(&fs::read(path)?)?;
    ensure!(rows.len() <= 2048, "Too many mods");
    let mut mods = Vec::new();
    let mut skipped = Vec::new();
    for row in rows {
        let name = s(&row["name"]);
        let v = &row["versionNumber"];
        let version = if v.is_object() {
            let part = |k:&str| v[k].as_u64().map(|n| n.to_string()).unwrap_or_else(||s(&v[k]).to_string());
            format!("{}.{}.{}",part("major"),part("minor"),part("patch"))
        } else { s(v).to_owned() };
        let full = format!("{name}-{version}");
        if row["onlineSource"] == false || package(&full).is_err()
            || version.split('.').count()!=3 || !version.split('.').all(|n| n.parse::<u32>().is_ok()) {
            skipped.push(name.to_owned());
            continue;
        }
        mods.push(json!({"full":full,"enabled":row["enabled"]!=false}));
    }
    Ok((mods, skipped))
}

fn scan(base:&Path, label:&str, games:&V, sources:&mut Vec<(usize,PathBuf)>, rows:&mut Vec<V>) -> Result<()> {
    let folders:Vec<String> = serde_json::from_str(include_str!("migration-folders.json"))?;
    for (id,folder) in folders.iter().enumerate() {
        let game = &games[id];
        let server = s(&game["name"]).ends_with(" Dedicated Server");
        let name = if server {format!("{folder}Server")} else {folder.clone()};
        let mut dirs=vec![base.join(&name).join("profiles")];
        if base.file_name().is_some_and(|x| x.eq_ignore_ascii_case(&name)) { dirs.push(base.join("profiles")); }
        if base.file_name().is_some_and(|x| x.eq_ignore_ascii_case("profiles"))
            && base.parent().and_then(Path::file_name).is_some_and(|x| x.eq_ignore_ascii_case(&name)) { dirs.push(base.to_owned()); }
        for directory in dirs {
            let Ok(entries)=fs::read_dir(directory) else {continue};
            for entry in entries.flatten() {
                let path=entry.path();
                if !entry.file_type()?.is_dir() || !path.join("mods.yml").is_file() {continue}
                let Ok(real)=path.canonicalize() else {continue};
                if !real.starts_with(base) || sources.iter().any(|(_,p)| p==&real) {continue}
                let mut row=json!({"id":id,"index":sources.len(),"source":label,"name":entry.file_name().to_string_lossy()});
                match profile_data(&real) {
                    Ok((mods,skipped)) => {row["count"]=json!(mods.len());row["skipped"]=json!(skipped);}
                    Err(e)=>row["error"]=json!(e.to_string()),
                }
                sources.push((id,real));
                rows.push(row);
            }
        }
    }
    Ok(())
}

pub fn discover(games:&V, pick:bool)->Result<V> {
    let mut roots=vec![];
    if pick {
        let Some(dir)=rfd::FileDialog::new().set_title("Choose the manager data folder or game profiles folder").pick_folder() else {return Ok(V::Null)};
        roots.push((dir,"Custom folder"));
    } else {
        for key in ["APPDATA","LOCALAPPDATA"] {
            if let Some(dir)=env::var_os(key) {
                for (folder,label) in [("r2modmanPlus-local","r2modman"),("Thunderstore Mod Manager","Thunderstore"),("Thunderstore Mod Manager-local","Thunderstore")] {
                    roots.push((PathBuf::from(&dir).join(folder),label));
                }
            }
        }
    }
    let mut sources=vec![];
    let mut rows=vec![];
    for (path,label) in roots {
        for dir in [path.clone(),path.join("DataFolder")] {
            if let Ok(base)=dir.canonicalize() {scan(&base,label,games,&mut sources,&mut rows)?;}
        }
    }
    *SOURCES.lock().unwrap()=sources;
    Ok(json!(rows))
}

fn archive(dir:&Path,g:&V,configs:bool)->Result<Vec<u8>> {
    let (mods,_) = profile_data(dir)?;
    let manifest=json!({"format":"EmberMods/1","profile":dir.file_name().unwrap().to_string_lossy(),"game":g["url"],"title":g["name"],"mods":mods});
    let mut zip=zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options=SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("profile.json",options)?;
    zip.write_all(&serde_json::to_vec(&manifest)?)?;
    let base=dir.join(loaders::config(s(&g["loader"])));
    if configs && base.is_dir() {
        ensure!(base.canonicalize()?.starts_with(dir.canonicalize()?), "Configuration folder points outside profile");
        let files=profiles::list(&base)?;
        ensure!(files.len()<=512,"Too many configs. Try without configs.");
        let mut total=0;
        for file in files {
            let src=profiles::checked(&base,&file)?;
            total+=src.metadata()?.len();
            ensure!(total<=16*1024*1024,"Config limit exceeded. Try without configs.");
            zip.start_file(format!("config/{file}"), options)?;
            zip.write_all(&fs::read(src)?)?;
        }
    }
    Ok(zip.finish()?.into_inner())
}

pub fn preview(g:&V, input:&V)->Result<V>{
    let sources=SOURCES.lock().unwrap();
    let (id,dir)=sources.get(input["index"].as_u64().context("Select a profile")? as usize).context("Scan again")?;
    ensure!(g["id"]==*id && dir.canonicalize()?==*dir,"Profile changed. Scan again.");
    profiles::preview_bytes(archive(dir,g,input["configs"]==true)?,g)
}

// Read only ZIP central directories. No extraction or loading DLLs.
pub fn inspect(cache:&Path, mods:&V)->Result<V>{
    let mut dlls:BTreeMap<String,Vec<String>>=BTreeMap::new();
    let mut missing=Vec::new();
    let mut broken=Vec::new();
    for (key,m) in mods.as_object().context("Missing mods")? {
        if m["off"]==true {continue}
        let full=s(&m["full"]);
        let (owner,name,_)=package(full)?;
        ensure!(*key==format!("{owner}-{name}"),"Package mismatch");
        let path=cache.join(format!("{full}.zip"));
        if !path.is_file(){missing.push(key);continue}
        let Ok(zip)=zip::ZipArchive::new(fs::File::open(path)?) else {broken.push(key);continue};
        let mut seen=HashSet::new();
        for path in zip.file_names() {
            let file=path.rsplit(['/','\\']).next().unwrap_or("").to_lowercase();
            if file.ends_with(".dll") && seen.insert(file.clone()) {
                dlls.entry(file).or_default().push(key.clone());
            }
        }
    }
    dlls.retain(|_,keys|keys.len()>1);
    Ok(json!({"missing":missing,"broken":broken,"dlls":dlls}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_and_inspect() -> Result<()> {
        let root=crate::tests::scratch().canonicalize()?;
        let games:V=serde_json::from_str(GAMES)?;
        let folders:Vec<String>=serde_json::from_str(include_str!("migration-folders.json"))?;
        assert_eq!(folders.len(),games.as_array().unwrap().len());
        let source=root.join(&folders[190]).join("profiles/Friends");
        fs::create_dir_all(source.join("BepInEx/config"))?;
        fs::write(source.join("mods.yml"),"- name: Team-Example\n  versionNumber: {major: 1, minor: 2, patch: 3}\n  enabled: false\n  onlineSource: true\n- name: Local-Other\n  onlineSource: false\n")?;
        fs::write(source.join("BepInEx/config/a.cfg"),"ok")?;
        let mut rows=vec![];
        scan(&root,"Test",&games,&mut vec![],&mut rows)?;
        assert_eq!(rows.len(),1);
        assert_eq!(rows[0]["skipped"][0],"Local-Other");
        let mut z=zip::ZipArchive::new(Cursor::new(archive(&source,&games[190],true)?))?;
        let p:V=serde_json::from_reader(z.by_name("profile.json")?)?;
        assert_eq!(p["mods"][0]["full"],"Team-Example-1.2.3");
        assert_eq!(p["mods"][0]["enabled"],false);
        assert!(z.by_name("config/a.cfg").is_ok());
        let mut mods=json!({});
        for key in ["Team-A","Team-B","Team-C"] {
            let full=format!("{key}-1.0.0");
            mods[key]=json!({"full":full,"off":key=="Team-C"});
            let mut zip=zip::ZipWriter::new(fs::File::create(root.join(format!("{full}.zip")))?);
            zip.start_file("Plugin.dll",SimpleFileOptions::default())?;
            zip.finish()?;
        }
        assert_eq!(inspect(&root,&mods)?["dlls"]["plugin.dll"],json!(["Team-A","Team-B"]));
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
