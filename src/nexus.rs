//! Nexus testing client. Keys are held only for the lifetime of the app.
use super::*;
use std::process::Stdio;
static LOGIN:Mutex<Option<(String,bool)>>=Mutex::new(None);
const DOMAIN:&str="slimerancher";
const MAX:u64=128<<20;
fn call(url:&str,key:Option<&str>,body:Option<V>,limit:u64)->Result<Vec<u8>> {
    ensure!(url.starts_with("https://") && !url.contains(['"','\\','\n','\r','\0']),"Invalid download location");
    let mut cmd=Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/curl.exe"));
    cmd.creation_flags(0x08000000).args(["-q","--fail","--silent","--proto","=https","--max-time","120","--connect-timeout","15","--max-filesize",&limit.to_string(),"-H","Application-Name: EmberMods","-H",concat!("Application-Version: ",env!("CARGO_PKG_VERSION")),"-H","Accept: application/json"]);
    // Pass keys and signed URLs over stdin, never the process command line.
    let mut data=format!("url = \"{url}\"\n");
    if let Some(k)=key{
        ensure!(url.starts_with("https://api.nexusmods.com/") && !k.is_empty() && k.len()<1024 && k.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.=".contains(&b)),"Invalid API key");
        data.push_str(&format!("header = \"apikey: {k}\"\n"));
    }else if body.is_none(){cmd.arg("--location");}
    if let Some(v)=body{
        data.push_str(&format!("header = \"Content-Type: application/json\"\ndata = {}\n",serde_json::to_string(&v.to_string())?));
    }
    let mut child=cmd.args(["--config","-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(data.as_bytes())?;
    let mut bytes=Vec::new();
    child.stdout.take().unwrap().take(limit+1).read_to_end(&mut bytes)?;
    ensure!(child.wait()?.success() && bytes.len() as u64<=limit,"Nexus request failed. Check your connection, API key, account limits or file availability.");
    Ok(bytes)
}
fn gql(query:String)->Result<V>{
    let data:V=serde_json::from_slice(&call("https://api.nexusmods.com/v2/graphql",None,Some(json!({"query":query})),8<<20)?)?;
    ensure!(data["errors"].is_null()&&data["data"].is_object(),"Nexus catalog unavailable");
    Ok(data["data"].clone())
}
fn rest(route:&str,key:&str)->Result<V>{
    Ok(serde_json::from_slice(&call(&format!("https://api.nexusmods.com/v1/{route}"),Some(key),None,8<<20)?)?)
}
fn number(v:&V)->Result<u64>{v.as_u64().filter(|x|*x>0).context("Invalid Nexus ID")}
fn qualification(uri:&str,m:u64,f:u64)->Result<String>{
    let expected=format!("nxm://{DOMAIN}/mods/{m}/files/{f}?");
    let query=uri.strip_prefix(&expected).context("Wrong game or file in Nexus confirmation")?;
    let field=|key:&str|query.split('&').find_map(|p|p.strip_prefix(key)).context("Incomplete download authorization");
    let k=field("key=")?;
    let exp=field("expires=")?.parse::<u64>()?;
    ensure!(!k.is_empty()&&k.len()<512&&k.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.%=".contains(&b)),"Invalid download authorization");
    Ok(format!("?key={k}&expires={exp}"))
}
pub fn api(root:&Path,op:&str,input:&V)->Result<V>{
    if op=="nxCatalog"{
        let offset=input["offset"].as_u64().filter(|i|*i<10000).context("Invalid offset")?;
        let q=r#"{mods(filter:{gameDomainName:[{value:"slimerancher",op:EQUALS}]},count:100,offset:OFFSET){totalCount nodes{modId name author summary pictureUrl version downloads updatedAt}}}"#;
        return Ok(gql(q.replace("OFFSET",&offset.to_string()))?["mods"].clone())
    }
    if op=="nxLogout"{*LOGIN.lock().unwrap()=None;return Ok(json!(true))}
    if op=="nxLogin"{
        let key=s(&input["apiKey"]).trim();
        let info=rest("users/validate.json",key)?;
        ensure!(info["user_id"].is_number()&&info["is_premium"].is_boolean(),"Nexus login failed");
        *LOGIN.lock().unwrap()=Some((key.into(),info["is_premium"]==true));
        return Ok(json!(info["is_premium"]))
    }
    if op=="nxAccount"{return Ok(json!(LOGIN.lock().unwrap().as_ref().map(|x|x.1)))}
    let m=number(&input["mod"])?;
    if op=="nxDetail"{
        let q="{mod(gameId:2754,modId:MOD){description modRequirements{nexusRequirements{nodes{modId modName notes}}}}}";
        return Ok(gql(q.replace("MOD",&m.to_string()))?["mod"].clone())
    }
    let (key,premium)=LOGIN.lock().unwrap().clone().context("Connect your Nexus Mods account first")?;
    let base=format!("games/{DOMAIN}/mods/{m}/files");
    if op=="nxFiles"{return Ok(rest(&format!("{base}.json"),&key)?["files"].clone())}
    ensure!(op=="nxDownload"&&m!=2,"Install SRML using its official installer");
    let f=number(&input["file"])?;
    let suffix=if premium{String::new()}else{qualification(s(&input["uri"]),m,f)?};
    let links=rest(&format!("{base}/{f}/download_link.json{suffix}"),&key)?;
    let url=s(&links[0]["URI"]);
    let bytes=call(url,None,None,MAX)?;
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
    fn nxm_scope(){
        let link="nxm://slimerancher/mods/100/files/50?key=abc_def&expires=123&user_id=12";
        assert_eq!(qualification(link,100,50).unwrap(),"?key=abc_def&expires=123");
        assert!(qualification(link,100,51).is_err());
        assert!(qualification(&link.replace(DOMAIN,"slimerancher2"),100,50).is_err());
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

