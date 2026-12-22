//! Public metadata and user-confirmed website downloads for the Slime Rancher beta.
use super::*;
use std::process::Stdio;
const MAX:u64=128<<20;
fn call(url:&str,body:V,limit:u64)->Result<Vec<u8>> {
    ensure!(url.starts_with("https://") && !url.contains(['"','\\','\n','\r','\0']),"Invalid download location");
    let mut cmd=Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/curl.exe"));
    cmd.creation_flags(0x08000000).args(["-q","--fail","--silent","--proto","=https","--max-time","120","--connect-timeout","15","--max-filesize",&limit.to_string(),"-H","Application-Name: EmberMods","-H",concat!("Application-Version: ",env!("CARGO_PKG_VERSION")),"-H","Accept: application/json"]);
    let data=format!("url = \"{url}\"\nheader = \"Content-Type: application/json\"\ndata = {}\n",serde_json::to_string(&body.to_string())?);
    let mut child=cmd.args(["--config","-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(data.as_bytes())?;
    let mut bytes=Vec::new();
    child.stdout.take().unwrap().take(limit+1).read_to_end(&mut bytes)?;
    ensure!(child.wait()?.success() && bytes.len() as u64<=limit,"Nexus request failed. Check your connection, rate limits or file availability.");
    Ok(bytes)
}
fn gql(query:String)->Result<V>{
    let data:V=serde_json::from_slice(&call("https://api.nexusmods.com/v2/graphql",json!({"query":query}),8<<20)?)?;
    ensure!(data["errors"].is_null()&&data["data"].is_object(),"Nexus catalog unavailable");
    Ok(data["data"].clone())
}
fn number(v:&V)->Result<u64>{v.as_u64().filter(|x|*x>0).context("Invalid Nexus ID")}
pub fn site(url:&str)->bool{
    url.strip_prefix("https://").and_then(|u|u.split('/').next()).is_some_and(|host|{
        !host.contains(['@',':','\\']) && (host=="nexusmods.com"||host.ends_with(".nexusmods.com"))
    })
}
pub fn incoming(root:&Path,m:u64,f:u64)->Result<PathBuf>{
    let dir=root.join("Downloads");
    fs::create_dir_all(&dir)?;
    Ok(dir.join(format!("pending-nexus-{m}-{f}.zip")))
}
fn files(m:u64)->Result<V>{
    let q="{modFiles(gameId:2754,modId:MOD){fileId name version categoryId sizeInBytes}}";
    Ok(gql(q.replace("MOD",&m.to_string()))?["modFiles"].clone())
}
pub fn api(root:&Path,op:&str,input:&V)->Result<V>{
    if op=="nxCatalog"{
        let offset=input["offset"].as_u64().filter(|i|*i<10000).context("Invalid offset")?;
        let q=r#"{mods(filter:{gameDomainName:[{value:"slimerancher",op:EQUALS}]},count:100,offset:OFFSET){totalCount nodes{modId name author summary pictureUrl version downloads updatedAt}}}"#;
        return Ok(gql(q.replace("OFFSET",&offset.to_string()))?["mods"].clone())
    }
    let m=number(&input["mod"])?;
    if op=="nxDetail"{
        let q="{mod(gameId:2754,modId:MOD){description modRequirements{nexusRequirements{nodes{modId modName notes}}}}}";
        return Ok(gql(q.replace("MOD",&m.to_string()))?["mod"].clone())
    }
    if op=="nxFiles"{return files(m)}
    ensure!(matches!(op,"nxDownload"|"nxPick")&&m!=2,"Install SRML using its official installer");
    let f=number(&input["file"])?;
    let selection=files(m)?;
    let chosen=selection.as_array().context("Missing files")?.iter().find(|x|x["fileId"]==f).context("This file is no longer available")?;
    let size=s(&chosen["sizeInBytes"]).parse::<u64>()?;
    ensure!((1..=MAX).contains(&size),"Select a ZIP up to 128 MiB");
    let incoming=incoming(root,m,f)?;
    let source=if op=="nxPick"{
        let Some(p)=rfd::FileDialog::new().add_filter("Downloaded SRML ZIP",&["zip"]).pick_file() else{return Ok(json!(false))};
        p
    }else{incoming.clone()};
    let meta=source.symlink_metadata()?;
    ensure!(meta.is_file()&&meta.len()==size,"File size does not match the selected Nexus release. Check your file choice.");
    let mut bytes=Vec::new();
    fs::File::open(&source)?.take(MAX+1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64==size,"Archive changed during download");
    let _guard=LOCK.lock().unwrap();
    let dir=root.join("Downloads");
    fs::create_dir_all(&dir)?;
    let stage=root.join("_nexus-check");
    if stage.exists(){fs::remove_dir_all(&stage)?;}
    fs::create_dir(&stage)?;
    let checked=unpack(&bytes,&stage);
    fs::remove_dir_all(stage)?;
    checked?;
    save(&dir.join(format!("nexus-{m}-{f}.zip")),&bytes)?;
    if op=="nxDownload"{let _=fs::remove_file(incoming);}
    Ok(json!(true))
}

pub fn config()->Result<PathBuf>{
    Ok(PathBuf::from(env::var("USERPROFILE")?).join("AppData/LocalLow/Monomi Park/Slime Rancher/SRML/Config"))
}
pub fn ready(dir:&Path)->bool{
    dir.join("SlimeRancher_Data/Managed/SRML.dll").is_file()
}
fn unpack(bytes:&[u8],dest:&Path)->Result<()> {
    let mut zip=zip::ZipArchive::new(Cursor::new(bytes)).context("Choose a ZIP containing an SRML mod. Installers and other archive formats aren't supported.")?;
    ensure!(zip.len()<=4096,"Too many files");
    let mut left=MAX*2;
    let mut dll=false;
    for i in 0..zip.len(){
        let mut file=zip.by_index(i)?;
        ensure!(file.enclosed_name().is_some() && !file.is_symlink(),"Unsafe archive entry");
        if file.is_dir(){continue}
        let name=file.name().replace('\\',"/");
        ensure!(name.len()<400&&name.split('/').all(valid),"Unsupported path in archive");
        let lower=name.to_ascii_lowercase();
        ensure!(!lower.ends_with(".exe")&&!lower.ends_with(".bat")&&!lower.ends_with(".cmd")&&!lower.ends_with(".ps1")&&!lower.contains("slimerancher_data/")&&!lower.contains("bepinex/")&&!lower.ends_with("srml.dll"),"This is not a standalone SRML mod ZIP");
        dll|=lower.ends_with(".dll");
        let path=dest.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        ensure!(file.size()<=left,"Archive too large");
        let written=std::io::copy(&mut file.by_ref().take(left+1),&mut fs::File::create_new(path)?)?;
        ensure!(written<=left && written==file.size(),"Invalid file size");
        left-=written;
    }
    ensure!(dll,"No SRML mod DLL in this ZIP");
    Ok(())
}
pub fn prepare(profile:&Path,cache:&Path,mods:&V)->Result<PathBuf>{
    let stage=profile.join("srml-stage");
    if stage.exists(){fs::remove_dir_all(&stage)?;}
    fs::create_dir_all(stage.join("SRML/Mods"))?;
    for (key,m) in mods.as_object().context("Missing profile")? {
        if m["off"]==true {continue}
        let id=number(&m["modId"])?;
        let file=number(&m["fileId"])?;
        ensure!(key==&format!("nexus-{id}"),"Invalid Nexus package");
        for dep in m["requires"].as_array().into_iter().flatten(){
            let other=&mods[s(dep)];
            ensure!(other.is_object()&&other["off"]!=true,"Missing or disabled dependency for {}",s(&m["name"]));
        }
        let bytes=fs::read(cache.join(format!("nexus-{id}-{file}.zip"))).context("Missing mod ZIP. Download it again from the mod details.")?;
        unpack(&bytes,&stage.join("SRML/Mods").join(key))?;
    }
    Ok(stage)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn site_scope(){
        assert!(site("https://www.nexusmods.com/slimerancher"));
        assert!(site("https://users.nexusmods.com/login"));
        assert!(!site("https://nexusmods.com.bad.example/"));
        assert!(!site("https://bad.example@www.nexusmods.com/"));
    }
    #[test]
    fn srml_profile()->Result<()>{
        let root=crate::tests::scratch();
        let dir=root.join("game");
        fs::create_dir_all(&dir)?;
        let p=root.join("profile");
        let g=json!({"loader":"srml"});
        let mut mods=json!({"nexus-3":{"modId":3,"fileId":4}});
        fs::write(root.join("nexus-3-4.zip"),crate::tests::fixture("Mod/Example.dll"))?;
        let stage=prepare(&p,&root,&mods)?;
        loaders::deploy(&g,&p,&dir,Some(&stage),false)?;
        let installed=dir.join("SRML/Mods/nexus-3/Mod/Example.dll");
        assert!(installed.exists());
        mods["nexus-3"]["off"]=json!(true);
        let stage=prepare(&p,&root,&mods)?;
        loaders::deploy(&g,&p,&dir,Some(&stage),false)?;
        assert!(!installed.exists());
        assert!(unpack(&crate::tests::fixture("../evil.dll"),&stage).is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
