const fs=require('node:fs'),assert=require('node:assert/strict')
const {JSDOM}=require('../.dependencies/node_modules/jsdom')
const html=fs.readFileSync('src/index.html','utf8').replace('/* feature-script */',()=>fs.readFileSync('src/features.js','utf8')).replace('/* feature-styles */',()=>fs.readFileSync('src/features.css','utf8'))
const dom=new JSDOM(html,{runScripts:'outside-only',url:'http://localhost/'})
const w=dom.window,$=q=>w.document.querySelector(q)
w.scrollTo=()=>{}
let played=0,stopped=0
w.Audio=class {constructor(path){assert.equal(path,'/sound.mp3')}play(){played++;return Promise.resolve()}pause(){stopped++}removeAttribute(){}load(){}}
function konami(target){for(const key of ['ArrowUp','ArrowUp','ArrowDown','ArrowDown','ArrowLeft','ArrowRight','ArrowLeft','ArrowRight','b','a'])target.dispatchEvent(new w.KeyboardEvent('keydown',{key,bubbles:true}))}
w.HTMLDialogElement.prototype.showModal=function(){this.open=true}
w.HTMLDialogElement.prototype.close=function(){this.open=false;this.onclose?.()}
let gameTokens=[],closeCalls=0,plainLaunches=0,deferLaunch=false,finishLaunch,closeFails=false,autoAppear=true,deferClose=false,finishClose
let downloads=0,launches=0,failLaunch=false,loaderConflict=false,replacedLoader=false,catalogActive=0,catalogPeak=0,measureCatalog=false
const windowMessages=[]
w.ipc={postMessage:message=>windowMessages.push(message)}
let customLoaderActions=[]
let written,exported,saved,imported,pendingRequest,customSource,customCommits=0,catalogMatch=false,verifiedFull=null,catalogDownloadFails=false
const localMod={key:"Imported-test",full:"Imported-test-0.0.0",imported:true,name:"Local <mod>",owner:"Reddo",description:"Local <description>",icon:"/mark.svg",version:"Unknown",deps:[],size:123,downloads:0,updated:"",off:false}
const importFixture={r2:true,profile:"Friends",mods:[{full:"Reddo-Mod-3.0.0",enabled:false},{full:"ReddoExtra-Second-2.1.0",enabled:true}],files:["example.cfg"]}
const text='[Gameplay]\r\n## Help text\r\n# Default value: false\r\nEnabled = true\r\n# Setting type: Int32\r\n# Acceptable value range: From 1 to 10\r\nCount = 3\r\n# Acceptable values: Low, High\r\nMode = Low # keep me\r\n'
const item={history:true,key:'Reddo-Mod',name:'Mod',description:'Example',owner:'Reddo',url:'https://thunderstore.io/package/Reddo/Mod/',versions:[['2.0.0',[],111,'2025-01-01',23,'Release description']],downloads:23,updated:'2025-01-01'}
const catalog=[item]
w.fetch=async(_,args)=>{
 const m=JSON.parse(args.body)
 if(m.op==='gameStatus')return {ok:true,json:async()=>({folder:'D:\\Example',tokens:m.id===0?[...gameTokens]:[]})}
 if(m.op==='closeGame'){
  closeCalls++;assert.deepEqual(m.tokens,gameTokens);assert.equal(m.folder,'D:\\Example')
  if(closeFails)throw Error('Game session changed. Try again.')
  if(deferClose)await new Promise(resolve=>finishClose=resolve)
  gameTokens=[];return {ok:true,json:async()=>true}
 }
 if(m.op==='plain'){plainLaunches++;gameTokens=['standard-session'];return {ok:true,json:async()=>true}}
 if(m.op==='launch'){
  launches++;if(failLaunch)throw Error('Simulated launch failure')
  if(loaderConflict){
   if(!m.replaceLoaderToken)return {ok:true,json:async()=>({loaderConflict:true,token:'unchanged-files-token',message:'Existing loader needs migration'})}
   assert.equal(m.replaceLoaderToken,'unchanged-files-token');replacedLoader=true;loaderConflict=false
  }
  if(deferLaunch)await new Promise(resolve=>finishLaunch=resolve)
  if(autoAppear)gameTokens=['modded-session']
 }
 if(measureCatalog&&m.op==='index')return {ok:true,json:async()=>['1','2','3','4']}
 if(measureCatalog&&m.op==='chunk'){
  catalogPeak=Math.max(catalogPeak,++catalogActive)
  await new Promise(resolve=>setTimeout(resolve,30));catalogActive--
  return {ok:true,json:async()=>[]}
 }
 if(m.op==='previewCustomMods'){verifiedFull=null;customSource=m.source;return {ok:true,json:async()=>({token:'custom-token',game:0,mods:[structuredClone(localMod)]})}}
 if(m.op==='matchCustomMod'){assert.equal(m.key,localMod.key);assert.equal(m.full,item.key+'-'+item.versions[0][0]);if(catalogMatch)verifiedFull=m.full;return {ok:true,json:async()=>catalogMatch}}
 if(m.op==='commitCustomMods'){
  customCommits++;assert.equal(m.token,'custom-token');assert.deepEqual(m.expectedMods,saved[m.id].profiles[m.profile]);
  const state=structuredClone(saved);if(verifiedFull){assert.equal(state[m.id].profiles[m.profile]['Reddo-Mod'].full,verifiedFull);delete state[m.id].profiles[m.profile][localMod.key]}else state[m.id].profiles[m.profile][localMod.key]=structuredClone(localMod);saved=state;
  return {ok:true,json:async()=>({state})}
 }
 if(m.op==='openRequest'){const result=pendingRequest||null;pendingRequest=null;return {ok:true,json:async()=>result}}
 if(m.op==='commitImport'){imported=m;return {ok:true,json:async()=>saved}}
 if(m.op==='writeCfg')written=m
 if(m.op==='export')exported=m
 if(m.op==='download'){if(catalogDownloadFails)throw Error('Offline');downloads++}
 if(m.op==='save')saved=m.state
 if(m.op==='customLoader'){
  customLoaderActions.push(m.action);assert.deepEqual(m.expected,saved[m.id].customLoader||null)
  const state=structuredClone(saved)
  if(m.action==='clear')delete state[m.id].customLoader
  else state[m.id].customLoader={id:'a'.repeat(64),name:m.action==='folder'?'Subnautica custom loader':'custom-loader.zip',target:'BepInEx/core/Custom.Preloader.dll',il2cpp:false}
  saved=state;return {ok:true,json:async()=>({state})}
 }
 if(m.op==='validateCustomLoader')return {ok:true,json:async()=>({target:'BepInEx/core/Custom.Preloader.dll'})}
 if(m.op==='profileAction'){
  const state=structuredClone(saved),game=state[m.id]
  assert.equal(m.profile,game.current)
  if(m.action==='folder')return {ok:true,json:async()=>true}
  if(m.action==='delete')assert(m.confirm)
  else game.profiles[m.name]=game.profiles[m.profile]
  if(m.action!=='duplicate')delete game.profiles[m.profile]
  game.current=m.action==='delete'?Object.keys(game.profiles)[0]:m.name
  saved=state
  return {ok:true,json:async()=>({state})}
 }
 if(m.op==='switchDeveloperVersion')return {ok:true,json:async()=>({legacy:true})}
 if(m.op==='developerMode')return {ok:true,json:async()=>true}
 if(m.op==='developerVersions')return {ok:true,json:async()=>[{tag:'v1.2.0',draft:true,beta:false,legacy:false,installable:true},{tag:'v1.1.1',draft:false,beta:true,legacy:false,installable:true},{tag:'v0.5.0',draft:false,beta:false,legacy:true,installable:true}]}
 const result={inspectMods:{missing:[],broken:[],dlls:{"demo.dll":["Test-A","Test-B"]}},migrationScan:[{index:0,id:0,source:'r2modman',name:'Friends',count:2,skipped:['Local-Demo']}],migrationPreview:importFixture,launchSettings:{epic:true,defaultOptions:"-EpicPortal",options:"-EpicPortal",custom:false},validateLaunchOptions:true,installed:{0:"D:\\Example"},openRequest:null,importPlan:{downloads:[],added:0,changed:0,kept:0,removed:0,expectedMods:null},running:[],launch:true,plain:true,activity:{games:{0:{moddedMs:7260000,lastPlayed:1735689600000,playing:true}}},logs:{sessions:['123'],id:'123',size:80,start:0,startup:'[Info : EmberMods] Preparing profile\n',text:'[Info   : Example] Hello\n[Warning: Demo] test\n[Error  : Demo] <script>\n   at Example.Mod()'},checkUpdate:{current:'0.6.4',version:'0.7.0',available:true},download:true,versions:[...item.versions,['1.0.0',[],100]],games:[{id:0,name:'Example',loader:'bepinex',exe:['Example.exe']},{id:1,name:'Another game',loader:'none',exe:['Other.exe']}],loaders:[],load:{},save:true,detect:null,index:['url'],chunk:catalog,configs:['test.cfg'],readCfg:text,writeCfg:true,readme:'<p>Read me</p>',export:m.format==='code'?'019a20b3-908e-7d25-9dda-e893c605456b':'test.emberpack',previewImport:importFixture,browseFolder:'D:\\Example',validateFolder:'D:\\Example'}[m.op]
 assert.notEqual(result,undefined,m.op)
 return {ok:true,json:async()=>result}
}
const wait=()=>new Promise(r=>setTimeout(r,25))
async function click(q){assert($(q),q+' missing '+$('#status').textContent);$(q).click();await wait()}
;(async()=>{
 await require('./detect.cjs')(JSDOM,html)
 await require('./catalog.cjs')(JSDOM,html)
 w.eval($('script').textContent);await wait()
 assert($('#startup').hidden)
 Object.defineProperty(w.document,'hidden',{value:false,configurable:true})
 const nativeWindow=(maximized,focused=true,minimized=false)=>w.dispatchEvent(new w.CustomEvent('ember-window-state',{detail:{maximized,focused,minimized}}))
 nativeWindow(false);assert.equal(w.document.body.dataset.effects,'running')
 nativeWindow(true);assert.equal(w.document.body.dataset.effects,'running')
 w.dispatchEvent(new w.Event('blur'));assert.equal(w.document.body.dataset.effects,'running');assert.equal(windowMessages.at(-1),'effects-state')
 w.document.body.dataset.glow='vivid'
 w.dispatchEvent(new w.MouseEvent('pointermove',{clientX:8,clientY:70}));await new Promise(r=>setTimeout(r,50))
 assert.equal($('#borderGlow').style.getPropertyValue('--pointer-x'),'8px')
 assert.equal(w.document.documentElement.style.getPropertyValue('--pointer-x'),'')
 nativeWindow(false,false);const stoppedPointer=$('#borderGlow').style.getPropertyValue('--pointer-x')
 w.dispatchEvent(new w.MouseEvent('pointermove',{clientX:9,clientY:40}));await wait()
 assert.equal($('#borderGlow').style.getPropertyValue('--pointer-x'),stoppedPointer)
 nativeWindow(true,false);assert.equal(w.document.body.dataset.effects,'paused')
 nativeWindow(true,true,true);assert.equal(w.document.body.dataset.effects,'paused')
 nativeWindow(false);w.document.body.dataset.glow='off'

 assert.equal($('.tile').dataset.id,'0') // Default: last played before alphabetically earlier unplayed game
 await click('[data-star="1"]');assert.equal($('.tile').dataset.id,'1') // Favorites outrank playtime
 await click('[data-star="1"]');assert.equal($('.tile').dataset.id,'0')
 assert(w.eval("gameOrder({id:2,name:'Alpha'},{id:3,name:'Zulu'})")<0)
 await click('[data-shelf="installed"]')
 assert.equal(w.document.querySelectorAll('.tile').length,1)
 await click('[data-shelf="all"]')
 assert($('[data-activity="0"]').textContent.includes('2 h 1 min modded'))
 assert($('[data-activity="0"]').textContent.includes('Playing now'))
 assert($('[data-activity="1"]').textContent.includes('Last played: Never'))
 assert($('[data-activity="1"]').textContent.includes('0 min modded'))
 konami($('#search'));assert.equal(played,0)
 konami(w.document);assert.equal(played,1)
 konami(w.document);assert.equal(stopped,1)
 assert.equal($('#chrome #downloads'),null)
 assert.equal($('[data-id="0"] .localArt').getAttribute('src'),'/cover/0')
 await click('[data-star="0"]');await click('[data-shelf="favorites"]')
 assert.equal($('.star').getAttribute('aria-pressed'),'true')
 await click('.tile')
 assert($('article.reddoGlow'))
 assert.equal($('#list .version'),null)
 assert.equal($('#list [data-op="history"]'),null)
 assert($('.downloadsCount svg'));await click('.modTitle')
 assert($('.overview.reddoGlow'))
 assert.equal($('#readme').textContent,'Read me')
 assert.equal($('#summary').textContent,'Release description')
 await click('#dismiss')
 await click('[data-op="get"]')
 assert.equal(downloads,1)
 await click('#manageProfile')
 assert($('[data-profile-action="delete"]').disabled)
 w.document.dispatchEvent(new w.KeyboardEvent('keydown',{key:'Escape'}))
 assert($('#profileChoices').hidden)
 async function profileAction(action){
  await click('#manageProfile')
  await click('[data-profile-action="'+action+'"]')
 }
 async function confirmAction(){
  $('#modal').returnValue='ok';$('#modal').close();await wait()
 }
 await profileAction('folder')
 await profileAction('duplicate')
 assert.equal($('#response').value,'Default copy')
 await confirmAction()
 assert.equal($('#profiles').value,'Default copy')
 assert($('#list .installedButton'))
 await profileAction('rename')
 $('#response').value='Coop';await confirmAction()
 assert.equal($('#profiles').value,'Coop')
 await profileAction('delete')
 $('#modal').close();await wait()
 assert.equal($('#profiles').value,'Coop')
 await profileAction('delete');await confirmAction()
 assert.equal($('#profiles').value,'Default')
 assert.equal($('#profiles').options.length,1)
 console.log('Profile menu passed: folder, duplicate, rename, cancel, delete and last-profile protection')
 const installed=$('#list .installedButton')
 assert(installed.disabled)
 assert.equal(installed.textContent,'\u2713 Installed')
 installed.click()
 assert.equal(downloads,1)
 await click('.modTitle')
 assert($('#detailInstall').disabled)
 assert.equal($('#detailInstall').textContent,installed.textContent)
 $('#release').value='1.0.0'
 $('#release').dispatchEvent(new w.Event('change'))
 assert.equal($('#detailInstall').disabled,false)
 assert.equal($('#detailInstall').textContent,'Switch to v1.0.0')
 await click('#dismiss')
 item.versions[0][0]='2.10.0'
 await click('#refresh')
 assert.equal($('.updateAction').textContent,'Update')
 await click('.modTitle')
 assert.equal($('#detailInstall').textContent,'Update')
 await click('#dismiss')
 assert($('.versionTag'))
 await click('#list .updateAction')
 assert($('#sheet').open)
 assert.equal(downloads,1)
 assert($('.versionRail .newest'))
 await click('[data-release="1.0.0"]')
 assert.equal($('#release').value,'1.0.0')
 await click('[data-release="2.10.0"]')
 await click('#detailInstall')
 assert($('#list .installedButton'))
 item.versions[0][0]='2.9.0'
 await click('#refresh')
 assert($('#list .installedButton'))
 await click('nav button:nth-child(2)')
 assert($('#updateAll').disabled)
 await click('[data-op="toggle"]')
 const second={...item,owner:'ReddoExtra',name:'Second',key:'ReddoExtra-Second',versions:[['2.0.0',[],111]]}
 catalog.push(second)
 await click('nav button:first-child')
 await click('#refresh')
 await click('[data-key="ReddoExtra-Second"] [data-op="get"]')
 await click('nav button:nth-child(2)')
 assert.equal(w.document.querySelectorAll('article.reddoGlow').length,1)
 assert.equal($('article.reddoGlow').dataset.key,'Reddo-Mod')
 await click('[data-key="ReddoExtra-Second"] .modTitle')
 assert($('.overview:not(.reddoGlow)'))
 await click('#dismiss')
 second.versions[0][0]='2.1.0'
 item.versions[0][0]='3.0.0'
 await click('#refresh')
 assert.equal($('#updateAll').textContent,'Update all (2)')
 await click('#updateAll')
 assert($('#modal').open)
 $('#modal').returnValue='ok';$('#modal').close();await wait()
 assert($('#updateAll').disabled)
 assert.equal($('[data-op="toggle"]').textContent,'Enable')
 assert($('article.modDisabled .disabledTag'))
 assert.equal(downloads,5)
 await click('#groups')
 $('#groupName').value='Graphics'
 await click('.memberList input[value="ReddoExtra-Second"]')
 await click('#groupSave')
 assert.equal($('#groupFilter').options.length,2)
 await click('#groups');await click('#groupOff')
 assert.equal(saved[0].profiles.Default['ReddoExtra-Second'].off,true)
 await click('#groupOn')
 assert.equal(saved[0].profiles.Default['ReddoExtra-Second'].off,false)
 await click('#dismiss')
 await click('#detect')
 assert($('#sheet').textContent.includes('demo.dll'))
 assert.equal($('#sheet script'),null)
 await click('#dismiss')
 await click('#import');await click('#migrateHere')
 assert($('#sheet').textContent.includes('Local-Demo'))
 await click('#migrateStart')
 assert.equal(imported.newName,'Friends')
 assert.equal(imported.existing,false)
 assert.deepEqual(imported.files,['example.cfg'])
 imported=null
 await click('#dismiss')
 await click('[data-op="switch"]')
 assert($('#sheet').open&&$('.versionRail'))
 await click('#dismiss')
 await click('nav button:nth-child(4)')
 assert($('#consoleView').textContent.includes('Preparing profile'))
 assert($('.logWarning'))
 assert.equal($('#consoleView script'),null)
 $('#severity').value='Error'
 $('#severity').dispatchEvent(new w.Event('change'))
 assert.equal($('.logWarning'),null)
 assert($('.logError').textContent.includes('Example.Mod()'))
 $('#logSearch').value='zzzzz'
 $('#logSearch').dispatchEvent(new w.Event('input'))
 assert.equal($('.logError'),null)
 console.log('Mock UI passed: numeric updates, Update all, disabled state, log filtering and escaping')
 await click('nav button:nth-child(3)')
 await click('.configRow')
 assert.equal($('#field0').type,'checkbox')
 assert.equal($('#field1').max,'10')
 assert.equal($('#field2').tagName,'SELECT')
 $('#field0').checked=false;$('#field1').value='5';$('#field2').value='High'
 await click('#write')
 assert.equal(written?.body,text.replace('Enabled = true','Enabled = false').replace('Count = 3','Count = 5').replace('Mode = Low','Mode = High'))
 await click('#export');await click('#exportNow')
 assert.deepEqual(exported.files,['test.cfg'])
 assert.equal(exported.format,'emberpack')
 await click('#export');await click('[data-format="r2z"]');await click('#exportNow')
 assert.equal(exported.format,'r2z')
 assert.equal(exported.publish,false)
 await click('#export');await click('[data-format="code"]')
 assert.equal(exported.publish,false)
 await click('#exportNow')
 assert.equal(exported.publish,true)
 const code=$('#shareKey').value
 assert.equal(code.length,36)
 await click('#dismiss');await click('#import')
 $('#codeInput').value=code;await click('#resolveCode')
 assert.equal($('#importName').value,'Friends')
 assert.equal(w.document.querySelectorAll('.importMod').length,2)
 assert($('.importMod img').src.includes('Reddo-Mod-3.0.0.png'))
 assert($('.importMod .disabledTag'))
 $('#importTarget').value='Default';$('#importTarget').dispatchEvent(new w.Event('change'));await wait()
 assert($('#newProfileRow').hidden)
 const beforeImport=downloads
 await click('#importNow')
 assert.equal(imported.existing,true);assert.equal(imported.target,'Default')
 assert.equal(downloads,beforeImport)

 await click('nav button:nth-child(5)');await click('#browseDir');await click('#save')
 assert.equal(saved[0].folder,'D:\\Example')
 assert.equal($('#launchOptions').value,'-EpicPortal')
 $('#launchOptions').value='-EpicPortal --name "A B"';await click('#saveLaunchOptions')
 assert.equal(saved[0].launchOptions,'-EpicPortal --name "A B"')
 $('#launchOptions').value='';await click('#saveLaunchOptions');assert.equal(saved[0].launchOptions,'')
 await click('#resetLaunchOptions');assert.equal(saved[0].launchOptions,undefined);assert.equal($('#launchOptions').value,'-EpicPortal')
 assert($('#chooseCustomLoaderFolder'));assert($('#chooseCustomLoaderZip'));assert($('#clearCustomLoader').disabled)
 await click('#chooseCustomLoaderFolder');assert($('#modalText').textContent.includes('complete extracted loader folder'))
 $('#modal').returnValue='cancel';$('#modal').close();await wait();assert.equal(customLoaderActions.length,0)
 await click('#chooseCustomLoaderZip');$('#modal').returnValue='ok';$('#modal').close();await wait()
 assert.equal(customLoaderActions.at(-1),'zip');assert($('#customLoaderStatus').textContent.includes('custom-loader.zip'));assert(!$('#clearCustomLoader').disabled)
 await click('#chooseCustomLoaderFolder');$('#modal').returnValue='ok';$('#modal').close();await wait();assert.equal(customLoaderActions.at(-1),'folder')
 await click('nav button:first-child');assert($('#runtime').textContent.includes('Subnautica custom loader'));assert($('#packs').disabled);assert($('#setup').disabled)
 await click('nav button:nth-child(5)');await click('#clearCustomLoader');assert.equal(customLoaderActions.at(-1),'clear');assert.equal(saved[0].customLoader,undefined);assert($('#customLoaderStatus').textContent.includes('catalog'))
 console.log('Custom loader settings passed: explanation/cancel, folder and ZIP selection, game-wide status and catalog reset')
 await click('#settings')
 await click('[data-pref="systemSettings"]');await click('#checkUpdate');assert.equal($('#available').hidden,false);assert($('#downloads'));assert($('#systemSettings').textContent.includes('Made by Reddo (AI-Assisted)'));await click('[data-pref="appearance"]')
 assert($('#developerPanel').hidden)
 await click('#developerUnlock');await click('#developerUnlock');assert($('#developerPanel').hidden)
 await click('#developerUnlock');assert.equal($('#developerPanel').hidden,false)
 assert($('#developerVersion').textContent.includes('[DEV]'));assert($('#developerVersion').textContent.includes('[BETA]'));assert($('#developerVersion').textContent.includes('[LEGACY]'))
 $('#developerVersion').value='v0.5.0';$('#developerVersion').dispatchEvent(new w.Event('change'))
 assert($('#developerStatus').textContent.includes('opens separately'))
 assert.equal($('#switchDeveloperVersion').disabled,false)
 assert.equal($('#switchDeveloperVersion').textContent,'Open legacy build')
 const closedBefore=windowMessages.filter(m=>m==='close').length
 await click('#switchDeveloperVersion');assert($('#modalText').textContent.includes('stays open and unchanged'))
 $('#modal').returnValue='ok';$('#modal').close();await wait()
 assert.equal(windowMessages.filter(m=>m==='close').length,closedBefore)
 assert($('#developerStatus').textContent.includes('opened separately'))
 $('#developerToken').value='github_pat_example';$('#developerToken').dispatchEvent(new w.Event('input'))
 assert.equal($('#switchDeveloperVersion').disabled,true)
 await click('#disableDeveloper');assert($('#developerPanel').hidden);assert.equal($('#developerToken').value,'')
 await click('#optionsCancel');await click('#settings')
 assert($('#developerPanel').hidden)
 const flames={red:['#ff214a','#ff5827','#ffba51','#fff5ce'],violet:['#7950ff','#b36bff','#eb9bff','#fff0ff'],blue:['#247bff','#2bbfff','#70e9ff','#e8fbff'],green:['#1ea477','#38dc9b','#b7f36b','#f0ffda'],orange:['#e64a1f','#ff8b38','#ffd276','#fff3d4'],christmas:['#ef364f','#26bb77','#efce76','#fff9ee']}
 for(const [id,colors] of Object.entries(flames)){
  await click('[data-palette="'+id+'"]')
  for(const [i,key] of ['glowRed','glowOrange','glowGold','glowCore'].entries())assert.equal($('#color-'+key).value,colors[i])
 }
 assert.equal($('#color-canvas').value,'#081510')
 assert.equal($('#color-primary').value,'#e74858')
 assert.equal($('#snowfall'),null)
 $('#pref-snow').value='on';$('#pref-snow').dispatchEvent(new w.Event('change'))
 assert.equal(w.document.querySelectorAll('#snowfall i').length,32)
 assert.equal($('#snowfall').getAttribute('aria-hidden'),'true')
 await click('#optionsCancel');assert.equal($('#snowfall'),null)
 await click('#settings');$('#pref-snow').value='on';$('#pref-snow').dispatchEvent(new w.Event('change'));await click('#optionsSave')
 assert.equal(saved.preferences.snow,'on')
 await click('#settings');$('#pref-snow').value='off';$('#pref-snow').dispatchEvent(new w.Event('change'));assert.equal($('#snowfall'),null)
 await click('#optionsCancel');assert.equal(w.document.querySelectorAll('#snowfall i').length,32)
 await click('#settings');$('#pref-snow').value='off';$('#pref-snow').dispatchEvent(new w.Event('change'))
 await click('[data-palette="blue"]');await click('#optionsSave')
 assert.equal(saved.preferences.snow,'off');assert.equal($('#snowfall'),null)
 assert.equal(saved.preferences.accent,'blue')
 await click('#settings')
 $('#color-primary').value='#ac3377'
 $('#color-primary').dispatchEvent(new w.Event('input'))
 assert.equal($('#hex-primary').value,'#AC3377')
 await click('#optionsSave')
 assert.equal(saved.preferences.primary,'#ac3377')
 await click('#settings')
 $('#pref-borderGlow').value='vivid'
 $('#pref-borderGlow').dispatchEvent(new w.Event('change'))
 assert.equal(w.document.body.dataset.glow,'vivid')
 assert.equal($('#flameSettings').hidden,false)
 $('#pref-flameLayer').value='above';$('#pref-flameLayer').dispatchEvent(new w.Event('change'))
 assert.equal(w.document.body.dataset.flameLayer,'above')
 $('#color-glowRed').value='#24c08a';$('#color-glowRed').dispatchEvent(new w.Event('input'))
 assert.equal(w.document.documentElement.style.getPropertyValue('--frame-red'),'#24c08a')
 assert.equal($('#hex-glowRed').value,'#24C08A')
 assert.equal($('#color-primary').value,'#ac3377')
 assert.equal($('#pref-background'),null)
 assert.equal($('#pref-appIconMode'),null);assert.equal($('#color-appIconColor'),null)
 await click('#optionsCancel')
 assert.equal(w.document.body.dataset.glow,'off')
 assert.equal(w.document.body.dataset.flameLayer,'under')
 assert.equal(w.document.documentElement.style.getPropertyValue('--frame-red'),'#247bff')
 await click('#settings')
 $('#pref-borderGlow').value='subtle'
 $('#hex-glowRed').value='#24C08A';$('#hex-glowRed').dispatchEvent(new w.Event('input'))
 $('#color-glowCore').value='#c9faff';$('#color-glowCore').dispatchEvent(new w.Event('input'))
 await click('[data-pref="playSettings"]')
 $('#pref-tracking').value='off'
 $('#pref-cardActivity').value='hide'
 $('#pref-launchAction').value='minimize'
 await click('[data-pref="behavior"]')
 $('#pref-order').value='playtime'
 $('#pref-catalogWorkers').value='1'
 await click('#optionsSave')
 assert.equal(saved.preferences.borderGlow,'subtle')
 assert.equal(saved.preferences.glowRed.toLowerCase(),'#24c08a')
 assert.equal(saved.preferences.glowCore,'#c9faff')
 await click('#settings')
 assert.equal($('#color-glowRed').value,'#24c08a')
 await click('#flameReset');assert.equal($('#color-glowRed').value,'#ff214a')
 await click('#optionsCancel')
 assert.equal(w.document.documentElement.style.getPropertyValue('--frame-red').toLowerCase(),'#24c08a')
 assert.equal(saved.preferences.tracking,'off')
 assert.equal(saved.preferences.launchAction,'minimize')
 assert.equal(saved.preferences.catalogWorkers,'1')
 assert(w.document.body.classList.contains('hideActivity'))
 deferLaunch=true
 await click('#launch')
 assert.equal(launches,1);assert($('#launch .launchSpinner'));assert.equal($('#launch').textContent.trim(),'Launching')
 assert($('#launch').disabled);assert($('#plain').disabled)
 finishLaunch();await wait();deferLaunch=false
 assert.equal($('#launch').textContent.trim(),'Stop Game');assert($('#launch .stopGameIcon'));assert(!$('#launch').disabled);assert($('#plain').disabled)
 assert.equal(windowMessages.filter(m=>m==='min').length,1)
 await click('nav button:first-child');assert.equal($('#launch').textContent.trim(),'Stop Game')
 closeFails=true;await click('#launch');assert.equal($('#launch').textContent.trim(),'Stop Game');assert($('#status').textContent.includes('Game session changed'));closeFails=false
 deferClose=true;await click('#launch');assert.equal($('#launch').textContent.trim(),'Stopping');assert($('#launch .launchSpinner'));assert($('#plain').disabled)
 finishClose();await wait();deferClose=false;assert.equal(closeCalls,2);assert.equal($('#launch').textContent,'▶ Play modded');assert(!$('#plain').disabled)
 failLaunch=true
 await click('#launch')
 assert.equal(launches,2)
 assert.equal(windowMessages.filter(m=>m==='min').length,1)
 assert($('#status').textContent.includes('Simulated launch failure'));assert.equal($('#launch').textContent,'▶ Play modded');assert(!$('#launch').disabled)
 failLaunch=false
 loaderConflict=true
 const minimizedBeforeMigration=windowMessages.filter(m=>m==='min').length
 await click('#launch');assert.equal($('#modalTitle').textContent,'Switch the existing loader?')
 assert($('#modalText').textContent.includes('back up winhttp.dll'))
 $('#modal').returnValue='cancel';$('#modal').close();await wait()
 assert.equal(replacedLoader,false);assert.equal(windowMessages.filter(m=>m==='min').length,minimizedBeforeMigration);assert.equal($('#launch').textContent,'▶ Play modded')
 await click('#launch');$('#modal').returnValue='ok';$('#modal').close();await wait()
 assert.equal(replacedLoader,true);assert.equal(windowMessages.filter(m=>m==='min').length,minimizedBeforeMigration+1)
 await click('#launch');assert.equal($('#launch').textContent,'▶ Play modded')
 await click('#plain');assert.equal(plainLaunches,1);assert.equal($('#plain').textContent.trim(),'Stop Game');assert($('#launch').disabled)
 gameTokens=[];await w.eval('refreshGameControl(0,true)');assert.equal($('#plain').textContent,'Play standard');assert(!$('#launch').disabled)
 await click('#plain');await click('#plain');assert.equal($('#plain').textContent,'Play standard')
 autoAppear=false
 await click('#launch');assert.equal($('#launch').textContent.trim(),'Launching')
 await click('#launch');const waitingLaunches=launches
 gameTokens=['delayed-session'];await w.eval('refreshGameControl(0,true)');assert.equal($('#launch').textContent.trim(),'Stop Game');assert.equal(launches,waitingLaunches)
 await click('#library');await click('[data-shelf="all"]');await click('.tile[data-id="1"]');assert.equal($('#launch').textContent,'▶ Play modded')
 await click('#library');await click('.tile[data-id="0"]');assert.equal($('#launch').textContent.trim(),'Stop Game')
 await click('#launch');assert.equal($('#launch').textContent,'▶ Play modded')
 await click('#launch');assert.equal($('#launch').textContent.trim(),'Launching')
 await w.eval('gameControl(0).deadline=0;refreshGameControl(0,true)');assert.equal($('#launch').textContent,'▶ Play modded');assert($('#status').textContent.includes('has not appeared'))
 autoAppear=true
 console.log('Game controls passed: launching spinner, modded/standard Stop Game, tab persistence, natural exit, stop failure, launch failure and conflict cancellation')
 await click('nav button:first-child')
 measureCatalog=true
 await click('#refresh')
 for(let i=0;i<30&&($('#progress').textContent.includes('Connecting')||catalogActive);i++)await wait()
 assert.equal(catalogPeak,1)
 measureCatalog=false
 await click('#library')
 assert.equal($('.tile').dataset.id,'0') // Most played before alphabetically earlier game
 await click('#settings')
 $('#pref-order').value='abc'
 $('#pref-cardActivity').value='show'
 $('#pref-shelf').value='favorites'
 await click('#optionsSave')
 assert.equal(w.document.querySelectorAll('.tile').length,1)
 await click('[data-shelf="all"]')
 assert.equal($('.tile').dataset.id,'1')
 assert.equal(w.document.body.classList.contains('hideActivity'),false)
 pendingRequest={id:0,preview:importFixture}
 await w.eval('checkOpenRequest()')
 assert($('#sheet').open);assert.equal($('#importName').value,'Friends')
 assert(windowMessages.includes('show'))
 await click('#dismiss')
 await click('nav button:nth-child(2)')
 assert.equal($('#addCustomMods'),null);assert.equal($('#addCustomFolder'),null)
 assert.equal($('#importCustomMod').textContent,'Import custom mod')
 await click('#importCustomMod');assert.equal($('#modalTitle').textContent,'Import custom mod')
 assert($('#modalText').textContent.includes('folder containing all the files'))
 assert($('#modalText').textContent.includes('extract it first'));assert.equal(customSource,undefined)
 $('#modal').returnValue='cancel';$('#modal').close();await wait();assert.equal(customSource,undefined);assert.equal(customCommits,0)
 await click('#importCustomMod');assert.equal($('#accept').textContent,'Choose folder')
 $('#modal').returnValue='ok';$('#modal').close();await wait();assert.equal(customSource,'folder')
 assert($('#sheet').textContent.includes('Local <description>'));assert.equal($('#sheet script'),null)
 assert($('#sheet .importedTag'));await click('#dismiss');assert.equal(customCommits,0)
 w.dispatchEvent(new w.CustomEvent('ember-mod-drop'));await wait();assert.equal(customSource,'drop')
 await click('#commitCustomMods');assert.equal(customCommits,1)
 $('#query').value='Local <mod>';$('#query').dispatchEvent(new w.Event('input'));assert($('#list [data-key="Imported-test"]'))
 $('#query').value='';$('#query').dispatchEvent(new w.Event('input'))
 assert($('#list [data-key="Imported-test"] .importedTag'));assert(!$('#list [data-key="Imported-test"]').classList.contains('reddoGlow'))
 await click('[data-key="Imported-test"] .modTitle');assert($('#sheet').textContent.includes('does not receive catalog updates'));assert.equal($('#detailInstall'),null);await click('#dismiss')
 await click('[data-key="Imported-test"] [data-op="toggle"]');assert(saved[0].profiles[saved[0].current]['Imported-test'].off)
 assert($('#list [data-key="Imported-test"] .disabledTag'))
 await click('[data-key="Imported-test"] [data-op="delete"]');$('#modal').returnValue='ok';$('#modal').close();await wait()
 assert.equal(saved[0].profiles[saved[0].current]['Imported-test'],undefined)
 const originalLocal={...localMod};localMod.name='Mod';localMod.owner='Reddo';localMod.version=item.versions[0][0]
 catalogMatch=true
 await click('#importCustomMod');$('#modal').returnValue='ok';$('#modal').close();await wait()
 assert.equal($('#sheet .importedTag').textContent,'Thunderstore');assert($('#sheet').textContent.includes('Verified matching files'))
 await click('#commitCustomMods');assert.equal(saved[0].profiles[saved[0].current]['Reddo-Mod'].full,item.key+'-'+item.versions[0][0])
 assert.equal(saved[0].profiles[saved[0].current]['Imported-test'],undefined);assert.equal($('#list [data-key="Reddo-Mod"] .importedTag'),null)
 catalogMatch=false
 await click('#importCustomMod');$('#modal').returnValue='ok';$('#modal').close();await wait()
 assert.equal($('#sheet .importedTag').textContent,'Imported');await click('#dismiss')
 catalogDownloadFails=true
 await click('#importCustomMod');$('#modal').returnValue='ok';$('#modal').close();await wait()
 assert.equal($('#sheet .importedTag').textContent,'Imported');assert($('#sheet').textContent.includes('Could not verify'));await click('#dismiss')
 catalogDownloadFails=false;Object.assign(localMod,originalLocal)
 console.log('Thunderstore import recognition passed: verified catalog install without Imported duplication, modified/unverified fallback and offline fallback')
 console.log('Local imports passed: folder instructions/cancel and drop preview, cancel, escaped metadata, Imported tag, details, disable and remove')
 assert(windowMessages.every(message=>!message.startsWith('icon:')))
 console.log('Activity and settings passed: playtime, last played, unplayed games, sorting, glow preview/cancel/save, tracking privacy, launch and connection preferences')
 console.log('Mock UI passed: favorites, r2z, code creation opt-in and preview, palette and hex colors')
 console.log('Mock UI passed: detail page, typed edits, comments and CRLF, export selection, folder and preferences')
})().finally(()=>w.close())
