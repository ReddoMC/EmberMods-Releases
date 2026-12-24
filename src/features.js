// Launch state belongs to a game, not its selected profile or current tab.
const gameControlStates=new Map()
function gameControl(id){
 if(!gameControlStates.has(id))gameControlStates.set(id,{phase:'idle',mode:true,tokens:[],folder:'',preparing:false,deadline:0,revision:0,query:null,lastPoll:0,error:''})
 return gameControlStates.get(id)
}
function renderGameControls(){
 if(!g||!$('launch')||!$('plain'))return
 const c=gameControl(g.id),working=c.phase==='launching'||c.phase==='stopping'
 for(const modded of [false,true]){
  const button=$(modded?'launch':'plain'),selected=c.mode===modded,active=c.phase!=='idle'&&selected
  button.disabled=c.phase!=='idle'&&(!selected||working||c.preparing)
  button.setAttribute('aria-busy',String(active&&working))
  button.classList.toggle('stopGame',active&&c.phase==='running')
  const label=active?c.phase:'idle'
  if(button.dataset.gameControl===label)continue
  button.dataset.gameControl=label
  button.innerHTML=active?(working?'<span class="launchSpinner" aria-hidden="true"></span> '+(c.phase==='stopping'?'Stopping':'Launching'):'<svg class="stopGameIcon" viewBox="0 0 16 16" aria-hidden="true"><rect x="3" y="3" width="10" height="10" rx="1"/></svg> Stop Game'):(modded?'▶ Play modded':'Play standard')
 }
}
function gameControlNote(id,text){if(g?.id===id)note(text,true)}
async function refreshGameControl(id,force=false){
 const c=gameControl(id)
 if(c.query){if(!force)return c.query;await c.query.catch(()=>{})}
 if(c.query)return c.query
 const revision=c.revision,folder=(c.phase==='idle'?state[id]?.folder||c.folder:c.folder||state[id]?.folder)||''
 const task=(async()=>{
  try{
   const live=await api('gameStatus',{id,folder})
   if(revision!==c.revision)return live
   c.error='';c.lastPoll=Date.now();c.folder=live.folder;c.tokens=live.tokens
   if(live.tokens.length){
    if(c.phase==='stopping'){
     if(Date.now()>c.deadline){c.phase='running';gameControlNote(id,'The game is still running. Save or close any in-game exit prompts, then try Stop Game again.')}
    }else if(!c.preparing)c.phase='running'
   }else if(c.phase==='running'||c.phase==='stopping'){
    const stopped=c.phase==='stopping';c.phase='idle'
    if(stopped)gameControlNote(id,'Game stopped')
   }else if(c.phase==='launching'&&!c.preparing){
    if(!live.folder){c.phase='idle';gameControlNote(id,'Launch requested. Choose the game folder in Settings to detect when it starts and use Stop Game.')}
    else if(Date.now()>c.deadline){c.phase='idle';gameControlNote(id,'The game has not appeared yet. Check the launcher or launch options before trying again.')}
   }
   if(g?.id===id)renderGameControls()
   return live
  }catch(error){
   if(revision===c.revision){
    c.lastPoll=Date.now()
    if(!c.preparing&&(c.phase==='launching'||c.phase==='stopping'))c.phase=c.tokens.length?'running':'idle'
    if(c.error!==error.message){c.error=error.message;gameControlNote(id,'Could not check the game: '+error.message)}
    if(g?.id===id)renderGameControls()
   }
   throw error
  }
 })()
 c.query=task
 try{return await task}finally{if(c.query===task)c.query=null}
}
function pollGameControls(){
 const ids=new Set([...gameControlStates].filter(([,c])=>['launching','stopping'].includes(c.phase)&&!c.preparing).map(([id])=>id))
 if(g&&!document.hidden&&effectsState.focused)ids.add(g.id)
 for(const id of ids){const c=gameControl(id);if(!c.preparing&&!c.query&&Date.now()-c.lastPoll>=(c.phase==='idle'?10000:1500))refreshGameControl(id).catch(()=>{})}
}
async function gameButton(modded){
 const c=gameControl(g.id)
 if(c.phase==='running')return stopGame()
 if(c.phase!=='idle')return
 return launch(modded)
}
async function stopGame(){
 const id=g.id,c=gameControl(id)
 c.revision++
 const live=await refreshGameControl(id,true)
 if(!live.tokens.length){renderGameControls();return}
 c.phase='stopping';c.deadline=Date.now()+15000;renderGameControls()
 try{
  await api('closeGame',{id,folder:live.folder,tokens:live.tokens})
  await refreshGameControl(id,true)
 }catch(error){
  await refreshGameControl(id,true).catch(()=>{})
  if(c.phase==='stopping')c.phase=c.tokens.length?'running':'idle'
  renderGameControls();throw error
 }
}
document.addEventListener('visibilitychange',()=>{if(!document.hidden)pollGameControls()})
window.addEventListener('ember-window-state',event=>{if(event.detail?.focused)pollGameControls()})

async function matchImportedCatalog(preview){
 note('Checking imported mods on Thunderstore…',true)
 for(let i=0;i<100&&catalogLoading;i++)await new Promise(resolve=>setTimeout(resolve,100))
 for(const mod of preview.mods){
  const source=String(mod.sourceName||'').toLowerCase(),name=mod.name.toLowerCase()
  let candidates=records.filter(x=>!loaders.has(x.key)&&(x.name.toLowerCase()===name||x.key.toLowerCase()===source||source.startsWith(x.key.toLowerCase()+'-')))
  const owned=candidates.filter(x=>x.owner.toLowerCase()===mod.owner.toLowerCase())
  if(owned.length)candidates=owned
  if(candidates.length!==1)continue
  const candidate=candidates[0]
  let version=mod.version==='Unknown'?'':String(mod.version).replace(/^v(?=\d)/,'')
  const sourceVersion=source.startsWith(candidate.key.toLowerCase()+'-')?source.slice(candidate.key.length+1):''
  if(!version&&/^\d+\.\d+\.\d+$/.test(sourceVersion))version=sourceVersion
  try{
   const versions=version&&candidate.history&&candidate.versions[0][0]!==version?await historyFor(candidate):candidate.versions
   const release=versions.find(v=>!version||v[0]===version)
   if(!release)continue
   const full=candidate.key+'-'+release[0]
   note('Verifying Thunderstore package · '+candidate.name,true)
   await api('download',{full})
   if(await api('matchCustomMod',{token:preview.token,key:mod.key,full}))mod.thunderstore={key:candidate.key,version:release[0],name:candidate.name,owner:candidate.owner,icon:candidate.icon}
  }catch{mod.catalogCheckFailed=true}
 }
 note('')
}
async function importCustomMods(source='folder'){
 if(!g||tab!=='My mods')throw Error('Open a game’s My mods tab before dropping files.')
 if(source==='folder'&&!await ask('Import custom mod','Select a folder containing all the files for the mod you want to add. If you downloaded a ZIP, extract it first, then select the extracted mod folder. Keep the mod’s subfolders intact.','Choose folder'))return
 const game=g.id,target=profile()
 note('Reading custom mod files…',true)
 const preview=await api('previewCustomMods',{source})
 note('')
 if(!preview)return
 await matchImportedCatalog(preview)
 if(g.id!==game||profile()!==target)throw Error('The active profile changed. Choose the files again.')
 openSheet(source==='folder'?'Import custom mod':'Import custom mods',g.name+' / '+target,
  '<p>These mods will be added to this profile for the next modded launch. Verified Thunderstore matches use the catalog package and normal dependency/update handling. Unmatched or modified files stay local with an Imported tag.</p><div class="importPackages">'+preview.mods.map(m=>{
   const match=m.thunderstore,view=match||m
   return '<article class="importPackage"><img alt="" src="'+esc(view.icon)+'"><div class="grow"><strong>'+esc(view.name)+'</strong> <span class="importedTag">'+(match?'Thunderstore':'Imported')+'</span><small>'+esc(view.owner)+' · '+esc(view.version)+' · '+bytesLabel(m.size)+'</small><p>'+esc(m.description)+'</p>'+(match?'<small>Verified matching files · installs the Thunderstore version.</small>':(m.deps.length?'<small>Required: '+esc(m.deps.join(', '))+'</small>':'')+(m.catalogCheckFailed?'<small>Could not verify a Thunderstore match. The local files will be imported.</small>':'')+(mods()[m.key]?'<small>Already in this profile; its enabled state will be kept.</small>':''))+'</div></article>'
  }).join('')+'</div>',
  '<button id="commitCustomMods" class="primary">Add to profile</button>')
 $('commitCustomMods').onclick=submitSheet(async()=>{
  for(const mod of preview.mods)if(mod.thunderstore&&!await install(mod.thunderstore.key,mod.thunderstore.version,false))return
  const result=await api('commitCustomMods',{token:preview.token,expectedMods:JSON.parse(JSON.stringify(mods())),profile:target})
  state=result.state;sheet.close();shell();note('Imported mods added to '+target+' · Changes apply on next modded launch')
 })
}
window.addEventListener('ember-mod-drop',()=>{
 if(busy||sheet.open){note('Finish the current action, then drop the mod files again.');return}
 if(!g||tab!=='My mods'||!$('importCustomMod')){note('Open a game’s My mods tab, then drop the mod files there.');return}
 run(()=>importCustomMods('drop'))
})
// Native WebView drag-and-drop provides trusted local paths; never navigate to dropped files.
window.addEventListener('dragover',e=>e.preventDefault())
window.addEventListener('drop',e=>e.preventDefault())
const sheet=$('sheet')
function openSheet(title,subtitle,content,actions=''){
 sheet.innerHTML='<div class="sheetHead"><div class="grow"><b class="tag">'+esc(subtitle)+'</b><h2>'+esc(title)+'</h2></div><button id="dismiss" aria-label="Close">✕</button></div><div class="sheetBody">'+content+'</div><div id="sheetStatus" role="status"></div><div class="sheetFoot">'+actions+'</div>'
 $('dismiss').onclick=()=>{if(!busy)sheet.close()}
 sheet.oncancel=e=>{if(busy)e.preventDefault()}
 if(!sheet.open)sheet.showModal();transition(sheet.querySelector('.sheetBody'))
}
function submitSheet(task){
 return ()=>run(async()=>{
  $('sheetStatus').textContent=''
  await task()
 })
}
function chooseFiles(files){
 return files.length?'<div class="row"><label><input id="allFiles" type="checkbox" checked> Include all configuration files</label><small>'+files.length+' files</small></div><div class="fileList">'+files.map(f=>'<label><input class="cfgCheck" type="checkbox" checked value="'+esc(f)+'">'+esc(f)+'</label>').join('')+'</div><p>Review files for private values such as passwords or server tokens before sharing.</p>':'<p>No configuration files found. Some mods create them after the first launch.</p>'
}
function fileSelection(){
 if($('allFiles'))$('allFiles').onchange=e=>document.querySelectorAll('.cfgCheck').forEach(c=>c.checked=e.target.checked)
}
function selectedFiles(){return [...document.querySelectorAll('.cfgCheck:checked')].map(c=>c.value)}
async function exportProfile(){
 if(Object.values(mods()).some(m=>m.imported))throw Error('This profile contains local mods. Export a copy without them and share the original mod files separately.')
 const files=await api('configs')
 openSheet('Share '+profile(),g.name+' / Export',
 '<div class="formats"><button data-format="emberpack" class="selected"><strong>Ember Mods</strong><small>Local .emberpack</small></button><button data-format="r2z"><strong>r2modman</strong><small>Local .r2z file</small></button><button data-format="code"><strong>Profile code</strong><small>Via Thunderstore</small></button></div><p id="method"></p><div class="statline">'+Object.keys(mods()).length+' packages · Exact versions and enabled states</div>'+chooseFiles(files),
 '<button id="exportNow" class="primary">Save .r2z file</button>')
 fileSelection()
 let format='emberpack'
 function select(next){
  format=next
  document.querySelectorAll('[data-format]').forEach(btn=>btn.classList.toggle('selected',btn.dataset.format===format))
  $('method').textContent=format==='code'?'This uploads the package list and selected configs to Thunderstore. Anyone with the code can download them. Remove sensitive files first.':format==='r2z'?'Send this file to a friend. In r2modman, select the same game and import a local profile.':'Create a local ZIP for another Ember Mods user. No data will be uploaded.'
  $('exportNow').textContent=format==='code'?'Upload and create code':format==='r2z'?'Save .r2z file':'Save .emberpack'
 }
 document.querySelectorAll('[data-format]').forEach(btn=>btn.onclick=()=>{if(!busy)select(btn.dataset.format)})
 select(format)
 $('exportNow').onclick=submitSheet(async()=>{
  $('sheetStatus').textContent=format==='code'?'Creating profile code…':'Choose where to save your profile.'
  const result=await api('export',{format,publish:format==='code',files:selectedFiles(),mods:mods()})
  $('sheetStatus').textContent=''
  if(!result)return
  if(format!=='code'){sheet.close();note('Saved '+result);return}
  openSheet('Profile code ready',g.name+' / '+profile(),'<p>Send this code to your friends. In r2modman, choose this game, then Import / Update and select the profile code option.</p><input class="codeBox" id="shareKey" readonly aria-label="Profile code" value="'+esc(result)+'"><p>Anyone with this code can access the shared profile.</p>','<button id="copyKey" class="primary">Copy code</button>')
  $('copyKey').onclick=async()=>{
   $('shareKey').select()
   try{await navigator.clipboard.writeText(result);$('copyKey').textContent='Copied'}catch{$('sheetStatus').textContent='Press Ctrl+C to copy the selected code.'}
  }
 })
}
async function importProfile(){
 openSheet('Import profile',g.name,
 '<button class="pickFile" id="migrateHere"><strong>Migrate installed profiles</strong><small>r2modman or Thunderstore Mod Manager</small></button><button class="pickFile" id="chooseArchive"><strong>Choose a profile file</strong><small>r2modman .r2z or Ember Mods .emberpack (legacy ZIPs also supported)</small></button><div class="divider">or paste a profile code</div><input id="codeInput" class="codeBox" maxlength="64" autocomplete="off" placeholder="00000000-0000-0000-0000-000000000000" aria-label="r2modman profile code"><p>Choose the same game as your friend. Your current profiles stay intact.</p>',
 '<button id="resolveCode" class="primary">Review code</button>')
 $('migrateHere').onclick=submitSheet(()=>migrate(false,g.id))
 $('chooseArchive').onclick=submitSheet(()=>reviewImport())
 $('resolveCode').onclick=submitSheet(async()=>{
  const code=$('codeInput').value.trim()
  if(!/^[a-f\d]{8}(-[a-f\d]{4}){3}-[a-f\d]{12}$/i.test(code))throw Error('Enter a complete profile code.')
  $('sheetStatus').textContent='Retrieving profile from Thunderstore…'
  await reviewImport(code)
 })
 $('codeInput').onkeydown=e=>{if(e.key==='Enter')$('resolveCode').click()}
}
async function reviewImport(code,provided){
 const info=provided||await api('previewImport',code?{code}:{})
 if(!info)return
 let base=info.profile.replace(/[^A-Za-z0-9 _-]/g,'').trim().slice(0,32)||'Imported'
 if(!/^[a-z0-9]/i.test(base))base='Imported'
 const exists=n=>n in library().profiles||Object.keys(library().profiles).some(x=>x.toLowerCase()===n.toLowerCase())
 let n=base,i=2
 while(exists(n))n=base+' '+i++
 openSheet('Import profile',g.name+' / '+info.mods.length+' packages',
 (info.r2?'<p>r2modman files do not specify a game. Check that this profile is for <strong>'+esc(g.name)+'</strong>.</p>':'')+(info.skipped?'<p>'+Number(info.skipped)+' unsupported files outside the selected loader’s configuration were skipped.</p>':'')+ '<label>Import into<select id="importTarget"><option value="">New profile</option>'+Object.keys(library().profiles).map(name=>'<option value="'+esc(name)+'">'+esc(name)+'</option>').join('')+'</select></label><label id="newProfileRow">New profile name<input id="importName" maxlength="40" value="'+esc(n)+'"></label><p>Existing profiles are synchronized to this pack’s exact mod list. Only missing ZIPs are downloaded. Selected configs replace matching files after a backup; unselected configs stay intact. Changes to mods apply on next launch.</p><div id="importPlan" class="importPlan" role="status">Checking packages…</div><details open><summary>Review packages</summary><div class="importPackages">'+info.mods.map(m=>{
 const parts=m.full.split('-'),owner=parts.shift(),version=parts.pop(),name=parts.join('-')
 return '<div class="importMod"><img loading="lazy" alt="" src="https://ccdn.thunderstore.io/live/repository/icons/'+encodeURIComponent(m.full)+'.png"><div class="grow"><strong>'+esc(name)+'</strong><small>'+esc(owner)+' · v'+esc(version)+'</small></div>'+(!m.enabled?'<span class="disabledTag">Disabled</span>':'')+'</div>'
 }).join('')+'</div></details>'+chooseFiles(info.files),
 '<button class="primary" id="importNow" disabled>Import profile</button>')
 fileSelection()
 let plan,planSerial=0
 async function refreshPlan(){
  const serial=++planSerial,target=$('importTarget').value
  $('newProfileRow').hidden=!!target;$('importNow').disabled=true
  try{
   const result=await api('importPlan',{existing:!!target,target})
   if(serial!==planSerial)return
   plan=result
   $('importPlan').textContent=result.added+' added · '+result.changed+' changed · '+result.kept+' unchanged · '+result.removed+' removed · '+result.downloads.length+' downloads'
   $('importNow').textContent=target?'Update '+target:'Import into new profile';$('importNow').disabled=false
  }catch(e){if(serial===planSerial)$('importPlan').textContent=e.message}
 }
 $('importTarget').onchange=()=>{if(!busy)refreshPlan()}
 await refreshPlan()
 $('importNow').onclick=submitSheet(async()=>{
  const target=$('importTarget').value,newName=$('importName').value.trim(),files=selectedFiles()
  if(!target&&(exists(newName)||!/^[a-zA-Z0-9][a-zA-Z0-9 _-]{0,39}$/.test(newName)||/^(con|nul|prn|aux|com\d|lpt\d)$/i.test(newName)))throw Error('Choose a unique profile name using letters, numbers, spaces, - or _.')
  if(!plan)throw Error('Wait for the import plan')
  if(target&&!await ready())return
  const selectedPlan=plan
  $('importTarget').disabled=true;$('importNow').disabled=true
  try{
  let count=0
  for(const full of selectedPlan.downloads){$('sheetStatus').textContent='Downloading '+(++count)+' / '+selectedPlan.downloads.length+' · '+full;await api('download',{full})}
  state=await api('commitImport',{newName,target,existing:!!target,expectedMods:selectedPlan.expectedMods,files,folder:library().folder})
  sheet.close();tab='My mods';filter='';shell();note('Imported '+(target||newName))
  }finally{if($('importTarget'))$('importTarget').disabled=false;if($('importNow'))$('importNow').disabled=false}
 })
}


async function configs(){
 const container=$('body')
 container.innerHTML='<div class="tools"><input type="search" id="cfgSearch" placeholder="Find a config file…" aria-label="Filter configuration files"><button id="cfgFolder">Open folder ↗</button><button id="rescan">Refresh</button></div><small>Choose a file to edit. Saving backs up the previous version.</small><div id="cfgList"></div>'
 $('cfgFolder').onclick=()=>run(()=>api('config'))
 $('rescan').onclick=()=>run(configs)
 const files=await api('configs')
 if(container!==$('body'))return
 function draw(){
  const q=$('cfgSearch').value.toLowerCase()
  $('cfgList').innerHTML=files.filter(f=>f.toLowerCase().includes(q)).map(f=>'<button class="configRow" data-file="'+esc(f)+'"><b class="tag">'+esc(f.split('.').pop())+'</b><span class="grow">'+esc(f)+'</span><span class="arrow">Edit →</span></button>').join('')||'<div class="center"><h3>'+(files.length?'No matching files':'No configuration files yet')+'</h3><p>'+(files.length?'Try another search.':'Launch your modded game once and refresh after it closes. Files up to 1 MiB appear here.')+'</p></div>'
 }
 $('cfgSearch').oninput=draw;draw()
 $('cfgList').onclick=e=>{const b=e.target.closest('[data-file]');if(b)run(()=>editor(b.dataset.file))}
}

// Keep original text offsets so comments, formatting and unknown settings survive edits.
function settingsIn(file,text){
 const fields=[]
 if(/\.json$/i.test(file)){
  JSON.parse(text.replace(/^\uFEFF/,''))
  const rx=/("(?:[^"\\]|\\.)*")\s*:\s*("(?:[^"\\]|\\.)*"|true|false|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)(?=\s*[,}])/g
  for(const m of text.matchAll(rx)){
   const value=JSON.parse(m[2]),end=m.index+m[0].length
   fields.push({key:JSON.parse(m[1]),value:String(value),type:typeof value,group:'JSON',start:end-m[2].length,end,encode:v=>JSON.stringify(typeof value==='string'?v:typeof value==='boolean'?v==='true':Number(v))})
  }
  return fields
 }
 if(!/\.(cfg|ini|properties|conf|toml)$/i.test(file))return []
 let section='General',notes=[]
 for(const m of text.matchAll(/[^\r\n]+/g)){
  const line=m[0],trim=line.trim()
  if(trim.startsWith('[')){section=trim.replace(/^\[+|\]+.*$/g,'');notes=[];continue}
  if(/^[#;]/.test(trim)){notes.push(trim.replace(/^[#;]+\s*/,''));continue}
  const pair=line.match(/^(\s*([^=]+?)\s*=\s*)(.*)$/)
  if(!pair){notes=[];continue}
  const key=pair[2].trim()
  let raw=pair[3].trimEnd(),quote=''
  const quoted=raw.match(/^("(?:[^"\\]|\\.)*"|'[^']*')\s*(?:[#;].*)?$/)
  if(quoted){raw=quoted[1];quote=raw[0]}
  else raw=raw.replace(/\s+[#;].*$/,'').trimEnd()
  const meta=label=>notes.find(n=>n.toLowerCase().startsWith(label+':'))?.split(':').slice(1).join(':').trim()
  const values=meta('acceptable values')?.split(',').map(x=>x.trim())
  const bounds=meta('acceptable value range')?.match(/from\s+([-+.\de]+)\s+to\s+([-+.\de]+)/i)
  const typeName=meta('setting type')||''
  const value=quote?raw.slice(1,-1):raw
  let type='string'
  if(values?.length)type='choice'
  else if(!quote&&/^(true|false)$/i.test(value))type='boolean'
  else if(!quote&&!/string/i.test(typeName)&&/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(value))type='number'
  const start=m.index+pair[1].length
  const description=notes.filter(x=>!(/^(setting type|default value|acceptable values|acceptable value range|settings file|plugin guid)/i.test(x))).join(' ')
  fields.push({key,group:section,value,type,values,description,def:meta('default value'),bounds,typeName,start,end:start+raw.length,encode:v=>quote+v+quote})
  notes=[]
 }
 return fields
}
function control(f,i){
 const id='field'+i
 if(f.type==='boolean')return '<label class="switch"><input id="'+id+'" type="checkbox" '+(f.value.toLowerCase()==='true'?'checked':'')+'><span></span></label>'
 if(f.type==='choice')return '<select id="'+id+'">'+[...new Set([f.value,...f.values])].map(v=>'<option value="'+esc(v)+'">'+esc(v)+'</option>').join('')+'</select>'
 const limits=f.bounds?' min="'+esc(f.bounds[1])+'" max="'+esc(f.bounds[2])+'"':''
 return '<input id="'+id+'" value="'+esc(f.value)+'" '+(f.type==='number'?'type="number" step="'+(/int|byte/i.test(f.typeName)?'1':'any')+'" required'+limits:'type="text"')+'>'
}
async function editor(file){
 const original=await api('readCfg',{file})
 let text=original,fields=[],raw=false
 openSheet(file,profile()+' / Config editor','<div class="tools"><input id="findSetting" type="search" aria-label="Search settings" placeholder="Search settings…"><button id="mode"></button></div><div id="fields"></div><textarea hidden spellcheck="false" id="code" aria-label="Config text"></textarea>',
 '<button id="revert">Discard edits</button><button class="primary" id="write">Save changes</button>')
 function draw(){
  try{fields=settingsIn(file,text)}catch{fields=[]}
  raw=raw||!fields.length||fields.length>1000
  $('mode').textContent=raw?'Edit values':'Raw text'
  $('mode').disabled=raw&&(!fields.length||fields.length>1000)
  $('findSetting').hidden=raw;$('findSetting').value=''
  $('code').hidden=!raw;$('fields').hidden=raw
  if(raw){$('code').value=text;return}
  $('fields').innerHTML=fields.map((f,i)=>'<div class="setting"><div class="grow"><small>'+esc(f.group)+'</small><label for="field'+i+'">'+esc(f.key)+'</label>'+(f.description?'<p>'+esc(f.description)+'</p>':'')+(f.bounds?'<small>Range '+esc(f.bounds[1])+' – '+esc(f.bounds[2])+'</small>':'')+'</div><div class="value">'+control(f,i)+(f.def!==undefined?'<button class="reset" data-reset="'+i+'" title="Restore default">Default · '+esc(f.def)+'</button>':'')+'</div></div>').join('')
 }
 $('fields').onclick=e=>{
  const i=e.target.dataset.reset;if(i===undefined)return
  const el=$('field'+i),v=fields[i].def
  if(el.type==='checkbox')el.checked=v.toLowerCase()==='true';else el.value=v
 }
 $('findSetting').oninput=e=>{const q=e.target.value.toLowerCase();document.querySelectorAll('.setting').forEach((el,i)=>el.hidden=![fields[i].key,fields[i].group,fields[i].description].join(' ').toLowerCase().includes(q))}
 function collect(){
  if(raw){
   const code=$('code').value
   if(code===text.replace(/\r\n?/g,'\n'))return text
   return text.includes('\r\n')?code.replace(/\n/g,'\r\n'):code
  }
  let output='',cursor=0
  fields.forEach((f,i)=>{
   const el=$('field'+i)
   if(!el.checkValidity()){el.closest('.setting').hidden=false;el.reportValidity();throw Error('Check the value for '+f.key)}
   let v=el.type==='checkbox'?String(el.checked):el.value
   if(el.type==='checkbox'&&f.value==='True'||el.type==='checkbox'&&f.value==='False')v=v[0].toUpperCase()+v.slice(1)
   if(v===f.value||el.type==='checkbox'&&v.toLowerCase()===f.value.toLowerCase())return
   output+=text.slice(cursor,f.start)+f.encode(v);cursor=f.end
  })
  return output+text.slice(cursor)
 }
 $('mode').onclick=submitSheet(async()=>{text=collect();raw=!raw;draw()})
 $('revert').onclick=()=>{text=original;raw=false;draw()}
 $('write').onclick=submitSheet(async()=>{
  const body=collect()
  if(body===original){sheet.close();return}
  if(/\.json$/i.test(file))JSON.parse(body.replace(/^\uFEFF/,''))
  if(!await ready())return
  await api('writeCfg',{file,original,body,folder:library().folder})
  sheet.close();note('Saved '+file+' and backed up the previous version.')
 })
 draw()
}

let installedGames={}
async function refreshInstalled(){installedGames=await api('installed')}
async function checkOpenRequest(){
 const request=await api('openRequest')
 if(!request)return
 win('show')
 if(request.preview){await openGame(request.id);await reviewImport(undefined,request.preview)}
}
let effectsState={maximized:false,focused:false,minimized:false},effectsLive=false
let glowTimer=0,glowPoint=null,lastGlowTick=0,lastGlowPoint=[-500,-500]
const effectsMotion=window.matchMedia?.('(prefers-reduced-motion: reduce)')
function pointerEffects(x,y){
 for(const el of [$('borderGlow'),$('chromeGlow'),...document.querySelectorAll('dialog[open]')])if(el){el.style.setProperty('--pointer-x',x+'px');el.style.setProperty('--pointer-y',y+'px')}
 lastGlowPoint=[x,y]
}
function clearPointerEffects(){
 clearTimeout(glowTimer);glowTimer=0;glowPoint=null
 if(lastGlowPoint[0]!==-500)pointerEffects(-500,-500)
}
function refreshEffects(){
 const visible=effectsState.focused&&!effectsState.minimized&&!document.hidden
 effectsLive=visible&&!document.body.classList.contains('still')&&!effectsMotion?.matches
 document.body.dataset.effectsVisible=visible?'true':'false'
 document.body.dataset.effects=effectsLive?'running':'paused'
 document.body.classList.toggle('effectsSleeping',!effectsLive)
 if(!effectsLive)clearPointerEffects()
}
window.addEventListener('ember-window-state',event=>{
 const p=event.detail||{}
 effectsState={maximized:p.maximized===true,focused:p.focused===true,minimized:p.minimized===true};refreshEffects()
})
// WebView keyboard blur is not proof that the containing Windows app is inactive.
window.addEventListener('blur',()=>win('effects-state'))
window.addEventListener('focus',()=>win('effects-state'))
document.addEventListener('visibilitychange',()=>{refreshEffects();if(!document.hidden)win('effects-state')})
effectsMotion?.addEventListener?.('change',refreshEffects)
document.addEventListener('close',event=>{if(event.target.tagName==='DIALOG'){event.target.style.removeProperty('--pointer-x');event.target.style.removeProperty('--pointer-y')}},true)
window.addEventListener('pointermove',event=>{
 if(!effectsLive||document.body.dataset.glow==='off')return
 const x=Math.round(event.clientX),y=Math.round(event.clientY)
 // The hotspot cannot intersect the border from the middle of the window.
 if(Math.min(x,y,innerWidth-x,innerHeight-y)>190){clearPointerEffects();return}
 if(Math.abs(x-lastGlowPoint[0])+Math.abs(y-lastGlowPoint[1])<4)return
 glowPoint=[x,y]
 if(glowTimer)return
 glowTimer=setTimeout(()=>{
  glowTimer=0
  if(!effectsLive||!glowPoint)return
  pointerEffects(...glowPoint);glowPoint=null;lastGlowTick=performance.now()
 },Math.max(0,34-(performance.now()-lastGlowTick)))
})
refreshEffects()
win('effects-state')
// Activity is separate from editable library state so ordinary saves cannot
// overwrite background process checkpoints.
let gameActivity={},activityWarning=''
function duration(ms){
 const minutes=Math.floor(Math.max(0,Number(ms)||0)/60000)
 if(!minutes)return ms>0?'<1 min':'0 min'
 return minutes<60?minutes+' min':Math.floor(minutes/60)+' h'+(minutes%60?' '+minutes%60+' min':'')
}
function activityMarkup(id){
 const item=gameActivity[id]||{},date=Number(item.lastPlayed)
 const last=Number.isFinite(date)&&date>0?new Date(date).toLocaleString(): 'Never'
 return '<span class="activityTime">'+(item.playing?'<i class="playingDot"></i>':'')+esc(duration(item.moddedMs))+' modded'+(item.playing?' · Playing now':'')+'</span><span class="lastPlayed">Last played: '+esc(last)+'</span>'
}
function gameOrder(a,b){
 const order=libraryFilter==='recent'?'recent':prefs().order
 if(order==='smart'){const favorites=new Set(state.favorites||[]);const difference=Number(favorites.has(b.id))-Number(favorites.has(a.id));if(difference)return difference}
 const value=x=>order==='playtime'?(gameActivity[x.id]?.moddedMs||0):(order==='played'||order==='smart')?(gameActivity[x.id]?.lastPlayed||0):order==='recent'?(state[x.id]?.last||0):0
 return value(b)-value(a)||a.name.localeCompare(b.name)
}
async function refreshActivity(){
 const result=await api('activity')
 gameActivity=result.games||{}
 for(const el of document.querySelectorAll('[data-activity]'))el.innerHTML=activityMarkup(el.dataset.activity)
 if(result.warning&&activityWarning!==result.warning)note(result.warning,true)
 activityWarning=result.warning||''
}
const palettes={
 red:['Ember','#f23838','#0c0c0e','#19191c'],
 violet:['Iris','#9574ff','#100e17','#1f1b2b'],
 blue:['Lagoon','#4aabff','#08111a','#122130'],
 green:['Grove','#3fca95','#0a1210','#172622'],
 orange:['Copper','#ff8b45','#18110f','#291f1b'],
 christmas:['Christmas','#e74858','#081510','#122b20']
}
const flameDefaults={glowRed:'#ff214a',glowOrange:'#ff5827',glowGold:'#ffba51',glowCore:'#fff5ce'}
const presetFlames={
 red:flameDefaults,
 violet:{glowRed:'#7950ff',glowOrange:'#b36bff',glowGold:'#eb9bff',glowCore:'#fff0ff'},
 blue:{glowRed:'#247bff',glowOrange:'#2bbfff',glowGold:'#70e9ff',glowCore:'#e8fbff'},
 green:{glowRed:'#1ea477',glowOrange:'#38dc9b',glowGold:'#b7f36b',glowCore:'#f0ffda'},
 orange:{glowRed:'#e64a1f',glowOrange:'#ff8b38',glowGold:'#ffd276',glowCore:'#fff3d4'},
 christmas:{glowRed:'#ef364f',glowOrange:'#26bb77',glowGold:'#efce76',glowCore:'#fff9ee'}
}
const flameFields={glowRed:'Ember',glowOrange:'Flame',glowGold:'Gold',glowCore:'Highlight'}
function appPreferences(){
 const base={updates:'auto',density:'comfortable',order:'smart',landing:'Browse',accent:'red',scale:'100',sorting:'Downloads',pageSize:'40',icons:'show',detect:'auto',confirm:'multiple',motion:'auto',art:'banner',borderGlow:'off',flameLayer:'under',snow:'off',tracking:'on',cardActivity:'show',launchAction:'stay',catalogWorkers:'2',shelf:'all'}
 const p={...base,...(presetFlames[state.preferences?.accent]||flameDefaults),...state.preferences},colors=palettes[p.accent]||palettes.red
 for(const key of Object.keys(flameDefaults))if(!/^#[0-9a-f]{6}$/i.test(p[key]))p[key]=flameDefaults[key]
 return {primary:colors[1],canvas:colors[2],surface:colors[3],...p}
}
function frameSpectrum(p){
 const red=p.glowRed.toLowerCase(),orange=p.glowOrange.toLowerCase(),gold=p.glowGold.toLowerCase(),core=p.glowCore.toLowerCase()
 const warm=orange===flameDefaults.glowOrange&&gold===flameDefaults.glowGold?'#ff8834':orange
 const tail=red===flameDefaults.glowRed?'#ff2840':red,deep=red===flameDefaults.glowRed?'#e7133c':red
 return 'linear-gradient(110deg,'+[[red,0],[orange,14],[gold,21],[core,24],[warm,27],[tail,38],[deep,48],[red,50],[orange,64],[gold,71],[core,74],[warm,77],[tail,88],[deep,98],[red,100]].map(([color,stop])=>color+' '+stop+'%').join(',')+')'
}
const options={
 snow:['Falling snow',{off:'Off',on:'On'}],
 flameLayer:['Flame position',{under:'Under UI elements',above:'Above UI elements'}],
 borderGlow:['Flame border glow',{off:'Off',subtle:'Subtle',vivid:'Vivid'}],
 tracking:['Modded playtime tracking',{on:'Enabled',off:'Disabled'}],
 cardActivity:['Playtime & last played',{show:'Show',hide:'Hide'}],
 launchAction:['After a successful launch',{stay:'Keep app open',minimize:'Minimize app'}],
 catalogWorkers:['Catalog connections',{'1':'1 · Low bandwidth','2':'2 · Balanced','4':'4 · Fast'}],
 shelf:['Start library on',{all:'All games',recent:'Recent',favorites:'Favorites',installed:'Installed'}],
 updates:['Check for updates',{auto:'Automatically',manual:'Manually'}],
 density:['Spacing',{comfortable:'Relaxed',compact:'Compact'}],
 scale:['Interface size',{'90':'90%','100':'100%','110':'110%','120':'120%'}],
 art:['Library artwork',{banner:'Wide banners',cover:'Local covers',plain:'Text only'}],
 motion:['Transitions',{auto:'Follow Windows',off:'Reduced motion'}],
 icons:['Mod images',{show:'Show images',hide:'Hide images'}],
 order:['Library order',{smart:'Favorites → last played → name',recent:'Recently opened',played:'Last played',playtime:'Modded playtime',abc:'Alphabetical'}],
 landing:['Open games to',{'Browse':'Browse','My mods':'My mods','Configs':'Configs','Logs':'Logs','Settings':'Settings'}],
 sorting:['Sort mods by',{Downloads:'Downloads','Recently updated':'Recently updated',Name:'Name'}],
 pageSize:['Mods per page',{'20':'20','40':'40','80':'80','120':'120'}],
 detect:['Game folders',{auto:'Detect Steam / Epic folders',manual:'Choose manually'}],
 confirm:['Confirm downloads',{multiple:'Multiple packages',always:'Every download'}]
}
function lum(hex){
 const [r,g,b]=hex.slice(1).match(/../g).map(x=>parseInt(x,16)/255).map(x=>x<=.04045?x/12.92:((x+.055)/1.055)**2.4)
 return .2126*r+.7152*g+.0722*b
}
function snowEffect(enabled){
 let layer=$('snowfall')
 if(!enabled){layer?.remove();return}
 if(layer)return
 layer=document.createElement('div');layer.id='snowfall';layer.setAttribute('aria-hidden','true');layer.setAttribute('inert','')
 for(let i=0;i<32;i++){
  const flake=document.createElement('i')
  flake.style.cssText='left:'+((i*37.31)%100).toFixed(2)+'%;--flake-size:'+(2+(i*7%10)/5)+'px;--snow-time:'+(10+i*7%9)+'s;--snow-delay:-'+(i*13%19)+'s;--snow-drift:'+((i*17%61)-30)+'px;--snow-rest:'+((i*23.17)%100).toFixed(2)+'vh;--snow-opacity:'+(0.4+(i*11%45)/100)
  layer.append(flake)
 }
 document.body.append(layer)
}
function styleApp(p=prefs()){
 const root=document.documentElement
 for(const [k,v] of Object.entries({accent:p.primary,canvas:p.canvas,surface:p.surface,contrast:lum(p.primary)>.235?'#09090b':'white'}))root.style.setProperty('--'+k,v)
 root.style.setProperty('--tint','color-mix(in srgb,var(--accent) '+(lum(p.primary)<.13?'60%':'85%')+',white)')
 $('page').style.zoom=Number(p.scale)/100
 document.body.classList.toggle('compact',p.density==='compact')
 document.body.classList.toggle('noArtwork',p.icons==='hide')
 document.body.classList.toggle('still',p.motion==='off')
 document.body.dataset.art=p.art
 document.body.dataset.snow=p.snow
 snowEffect(p.snow==='on')
 root.style.setProperty('--frame-spectrum',frameSpectrum(p))
 root.style.setProperty('--frame-red',p.glowRed);root.style.setProperty('--frame-orange',p.glowOrange);root.style.setProperty('--frame-core',p.glowCore)
 document.body.dataset.glow=p.borderGlow
 document.body.dataset.flameLayer=p.flameLayer
 document.body.classList.toggle('hideActivity',p.cardActivity==='hide')
 refreshEffects()
 if(p.borderGlow==='off')clearPointerEffects()
}
const colorFields={primary:'Accent',canvas:'Background',surface:'Panels'}
let draft
function previewTheme(){
 styleApp(draft)
 const low=lum(draft.canvas)>.19||lum(draft.surface)>.19
 $('contrastWarning').textContent=low?'Choose darker panels and background for readable white text.':''
 $('optionsSave').disabled=low
 $('pref-accent').value=draft.accent
 $('flameSettings').hidden=draft.borderGlow==='off'
 document.querySelectorAll('[data-palette]').forEach(x=>x.classList.toggle('chosen',draft.accent===x.dataset.palette))
}
function showColors(){
 for(const id of Object.keys({...colorFields,...flameFields})){
  $('color-'+id).value=draft[id]
  $('hex-'+id).value=draft[id].toUpperCase()
 }
 previewTheme()
}
function choosePalette(id){
 const [,primary,canvas,surface]=palettes[id]
 Object.assign(draft,{accent:id,primary,canvas,surface,...presetFlames[id]});showColors()
}
$('settings').onclick=()=>{
 if(busy)return
 draft=prefs()
 const selectRow=id=>'<label>'+options[id][0]+'<select id="pref-'+id+'">'+Object.entries(options[id][1]).map(([v,n])=>'<option value="'+esc(v)+'" '+(draft[id]===v?'selected':'')+'>'+esc(n)+'</option>').join('')+'</select></label>'
 $('prefRows').innerHTML='<div class="optionTabs"><button class="on" data-pref="appearance">Appearance</button><button data-pref="behavior">Library</button><button data-pref="playSettings">Playtime & launches</button><button data-pref="systemSettings">App & updates</button></div><div id="appearance"><div class="preview"><span class="flameMark"></span><div class="grow"><strong>Ember Mods</strong><small>Theme preview</small></div><span class="sampleButton">▶ Play modded</span></div><div class="row"><h3>Colors</h3><span class="grow"></span><button id="themeReset">Reset colors</button></div><div class="paletteRow">'+Object.entries(palettes).map(([id,[label,color]])=>'<button data-palette="'+id+'"><i style="background:'+color+'"></i>'+label+'</button>').join('')+'</div><input hidden id="pref-accent"><div class="colorControls">'+Object.entries(colorFields).map(([id,n])=>'<div><small>'+n+'</small><div class="row"><input type="color" aria-label="'+n+' color" id="color-'+id+'"><input spellcheck="false" aria-label="'+n+' hex" id="hex-'+id+'" maxlength="7"></div></div>').join('')+'</div><div id="contrastWarning"></div><div class="prefsGrid">'+['borderGlow','snow','art','density','motion','scale','icons'].map(selectRow).join('')+'</div><p>Theme presets include matching flame colors; Ember retains the original Reddo spectrum. The shimmer is preserved, and the brighter edge follows your pointer. The soft glow covers the interface edges, including beneath the scrollbar track, and fades inward. Choose whether it appears above or under interface elements. Reduced motion keeps the shimmer still and pauses snow. Snow and flames animate in normal and maximized windows while the app is active. Borders stay static and snow is hidden when minimized or inactive.</p><section id="flameSettings">'+selectRow('flameLayer')+'<div class="row"><h3>Flame colors</h3><span class="grow"></span><button id="flameReset">Reset flame colors</button></div><div class="colorControls flameControls">'+Object.entries(flameFields).map(([id,label])=>'<div><small>'+label+'</small><div class="row"><input type="color" aria-label="'+label+' flame color" id="color-'+id+'"><input spellcheck="false" aria-label="'+label+' flame hex" id="hex-'+id+'" maxlength="7"></div></div>').join('')+'</div></section></div><div id="behavior" hidden>'+['shelf','order','landing','sorting','pageSize','detect','confirm','catalogWorkers'].map(selectRow).join('')+'<p>Wide banners load from Steam. Select local covers under Appearance to use only bundled game artwork.</p></div><div id="playSettings" hidden><h3>Your modded activity</h3>'+['tracking','cardActivity','launchAction'].map(selectRow).join('')+'<p>Tracks games started with Play modded while Ember Mods stays open, including when minimized. Tracking starts after the game process appears and stops when it exits. Standard launches and browsing do not count. Totals are stored locally across profiles; no activity is uploaded. Closing Ember Mods stops tracking. Turning tracking off keeps your existing history.</p></div><div id="systemSettings" hidden><h3>Ember Mods v1.2.1</h3><p>Made by <button id="developerUnlock" class="creditName">Reddo</button> (AI-Assisted)</p>'+selectRow('updates')+'<p id="updateStatus"></p><div class="row wrap"><button id="checkUpdate">Check now</button><button id="installUpdate" class="primary" hidden>Install update</button></div><section id="developerPanel" hidden><div class="row wrap"><h3>Developer mode</h3><span class="grow"></span><button id="disableDeveloper">Disable Developer Mode</button></div><p>Switch to a stable, beta or draft build. Normal update notifications only announce stable releases. Legacy builds open separately with their own local data, keeping this app installed and running. Actual version switches back up your settings first.</p><label>GitHub token · optional, for draft builds<input id="developerToken" type="password" autocomplete="off" spellcheck="false" placeholder="Token with repository Contents: read access"></label><p>The token stays in memory for this app session and is cleared when developer mode is disabled. Your GitHub account must have write access to this repository to see drafts.</p><div class="row wrap"><select id="developerVersion" aria-label="Ember Mods version"><option value="">Load available versions…</option></select><button id="loadDeveloperVersions">Refresh versions</button><button id="switchDeveloperVersion" class="primary" disabled>Switch version</button></div><p id="developerStatus" role="status"></p></section><h3>Mod cache</h3><p>Downloaded ZIP packages are reused across profiles. Removing a ZIP may require downloading that mod again.</p><button id="downloads">Open cache folder ↗</button></div>'
 updatePanel()
 setupDeveloperPanel()
 for(const btn of document.querySelectorAll('[data-pref]'))btn.onclick=()=>{
  for(const el of document.querySelectorAll('[data-pref]')){el.classList.toggle('on',el===btn);$(el.dataset.pref).hidden=el!==btn}
 }
 for(const btn of document.querySelectorAll('[data-palette]'))btn.onclick=()=>choosePalette(btn.dataset.palette)
 $('themeReset').onclick=()=>choosePalette('red')
 $('flameReset').onclick=()=>{Object.assign(draft,flameDefaults);showColors()}
 for(const id of Object.keys({...colorFields,...flameFields})){
  const color=$('color-'+id),hex=$('hex-'+id)
  color.oninput=()=>{draft[id]=color.value;if(id in colorFields)draft.accent='custom';hex.value=color.value.toUpperCase();previewTheme()}
  hex.oninput=()=>{if(/^#?[0-9a-f]{6}$/i.test(hex.value)){draft[id]=color.value='#'+hex.value.replace('#','');if(id in colorFields)draft.accent='custom';previewTheme()}}
  hex.onblur=()=>hex.value=draft[id].toUpperCase()
 }
 for(const id of Object.keys(options))$('pref-'+id).onchange=e=>{draft[id]=e.target.value;previewTheme()}
 showColors()
 $('options').showModal()
}
$('options').onclose=()=>styleApp()
$('optionsCancel').onclick=()=>$('options').close()
$('optionsSave').onclick=()=>run(async()=>{
 if(palettes[$('pref-accent').value]&&draft.accent!==$('pref-accent').value)choosePalette($('pref-accent').value)
 for(const id of Object.keys(options))draft[id]=$('pref-'+id).value
 delete draft.appIconMode;delete draft.appIconColor
 state.preferences={...draft};$('options').close();await save();styleApp()
 sort=prefs().sorting;limit=+prefs().pageSize
 if(!g){libraryFilter=prefs().shelf;home()}else if($('sort')){$('sort').value=sort;render()}
 note('Settings saved')
})
function steamArtwork(x){
 const id=({26:'227860',81:'1237970',103:'632360',144:'892970'})[x.id]||x.steam
 return id&&/^\d+$/.test(id)?'https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/'+id+'/header.jpg':''
}
function banner(x){
 if(prefs().art==='plain')return ''
 const url=prefs().art==='banner'&&steamArtwork(x)
 return '<span class="art"><img class="localArt" loading="lazy" decoding="async" alt="" src="/cover/'+x.id+'">'+(url?'<img class="wideArt" referrerpolicy="no-referrer" loading="lazy" decoding="async" alt="" src="'+url+'">':'')+'</span>'
}
document.addEventListener('load',e=>{if(e.target.classList?.contains('wideArt'))e.target.classList.add('loaded')},true)
function transition(el){
 if(el?.animate&&!document.body.classList.contains('still')&&!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches)
 el.animate([{opacity:.3,transform:'translateY(7px)'},{opacity:1,transform:'none'}],{duration:225,easing:'cubic-bezier(.2,.8,.2,1)'})
}
document.addEventListener('keydown',e=>{
 if(e.ctrlKey&&e.key.toLowerCase()==='k'&&!document.querySelector('dialog[open]')){
  e.preventDefault();($('query')||$('search')||$('cfgSearch'))?.focus()
 }
})
let libraryFilter='all'
function settings(){
 $('body').innerHTML='<div class="panel"><h3>Game installation</h3><p>Select the installation folder containing '+esc(g.exe.filter(x=>/\.exe$/i.test(x)).join(' or '))+'. You can use a non-Steam installation on any local drive.</p><div class="row"><input class="grow" id="folder" aria-label="Game folder" placeholder="D:&#92;Games&#92;'+esc(g.name)+'"><button id="browseDir">Browse…</button></div><div class="row wrap"><button class="primary" id="save">Save folder</button><button id="detectFolder">Detect installation</button><small>Applies to all profiles for this game</small></div></div><div class="panel"><h3>Launch options</h3><p id="launchOptionsHint">Detecting the selected installation…</p><input id="launchOptions" aria-label="Game launch options" spellcheck="false" maxlength="4096" placeholder="-EpicPortal -screen-width 1920"><p>Applies to modded and standard launches for this game. Quote values containing spaces. EmberMods adds the profile loader arguments automatically.</p><div class="row wrap"><button id="saveLaunchOptions" class="primary">Save launch options</button><button id="resetLaunchOptions">Use detected defaults</button></div></div><div class="panel"><h3>'+esc(loaderName(g))+'</h3><p>Configure individual mods in the Configs tab. Remove managed loader files before switching to a different game installation.</p><div class="row wrap"><button id="config">Open config folder ↗</button>'+(g.loader==='bepinex'?'<button id="remove">Remove / restore loader</button><button id="loaderBackups">Open loader backups ↗</button>':'<button id="remove">Remove managed loader</button>')+'</div>'+(g.loader==='bepinex'?'<h4>Custom loader</h4><p>Use a complete local BepInEx loader folder or ZIP for this game, including winhttp.dll, doorstop_config.ini and BepInEx. Choose a loader compatible with the game’s version and architecture. EmberMods imports a copy and uses it instead of catalog loader packs in every profile.</p><p id="customLoaderStatus"></p><div class="row wrap"><button id="chooseCustomLoaderFolder">Choose loader folder</button><button id="chooseCustomLoaderZip">Choose loader ZIP</button><button id="clearCustomLoader">Use catalog loader</button></div><small>Select the source again after updating its files. Changes apply on the next modded launch.</small>':'')+'</div><p>Profiles and cached ZIPs are in %LOCALAPPDATA%&#92;EmberMods. Only run mods from authors you trust.</p>'
 if(g.loader==='bepinex'){
  const selected=library().customLoader
  $('customLoaderStatus').textContent=selected?'Selected: '+selected.name+' · '+(selected.il2cpp?'IL2CPP':'Mono')+' · '+selected.target:'Using catalog BepInEx packs from My mods.'
  $('clearCustomLoader').disabled=!selected
  const choose=action=>run(async()=>{
   if(action!=='clear'&&!await ask('Select custom BepInEx loader','Choose a complete extracted loader folder or its ZIP, containing winhttp.dll, doorstop_config.ini and BepInEx. This replaces catalog loader packs for this game; profile mods and configs stay available.','Choose '+(action==='zip'?'ZIP':'folder')))return
   const result=await api('customLoader',{action,expected:library().customLoader||null})
   if(!result)return
   state=result.state;shell();note(action==='clear'?'Catalog loader selected for the next modded launch':'Custom loader selected for the next modded launch')
  })
  $('chooseCustomLoaderFolder').onclick=()=>choose('folder')
  $('chooseCustomLoaderZip').onclick=()=>choose('zip')
  $('clearCustomLoader').onclick=()=>choose('clear')
 }
 const settingsGame=g.id,launchInput=$('launchOptions');let launchDirty=false
 launchInput.oninput=()=>{launchDirty=true}
 const loadOptions=async()=>{
  const result=await api('launchSettings',{folder:library().folder})
  if(g?.id!==settingsGame||$('launchOptions')!==launchInput)return
  if(!launchDirty)launchInput.value=library().launchOptions??result.defaultOptions
  $('launchOptionsHint').textContent=result.epic?'Epic Games installation detected. Detected defaults include -EpicPortal; you can edit or remove it.':'Enter custom launch arguments, or leave this empty for the detected defaults.'
 }
 $('launchOptions').value=library().launchOptions??''
 loadOptions().catch(e=>{if(g?.id===settingsGame&&$('launchOptionsHint'))$('launchOptionsHint').textContent=e.message})
 $('saveLaunchOptions').onclick=()=>run(async()=>{
  const options=$('launchOptions').value.trim();await api('validateLaunchOptions',{options});library().launchOptions=options;await save();note('Launch options saved')
 })
 $('resetLaunchOptions').onclick=()=>run(async()=>{delete library().launchOptions;launchDirty=false;await save();await loadOptions();note('Detected launch defaults restored')})
 $('folder').value=library().folder
 $('browseDir').onclick=()=>run(async()=>{
  const result=await api('browseFolder',{folder:$('folder').value})
  if(result)$('folder').value=result
 })
 if($('detectFolder'))$('detectFolder').onclick=()=>run(async()=>{
  const path=await api('detect')
  if(!path)throw Error('No Steam or Epic installation found. Use Browse to choose the installation.')
  $('folder').value=path
 })
 $('save').onclick=()=>run(async()=>{
  const folder=await api('validateFolder',{folder:$('folder').value})
  library().folder=folder;library().manualFolder=true;await save();shell();note(folder?'Game folder saved':'Game folder cleared')
 })
 $('config').onclick=()=>run(()=>api('config'))
 if($('loaderBackups'))$('loaderBackups').onclick=()=>run(()=>api('loaderBackups'))
 $('remove').onclick=()=>run(async()=>{
  const bep=g.loader==='bepinex'
  if(await ask(bep?'Remove or restore the loader?':'Remove loader files?',bep?'Remove EmberMods’ loader and restore any original winhttp.dll and doorstop_config.ini backed up before switching? Your profiles, downloaded mods and other game files stay in place.':'Remove matching EmberMods loader files? Your profile and downloads will stay here.',bep?'Remove / restore':'Remove')&&await ready()){
   await api('remove',{folder:library().folder});note(bep?'EmberMods loader removed; backed-up originals restored when available':'Managed loader removed')
  }
 })
}
const dateLabel=v=>v&&!isNaN(Date.parse(v))?new Date(v).toLocaleDateString():'—'
const bytesLabel=n=>n>1048576?(n/1048576).toFixed(1)+' MB':Math.ceil(n/1024)+' KB'
function authorStyle(x){return !x.imported&&/^Reddo$/i.test(x.owner)?'reddoGlow':''}
async function details(key,requested){
 const found=records.find(x=>x.key===key),installed=mods()[key],x=found||installed
 if(!x)return
 if(installed?.imported){
  openSheet(installed.name,'Imported / '+installed.owner,
   '<div class="row overview"><img alt="" src="'+esc(installed.icon)+'"><div><span class="importedTag">Imported</span><p>'+esc(installed.description)+'</p><small>Version '+esc(installed.version)+(installed.off?' · Disabled':' · Enabled')+'</small></div></div><p>This mod was added from local files. It does not receive catalog updates. Its matching loader and dependencies must be installed separately.</p><h3>Declared dependencies</h3><p>'+esc(installed.deps.length?installed.deps.join(', '):'No Thunderstore dependencies declared. Check the mod author’s installation instructions.')+'</p>')
  return
 }
 let versionsUnavailable=false
 let versions=found?.versions||[[installed.version,installed.deps,installed.size,installed.updated,installed.downloads,installed.description]]
 if(found?.history){
 try{versions=await historyFor(found)}catch{versions=found.versions;versionsUnavailable=true}
 }
 const external=String(x.url).startsWith('https://thunderstore.io/')?'<a target="_blank" rel="noopener noreferrer" href="'+esc(x.url)+'">Thunderstore ↗</a>':''
 openSheet(x.name,'Package / '+x.owner,
 '<div class="versionLayout"><aside class="versionRail" aria-label="Versions"><strong>Versions · '+versions.length+'</strong>'+versions.map((v,i)=>'<button data-release="'+esc(v[0])+'"><b>v'+esc(v[0])+'</b>'+(i===0&&found?'<span class="versionTag newest">NEWEST</span>':'')+(installed?.version===v[0]?'<small>✓ Installed</small>':'')+'<small>'+esc(dateLabel(v[3]))+'</small></button>').join('')+'</aside><section class="versionInfo"><div class="row overview '+authorStyle(x)+'"><img alt="" src="'+esc(x.icon)+'"><div class="grow"><p id="summary"></p><small>'+countIcon(x.downloads)+' · Updated '+dateLabel(x.updated)+(x.rating!=null?' · '+Number(x.rating).toLocaleString()+' ratings':'')+'</small><div class="badges">'+(x.categories||[]).map(c=>'<span>'+esc(c)+'</span>').join('')+'</div></div></div><div class="row wrap release"><select hidden id="release" aria-label="Release version">'+versions.map(v=>'<option value="'+esc(v[0])+'">v'+esc(v[0])+'</option>').join('')+'</select><small id="releaseFacts"></small></div><details id="depends"><summary></summary><div id="requirements"></div></details><div class="markdown" id="readme"></div></section></div>',
 external+'<span class="grow"></span><small id="installed"></small>'+(found?'<button id="detailInstall" class="primary">Download</button>':''))
 if(versionsUnavailable||!found)$('sheetStatus').textContent='Version history unavailable. Refresh the catalog to try again.'
 if(versions.some(v=>v[0]===requested))$('release').value=requested
 $('installed').textContent=installed?'In profile · v'+installed.version+(installed.off?' · Disabled':''):''
 const readme=$('readme')
 let request=0
 async function showVersion(){
  const seq=++request
  const [v,deps,size,created,downloads,summary]=versions.find(y=>y[0]===$('release').value)
  sheet.querySelectorAll('[data-release]').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.release===v)))
  sheet.querySelector('.versionInfo').scrollTop=0
  $('summary').textContent=summary||x.description
  $('releaseFacts').innerHTML=esc([dateLabel(created),size?bytesLabel(size):''].filter(Boolean).join(' · '))+(downloads!=null?' · '+countIcon(downloads):'')
  $('depends').querySelector('summary').textContent=deps.length+' dependencies'
  $('requirements').innerHTML=deps.map(d=>{
   const part=d.lastIndexOf('-'),k=dependencyKey(d.slice(0,part)),current=mods()[k]
   return '<button data-package="'+esc(k)+'" data-version="'+esc(k===d.slice(0,part)?d.slice(part+1):'')+'" '+(records.some(x=>x.key===k)?'':'disabled')+'>'+esc(d)+(k===d.slice(0,part)?'':' → '+esc(k))+'<small>'+(current?(current.off?'Disabled':'In profile · '+esc(current.version)):'')+'</small></button>'
  }).join('')
  if($('detailInstall')){
   const button=$('detailInstall')
   button.disabled=installed?.version===v
   button.classList.toggle('installedButton',button.disabled)
   const update=installed&&newer(v,installed.version)
   button.classList.toggle('updateAction',!!update)
   button.textContent=update?'Update':button.disabled?'\u2713 Installed':installed?'Switch to v'+v:'Download v'+v
  }
  readme.textContent='Loading release notes and instructions…'
  try{
   const html=await api('readme',{full:key+'-'+v})
   if(seq===request)readme.innerHTML=html||'<p>No README supplied for this version.</p>'
  }catch{if(seq===request)readme.textContent='The README is unavailable for this release. You can still review the version, description and dependencies here.'}
 }
 $('requirements').onclick=e=>{const btn=e.target.closest('button');if(btn&&!busy)run(()=>details(btn.dataset.package,btn.dataset.version))}
 sheet.querySelector('.versionRail').onclick=e=>{
  const b=e.target.closest('button[data-release]')
  if(b&&!busy){$('release').value=b.dataset.release;showVersion()}
 }
 $('release').onchange=showVersion
 if($('detailInstall'))$('detailInstall').onclick=submitSheet(async()=>{
  const v=$('release').value
  if(await install(key,v,false)){sheet.close();note('Added '+key+' v'+v+' to '+profile())}
 })
 showVersion()
}

function countIcon(number){
 const value=Number(number).toLocaleString()
 return '<span class="downloadsCount" title="'+value+' downloads" aria-label="'+value+' downloads"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/></svg>'+value+'</span>'
}
const sequence=['arrowup','arrowup','arrowdown','arrowdown','arrowleft','arrowright','arrowleft','arrowright','b','a']
let entered=[],song=null
function stopSong(){
 const old=song;song=null
 if(old){old.pause();old.removeAttribute('src');old.load()}
}
document.addEventListener('keydown',e=>{
 if(e.repeat||e.isComposing)return
 if(e.ctrlKey||e.altKey||e.metaKey||e.target.closest?.('input,textarea,select,[contenteditable=true]')){entered=[];return}
 entered.push(e.key.toLowerCase())
 while(entered.length&&entered.some((k,i)=>k!==sequence[i]))entered.shift()
 if(entered.length!==sequence.length)return
 entered=[]
 if(song){stopSong();return}
 const audio=new Audio('/sound.mp3')
 song=audio
 audio.onended=()=>{if(song===audio)stopSong()}
 audio.play().catch(()=>{if(song===audio){stopSong();note('Audio playback unavailable.')}})
})
let developerToken='',developerReleases=[],developerLoading=false,developerGeneration=0
let updateInfo=null,checking=false,lastCheck='Updates are checked automatically at startup and every six hours.',applying=false
function refreshUpdates(){
 const btn=$('available')
 btn.hidden=!updateInfo?.available
 if(updateInfo?.available)btn.textContent='Update · '+updateInfo.version
 if(!$('updateStatus'))return
 $('updateStatus').textContent=lastCheck
 $('checkUpdate').disabled=checking||applying
 $('installUpdate').hidden=!updateInfo?.available
 $('installUpdate').disabled=applying
}
async function checkUpdate(){
 if(checking||applying)return
 checking=true;lastCheck='Checking GitHub Releases…';refreshUpdates()
 try{
  updateInfo=await api('checkUpdate')
  lastCheck=updateInfo.available?'Version '+updateInfo.version+' is available.':'You’re up to date · v'+updateInfo.current
 }catch(e){lastCheck=e.message}
 finally{checking=false;refreshUpdates()}
}
function beginChecks(){
 if(!window.ipc)return
 if(prefs().updates!=='manual')setTimeout(checkUpdate,2500)
 setInterval(()=>{if(prefs().updates!=='manual')checkUpdate()},6*60*60*1000)
}
async function applyUpdate(){
 if(!updateInfo?.available||applying)return
 const version=updateInfo.version
 if(!await ask('Install Ember Mods '+version+'?','The app will verify the signed release, start Windows Installer and close. Reopen Ember Mods from Start after setup finishes. Your profiles will stay in place.','Install update'))return
 applying=true;lastCheck='Downloading and verifying the installer…';refreshUpdates()
 try{
  await api('installUpdate',{version,confirmed:true})
  win('close')
 }catch(e){applying=false;lastCheck=e.message;refreshUpdates();if(!$('options').open)note(e.message,true)}
}
$('available').onclick=()=>run(applyUpdate)
function updatePanel(){
 $('downloads').onclick=()=>run(()=>api('downloads'))
 $('checkUpdate').onclick=checkUpdate
 $('installUpdate').onclick=()=>run(applyUpdate)
 refreshUpdates()
}
async function historyFor(x){
 if(!x.history)return x.versions
 return api('versions',{key:x.key,url:x.source})
}

function logEntries(text){
 const entries=[]
 for(const line of text.split(/\r?\n/)){
  const tag=line.match(/^\s*(?:\[[\d: .-]+\]\s*)?\[?\s*(fatal|error|exception|warn(?:ing)?|debug|trace|info|message)\b/i)
  const name=tag?.[1].toLowerCase()
  if(!name&&entries.length&&(!line.startsWith('[')||/^\s+/.test(line))&&entries.at(-1).tagged){
   entries.at(-1).lines.push(line);continue
  }
  if(!line)continue
  const level=/fatal|error|exception/.test(name)?'Error':name?.startsWith('warn')?'Warning':/debug|trace/.test(name)?'Debug':'Info'
  entries.push({level,tagged:!!name,lines:[line]})
 }
 return entries
}
function showLogs(){
 const body=$('body')
 body.innerHTML='<div class="tools"><select id="session" aria-label="Session"></select><select id="severity" aria-label="Severity">'+['All levels','Error','Warning','Info','Debug'].map(x=>'<option>'+x+'</option>').join('')+'</select><input id="logSearch" placeholder="Search this page..." aria-label="Search logs"></div><div class="row"><small class="grow" id="logSummary"></small><button id="older">Older</button><button id="newer">Newer</button><button id="follow">Follow latest</button></div><div id="consoleView" tabindex="0" aria-label="Session log"></div><small>Local sessions for this profile are kept for 7 days. '+(g.loader==='bepinex'?'BepInEx writes to disk with its console hidden on modded launches.':'Only standard output and errors are captured. Some loaders write to separate files.')+'</small>'
 const box=$('consoleView'),session=$('session'),severity=$('severity'),search=$('logSearch')
 let entries=[],selected='',pages=[],data,seq=0,timer,signature=''
 function draw(follow=true){
  const q=search.value.toLowerCase(),level=severity.value
  const rows=entries.filter(x=>(level==='All levels'||level===x.level)&&(!q||x.lines.join('\n').toLowerCase().includes(q)))
  const y=box.scrollTop
  box.innerHTML=rows.map(x=>'<div class="log'+x.level+'">'+esc(x.lines.join('\n'))+'</div>').join('')||'<p class="center">'+(!data?.id?'Play modded to start a session.':entries.length?'No matching entries on this page.':'No output recorded yet.')+'</p>'
  $('logSummary').textContent=rows.length+' entries on this page'+(pages.length?'':'  /  Latest page')
  box.scrollTop=follow?box.scrollHeight:y
 }
 async function refresh(){
  clearTimeout(timer)
  if(!body.isConnected)return
  const n=++seq
  try{
   const known=signature?{knownStartup:data.startup,knownId:data.id,knownSize:data.size,knownEnd:data.end,knownSessions:data.sessions}:{}
   const next=await api('logs',{session:selected,end:pages.at(-1),...known})
   if(next.unchanged)return
   if(n!==seq||!body.isConnected)return
   if(selected&&selected!==next.id){selected='';pages=[];return refresh()}
   const key=(next.startup||'')+next.sessions.join(',')+'|'+next.id+'|'+next.size+'|'+next.start+'|'+pages.length
   if(key!==signature){
    const follow=data?.id!==next.id||box.scrollHeight-box.scrollTop-box.clientHeight<50
    signature=key;data=next
    session.innerHTML=next.sessions.map(id=>'<option value="'+esc(id)+'">'+esc(new Date(+id).toLocaleString())+'</option>').join('')||'<option>No sessions</option>'
    session.value=next.id||''
    $('older').disabled=!data.start
    $('newer').disabled=!pages.length
    $('follow').disabled=!selected&&!pages.length
    entries=logEntries((data.start?'':data.startup||'')+data.text)
    draw(follow&&!pages.length)
   }
  }catch(e){if(body.isConnected&&n===seq){$('logSummary').textContent=e.message;signature=''}}
  finally{if(body.isConnected&&n===seq)timer=setTimeout(refresh,busy||data?.startup&&!data.size&&Date.now()-Number(data.id)<120000?350:1000)}
 }
 session.onchange=()=>{selected=session.value;pages=[];signature='';refresh()}
 $('older').onclick=()=>{selected=data.id;pages.push(data.start);refresh()}
 $('newer').onclick=()=>{pages.pop();signature='';refresh()}
 $('follow').onclick=()=>{selected='';pages=[];signature='';box.scrollTop=box.scrollHeight;refresh()}
 severity.onchange=search.oninput=()=>draw()
 refresh()
}

document.addEventListener('error',event=>{const img=event.target;if(img.matches?.('.importMod img,.importPackage img,article[data-key^="Imported-"] img,.overview img')&&!img.dataset.fallback){img.dataset.fallback='true';img.src='/mark.svg'}},true)

function setupDeveloperPanel(){
 let clicks=0,lastClick=0
 const enabled=()=>state.preferences?.developerMode===true
 const display=()=>{$('developerPanel').hidden=!enabled()}
 $('developerUnlock').onclick=()=>run(async()=>{
  const now=Date.now();clicks=now-lastClick<1800?clicks+1:1;lastClick=now
  if(clicks<3||enabled())return
  await api('developerMode',{enabled:true})
  state.preferences={...state.preferences,developerMode:true};draft.developerMode=true
  display();note('Developer mode enabled');await loadDeveloperVersions()
 })
 $('disableDeveloper').onclick=()=>run(async()=>{
  await api('developerMode',{enabled:false})
  state.preferences.developerMode=false;draft.developerMode=false
  developerGeneration++;developerToken='';developerReleases=[];$('developerToken').value=''
  display();note('Developer mode disabled')
 })
 $('developerToken').value=developerToken
 $('developerToken').oninput=e=>{developerToken=e.target.value.trim();developerReleases=[];$('switchDeveloperVersion').disabled=true;$('developerStatus').textContent='Refresh versions to use these credentials.'}
 $('loadDeveloperVersions').onclick=loadDeveloperVersions
 $('developerVersion').onchange=developerSelection
 $('switchDeveloperVersion').onclick=()=>run(switchDeveloperVersion)
 display()
 if(enabled())loadDeveloperVersions()
}
function developerSelection(){
 const release=developerReleases.find(x=>x.tag===$('developerVersion').value)
 $('switchDeveloperVersion').textContent=release?.legacy?'Open legacy build':'Switch version'
 $('switchDeveloperVersion').disabled=developerLoading||applying||!release?.installable||release.current
 if(!developerLoading)$('developerStatus').textContent=release?(release.current?'This version is currently running.':!release.installable?'This release has no supported download with a GitHub checksum.':release.legacy?'Legacy build: opens separately with its own local data. This app stays installed and running.':release.draft?'Draft build · only available with your repository access.':release.beta?'Beta build · not announced by the normal updater.':'Ready to switch.'):''
}
async function loadDeveloperVersions(){
 if(developerLoading||applying)return
 developerLoading=true;const generation=++developerGeneration,token=developerToken
 $('loadDeveloperVersions').disabled=true;$('switchDeveloperVersion').disabled=true;$('developerStatus').textContent='Loading GitHub releases…'
 try{
  const releases=await api('developerVersions',{token})
  if(generation!==developerGeneration||token!==developerToken||!state.preferences?.developerMode)return
  developerReleases=releases
  $('developerVersion').innerHTML=releases.length?releases.map(x=>'<option value="'+esc(x.tag)+'">'+esc(x.tag+(x.beta?' [BETA]':'')+(x.draft?' [DEV]':'')+(x.legacy?' [LEGACY]':'')+(x.current?' · current':'')+(!x.installable?' · download unavailable':''))+'</option>').join(''):'<option value="">No versions available</option>'
 }catch(e){if(generation===developerGeneration)$('developerStatus').textContent=e.message;return}
 finally{developerLoading=false;if($('loadDeveloperVersions'))$('loadDeveloperVersions').disabled=false}
 developerSelection()
}
async function switchDeveloperVersion(){
 const release=developerReleases.find(x=>x.tag===$('developerVersion').value)
 if(!release?.installable||release.current||applying)return
 const title=release.legacy?'Open legacy Ember Mods '+release.tag+'?':'Switch Ember Mods to '+release.tag+'?'
 const message=release.legacy?'The original app will download from GitHub and open separately with its own local data. Your installed EmberMods stays open and unchanged. Legacy builds have no in-app updater.':'The app will download and verify the GitHub installer, back up your settings, close, and replace the current installation. Profiles and mods stay on disk. Older builds may not support newer settings.'
 if(!await ask(title,message,release.legacy?'Open legacy build':'Switch version'))return
 applying=true;refreshUpdates();developerSelection();$('developerStatus').textContent='Downloading and verifying '+release.tag+'…'
 try{await api('switchDeveloperVersion',{tag:release.tag,token:developerToken,confirmed:true});if(release.legacy){applying=false;refreshUpdates();developerSelection();$('developerStatus').textContent='Legacy '+release.tag+' opened separately. Your current app is still installed and running.'}else win('close')}
 catch(e){applying=false;refreshUpdates();developerSelection();$('developerStatus').textContent=e.message}
}

function profileMenu(){
 const only=Object.keys(library().profiles).length===1
 const icons={
  rename:'M4 20l5-1L21 7l-4-4L5 15z M14 6l4 4',
  duplicate:'M9 9h11v12H9z M5 16H3V3h11v3',
  folder:'M2 6h7l2 2h11v12H2z M2 6V4h7l2 2h9v2',
  delete:'M4 6h16 M9 6V3h6v3 M6 6l1 15h10l1-15 M10 10v7 M14 10v7'
 }
 const options={rename:'Rename',duplicate:'Duplicate',folder:'Open profile folder',delete:'Delete'}
 return '<div class="profileActions"><button id="manageProfile" aria-label="Manage profile" title="Manage profile" aria-controls="profileChoices" aria-expanded="false">⋯</button><div id="profileChoices" hidden>'+
 Object.entries(options).map(([action,label])=>'<button data-profile-action="'+action+'"'+(only&&action==='delete'?' disabled title="Create another profile before deleting this one"':'')+'><svg viewBox="0 0 24 24" aria-hidden="true"><path d="'+icons[action]+'"/></svg>'+label+'</button>').join('')+'</div></div>'
}
function toggleProfiles(show){
 const menu=$('profileChoices'),button=$('manageProfile')
 if(!menu)return
 menu.hidden=!show
 button.setAttribute('aria-expanded',String(show))
 if(show){
  menu.classList.remove('above')
  if(menu.getBoundingClientRect().bottom>window.innerHeight-12&&button.getBoundingClientRect().top>menu.offsetHeight+12)menu.classList.add('above')
  menu.querySelector('button').focus({preventScroll:true})
 }
}
document.addEventListener('pointerdown',e=>{if(!e.target.closest('.profileActions'))toggleProfiles(false)})
document.addEventListener('focusin',e=>{if(!e.target.closest('.profileActions'))toggleProfiles(false)})
document.addEventListener('keydown',e=>{
 if(!$('profileChoices')||$('profileChoices').hidden)return
 if(e.key==='Escape'){toggleProfiles(false);$('manageProfile').focus();return}
 if(!['ArrowDown','ArrowUp'].includes(e.key))return
 e.preventDefault()
 const buttons=[...$('profileChoices').querySelectorAll('button:enabled')]
 buttons[(buttons.indexOf(document.activeElement)+(e.key==='ArrowDown'?1:-1)+buttons.length)%buttons.length].focus()
})
function bindProfileMenu(){
 $('manageProfile').onclick=()=>{if(!busy)toggleProfiles($('profileChoices').hidden)}
 $('profileChoices').onclick=e=>{
  const button=e.target.closest('[data-profile-action]')
  if(!button||button.disabled)return
  toggleProfiles(false)
  $('manageProfile').focus()
  run(()=>manageProfile(button.dataset.profileAction))
 }
}
async function manageProfile(action){
 const old=profile()
 if(library().detectTrial&&[library().detectTrial.name,library().detectTrial.original].includes(old)&&['rename','delete'].includes(action))throw Error('End the active Ember Detect test first.')
 if(action==='folder'){await api('profileAction',{action});return}
 let name=''
 if(action==='delete'){
  if(!await ask('Delete “'+old+'”?','This permanently deletes this profile’s mod list, configs, backups and session logs. Other profiles and cached downloads stay on disk.','Delete profile'))return
 }else{
  const copy=action==='duplicate'
  const prompt=ask(copy?'Duplicate profile':'Rename profile',copy?'Copy all mods, versions, disabled states and configuration files from “'+old+'”.':'Enter a new name for “'+old+'”.',copy?'Duplicate':'Rename',true)
  $('response').value=copy?old.slice(0,35).trimEnd()+' copy':old
  $('response').select()
  const result=await prompt
  if(result===false)return
  name=result.trim()
  if(!copy&&name===old)return
  if(!/^[a-zA-Z0-9][a-zA-Z0-9 _-]{0,39}$/.test(name)||/^(con|nul|prn|aux|com[0-9]|lpt[0-9])$/i.test(name))throw Error('Use 1–40 letters, numbers, spaces, underscores or hyphens. Start with a letter or number.')
  if(Object.keys(library().profiles).some(k=>(copy||k!==old)&&k.toLowerCase()===name.toLowerCase()))throw Error('That profile name is already in use.')
 }
 if(!await ready())return
 const result=await api('profileAction',{action,name,expectedMods:mods(),confirm:action==='delete'})
 state=result.state
 shell()
 note(result.warning||(action==='delete'?'Deleted '+old+' · Switched to '+profile():action==='rename'?'Renamed to '+profile():'Created '+profile()),!!result.warning)
}

function switchButton(m){
 const label=m?.imported?'Local version details':'Switch version'
 return '<button class="switchVersion" data-op="switch" title="'+label+'" aria-label="'+label+'"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 8h17l-4.5-4.5M21 16H4l4.5 4.5"/></svg></button>'
}
function groupNames(){
 return [...new Set(Object.values(mods()).flatMap(m=>m.groups||[]))].sort((a,b)=>a.localeCompare(b))
}
function refreshGroups(){
 const box=$('groupFilter'),old=box.value,names=groupNames()
 box.innerHTML='<option value="">All categories</option>'+names.map(n=>'<option>'+esc(n)+'</option>').join('')
 if(names.includes(old))box.value=old
 box.hidden=!names.length
}
function requiredKeys(m){
 return (m.deps||[]).map(d=>dependencyKey(d.slice(0,d.lastIndexOf('-')))).filter(k=>!usingCustomLoader()||!loaders.has(k))
}
function toggleGroup(keys,enable){
 const list=mods(),set=new Set(keys)
 for(const key of set){
  if(loaders.has(key))throw Error('Manage loaders separately in Browse.')
  if(enable)for(const dep of requiredKeys(list[key])){
   if(!list[dep])throw Error('Missing '+dep+'. Run Ember Detect first.')
   if(list[dep].off&&!set.has(dep))throw Error('Enable '+dep+' first. It is needed by '+key+'.')
  }
 }
 if(!enable)for(const [key,m] of Object.entries(list)){
  if(m.off||set.has(key))continue
  const dep=requiredKeys(m).find(d=>set.has(d)&&!list[d].off)
  if(dep)throw Error(key+' needs '+dep+'. Add both to this category or disable '+key+' first.')
 }
 for(const k of keys)list[k].off=!enable
}
function editGroups(selected=groupNames()[0]||''){
 const list=mods(),names=groupNames(),keys=Object.keys(list).filter(k=>!loaders.has(k)).sort()
 const members=keys.filter(k=>list[k].groups?.includes(selected))
 openSheet('Categories',profile()+' / My mods',
 '<div class="groupBar"><select aria-label="Category" id="groupSelect"><option value="">+ New category</option>'+names.map(n=>'<option>'+esc(n)+'</option>').join('')+'</select><input maxlength="36" id="groupName" placeholder="Name this category" value="'+esc(selected)+'"></div>'+
 '<p>Choose mods for this category. Mods can belong to several categories. Loaders stay separate.</p>'+
 (selected?'<div class="row wrap"><strong class="grow">'+members.filter(k=>!list[k].off).length+' of '+members.length+' enabled</strong><button id="groupOn">Enable all</button><button id="groupOff">Disable all</button></div>':'')+
 '<input id="groupSearch" placeholder="Find an installed mod"><div class="memberList">'+keys.map(k=>'<label><input type="checkbox" value="'+esc(k)+'" '+(members.includes(k)?'checked':'')+'><span class="grow">'+esc(k)+'</span><small>'+(list[k].off?'Disabled':'Enabled')+'</small></label>').join('')+'</div>',
 (selected?'<button id="groupRemove">Delete category</button>':'')+'<span class="grow"></span><button class="primary" id="groupSave">Save category</button>')
 $('groupSelect').value=selected
 $('groupSelect').onchange=e=>editGroups(e.target.value)
 $('groupSearch').oninput=e=>sheet.querySelectorAll('.memberList label').forEach(l=>l.hidden=!l.textContent.toLowerCase().includes(e.target.value.toLowerCase()))
 const commit=async(remove)=>{
  const name=$('groupName').value.trim(),checked=new Set([...sheet.querySelectorAll('.memberList input:checked')].map(b=>b.value))
  if(!remove&&(!name||!checked.size))throw Error('Enter a category name and choose at least one mod.')
  if(!remove&&names.some(n=>n!==selected&&n.toLowerCase()===name.toLowerCase()))throw Error('That name is already in use.')
  for(const key of keys){
   const m=list[key],groups=(m.groups||[]).filter(n=>n!==selected)
   if(!remove&&checked.has(key))groups.push(name)
   if(groups.length)m.groups=groups
   else delete m.groups
  }
  await save();sheet.close();render(true)
 }
 $('groupSave').onclick=submitSheet(()=>commit(false))
 if(selected){
  $('groupRemove').onclick=submitSheet(async()=>{if(await ask('Delete category?',selected+' will be removed. Its mods stay in this profile.','Delete'))await commit(true)})
  for(const [id,on] of [['groupOn',true],['groupOff',false]])$(id).onclick=submitSheet(async()=>{
   toggleGroup(members,on);await save();render(true);editGroups(selected)
  })
  sheet.querySelectorAll('.memberList input,#groupName').forEach(x=>x.oninput=()=>{
   $('groupOn').disabled=$('groupOff').disabled=true
   $('sheetStatus').textContent='Save your changes before toggling this category.'
  })
 }
}

async function migrate(pick=false,only=null){
 const result=await api('migrationScan',{pick})
 if(!result)return
 const rows=result.filter(x=>only==null||x.id===only)
 openSheet('Migrate profiles','r2modman / Thunderstore Mod Manager',
 '<p>Copy profiles into EmberMods. Originals stay untouched. Missing packages download from Thunderstore at the recorded versions. Local files must be imported separately.</p>'+
 '<div class="row wrap"><label><input type="checkbox" id="migrateAll" checked> Select all</label><span class="grow"></span><label><input type="checkbox" id="migrateCfg" checked> Copy supported configs</label></div>'+
 '<div class="memberList">'+rows.map((r,i)=>'<label><input class="sourcePick" type="checkbox" value="'+i+'" '+(r.error?'disabled':'checked')+'><span class="grow"><b>'+esc(games[r.id].name)+' · '+esc(r.name)+'</b><small>'+esc(r.source)+' · '+esc(r.error||r.count+' packages')+'</small>'+(r.skipped?.length?'<small>Skipped local or unsupported entries · '+esc(r.skipped.join(', '))+'</small>':'')+'</span><small id="result'+i+'"></small></label>').join('')+'</div>'+
 (rows.length?'':'<p>No installed profiles found. Choose the manager’s data directory or the game’s profiles folder.</p>'),
 '<button id="sourceDirectory">Choose folder</button><span class="grow"></span><button class="primary" id="migrateStart">Migrate selected</button>')
 $('sourceDirectory').onclick=submitSheet(()=>migrate(true,only))
 const boxes=[...sheet.querySelectorAll('.sourcePick:not(:disabled)')]
 $('migrateStart').disabled=!boxes.length
 $('migrateAll').onchange=e=>boxes.forEach(b=>{if(!b.disabled)b.checked=e.target.checked})
 $('migrateStart').onclick=submitSheet(async()=>{
  const selected=boxes.filter(b=>b.checked&&!b.disabled),configs=$('migrateCfg').checked
  if(!selected.length)throw Error('Select at least one profile.')
  let done=0
  for(const b of selected){
   const r=rows[b.value],id=r.id,target=$('result'+b.value)
   try{
    target.textContent='Reviewing…'
    const info=await api('migrationPreview',{id,index:r.index,configs})
    if(!info.files.length&&!info.mods.length)throw Error('Nothing supported to copy')
    if(!state[id]){
     const folder=prefs().detect==='auto'?await api('detect',{id}):''
     state[id]={current:'Default',profiles:{Default:{}},folder:folder||''}
     await save()
    }
    const base=r.name.replace(/[^a-zA-Z0-9 _-]/g,'').trim().slice(0,30)
    const safe=/^[A-Za-z0-9]/.test(base)&&!/^(con|nul|prn|aux|com\d|lpt\d)$/i.test(base)?base:'Migrated'
    let newName=safe,n=2
    while(Object.keys(state[id].profiles).some(x=>x.toLowerCase()===newName.toLowerCase()))newName=safe+' '+n++
    const plan=await api('importPlan',{id,existing:false})
    let i=0
    for(const full of plan.downloads){
     target.textContent='Downloading '+(++i)+' / '+plan.downloads.length
     await api('download',{id,full})
    }
    state=await api('commitImport',{id,newName,existing:false,files:info.files})
    b.disabled=true;b.checked=false;target.textContent='✓ '+newName;done++
   }catch(e){target.textContent=e.message}
  }
  $('sheetStatus').textContent=done+' of '+selected.length+' copied. Original profiles unchanged.'
  if(g){filter='';shell()}else home()
 })
}

function trialSignature(list){
 return JSON.stringify([library().customLoader?.id||null,Object.keys(list).sort().map(k=>[k,list[k].full,!!list[k].off])])
}
function nextTrial(t){
 // Test a subset plus its dependency closure. Keep previously cleared helpers
 // available only when needed. Never disable a required loader.
 const enabled=new Set(t.always)
 function add(k){
  if(enabled.has(k)||!t.deps[k])return
  enabled.add(k)
  for(const d of t.deps[k])add(d)
 }
 for(const k of t.always)for(const d of t.deps[k])add(d)
 const half=Math.ceil(t.pool.length/2)
 for(const k of t.pool.slice(0,half))add(k)
 t.included=t.pool.filter(k=>enabled.has(k))
 t.stuck=t.included.length===t.pool.length
 return enabled
}
async function trialStep(t,failed){
 if(failed!=null&&!await ready())return
 if(failed!=null)t.pool=t.pool.filter(k=>t.included.includes(k)===failed)
 const enabled=nextTrial(t)
 for(const k of Object.keys(t.deps))mods()[k].off=!enabled.has(k)
 t.snapshot=trialSignature(mods())
 library().detectTrial=t
 await save();shell()
 if(t.stuck)return detectMods()
 sheet.close();note('Test profile prepared. Play modded, then report the result in Ember Detect.',true)
}
async function beginTrial(){
 const original=profile(),list=mods(),keys=Object.keys(list).filter(k=>!list[k].off&&(!usingCustomLoader()||!loaders.has(k)))
 const pool=keys.filter(k=>!loaders.has(k))
 if(pool.length<2)throw Error('Enable at least two non-loader mods first.')
 if(library().detectTrial&&Object.hasOwn(library().profiles,library().detectTrial.name))throw Error('Finish the existing test in '+library().detectTrial.name+' first.')
 if(!await ask('Create a test profile?','Ember Detect will copy '+original+' and test groups of mods. Launch each round yourself and report whether the problem persists. Avoid saving progress while mods are disabled. The copy stays available until you delete it.','Create copy'))return
 if(!await ready())return
 let name='Detect test',i=2
 while(Object.keys(library().profiles).some(k=>k.toLowerCase()===name.toLowerCase()))name='Detect test '+i++
 const t={original,name,pool,always:keys.filter(k=>loaders.has(k)),deps:Object.fromEntries(keys.map(k=>[k,requiredKeys(list[k])]))}
 state=(await api('profileAction',{action:'duplicate',name,expectedMods:list})).state
 await trialStep(t,null)
}
async function detectMods(){
 const list=mods(),keys=Object.keys(list).filter(k=>!list[k].off&&(!usingCustomLoader()||!loaders.has(k))),issues=[]
 const issue=(title,body,label='',action=null)=>issues.push({title,body,label,action})
 const trial=library().detectTrial
 if(trial&&trial.name===profile()){
  const changed=trial.snapshot!==trialSignature(list)
  openSheet('Troubleshooting',profile(),
   '<p>'+esc(changed?'This test profile changed. End the test and start a fresh copy.':trial.stuck?'Possible cause · '+trial.pool.join(', '):'Play modded using this test profile. After closing the game, choose the result below.')+'</p>'+
   '<p>'+trial.pool.length+' candidates · '+keys.length+' enabled including required dependencies</p><p>Results assume a repeatable issue caused by one mod. Shared dependencies and interactions can require manual checks.</p>',
   '<button id="finishTrial">End test</button><span class="grow"></span>'+(changed||trial.stuck?'':'<button id="trialGood">Problem gone</button><button class="primary" id="trialBad">Still broken</button>'))
  $('finishTrial').onclick=submitSheet(async()=>{
   if(!await ready())return
   if(Object.hasOwn(library().profiles,trial.original))library().current=trial.original
   delete library().detectTrial;await save();sheet.close();shell();note('Test ended. The copy is available under '+trial.name)
  })
  if($('trialGood')){
   $('trialGood').onclick=submitSheet(()=>trialStep(structuredClone(trial),false))
   $('trialBad').onclick=submitSheet(()=>trialStep(structuredClone(trial),true))
  }
  return
 }
 const installedLoaders=keys.filter(k=>loaders.has(k))
 const pack=g.defaultPack||(g.loader==='bepisloader'?'ResoniteModding-BepisLoader':packs().length===1?packs()[0].key:null)
 if(!usingCustomLoader()&&g.loader!=='none'&&(!installedLoaders.length||g.loader==='bepisloader'&&!installedLoaders.includes(pack))){
  issue('Missing loader',pack||'Choose a loader in Browse.',pack?'Set up':'Browse',async()=>{
   if(pack)await install(pack,undefined,true)
   else {sheet.close();tab='Browse';shell()}
  })
 }
 if(!usingCustomLoader()&&g.loader!=='bepisloader'&&installedLoaders.length>1)issue('Multiple loaders enabled',installedLoaders.join(', ')+'. Keep one compatible loader enabled.')
 const missing=new Set()
 for(const k of keys)for(const d of list[k].deps||[]){
  const i=d.lastIndexOf('-'),key=dependencyKey(d.slice(0,i)),dep=list[key]
  if(usingCustomLoader()&&loaders.has(key))continue
  if(missing.has(key))continue
  if(!dep||dep.off){
   missing.add(key)
   issue(dep?'Disabled dependency':'Missing dependency',k+' needs '+key,dep?'Enable':'Install',async()=>{
    if(dep){if(loaders.has(key)&&activePack()&&g.loader!=='bepisloader')throw Error('Disable the conflicting loader first.');dep.off=false;await save()}
    else await install(key,loaders.has(key)?undefined:d.slice(i+1),false)
   })
  }else if(!loaders.has(key)&&newer(d.slice(i+1),dep.version)){
   issue('Older dependency',k+' requests '+d+'. Installed v'+dep.version+'. Check compatibility.','Versions',()=>details(key,d.slice(i+1)))
  }
 }
 if(usingCustomLoader())try{await api('validateCustomLoader')}catch(error){issue('Custom loader unavailable',error.message,'Settings',()=>{sheet.close();tab='Settings';shell()})}
 const scan=await api('inspectMods',{mods:usingCustomLoader()?Object.fromEntries(Object.entries(list).filter(([k])=>!loaders.has(k))):list})
 for(const k of scan.missing){
  const m=list[k]
  issue('Missing archive',k+(m.imported?' · Import the original file again.':''),m.imported?'':'Download',()=>api('download',{full:m.full}))
 }
 for(const k of scan.broken)issue('Unreadable ZIP',k+' · Check the cached archive before launching.')
 for(const [file,owners] of Object.entries(scan.dlls))issue('Shared DLL name · '+file,owners.join(', ')+'. Shared libraries may be intentional.')
 let logStatus='No recent log entries'
 try{
  const log=await api('logs',{session:''})
  const errors=logEntries(log.text||'').filter(e=>e.level==='Error')
  if(log.id)logStatus=errors.length+' errors on latest log page'
  const seen=new Set()
  for(const e of errors.reverse()){
   const msg=e.lines[0].slice(0,350),source=msg.match(/\[Error\s*:\s*([^\]]+)\]/i)?.[1]?.trim()
   const match=keys.find(k=>source&&list[k].name.toLowerCase()===source.toLowerCase())
   if(seen.has(source||msg))continue
   seen.add(source||msg)
   issue(match?'Log source · '+match:'Session error',msg,'View logs',()=>{sheet.close();tab='Logs';shell()})
   if(seen.size===5)break
  }
 }catch{logStatus='Session log unavailable'}
 const blocked=missing.size>0||issues.some(i=>i.title.includes('loader'))
 openSheet('Ember Detect',profile()+' / Local scan',
  '<div class="detectHero"><img src="/detect.svg" alt="Ember Detect"><strong>'+keys.length+' enabled · '+issues.length+' findings</strong><small>'+esc(logStatus)+'</small></div>'+
  (issues.length?issues.map((x,i)=>'<div class="finding"><div class="grow"><b>'+esc(x.title)+'</b><small>'+esc(x.body)+'</small></div>'+(x.label?'<button data-fix="'+i+'">'+esc(x.label)+'</button>':'')+'</div>').join(''):'<p>No issues detected in enabled packages. This scan cannot rule out in-game conflicts.</p>')+
  '<p>Checks package dependencies, loader selection, ZIP indexes and recent errors. A matching log source or DLL name alone does not prove a conflict.</p>',
  '<button id="detectCheck">Check game files</button><span class="grow"></span><button id="trial" class="primary">Troubleshoot crash</button>')
 $('detectCheck').onclick=submitSheet(async()=>{sheet.close();await checkProfile()})
 $('trial').onclick=submitSheet(async()=>{
  if(blocked||scan.missing.length||scan.broken.length)throw Error('Resolve loader, dependency and archive findings before testing.')
  await beginTrial()
 })
 sheet.querySelectorAll('[data-fix]').forEach(b=>b.onclick=submitSheet(async()=>{
  await issues[b.dataset.fix].action()
  if(b.isConnected&&sheet.open){render(true);await detectMods()}
 }))
}
