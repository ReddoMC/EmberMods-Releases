// Run from the repository root with Node 24 and PowerShell 7.
// Read-only against Thunderstore. Never executes or extracts a downloaded package.
const fs=require('node:fs'),z=require('node:zlib'),path=require('node:path')
const games=require('../src/games.json'),known=require('../src/loaders.json')
const dir=fs.mkdtempSync(path.join(require('node:os').tmpdir(),'ember-audit-'))
const packs=new Map(), matrix=[]
async function read(url){
 for(let attempt=0;;attempt++){
  const r=await fetch(url,{signal:AbortSignal.timeout(60000)})
  if(r.ok){
   const b=Buffer.from(await r.arrayBuffer())
   return JSON.parse((b[0]===31?z.gunzipSync(b):b).toString())
  }
  if(attempt===3||r.status!==429&&r.status<500)throw Error(r.status+' '+url)
  await new Promise(resolve=>setTimeout(resolve,30000))
 }
}
async function scan(g){
 const graph=new Map()
 const ids=g.packs||known, available=new Set(), wanted=new Set(), found=[]
 for(const url of await read(g.url)){
  if(!/^https:\/\/((ccdn|gcdn)\.)?thunderstore\.io\/live\/blob-storage\//.test(url))throw Error(url)
  for(const p of await read(url)){
   const v=p.versions.find(x=>x.is_active)
   if(!v||p.has_nsfw_content||p.is_deprecated)continue
   const k=p.full_name
   available.add(k)
   graph.set(k,v.dependencies.map(d=>d.slice(0,d.lastIndexOf('-'))))
   for(const dep of v.dependencies)wanted.add(dep.slice(0,dep.lastIndexOf('-')))
   if(ids.includes(k)){
    if(!/^[\w.]+-[\w.]+$/.test(k)||!/^\d+\.\d+\.\d+$/.test(v.version_number))throw Error(k)
    if(packs.has(k)&&packs.get(k)!==v.version_number)throw Error('Version mismatch '+k)
    packs.set(k,v.version_number)
    found.push(k)
   }else if(/-BepInEx(Pack($|_)|$)|-(Unreal_)?shimloader$|-(melonloader|GodotModLoader|gdweave|northstar|bepisloader|lovely|returnofmodding|hell2modding)$/i.test(k))console.warn(g.name,'review package',k)
  }
 }
 const seen=new Set()
 function visit(k){
  if(seen.has(k))return
  seen.add(k)
  if(!graph.has(k))console.warn(g.name,'missing loader dependency',k)
  else for(const dep of graph.get(k))visit(g.loaderAliases?.[dep]||dep)
 }
 found.forEach(visit)
 if(g.loader!=='none'&&found.length!==1)console.warn(g.name,'check selection',found)
 for(const key of wanted){
  if(/BepInExPack/i.test(key)&&!available.has(key)&&!g.loaderAliases?.[key])console.warn(g.name,'unresolved',key)
 }
 for(const [key,target] of Object.entries(g.loaderAliases||{})){
  if(available.has(key)||!found.includes(target))console.warn(g.name,'check alias',key,target)
 }
 matrix[g.id]={id:g.id,name:g.name,loader:g.loader,packs:found}
}
async function main(){
 console.log('Writing candidate fixtures to',dir)
 const queue=games.slice()
 await Promise.all(Array.from({length:3},async()=>{
  while(queue.length)await scan(queue.shift())
 }))
 fs.writeFileSync(path.join(dir,'packs.json'),JSON.stringify([...packs]))
 require('node:child_process').execFileSync('pwsh',['-NoProfile','-File',path.resolve(__dirname,'read-layouts.ps1'),dir],{stdio:'inherit'})
 const archives={}
 for(const [key,version] of [...packs].sort()){
  const a=JSON.parse(fs.readFileSync(path.join(dir,'layouts',key+'-'+version+'.json')))
  archives[key]={version,files:a.files,target:a.ini?.split('\n').find(x=>/^target_?assembly/i.test(x.trim()))?.trim()||''}
 }
 fs.writeFileSync(path.join(dir,'catalog.json'),'[\n'+matrix.map(g=>JSON.stringify(g)).join(',\n')+'\n]\n')
 fs.writeFileSync(path.join(dir,'layouts.json.gz'),z.gzipSync(JSON.stringify(archives)))
}
main().catch(e=>{console.error(e);process.exitCode=1})
