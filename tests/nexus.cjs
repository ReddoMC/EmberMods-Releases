const fs=require('node:fs'),assert=require('node:assert/strict')
const {JSDOM}=require('../.dependencies/node_modules/jsdom')
const html=fs.readFileSync('src/index.html','utf8').replace('/* feature-script */',()=>fs.readFileSync('src/features.js','utf8')).replace('/* feature-styles */',()=>fs.readFileSync('src/features.css','utf8'))
const dom=new JSDOM(html,{runScripts:'outside-only',url:'http://localhost/'})
const w=dom.window,$=q=>w.document.querySelector(q)
w.scrollTo=()=>{}
w.HTMLDialogElement.prototype.showModal=function(){this.open=true}
w.HTMLDialogElement.prototype.close=function(){this.open=false;this.onclose?.()}
let version='1.0',saved
const downloads=[],messages=[]
w.ipc={postMessage:s=>{messages.push(s);if(s.startsWith('nxOpen:'))w.nxResult(true,'5:9')}}
w.fetch=async(_,args)=>{
 const m=JSON.parse(args.body)
 if(m.op==='save')saved=m.state
 if(['nxDownload','nxPick'].includes(m.op))downloads.push(m)
 const data={games:[{id:0,name:'Slime Rancher',provider:'nexus',loader:'srml',exe:['SlimeRancher.exe']},{id:1,name:'Muck',loader:'bepinex',exe:['Muck.exe']}],loaders:[],load:{},installed:{},activity:{games:{}},openRequest:null,detect:null,save:true,checkUpdate:{available:false},nxCatalog:{totalCount:1,nodes:[{modId:5,name:'Pink Slime',author:'Owner',version}]},nxDetail:{modRequirements:{nexusRequirements:{nodes:[]}},description:'<script>test</script>'},nxFiles:[{fileId:9,sizeInBytes:'500',name:'Pink',categoryId:1,version}],nxPick:true,nxDownload:true}
 assert(Object.hasOwn(data,m.op),m.op)
 return {ok:true,json:async()=>data[m.op]}
}
const wait=()=>new Promise(r=>setTimeout(r,35))
async function click(q){assert($(q),q+' missing '+$('#status').textContent);$(q).click();await wait()}
;(async()=>{
 w.eval($('script').textContent);await wait()
 assert($('.tile .nexus'));assert($('.tile .thunder'))
 await click('[data-id="0"]')
 await click('.modTitle')
 assert($('.nxDescription'));assert(!$('.nxDescription script'))
 await click('#nxChoose')
 assert(!$('#nxKey'));assert($('#nxFile'));assert.equal(downloads.length,0)
 await click('#nxContinue')
 assert.equal(downloads.length,1);assert(messages.includes('nxOpen:5:9'));assert(messages.includes('nxClose'))
 assert(!JSON.stringify(saved).includes('example-private-token'))
 assert($('.installedButton'))
 version='1.2'
 await click('#refresh');await click('.updateAction');$('#nxLocal').checked=true;await click('#nxContinue')
 assert.equal(downloads.length,2);assert.equal(downloads[1].op,'nxPick')
 await click('nav button:nth-child(2)');await click('[data-op="toggle"]')
 assert(saved[0].profiles.Default['nexus-5'].off)
 console.log('Nexus UI passed: badges, details, token-free confirmation, local ZIP update and profiles')
})().finally(()=>w.close())
